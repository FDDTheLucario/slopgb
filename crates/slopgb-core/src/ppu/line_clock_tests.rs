// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! One test per row of the single-speed timeline in
//! `docs/hardware-state/line-start-timeline.md`. `at(p)` converts the
//! document's `p` (dots after the LY change) into the PPU dot a sample at
//! `p` sees; each test asserts both sides of the row's bracket with the
//! rungs that pin them.

use super::*;

/// `(line, dot)` a sample at `p` of `line` sees. `p < 2` is still the
/// previous line's dot counter.
fn at(line: u8, p: i16) -> (u8, u16) {
    let d = p - 2;
    if d >= 0 {
        (line, d as u16)
    } else {
        let prev = if line == 0 { 153 } else { line - 1 };
        (prev, (LINE_DOTS as i16 + d) as u16)
    }
}

fn ly_at(cgb: bool, line: u8, p: i16) -> u8 {
    let (l, d) = at(line, p);
    ly(cgb, false, l, d)
}

fn mode_at(line: u8, p: i16) -> Option<u8> {
    let (l, d) = at(line, p);
    line_start_mode(false, l, d)
}

fn cmp_at(line: u8, p: i16) -> Option<u8> {
    let (l, d) = at(line, p);
    lyc_compare(l, d)
}

#[test]
fn default_clock_is_derived() {
    assert_eq!(LineClock::default(), LineClock::Derived);
    assert_eq!(Ppu::new(Model::Cgb).line_clock(), LineClock::Derived);
    assert_eq!(Ppu::new(Model::Dmg).line_clock(), LineClock::Derived);
}

#[test]
fn ly_changes_at_p0_and_a_cgb_read_on_it_sees_old_and_new() {
    // offset3_lyc98int_ly_count_{1,2} (p = -1: old, 3: new).
    assert_eq!(ly_at(true, 6, -1), 5);
    assert_eq!(ly_at(true, 6, 3), 6);
    // age lcd-align-ly-cgbBC, three speed-switch round trips (p = 1):
    // `old & new` again.
    assert_eq!(ly_at(true, 6, 1), 5 & 6);
    assert_eq!(ly_at(false, 6, 1), 6);
    // offset2_lyc98int_ly_count_2 compares LY against b & (b + 1) at p = 0.
    assert_eq!(ly_at(true, 6, 0), 5 & 6);
    assert_eq!(ly_at(true, 2, 0), 1 & 2);
    assert_eq!(ly_at(true, 153, 0), 152 & 153);
    // lycint_ly_{1,2}: the aligned grid's samples either side.
    assert_eq!(ly_at(false, 6, -2), 5);
    assert_eq!(ly_at(false, 6, 2), 6);
}

#[test]
fn ly_reads_153_for_six_dots() {
    // lycint152_ly153_2 (p = 2: $99), offset1_lyc98int_ly_count_1 (p = 5:
    // $99), lycint152_ly153_3 (p = 6: 0).
    assert_eq!(ly_at(true, 153, 2), 153);
    assert_eq!(ly_at(true, 153, 5), 153);
    assert_eq!(ly_at(true, 153, 6), 0);
    assert_eq!(ly_at(true, 153, 300), 0);
    // Line 0 follows with no further change.
    assert_eq!(ly_at(true, 0, 0), 0);
    assert_eq!(ly_at(true, 0, 2), 0);
}

#[test]
fn previous_lines_lyc_match_ends_in_p_1_2() {
    // offset1_lyc8fint_m1stat_1 (p = 1: $C4), lycint152_lyc0flag_4 (p = 2: $C0).
    assert_eq!(cmp_at(144, 1), Some(143));
    assert_eq!(cmp_at(144, 2), None);
    assert_eq!(cmp_at(1, 1), Some(0));
    assert_eq!(cmp_at(1, 2), None);
}

#[test]
fn lyc_match_starts_with_the_interrupt_at_p_3_4() {
    // lycint_lycflag_{1,2}: clear at p = 2, set at p = 6; the interrupt's
    // dispatch grid puts the rise in (3, 4].
    assert_eq!(cmp_at(6, 3), None);
    assert_eq!(cmp_at(6, 4), Some(6));
}

