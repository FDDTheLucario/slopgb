// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The save-state loads right after an FF0F or FF41 write
//! ([`oracle_oam_dma_save_state`], [`oracle_stat_irq_save_state`]). This tree
//! commits such a write one dot into the next M-cycle
//! (`Interconnect::irq_write_commit_lead`), so at the step boundary the PPU
//! stands one dot past the CPU's grid and the run-ahead is owed. This tree's
//! own state carries that dot (`lead_steps`, `lead_rose`, from v40); the
//! oracle's v36 stream has no field for it, so the import leaves it at 0, the
//! next M-cycle ticks the dot a second time, and the loaded PPU stays one dot
//! ahead until the ROM next switches the LCD off. Records that sample the PPU
//! against the CPU in that span move: the `F` lines' `mc=`, and where the CPU's
//! path moves `steps=`, `hram=` and `io=`. On `m2enable/disable_ly0_1` (CGB
//! family) the dot moves line 0's mode-2 rise before the disable write, so the
//! ROM prints 2 where hardware and the oracle give 0 and `vram=`, `fb=` and
//! `lines=` move too.
//!
//! [`write_commit_load`] accepts exactly that difference: this tree's own
//! run saved at the instant traces like the oracle, its state loads back
//! to the same trace, its owed-dot byte is set, and the oracle's import either
//! matches or matches once this tree's two run-ahead bytes are copied into it.
//! [`WRITE_COMMIT_LOADS`] lists how many loads of each case differ.

use super::*;

/// The differing loads of each case: the ROM (a file name), the model and how
/// many of the case's loads right after an FF0F or FF41 write differ from the
/// oracle's import. Every other load of the tests matches outright.
pub(super) const WRITE_COMMIT_LOADS: &[(&str, &str, usize)] = &[
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "agb", 8),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "cgb", 8),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "cgbe", 8),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "dmg", 4),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "dmg0", 4),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "mgb", 4),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "sgb", 4),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "sgb2", 4),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "agb", 7),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "cgb", 7),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "cgbe", 7),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "dmg", 4),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "dmg0", 4),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "mgb", 4),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "sgb", 4),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "sgb2", 4),
    (
        "lyc153_late_ff45_enable_3_dmg08_outE0_cgb04c_outE2.gbc",
        "agb",
        1,
    ),
    (
        "lyc153_late_ff45_enable_3_dmg08_outE0_cgb04c_outE2.gbc",
        "cgb",
        1,
    ),
    (
        "lyc153_late_ff45_enable_3_dmg08_outE0_cgb04c_outE2.gbc",
        "cgbe",
        1,
    ),
    ("m1irq_late_enable_1_dmg08_cgb04c_out2.gbc", "agb", 2),
    ("m1irq_late_enable_1_dmg08_cgb04c_out2.gbc", "cgb", 2),
    ("m1irq_late_enable_1_dmg08_cgb04c_out2.gbc", "cgbe", 2),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "agb", 1),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "cgb", 1),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "cgbe", 1),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "dmg", 1),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "dmg0", 1),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "mgb", 1),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "sgb", 1),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "sgb2", 1),
];

/// The offset of `lead_steps` in `state` (v44), a save of `gb`: the interconnect
/// stream writes HRAM (127 bytes), `ext_bus`, `ext_bus_at` (8), IF, IE, then
/// `lead_steps` and `lead_rose`, so it is found from the one HRAM image in the
/// stream, with IE checked at its place. A layout change fails here.
fn lead_offset(gb: &GameBoy, state: &[u8]) -> Result<usize, String> {
    let hram: Vec<u8> = (0xFF80..=0xFFFE).map(|a| gb.debug_read(a)).collect();
    let at: Vec<usize> = state
        .windows(hram.len())
        .enumerate()
        .filter(|(_, w)| *w == hram)
        .map(|(i, _)| i)
        .collect();
    let [p] = at[..] else {
        return Err(format!("the HRAM image is in the state {} times", at.len()));
    };
    if state.get(p + 137) != Some(&gb.debug_read(0xFFFF)) {
        return Err("IE is not 137 bytes after the HRAM start".to_owned());
    }
    Ok(p + 138)
}

/// A load at T-cycle `at` that follows an FF0F or FF41 write against the
/// oracle's run on from the same instant: `Ok(false)` when it matches,
/// `Ok(true)` when it differs only in the owed run-ahead dot, an error for
/// anything else.
pub(super) fn write_commit_load(
    rom: &Path,
    model: &str,
    at: u64,
    frames: u32,
) -> Result<bool, String> {
    let fail = |what: &str, d: String| format!("load at {at}: {what}: {d}");
    let saved = oracle_from(rom, model, at, frames)?;
    // This tree's run saved at the same instant traces like the oracle's.
    let run = trace::Run {
        save_at: Some(at),
        ..run_of(frames, None)
    };
    let t = trace::trace(&mut local_machine(rom, model, None)?, run);
    let state = t.state.ok_or("no state saved")?;
    let i = t
        .lines
        .iter()
        .position(|l| l.starts_with("save "))
        .ok_or("no save line")?;
    if t.lines[i] != format!("save {}", saved.at) {
        return Err(fail("this tree saves at another cycle", t.lines[i].clone()));
    }
    let straight: Vec<String> = t.lines[..1]
        .iter()
        .chain(&t.lines[i + 1..])
        .cloned()
        .collect();
    if let Some(j) = first_diff(&straight, &saved.lines) {
        return Err(fail(
            "this tree's own run differs",
            describe(&straight, &saved.lines, j),
        ));
    }
    // Its own state loads into a fresh machine and traces the same.
    let own = local_machine(rom, model, Some(&state))?;
    let trip = trace::trace(
        &mut local_machine(rom, model, Some(&state))?,
        run_of(frames, None),
    );
    if let Some(j) = first_diff(&trip.lines, &straight) {
        return Err(fail(
            "its own round trip differs",
            describe(&trip.lines, &straight, j),
        ));
    }
    // The owed dot is set there.
    let lead = lead_offset(&own, &state)?;
    if state[lead] == 0 {
        return Err(fail("no run-ahead dot is owed", String::new()));
    }
    // The oracle's import matches, or matches with this tree's two bytes.
    let imp = local_trace(rom, model, run_of(frames, None), Some(&saved.state))?.lines;
    if imp == saved.lines {
        return Ok(false);
    }
    let imported = local_machine(rom, model, Some(&saved.state))?;
    let mut patched = imported.save_state();
    let at_lead = lead_offset(&imported, &patched)?;
    patched[at_lead..at_lead + 2].copy_from_slice(&state[lead..lead + 2]);
    let fixed = local_trace(rom, model, run_of(frames, None), Some(&patched))?.lines;
    match first_diff(&fixed, &saved.lines) {
        None => Ok(true),
        Some(j) => Err(fail(
            "differs beyond the owed run-ahead dot",
            describe(&fixed, &saved.lines, j),
        )),
    }
}

/// Fails unless a case's `differing` loads are the count [`WRITE_COMMIT_LOADS`]
/// lists for it (none when unlisted).
pub(super) fn write_commit_exact(rom: &Path, model: &str, differing: usize) -> Result<(), String> {
    let listed = WRITE_COMMIT_LOADS
        .iter()
        .find(|(path, m, _)| rom.ends_with(path) && *m == model)
        .map_or(0, |e| e.2);
    if differing == listed {
        return Ok(());
    }
    Err(format!(
        "WRITE_COMMIT_LOADS lists {listed} loads right after an FF0F or FF41 write that \
         differ, {differing} do"
    ))
}
