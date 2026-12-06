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
    ly(cgb, l, d)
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
fn default_clock_is_legacy() {
    assert_eq!(LineClock::default(), LineClock::Legacy);
    assert_eq!(Ppu::new(Model::Cgb).line_clock(), LineClock::Legacy);
    assert_eq!(Ppu::new(Model::Dmg).line_clock(), LineClock::Legacy);
}

#[test]
fn ly_changes_at_p0_and_a_cgb_read_on_it_sees_old_and_new() {
    // offset3_lyc98int_ly_count_1 (p = -1: old), lycint_ly_ds_2 (p = 1: new).
    assert_eq!(ly_at(true, 6, -1), 5);
    assert_eq!(ly_at(true, 6, 1), 6);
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
    // offset1_lyc98int_ly_count_1 (p = 5: $99), lycint152_ly153_3 (p = 6: 0).
    assert_eq!(ly_at(true, 153, 1), 153);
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
fn cgb_line_0_keeps_mode_1_until_mode_2() {
    // mooneye ppu/stat_irq_blocking polls for mode 0 at p = 2 of line 0 and
    // must keep waiting; offset3_lyc99int_m2stat_count_2 reads mode 2 at 3.
    assert_eq!(line_start_mode(true, 0, 0), Some(1));
    assert_eq!(line_start_mode(true, 0, 1), Some(2));
    // Lines 1..143 read mode 0 there on both models.
    assert_eq!(line_start_mode(true, 1, 0), Some(0));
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
