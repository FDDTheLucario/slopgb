// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `mod_tests` — oam_bug tests (split for file size).

use super::*;

/// blargg oam_bug/4-scanline_timing + 5-timing_bug pin the corruptible
/// window in M-cycle units: the access covering dots 0-3 of a visible
/// line corrupts the first row and the one covering dots 72-75 the
/// last, while 76-79 (and everything later) is clean. Under
/// tick-then-access the accessing CPU observes state(T) with the cycle
/// covering T-4..T, so rows 8..=0x98 map to T in 4..80.
#[test]
fn oam_bug_row_window_tracks_scan() {
    let mut p = dmg();
    assert_eq!(p.oam_bug_row(), None, "LCD off");
    p.write(0xFF40, 0x81);
    // Glitch line: no OAM scan (lcdon_timing-GS), never vulnerable.
    for _ in 0..GLITCH_LINE_DOTS {
        assert_eq!(p.oam_bug_row(), None, "glitch line dot {}", p.dot);
        p.tick();
    }
    // Steady visible line: rows step every 4 dots through 4..80.
    for line in [1u8, 2, 143] {
        run_to(&mut p, line, 0);
        for dot in 0..456u16 {
            let expect = if (4..80).contains(&dot) {
                Some((dot / 4 * 8) as u8)
            } else {
                None
            };
            assert_eq!(p.oam_bug_row(), expect, "line {line} dot {dot}");
            p.tick();
        }
    }
    // VBlank lines never scan.
    run_to(&mut p, 144, 0);
    for _ in 0..456 {
        assert_eq!(p.oam_bug_row(), None, "vblank dot {}", p.dot);
        p.tick();
    }
}

#[test]
fn oam_bug_write_pattern_formula() {
    // Dot 16 -> row 0x20 (row 4).
    let mut p = oam_bug_ppu(1, 16);
    let before = p.oam;
    p.oam_bug(OamBugKind::Write);
    let row = 0x20;
    for i in 0..2 {
        let (a, b, c) = (before[row + i], before[row - 8 + i], before[row - 4 + i]);
        assert_eq!(p.oam[row + i], ((a ^ c) & (b ^ c)) ^ c, "glitched byte {i}");
    }
    for i in 2..8 {
        assert_eq!(p.oam[row + i], before[row - 8 + i], "copied byte {i}");
    }
    for (i, &byte) in p.oam.iter().enumerate() {
        if !(row..row + 8).contains(&i) {
            assert_eq!(byte, before[i], "byte {i} outside the row untouched");
        }
    }
}

#[test]
fn oam_bug_write_pattern_first_row_references_row_zero() {
    // Dot 4 -> row 8: operands come from row 0, which stays intact.
    let mut p = oam_bug_ppu(1, 4);
    let before = p.oam;
    p.oam_bug(OamBugKind::Write);
    let (a, b, c) = (before[8], before[0], before[4]);
    assert_eq!(p.oam[8], ((a ^ c) & (b ^ c)) ^ c);
    assert_eq!(p.oam[..8], before[..8], "row 0 untouched");
}

#[test]
fn oam_bug_read_pattern_formula() {
    let mut p = oam_bug_ppu(1, 16);
    let row = 0x20;
    // a & c sets bits b lacks, so a glitched word differs from b.
    p.oam[row..row + 2].copy_from_slice(&[0x42, 0x42]);
    p.oam[row - 4..row - 2].copy_from_slice(&[0x42, 0x42]);
    let before = p.oam;
    p.oam_bug(OamBugKind::Read);
    for i in 0..2 {
        let (a, b, c) = (before[row + i], before[row - 8 + i], before[row - 4 + i]);
        let glitched = b | (a & c);
        assert_ne!(glitched, b, "operands discriminate byte {i}");
        assert_eq!(p.oam[row + i], glitched, "current row byte {i}");
        assert_eq!(
            p.oam[row - 8 + i],
            before[row - 8 + i],
            "preceding row byte {i}"
        );
    }
    for i in 2..8 {
        assert_eq!(p.oam[row + i], before[row - 8 + i], "copied byte {i}");
        assert_eq!(p.oam[row - 8 + i], before[row - 8 + i], "prev tail intact");
    }
}

/// Pan Docs "OAM Corruption Bug": a read corrupts only the accessed row, so a
/// read on row 1 leaves row 0 (objects 0 and 1) intact.
#[test]
fn oam_bug_read_on_row_one_leaves_row_zero_intact() {
    let mut p = oam_bug_ppu(1, 4); // dot 4 -> row 8 (row 1)
    p.oam[..2].copy_from_slice(&[0x00, 0x00]); // b: row 0 word 0
    p.oam[4..6].copy_from_slice(&[0xFF, 0xFF]); // c: row 0 word 2
    p.oam[8..10].copy_from_slice(&[0xF0, 0x0F]); // a: row 1 word 0
    let before = p.oam;
    p.oam_bug(OamBugKind::Read);
    assert_eq!(p.oam[8..10], [0xF0, 0x0F], "row 1 word 0 = b | (a & c)");
    assert_eq!(p.oam[10..16], before[2..8], "row 1 tail copies row 0");
    assert_eq!(p.oam[..8], before[..8], "row 0 untouched");
}

