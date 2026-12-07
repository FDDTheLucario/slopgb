// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Tests for the BGB link protocol session (`bgb.rs`).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use slopgb_core::{GameBoy, Model};

use super::super::tests::{
    armed_slave_gb, master_xfer_rom, multi_xfer_rom, slave_arm_rom, wait_until,
};
use super::super::{Protocol, SLOPGB_VERSION};
use super::*;

fn stamped(cmd: u8, b2: u8, timestamp: u32) -> Packet {
    let mut p = Packet::new(cmd, b2, 0, 0);
    p.timestamp = timestamp;
    p
}

/// A session past the version exchange, its queue drained.
fn handshaken(gb: &mut GameBoy) -> Bgb {
    let mut s = Bgb::new(gb);
    s.on_packet(gb, Packet::new(cmd::VERSION, 1, 4, 0)).unwrap();
    s.take_out();
    s
}

/// A connected master whose first transfer (SB=$00) completed and stalled.
fn stalled_master() -> GameBoy {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    gb.link_connect(true);
    gb.run_frame();
    assert!(gb.link_stalled(), "the master holds at completion");
    gb
}

// ---- handshake ----

#[test]
fn handshake_sends_version_then_answers_with_status_and_a_stamp() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = Bgb::new(&gb);
    assert_eq!(s.take_out(), vec![Packet::new(cmd::VERSION, 1, 4, 0)]);
    assert_eq!(s.budget(), 0, "no running before the handshake");
    s.on_packet(&mut gb, Packet::new(cmd::VERSION, 1, 4, 0))
        .unwrap();
    assert_eq!(
        s.take_out(),
        vec![
            Packet::new(cmd::STATUS, 0x01, 0, 0),
            stamped(cmd::SYNC3, 0, 0)
        ],
        "status (running) answers version, then our first timestamp"
    );
    assert_eq!(s.budget(), 0, "still no peer timestamp to run against");
}

#[test]
fn version_mismatch_and_early_packets_drop_the_link() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let err = Bgb::new(&gb)
        .on_packet(&mut gb, Packet::new(cmd::VERSION, 1, 5, 0))
        .unwrap_err();
    assert!(err.contains("1.5.0"), "{err}");
    let (a, b, c) = SLOPGB_VERSION;
    let err = Bgb::new(&gb)
        .on_packet(&mut gb, Packet::new(cmd::VERSION, a, b, c))
        .unwrap_err();
    assert!(err.contains("slopgb link protocol"), "{err}");
    let err = Bgb::new(&gb)
        .on_packet(&mut gb, stamped(cmd::SYNC3, 0, 5))
        .unwrap_err();
    assert!(err.contains("before the BGB version handshake"), "{err}");
}

#[test]
fn a_peer_flooding_master_bytes_drops_the_link() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    // Far-future stamps: none lands, so the queue only grows.
    let err = (0..=DUE_CAP as u8)
        .find_map(|i| s.on_packet(&mut gb, stamped(cmd::SYNC1, i, 1 << 30)).err());
    assert_eq!(
        err.as_deref(),
        Some("peer sent master bytes without waiting for replies")
    );
}

#[test]
fn unknown_commands_and_joypad_are_ignored() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    // 158 is undocumented (third-party captures show BGB 1.6 sending it at
    // link-up); 101 is remote joypad.
    s.on_packet(&mut gb, stamped(158, 0, 19060)).unwrap();
    s.on_packet(&mut gb, Packet::new(101, 0x0C, 0, 0)).unwrap();
    assert!(s.take_out().is_empty());
}

// ---- timestamp sync ----

#[test]
fn the_window_runs_lead_ticks_past_the_peer_stamp() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 900_000))
        .unwrap();
    assert_eq!(s.budget(), LEAD * 2, "the first stamp counts as level");
    gb.run_slice(1000);
    s.advance(&gb);
    let ran = s.ticks();
    assert!(ran >= 500, "our clock is the dot clock halved");
    assert_eq!(s.budget(), (LEAD - ran) * 2);
    gb.run_slice(s.budget() as u32);
    s.advance(&gb);
    assert_eq!(s.budget(), 0, "at the window's end we wait");
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 900_000 + 3000))
        .unwrap();
    assert_eq!(
        s.budget(),
        (3000 + LEAD - s.ticks()) * 2,
        "a newer stamp reopens it"
    );
}

#[test]
fn peer_stamps_wrap_at_31_bits() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 0x7FFF_FFF0))
        .unwrap();
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 0x10)).unwrap();
    assert_eq!(s.peer_ticks, 0x20, "the stamp wrapped forward, not back");
}

