// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The BGB link protocol 1.4 (<https://bgb.bircd.org/bgblink.html>), the link
//! cable BGB and the emulators that copied it speak. A socket-free state
//! machine: [`Link`](super::Link) feeds it the peer's packets and sends what it
//! queues.
//!
//! Timing (spec "timestamp"): each side stamps packets with its own clock in
//! 2 MiHz units (2^21 per second — half the 4 MiHz dot clock, so CGB double
//! speed does not change the rate), low 31 bits only, wrapping. The two clocks
//! are unrelated, so the difference is fixed at the first peer stamp (the peer
//! counts as level with us then) and later stamps are read through it. We run
//! at most [`LEAD`] ticks past the peer's latest stamp and wait otherwise.
//! BGB 1.6.4 paces itself by packets, not stamps: it sends `sync3` every 2048
//! ticks and takes no further step until a peer `sync3` arrives. So ours goes
//! out at every pump our clock moved, and once more for each peer stamp behind
//! ours, which lets a peer that fell behind catch up while we wait.
//!
//! Transfers: our master's byte leaves as `sync1`, stamped with the time its
//! transfer completed, while the core holds the transfer at completion
//! (`GameBoy::link_stalled`). The peer applies it at that time on its own
//! clock and answers `sync2` with its byte if a passive (external-clock)
//! transfer was armed, else `sync3` with b2=1, which completes our transfer
//! with the open-cable $FF. A peer `sync1` is applied the same way when our
//! clock reaches its stamp.

use std::collections::VecDeque;
use std::time::Duration;

use slopgb_core::GameBoy;

use super::{Link, LinkSocket, Packet, STALL_POLL, cmd};

/// Timestamps carry the low 31 bits only (spec "timestamp").
const STAMP_MASK: u32 = 0x7FFF_FFFF;
/// How far (2 MiHz ticks) we may run past the peer's latest stamp: two of
/// BGB's 2048-tick steps (one 8192 Hz transfer each), so one stale stamp on
/// each side cannot leave both ends waiting, and a peer master byte lands here
/// at most about 2 ms of emulated time late.
pub(super) const LEAD: u64 = 4096;
/// Peer master bytes held for a future time. BGB's master waits for each
/// reply, so more than one pending means a misbehaving peer.
const DUE_CAP: usize = 16;
/// `sync2` b4. The spec says 0; BGB 1.6.4 itself sends 1 when answering a
/// `sync1` and 0 for the `sync2` it sends unprompted when the link comes up
/// with a passive transfer armed, so answers carry BGB's 1.
const SYNC2_B4: u8 = 1;
/// `status` flags (spec command 108).
const STATUS_RUNNING: u8 = 0x01;
const STATUS_PAUSED: u8 = 0x02;
const STATUS_RECONNECT: u8 = 0x04;
/// The `version` packet body: protocol 1.4.
const VERSION: (u8, u8, u8) = (1, 4, 0);
/// How long a peer that says it is running may stay silent while we wait on
/// it before the link drops (a hung process keeps its socket open).
const PEER_TIMEOUT: Duration = Duration::from_secs(10);
/// The same before its `version` arrives: longer, since the OS accepts the
/// connection before a busy emulator gets round to answering it.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
/// Dots one advance may cover before the clock treats it as a jump (a state
/// load or a ROM change) and keeps the time instead: twice the longest run
/// between two pumps, a whole frame on the debugger path.
const MAX_STEP_DOTS: u64 = 2 * slopgb_core::CYCLES_PER_FRAME as u64;

/// One BGB-protocol session, from the TCP connection to its end.
pub(super) struct Bgb {
    /// Our clock in dots (`GameBoy::cycles` units), kept monotonic across
    /// resets, ROM changes and state loads so the peer never sees it jump.
    dots: u64,
    /// `GameBoy::cycles` at the last [`Self::advance`].
    last_cycles: u64,
    /// Peer stamp minus ours, fixed at the first peer stamp.
    offset: Option<u32>,
    /// The peer's latest time, in ticks on our clock.
    peer_ticks: u64,
    /// Our time (ticks) in the last stamp we sent.
    sent_ticks: Option<u64>,
    got_version: bool,
    /// Flags of the peer's latest `status` packet.
    peer_status: u8,
    /// Peer master bytes and the tick (our clock) they are due at.
    due: VecDeque<(u8, u64)>,
    /// The last peer master byte to land: its due tick and the tick it
    /// landed at, which spaces out bytes that arrive overdue.
    landed: Option<(u64, u64)>,
    /// Our master sent `sync1` and waits for its `sync2` / `sync3`.
    awaiting_reply: bool,
    /// A peer stamp behind our time arrived since we last sent ours.
    owe_stamp: bool,
    /// Consecutive [`super::STALL_POLL`] waits that brought no packet.
    silent_waits: u32,
    /// Packets queued for the peer.
    out: Vec<Packet>,
}

