// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

use super::*;

#[test]
fn post_boot_read_is_cf() {
    // Both columns selected, nothing pressed (DMG/CGB post-boot P1).
    assert_eq!(Joypad::new(false).read(), 0xCF);
}

#[test]
fn deselected_columns_read_all_ones() {
    let mut j = Joypad::new(false);
    j.write(0x30);
    j.press(Button::A);
    j.press(Button::Down);
    assert_eq!(j.read(), 0xFF);
}

#[test]
fn only_select_bits_are_writable() {
    let mut j = Joypad::new(false);
    j.write(0xCF); // bits 0-3 and 6-7 ignored
    assert_eq!(j.read(), 0xCF);
    j.write(0xFF);
    assert_eq!(j.read(), 0xFF);
}

#[test]
fn dpad_press_reads_active_low_and_raises_irq() {
    let mut j = Joypad::new(false);
    j.write(0x20); // select d-pad column only
    j.press(Button::Right);
    assert_eq!(j.read(), 0xEE); // bit 0 low
    assert_eq!(j.take_irq(), 0x10);
    assert_eq!(j.take_irq(), 0, "take_irq clears the latch");
}

#[test]
fn button_press_reads_active_low_and_raises_irq() {
    let mut j = Joypad::new(false);
    j.write(0x10); // select button column only
    j.press(Button::Start);
    assert_eq!(j.read(), 0xD7); // bit 3 low
    assert_eq!(j.take_irq(), 0x10);
}

#[test]
fn unselected_press_no_irq_until_column_selected() {
    let mut j = Joypad::new(false);
    j.write(0x30); // nothing selected
    j.press(Button::A);
    assert_eq!(j.read(), 0xFF);
    assert_eq!(j.take_irq(), 0);
    // Selecting the button column exposes the held A: line falls -> IRQ.
    j.write(0x10);
    assert_eq!(j.read(), 0xDE);
    assert_eq!(j.take_irq(), 0x10);
}

#[test]
fn release_restores_line_without_irq() {
    let mut j = Joypad::new(false);
    j.write(0x20);
    j.press(Button::Up);
    j.take_irq();
    j.release(Button::Up);
    assert_eq!(j.read(), 0xEF);
    assert_eq!(j.take_irq(), 0);
}

#[test]
fn both_columns_selected_are_anded() {
    let mut j = Joypad::new(false);
    j.write(0x00);
    j.press(Button::Right); // d-pad bit 0
    j.press(Button::B); // button bit 1
    assert_eq!(j.read(), 0xCC); // 0b1110 & 0b1101 = 0b1100
}

#[test]
fn repeated_press_does_not_relatch_irq() {
    let mut j = Joypad::new(false);
    j.write(0x10);
    j.press(Button::A);
    assert_eq!(j.take_irq(), 0x10);
    j.press(Button::A); // line already low: no new edge
    assert_eq!(j.take_irq(), 0);
}

#[test]
fn deselecting_produces_no_irq() {
    let mut j = Joypad::new(false);
    j.write(0x10);
    j.press(Button::A);
    j.take_irq();
    j.write(0x30); // line rises: no IRQ
    assert_eq!(j.take_irq(), 0);
}

#[test]
fn impossible_dpad_combo_passes_through() {
    // Hardware cannot reject Left+Right; the frontend may send it and
    // the matrix reports it honestly.
    let mut j = Joypad::new(false);
    j.write(0x20);
    j.press(Button::Left);
    j.press(Button::Right);
    assert_eq!(j.read(), 0xEC);
}

// ---- SGB command packets / MLT_REQ ----

/// SGB-enabled joypad as the post-boot hwio replay leaves it: the boot
/// ROM's header transfer ended with the line idle, P1 = $30
/// (model::HWIO_SGB), which arms the packet receiver.
fn sgb_joypad() -> Joypad {
    let mut j = Joypad::new(true);
    j.write(0x30);
    j
}

/// Send one 16-byte command packet exactly like SameSuite's
/// `SendSgbPacket` (sgb/command_mlt_req.asm): reset pulse, 128 data
/// bits LSB-first ("1" = P15 low = $10, "0" = P14 low = $20, each
/// followed by $30), then a "0" stop bit.
fn send_packet(j: &mut Joypad, data: &[u8; 16]) {
    j.write(0x00);
    j.write(0x30);
    for &byte in data {
        for bit in 0..8 {
            j.write(if byte >> bit & 1 != 0 { 0x10 } else { 0x20 });
            j.write(0x30);
        }
    }
    j.write(0x20);
    j.write(0x30);
}

/// MLT_REQ packet: command $11, length 1, one data byte.
fn mlt_req(mode: u8) -> [u8; 16] {
    let mut p = [0u8; 16];
    p[0] = 0x89;
    p[1] = mode;
    p
}

