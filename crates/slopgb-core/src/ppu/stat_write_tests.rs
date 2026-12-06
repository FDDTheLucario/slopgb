// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The write rules of `stat_write.rs`, one test per captured row set. Each
//! test replays the row's writes at the PPU dots its M-cycles end on.

use super::*;

fn on(model: Model) -> Ppu {
    let mut p = Ppu::new(model);
    p.write(0xFF40, 0x91);
    p
}

fn run_to(p: &mut Ppu, line: u8, dot: u16) -> u8 {
    let mut ifs = 0;
    while !(p.line == line && p.dot == dot) {
        ifs |= p.tick();
    }
    ifs
}

fn tick_n(p: &mut Ppu, n: u32) -> u8 {
    (0..n).fold(0, |ifs, _| ifs | p.tick())
}

/// LYC 146 matched and STAT=`40` on line 146, then the LCD off: the state
/// `lycEnable/lcdoff_lycirqen_{1,3,4}` start from.
fn off_with_match(model: Model) -> Ppu {
    let mut p = on(model);
    run_to(&mut p, 145, 48);
    p.write(0xFF45, 146);
    tick_n(&mut p, 20);
    p.write(0xFF41, 0x40);
    assert_ne!(run_to(&mut p, 146, 8) & IF_STAT, 0);
    assert_eq!(p.write(0xFF40, 0x00), 0);
    tick_n(&mut p, 20);
    p
}

#[test]
fn lcd_off_keeps_the_lyc_match_and_an_ff45_write_does_not_compare() {
    // lcdoff_lycirqen_1 (`E2` on both models): LYC=FF and STAT=00 with the
    // LCD off, then STAT=40 raises the flag — the match is still held.
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = off_with_match(model);
        assert_eq!(p.read(0xFF41) & 0x07, 0x04, "{model:?}: flag kept");
        assert_eq!(p.write(0xFF45, 0xFF), 0);
        tick_n(&mut p, 16);
        assert_eq!(p.read(0xFF41) & 0x07, 0x04, "{model:?}: LYC write ignored");
        // STAT=00 under the held match: a fall on CGB, and on DMG the line
        // was already high (old STAT=40), so no flag.
        assert_eq!(p.write(0xFF41, 0x00), 0, "{model:?}");
        tick_n(&mut p, 12);
        assert_eq!(p.write(0xFF41, 0x40), IF_STAT, "{model:?}");
    }
}

#[test]
fn lcd_off_without_a_match_raises_nothing() {
    // lcdoff_lycirqen_2 (`E0`): LYC=FF never matched; LYC=0 written with the
    // LCD off is not compared, so STAT=40 finds no match.
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = on(model);
        p.write(0xFF45, 0xFF);
        run_to(&mut p, 145, 8);
        p.write(0xFF40, 0x00);
        tick_n(&mut p, 24);
        assert_eq!(p.write(0xFF45, 0x00), 0);
        tick_n(&mut p, 20);
        assert_eq!(p.write(0xFF41, 0x40), 0, "{model:?}");
        assert_eq!(p.read(0xFF41) & 0x04, 0, "{model:?}");
    }
}

#[test]
fn lcd_off_stat_rewrite_under_a_high_line_is_no_edge() {
    // lcdoff_lycirqen_3 (`E0`): STAT=40 over STAT=40 with the match held.
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = off_with_match(model);
        p.write(0xFF45, 0xFF);
        tick_n(&mut p, 36);
        assert_eq!(p.write(0xFF41, 0x40), 0, "{model:?}");
    }
}

#[test]
fn a_dmg_stat_write_enables_every_source_for_an_instant() {
    // lcdoff_lycirqen_4: STAT=00 written over STAT=00 with the match held —
    // `E2` on dmg08, `E0` on cgb04c.
    for (model, want) in [(Model::Dmg, IF_STAT), (Model::Cgb, 0)] {
        let mut p = off_with_match(model);
        p.write(0xFF45, 0xFF);
        tick_n(&mut p, 16);
        p.write(0xFF41, 0x00);
        tick_n(&mut p, 24);
        assert_eq!(p.write(0xFF41, 0x00), want, "{model:?}");
    }
}

