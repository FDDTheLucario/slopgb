// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Serial **Link cable** over TCP, in one of two wire protocols that share
//! bgb's 8-byte packet framing, driven by a background socket thread so the
//! paced UI never blocks. Uses `std::net` + `std::thread` + `std::sync::mpsc`
//! only (respects the frontend's winit/softbuffer/cpal-only, no-Cargo-dep rule).
//!
//! The core serial port exposes a golden-safe byte-exchange hook
//! (`GameBoy::link_connect`/`link_take_send`/`link_push_recv`/
//! `link_slave_transfer`, all inert when disconnected). This module is the
//! transport + protocol glue:
//!
//! - [`Protocol::Slopgb`]: slopgb's own byte-level lockstep, slopgb↔slopgb
//!   only. A completed master transfer ships its byte (`SYNC1`) and holds until
//!   the peer's byte comes back; a peer byte waits for our slave to arm.
//! - [`Protocol::Bgb`]: the BGB link protocol 1.4 (`bgb.rs`), timestamped so
//!   the two machines run within a window of each other — links with BGB and
//!   the emulators that implement its protocol.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread;
use std::time::Duration;

use slopgb_core::GameBoy;

use crate::net_worker::ReapedWorker;
use crate::printer::Printer;

mod bgb;

/// bgb's default link port.
pub const DEFAULT_PORT: u16 = 8765;

/// Parse a `host:port` entry (bgb's Connect prompt). A bare host (or one with
/// an unparseable / absent port) defaults to [`DEFAULT_PORT`]. A bracketed IPv6
/// literal — `[::1]` or `[::1]:8765` — is parsed by its closing `]` so the inner
/// colons aren't taken for the port separator; an unbracketed literal is split
/// at the *last* colon, so it must be bracketed to carry a port. Total — never
/// panics.
#[must_use]
pub fn parse_host_port(s: &str) -> (String, u16) {
    if let Some(rest) = s.strip_prefix('[')
        && let Some((host, after)) = rest.split_once(']')
    {
        let port = after
            .strip_prefix(':')
            .and_then(|p| p.parse().ok())
            .unwrap_or(DEFAULT_PORT);
        return (host.to_string(), port);
    }
    match s.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            (host.to_string(), port.parse().unwrap_or(DEFAULT_PORT))
        }
        _ => (s.to_string(), DEFAULT_PORT),
    }
}

/// How long the socket thread blocks on a read before looping to drain the
/// outgoing queue and re-check the stop flag. Small enough to stay responsive
/// to the paced loop, large enough not to spin.
const READ_POLL: Duration = Duration::from_millis(2);
/// Poll interval while a listener waits for its one peer to connect, and
/// between connect retries.
const ACCEPT_POLL: Duration = Duration::from_millis(5);
/// Per-attempt connect timeout. Bounded so a dial to a black-holed host can't
/// wedge the socket thread (and thus a [`LinkSocket::drop`] join) for minutes.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);
/// Write timeout: a blocked `write_all` to a frozen peer is treated as a
/// disconnect rather than wedging the socket thread (and a drop join).
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
/// How often the dedicated writer thread re-checks the stop flag while idle.
/// Sends themselves are immediate (a queued packet wakes `recv_timeout` at
/// once); this only bounds how long a `drop`-join waits for an idle writer.
const WRITE_POLL: Duration = Duration::from_millis(4);
/// How long [`Link::pump_blocking`] waits for a peer reply before yielding the
/// emulated frame (lockstep: a stalled master parks the UI thread here). Long
/// enough to catch a localhost round-trip (the socket read poll is
/// [`READ_POLL`]); short enough that a dead peer drops at most one frame.
const STALL_POLL: Duration = Duration::from_millis(16);
/// Bound on the inbound packet queue. The UI drains it every emulated frame, so
/// this is only reached if emulation is paused (or a peer floods) — past it
/// packets are dropped rather than grown without bound (the link desyncs, but
/// no OOM). Far more than a frame's worth of normal serial traffic.
const IN_QUEUE_CAP: usize = 1024;