/// One joypad-ID increment: P15 low then high (SameSuite `Increment`).
fn sgb_increment(j: &mut Joypad) {
    j.write(0x10);
    j.write(0x30);
}

/// Full trace of SameSuite sgb/command_mlt_req.asm: every `ldff a,(rP1)`
/// of the ROM in order, against its hardware-verified CorrectResults
/// table. Covers mode switches, ID increments, the per-packet
/// increments ("before it gets ANDed"), and the glitched mode 2.
#[test]
fn sgb_command_mlt_req_trace() {
    let mut j = sgb_joypad();
    let mut results = Vec::new();

    send_packet(&mut j, &mlt_req(1));
    results.push(j.read());
    sgb_increment(&mut j);
    results.push(j.read());

    send_packet(&mut j, &mlt_req(0));
    send_packet(&mut j, &mlt_req(1));
    results.push(j.read());

    send_packet(&mut j, &mlt_req(0));
    send_packet(&mut j, &mlt_req(2));
    results.push(j.read());
    sgb_increment(&mut j);
    results.push(j.read());

    send_packet(&mut j, &mlt_req(0));
    send_packet(&mut j, &mlt_req(3));
    results.push(j.read());
    for _ in 0..3 {
        sgb_increment(&mut j);
        results.push(j.read());
    }

    // Switching 4 -> 2 players; the MLT_REQ_1 packet itself increments
    // the player 5 times (reset edge + four "1" bits) before the new
    // count masks it.
    for increments in 0..4 {
        send_packet(&mut j, &mlt_req(0));
        send_packet(&mut j, &mlt_req(3));
        for _ in 0..increments {
            sgb_increment(&mut j);
        }
        send_packet(&mut j, &mlt_req(1));
        results.push(j.read());
    }

    // How many times sending a packet increments: MLT_REQ_3 carries
    // six edges (reset + five "1" bits).
    send_packet(&mut j, &mlt_req(0));
    send_packet(&mut j, &mlt_req(3));
    results.push(j.read());
    send_packet(&mut j, &mlt_req(3));
    results.push(j.read());

    // Glitched mode 2 entered from 4-player mode with players 0-3.
    for increments in 0..4 {
        send_packet(&mut j, &mlt_req(0));
        send_packet(&mut j, &mlt_req(3));
        for _ in 0..increments {
            sgb_increment(&mut j);
        }
        send_packet(&mut j, &mlt_req(2));
        results.push(j.read());
    }

    // Incrementing within the glitched mode (no effect: odd count).
    send_packet(&mut j, &mlt_req(0));
    send_packet(&mut j, &mlt_req(3));
    send_packet(&mut j, &mlt_req(2));
    sgb_increment(&mut j);
    results.push(j.read());
    sgb_increment(&mut j);
    results.push(j.read());

    send_packet(&mut j, &mlt_req(0));
    send_packet(&mut j, &mlt_req(3));
    sgb_increment(&mut j);
    send_packet(&mut j, &mlt_req(2));
    sgb_increment(&mut j);
    results.push(j.read());
    sgb_increment(&mut j);
    results.push(j.read());

    send_packet(&mut j, &mlt_req(0));
    send_packet(&mut j, &mlt_req(3));
    sgb_increment(&mut j);
    sgb_increment(&mut j);
    send_packet(&mut j, &mlt_req(2));
    sgb_increment(&mut j);
    results.push(j.read());

    // CorrectResults of sgb/command_mlt_req.asm (hardware-verified).
    assert_eq!(
        results,
        [
            0xFF, 0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0xFD, //
            0xFC, 0xFE, 0xFF, 0xFE, 0xFF, 0xFF, 0xFD, 0xFD, //
            0xFD, 0xFF, 0xFF, 0xFD, 0xFD, 0xFD, 0xFD, 0xFF,
        ]
    );
}

/// Full trace of SameSuite sgb/command_mlt_req_1_incrementing.asm: the
/// joypad ID advances exactly on writes taking P15 from low to high,
/// whatever P14 does.
#[test]
fn sgb_mlt_req_increment_is_p15_rising_edge() {
    let mut j = sgb_joypad();
    send_packet(&mut j, &mlt_req(1));
    let mut results = Vec::new();
    for seq in [
        &[0x10u8, 0x30][..],       // increments
        &[0x20, 0x30],             // does not increment
        &[0x10, 0x20, 0x30],       // increments (once)
        &[0x10, 0x20, 0x10, 0x30], // two edges: wraps back
        &[0x10, 0x10, 0x30],       // increments
        &[0x00, 0x10, 0x30],       // increments
        &[0x10, 0x00, 0x30],       // increments
        &[0x00, 0x30],             // increments
    ] {
        for &v in seq {
            j.write(v);
        }
        results.push(j.read());
    }
    // CorrectResults of sgb/command_mlt_req_1_incrementing.asm.
    assert_eq!(results, [0xFE, 0xFE, 0xFF, 0xFF, 0xFE, 0xFF, 0xFE, 0xFF]);
}

