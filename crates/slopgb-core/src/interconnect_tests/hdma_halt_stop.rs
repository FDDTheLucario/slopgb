// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — the VRAM DMA request latch around HALT and STOP
//! (docs/rederivation/vram-dma.md, "Analysis: task 2"). The latch ticks once
//! per M-cycle the CPU clock runs, at the M-cycle's start; in this emulator that
//! is the end of the M-cycle's `tick_machine`, where the PPU's dot counter
//! reads the line clock `p` less 2 (single speed) or 1 (double speed): the
//! instant `b` of the specification. These tests name M-cycles by that dot.

use super::hdma::lcd_on_grid;
use super::*;

/// Dots per M-cycle at the current speed.
fn mcycle_dots(b: &Interconnect) -> u16 {
    if b.double_speed { 2 } else { 4 }
}

/// The scan position one M-cycle before `(line, dot)`, on a full-length line.
fn one_mcycle_before(b: &Interconnect, line: u8, dot: u16) -> (u8, u16) {
    let m = mcycle_dots(b);
    if dot >= m {
        (line, dot - m)
    } else {
        (line.checked_sub(1).unwrap_or(153), 456 - m + dot)
    }
}

/// Run M-cycles until the next one's tick lands on `(line, dot)`: serviced
/// opcode fetches while `serve`, gated halted M-cycles otherwise.
fn run_to_tick(b: &mut Interconnect, line: u8, dot: u16, serve: bool) {
    let before = one_mcycle_before(b, line, dot);
    let mut guard = 0;
    while b.ppu.scan_pos() != before {
        b.tick();
        if serve {
            b.run_dma();
        }
        guard += 1;
        assert!(guard < 200_000, "line {line} dot {dot} never reached");
    }
}

/// A CGB machine with the LCD on at `scx`, a source of 32 bytes `$40..` at
/// `C000` and the destination `8000`.
fn armed_grid(ds: bool, scx: u8) -> Interconnect {
    let mut b = lcd_on_grid(ds, scx);
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b
}

/// HALT's prefetch M-cycle, then the gate.
fn halt_prefetch(b: &mut Interconnect) {
    b.tick();
    b.set_cpu_halted(true);
}

/// The halted M-cycle that observes the wake, then the wake in the CPU's
/// order: the held-prefetch question, the gate released, the service.
fn wake(b: &mut Interconnect) -> bool {
    b.tick();
    let held = b.halt_prefetch_held();
    b.set_cpu_halted(false);
    b.run_dma();
    held
}

/// The level holds through the tick at the next line's dot 0 and is gone at
/// dot 1, on lines 1-144; line 0 after line 153 has none
/// (`hdma_late_m0halt_lcdoffset3_{1,2}`: prefetch ticks at dots 453 / 1;
/// `hdma_late_m0halt_ds_lcdoffset1_{1,2}`: 455 / 1;
/// `hdma_late_enable_lcdoffset3_2`: the arm commits at the tick at dot 1).
#[test]
fn hblank_level_holds_through_the_next_lines_dot_0() {
    let mut b = lcd_on_grid(false, 0);
    for _ in 0..2 * 456 * 160 {
        b.ppu.tick_half();
        if !b.ppu.dot_completed() {
            continue;
        }
        let (line, dot) = b.ppu.scan_pos();
        match dot {
            0 => assert_eq!(
                b.vram_dma_level_now(),
                (1..=144).contains(&line),
                "line {line} dot 0"
            ),
            1 => assert!(!b.vram_dma_level_now(), "line {line} dot 1"),
            _ => {}
        }
    }
}

/// HALT's prefetch ticks: one at the next line's dot 0 still sees the HBlank,
/// so the latch holds 1 through the halt and a wake inside a later HBlank
/// requests nothing; one M-cycle later the level is gone and the wake
/// requests (`hdma_late_m0halt_{1,2}`, `_ds_{1,2}`: `00` / `FF`).
#[test]
fn halt_prefetch_on_the_next_lines_dot_0_still_sees_the_hblank() {
    for ds in [false, true] {
        let step = if ds { 2 } else { 4 };
        for (pf_dot, want) in [(0, 0x00), (step, 0xFF)] {
            let mut b = armed_grid(ds, 0);
            run_to_tick(&mut b, 1, 140, true);
            b.write(0xFF55, 0x81);
            run_to_tick(&mut b, 2, pf_dot, true);
            assert_eq!(b.debug_read(0xFF55), 0x00, "line 1's block");
            halt_prefetch(&mut b);
            run_to_tick(&mut b, 2, 300, false);
            assert!(!wake(&mut b));
            assert_eq!(b.debug_read(0xFF55), want, "ds {ds}, prefetch at {pf_dot}");
        }
    }
}

