// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — speed tests (split for file size).

use super::*;

#[test]
fn key1_speed_switch_via_stop() {
    // Register semantics only: `interrupt_pending = true` takes the
    // instantaneous-switch path (SameBoy gates the pause and the
    // skipped-byte read on !interrupt_pending), keeping the pause
    // machinery out of this test (covered separately below).
    let mut b = ic_cgb_mode();
    assert_eq!(b.read(0xFF4D), 0x7E);
    assert!(!b.stop(0x0000, true), "not armed: deep stop");
    b.write(0xFF4D, 0xFF);
    assert_eq!(b.read(0xFF4D), 0x7F);
    ticks(&mut b, 100);
    assert!(b.stop(0x0000, true), "armed: switch performed");
    assert_eq!(b.read(0xFF4D), 0xFE, "double speed, no longer armed");
    assert_eq!(b.read(0xFF04), 0x00, "STOP reset DIV");
    // Switch back.
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, true));
    assert_eq!(b.read(0xFF4D), 0x7E);
}

/// With IE & IF pending an armed switch is instantaneous — no
/// skipped-byte read, no pause (SameBoy sm83_cpu.c stop() gates both
/// on !interrupt_pending; age caution/spsw-interrupts).
#[test]
fn speed_switch_with_pending_interrupt_takes_no_time() {
    let mut b = ic_cgb_mode();
    b.write(0xFF4D, 0x01);
    let c0 = b.cycles();
    assert!(b.stop(0x0000, true));
    assert_eq!(b.cycles() - c0, 0);
    assert_eq!(b.read(0xFF4D), 0xFE);
}

#[test]
fn stop_resets_div_on_dmg() {
    let mut b = ic(Model::Dmg);
    ticks(&mut b, 100);
    assert_ne!(b.read(0xFF04), 0);
    assert!(!b.stop(0x0000, true));
    assert_eq!(b.read(0xFF04), 0);
}

/// STOP's skipped byte costs one real read M-cycle when no interrupt
/// is pending (SameBoy sm83_cpu.c stop(): `cycle_read(gb, gb->pc++)`),
/// and none when one is (1-byte-opcode path).
#[test]
fn stop_skipped_byte_costs_one_read_cycle() {
    let mut b = ic(Model::Dmg);
    let c0 = b.cycles();
    assert!(!b.stop(0x0000, false));
    assert_eq!(b.cycles() - c0, 4, "one read M-cycle");
    let c0 = b.cycles();
    assert!(!b.stop(0x0000, true));
    assert_eq!(b.cycles() - c0, 0, "pending interrupt: no read");
}

/// The STOP-triggered switch pauses the CPU while the rest of the
/// machine runs: ~0x8000 M-cycles measured on the *new* clock
/// (gambatte memory.cpp Memory::stop:
/// `intreq_.setEventTime<intevent_unhalt>(cc + 0x20000 + 4)` with cc
/// counting 4 per M-cycle at either speed — so the dot cost doubles
/// when leaving double speed; the gambatte speedchange LY families
/// pin that asymmetry against SameBoy's flat 0x20008 8-MHz countdown).
#[test]
fn speed_switch_pause_advances_machine_on_the_new_clock() {
    let mut b = ic_cgb_mode();
    b.write(0xFF4D, 0x01);
    let c0 = b.cycles();
    assert!(b.stop(0x0000, false));
    // Read + internal cycle at the old pace (4 dots each, gambatte
    // re-paces the LCD at cc + 8 when entering), pause at the new.
    assert_eq!(b.cycles() - c0, 2 * 4 + 0x7FFF * 2);
    // Switching back re-paces from the read cycle on (cc + 0). The post-switch
    // CPU↔PPU realignment advances k half-dots on the leave (here k=6,
    // dsa7=4), adding k/2 = 3 machine cycles.
    b.write(0xFF4D, 0x01);
    let c0 = b.cycles();
    assert!(b.stop(0x0000, false));
    assert_eq!(b.cycles() - c0, 0x8001 * 4 + 3);
}