/// Single-player mode: reads with both lines high stay plain key
/// reads, and P15 edges never advance anything.
#[test]
fn sgb_single_player_reads_are_plain() {
    let mut j = sgb_joypad();
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFF);
    send_packet(&mut j, &mlt_req(1));
    send_packet(&mut j, &mlt_req(0));
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFF);
}

/// In multiplayer mode, selecting a key column still reads the matrix
/// (the host joypad is player 1); only the both-lines-high read shows
/// the ID.
#[test]
fn sgb_multiplayer_key_reads_keep_working() {
    let mut j = sgb_joypad();
    send_packet(&mut j, &mlt_req(1));
    j.press(Button::Start);
    j.write(0x10); // select button column
    assert_eq!(j.read(), 0xD7);
    j.write(0x30);
    assert_eq!(j.read() & 0x0F, 0x0E, "ID read: P15 edge advanced to 2");
}

/// A "1" pulse in the stop-bit slot: the packet is not delivered, so the
/// command does not execute; the next packet's start resets the receiver
/// and that packet works (Pan Docs SGB_Command_Packet.md, "Transferring
/// Bits"). Pan Docs says only that the stop bit "must be" 0 ("Packet
/// format"): the discard is oracle only. Case S1 of
/// docs/rederivation/sgb-hle/capture-rom-receiver.md, run on an SGB,
/// settles it.
#[test]
fn sgb_corrupt_stop_bit_discards_packet() {
    let mut j = sgb_joypad();
    let p = mlt_req(1);
    j.write(0x00);
    j.write(0x30);
    for &byte in &p {
        for bit in 0..8 {
            j.write(if byte >> bit & 1 != 0 { 0x10 } else { 0x20 });
            j.write(0x30);
        }
    }
    j.write(0x10); // corrupt: "1" where the stop bit belongs
    j.write(0x30);
    assert_eq!(j.read(), 0xFF, "command dropped: still single player");
    // The receiver recovers: a fresh packet works.
    send_packet(&mut j, &mlt_req(1));
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFE);
}

/// A reset pulse mid-packet restarts reception: a start "will reset and
/// start the ICD2 packet receiving circuit" (Pan Docs
/// SGB_Command_Packet.md, "Transferring Bits"), so the half packet is
/// abandoned and the full MLT_REQ after it executes.
#[test]
fn sgb_reset_pulse_mid_packet_restarts() {
    let mut j = sgb_joypad();
    // Half a packet of "1" bits, then a reset and a full MLT_REQ_1.
    j.write(0x00);
    j.write(0x30);
    for _ in 0..64 {
        j.write(0x10);
        j.write(0x30);
    }
    send_packet(&mut j, &mlt_req(1));
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFE, "MLT_REQ executed cleanly after restart");
}

/// Non-SGB joypads ignore the packet protocol entirely.
#[test]
fn non_sgb_ignores_packets() {
    let mut j = Joypad::new(false);
    j.write(0x30);
    send_packet(&mut j, &mlt_req(1));
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFF);
}

// ---- SGB raw-packet tee (the ICD2 mailbox feed) ----

/// Every completed 16-byte packet is teed for the SNES-side coprocessor,
/// and the tee is a tee: MLT_REQ still executes locally.
#[test]
fn sgb_packet_tee_captures_packet_and_mlt_req_still_executes() {
    let mut j = sgb_joypad();
    let p = mlt_req(1);
    send_packet(&mut j, &p);
    assert_eq!(j.take_sgb_packet(), Some(p));
    assert_eq!(j.take_sgb_packet(), None, "queue drained");
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFE, "MLT_REQ executed despite the tee");
}

/// A multi-packet command arrives at the ICD2 one 16-byte packet at a
/// time (fullsnes "SGB Port 7000h-700Fh"), not as the assembled command.
#[test]
fn sgb_packet_tee_yields_each_packet_of_a_multi_packet_command() {
    let mut j = sgb_joypad();
    let mut p1 = [0u8; 16];
    p1[0] = 0x02; // PAL01 header claiming two packets
    let p2 = [0xA5u8; 16];
    send_packet(&mut j, &p1);
    send_packet(&mut j, &p2);
    assert_eq!(j.take_sgb_packet(), Some(p1));
    assert_eq!(j.take_sgb_packet(), Some(p2));
    assert_eq!(j.take_sgb_packet(), None);
}