impl Bgb {
    /// Start a session on a freshly connected socket: queue our `version`.
    pub(super) fn new(gb: &GameBoy) -> Self {
        Self {
            dots: 0,
            last_cycles: gb.cycles(),
            offset: None,
            peer_ticks: 0,
            sent_ticks: None,
            got_version: false,
            peer_status: 0,
            due: VecDeque::new(),
            landed: None,
            awaiting_reply: false,
            owe_stamp: false,
            silent_waits: 0,
            out: vec![Packet::new(cmd::VERSION, VERSION.0, VERSION.1, VERSION.2)],
        }
    }

    fn ticks(&self) -> u64 {
        self.dots / 2
    }

    /// Our current time as a wire stamp.
    fn stamp(&self) -> u32 {
        self.ticks() as u32 & STAMP_MASK
    }

    /// Move our clock to the machine's. A backwards or oversized step (reset,
    /// ROM change, state load) keeps the time where it was.
    pub(super) fn advance(&mut self, gb: &GameBoy) {
        let now = gb.cycles();
        let step = now.wrapping_sub(self.last_cycles);
        if now >= self.last_cycles && step <= MAX_STEP_DOTS {
            self.dots += step;
        }
        self.last_cycles = now;
    }

    /// A peer stamp as ticks on our clock. The first one fixes the offset.
    fn peer_time(&mut self, stamp: u32) -> u64 {
        let ours = self.ticks();
        let offset = *self
            .offset
            .get_or_insert(stamp.wrapping_sub(ours as u32) & STAMP_MASK);
        // Signed 31-bit distance from our time to the peer's.
        let rel = stamp.wrapping_sub(offset).wrapping_sub(ours as u32) << 1;
        ours.saturating_add_signed(i64::from(rel as i32 >> 1))
    }

    fn note_peer_time(&mut self, stamp: u32) -> u64 {
        let t = self.peer_time(stamp);
        self.peer_ticks = self.peer_ticks.max(t);
        t
    }

    /// Apply one peer packet. `Err` names why the link must drop.
    pub(super) fn on_packet(&mut self, gb: &mut GameBoy, p: Packet) -> Result<(), String> {
        self.silent_waits = 0;
        if p.cmd == cmd::VERSION {
            return self.on_version(p);
        }
        if !self.got_version {
            return Err(format!(
                "peer sent command {} before the BGB version handshake",
                p.cmd
            ));
        }
        match p.cmd {
            cmd::SYNC1 => {
                if self.due.len() >= DUE_CAP {
                    return Err("peer sent master bytes without waiting for replies".into());
                }
                let due = self.note_peer_time(p.timestamp & STAMP_MASK);
                self.due.push_back((p.b2, due));
            }
            cmd::SYNC2 => self.reply(gb, p.b2),
            // b2=1: the peer had no passive transfer, so ours reads the open cable.
            cmd::SYNC3 if p.b2 == 1 => self.reply(gb, 0xFF),
            // BGB 1.6.4 steps 2048 ticks per peer `sync3` it receives and
            // waits for the next, whatever the stamp says, so a peer behind us
            // is answered even while our clock stands still.
            cmd::SYNC3 => {
                let t = self.note_peer_time(p.timestamp & STAMP_MASK);
                self.owe_stamp |= t < self.ticks();
            }
            cmd::STATUS => self.peer_status = p.b2,
            // Joypad remote control is optional (spec 101), and we never
            // reconnect on our own, so wantdisconnect (109) needs no action;
            // unknown commands are skipped so a later protocol addition does
            // not drop the link.
            _ => {}
        }
        Ok(())
    }

