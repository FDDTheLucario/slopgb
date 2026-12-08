// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — irq tests (split for file size).

use super::*;

/// A timer IF committed in the second half of an M-cycle is readable and
/// `pending()`-visible in that cycle, but the halt wake misses it until the
/// next cycle, on every model (gambatte tima/tc*_irq_*; wilbertpol timer_if
/// rounds 5/6 vs 3/4).
#[test]
fn halt_wake_misses_late_timer_if_for_one_cycle() {
    for model in [Model::Dmg, Model::Cgb, Model::Agb] {
        let mut b = ic(model);
        arm_late_timer_irq(&mut b);
        ticks(&mut b, 5); // cycle 5 = the reload + IF commit cycle
        assert_eq!(b.read_no_tick(0xFF0F) & 0x04, 0x04, "{model:?}: IF read");
        assert_eq!(b.pending(), 0x04, "{model:?}: running-CPU sampling");
        assert_eq!(b.pending_halt_wake(), 0, "{model:?}: halt wake misses it");
        b.tick();
        assert_eq!(b.pending_halt_wake(), 0x04, "{model:?}: visible next cycle");
    }
}

/// Non-timer IF bits stay live for the halt wake (mooneye intr_2_0_timing).
#[test]
fn halt_wake_sees_non_timer_if_in_the_same_cycle() {
    for model in [Model::Dmg, Model::Cgb] {
        let mut b = ic(model);
        b.ie = 0x01;
        b.write(0xFF0F, 0x01); // bit lands during this M-cycle
        assert_eq!(b.pending_halt_wake(), 0x01, "{model:?}");
    }
}

/// The mode-0 STAT rise is readable and dispatch-visible within its own
/// M-cycle for every phase, but the halt wake misses a rise committed in
/// the cycle's second half (PPU dots 3-4) for one M-cycle. With the LCD
/// enabled at an M-cycle boundary the rise dot is 254 + SCX%8 on line 1:
/// SCX=0 is in the first half, SCX=1 in the second (mooneye
/// hblank_ly_scx_timing-GS, gbmicrotest int_hblank_halt_scx0-7).
#[test]
fn m0_rise_second_half_wakes_halt_a_cycle_later() {
    for (scx, late) in [(0u8, false), (1, true)] {
        let mut b = ic(Model::Dmg);
        b.ie = 0x02;
        b.write(0xFF43, scx);
        b.write(0xFF41, 0x08); // hblank STAT source
        b.write(0xFF40, 0x91);
        // Line 1 starts at dot 452 (the enable line is 4 dots
        // short); its mode-0 rise lands at 452 + 254 + SCX%8.
        let rise = 452 + 254 + u32::from(scx);
        // Run whole M-cycles up to the one containing the rise,
        // then drop the enable line's own rise from IF.
        ticks(&mut b, rise.div_ceil(4) - 1);
        b.intf = 0;
        assert_eq!(b.pending(), 0, "scx {scx}: not risen yet");
        b.tick();
        assert_eq!(b.pending(), 0x02, "scx {scx}: dispatch-visible");
        assert_eq!(
            b.pending_halt_wake(),
            if late { 0 } else { 0x02 },
            "scx {scx}: halt-wake view"
        );
        b.tick();
        assert_eq!(b.pending_halt_wake(), 0x02, "scx {scx}: next cycle");
    }
}

/// A halted CGB does not wake in the M-cycle the mode-0 rise lands in,
/// wherever SCX puts it (gambatte `halt/m0int_m0stat_scx{2,3,4,5}_{1,2,3}`;
/// wilbertpol `hblank_ly_scx_timing-C`).
#[test]
fn cgb_halt_wake_misses_a_mode0_rise_in_its_own_cycle() {
    for scx in 0..8u8 {
        let mut b = ic(Model::Cgb);
        b.ie = 0x02;
        b.write(0xFF43, scx);
        b.write(0xFF41, 0x08); // hblank STAT source
        b.write(0xFF40, 0x91);
        // Skip the LCD-on line, then run to line 1's mode-0 rise.
        ticks(&mut b, 120);
        b.intf = 0;
        let mut fired = false;
        for _ in 0..114 {
            b.tick();
            if b.pending() == 0x02 {
                fired = true;
                break;
            }
        }
        assert!(fired, "scx {scx}: mode-0 rise");
        assert_eq!(b.pending_halt_wake(), 0, "scx {scx}: not in its own cycle");
        b.tick();
        assert_eq!(b.pending_halt_wake(), 0x02, "scx {scx}: next cycle");
    }
}

