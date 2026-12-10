// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The STAT fuzz's window-decision instants (`docs/rederivation/ppu-window.md`).

use super::*;

/// The STAT fuzz instants where the window machine follows the 2026-12-08
/// decision (docs/rederivation/ppu-window.md, "Decision (2026-12-08)"; the
/// finding on each line): the fuzz ROM, the models, and the T-cycle that
/// ends the oracle's step holding the first differing record. There the
/// comparison resumes from the oracle's state on the next line
/// ([`window_decision`]); a listed instant that stops differing fails the
/// case, so the list stays exact.
pub(super) const STAT_FUZZ_WINDOW_EXEMPT: &[(&str, &[&str], u64)] = &[
    // Finding 4: a DMG LCDC.5 clear on an armed line before the start (line
    // 60, WX $EB, SCX & 7 = 6; line 75, WX $A0, SCX & 7 = 3).
    ("stat_seed1.gbc", DMG_FAMILY, 600_312),
    ("stat_seed3.gbc", DMG_FAMILY, 436_816),
    // Finding 6: objects after a WX rewrite inside the drawing window (line
    // 13, double speed, a WX 0 window rewritten to $BB, two objects after it).
    ("stat_seed1.gbc", CGB_FAMILY, 76_966),
    // Finding 6's LCDC.5-clear case: the object charge after an LCDC.5 clear
    // inside the drawing window (line 138, double speed, WX 1, two objects
    // after it).
    ("stat_seed7.gbc", CGB_FAMILY, 143_736),
];

/// The [`STAT_FUZZ_WINDOW_EXEMPT`] instants of `rom` on `model`.
pub(super) fn window_decision_instants<'a>(
    rom: &'a Path,
    model: &'a str,
) -> impl Iterator<Item = u64> + 'a {
    STAT_FUZZ_WINDOW_EXEMPT
        .iter()
        .filter(move |(name, models, _)| rom.ends_with(name) && models.contains(&model))
        .map(|e| e.2)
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
pub(super) fn window_decision(
    rom: &Path,
    model: &str,
    theirs: &[String],
    j: usize,
) -> Option<(u64, u64)> {
    let step = step_cycles(step_at(theirs, j)?);
    window_decision_instants(rom, model).find(|t| *t == step)?;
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