#[test]
fn oam_bug_read_pattern_on_uniform_oam_is_invisible() {
    // blargg 3-non_causes tolerates read corruption only because
    // b | (a & c) is the identity on uniform data.
    let mut p = oam_bug_ppu(1, 16);
    p.oam = [0x5A; 0xA0];
    p.oam_bug(OamBugKind::Read);
    assert_eq!(p.oam, [0x5A; 0xA0]);
}

#[test]
fn oam_bug_read_increase_pattern_at_row_4_and_up() {
    let mut p = oam_bug_ppu(1, 16);
    let before = p.oam;
    p.oam_bug(OamBugKind::ReadIncrease);
    let row = 0x20;
    // Glitched first word lands in the *preceding* row, then that row
    // (glitched word included) is copied to both the current row and
    // two rows back (SameBoy v0.12.1 GB_trigger_oam_bug_read_increase;
    // the trailing plain read corruption is a no-op after the copy).
    let mut expect_prev = [0u8; 8];
    expect_prev.copy_from_slice(&before[row - 8..row]);
    for i in 0..2 {
        let (a, b, c, d) = (
            before[row - 0x10 + i],
            before[row - 8 + i],
            before[row + i],
            before[row - 4 + i],
        );
        expect_prev[i] = (b & (a | c | d)) | (a & c & d);
    }
    for (i, &expect) in expect_prev.iter().enumerate() {
        assert_eq!(p.oam[row - 0x10 + i], expect, "two rows back {i}");
        assert_eq!(p.oam[row - 8 + i], expect, "preceding row {i}");
        assert_eq!(p.oam[row + i], expect, "current row {i}");
    }
    for (i, &byte) in p.oam.iter().enumerate() {
        if !(row - 0x10..row + 8).contains(&i) {
            assert_eq!(byte, before[i], "byte {i} outside the rows untouched");
        }
    }
}

#[test]
fn oam_bug_read_increase_in_first_rows_is_plain_read() {
    // Rows 1..=3 (and the last row) skip the special pattern: SameBoy
    // v0.12.1 guards 0x20 <= row < 0x98. Dot 8 -> row 0x10.
    let mut p = oam_bug_ppu(1, 8);
    let mut reference = oam_bug_ppu(1, 8);
    p.oam_bug(OamBugKind::ReadIncrease);
    reference.oam_bug(OamBugKind::Read);
    assert_eq!(p.oam, reference.oam);

    // Dot 76 -> row 0x98 (the last row): also plain read only.
    let mut p = oam_bug_ppu(1, 76);
    let mut reference = oam_bug_ppu(1, 76);
    p.oam_bug(OamBugKind::ReadIncrease);
    reference.oam_bug(OamBugKind::Read);
    assert_eq!(p.oam, reference.oam);
}

#[test]
fn oam_bug_outside_window_is_a_no_op() {
    for dot in [0u16, 80, 200, 300] {
        let mut p = oam_bug_ppu(1, dot);
        let before = p.oam;
        p.oam_bug(OamBugKind::Write);
        p.oam_bug(OamBugKind::Read);
        p.oam_bug(OamBugKind::ReadIncrease);
        assert_eq!(p.oam, before, "dot {dot}");
    }
}

/// A DMG write that lands while the scan still sits on row 0 — the
/// line-start dots before its first row fetch — also glitches row 0 against
/// the written row: row 0's first word becomes `((a ^ c) & (b ^ c)) ^ c`
/// (a = row 0, b = the written row, c = the written word) and the rest of
/// row 0 copies the written row (SameBoy memory.c `write_high_memory`,
/// `accessed_oam_row == 0`; age oam-write-dmgC).
#[test]
fn oam_write_on_scan_row_0_glitches_row_0() {
    let mut p = oam_bug_ppu(1, 0);
    let before = p.oam;
    p.write(0xFE0C, 0x81);
    let mut expect = before;
    expect[0x0C] = 0x81;
    for i in 0..2 {
        let (a, b, c) = (before[i], expect[0x08 + i], expect[0x0C + i]);
        expect[i] = ((a ^ c) & (b ^ c)) ^ c;
    }
    for i in 2..8 {
        expect[i] = expect[0x08 + i];
    }
    assert_eq!(p.oam, expect);

    // Not on the CGB (no OAM bug), and not on the LCD-enable line (no scan).
    let mut c = Ppu::new(Model::Cgb);
    c.write(0xFF40, 0x81);
    run_to(&mut c, 2, 0);
    c.oam = before;
    c.write(0xFE0C, 0x81);
    assert_eq!(c.oam[..8], before[..8], "CGB row 0 untouched");
    let mut g = dmg();
    g.write(0xFF40, 0x81);
    g.oam = before;
    g.write(0xFE0C, 0x81);
    assert_eq!(g.oam[..8], before[..8], "LCD-enable line row 0 untouched");
}