#[test]
fn line_153_matches_153_then_0() {
    // lycint152_lyc153flag_{1,2,3}: p = 2 clear, 6 set, 10 clear.
    assert_eq!(cmp_at(153, 2), None);
    assert_eq!(cmp_at(153, 6), Some(153));
    assert_eq!(cmp_at(153, 10), None);
    // lyc153_late_ff45_enable_{3,4} [cgb04c]: a write effective after p = 4
    // still matches, one effective after p = 8 does not.
    assert_eq!(cmp_at(153, 8), Some(153));
    assert_eq!(cmp_at(153, 9), None);
    // lycint152_lyc0flag_{1,2}: p = 10 clear, 14 set; held through line 0.
    assert_eq!(cmp_at(153, 14), Some(0));
    assert_eq!(cmp_at(0, 2), Some(0));
    assert_eq!(cmp_at(0, 200), Some(0));
}

#[test]
fn mode_2_reads_from_p_2_3_on_every_visible_line() {
    // m2int_m0stat_1 (p = 2: mode 0), offset3_lyc99int_m2stat_count_2
    // (p = 3: mode 2 on lines 0..143).
    for line in [0, 1, 77, 143] {
        assert_eq!(mode_at(line, 2), Some(0), "line {line}");
        assert_eq!(mode_at(line, 3), Some(2), "line {line}");
    }
}

#[test]
fn line_0_leaves_mode_1_in_p_1_2() {
    // offset1_lyc99int_m2stat_count_1 (p = 1: mode 1); lycint152_ly0stat_2
    // and gbmicrotest lcdon_to_stat1_d (p = 2: mode 0).
    assert_eq!(mode_at(0, 1), Some(1));
    assert_eq!(mode_at(0, 2), Some(0));
}

#[test]
fn line_0s_mode_1_ends_with_the_ly_class() {
    // On the later dot (double speed: lycint152_ly0stat_ds_2 reads mode 1 at
    // p = 1; CPU CGB E: age stat-mode-cgbE reads `81` at p = 2) mode 1 runs
    // into mode 2 and no dot reads mode 0.
    assert_eq!(line_start_mode(true, 0, 0), Some(1));
    assert_eq!(line_start_mode(true, 0, 1), Some(2));
    // Lines 1..143 read mode 0 there either way.
    assert_eq!(line_start_mode(true, 1, 0), Some(0));
    assert_eq!(line_start_mode(false, 1, 0), Some(0));
}

#[test]
fn mode_1_reads_from_p_3_4_on_line_144() {
    // offset3_lyc8fint_m1stat_1 (p = 3: mode 0), offset2_..._2 (p = 4: mode 1).
    assert_eq!(mode_at(144, 2), Some(0));
    assert_eq!(mode_at(144, 3), Some(0));
    assert_eq!(mode_at(144, 4), Some(1));
    assert_eq!(mode_at(150, 100), Some(1));
}

#[test]
fn mode_3_reads_from_p_82_83() {
    // m2int_m2stat_1 (p = 82: mode 2), offset3_lyc99int_m3stat_count_2
    // (p = 83: mode 3, which the render reports).
    assert_eq!(mode_at(1, 82), Some(2));
    assert_eq!(mode_at(1, 83), None);
}

#[test]
fn wy_compare_runs_every_fourth_dot_from_the_ly_change() {
    // p = 0 (dot 454, late_wy_10to0_ly1_2) and p = 4 (dot 2, late_wy_1toFF_2).
    for cgb in [false, true] {
        assert!(wy_compare_dot(cgb, 1, 454));
        assert!(wy_compare_dot(cgb, 1, 2));
        assert!(!wy_compare_dot(cgb, 1, 0));
        assert!(!wy_compare_dot(cgb, 1, 4));
        // Mid-line: late_wy_FFto2_ly2_{1,2,3} straddle the compare on dot 94.
        assert!(wy_compare_dot(cgb, 2, 94));
        assert!(!wy_compare_dot(cgb, 2, 96));
    }
}

#[test]
fn cgb_skips_line_0s_first_wy_compare() {
    // late_wy_{1,2} [cgb04c]: a write effective on dot 2 of line 0 disarms,
    // one effective on dot 6 does not; DMG's pair straddles dot 2.
    assert!(wy_compare_dot(false, 0, 2));
    assert!(!wy_compare_dot(true, 0, 2));
    assert!(wy_compare_dot(true, 0, 6));
}