    fn on_version(&mut self, p: Packet) -> Result<(), String> {
        if (p.b2, p.b3, p.b4) == VERSION {
            if !self.got_version {
                self.got_version = true;
                // The spec answers version with status; our first stamp
                // starts the clock exchange.
                self.out
                    .push(Packet::new(cmd::STATUS, STATUS_RUNNING, 0, 0));
                self.send_time();
            }
            return Ok(());
        }
        if (p.b2, p.b3, p.b4) == super::SLOPGB_VERSION {
            return Err("peer uses the slopgb link protocol".into());
        }
        Err(format!(
            "peer speaks link protocol {}.{}.{}, not BGB 1.4",
            p.b2, p.b3, p.b4
        ))
    }

    /// The peer's answer to our `sync1`. One that arrives with no transfer
    /// waiting (stale, or the unprompted `sync2` BGB sends at link-up) is
    /// dropped so it cannot complete a later transfer.
    fn reply(&mut self, gb: &mut GameBoy, byte: u8) {
        if self.awaiting_reply && gb.link_stalled() {
            gb.link_push_recv(byte);
        }
        self.awaiting_reply = false;
    }

    /// When a peer master byte due at `due` lands: at that tick, or, when we
    /// ran ahead and it arrived overdue, once our CPU has run the gap between
    /// its stamp and the previous byte's since that one landed. Landing two
    /// overdue bytes back to back would give the slave program no time to
    /// re-arm between them, which on hardware it always has.
    fn landing_tick(&self, due: u64) -> u64 {
        self.landed.map_or(due, |(prev_due, at)| {
            due.max(at + due.saturating_sub(prev_due))
        })
    }

    /// Deliver due peer master bytes, ship our master's byte, and send our
    /// time if it moved.
    pub(super) fn service(&mut self, gb: &mut GameBoy) {
        while let Some(&(byte, due)) = self.due.front() {
            if self.landing_tick(due) > self.ticks() {
                break;
            }
            self.due.pop_front();
            self.landed = Some((due, self.ticks()));
            self.out.push(match gb.link_slave_transfer(byte) {
                Some(ours) => Packet::new(cmd::SYNC2, ours, 0x80, SYNC2_B4),
                None => Packet::new(cmd::SYNC3, 1, 0, 0),
            });
        }
        while let Some(byte) = gb.link_take_send() {
            let mut p = Packet::new(cmd::SYNC1, byte, control(gb), 0);
            p.timestamp = self.stamp();
            self.out.push(p);
            self.sent_ticks = Some(self.ticks());
            self.awaiting_reply = true;
        }
        if self.got_version && (self.owe_stamp || self.sent_ticks != Some(self.ticks())) {
            self.send_time();
        }
    }

    fn send_time(&mut self) {
        let mut p = Packet::new(cmd::SYNC3, 0, 0, 0);
        p.timestamp = self.stamp();
        self.out.push(p);
        self.sent_ticks = Some(self.ticks());
        self.owe_stamp = false;
    }

    /// Dots we may run before waiting for the peer: up to the next peer
    /// master byte's landing (its master holds until we answer, so this may
    /// pass the window), else up to [`LEAD`] ticks past its latest stamp. Zero
    /// until the handshake and the first peer stamp are in.
    pub(super) fn budget(&self) -> u64 {
        if !self.got_version || self.offset.is_none() {
            return 0;
        }
        let limit = match self.due.front() {
            Some(&(_, due)) => self.landing_tick(due),
            None => self.peer_ticks + LEAD,
        };
        limit.saturating_sub(self.ticks()) * 2
    }

    /// Count one [`super::STALL_POLL`] wait that brought no packet. `Err` once
    /// a peer that says it is running has been silent for [`PEER_TIMEOUT`]
    /// ([`HANDSHAKE_TIMEOUT`] before its `version`).
    pub(super) fn waited_in_silence(&mut self) -> Result<(), String> {
        if self.peer_idle() {
            self.silent_waits = 0;
            return Ok(());
        }
        self.silent_waits += 1;
        let limit = if self.got_version {
            PEER_TIMEOUT
        } else {
            HANDSHAKE_TIMEOUT
        };
        if super::STALL_POLL * self.silent_waits < limit {
            return Ok(());
        }
        Err(if self.got_version {
            "peer stopped responding".into()
        } else {
            "no BGB version handshake from the peer".into()
        })
    }