/// bgb link protocol command bytes (bgb.bircd.org/bgblink.html).
pub mod cmd {
    /// Protocol-version handshake (`b2`=major, `b3`=minor).
    pub const VERSION: u8 = 1;
    /// Master sends a data byte (`b2`=data, `b3`=control bits).
    pub const SYNC1: u8 = 104;
    /// Slave replies with its data byte (`b2`=data).
    pub const SYNC2: u8 = 105;
    /// BGB: `b2`=1 answers a `SYNC1` with no passive transfer armed; `b2`=0
    /// carries the sender's timestamp.
    pub const SYNC3: u8 = 106;
    /// BGB: emulator status flags (`b2`: running, paused, supports reconnect).
    pub const STATUS: u8 = 108;
    /// Peer is closing the link (BGB: "wantdisconnect").
    pub const DISCONNECT: u8 = 109;
}

/// The slopgb protocol's `VERSION` body: bgb's 1.4 with `b4` = 'S', so a BGB
/// peer (which checks all three bytes) refuses it instead of linking with a
/// protocol it cannot pace, and a BGB-mode slopgb can name the mismatch.
const SLOPGB_VERSION: (u8, u8, u8) = (1, 4, b'S');

/// Which wire protocol a link speaks, chosen before Listen / Connect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Protocol {
    /// slopgb's own lockstep: links only with another slopgb.
    #[default]
    Slopgb,
    /// The BGB link protocol 1.4: links with BGB and its compatibles.
    Bgb,
}

impl Protocol {
    /// The settings-file / CLI spelling.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Slopgb => "slopgb",
            Self::Bgb => "bgb",
        }
    }

    /// Parse [`Self::key`]'s spelling (case-insensitive).
    #[must_use]
    pub fn from_key(s: &str) -> Option<Self> {
        [Self::Slopgb, Self::Bgb]
            .into_iter()
            .find(|p| p.key().eq_ignore_ascii_case(s))
    }
}

/// An 8-byte bgb link packet: a command, three data bytes, and a little-endian
/// 4-byte timestamp (a cycle counter; informational for slopgb↔slopgb).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet {
    pub cmd: u8,
    pub b2: u8,
    pub b3: u8,
    pub b4: u8,
    pub timestamp: u32,
}

impl Packet {
    #[must_use]
    pub fn new(cmd: u8, b2: u8, b3: u8, b4: u8) -> Self {
        Self {
            cmd,
            b2,
            b3,
            b4,
            timestamp: 0,
        }
    }

    /// Serialize to the wire: `cmd b2 b3 b4` then the timestamp little-endian.
    #[must_use]
    pub fn encode(&self) -> [u8; 8] {
        let t = self.timestamp.to_le_bytes();
        [self.cmd, self.b2, self.b3, self.b4, t[0], t[1], t[2], t[3]]
    }

    /// Parse a complete 8-byte frame (the caller guarantees the length).
    #[must_use]
    pub fn decode(buf: &[u8; 8]) -> Self {
        Self {
            cmd: buf[0],
            b2: buf[1],
            b3: buf[2],
            b4: buf[3],
            timestamp: u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
        }
    }
}

/// A live TCP link endpoint: a background thread owns the socket and exchanges
/// [`Packet`]s with the UI thread over channels, so neither blocks the other.
pub struct LinkSocket {
    out_tx: Sender<Packet>,
    in_rx: Receiver<Packet>,
    connected: Arc<AtomicBool>,
    /// The socket-thread stop/finished/join machinery. `is_finished` lets the
    /// UI reap a socket whose thread died *without* ever connecting
    /// (dial/accept failed, or a peer connected then closed between two
    /// pumps) — which the connected-edge teardown alone can't see.
    worker: ReapedWorker,
    /// The bound (listen) or target (connect) port — shown by the UI.
    port: u16,
}

impl LinkSocket {
    /// Bind `port` and accept one peer on a background thread. Binding happens
    /// here so a taken port surfaces synchronously; accepting is async. Pass
    /// port 0 to let the OS pick an ephemeral port (see [`Self::port`]).
    pub fn listen(port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let bound = listener.local_addr().map_or(port, |a| a.port());
        let mut sock = Self::spawn(move |connected, stop, out_rx, in_tx| {
            if let Some(stream) = accept_one(&listener, &stop) {
                run_stream(stream, connected, stop, out_rx, in_tx);
            }
        });
        sock.port = bound;
        Ok(sock)
    }