fn derived_cgb() -> Ppu {
    let mut ppu = Ppu::new(Model::Cgb);
    ppu.set_line_clock(LineClock::Derived);
    ppu.enabled = true;
    ppu.glitch_line = false;
    ppu
}

#[test]
fn lyc_compare_holds_from_the_dot_after_the_ly_change() {
    // late_ff45_enable_lcdoffset1_1: a CGB write sampled at p = -3 is first
    // seen on the LY-change dot and still meets the ending line.
    let (_, seen) = at(7, -3 + i16::from(cgb_lyc_lag_dots(false)));
    assert_eq!(seen, LY_CHANGE_DOT);
    assert!(!lyc_compare_held(seen));
    // late_ff45_enable_2 [Cgb]: sampled at p = -2, first seen a dot later.
    let (_, seen) = at(7, -2 + i16::from(cgb_lyc_lag_dots(false)));
    assert!(lyc_compare_held(seen));
    assert!(!lyc_compare_held(LY_CHANGE_DOT - 1));
}

#[test]
fn a_late_mode_0_enable_meets_the_ending_hblank_up_to_p_4() {
    let mut ppu = derived_cgb();
    // m0enable/late_enable_lcdoffset1_1: sampled at p = 1, the write lands
    // ahead of dot 2's events.
    (ppu.line, ppu.dot) = (130, 2);
    assert!(ppu.m0_source_tail(STAT_SRC_HBLANK));
    assert!(!ppu.m0_source_tail(STAT_SRC_OAM));
    // m0enable/late_enable_2 [Cgb]: sampled at p = 2, it lands after them.
    ppu.dot = 3;
    assert!(!ppu.m0_source_tail(STAT_SRC_HBLANK));
    // Line 0 follows the vertical blank.
    (ppu.line, ppu.dot) = (0, 2);
    assert!(!ppu.m0_source_tail(STAT_SRC_HBLANK));
}

#[test]
fn a_speed_switch_moves_the_ppu_between_the_two_frames() {
    let mut ppu = derived_cgb();
    // speedchange_ly44_m3_stat_{1,2}: entering puts the first reads at
    // p = 1 and 3; the round trip is one dot (offset1 samples p = 1 mod 4).
    assert_eq!(ppu.derived_switch_hd(true), Some(4));
    assert_eq!(ppu.derived_switch_hd(false), Some(-2));
    // However double speed was reached (speedchange2_lcdoff_*: LCD enabled
    // in double speed), and on the LCD-on line too.
    ppu.lcd_enable_in_ds = true;
    ppu.glitch_line = true;
    assert_eq!(ppu.derived_switch_hd(false), Some(-2));
    ppu.glitch_line = false;
    // LCD off and the legacy clock: legacy.
    ppu.enabled = false;
    assert_eq!(ppu.derived_switch_hd(false), None);
    ppu.enabled = true;
    ppu.set_line_clock(LineClock::Legacy);
    assert_eq!(ppu.derived_switch_hd(true), None);
    // The later revisions switch alike: age spsw-mode0-cgbBCE and the
    // double-speed halves of stat-mode-ds-cgbBCE are one capture for CPU
    // CGB B, C and E.
    let mut agb = Ppu::new(Model::Agb);
    agb.set_line_clock(LineClock::Derived);
    agb.enabled = true;
    assert_eq!(agb.derived_switch_hd(true), Some(4));
    assert_eq!(agb.derived_switch_hd(false), Some(-2));
}

#[test]
fn the_post_switch_law_frame_is_the_real_one() {
    let mut ppu = derived_cgb();
    ppu.lcd_shift_dots = 3;
    (ppu.line, ppu.dot) = (5, 1);
    assert_eq!(ppu.law_shift(), 0);
    assert_eq!(ppu.law_pos(), (5, 1));
    // An LCD enable does not bring the mapping back for its first line.
    ppu.glitch_line = true;
    assert_eq!(ppu.law_shift(), 0);
    ppu.glitch_line = false;
    ppu.ds = true;
    assert_eq!(ppu.law_shift(), 0);
    ppu.ds = false;
    ppu.set_line_clock(LineClock::Legacy);
    assert_eq!(ppu.law_shift(), 3);
}