/// The first M-cycle after a wake ticks at its own start: at the next line's
/// dot 0 it still sees the HBlank the halt slept through and requests; one
/// M-cycle later it does not (`hdma_late_m0unhalt_{2,1}`, `_ds_{2,1}`:
/// `FF` / `00`).
#[test]
fn wake_on_the_next_lines_dot_0_still_sees_the_hblank() {
    for ds in [false, true] {
        let step = if ds { 2 } else { 4 };
        for (wake_dot, want) in [(0, 0xFF), (step, 0x00)] {
            let mut b = armed_grid(ds, 0);
            run_to_tick(&mut b, 1, 144, true);
            b.write(0xFF55, 0x80);
            halt_prefetch(&mut b);
            run_to_tick(&mut b, 2, wake_dot, false);
            assert!(!wake(&mut b));
            assert_eq!(b.debug_read(0xFF55), want, "ds {ds}, wake at {wake_dot}");
        }
    }
}

/// A halt that began inside the HBlank holds the latch at 1: a wake whose
/// first tick comes before the next line's rise clears it and the rise
/// requests; one whose first tick is on the rise requests nothing on that line
/// (`hdma_m0halt_late_m3unhalt_scx1_{1,2}`: first cycle sampled 254 / 258,
/// `FF` / `00`).
#[test]
fn wake_on_the_rise_after_a_halt_inside_the_hblank_requests_nothing() {
    for (wake_dot, want) in [(252, 0xFF), (256, 0x00)] {
        let mut b = armed_grid(false, 1);
        run_to_tick(&mut b, 1, 332, true);
        b.write(0xFF55, 0x81);
        run_to_tick(&mut b, 1, 392, true);
        assert_eq!(b.debug_read(0xFF55), 0x00, "the arm inside the level");
        halt_prefetch(&mut b);
        run_to_tick(&mut b, 2, wake_dot, false);
        assert!(!wake(&mut b));
        run_to_tick(&mut b, 2, 400, true);
        assert_eq!(b.debug_read(0xFF55), want, "wake at {wake_dot}");
    }
}

/// A rise first seen by HALT's prefetch latches a request that the stopped
/// clock holds; on the wake it is served after the wake's M-cycle in eight
/// copy M-cycles with no trailing one (`hdma_late_m3halt_m2unhalt_scx1_{1,2}`:
/// prefetch sampled 254 / 258, `00` / `FF`; `_ly_scx1_{3,4}`: nine M-cycles
/// with the wake's own).
#[test]
fn a_request_latched_by_halts_prefetch_is_served_in_eight_on_the_wake() {
    for (pf_dot, held) in [(252, false), (256, true)] {
        let mut b = armed_grid(false, 1);
        run_to_tick(&mut b, 1, 200, true);
        b.write(0xFF55, 0x80);
        run_to_tick(&mut b, 1, pf_dot, true);
        halt_prefetch(&mut b);
        run_to_tick(&mut b, 2, 68, false);
        b.tick();
        assert_eq!(b.halt_prefetch_held(), held, "prefetch at {pf_dot}");
        b.set_cpu_halted(false);
        let before = b.cycles;
        b.run_dma();
        let (mcycles, ff55) = if held { (8, 0xFF) } else { (0, 0x00) };
        assert_eq!(b.cycles - before, mcycles * 4, "prefetch at {pf_dot}");
        assert_eq!(b.debug_read(0xFF55), ff55, "prefetch at {pf_dot}");
    }
}

/// A level that rises while a block copies requests nothing and still sets the
/// latch: the held block's last copy M-cycle starting on the rise leaves the
/// line without a block, a copy that ends on it lets the next fetch's tick
/// request (`hdma_transition_halt_late_unhalt_scx1_{1,2}`: `00` / `FF`).
#[test]
fn a_rise_during_a_blocks_copy_requests_nothing() {
    for (wake_dot, want) in [(224, 0x00), (220, 0xFF)] {
        let mut b = armed_grid(false, 1);
        run_to_tick(&mut b, 1, 200, true);
        b.write(0xFF55, 0x81);
        run_to_tick(&mut b, 1, 256, true);
        halt_prefetch(&mut b);
        run_to_tick(&mut b, 2, wake_dot, false);
        assert!(wake(&mut b), "the prefetch latched the request");
        assert_eq!(b.debug_read(0xFF55), 0x00);
        run_to_tick(&mut b, 2, 400, true);
        assert_eq!(b.debug_read(0xFF55), want, "wake at {wake_dot}");
    }
}