/// DIV restarts from the STOP reset and TIMA keeps counting M-cycles
/// through the pause: TAC=$04 (4096 Hz, +1 per 256 M-cycles) over
/// 0x8001 M-cycles yields exactly 0x80 (gambatte speedchange_tima00_1a
/// expects $80).
#[test]
fn speed_switch_pause_ticks_tima_from_div_reset() {
    let mut b = ic_cgb_mode();
    b.write(0xFF07, 0x04);
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, false));
    assert_eq!(b.read_no_tick(0xFF05), 0x80);
}

/// The PPU keeps running through the pause: entering double speed
/// costs 65542 dots = 143 lines + 334 dots (speedchange_ly44_m3_ly:
/// LY 0x44 reads 0x39 = 0x44 + 143 mod 154 after the switch).
#[test]
fn speed_switch_pause_runs_the_ppu() {
    let mut b = ic_cgb_mode();
    b.write(0xFF40, 0x91);
    ticks(&mut b, 113); // glitched enable line is 452 dots: line 1 dot 0
    assert_eq!(b.read_no_tick(0xFF44), 1);
    b.write(0xFF4D, 0x01); // +4 dots (line 1 dot 4)
    assert!(b.stop(0x0000, false));
    // 65542 more dots: 143 full lines + 338 dots into line 144.
    assert_eq!(b.read_no_tick(0xFF44), 144);
}

/// IE & IF != 0 ends the pause early, exactly like halt mode
/// (gambatte's pause is a halt: the halted intevent_interrupts path
/// unhalts it).
#[test]
fn speed_switch_pause_cut_short_by_interrupt() {
    let mut b = ic_cgb_mode();
    b.write(0xFFFF, 0x04);
    b.write(0xFF07, 0x05); // 262144 Hz: +1 per 4 M-cycles
    b.write(0xFF05, 0xF0);
    b.write(0xFF4D, 0x01);
    let c0 = b.cycles();
    assert!(b.stop(0x0000, false));
    let elapsed_m = (b.cycles() - c0 - 8) / 2; // pause M-cycles
    assert!(elapsed_m < 0x100, "TIMA IRQ after ~64 M, got {elapsed_m}");
    assert_ne!(b.pending(), 0);
}

#[test]
fn double_speed_halves_dots_per_m_cycle() {
    let mut b = ic_cgb_mode();
    b.write(0xFF4D, 0x01);
    b.stop(0x0000, true);
    let c0 = b.cycles();
    b.tick();
    assert_eq!(b.cycles() - c0, 2, "2 dots per M-cycle in double speed");
    // LY advances half as fast: a 456-dot line takes 228 M-cycles.
    b.write(0xFF40, 0x91);
    ticks(&mut b, 226); // glitched enable line is 452 dots
    assert_eq!(b.read(0xFF44), 1);
}

fn ic_cgb_mode_on(model: Model) -> Interconnect {
    let mut rom = test_rom();
    rom[0x143] = 0x80;
    Interconnect::new(model, Cartridge::from_bytes(rom).unwrap())
}

/// A speed switch with IE & IF pending has no operand read and no pause, and
/// its DIV reset lands after the opcode. Age `caution/spsw-interrupts-cgbBC`
/// reads DIV 0 on the 65th M-cycle of its handler path (dispatch 5 + `push
/// de` 4 + `ret` 4 + `DELAY $31`/`$32` + `ldh a,[rDIV]` 3) and 1 on the
/// 66th, for all five IF bits and in both directions: the divider restarts
/// at the end of the second M-cycle after the `stop` fetch. The `-cgbE`
/// build needs `DELAY $30`/`$31` for the same 0 → 1 pair: CPU CGB E's
/// handler path starts one M-cycle later against the same reset.
#[test]
fn pending_irq_speed_switch_div_reset_lands_after_the_opcode() {
    for (model, lag) in [(Model::CgbE, 1), (Model::Cgb, 2)] {
        for leave in [false, true] {
            for (m_cycles, want) in [(63 + lag, 0), (64 + lag, 1)] {
                let mut b = ic_cgb_mode_on(model);
                if leave {
                    b.write(0xFF4D, 0x01);
                    assert!(b.stop(0x0000, true));
                }
                ticks(&mut b, 100);
                b.write(0xFF4D, 0x01);
                assert!(b.stop(0x0000, true));
                ticks(&mut b, m_cycles - 1);
                assert_eq!(
                    b.read(0xFF04),
                    want,
                    "{model:?}, leave {leave}, {m_cycles} M-cycles into the handler path"
                );
            }
        }
    }
}

