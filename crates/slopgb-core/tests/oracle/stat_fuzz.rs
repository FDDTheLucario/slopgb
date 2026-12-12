// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The STAT fuzz's window-decision instants and their signatures
//! (`docs/rederivation/ppu-window.md`).

use super::*;

/// What a listed instant must show: the [`Window`] at the end of our step
/// that covers it, and our and the oracle's first differing line.
pub(super) type Signature = fn(&Window, &str, &str) -> bool;

/// The STAT fuzz instants where the window machine follows the evidence
/// against the oracle (docs/rederivation/ppu-window.md, "Decision
/// (2026-12-08)" and "De-bias: ROM-source analysis"; the finding or item on
/// each line): the fuzz ROM, the models, the T-cycle that ends the oracle's
/// step holding the first differing record, and the [`Signature`] our step
/// there must have. There the comparison resumes from the oracle's state on
/// the next line ([`window_decision`]); a listed instant that stops
/// differing, or whose signature fails, fails the case, so the list stays
/// exact. Every signature holds [`mode_end_moved`] of the first differing
/// lines: the difference is the line's mode-3 end (or what a moved end does
/// to the CPU), nothing else.
pub(super) const STAT_FUZZ_WINDOW_EXEMPT: &[(&str, &[&str], u64, Signature)] = &[
    // Finding 4: a DMG LCDC.5 clear on an armed line before the start (line
    // 60, WX $EB, SCX & 7 = 6; line 75, WX $A0, SCX & 7 = 3).
    ("stat_seed1.gbc", DMG_FAMILY, 600_312, finding4),
    ("stat_seed3.gbc", DMG_FAMILY, 436_816, finding4),
    // Finding 6's LCDC.5-clear case: the object charge after an LCDC.5 clear
    // inside the drawing window (line 138, double speed, WX 1, two objects
    // after it).
    ("stat_seed7.gbc", CGB_FAMILY, 143_736, finding6),
    // De-bias D4: a WX = 0 window under a fine scroll aligns objects on its
    // own tiles, one instant per line it moves (`wx0_grid`).
    ("stat_seed1.gbc", DMG_FAMILY, 14_080, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 14_532, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 14_984, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 15_440, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 15_888, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 16_344, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 16_808, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 17_312, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 17_736, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 18_224, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 18_676, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 19_596, d4_instant),
    ("stat_seed1.gbc", DMG_FAMILY, 22_288, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 72_408, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 72_866, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 73_336, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 73_792, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 74_238, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 74_694, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 75_152, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 75_610, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 76_054, d4_instant),
    ("stat_seed1.gbc", CGB_FAMILY, 76_514, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 316_282, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 316_738, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 317_170, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 317_640, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 318_096, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 319_452, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 319_904, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 320_360, d4_instant),
    ("stat_seed3.gbc", CGB_FAMILY, 320_816, d4_instant),
];

/// Finding 4 (an LCDC.5 clear on an armed line before the start): no window
/// has started on the line.
pub(super) fn finding4(w: &Window, ours: &str, theirs: &str) -> bool {
    !w.2 && mode_end_moved(ours, theirs)
}

/// Finding 6 (objects after a WX rewrite or LCDC.5 clear inside the drawing
/// window): a window has started on the line.
pub(super) fn finding6(w: &Window, ours: &str, theirs: &str) -> bool {
    w.2 && mode_end_moved(ours, theirs)
}

/// De-bias D4: the line of [`wx0_grid`] and a moved mode-3 end.
pub(super) fn d4_instant(w: &Window, ours: &str, theirs: &str) -> bool {
    wx0_grid(w) && mode_end_moved(ours, theirs)
}