/// Oracle only (probe `nonheld_halt`): after a HALT that does not hold, a rise
/// at the tick of the M-cycle after its prefetch sets the latch without a
/// request; one tick later the rise requests as usual
/// (`hdma_late_if_and_ie_halt_1` ends before it; a CGB run reading `80FA`
/// again two M-cycles later would settle it).
#[test]
fn a_rise_right_after_an_unheld_halts_prefetch_requests_nothing() {
    for (pf_dot, want) in [(252, 0x00), (248, 0xFF)] {
        let mut b = armed_grid(false, 1);
        run_to_tick(&mut b, 1, 200, true);
        b.write(0xFF55, 0x80);
        run_to_tick(&mut b, 1, pf_dot, true);
        b.vram_dma_halt_not_taken();
        run_to_tick(&mut b, 1, 400, true);
        assert_eq!(b.debug_read(0xFF55), want, "prefetch at {pf_dot}");
    }
}

/// The speed-switch pause ends without a tick: the first M-cycle after it
/// ticks at its own start (`hdma_m3speedchange_late_m0wakeup_2`: the level is
/// still up where the pause ends and gone at that M-cycle's start, `00`),
/// while a HALT wake ticks at once, its M-cycle having run gated.
#[test]
fn the_first_mcycle_after_the_pause_ticks_at_its_own_start() {
    for halt_wake in [false, true] {
        let mut b = ic_cgb_mode(); // LCD off: the level is up
        fill_wram(&mut b, 0xC000, 0x40, 0x10);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.engage_halt_gate(true);
        b.write(0xFF55, 0x80); // armed while the clock is stopped: no tick
        b.engage_halt_gate(false);
        b.vram_dma_unhalt(halt_wake);
        b.run_dma();
        let want = if halt_wake { 0xFF } else { 0x00 };
        assert_eq!(b.debug_read(0xFF55), want, "halt wake {halt_wake}");
        b.tick();
        b.run_dma();
        assert_eq!(b.debug_read(0xFF55), 0xFF);
    }
}

/// STOP entering double speed with a rise first seen by its operand M-cycle:
/// the operand is kept to run as an opcode, the block is copied inside the
/// pause at no cost to it, and the transfer ends with bit 7 set and the
/// length kept (`hdma_late_m3speedchange_hdma5_scx1_{1,2}`: `00` / `80`;
/// `hdma_transition_speedchange_hdmalen01_hdma5_scx1`: `81`;
/// `_hdmalen01_hdmadst10_scx1`: no later block). All 16 bytes: oracle only
/// (probe `stop_enter_bytes`).
#[test]
fn stop_entering_double_speed_copies_the_operand_cycles_block_in_the_pause() {
    for (f_dot, ff55, kept, after) in [
        (248, 0x80, false, 0x00),
        (252, 0x80, true, 0x80),
        (252, 0x81, true, 0x81),
    ] {
        let run = |arm: bool| {
            let mut b = armed_grid(false, 1);
            b.write(0xFF4D, 0x01);
            run_to_tick(&mut b, 1, 200, true);
            if arm {
                b.write(0xFF55, ff55);
            } else {
                b.tick();
            }
            run_to_tick(&mut b, 1, f_dot, true);
            let _ = b.fetch(0x0100);
            b.run_dma();
            let start = b.cycles;
            assert!(b.stop(0x0101, false));
            let spent = b.cycles - start;
            (b, spent)
        };
        let (mut b, spent) = run(true);
        assert_eq!(spent, run(false).1, "the copy costs the switch nothing");
        assert_eq!(b.stop_operand_kept().is_some(), kept, "STOP at {f_dot}");
        assert_eq!(b.debug_read(0xFF55), after, "STOP at {f_dot}");
        if kept {
            assert_eq!(b.peek_no_io(0x8000), 0x40);
            assert_eq!(b.peek_no_io(0x800F), 0x4F);
            let (line, _) = b.ppu.scan_pos();
            run_to_tick(&mut b, line + 2, 0, true);
            assert_eq!(b.debug_read(0xFF55), after, "no later block");
            assert_eq!(b.peek_no_io(0x8010), 0x00, "no later block");
        }
    }
}