/// The reset of a switch taken with an interrupt pending clocks a tap that
/// rose one M-cycle before it, on CPU CGB E too. Age
/// `caution/spsw-interrupts-cgbE`, the 16 kHz timer leaving double speed:
/// the `stop` fetch ends with the divider at 124, the tap rises on the next
/// M-cycle's step, and the handler reads TIMA 1 until the divider's next
/// roll (`DELAY $2B` / `$2C`).
#[test]
fn pending_irq_speed_switch_reset_clocks_a_tap_raised_the_cycle_before() {
    for (model, m_cycles) in [(Model::CgbE, 1), (Model::Cgb, 2)] {
        let mut b = ic_cgb_mode_on(model);
        b.write(0xFF4D, 0x01);
        assert!(b.stop(0x0000, true));
        ticks(&mut b, 100);
        b.write(0xFF04, 0);
        ticks(&mut b, 4);
        b.write(0xFF07, 0x07);
        ticks(&mut b, 25);
        b.write(0xFF4D, 0x01);
        assert_eq!(b.timer.div_counter(), 124);
        assert!(b.stop(0x0000, true));
        ticks(&mut b, m_cycles);
        assert_eq!(b.timer.div_counter(), 0, "{model:?}");
        assert_eq!(b.read_no_tick(0xFF05), 1, "{model:?}");
    }
}

/// The switch's DIV reset clocks TIMA when the selected divider bit is high.
/// Age `spsw-tima-cgbBC` finds the first STOP that does so at `DELAY 4` for
/// the 262 kHz timer, `DELAY 6` for the 65 kHz one, `DELAY 14` for the
/// 16 kHz one and `DELAY 111` for the 4 kHz one; `spsw-tima-cgbE` at 4, 7,
/// 15 and 111 (`timer::STOP_CARRY_REACH`).
#[test]
fn speed_switch_div_reset_tima_edge() {
    // TIMA after the pause, the STOP fetched `delay + 16` M-cycles after a
    // DIV write (`TIMER_RESTART_CLEAN`, `DELAY`, `SWITCH_SPEED`).
    let tima = |model, tac: u8, delay: u32| {
        let mut b = ic_cgb_mode_on(model);
        b.write(0xFF04, 0);
        ticks(&mut b, 4);
        b.write(0xFF07, 0x04 | tac);
        ticks(&mut b, delay + 10);
        b.write(0xFF4D, 0x01);
        assert!(b.stop(0x0000, false));
        b.read_no_tick(0xFF05)
    };
    for (model, tac, first) in [
        (Model::Cgb, 2, 6),
        (Model::Cgb, 3, 14),
        (Model::Cgb, 1, 4),
        (Model::Cgb, 0, 111),
        (Model::CgbE, 2, 7),
        (Model::CgbE, 3, 15),
        (Model::CgbE, 1, 4),
        (Model::CgbE, 0, 111),
    ] {
        let at = |d| tima(model, tac, d);
        assert_eq!(at(first - 2), at(first - 1), "{model:?} TAC {tac}");
        assert_eq!(
            at(first),
            at(first - 1).wrapping_add(1),
            "{model:?} TAC {tac}"
        );
    }
}

/// That reset is in flight for up to two M-cycles after the STOP; a state
/// taken there keeps it.
#[test]
fn pending_irq_speed_switch_div_reset_survives_a_save_state() {
    let mut b = ic_cgb_mode();
    ticks(&mut b, 100);
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, true));
    let mut w = crate::state::Writer::new();
    b.write_state(&mut w);
    let bytes = w.into_vec();
    let mut c = ic_cgb_mode();
    c.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    ticks(&mut c, 2);
    assert_eq!(c.timer.div_counter(), 0);
}