/// Whether the first differing pair of lines is a moved mode-3 end: two `M`
/// records with the same access and value whose reads are equal but for STAT
/// bits 0-1 (equal or swapped 0 and 3) and IF bit 1, at least one of them
/// differing; or two `S` lines whose step end (the T-cycle field) differs,
/// the CPU state after a dispatch or HALT wake that a moved IF bit shifted.
pub(super) fn mode_end_moved(ours: &str, theirs: &str) -> bool {
    const IF: usize = 2; // MCYCLE_READS: DIV, TIMA, IF, STAT, ...
    const STAT: usize = 3;
    if ours.starts_with("S ") && theirs.starts_with("S ") {
        return ours.len() >= 52 && theirs.len() >= 52 && step_cycles(ours) != step_cycles(theirs);
    }
    if !(ours.starts_with("M ") && theirs.starts_with("M ")) {
        return false;
    }
    let (Some((ra, aa, va)), Some((rb, ab, vb))) = (parse_record(ours), parse_record(theirs))
    else {
        return false;
    };
    let modes = (ra[STAT] & 3, rb[STAT] & 3);
    ra.len() == rb.len()
        && aa == ab
        && va == vb
        && (0..ra.len()).all(|k| k == IF || k == STAT || ra[k] == rb[k])
        && ra[IF] & !2 == rb[IF] & !2
        && ra[STAT] & !3 == rb[STAT] & !3
        && (modes.0 == modes.1 || matches!(modes, (0, 3) | (3, 0)))
        && ra != rb
}

/// De-bias D4 (a WX = 0 window aligns objects on the window's own tiles
/// under a fine scroll): the line has a started window, WX is 0 and SCX & 7
/// is not (the two grids agree at SCX & 7 = 0).
pub(super) fn wx0_grid(w: &Window) -> bool {
    w.2 && w.3 == 0 && w.4 & 7 != 0
}

/// The [`STAT_FUZZ_WINDOW_EXEMPT`] entries of `rom` on `model`: instant and
/// signature.
pub(super) fn window_decision_entries<'a>(
    rom: &'a Path,
    model: &'a str,
) -> impl Iterator<Item = (u64, Signature)> + 'a {
    STAT_FUZZ_WINDOW_EXEMPT
        .iter()
        .filter(move |(name, models, ..)| rom.ends_with(name) && models.contains(&model))
        .map(|e| (e.2, e.3))
}

/// The [`STAT_FUZZ_WINDOW_EXEMPT`] instants of `rom` on `model`.
pub(super) fn window_decision_instants<'a>(
    rom: &'a Path,
    model: &'a str,
) -> impl Iterator<Item = u64> + 'a {
    window_decision_entries(rom, model).map(|e| e.0)
}

/// The `S` line of the step holding line `j` of a dump.
pub(super) fn step_at(lines: &[String], j: usize) -> Option<&str> {
    if lines.get(j)?.starts_with("S ") {
        return Some(&lines[j]);
    }
    lines[..j]
        .iter()
        .rev()
        .find(|l| l.starts_with("S "))
        .map(String::as_str)
}

/// The LY an `M` line read.
pub(super) fn record_ly(m: &str) -> Option<u8> {
    let reads = m.split(' ').nth(1)?;
    u8::from_str_radix(reads.get(8..10)?, 16).ok()
}

/// When the oracle's dump `theirs` first differs at line `j` in a step that
/// [`STAT_FUZZ_WINDOW_EXEMPT`] lists for `rom` on `model`: that step's end,
/// and where to resume ([`resume_after`] the first step on a later line).
/// `lines` are our dump and the oracle's; `windows` are our steps'
/// [`Window`]s: the first step ending at or after the oracle's, with the
/// first differing pair, must pass the entry's [`Signature`].
pub(super) fn window_decision(
    rom: &Path,
    model: &str,
    lines: (&[String], &[String]),
    j: usize,
    windows: &[Window],
) -> Option<(u64, u64)> {
    let theirs = lines.1;
    let step = step_cycles(step_at(theirs, j)?);
    let (_, signature) = window_decision_entries(rom, model).find(|e| e.0 == step)?;
    let window = windows.get(windows.partition_point(|w| w.0 < step))?;
    if !signature(window, lines.0.get(j)?, theirs.get(j)?) {
        return None;
    }
    let ly = theirs[..=j]
        .iter()
        .rev()
        .find(|l| l.starts_with("M "))
        .and_then(|l| record_ly(l))?;
    let next = theirs[j..]
        .iter()
        .position(|l| l.starts_with("M ") && record_ly(l) != Some(ly))?;
    let line_start = step_cycles(step_at(theirs, j + next)?);
    Some((step, resume_after(theirs, line_start)))
}