/// An undrained queue (no coprocessor attached) stays bounded, dropping
/// the oldest packets.
#[test]
fn sgb_packet_queue_is_bounded_dropping_oldest() {
    let mut j = sgb_joypad();
    for i in 0..20u8 {
        // $1A has no function (fullsnes: commands $1A-$1F point to RET),
        // so flooding it has no HLE side effects.
        let mut p = [0u8; 16];
        p[0] = (0x1A << 3) | 1;
        p[1] = i;
        send_packet(&mut j, &p);
    }
    let first = j.take_sgb_packet().expect("queue non-empty");
    assert_eq!(first[1], 4, "oldest 4 of 20 dropped at the cap");
    let mut drained = 1;
    while j.take_sgb_packet().is_some() {
        drained += 1;
    }
    assert_eq!(drained, 16, "cap holds 16 packets");
}

/// A corrupt packet (a "1" pulse in stop position) is dropped wholesale —
/// it never reaches the tee.
#[test]
fn sgb_corrupt_packet_is_not_teed() {
    let mut j = sgb_joypad();
    let p = mlt_req(1);
    j.write(0x00);
    j.write(0x30);
    for &byte in &p {
        for bit in 0..8 {
            j.write(if byte >> bit & 1 != 0 { 0x10 } else { 0x20 });
            j.write(0x30);
        }
    }
    j.write(0x10); // corrupt: "1" where the stop bit belongs
    j.write(0x30);
    assert_eq!(j.take_sgb_packet(), None);
}

/// Packets pending delivery to the coprocessor survive a save state.
#[test]
fn sgb_packet_queue_round_trips_save_state() {
    let mut j = sgb_joypad();
    let p = mlt_req(1);
    send_packet(&mut j, &p);
    let mut w = crate::state::Writer::new();
    j.write_state(&mut w);
    let bytes = w.into_vec();
    let mut t = Joypad::new(false);
    let mut r = crate::state::Reader::new(&bytes);
    t.read_state(&mut r).unwrap();
    assert_eq!(t.take_sgb_packet(), Some(p));
    assert_eq!(t.take_sgb_packet(), None);
}

/// Non-SGB joypads never tee anything.
#[test]
fn non_sgb_take_packet_is_none() {
    let mut j = Joypad::new(false);
    j.write(0x30);
    send_packet(&mut j, &mlt_req(1));
    assert_eq!(j.take_sgb_packet(), None);
}

// ---- SNES-fed joypad (the ICD2 $6004-$6007 return path) ----

/// Fed pad bytes replace the local matrix lines: fullsnes "SGB Port
/// 6004h-6007h" layout, active low — high nibble Start/Select/B/A is the GB
/// button column, low nibble Down/Up/Left/Right the d-pad column.
#[test]
fn sgb_feed_replaces_matrix_lines() {
    let mut j = sgb_joypad();
    j.press(Button::Start); // the local matrix says Start held...
    j.set_sgb_feed([0xEF, 0xFF, 0xFF, 0xFF]); // ...but the SNES says "A pressed"
    j.write(0x10); // button column
    assert_eq!(j.read(), 0xDE, "A low from the feed; local Start ignored");
    j.write(0x20); // d-pad column
    assert_eq!(j.read(), 0xEF, "d-pad idle from the feed");
}

/// A fed press produces the joypad interrupt edge exactly like a real press,
/// and a fed release (rising edge) does not.
#[test]
fn sgb_feed_press_edge_raises_irq() {
    let mut j = sgb_joypad();
    j.write(0x10); // button column selected
    j.take_irq();
    j.set_sgb_feed([0xEF, 0xFF, 0xFF, 0xFF]); // A pressed
    assert_eq!(j.take_irq(), 0x10);
    j.set_sgb_feed([0xFF, 0xFF, 0xFF, 0xFF]); // released
    assert_eq!(j.take_irq(), 0);
}

/// Multiplayer: key reads serve the currently selected player's fed pad
/// (the ICD2 rotates which controller the GB sees).
#[test]
fn sgb_feed_serves_current_player() {
    let mut j = sgb_joypad();
    send_packet(&mut j, &mlt_req(1)); // two players, current = 0
    j.set_sgb_feed([0xFF, 0xFE, 0xFF, 0xFF]); // only player 2 presses Right
    // Read through the d-pad column ($20 keeps P15 high — selecting the
    // button column would edge P15 and advance the player).
    j.write(0x20);
    assert_eq!(j.read(), 0xEF, "player 1 idle");
    j.write(0x30);
    sgb_increment(&mut j); // advance to player 2
    j.write(0x20);
    assert_eq!(j.read(), 0xEE, "player 2's fed Right");
}