#[test]
fn cgb_locks_under_the_derived_clock() {
    let mut ppu = derived_cgb();
    // oam_access/preread_lcdoffset1_{1,2}: open at p = 1, blocked at 5;
    // preread_2: blocked at p = 2.
    for (p, blocked) in [(1, false), (2, true), (5, true)] {
        let (l, d) = at(2, p);
        (ppu.line, ppu.dot) = (l, d);
        ppu.line_render_done = l == 1;
        assert_eq!(ppu.oam_read_blocked(), blocked, "p = {p}");
    }
    // vram_m3/prewrite_lcdoffset2_{1,2}: lands at p = 84, dropped at 88;
    // prewrite_lcdoffset1_2: dropped at p = 85.
    ppu.line_render_done = false;
    for (p, blocked) in [(84, false), (85, true), (88, true)] {
        (ppu.line, ppu.dot) = at(1, p);
        assert_eq!(ppu.vram_write_blocked(), blocked, "p = {p}");
    }
    // hdma_late_m0halt_lcdoffset3_{1,2}: a halt at p = -1 sees the hblank,
    // one at p = 3 does not; hdma_late_m0halt_1 at p = 2 still does.
    for (p, hblank) in [(-1, true), (2, true), (3, false)] {
        let (l, d) = at(2, p);
        (ppu.line, ppu.dot) = (l, d);
        ppu.render_finished = l == 1;
        assert_eq!(ppu.hdma_period_halt(), hblank, "p = {p}");
    }
    // hdma_late_enable_{1,2}: an arm sampled at p = -2 gets its block, at
    // 2 none; hdma_late_enable_lcdoffset3_{1,2}: -5 does, -1 does not.
    for (p, block) in [(-5, true), (-2, true), (-1, false), (2, false)] {
        let (l, d) = at(2, p);
        (ppu.line, ppu.dot) = (l, d);
        ppu.render_finished = l == 1;
        assert_eq!(ppu.hdma_arm_window(), block, "p = {p}");
    }
}

/// `(line, dot)` a double-speed sample at `p` of `line` sees: one dot
/// ahead of `p`.
fn at_ds(line: u8, p: i16) -> (u8, u16) {
    at(line, p + 1)
}

#[test]
fn double_speed_ly_and_the_previous_flag_keep_their_p() {
    let ly_ds = |line, p| {
        let (l, d) = at_ds(line, p);
        ly(true, true, l, d)
    };
    // lycint_ly_ds_{1,2} (p = -1 / 1), offset1_lyc98int_ly_count_ds_2 (0).
    assert_eq!(ly_ds(6, -1), 5);
    assert_eq!(ly_ds(6, 0), 5 & 6);
    assert_eq!(ly_ds(6, 1), 6);
    // lycint152_ly153_ds_{4,5} (p = 5 / 7), offset1_..._ds_{1,2} (4 / 6).
    assert_eq!(ly_ds(153, 4), 153);
    assert_eq!(ly_ds(153, 5), 153);
    assert_eq!(ly_ds(153, 6), 0);
    let flag = |line, p| {
        let (l, d) = at_ds(line, p);
        lyc_flag(true, l, d)
    };
    // lycint152_lyc0flag_ds_{3,4}: LYC=0 still set at p = 1 of line 1,
    // clear at 3; offset1_lyc8fint_m1stat_ds_1: clear at 2.
    assert_eq!(flag(1, 1), Some(0));
    assert_eq!(flag(1, 2), None);
    assert_eq!(flag(1, 3), Some(1));
    // lycint152_lyc153flag_ds_{3,4}, lycint152_lyc0flag_ds_{1,2}.
    assert_eq!(flag(153, 9), Some(153));
    assert_eq!(flag(153, 11), Some(0));
    // The comparator itself is the single-speed one
    // (lyc153_late_ff45_enable_ds_{5,6}).
    assert_eq!(lyc_compare(153, 6), Some(153));
    assert_eq!(lyc_compare(153, 7), None);
    // late_ff45_enable_ds_{1,2}: seen on dot 454 / 455.
    assert!(!lyc_compare_held(454));
    assert!(lyc_compare_held(455));
}