#[test]
fn the_lcd_enable_compares_against_ly_0() {
    for model in [Model::Dmg, Model::Cgb] {
        // lcdcenable_lyc0irq_1 (`2`): LYC=0 while line 145 runs, LCD off
        // with no match held, LCD on — the enable's compare is a rise.
        let mut p = on(model);
        p.write(0xFF41, 0x40);
        tick_n(&mut p, 16);
        p.write(0xFF45, 0x00);
        run_to(&mut p, 145, 12);
        assert_eq!(p.write(0xFF40, 0x00), 0);
        tick_n(&mut p, 32);
        assert_eq!(p.write(0xFF40, 0x91), IF_STAT, "{model:?}");
        assert_eq!(p.read(0xFF41) & 0x04, 0x04, "{model:?}");

        // lcdcenable_lyc0irq_2 (`0`): LYC=145 matched when the LCD goes
        // off, LYC=0 written with it off, LCD on — the match never fell.
        let mut p = on(model);
        p.write(0xFF41, 0x40);
        tick_n(&mut p, 20);
        p.write(0xFF45, 145);
        run_to(&mut p, 145, 16);
        p.write(0xFF40, 0x00);
        tick_n(&mut p, 12);
        assert_eq!(p.write(0xFF45, 0x00), 0);
        tick_n(&mut p, 32);
        assert_eq!(p.write(0xFF40, 0x91), 0, "{model:?}");
        assert_eq!(p.read(0xFF41) & 0x04, 0x04, "{model:?}");
    }
}

#[test]
fn the_lcd_enable_drops_a_held_match_when_lyc_is_not_0() {
    // mooneye stat_lyc_onoff round 1: the flag is kept across the LCD off
    // and an LYC write there, and reads clear straight after the enable.
    let mut p = off_with_match(Model::Dmg);
    p.write(0xFF45, 0x01);
    assert_eq!(p.read(0xFF41) & 0x04, 0x04);
    assert_eq!(p.write(0xFF40, 0x80), 0);
    assert_eq!(p.read(0xFF41) & 0x04, 0);
    // The line is low again: the next match is an edge.
    assert_ne!(run_to(&mut p, 1, 8) & IF_STAT, 0);
}

#[test]
fn a_dmg_stat_write_fires_from_any_source_that_is_up() {
    // gbmicrotest stat_write_glitch_l1_*: a write in mode 0 raises the
    // flag, one in mode 3 or sampled at `p = 6` (dot 4) does not.
    let mut p = on(Model::Dmg);
    p.write(0xFF45, 0xFF);
    run_to(&mut p, 2, 300);
    assert_eq!(p.write(0xFF41, 0x00), IF_STAT, "hblank");
    run_to(&mut p, 3, 4);
    assert_eq!(p.write(0xFF41, 0x00), 0, "mode 2");
    run_to(&mut p, 3, 120);
    assert_eq!(p.write(0xFF41, 0x00), 0, "mode 3");
    run_to(&mut p, 150, 100);
    assert_eq!(p.write(0xFF41, 0x00), IF_STAT, "vblank");
    // An enabled source already holds the line: no edge.
    p.write(0xFF41, 0x10);
    tick_n(&mut p, 8);
    assert_eq!(p.write(0xFF41, 0x00), 0, "old vblank enable");
}

#[test]
fn a_stat_rewrite_that_keeps_the_mode_0_enable_is_no_edge_at_line_start() {
    // The mode-0 source lasts into the next line
    // (m0enable/late_enable_lcdoffset1_{1,2}), so a write there that keeps
    // the enable set meets a line that never fell.
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = on(model);
        p.write(0xFF45, 0xFF);
        p.write(0xFF41, 0x08);
        run_to(&mut p, 6, 0);
        let mut ifs = p.write(0xFF41, 0x08);
        ifs |= tick_n(&mut p, 12);
        assert_eq!(ifs & IF_STAT, 0, "{model:?}");
    }
}

#[test]
fn line_144s_compare_comes_before_its_mode_1_rise() {
    // m1/m1irq_m2enable_lyc_3: LYC=143 held with STAT=50 — line 143's
    // match ends ahead of mode 1, so mode 1 raises the flag.
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = on(model);
        p.write(0xFF45, 143);
        p.write(0xFF41, 0x50);
        run_to(&mut p, 143, 400);
        let ifs = run_to(&mut p, 144, 8);
        assert_eq!(ifs & IF_STAT, IF_STAT, "{model:?}");
    }
    // m1irq_m2enable_lyc_2 [dmg08]: STAT 50 to 70 sampled at `p = 2` still
    // finds the match holding the line, and the OAM source then carries it
    // into mode 1.
    let mut p = on(Model::Dmg);
    p.write(0xFF45, 143);
    p.write(0xFF41, 0x50);
    run_to(&mut p, 143, 400);
    run_to(&mut p, 144, 0);
    let mut ifs = p.write(0xFF41, 0x70);
    ifs |= run_to(&mut p, 144, 8);
    assert_eq!(ifs & IF_STAT, 0);
    assert_eq!(ifs & IF_VBLANK, IF_VBLANK);
}

#[test]
fn a_dmg_lyc_write_is_seen_by_the_next_dots_compare() {
    // m0enable/lycdisable_ff45_* [dmg08]: the match ends on the dot after
    // the write's sample.
    let mut p = on(Model::Dmg);
    p.write(0xFF41, 0x40);
    run_to(&mut p, 5, 100);
    p.write(0xFF45, 5);
    assert!(!p.lyc_interrupt_line);
    assert_eq!(p.tick() & IF_STAT, IF_STAT);
    p.write(0xFF45, 0xFF);
    assert!(p.lyc_interrupt_line);
    p.tick();
    assert!(!p.lyc_interrupt_line);
}