    /// Whether the peer said it is paused or not running, so its silence is
    /// expected rather than a fault.
    pub(super) fn peer_idle(&self) -> bool {
        self.got_version
            && (self.peer_status & STATUS_RUNNING == 0 || self.peer_status & STATUS_PAUSED != 0)
    }

    /// Whether the peer accepts `wantdisconnect` (spec 109: send it on a user
    /// disconnect only after the peer set this flag).
    pub(super) fn peer_supports_reconnect(&self) -> bool {
        self.peer_status & STATUS_RECONNECT != 0
    }

    pub(super) fn take_out(&mut self) -> Vec<Packet> {
        std::mem::take(&mut self.out)
    }
}

/// The BGB side of [`Link`]: the pump and the waits behind its window.
impl Link {
    /// [`Link::pump`] on a BGB link: advance our clock, apply the peer's
    /// packets, run due transfers and send what the session queued. A
    /// protocol fault drops the link with its reason.
    pub(super) fn pump_bgb(&mut self, gb: &mut GameBoy) {
        let Some(session) = self.bgb.as_mut() else {
            return;
        };
        session.advance(gb);
        let mut result = Ok(());
        while let Some(p) = self.socket.as_ref().and_then(LinkSocket::poll) {
            result = session.on_packet(gb, p);
            if result.is_err() {
                break;
            }
        }
        if result.is_ok() {
            session.service(gb);
        }
        if let Some(socket) = &self.socket {
            for p in session.take_out() {
                socket.send(p);
            }
        }
        if let Err(why) = result {
            self.fail(gb, why);
        }
    }

    /// [`Link::pump_blocking`] on a BGB link: wait up to [`STALL_POLL`] for the
    /// peer's next packet, then pump. A peer that says it is running but stays
    /// silent times out and the link drops.
    pub(super) fn wait_bgb(&mut self, gb: &mut GameBoy) {
        let got = self
            .socket
            .as_ref()
            .and_then(|s| s.poll_blocking(STALL_POLL));
        let Some(session) = self.bgb.as_mut() else {
            return;
        };
        session.advance(gb);
        let result = match got {
            Some(p) => session.on_packet(gb, p),
            None => session.waited_in_silence(),
        };
        match result {
            Ok(()) => self.pump_bgb(gb),
            Err(why) => self.fail(gb, why),
        }
    }

    /// Dots the frame loop may run before its next pump: `max`, or on a BGB
    /// link no more than its window allows, after waiting up to [`STALL_POLL`]
    /// for the peer when we are already at the window's end. `None` means we
    /// still are: end the frame early and retry on the next one.
    pub fn next_slice(&mut self, gb: &mut GameBoy, max: u32) -> Option<u32> {
        if self.bgb.as_ref().is_some_and(|b| b.budget() == 0) {
            self.wait_bgb(gb);
        }
        let dots = self.window_cap(max);
        (dots > 0).then_some(dots)
    }

    /// `dots` capped, without waiting, to what a BGB link's window allows:
    /// for paths that advance the machine outside the frame loop.
    #[must_use]
    pub fn window_cap(&self, dots: u32) -> u32 {
        self.bgb
            .as_ref()
            .map_or(dots, |b| b.budget().min(u64::from(dots)) as u32)
    }

    /// Whether emulation must hold for the peer: our master waits for its
    /// reply, or our clock is at the end of the BGB window.
    #[must_use]
    pub fn is_held(&self, gb: &GameBoy) -> bool {
        gb.link_stalled() || self.bgb.as_ref().is_some_and(|b| b.budget() == 0)
    }
}

/// The `sync1` control byte: SC with bit 1 the CGB fast clock and bit 2 double
/// speed (spec 104). SC bit 1 exists only in CGB mode (a CGB-flagged cart on
/// CGB hardware); outside it the register reads it as 1.
fn control(gb: &GameBoy) -> u8 {
    let cgb_mode = gb.model().is_cgb() && gb.debug_read(0x0143) & 0x80 != 0;
    let fast = cgb_mode && gb.debug_read(0xFF02) & 0x02 != 0;
    0x81 | u8::from(fast) << 1 | u8::from(gb.double_speed()) << 2
}

#[cfg(test)]
#[path = "bgb_tests.rs"]
mod tests;
