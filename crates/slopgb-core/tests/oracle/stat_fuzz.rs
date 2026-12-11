// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The STAT fuzz's window-decision instants and their signatures
//! (`docs/rederivation/ppu-window.md`).

use super::*;

/// What a listed instant must show of the machine here: the [`Window`] at
/// the end of our step that covers it.
pub(super) type Signature = fn(&Window) -> bool;

/// The STAT fuzz instants where the window machine follows the evidence
/// against the oracle (docs/rederivation/ppu-window.md, "Decision
/// (2026-12-08)" and "De-bias: ROM-source analysis"; the finding or item on
/// each line): the fuzz ROM, the models, the T-cycle that ends the oracle's
/// step holding the first differing record, and the [`Signature`] our step
/// there must have. There the comparison resumes from the oracle's state on
/// the next line ([`window_decision`]); a listed instant that stops
/// differing, or whose signature fails, fails the case, so the list stays
/// exact. The findings' entries (4 and 6) carry [`any_step`]: they were
/// listed by instant alone.
pub(super) const STAT_FUZZ_WINDOW_EXEMPT: &[(&str, &[&str], u64, Signature)] = &[
    // Finding 4: a DMG LCDC.5 clear on an armed line before the start (line
    // 60, WX $EB, SCX & 7 = 6; line 75, WX $A0, SCX & 7 = 3).
    ("stat_seed1.gbc", DMG_FAMILY, 600_312, any_step),
    ("stat_seed3.gbc", DMG_FAMILY, 436_816, any_step),
    // Finding 6's LCDC.5-clear case: the object charge after an LCDC.5 clear
    // inside the drawing window (line 138, double speed, WX 1, two objects
    // after it).
    ("stat_seed7.gbc", CGB_FAMILY, 143_736, any_step),
    // De-bias D4: a WX = 0 window under a fine scroll aligns objects on its
    // own tiles, one instant per line it moves (`wx0_grid`).
    ("stat_seed1.gbc", DMG_FAMILY, 14_080, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 14_532, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 14_984, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 15_440, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 15_888, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 16_344, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 16_808, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 17_312, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 17_736, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 18_224, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 18_676, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 19_596, wx0_grid),
    ("stat_seed1.gbc", DMG_FAMILY, 22_288, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 72_408, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 72_866, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 73_336, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 73_792, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 74_236, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 74_694, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 75_152, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 75_604, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 76_052, wx0_grid),
    ("stat_seed1.gbc", CGB_FAMILY, 76_514, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 316_282, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 316_738, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 317_170, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 317_640, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 318_096, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 319_452, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 319_904, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 320_360, wx0_grid),
    ("stat_seed3.gbc", CGB_FAMILY, 320_816, wx0_grid),
];

/// No condition beyond the instant (the findings' entries).
pub(super) fn any_step(_: &Window) -> bool {
    true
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
/// `windows` are our steps' [`Window`]s: the first step ending at or after the
/// oracle's must pass the entry's [`Signature`].
pub(super) fn window_decision(
    rom: &Path,
    model: &str,
    theirs: &[String],
    j: usize,
    windows: &[Window],
) -> Option<(u64, u64)> {
    let step = step_cycles(step_at(theirs, j)?);
    let (_, signature) = window_decision_entries(rom, model).find(|e| e.0 == step)?;
    let ours = windows.get(windows.partition_point(|w| w.0 < step))?;
    if !signature(ours) {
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
    assert!(wx0_grid(&(1, 7, true, 0, 34)));
    assert!(!wx0_grid(&(1, 7, false, 0, 34)), "no window started");
    assert!(!wx0_grid(&(1, 7, true, 1, 34)), "WX is not 0");
    assert!(!wx0_grid(&(1, 7, true, 0, 32)), "SCX & 7 is 0");
}