    /// Dial `host:port` on a background thread (the dial never blocks the UI).
    /// Retries (bounded per-attempt) until the peer's listener accepts or the
    /// socket is dropped, so connecting before the peer clicks "Listen" still
    /// links. A failed/unresolvable host leaves [`Self::is_connected`] false.
    pub fn connect(host: String, port: u16) -> std::io::Result<Self> {
        let mut sock = Self::spawn(move |connected, stop, out_rx, in_tx| {
            if let Some(stream) = dial(&host, port, &stop) {
                run_stream(stream, connected, stop, out_rx, in_tx);
            }
        });
        sock.port = port;
        Ok(sock)
    }

    /// Spawn the socket thread with fresh channels + flags.
    fn spawn<F>(body: F) -> Self
    where
        F: FnOnce(Arc<AtomicBool>, Arc<AtomicBool>, Receiver<Packet>, SyncSender<Packet>)
            + Send
            + 'static,
    {
        let (out_tx, out_rx) = mpsc::channel::<Packet>();
        // Inbound is bounded (try_send) so a paused UI / flooding peer can't grow
        // it without limit; outbound is unbounded so the UI never blocks on send.
        let (in_tx, in_rx) = mpsc::sync_channel::<Packet>(IN_QUEUE_CAP);
        let connected = Arc::new(AtomicBool::new(false));
        let tc = Arc::clone(&connected);
        // The thread sets `connected` false on its own exit paths, so reaping a
        // worker that died without ever connecting only needs `is_finished`
        // (ReapedWorker's drop-guard covers a panic unwind too).
        let worker = ReapedWorker::spawn(move |stop| body(tc, stop, out_rx, in_tx));
        Self {
            out_tx,
            in_rx,
            connected,
            worker,
            port: 0,
        }
    }

    /// The bound (listen) or target (connect) port.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Whether the TCP connection is currently established.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    /// Whether the worker thread has exited (success or failure).
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.worker.is_finished()
    }

    /// Non-blocking: the next packet the peer sent, if any.
    #[must_use]
    pub fn poll(&self) -> Option<Packet> {
        self.in_rx.try_recv().ok()
    }

    /// Block up to `timeout` for the next packet (lockstep: the UI waits here
    /// for a stalled master's peer reply). `None` on timeout or a dead channel.
    #[must_use]
    pub fn poll_blocking(&self, timeout: Duration) -> Option<Packet> {
        self.in_rx.recv_timeout(timeout).ok()
    }

    /// Queue a packet for the socket thread to write (never blocks the UI).
    pub fn send(&self, p: Packet) {
        let _ = self.out_tx.send(p);
    }
}

/// Dial `host:port`, retrying until connected or the stop flag is set. Each
/// attempt is bounded by [`CONNECT_TIMEOUT`] so a black-holed host can't wedge
/// the thread (and thus a `drop` join). Returns the stream, or `None` if the
/// host is unresolvable or the socket was dropped first.
fn dial(host: &str, port: u16, stop: &AtomicBool) -> Option<TcpStream> {
    use std::net::ToSocketAddrs;
    loop {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        // Re-resolve each round so a peer that comes up later (DNS/host) is
        // still reachable; an unresolvable host gives no addrs → keep waiting.
        let addrs: Vec<_> = (host, port)
            .to_socket_addrs()
            .map(Iterator::collect)
            .unwrap_or_default();
        for addr in &addrs {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            if let Ok(stream) = TcpStream::connect_timeout(addr, CONNECT_TIMEOUT) {
                return Some(stream);
            }
        }
        thread::sleep(ACCEPT_POLL);
    }
}

