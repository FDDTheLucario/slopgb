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

/// The OAM fill of the oracle probes in
/// docs/rederivation/small-items/oam-bug-probes.tsv:
/// byte `i` holds `(swap(i) ^ $5B) + i`.
fn probe_oam(p: &mut Ppu) {
    for (i, byte) in p.oam.iter_mut().enumerate() {
        let i = i as u8;
        *byte = (i.rotate_left(4) ^ 0x5B).wrapping_add(i);
    }
}

/// Pan Docs "Read During Increase/Decrease", row 4 (byte base $20): the
/// preceding row's first word is rewritten, that row is copied to the
/// accessed row and two rows back, then the read pattern applies. The
/// expected bytes are an oracle probe (`LD A,[HL+]` at line 1, dots 16-19).
#[test]
fn oam_bug_read_increase_matches_pan_docs_pattern() {
    let mut p = oam_bug_ppu(1, 16);
    probe_oam(&mut p);
    let before = p.oam;
    p.oam_bug(OamBugKind::ReadIncrease);
    let mut want = before;
    want[0x10..0x18].copy_from_slice(&[0xF2, 0xE3, 0x14, 0x05, 0xB6, 0xA7, 0xD8, 0xC9]);
    want[0x20..0x28].copy_from_slice(&[0xF2, 0xE3, 0x14, 0x05, 0xB6, 0xA7, 0xD8, 0xC9]);
    assert_eq!(p.oam, want);
}

/// Pan Docs: the read-during-increase rewrite skips the first four rows and
/// the last; those take the plain read pattern (oracle probes on rows 1-3
/// and 19 agree).
#[test]
fn oam_bug_read_increase_on_rows_1_3_and_19_is_a_plain_read() {
    for dot in [4u16, 8, 12, 76] {
        let mut a = oam_bug_ppu(1, dot);
        probe_oam(&mut a);
        let mut b = a.clone();
        a.oam_bug(OamBugKind::ReadIncrease);
        b.oam_bug(OamBugKind::Read);
        assert_eq!(a.oam, b.oam, "dot {dot}");
    }
}

/// A DMG OAM write landing in a line's first M-cycle (dots 0-3, the scan's
/// row 0) rewrites row 0 from the written row: its first word by Pan Docs'
/// write formula with b = the written row's first word and c = the word
/// written, the other three words copied. Oracle probes: `LD [HL],$FF` at
/// $FE45 and $FE9A on lines 1, 2, 143 and a later frame's line 0.
#[test]
fn oam_write_at_line_start_rewrites_row_zero() {
    for (addr, row0) in [
        (0x45u16, [0x5B, 0xDC, 0xC1, 0xB2, 0x63, 0xFF, 0x85, 0x76]),
        (0x9A, [0x7B, 0x5D, 0xFF, 0x7D, 0x2E, 0x1F, 0x50, 0x41]),
    ] {
        for dot in 0..4 {
            let mut p = oam_bug_ppu(1, dot);
            probe_oam(&mut p);
            p.write(0xFE00 + addr, 0xFF);
            assert_eq!(p.oam[usize::from(addr)], 0xFF, "the write lands");
            assert_eq!(p.oam[..8], row0, "row 0 after ${addr:02X} at dot {dot}");
        }
    }
}

#[test]
fn oam_write_line_start_glitch_spares_other_writes() {
    // Hblank, a VBlank line's start and the LCD-on line: the write lands
    // and row 0 stays.
    let mut cases = vec![oam_bug_ppu(1, 300), oam_bug_ppu(144, 0)];
    let mut p = dmg();
    p.write(0xFF40, 0x81);
    cases.push(p);
    for mut p in cases {
        probe_oam(&mut p);
        let before = p.oam;
        p.write(0xFE45, 0xFF);
        assert_eq!(p.oam[0x45], 0xFF);
        assert_eq!(p.oam[..8], before[..8], "line {} dot {}", p.line, p.dot);
    }
}

/// CGB-family OAM has no scan corruption (Pan Docs); the oracle probe's
/// write there is locked out anyway, so the hook is called directly.
#[test]
fn oam_write_line_start_glitch_is_dmg_family_only() {
    let mut p = cgb();
    p.write(0xFF40, 0x81);
    run_to(&mut p, 1, 0);
    probe_oam(&mut p);
    let before = p.oam;
    p.oam_write_line_start_glitch(0x45);
    assert_eq!(p.oam, before);
}