#[test]
fn our_stamp_is_sent_only_when_our_clock_moves() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    s.service(&mut gb);
    assert!(s.take_out().is_empty(), "no new time, nothing to say");
    gb.run_slice(64);
    s.advance(&gb);
    s.service(&mut gb);
    let stamp = s.stamp();
    assert_eq!(s.take_out(), vec![stamped(cmd::SYNC3, 0, stamp)]);
}

/// BGB 1.6.4 takes one 2048-tick step per peer `sync3` it receives, whatever
/// the stamp says. A peer stamp behind ours is answered with our time even
/// when our clock stands still (waiting, or a master holding for its reply),
/// so a peer that fell behind can catch up instead of both ends waiting.
#[test]
fn a_peer_stamp_behind_ours_is_answered_with_ours() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 70_000))
        .unwrap();
    gb.run_slice(8000);
    s.advance(&gb);
    s.service(&mut gb);
    s.take_out();
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 70_000 + 2048))
        .unwrap();
    s.service(&mut gb);
    let ours = s.stamp();
    assert_eq!(
        s.take_out(),
        vec![stamped(cmd::SYNC3, 0, ours)],
        "behind: answered"
    );
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 70_000 + ours))
        .unwrap();
    s.service(&mut gb);
    assert!(
        s.take_out().is_empty(),
        "level: no answer, so two peers never ping-pong"
    );
}

#[test]
fn a_reset_does_not_move_our_clock_back() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    gb.run_slice(4000);
    s.advance(&gb);
    let before = s.ticks();
    let fresh = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    s.advance(&fresh);
    assert_eq!(s.ticks(), before, "a fresh machine keeps the link time");
}

// ---- master transfers ----

#[test]
fn master_sends_a_stamped_sync1_and_completes_on_sync2() {
    let mut gb = stalled_master();
    let mut s = handshaken(&mut gb);
    s.advance(&gb);
    s.service(&mut gb);
    let out = s.take_out();
    assert_eq!(out[0].cmd, cmd::SYNC1);
    assert_eq!((out[0].b2, out[0].b3), (0x00, 0x81), "SB, SC with bit 0");
    assert_eq!(
        out[0].timestamp,
        s.stamp(),
        "stamped with the completion time"
    );
    s.on_packet(&mut gb, Packet::new(cmd::SYNC2, 0x5A, 0x80, 1))
        .unwrap();
    assert!(!gb.link_stalled());
    assert_eq!(gb.debug_read(0xFF01), 0x5A, "the peer's byte landed in SB");
    assert_eq!(gb.debug_read(0xFF0F) & 0x08, 0x08, "serial IF raised");
}

#[test]
fn master_reads_open_cable_when_the_peer_had_no_passive_transfer() {
    let mut gb = stalled_master();
    let mut s = handshaken(&mut gb);
    s.service(&mut gb);
    s.on_packet(&mut gb, Packet::new(cmd::SYNC3, 1, 0, 0))
        .unwrap();
    assert!(!gb.link_stalled());
    assert_eq!(gb.debug_read(0xFF01), 0xFF);
}

#[test]
fn an_unprompted_sync2_completes_nothing() {
    let mut gb = stalled_master();
    let mut s = handshaken(&mut gb);
    // BGB sends this at link-up when its passive transfer is armed.
    s.on_packet(&mut gb, Packet::new(cmd::SYNC2, 0x80, 0x80, 0))
        .unwrap();
    assert!(gb.link_stalled(), "no sync1 of ours was out");
}

// ---- slave transfers ----

#[test]
fn a_peer_master_byte_lands_when_our_clock_reaches_its_stamp() {
    let mut gb = armed_slave_gb(0x34);
    gb.link_connect(true);
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 5000)).unwrap();
    s.on_packet(&mut gb, stamped(cmd::SYNC1, 0x12, 6000))
        .unwrap();
    s.service(&mut gb);
    assert!(s.take_out().is_empty(), "not due yet");
    assert_eq!(gb.debug_read(0xFF01), 0x34);
    assert_eq!(s.budget(), 2000, "the window stops at the byte's stamp");
    gb.run_slice(2000);
    s.advance(&gb);
    s.service(&mut gb);
    let out = s.take_out();
    assert_eq!(out[0], Packet::new(cmd::SYNC2, 0x34, 0x80, 1));
    assert_eq!(gb.debug_read(0xFF01), 0x12, "the master's byte landed");
    assert_eq!(gb.debug_read(0xFF0F) & 0x08, 0x08);
}

