// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — speed tests (split for file size).

use super::*;

#[test]
fn key1_speed_switch_via_stop() {
    // Register semantics only: `interrupt_pending = true` takes the
    // instantaneous-switch path, keeping the pause out of this test
    // (covered separately below).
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
/// skipped-byte read, no pause (age caution/spsw-interrupts).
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
/// is pending, and none when one is (1-byte-opcode path).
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

/// IE & IF != 0 ends the pause early, exactly like halt mode.
#[test]
fn speed_switch_pause_cut_short_by_interrupt() {
    let mut b = ic_cgb_mode();
    b.write(0xFFFF, 0x04);
    b.write(0xFF07, 0x05); // 262144 Hz: +1 per 4 M-cycles
    b.write(0xFF05, 0xF0);
    b.write(0xFF4D, 0x01);
    let c0 = b.cycles();
    assert!(b.stop(0x0000, false));
    let elapsed = b.cycles() - c0;
    assert!(
        elapsed < 0x200,
        "TIMA IRQ after ~64 M-cycles, got {elapsed} dots"
    );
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

/// A switch with nothing pending: `F+1` at the old speed, then 2^15 machine
/// M-cycles of pause (2^17 divider counts), entering with its first M-cycle
/// still at single speed. With the LCD on, entering, the PPU and the cycle
/// count take 2 more dots at the release (`Ppu::derived_switch_hd`); with it
/// off, leaving realigns the CPU by 1 or 3 dots (oracle only). The divider
/// then reads as if cleared in the M-cycle before the first fetch
/// (`speedchange{,2}_div_{1,2}`).
#[test]
fn the_speed_switch_pause_lasts_2_pow_17_divider_counts() {
    for lcd_on in [false, true] {
        let mut b = ic_cgb_mode();
        if lcd_on {
            b.write(0xFF40, 0x91);
        }
        b.write(0xFF4D, 0x01);
        let c0 = b.cycles();
        assert!(b.stop(0x0000, false));
        let entering = 4 + 4 + 32767 * 2 + if lcd_on { 2 } else { 0 };
        assert_eq!(b.cycles() - c0, entering, "entering, LCD on {lcd_on}");
        assert_eq!(
            b.timer.div_counter(),
            0,
            "the divider wrapped at the release"
        );
        b.write(0xFF4D, 0x01);
        let c0 = b.cycles();
        assert!(b.stop(0x0000, false));
        let leaving = b.cycles() - c0;
        if lcd_on {
            assert_eq!(leaving, 4 + 32768 * 4, "leaving, LCD on");
        } else {
            assert!([4 + 32768 * 4 + 1, 4 + 32768 * 4 + 3].contains(&leaving));
        }
    }
}

/// Leaving double speed with the LCD off realigns the CPU by 3 dots when
/// the PPU's half-dot count since the LCD was enabled reads 4, else by 1,
/// and every switch but an LCD-on leave moves that count by 4 (oracle only:
/// the LCD enable re-anchors the PPU, so no row sees it).
#[test]
fn an_lcd_off_leave_realigns_by_the_half_dot_count() {
    for count in 0..8u8 {
        let mut b = ic_cgb_mode();
        b.write(0xFF4D, 0x01);
        assert!(b.stop(0x0000, false));
        b.ppu.set_lcd_half_dots(count);
        b.write(0xFF4D, 0x01);
        let c0 = b.cycles();
        assert!(b.stop(0x0000, false));
        let realign = if count == 4 { 3 } else { 1 };
        assert_eq!(b.cycles() - c0, 4 + 32768 * 4 + realign, "count {count}");
        assert_eq!(b.ppu.lcd_half_dots(), (count + 4) & 7, "count {count}");
    }
}

/// An immediate switch on CPU CGB E and the AGB holds one extra new-speed
/// M-cycle inside STOP (age `caution/spsw-interrupts-cgbE`; the AGB as the
/// oracle has it).
#[test]
fn an_immediate_switch_takes_one_extra_m_cycle_on_later_revisions() {
    for (model, cost) in [(Model::Cgb, 0), (Model::CgbE, 2), (Model::Agb, 2)] {
        let mut b = ic_cgb_mode_on(model);
        b.write(0xFF4D, 0x01);
        let c0 = b.cycles();
        assert!(b.stop(0x0000, true));
        assert_eq!(b.cycles() - c0, cost, "{model:?}");
    }
}

/// An armed switch taken with `IE AND IF` set has no pause (spec "Armed,
/// interrupt pending, IME = 1"; age `caution/spsw-interrupts-cgbBC` /
/// `-cgbE` "immediate interrupt" rows), and in either direction the APU's
/// clock advances by exactly the dots of the machine cycles that run: 2 per
/// double-speed M-cycle, 4 per single-speed one. It keeps its phase against
/// the CPU's machine-cycle ends, as the PPU does: this switch holds the PPU
/// no dot. A leave through the pause still ends one dot short of its
/// machine cycles (`LEAVE_EXTRA_DOTS`, docs/rederivation/apu.md K2), which
/// tells the two switches apart.
///
/// The PPU and the APU run on one clock: in double speed the "LCD Video
/// Controller" and "All Sound Timings and Frequencies" keep operating as
/// usual (Pan Docs `CGB_Registers.md`, "FF4D — KEY1/SPD"); "the length of
/// APU ticks is not affected by CGB double speed" (Pan Docs `Audio.md`,
/// "APU"); every APU clock is a divider of the master clock (apu.md, "Clock
/// tree", die sheets 1, 9, 15, 20). A paused leave's dot is the CPU's
/// machine-cycle ends slipping one dot against that clock, the slip the PPU
/// takes (apu.md, "Analysis: task 3", "The mechanism", item 1;
/// docs/hardware-state/apu.md, "The APU keeps real time through a speed
/// switch": the APU's pause values equal the PPU's). So this test pins the
/// APU to the PPU. Whether a switch without a pause slips both by a dot no
/// row decides: no captured row switches with an interrupt pending and the
/// LCD on (docs/hardware-state/line-start-timeline.md), and the
/// `spsw-interrupts` ROMs turn the sound off and read DIV, TIMA and IF only.
/// A capture of a channel's PCM12, or of STAT, after a switch taken with an
/// interrupt pending would settle it.
#[test]
fn the_apu_takes_no_dot_from_a_switch_without_a_pause() {
    let mut b = ic_cgb_mode();
    ticks(&mut b, 100);
    for (pending, dots, switch) in [
        (true, 10 * 2, "entering at once"),
        (true, 10 * 4, "leaving at once"),
        (true, 10 * 2, "entering at once again"),
        // `F+1` and the pause at single speed, then the 10 M-cycles.
        (false, (1 + 32768 + 10) * 4 - 1, "leaving through the pause"),
    ] {
        b.write(0xFF4D, 0x01);
        let start = b.apu.dots();
        assert!(b.stop(0x0000, pending));
        ticks(&mut b, 10);
        assert_eq!(b.apu.dots().wrapping_sub(start), dots, "{switch}");
    }
}

/// The pause ends in the M-cycle whose tick raises `IE AND IF`, with no
/// wake lag (age `caution/spsw-interrupts-cgbBC` / `-cgbE` timer cases: DIV
/// `0F` / `10` after `DELAY` 6 / 7 in the handler, to the M-cycle).
#[test]
fn the_pause_ends_on_the_rise_itself() {
    let mut b = ic_cgb_mode();
    b.write(0xFFFF, 0x04);
    b.write(0xFF07, 0x05);
    b.write(0xFF05, 0xF0);
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, false));
    assert_eq!(b.pending(), 0x04);
    assert_eq!(
        b.pending_halt_wake(),
        0,
        "the bit rose in the pause's last M-cycle"
    );
}