/// A DMG LYC rise wakes a halt in its own M-cycle: no half-cycle mask holds
/// it back.
#[test]
fn dmg_lyc_rise_is_never_halt_masked() {
    let mut b = ic(Model::Dmg);
    b.ie = 0x02;
    b.write(0xFF45, 1);
    b.write(0xFF41, 0x40);
    b.write(0xFF40, 0x91);
    for _ in 0..20_000 {
        b.intf = 0;
        b.tick();
        if b.pending() == 0x02 {
            break;
        }
    }
    assert_eq!(b.pending_halt_wake(), 0x02, "DMG LYC rise is never masked");
}

/// A timer reload IF committing in the tick right after the acknowledge
/// survives on DMG and is consumed on CGB/AGB; two ticks out it survives
/// everywhere. The TMA reload itself always happens (gambatte
/// tima/tc00_irq_late_retrigger_{2,3}).
#[test]
fn dispatch_ack_consumes_next_tick_timer_set_on_cgb_only() {
    for (model, gap, expect) in [
        (Model::Dmg, 1, 0x04),
        (Model::Sgb, 1, 0x04),
        (Model::Cgb, 1, 0x00),
        (Model::Agb, 1, 0x00),
        (Model::Dmg, 2, 0x04),
        (Model::Cgb, 2, 0x04),
    ] {
        let mut b = ic(model);
        arm_late_timer_irq(&mut b);
        // The overflow is armed by tick 4 and the reload + IF commit one
        // tick later, so acking `gap` ticks before that puts the set in the
        // `gap`-th tick after the acknowledge.
        ticks(&mut b, 5 - gap);
        b.ack(2);
        ticks(&mut b, gap);
        assert_eq!(b.read_no_tick(0xFF0F) & 0x04, expect, "{model:?} gap {gap}");
        assert_eq!(
            b.timer.read(0xFF05),
            b.timer.read(0xFF06),
            "{model:?}: reload"
        );
    }
}

/// Serial transfer-complete IF: CGB consumes the set due in the tick after
/// the acknowledge, DMG consumes nothing (gambatte
/// serial/start_wait_trigger_int8_read_if_2).
#[test]
fn dispatch_ack_consumes_serial_set_on_cgb() {
    // Completion (8th shift) at div 4096 = machine tick 1024.
    for (model, gap, expect) in [
        (Model::Dmg, 1, 0x08),
        (Model::Cgb, 1, 0x00),
        (Model::Dmg, 2, 0x08),
        (Model::Cgb, 2, 0x08),
    ] {
        let mut b = ic(model);
        b.serial.write(0xFF01, 0x00);
        b.serial.write(0xFF02, 0x81);
        ticks(&mut b, 1024 - gap);
        b.ack(3);
        ticks(&mut b, gap);
        assert_eq!(b.read_no_tick(0xFF0F) & 0x08, expect, "{model:?} gap {gap}");
        assert_eq!(
            b.serial.read(0xFF02) & 0x80,
            0,
            "{model:?}: transfer still ends"
        );
    }
}

/// The ack only consumes the *acked* source: a timer ack does not swallow a
/// serial set.
#[test]
fn dispatch_ack_consumes_only_the_acked_source() {
    let mut b = ic(Model::Cgb);
    b.serial.write(0xFF02, 0x81);
    ticks(&mut b, 1023);
    b.ack(2); // timer ack, serial completion due next tick
    ticks(&mut b, 1);
    assert_eq!(b.read_no_tick(0xFF0F) & 0x08, 0x08);
}