/// Poll-accept one peer, bailing if the stop flag is set (so a listening socket
/// can be cancelled). Returns the accepted stream, or `None` if cancelled.
fn accept_one(listener: &TcpListener, stop: &AtomicBool) -> Option<TcpStream> {
    // Must be non-blocking to honor the stop flag; if that fails, a blocking
    // accept would never re-check stop and a drop join would hang — so bail.
    if listener.set_nonblocking(true).is_err() {
        return None;
    }
    loop {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        match listener.accept() {
            Ok((stream, _)) => return Some(stream),
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL);
            }
            Err(_) => return None,
        }
    }
}

/// The connected endpoint: a dedicated **writer thread** ships queued outgoing
/// packets the instant they're enqueued (no waiting for a read poll — this is
/// the link's latency floor for a trade), while this (reader) thread reads with
/// a short timeout (partial-read-safe) and forwards complete frames. Exits on
/// stop, peer close, or a socket error, clearing the connected flag and reaping
/// the writer.
fn run_stream(
    stream: TcpStream,
    connected: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    out_rx: Receiver<Packet>,
    in_tx: SyncSender<Packet>,
) {
    // A read timeout is what lets the loop re-check the stop flag; without it a
    // read blocks forever on an idle peer and a drop join hangs — so bail if it
    // can't be set. A write timeout likewise bounds a write_all to a frozen /
    // partitioned peer (else it blocks for the OS retransmit timeout, wedging a
    // drop join for minutes); a timed-out write tears the link down. nodelay
    // failing is harmless (latency only).
    if stream.set_read_timeout(Some(READ_POLL)).is_err()
        || stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_err()
    {
        return;
    }
    stream.set_nodelay(true).ok();
    let writer_sock = match stream.try_clone() {
        Ok(w) => w,
        Err(_) => return,
    };
    let mut reader = stream;
    connected.store(true, Ordering::Relaxed);

    // Writer thread: blocks on the outgoing queue and sends immediately. It
    // honors the stop flag (re-checked every WRITE_POLL while idle) so the
    // drop-join below stays bounded.
    let writer = {
        let stop = Arc::clone(&stop);
        thread::spawn(move || writer_loop(writer_sock, &stop, &out_rx))
    };

    let mut buf = [0u8; 8];
    let mut filled = 0usize;
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        // Read whatever is available; assemble 8-byte frames across reads.
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break, // peer closed
            Ok(n) => {
                filled += n;
                if filled == 8 {
                    // try_send (never blocks): a full queue drops the packet
                    // rather than wedging the read loop or growing unbounded.
                    let _ = in_tx.try_send(Packet::decode(&buf));
                    filled = 0;
                }
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => break,
        }
    }
    // Stop + reap the writer (its recv_timeout wakes within WRITE_POLL).
    stop.store(true, Ordering::Relaxed);
    connected.store(false, Ordering::Relaxed);
    let _ = writer.join();
}