/// Running ahead of the peer, two master bytes arrive already overdue. The
/// second must wait until our CPU has run the gap between their stamps, or
/// the slave program never gets to re-arm between them.
#[test]
fn overdue_master_bytes_keep_their_spacing() {
    let mut gb = GameBoy::new(Model::Dmg, multi_xfer_rom(2, 0x40, 0x80)).unwrap();
    gb.link_connect(true);
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 10_000))
        .unwrap();
    gb.run_slice(6000);
    s.advance(&gb);
    let ahead = s.ticks();
    assert!(ahead > 2300, "we ran past both stamps");
    s.on_packet(&mut gb, stamped(cmd::SYNC1, 0x11, 10_100))
        .unwrap();
    s.on_packet(&mut gb, stamped(cmd::SYNC1, 0x22, 12_300))
        .unwrap();
    s.service(&mut gb);
    let out = s.take_out();
    assert_eq!(
        out[0],
        Packet::new(cmd::SYNC2, 0x40, 0x80, 1),
        "the first lands now"
    );
    assert_eq!(out.len(), 2, "then our stamp; the second waits");
    assert_eq!(
        s.budget(),
        2200 * 2,
        "the stamps' gap, past the window if need be"
    );
    gb.run_slice(s.budget() as u32);
    s.advance(&gb);
    s.service(&mut gb);
    assert_eq!(
        s.take_out()[0],
        Packet::new(cmd::SYNC2, 0x41, 0x80, 1),
        "the slave re-armed in the gap"
    );
}

#[test]
fn an_unarmed_port_answers_sync3_nack() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    gb.link_connect(true);
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, stamped(cmd::SYNC1, 0x12, 100))
        .unwrap();
    s.service(&mut gb);
    assert_eq!(s.take_out(), vec![Packet::new(cmd::SYNC3, 1, 0, 0)]);
}

// ---- timeouts + disconnects ----

#[test]
fn a_silent_running_peer_times_out_but_a_paused_one_does_not() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, Packet::new(cmd::STATUS, 0x03, 0, 0))
        .unwrap();
    for _ in 0..2000 {
        s.waited_in_silence().unwrap();
    }
    s.on_packet(&mut gb, Packet::new(cmd::STATUS, 0x01, 0, 0))
        .unwrap();
    let waits = (1..2000).find(|_| s.waited_in_silence().is_err());
    assert_eq!(waits, Some(625), "10 s of 16 ms waits");
    let mut fresh = Bgb::new(&gb);
    assert!(
        (0..1000).all(|_| fresh.waited_in_silence().is_ok()),
        "the handshake gets longer than a running peer"
    );
    let err = (0..2000).find_map(|_| fresh.waited_in_silence().err());
    assert_eq!(
        err.as_deref(),
        Some("no BGB version handshake from the peer")
    );
}

#[test]
fn wantdisconnect_needs_the_peers_reconnect_flag() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut s = handshaken(&mut gb);
    assert!(!s.peer_supports_reconnect());
    s.on_packet(&mut gb, Packet::new(cmd::STATUS, 0x05, 0, 0))
        .unwrap();
    assert!(s.peer_supports_reconnect());
}

#[test]
fn the_title_tag_follows_the_live_socket_not_the_next_choice() {
    let mut link = Link::new();
    link.set_protocol(Protocol::Bgb);
    link.listen_on(0).unwrap();
    link.set_protocol(Protocol::Slopgb);
    let label = link.status_label().unwrap();
    assert!(label.ends_with("(BGB)"), "{label}");
}

#[test]
fn the_window_caps_steps_taken_outside_the_frame_loop() {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    let mut link = Link::new();
    assert_eq!(link.window_cap(70_000), 70_000, "no BGB link, no cap");
    let mut s = handshaken(&mut gb);
    s.on_packet(&mut gb, stamped(cmd::SYNC3, 0, 1)).unwrap();
    link.bgb = Some(s);
    assert_eq!(link.window_cap(70_000), (LEAD * 2) as u32);
    assert_eq!(link.window_cap(100), 100);
}

/// Accept one peer on a fresh port, read its first packet, and hand both to
/// `body` on a thread (a scripted BGB stand-in).
fn scripted_peer(body: impl FnOnce(std::net::TcpStream) + Send + 'static) -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut first = [0u8; 8];
        stream.read_exact(&mut first).unwrap();
        assert_eq!(Packet::decode(&first).cmd, cmd::VERSION);
        body(stream);
    });
    port
}

fn pump_until_dropped(link: &mut Link) -> String {
    let mut gb = GameBoy::new(Model::Dmg, master_xfer_rom()).unwrap();
    wait_until("link drops", || {
        link.pump(&mut gb);
        !link.is_active()
    });
    assert!(!gb.link_connected(), "the core is detached");
    link.status_label().unwrap()
}

#[test]
fn a_version_mismatch_over_the_wire_drops_with_its_reason() {
    let port = scripted_peer(|mut s| {
        s.write_all(&Packet::new(cmd::VERSION, 1, 3, 0).encode())
            .unwrap();
        std::thread::sleep(Duration::from_secs(2));
    });
    let mut link = Link::new();
    link.set_protocol(Protocol::Bgb);
    link.connect("127.0.0.1".into(), port).unwrap();
    assert_eq!(
        pump_until_dropped(&mut link),
        "link dropped: peer speaks link protocol 1.3.0, not BGB 1.4"
    );
}