#[test]
fn double_speed_modes_and_rises_are_a_dot_earlier_in_p() {
    let mode = |line, p| {
        let (l, d) = at_ds(line, p);
        line_start_mode(true, l, d)
    };
    // m2int_m0stat_ds_{1,2} (p = 1: mode 0, 3: mode 2),
    // offset1_lyc99int_m2stat_count_ds_2 (2: mode 2).
    assert_eq!(mode(5, 1), Some(0));
    assert_eq!(mode(5, 2), Some(2));
    // lycint152_ly0stat_ds_{2,3}: line 0 reads mode 1 at p = 1, 2 at 3.
    assert_eq!(mode(0, 1), Some(1));
    assert_eq!(mode(0, 3), Some(2));
    // m2int_m2stat_ds_{1,2} (81 / 83), offset1_..._m3stat_count_ds_{1,2}
    // (80 / 82).
    assert_eq!(mode(5, 81), Some(2));
    assert_eq!(mode(5, 82), None);
    // frame0_m1stat_ds_{1,2}, lycint143_m1irq_ds_{1,2}: mode 1 and VBlank
    // between p = 1 and 3; offset1_lyc8fint_m1stat_ds_1: mode 0 at 2.
    assert_eq!(mode(144, 2), Some(0));
    assert_eq!(mode(144, 3), Some(1));
    assert_eq!(at_ds(144, 3).1, LINE_IRQ_DOT);
}

#[test]
fn double_speed_writes_land_half_a_cycle_on() {
    assert_eq!(cgb_write_lag_hd(false), 5);
    assert_eq!(cgb_write_lag_hd(true), 3);
    assert_eq!(cgb_lyc_lag_dots(true), 2);
    let mut ppu = derived_cgb();
    ppu.ds = true;
    assert!(ppu.derived());
    // m0enable/late_enable_ds_{1,2}: a mode-0 enable sampled at p = -1
    // lands ahead of dot 0's events and fires, one at p = 1 (ahead of dot
    // 2's) does not; ..._ds_lcdoffset1_1 at p = 0 (dot 1's) fires.
    (ppu.line, ppu.dot) = (130, 1);
    assert!(ppu.m0_source_tail(STAT_SRC_HBLANK));
    ppu.dot = 2;
    assert!(!ppu.m0_source_tail(STAT_SRC_HBLANK));
}

#[test]
fn double_speed_locks_under_the_derived_clock() {
    let mut ppu = derived_cgb();
    ppu.ds = true;
    // oam_access/preread_ds_{1,2}: open at p = 1, blocked at 3;
    // preread_ds_lcdoffset1_{1,2}: 0 and 2.
    for (p, blocked) in [(0, false), (1, false), (2, true), (3, true)] {
        let (l, d) = at_ds(2, p);
        (ppu.line, ppu.dot) = (l, d);
        ppu.line_render_done = l == 1;
        assert_eq!(ppu.oam_read_blocked(), blocked, "p = {p}");
    }
    // cgbpal_m3/cgbpal_read_m3start_ds_{1,2}: open at p = 83, blocked at
    // 85; ..._ds_lcdoffset1_{1,2}: 82 and 84.
    ppu.line_render_done = false;
    ppu.render_finished = false;
    for (p, blocked) in [(82, false), (83, false), (84, true), (85, true)] {
        (ppu.line, ppu.dot) = at_ds(1, p);
        assert_eq!(ppu.pal_ram_blocked(), blocked, "p = {p}");
    }
    // vram_m3/postread_ds_{1,2}, vramw_m3end_ds_{4,5}: VRAM opens with
    // the mode-0 reading.
    (ppu.line, ppu.dot) = (1, 200);
    assert!(ppu.vram_read_blocked());
    assert!(ppu.vram_write_blocked());
    ppu.line_render_done = true;
    assert!(!ppu.vram_read_blocked() && !ppu.vram_write_blocked());
    // hdma_late_enable_ds_{1,2}: an arm sampled at p = -1 gets its block,
    // at 1 none; ..._ds_lcdoffset1_{1,2}: -2 and 0.
    for (p, block) in [(-2, true), (-1, true), (0, false), (1, false)] {
        let (l, d) = at_ds(2, p);
        (ppu.line, ppu.dot) = (l, d);
        ppu.render_finished = l == 1;
        assert_eq!(ppu.hdma_arm_window(), block, "p = {p}");
    }
}