/// v36-v38 streams carry the HBlank-DMA gate and the deferred divider clear
/// in bytes 2 and 3 of their seven-byte block; the gate is dropped
/// (`Interconnect::read_vram_dma_halt_byte_v38`), the clear kept.
#[test]
fn a_v36_block_keeps_the_deferred_clear() {
    let old = [0x00, 0x80, 0x01, 0x02, 0x04, 0x00, 0x00];
    let mut b = ic_cgb_mode();
    let mut r = crate::state::Reader::new(&old);
    r.set_version(36);
    b.read_irq_halt_stop_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    ticks(&mut b, 2);
    assert_eq!(b.timer.div_counter(), 0, "the clear landed");
}

/// Byte 1 of a v36-v37 block is IF as HALT entered, held only at the
/// boundary after HALT's `P` (on DMG with bit 7 set, so it is non-zero
/// whatever IF holds): the instant the first gated M-cycle is still ahead.
/// Read off oracle states of `halt/late_m0int_halt_m0stat_scx2_1a` [dmg]: `80`
/// at the boundary after `P`, `00` one M-cycle earlier and later.
#[test]
fn a_v36_halt_entry_snapshot_is_the_first_gated_cycle() {
    for (snapshot, fresh) in [(0x80, 1), (0x82, 1), (0x00, 0)] {
        let mut b = ic(Model::Dmg);
        let old = [0x00, snapshot, 0x00, 0x00, 0x02, 0x00, 0x00];
        let mut r = crate::state::Reader::new(&old);
        r.set_version(37);
        b.read_irq_halt_stop_state(&mut r).unwrap();
        let mut w = crate::state::Writer::new();
        b.write_irq_halt_stop_state(&mut w);
        assert_eq!(w.into_vec()[2], fresh, "snapshot {snapshot:02x}");
    }
}

/// Every stream version's block has its own length; all-absent optional
/// fields (each a 0 tag) make the shortest: v1 8 bytes, v2-v18 and v28-v35
/// 40, v19-v27 39 (the `savestate_fixtures` streams).
#[test]
fn old_blocks_are_read_to_their_end() {
    for (version, len) in [
        (1, 8),
        (2, 40),
        (18, 40),
        (19, 39),
        (27, 39),
        (28, 40),
        (35, 40),
    ] {
        let old = vec![0u8; len];
        let mut r = crate::state::Reader::new(&old);
        r.set_version(version);
        ic(Model::Dmg).read_irq_halt_stop_state(&mut r).unwrap();
        assert_eq!(r.remaining(), 0, "v{version}");
    }
}