#[test]
fn a_peer_closing_mid_link_drops_with_a_message() {
    let port = scripted_peer(|mut s| {
        s.write_all(&Packet::new(cmd::VERSION, 1, 4, 0).encode())
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));
    });
    let mut link = Link::new();
    link.set_protocol(Protocol::Bgb);
    link.connect("127.0.0.1".into(), port).unwrap();
    assert_eq!(
        pump_until_dropped(&mut link),
        "link dropped: peer closed the link"
    );
}

/// A peer that steps 2048 ticks every 12 ms (near BGB's pace under wine) would
/// hold a whole linked frame for ~200 ms of waits; the frame yields after
/// `LINK_FRAME_WALL` instead, so the window stays responsive.
#[test]
fn a_slow_peer_shortens_the_frame_instead_of_blocking_it() {
    let port = scripted_peer(|mut s| {
        s.write_all(&Packet::new(cmd::VERSION, 1, 4, 0).encode())
            .unwrap();
        for i in 0..200u32 {
            std::thread::sleep(Duration::from_millis(12));
            if s.write_all(&stamped(cmd::SYNC3, 0, i * 2048).encode())
                .is_err()
            {
                return;
            }
        }
    });
    let mut link = Link::new();
    link.set_protocol(Protocol::Bgb);
    link.connect("127.0.0.1".into(), port).unwrap();
    wait_until("connected", || link.is_connected());
    // A waiting slave: no master transfer to hold the frame on its own.
    let mut gb = GameBoy::new(Model::Dmg, slave_arm_rom(0)).unwrap();
    wait_until("handshake and first stamp", || {
        link.pump(&mut gb);
        link.window_cap(1) > 0
    });
    let frame = gb.frame_count();
    let started = Instant::now();
    crate::app_pacing::run_chunked_linked_frame(&mut gb, &mut link);
    assert!(
        started.elapsed() < Duration::from_millis(150),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(
        gb.frame_count(),
        frame,
        "the frame resumes on the next tick"
    );
}

// ---- loopback: two machines through the BGB protocol ----

/// Where [`multi_xfer_rom`] loops after its last transfer.
const MULTI_XFER_DONE_PC: u16 = 0x011B;

/// Run one side of a linked pair through the real frame loop until both
/// sides stored their `count` received bytes, then return them.
fn run_side(mut link: Link, rom: Vec<u8>, count: u16, finished: Arc<AtomicUsize>) -> Vec<u8> {
    let mut gb = GameBoy::new(Model::Dmg, rom).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut mine_done = false;
    while finished.load(Ordering::SeqCst) < 2 && Instant::now() < deadline {
        link.pump(&mut gb);
        crate::app_pacing::run_chunked_linked_frame(&mut gb, &mut link);
        // The ROM parks on its closing `jr -2` once every byte is stored.
        if !mine_done && gb.cpu_regs().pc == MULTI_XFER_DONE_PC {
            mine_done = true;
            finished.fetch_add(1, Ordering::SeqCst);
        }
    }
    (0..count).map(|i| gb.debug_read(0xC000 + i)).collect()
}

#[test]
fn two_machines_exchange_a_block_through_the_bgb_protocol() {
    const COUNT: u8 = 32;
    let mut master = Link::new();
    master.set_protocol(Protocol::Bgb);
    master.listen_on(0).unwrap();
    let port = master.port().unwrap();
    let mut slave = Link::new();
    slave.set_protocol(Protocol::Bgb);
    slave.connect("127.0.0.1".into(), port).unwrap();
    wait_until("both connected", || {
        master.is_connected() && slave.is_connected()
    });
    let finished = Arc::new(AtomicUsize::new(0));
    let f = Arc::clone(&finished);
    let m = std::thread::spawn(move || {
        run_side(master, multi_xfer_rom(COUNT, 0xA0, 0x81), COUNT.into(), f)
    });
    let f = Arc::clone(&finished);
    let s = std::thread::spawn(move || {
        run_side(slave, multi_xfer_rom(COUNT, 0x40, 0x80), COUNT.into(), f)
    });
    let got_m = m.join().unwrap();
    let got_s = s.join().unwrap();
    assert_eq!(
        got_m,
        (0x40..0x40 + COUNT).collect::<Vec<u8>>(),
        "master got the slave's bytes"
    );
    assert_eq!(
        got_s,
        (0xA0..0xA0 + COUNT).collect::<Vec<u8>>(),
        "slave got the master's bytes"
    );
}