/// Where the comparison resumes after an exempt rise that the CPU saw, in
/// the step ending at T-cycle `cycles`: the end of that step in the oracle's
/// dump `theirs`, or of the first later step that writes neither FF0F nor
/// FF41 (their one-dot write-commit borrow is not in a save state:
/// [`oracle_oam_dma_save_state`]).
pub(super) fn resume_after(theirs: &[String], cycles: u64) -> u64 {
    let writes = |m: &[&str]| {
        m.iter()
            .any(|l| l.contains(" w FF0F ") || l.contains(" w FF41 "))
    };
    steps_of(theirs)
        .iter()
        .map(|(s, m)| (step_cycles(s), m))
        .find(|(end, m)| *end >= cycles && !writes(m))
        .map_or(cycles, |(end, _)| end)
}

#[test]
fn the_wx0_grid_signature_needs_a_started_wx0_window_under_a_fine_scroll() {
    assert!(wx0_grid(&(1, 7, true, 0, 34, false)));
    assert!(!wx0_grid(&(1, 7, false, 0, 34, false)), "no window started");
    assert!(!wx0_grid(&(1, 7, true, 1, 34, false)), "WX is not 0");
    assert!(!wx0_grid(&(1, 7, true, 0, 32, false)), "SCX & 7 is 0");
}

#[test]
fn a_moved_mode_end_is_four_kinds_of_pair_and_nothing_else() {
    let m = |if_: u8, stat: u8, ly: u8, access: &str| {
        format!("M 3500{if_:02X}{stat:02X}{ly:02X}FFF1000003 {access}")
    };
    let a = "- 0000 00";
    // The measured kinds: STAT 0 <-> 3, IF bit 1, both, and the S line.
    assert!(mode_end_moved(&m(0xE6, 0x8B, 3, a), &m(0xE6, 0x88, 3, a)));
    assert!(mode_end_moved(&m(0xE6, 0x88, 3, a), &m(0xE4, 0x88, 3, a)));
    assert!(mode_end_moved(&m(0xF2, 0x98, 3, a), &m(0xF0, 0x9B, 3, a)));
    let s = |b: u8, end: u8| {
        format!("S BF40D0140000FEA0FEFFA70301000000{b:02X}18{end:02X}000000000000")
    };
    assert!(mode_end_moved(&s(0, 0x37), &s(0, 0x36)));
    // Not: LY or DIV, IF bit 0, STAT 0 <-> 2, an access value, equal lines,
    // S lines with the same step end.
    assert!(!mode_end_moved(&m(0xE6, 0x88, 3, a), &m(0xE6, 0x88, 4, a)));
    let div = m(0xE6, 0x88, 3, a).replacen("3500", "3600", 1);
    assert!(!mode_end_moved(&m(0xE6, 0x88, 3, a), &div));
    assert!(!mode_end_moved(&m(0xE6, 0x88, 3, a), &m(0xE7, 0x88, 3, a)));
    assert!(!mode_end_moved(&m(0xE6, 0x88, 3, a), &m(0xE6, 0x8A, 3, a)));
    assert!(!mode_end_moved(
        &m(0xE6, 0x8B, 3, "r 04EA FD"),
        &m(0xE6, 0x88, 3, "r 04EA FE")
    ));
    assert!(!mode_end_moved(&m(0xE6, 0x88, 3, a), &m(0xE6, 0x88, 3, a)));
    assert!(!mode_end_moved(&s(0, 0x37), &s(1, 0x37)));
}