/// The feed is transient: a state load clears it (a live coprocessor
/// re-feeds on the next step; a plugins-less load must get the local matrix
/// back, never permanently frozen pads).
#[test]
fn sgb_feed_is_transient_across_save_state() {
    let mut j = sgb_joypad();
    j.set_sgb_feed([0xEF, 0xFF, 0xFF, 0xFF]);
    let mut w = crate::state::Writer::new();
    j.write_state(&mut w);
    let bytes = w.into_vec();
    let mut t = Joypad::new(false);
    let mut r = crate::state::Reader::new(&bytes);
    t.read_state(&mut r).unwrap();
    t.write(0x10);
    assert_eq!(t.read(), 0xDF, "loaded joypad reads the local matrix");
}

/// Feeding a non-SGB joypad is a no-op (no ICD2 exists to feed).
#[test]
fn non_sgb_feed_is_noop() {
    let mut j = Joypad::new(false);
    j.set_sgb_feed([0x00, 0x00, 0x00, 0x00]);
    j.write(0x10);
    assert_eq!(j.read(), 0xDF, "matrix still authoritative");
}

/// One SGB header packet as `boot/slopgb_sgb_boot.asm` (`SgbHandshake`)
/// builds it: command `$F1 + 2k`, then 14 header bytes, then their 8-bit
/// sum as a checksum. The `$F1` family is a single-packet command.
fn sgb_header_packet(k: u8, chunk: &[u8; 14]) -> [u8; 16] {
    let mut p = [0u8; 16];
    p[0] = 0xF1 + 2 * k;
    let mut sum = 0u8;
    for i in 0..14 {
        p[1 + i] = chunk[i];
        sum = sum.wrapping_add(chunk[i]);
    }
    p[15] = sum;
    p
}

/// The six pulse-coded command packets the slopgb SGB boot ROM transfers to
/// the SNES (the cart header at `$0104`, 84 bytes) must decode byte-exactly
/// through the real ICD2 receiver — the clean-room "handshake packet format
/// is correct" oracle. This pins the wire format the boot ROM emits: `$00`
/// reset / `$10`-`$20` data (LSB-first) / `$30` idle / `$20` stop pulses,
/// 16-byte packets, the `$F1,$F3,$F5,$F7,$F9,$FB` command sequence, and the
/// per-packet checksum — matching `SgbSendByte`/`SgbHandshake` in the asm.
#[test]
fn sgb_boot_header_handshake_decodes() {
    // 84 bytes standing in for the cart region $0104..$0158 the boot ROM
    // walks (a recognizable ramp, so a bit-order slip would be visible).
    let header: Vec<u8> = (0u8..84).collect();
    let mut j = sgb_joypad();
    for k in 0..6u8 {
        let chunk: [u8; 14] = header[k as usize * 14..k as usize * 14 + 14]
            .try_into()
            .unwrap();
        let packet = sgb_header_packet(k, &chunk);
        send_packet(&mut j, &packet);
        assert_eq!(
            j.take_sgb_command().as_deref(),
            Some(&packet[..]),
            "header packet {k} (command ${:02X}) decodes byte-exactly",
            packet[0],
        );
    }
    // Command sequence is $F1,$F3,$F5,$F7,$F9,$FB and every packet ends with
    // the checksum of its 14 payload bytes.
    let p3 = sgb_header_packet(3, &[10u8; 14]);
    assert_eq!(p3[0], 0xF7);
    assert_eq!(p3[15], 140, "checksum = 14 * 10");
}

// ---- Packet receiver: which P1 writes are events ----

/// A one-packet command with `body` after the header byte.
fn sgb_cmd(header: u8, body: &[u8]) -> [u8; 16] {
    let mut p = [0u8; 16];
    p[0] = header;
    p[1..=body.len()].copy_from_slice(body);
    p
}

/// Bits `bits` of `data`, each a pulse ($10 a 1, $20 a 0) then Space.
fn sgb_bit_range(j: &mut Joypad, data: &[u8; 16], bits: std::ops::Range<usize>) {
    for n in bits {
        let one = data[n / 8] >> (n % 8) & 1 != 0;
        j.write(if one { 0x10 } else { 0x20 });
        j.write(0x30);
    }
}

/// The data bits of `data` from bit `from` on.
fn sgb_bits(j: &mut Joypad, data: &[u8; 16], from: usize) {
    sgb_bit_range(j, data, from..128);
}

/// A packet whose start, bits `0..k` and Space are sent; the rest is the
/// caller's.
fn sgb_head(j: &mut Joypad, data: &[u8; 16], k: usize) {
    j.write(0x00);
    j.write(0x30);
    sgb_bit_range(j, data, 0..k);
}