/// STOP leaving double speed with a rise first seen by its operand M-cycle:
/// the operand is kept, and after the pause and the operand's own M-cycle the
/// block takes eight single-speed copy M-cycles with no trailing one and
/// counts as any block (`hdma_late_m3speedchange_hdma5_scx1_ds_{1,2}`: `00` /
/// `FF`; the switch 36 dots longer).
#[test]
fn stop_leaving_double_speed_serves_the_operand_cycles_block_after_the_pause() {
    for (f_dot, kept) in [(252, false), (254, true)] {
        let mut b = armed_grid(true, 1);
        b.write(0xFF4D, 0x01);
        run_to_tick(&mut b, 1, 200, true);
        b.write(0xFF55, 0x80);
        run_to_tick(&mut b, 1, f_dot, true);
        let _ = b.fetch(0x0100);
        b.run_dma();
        assert!(b.stop(0x0101, false));
        assert!(!b.double_speed);
        assert_eq!(b.stop_operand_kept().is_some(), kept, "STOP at {f_dot}");
        if kept {
            b.tick();
            let before = b.cycles;
            b.run_dma();
            assert_eq!(b.cycles - before, 32);
            assert_eq!(b.debug_read(0xFF55), 0xFF);
            assert_eq!(b.peek_no_io(0x800F), 0x4F);
        } else {
            assert_eq!(b.debug_read(0xFF55), 0x00);
        }
    }
}

/// Oracle only (the VRAM DMA fuzz programs of docs/rederivation/vram-dma.md,
/// task 4): a pause that carries a kept block runs the block's 17 M-cycles even
/// when IE & IF would end it at once, and the transfer has ended when it does.
#[test]
fn the_pause_runs_through_a_kept_blocks_copy() {
    let run = |arm: bool| {
        let mut b = armed_grid(false, 1);
        b.write(0xFF4D, 0x01);
        run_to_tick(&mut b, 1, 200, true);
        if arm {
            b.write(0xFF55, 0x81);
        } else {
            b.tick();
        }
        b.write(0xFFFF, 0x04);
        b.write(0xFF0F, 0x04); // pending once the clock has stopped
        run_to_tick(&mut b, 1, 252, true);
        let _ = b.fetch(0x0100);
        b.run_dma();
        let start = b.cycles;
        assert!(b.stop(0x0101, false));
        (b, start)
    };
    let (mut b, start) = run(true);
    let (idle, idle_start) = run(false);
    assert_eq!(
        (b.cycles - start) - (idle.cycles - idle_start),
        17 * 2,
        "16 copy M-cycles and the trailing one, double speed"
    );
    assert!(b.stop_operand_kept().is_some());
    assert_eq!(b.debug_read(0xFF55), 0x81, "ended, the length kept");
    assert_eq!(b.peek_no_io(0x800F), 0x4F);
}

/// Oracle only (the VRAM DMA fuzz programs of docs/rederivation/vram-dma.md,
/// task 4): STOP's operand M-cycle out of double speed does not see the level
/// on the next line's first dot, where every other tick does: a fetch on dot
/// 452 of the line whose block was taken leaves the latch at 1, one on dot 454
/// leaves it at 0.
#[test]
fn the_operand_tick_out_of_double_speed_misses_the_next_lines_first_dot() {
    for (f_dot, latched) in [(452, true), (454, false)] {
        let mut b = armed_grid(true, 0);
        b.write(0xFF4D, 0x01);
        run_to_tick(&mut b, 1, 200, true);
        b.write(0xFF55, 0x81);
        run_to_tick(&mut b, 1, f_dot, true);
        assert_eq!(b.debug_read(0xFF55), 0x00, "the line's block");
        let _ = b.fetch(0x0100);
        b.run_dma();
        assert!(b.stop(0x0101, false));
        assert_eq!(b.vram_dma.seen, latched, "STOP fetch on dot {f_dot}");
    }
}

/// With the LCD off the level is up everywhere, the operand tick out of double
/// speed included: the latch stays at 1 and nothing is kept (the first-dot
/// exception above is a line-clock position, which an LCD that is off does
/// not have).
#[test]
fn the_operand_tick_out_of_double_speed_sees_the_level_with_the_lcd_off() {
    let mut b = ic_cgb_mode();
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, true));
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x81);
    b.tick();
    b.run_dma();
    assert_eq!(b.debug_read(0xFF55), 0x00, "the arm's block");
    b.write(0xFF4D, 0x01);
    let _ = b.fetch(0x0100);
    b.run_dma();
    assert!(b.stop(0x0101, false));
    assert!(b.vram_dma.seen);
    assert_eq!(b.stop_operand_kept(), None);
}