/// A single-speed vblank rise is consumed only by an acknowledge one cycle
/// before it, never two (gambatte m2int_m2irq_late_retrigger_1,
/// irq_precedence/late_m0irq_retrigger_scx1_1,
/// `m1/lycint_vblankirq_late_retrigger_2`).
#[test]
fn dispatch_ack_does_not_reach_single_speed_line_anchored_rises() {
    for model in [Model::Dmg, Model::Cgb] {
        // Find the tick of the first vblank IF after an LCD enable
        // (per model: the CGB line timeline may shift it).
        let rise = {
            let mut b = ic(model);
            b.write_no_tick(0xFF40, 0x91);
            let mut n = 0;
            while b.read_no_tick(0xFF0F) & 0x01 == 0 {
                b.tick();
                n += 1;
            }
            n
        };
        for gap in [1, 2] {
            let mut b = ic(model);
            b.write_no_tick(0xFF40, 0x91);
            ticks(&mut b, rise - gap);
            b.ack(0);
            ticks(&mut b, gap);
            // A gap-1 acknowledge reaches the rise on both models; gap 2 is a
            // whole cycle further out and the IF is kept.
            let expect = if gap == 1 { 0 } else { 0x01 };
            assert_eq!(b.read_no_tick(0xFF0F) & 0x01, expect, "{model:?} gap {gap}");
        }
    }
}

#[test]
fn access_observes_state_after_the_cycles_tick() {
    let mut b = ic(Model::Dmg);
    // TAC = freq 01 (DIV bit 3, every 16 T). Write cycle: div 0 -> 4.
    b.write(0xFF07, 0x05);
    b.tick(); // div 8
    assert_eq!(b.read(0xFF05), 0, "read cycle: div 12, no edge yet");
    // This read's own tick takes div to 16 — the bit-3 falling edge
    // clocks TIMA *before* the access observes it.
    assert_eq!(b.read(0xFF05), 1);
}

#[test]
fn timer_overflow_requests_if_bit2() {
    let mut b = ic(Model::Dmg);
    b.write(0xFF05, 0xFF);
    b.write(0xFF07, 0x05);
    ticks(&mut b, 8);
    assert_eq!(b.read(0xFF0F) & 0x04, 0x04);
}

#[test]
fn joypad_press_requests_if_bit4() {
    let mut b = ic(Model::Dmg);
    b.write(0xFF00, 0x10); // select the button column
    b.joypad_mut().press(crate::joypad::Button::Start);
    b.tick();
    assert_eq!(b.read(0xFF0F) & 0x10, 0x10);
    assert_eq!(b.read(0xFF00), 0xD7);
}

/// The joypad flag is clocked on the divider's edge, as the timer and serial
/// flags are (DMG-CPU-B sheet 2: `BATU`, `ACEF`, `AGEM`, `APUG`, `ASOK` on
/// the 1 MHz clock): the halted check misses it in the M-cycle it is set in,
/// and on the CGB family an acknowledge consumes its re-set in the M-cycle
/// after the acknowledge, as it does theirs. No row times it
/// (docs/rederivation/interrupts-halt-stop.md "De-bias", item 11).
#[test]
fn joypad_flag_is_set_on_the_divider_edge() {
    for (model, survives) in [(Model::Dmg, 0x10), (Model::Cgb, 0x00)] {
        let mut b = ic(model);
        b.ie = 0x10;
        b.write(0xFF00, 0x10);
        b.joypad_mut().press(crate::joypad::Button::Start);
        b.tick();
        assert_eq!(b.pending(), 0x10, "{model:?}");
        assert_eq!(b.pending_halt_wake(), 0, "{model:?}: missed when set");
        b.tick();
        assert_eq!(b.pending_halt_wake(), 0x10, "{model:?}: next M-cycle");

        let mut b = ic(model);
        b.write(0xFF00, 0x10);
        b.ack(4);
        b.joypad_mut().press(crate::joypad::Button::Start);
        b.tick();
        assert_eq!(b.read_no_tick(0xFF0F) & 0x10, survives, "{model:?}: ack");
    }
}

#[test]
fn vblank_requests_if_bit0() {
    let mut b = ic(Model::Dmg);
    b.write(0xFF40, 0x91);
    // 145 lines is comfortably past the vblank IF at 144:4.
    ticks(&mut b, 145 * 114);
    assert_eq!(b.read(0xFF0F) & 0x01, 0x01);
}

#[test]
fn serial_transfer_requests_if_bit3() {
    let mut b = ic(Model::Dmg);
    b.write(0xFF02, 0x81);
    ticks(&mut b, 8 * 128 + 2);
    assert_eq!(b.read(0xFF0F) & 0x08, 0x08);
    assert_eq!(b.read(0xFF01), 0xFF);
}