/// Only leaving Space takes a level: Data1 straight to Data0 adds no bit
/// (probe R14), and leaving Start for a data level adds none (R17, R18).
#[test]
fn sgb_a_level_is_sampled_only_when_the_lines_leave_space() {
    let p = sgb_cmd(0xD1, &[0x5A, 0xC3, 0xFF, 0x00, 0x81]);
    let mut j = sgb_joypad();
    j.write(0x00);
    j.write(0x10); // Start -> Data1: no bit
    j.write(0x30);
    for n in 0..128 {
        if p[n / 8] >> (n % 8) & 1 != 0 {
            j.write(0x10);
            j.write(0x20); // Data1 -> Data0: no bit
        } else {
            j.write(0x20);
        }
        j.write(0x30);
    }
    j.write(0x20);
    j.write(0x30);
    assert_eq!(j.take_sgb_packet(), Some(p));
}

/// The stop slot is taken when the lines leave Space for Data0; they need
/// not come back (R16).
#[test]
fn sgb_a_stop_slot_held_low_delivers() {
    let p = sgb_cmd(0xD1, &[1, 2, 3]);
    let mut j = sgb_joypad();
    sgb_head(&mut j, &p, 128);
    j.write(0x20);
    assert_eq!(j.take_sgb_packet(), Some(p));
}

/// While receiving, Data -> Start is no restart (R19, R20): the data level
/// was the event and Start is reached without passing Space.
#[test]
fn sgb_data_to_start_during_reception_is_not_a_start() {
    let p = sgb_cmd(0xD1, &[0xFF, 0x7E]);
    let mut j = sgb_joypad();
    sgb_head(&mut j, &p, 10); // bits 0-9 of $D1 $FF
    j.write(0x10); // bit 10 = 1
    j.write(0x00);
    j.write(0x30);
    sgb_bits(&mut j, &p, 11);
    j.write(0x20);
    j.write(0x30);
    assert_eq!(j.take_sgb_packet(), Some(p));
}

/// While waiting for a start, any write that leaves both lines low is one,
/// from a data level too (R23, R24); a data level alone is not (R25).
#[test]
fn sgb_waiting_starts_on_both_lines_low_from_any_level() {
    let p = sgb_cmd(0xD1, &[9]);
    let mut j = sgb_joypad();
    j.write(0x20);
    j.write(0x00);
    j.write(0x30);
    sgb_bits(&mut j, &p, 0);
    j.write(0x20);
    j.write(0x30);
    assert_eq!(j.take_sgb_packet(), Some(p), "Data0 -> Start starts");

    j.write(0x20);
    j.write(0x30);
    sgb_bits(&mut j, &p, 0);
    j.write(0x20);
    j.write(0x30);
    assert_eq!(j.take_sgb_packet(), None, "no start, no packet");
}

/// After a stop slot, good or bad, no start is taken until the lines have
/// been back at Space: `$00` straight after the stop slot, or after another
/// low level, starts nothing; once at Space, a start from a data level is
/// taken as usual (R32).
#[test]
fn sgb_no_start_after_a_stop_slot_until_space() {
    let p = sgb_cmd(0xD1, &[7]);
    let after_stop = |stop: u8, mid: &[u8]| {
        let mut j = sgb_joypad();
        sgb_head(&mut j, &p, 128);
        j.write(stop);
        while j.take_sgb_packet().is_some() {}
        for &v in mid {
            j.write(v);
        }
        j.write(0x30);
        sgb_bits(&mut j, &p, 0);
        j.write(0x20);
        j.write(0x30);
        j.take_sgb_packet()
    };
    let held: [&[u8]; 4] = [&[0x00], &[0x10, 0x00], &[0x20, 0x00], &[0x00, 0x20, 0x00]];
    let freed: [&[u8]; 3] = [&[0x30, 0x00], &[0x30, 0x20, 0x00], &[0x00, 0x30, 0x00]];
    for stop in [0x20, 0x10] {
        for mid in held {
            assert_eq!(after_stop(stop, mid), None, "${stop:02X} then {mid:02X?}");
        }
        for mid in freed {
            assert_eq!(
                after_stop(stop, mid),
                Some(p),
                "${stop:02X} then {mid:02X?}"
            );
        }
    }
}

/// 127 bits and a 0 are 128 bits with no stop slot yet: nothing delivered
/// (R31); a start in the stop slot restarts (R21).
#[test]
fn sgb_the_stop_slot_follows_exactly_128_bits() {
    let p = sgb_cmd(0xD1, &[0x44]);
    let mut j = sgb_joypad();
    sgb_head(&mut j, &p, 127);
    j.write(0x20); // bit 127
    j.write(0x30);
    assert_eq!(j.take_sgb_packet(), None);
    j.write(0x00); // start in the stop slot
    j.write(0x30);
    sgb_bits(&mut j, &p, 0);
    j.write(0x20);
    j.write(0x30);
    assert_eq!(j.take_sgb_packet(), Some(p));
}

// ---- Command assembly (the BIOS side of the ICD2's 16-byte mailbox) ----