/// Writer half of [`run_stream`] (its own thread): send each queued packet the
/// moment it arrives. `recv_timeout` returns immediately on a queued packet, so
/// send latency is the network only; the timeout just bounds the idle stop-flag
/// re-check (and thus the drop-join). A write error or a closed queue ends it,
/// and a write error sets `stop` so the reader bails too.
fn writer_loop(mut sock: TcpStream, stop: &AtomicBool, out_rx: &Receiver<Packet>) {
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match out_rx.recv_timeout(WRITE_POLL) {
            Ok(p) => {
                if sock.write_all(&p.encode()).is_err() {
                    stop.store(true, Ordering::Relaxed); // wake the reader
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// High-level link state for the menu + the per-frame core pump. Owns the
/// optional [`LinkSocket`] and the protocol handshake.
#[derive(Default)]
pub struct Link {
    socket: Option<LinkSocket>,
    listening: bool,
    /// Whether we have completed the connect handshake with the peer + told the
    /// core a peer is attached.
    attached: bool,
    /// Outgoing-packet timestamp counter (informational for slopgb↔slopgb).
    seq: u32,
    /// Peer **master** bytes (from SYNC1) that the local port couldn't accept
    /// yet — it isn't an armed slave and isn't a stalled master. Held in the
    /// frontend (NOT the core `link_in`, which is the master's *incoming* queue)
    /// so an early/late SYNC1 can't cross-contaminate a future master transfer.
    /// Dispatched in FIFO order by [`Self::drain_pending`] once the port can
    /// take a byte (slave arms → SYNC2 reply, or master stalls → fed in).
    pending_master: VecDeque<u8>,
    /// The virtual Game Boy Printer, plugged in instead of a cable peer (the
    /// two are exclusive: attaching it tears any socket down).
    printer: Option<Printer>,
    /// The protocol the next Listen / Connect speaks.
    protocol: Protocol,
    /// The protocol of the current socket, fixed at its Listen / Connect.
    live: Protocol,
    /// The live BGB session while the socket speaks [`Protocol::Bgb`].
    bgb: Option<bgb::Bgb>,
    /// Why the last link dropped, shown until the next Listen / Connect.
    error: Option<String>,
}

impl Link {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The protocol the next Listen / Connect speaks.
    #[must_use]
    pub fn protocol(&self) -> Protocol {
        self.protocol
    }

    /// Choose the protocol for the next Listen / Connect (a live link keeps
    /// the one it started with).
    pub fn set_protocol(&mut self, protocol: Protocol) {
        self.protocol = protocol;
    }

    /// Listen for an incoming peer on the default port (bgb "Listen").
    pub fn listen(&mut self) -> std::io::Result<()> {
        self.listen_on(DEFAULT_PORT)
    }

    /// Listen on a specific port (port 0 = OS-chosen ephemeral). Replaces any
    /// existing socket. Errors if the port is already in use.
    pub fn listen_on(&mut self, port: u16) -> std::io::Result<()> {
        self.port_free()?;
        let sock = LinkSocket::listen(port)?;
        self.reset_to(Some(sock));
        self.listening = true;
        self.live = self.protocol;
        Ok(())
    }

    /// Dial a peer (bgb "Connect"). Replaces any existing socket.
    pub fn connect(&mut self, host: String, port: u16) -> std::io::Result<()> {
        self.port_free()?;
        let sock = LinkSocket::connect(host, port)?;
        self.reset_to(Some(sock));
        self.live = self.protocol;
        Ok(())
    }

    /// Plug the virtual printer into the serial port in place of any cable
    /// peer; its printouts are written to `out_dir`.
    pub fn attach_printer(&mut self, gb: &mut GameBoy, out_dir: PathBuf) {
        self.disconnect(gb);
        self.printer = Some(Printer::new(out_dir));
        gb.link_connect(true);
    }

    /// A socket may only take the port while the printer is unplugged.
    fn port_free(&self) -> std::io::Result<()> {
        match self.printer {
            Some(_) => Err(std::io::Error::other("detach the printer first")),
            None => Ok(()),
        }
    }

    /// Whether the virtual printer is the attached peer.
    #[must_use]
    pub fn is_printer(&self) -> bool {
        self.printer.is_some()
    }

    /// Tear the link down (bgb "Disconnect" / "Cancel listen"), unplug the
    /// printer, and detach the core peer so the serial port returns to
    /// standalone (golden) behavior.
    pub fn disconnect(&mut self, gb: &mut GameBoy) {
        self.printer = None;
        // Best-effort notify the peer before dropping the socket. A BGB peer
        // takes `wantdisconnect` only once it advertised reconnect support.
        let notify = self.attached
            && self
                .bgb
                .as_ref()
                .is_none_or(bgb::Bgb::peer_supports_reconnect);
        if let (true, Some(s)) = (notify, &self.socket) {
            s.send(Packet::new(cmd::DISCONNECT, 0, 0, 0));
        }
        self.reset_to(None);
        gb.link_connect(false);
    }

    /// Drop the link because of `why`, keeping the reason for the title bar.
    fn fail(&mut self, gb: &mut GameBoy, why: String) {
        eprintln!("slopgb: link dropped: {why}");
        self.disconnect(gb);
        self.error = Some(why);
    }

    fn reset_to(&mut self, sock: Option<LinkSocket>) {
        self.socket = sock;
        self.listening = false;
        self.attached = false;
        self.seq = 0;
        self.pending_master.clear();
        self.bgb = None;
        self.error = None;
    }

    /// Whether a listener is waiting for its peer (and not yet connected).
    #[must_use]
    pub fn is_listening(&self) -> bool {
        self.listening && !self.is_connected()
    }

    /// Whether a peer is connected: a TCP peer, or the printer.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.printer.is_some() || self.socket.as_ref().is_some_and(LinkSocket::is_connected)
    }

    /// Whether any socket is alive (dialing, listening, or connected). A
    /// pending dial is "active" but neither connected nor listening, so the
    /// menu uses this to keep Disconnect live (to abort the dial).
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.socket.is_some()
    }

    /// The bound (listen) or target (connect) port of the active socket, if any.
    #[must_use]
    pub fn port(&self) -> Option<u16> {
        self.socket.as_ref().map(LinkSocket::port)
    }

    /// A short status label for the window title (bgb shows the link state):
    /// the printer's own label while it is plugged in, else `"linked"` once
    /// connected, else `"listening :<port>"` (we bound the
    /// port) or `"connecting :<port>"` (we are dialing a peer) while the link
    /// is coming up, tagged `(BGB)` on the BGB protocol; `"link dropped: …"`
    /// after a fault; `None` otherwise.
    #[must_use]
    pub fn status_label(&self) -> Option<String> {
        if let Some(p) = &self.printer {
            return Some(p.status_label());
        }
        let Some(socket) = self.socket.as_ref() else {
            return self.error.as_ref().map(|e| format!("link dropped: {e}"));
        };
        let state = if socket.is_connected() {
            "linked".to_owned()
        } else if self.listening {
            format!("listening :{}", socket.port())
        } else {
            format!("connecting :{}", socket.port())
        };
        Some(match self.live {
            Protocol::Slopgb => state,
            Protocol::Bgb => format!("{state} (BGB)"),
        })
    }

    /// Per-frame pump: complete the handshake, ship the core's outgoing serial
    /// byte to the peer, and feed the peer's bytes back into the core. A no-op
    /// when no socket is connected, so it is safe to call every frame.
    pub fn pump(&mut self, gb: &mut GameBoy) {
        if let Some(p) = &mut self.printer {
            p.pump(gb);
            return;
        }
        // Reap a dead link instead of leaving a zombie "connected"/"listening"/
        // "connecting" state behind: either a peer-initiated disconnect after we
        // had attached (the connection flag dropped), OR a worker thread that
        // exited without ever connecting — a failed dial/accept, or a peer that
        // connected then closed between two pumps (e.g. while paused), which the
        // attached-edge alone can't see.
        let worker_died = self
            .socket
            .as_ref()
            .is_some_and(|s| s.is_finished() && !s.is_connected());
        if (self.attached && !self.is_connected()) || worker_died {
            let why = if self.attached {
                "peer closed the link"
            } else {
                "link socket closed"
            };
            self.fail(gb, why.to_owned());
            return;
        }
        if !self.is_connected() {
            return;
        }
        if !self.attached {
            self.attached = true;
            gb.link_connect(true);
            match self.live {
                Protocol::Slopgb => {
                    let (major, minor, tag) = SLOPGB_VERSION;
                    self.emit(Packet::new(cmd::VERSION, major, minor, tag));
                }
                Protocol::Bgb => self.bgb = Some(bgb::Bgb::new(gb)),
            }
        }
        // A reset or ROM change builds a fresh machine with no peer attached.
        if !gb.link_connected() {
            gb.link_connect(true);
        }
        if self.bgb.is_some() {
            self.pump_bgb(gb);
            return;
        }
        // Ship our master transfer's outgoing byte(s) as SYNC1.
        while let Some(byte) = gb.link_take_send() {
            self.emit(Packet::new(cmd::SYNC1, byte, 0x80, 0));
        }
        // Apply whatever the peer sent (buffering SYNC1 it isn't ready for).
        while let Some(p) = self.poll_socket() {
            if let Some(reply) = self.apply_packet(gb, p) {
                self.emit(reply);
            }
        }
        // Dispatch buffered peer bytes now the port may be ready (slave armed /
        // master stalled). Lockstep: a stalled master is fed here.
        for reply in self.drain_pending(gb) {
            self.emit(reply);
        }
    }

    fn poll_socket(&self) -> Option<Packet> {
        self.socket.as_ref().and_then(LinkSocket::poll)
    }

    /// Block up to [`STALL_POLL`] for the next peer packet, apply it, and
    /// dispatch buffered bytes — the lockstep resume path for a stalled master.
    /// Returns whether the master is no longer stalled (ready to resume the
    /// frame). A no-op returning `false` when not connected.
    pub fn pump_blocking(&mut self, gb: &mut GameBoy) -> bool {
        if let Some(p) = &mut self.printer {
            p.pump(gb); // answers at once: nothing to wait for
            return !gb.link_stalled();
        }
        if !self.is_connected() {
            return false;
        }
        if self.bgb.is_some() {
            self.wait_bgb(gb);
            return !gb.link_stalled();
        }
        if let Some(p) = self
            .socket
            .as_ref()
            .and_then(|s| s.poll_blocking(STALL_POLL))
            && let Some(reply) = self.apply_packet(gb, p)
        {
            self.emit(reply);
        }
        for reply in self.drain_pending(gb) {
            self.emit(reply);
        }
        !gb.link_stalled()
    }

    /// Dispatch buffered peer (master) bytes to the local port, oldest first:
    /// complete an armed slave (returning a SYNC2 reply to send), or feed a
    /// stalled master (both-master exchange — no reply). Stops at the first byte
    /// the port can't yet accept, preserving FIFO order.
    fn drain_pending(&mut self, gb: &mut GameBoy) -> Vec<Packet> {
        let mut replies = Vec::new();
        while let Some(&byte) = self.pending_master.front() {
            if let Some(out) = gb.link_slave_transfer(byte) {
                self.pending_master.pop_front();
                replies.push(Packet::new(cmd::SYNC2, out, 0x80, 0));
            } else if gb.link_stalled() {
                self.pending_master.pop_front();
                gb.link_push_recv(byte); // completes the stalled master
            } else {
                break; // unarmed slave / no stall — wait for the next pump
            }
        }
        replies
    }

    /// Apply one received packet to the core, returning a reply to send if any.
    /// Pure routing (no socket I/O) so it is unit-testable with a real core.
    pub fn apply_packet(&mut self, gb: &mut GameBoy, p: Packet) -> Option<Packet> {
        match p.cmd {
            cmd::SYNC1 => {
                // Peer is the master and sent its byte. Fast path: if we are an
                // armed slave AND nothing is already queued, complete now and
                // reply with our byte. Otherwise buffer it (FIFO) for
                // `drain_pending` — so it never leaks into the core master queue
                // and can't overtake an earlier buffered byte.
                if self.pending_master.is_empty()
                    && let Some(out) = gb.link_slave_transfer(p.b2)
                {
                    return Some(Packet::new(cmd::SYNC2, out, 0x80, 0));
                }
                // Bounded like the other link queues: a non-lockstep / flooding
                // peer (a goal for future bgb-wire interop) can't grow it without
                // limit. Past the cap the byte is dropped (the link desyncs, but
                // no OOM).
                if self.pending_master.len() < IN_QUEUE_CAP {
                    self.pending_master.push_back(p.b2);
                }
                None
            }
            cmd::SYNC2 => {
                // Peer (slave) replied to our master's SYNC1 → completes our
                // stalled master. A SYNC2 with no master stalled is stale (our
                // transfer was aborted/disconnected after we shipped) or
                // spurious — drop it, so it can't poison the core's incoming
                // queue and desync the next transfer.
                if gb.link_stalled() {
                    gb.link_push_recv(p.b2);
                }
                None
            }
            cmd::DISCONNECT => {
                self.disconnect(gb);
                None
            }
            // VERSION / SYNC3 / STATUS: no behavior yet (kept for bgb interop).
            _ => None,
        }
    }

    /// Send a packet with the next sequence timestamp.
    fn emit(&mut self, mut p: Packet) {
        if let Some(s) = &self.socket {
            p.timestamp = self.seq;
            self.seq = self.seq.wrapping_add(1);
            s.send(p);
        }
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