#[test]
fn the_cgb_comparator_takes_a_new_lyc_every_fourth_dot() {
    // lyc_ff45_trigger_delay_{1,2,3} [cgb04c]; lycdisable_ff45_* [cgb04c].
    let mut p = on(Model::Cgb);
    p.write(0xFF41, 0x40);
    run_to(&mut p, 5, 76);
    p.write(0xFF45, 5);
    run_to(&mut p, 5, 81);
    assert!(
        !p.lyc_interrupt_line,
        "seen from dot 79, not taken before 82"
    );
    p.tick();
    assert!(p.lyc_interrupt_line);
    p.write(0xFF45, 0xFF);
    run_to(&mut p, 5, 85);
    assert!(p.lyc_interrupt_line);
    p.tick();
    assert!(!p.lyc_interrupt_line);
}

#[test]
fn a_window_disable_counts_from_the_mode_2_reading() {
    let mut p = on(Model::Cgb);
    run_to(&mut p, 5, line_clock::MODE2_DOT - 1);
    assert!(!p.scanning_or_drawing());
    p.tick();
    assert!(p.scanning_or_drawing());
    run_to(&mut p, 5, 120);
    assert!(p.scanning_or_drawing());
    run_to(&mut p, 5, 400);
    assert!(!p.scanning_or_drawing());
}

#[test]
fn line_144s_oam_pulse_is_a_rise_of_the_stat_line() {
    // gbmicrotest line_144_oam_int_*: the pulse exists with the OAM source
    // alone. Line 143's mode-0 source, still up, or its held LYC match
    // blocks it (m1/m2m1irq_ifw_*, lyc143_late_m2enable_lycdisable_*).
    for (stat, lyc, want) in [(0x20, 0xFF, IF_STAT), (0x28, 0xFF, 0), (0x60, 143, 0)] {
        let mut p = on(Model::Dmg);
        p.write(0xFF45, lyc);
        p.write(0xFF41, stat);
        run_to(&mut p, 143, 455);
        assert_eq!(p.tick() & IF_STAT, want, "STAT={stat:02X} LYC={lyc}");
    }
}

#[test]
fn the_mode_1_source_lasts_into_line_0_up_to_its_oam_rise() {
    // The timeline's line-0 rows: the mode-1 source holds the STAT line to
    // `p (3, 4]` (dot 2), where line 0's OAM rise takes over if enabled
    // (m1/m1irq_late_enable_lcdoffset1_{1,2}: an enable landing ahead of dot
    // 2 fires, one after it does not).
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = on(model);
        p.write(0xFF45, 0xFF);
        p.write(0xFF41, 0x10);
        run_to(&mut p, 153, 400);
        run_to(&mut p, 0, 1);
        assert!(p.stat_update_line(), "{model:?}: high at (0,1)");
        p.tick();
        assert!(!p.stat_update_line(), "{model:?}: low from (0,2)");
    }
}

#[test]
fn lcd_off_drops_the_mode_sources_and_keeps_the_match_on_the_line() {
    // A mode source alone: the line falls with the LCD.
    let mut p = on(Model::Dmg);
    p.write(0xFF45, 0xFF);
    p.write(0xFF41, 0x10);
    run_to(&mut p, 150, 40);
    assert!(p.stat_update_line());
    p.write(0xFF40, 0x00);
    tick_n(&mut p, 8);
    assert!(!p.stat_update_line());
    // A held match: the line stays high across the LCD off
    // (lycEnable/lcdoff_lycirqen_3: no edge from STAT=40 over 40).
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = off_with_match(model);
        tick_n(&mut p, 40);
        assert!(p.stat_update_line(), "{model:?}");
        assert!(p.lyc_interrupt_line, "{model:?}");
    }
}

#[test]
fn a_cgb_lyc_write_with_the_lcd_off_lands_at_once_and_compares_nothing() {
    // lycEnable/lcdoff_lycirqen_{1,2} [cgb04c]: no stage, no compare.
    let mut p = off_with_match(Model::Cgb);
    assert_eq!(p.write(0xFF45, 7), 0);
    assert_eq!(p.read(0xFF45), 7);
    assert_eq!(tick_n(&mut p, 16), 0);
    assert_eq!(p.read(0xFF41) & 0x04, 0x04, "the stopped match is kept");
    // The enable compares the new value against LY 0, and line 7 matches.
    assert_eq!(p.write(0xFF40, 0x91), 0);
    assert!(!p.lyc_interrupt_line);
    assert_ne!(run_to(&mut p, 7, 8) & IF_STAT, 0);
}