/// A two-packet ATTR_BLK header.
fn attr_blk_two() -> [u8; 16] {
    sgb_cmd(0x22, &[3, 7, 0x15, 1, 2, 3, 4])
}

/// The header's length counts packets: the second packet completes the
/// command whatever its byte 0 is, and the command carries both packets
/// (A01, A02, A07).
#[test]
fn sgb_a_command_runs_when_its_last_packet_arrives() {
    let mut j = sgb_joypad();
    let first = attr_blk_two();
    let second = sgb_cmd(0xF1, &[0xAA]); // not read as a header
    send_packet(&mut j, &first);
    assert_eq!(j.take_sgb_command(), None, "one of two packets");
    send_packet(&mut j, &second);
    let cmd = j.take_sgb_command().expect("complete");
    assert_eq!(&cmd[..16], &first[..]);
    assert_eq!(&cmd[16..], &second[..]);
}

/// Length 0 counts as one packet (A04).
#[test]
fn sgb_length_zero_is_one_packet() {
    let mut j = sgb_joypad();
    let p = sgb_cmd(0x00, &[0x1F]);
    send_packet(&mut j, &p);
    assert_eq!(j.take_sgb_command().as_deref(), Some(&p[..]));
}

/// A first packet whose header has bits $F1 all set is a whole command
/// (the boot ROM's six header packets, Pan Docs "Power Up Sequence"; A05);
/// other headers count by their length (A06).
#[test]
fn sgb_headers_with_f1_set_are_single_packets() {
    for h in [0xF1u8, 0xF3, 0xFB, 0xFD, 0xFF] {
        let mut j = sgb_joypad();
        send_packet(&mut j, &sgb_cmd(h, &[]));
        assert!(j.take_sgb_command().is_some(), "${h:02X} is one packet");
    }
    for h in [0xF2u8, 0xFA, 0xE3, 0xD2] {
        let mut j = sgb_joypad();
        send_packet(&mut j, &sgb_cmd(h, &[]));
        assert!(j.take_sgb_command().is_none(), "${h:02X} waits for more");
    }
}

/// A packet cut by a start, after any number of bits, or ended by a 1 in
/// the stop slot never reaches the command being assembled, which keeps
/// waiting: the next good packet completes it. The SNES side sees only
/// completed 16-byte packets (fullsnes "SGB Port 6002h", "SGB Port
/// 7000h-700Fh"), and a start resets only the ICD2's receiving circuit (Pan
/// Docs "Command Packet Transfers"). Probes A09-A17 record the oracle
/// dropping the command instead (docs/rederivation/sgb-hle.md, De-bias).
/// The start that cuts the packet is inside a command, so it is no
/// transfer start.
#[test]
fn sgb_a_malformed_packet_leaves_the_pending_command() {
    let pal = sgb_cmd(0x01, &[0x1F]);
    let completes_the_attr_blk = |j: &mut Joypad, what: &str| {
        let cmd = j.take_sgb_command().expect(what);
        assert_eq!(&cmd[..16], &attr_blk_two()[..], "{what}");
        assert_eq!(&cmd[16..], &pal[..], "{what}");
    };
    for bits in [0, 1, 64, 127, 128] {
        let mut j = sgb_joypad();
        send_packet(&mut j, &attr_blk_two());
        sgb_head(&mut j, &pal, bits);
        assert!(!j.write(0x00), "cut after {bits} bits: no transfer start");
        j.write(0x30);
        sgb_bits(&mut j, &pal, 0);
        j.write(0x20); // stop
        j.write(0x30);
        completes_the_attr_blk(&mut j, &format!("cut after {bits} bits"));
    }

    let mut j = sgb_joypad();
    send_packet(&mut j, &attr_blk_two());
    sgb_head(&mut j, &pal, 128);
    j.write(0x10); // 1 in the stop slot
    j.write(0x30);
    assert_eq!(
        j.take_sgb_command(),
        None,
        "the bad packet is not delivered"
    );
    send_packet(&mut j, &pal);
    completes_the_attr_blk(&mut j, "after a bad stop");
}

/// The player-count field is byte 1 AND 3 (M10-M13), and an MLT_REQ of
/// length 2 waits for its second packet (M14).
#[test]
fn sgb_mlt_req_mode_is_byte_1_and_3() {
    let mut j = sgb_joypad();
    send_packet(&mut j, &mlt_req(0x07));
    assert_eq!(j.read(), 0xFF);
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFE, "7 AND 3 = four players");
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFD);

    let mut j = sgb_joypad();
    send_packet(&mut j, &sgb_cmd(0x8A, &[1]));
    sgb_increment(&mut j);
    assert_eq!(j.read(), 0xFF, "still one player");
}

/// The debugger's "SGB transfer start" edge: the start of a command's
/// first packet, not of its later packets.
#[test]
fn sgb_transfer_start_is_a_commands_first_start() {
    let mut j = sgb_joypad();
    assert!(j.write(0x00), "first packet's start");
    j.write(0x30);
    sgb_bits(&mut j, &attr_blk_two(), 0);
    j.write(0x20);
    j.write(0x30);
    assert!(!j.write(0x00), "second packet's start");
}

// ---- Save state: the port's stream layout ----

fn round_trip(j: &Joypad, version: u16) -> Joypad {
    let mut w = crate::state::Writer::new();
    j.write_state(&mut w);
    let bytes = w.into_vec();
    let mut t = Joypad::new(false);
    let mut r = crate::state::Reader::new(&bytes);
    r.set_version(version);
    t.read_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "the whole portion read");
    t
}

/// A command half assembled, a packet half received and the player state
/// survive a save state.
#[test]
fn sgb_port_state_round_trips_mid_command_and_mid_packet() {
    let mut j = sgb_joypad();
    send_packet(&mut j, &mlt_req(3));
    sgb_increment(&mut j);
    while j.take_sgb_packet().is_some() {}
    let first = attr_blk_two();
    let second = sgb_cmd(0x0B, &[0x5A, 0x77]);
    send_packet(&mut j, &first);
    sgb_head(&mut j, &second, 37);
    let mut t = round_trip(&j, u16::MAX);
    assert_eq!(t.read(), j.read(), "same player in four-player mode");
    sgb_bits(&mut t, &second, 37);
    t.write(0x20);
    t.write(0x30);
    let cmd = t.take_sgb_command().expect("completed after the load");
    assert_eq!((&cmd[..16], &cmd[16..]), (&first[..], &second[..]));
}

/// The third byte after the bit index is the receiver's latch: 0 (held)
/// straight after a stop slot with the lines still low, as the oracle saves
/// it (R33), so a loaded state still ignores a start there.
#[test]
fn sgb_port_state_keeps_the_receivers_hold() {
    let p = sgb_cmd(0xD1, &[7]);
    let mut j = sgb_joypad();
    sgb_head(&mut j, &p, 128);
    j.write(0x20);
    let mut w = crate::state::Writer::new();
    j.write_state(&mut w);
    assert_eq!(w.into_vec()[5 + 112 + 2..][..3], [0, 0, 0]);
    let mut t = round_trip(&j, u16::MAX);
    while t.take_sgb_packet().is_some() {}
    t.write(0x00);
    t.write(0x30);
    sgb_bits(&mut t, &p, 0);
    t.write(0x20);
    assert_eq!(t.take_sgb_packet(), None, "no start before Space");
}

/// The stream layout, written by hand: a 112-byte command buffer holding
/// the assembled packets and then the packet being received, its bit index
/// (u16), two unused bytes, the receiver's latch (1 free), receiving, waiting for
/// the stop slot, the player count (1-4), the player, then (from v8) the
/// mailbox count and packets.
#[test]
fn sgb_port_reads_the_stream_layout() {
    let first = attr_blk_two();
    let mut s = vec![0u8; 112];
    s[..16].copy_from_slice(&first);
    s[16] = 0b101; // three bits of the second packet
    s.extend_from_slice(&(128u16 + 3).to_le_bytes());
    s.extend_from_slice(&[0, 0, 1, 1, 0, 3, 2]); // receiving; mode 2, player 2
    let mut bytes = vec![0x30, 0x0F, 0x0F, 0, 1]; // select, matrix, irq, port present
    bytes.extend_from_slice(&s);
    let mut j = Joypad::new(false);
    let mut r = crate::state::Reader::new(&bytes);
    r.set_version(7);
    j.read_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    assert_eq!(j.read(), 0xFD, "mode 2, player 2: ID $D");
    let second = sgb_cmd(0x05, &[0x11]);
    sgb_bits(&mut j, &second, 3);
    j.write(0x20);
    j.write(0x30);
    let cmd = j.take_sgb_command().expect("completed");
    assert_eq!(&cmd[..16], &first[..]);
    assert_eq!(&cmd[16..], &second[..]);
}

/// A stream whose counts cannot be a port's is an error, not a panic.
#[test]
fn sgb_port_rejects_a_corrupt_stream() {
    for (index, count) in [(7u16 * 128, 1u8), (0, 0), (0, 5)] {
        let mut bytes = vec![0x30, 0x0F, 0x0F, 0, 1];
        bytes.extend_from_slice(&[0; 112]);
        bytes.extend_from_slice(&index.to_le_bytes());
        bytes.extend_from_slice(&[0, 0, 1, 0, 0, count, 0, 0]);
        let mut j = Joypad::new(false);
        let mut r = crate::state::Reader::new(&bytes);
        assert!(
            j.read_state(&mut r).is_err(),
            "index {index}, count {count}"
        );
    }
}
