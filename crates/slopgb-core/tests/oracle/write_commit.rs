// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The save-state loads right after an FF0F or FF41 write
//! ([`oracle_oam_dma_save_state`], [`oracle_stat_irq_save_state`]): such a
//! write's commit can still be in flight at the step boundary, and neither
//! side's state carries it, so the frame hash of the first loaded frame
//! (`mc=`, over every M-cycle record) differs from the oracle's, and where
//! the CPU then takes the interrupt a step apart, the step count and the HRAM
//! and I/O hashes of its frame lines. No other line does, but for 21 loads (7 on each of three models) of `disable_ly0_1`, where the picture follows. Each such load is compared here: it may match, or differ as
//! [`commit_keys_only`] says, and [`WRITE_COMMIT_LOADS`] lists how many differ
//! per case, so a load that stops differing (or starts) fails.

use super::*;

/// The differing loads of each case: the ROM (a file name), the model, how
/// many of the case's loads right after an FF0F or FF41 write differ from the
/// oracle's only as [`commit_keys_only`] says, and how many differ beyond it
/// (`disable_ly0_1` on the CGB family: 7 loads each). Every other load
/// of the tests matches outright.
pub(super) const WRITE_COMMIT_LOADS: &[(&str, &str, usize, usize)] = &[
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "agb", 1, 7),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "cgb", 1, 7),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "cgbe", 1, 7),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "dmg", 4, 0),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "dmg0", 4, 0),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "mgb", 4, 0),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "sgb", 4, 0),
    ("disable_ly0_1_dmg08_out2_cgb04c_out0.gbc", "sgb2", 4, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "agb", 7, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "cgb", 7, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "cgbe", 7, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "dmg", 4, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "dmg0", 4, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "mgb", 4, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "sgb", 4, 0),
    ("late_enable_1_dmg08_cgb04c_out2.gbc", "sgb2", 4, 0),
    (
        "lyc153_late_ff45_enable_3_dmg08_outE0_cgb04c_outE2.gbc",
        "agb",
        1,
        0,
    ),
    (
        "lyc153_late_ff45_enable_3_dmg08_outE0_cgb04c_outE2.gbc",
        "cgb",
        1,
        0,
    ),
    (
        "lyc153_late_ff45_enable_3_dmg08_outE0_cgb04c_outE2.gbc",
        "cgbe",
        1,
        0,
    ),
    ("m1irq_late_enable_1_dmg08_cgb04c_out2.gbc", "agb", 2, 0),
    ("m1irq_late_enable_1_dmg08_cgb04c_out2.gbc", "cgb", 2, 0),
    ("m1irq_late_enable_1_dmg08_cgb04c_out2.gbc", "cgbe", 2, 0),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "agb", 1, 0),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "cgb", 1, 0),
    (
        "oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc",
        "cgbe",
        1,
        0,
    ),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "dmg", 1, 0),
    (
        "oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc",
        "dmg0",
        1,
        0,
    ),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "mgb", 1, 0),
    ("oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc", "sgb", 1, 0),
    (
        "oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc",
        "sgb2",
        1,
        0,
    ),
];

/// The `F` line fields a write still in flight at the load can move: the step
/// count, the M-cycle hash, and the HRAM and I/O hashes (the CPU takes the
/// interrupt a step apart, so its verdict byte and IF / STAT land differently).
const KEYS: [&str; 4] = ["steps=", "mc=", "hram=", "io="];

/// Whether `diffs` (the differing line pairs of a load's trace) are `F` lines
/// that differ only in [`KEYS`]'s fields, and there is one.
pub(super) fn commit_keys_only(diffs: &[(String, String)]) -> bool {
    !diffs.is_empty()
        && diffs.iter().all(|(a, b)| {
            let (fa, fb): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
            a.starts_with("F ")
                && b.starts_with("F ")
                && fa.len() == fb.len()
                && fa.iter().zip(&fb).all(|(x, y)| {
                    x == y || KEYS.iter().any(|k| x.starts_with(k) && y.starts_with(k))
                })
        })
}

/// How a load right after an FF0F or FF41 write ends against the oracle's run.
pub(super) enum Load {
    Same,
    /// Differs as [`commit_keys_only`] says.
    Keys,
    /// Differs further: the CPU's interrupt landed a step apart and the
    /// picture moved (no signature: the verdict byte is the ROM's, and the
    /// mechanism is the write in flight that neither state carries).
    Beyond,
}

/// A load at T-cycle `at` that follows an FF0F or FF41 write, against the
/// oracle's run on from the same instant.
pub(super) fn write_commit_load(
    rom: &Path,
    model: &str,
    at: u64,
    frames: u32,
) -> Result<Load, String> {
    let saved = oracle_from(rom, model, at, frames)?;
    let ours = local_trace(rom, model, run_of(frames, None), Some(&saved.state))?.lines;
    let theirs = saved.lines;
    if ours.len() != theirs.len() {
        return Err(format!(
            "save {} after loading at {at}: the traces' lengths differ",
            saved.at
        ));
    }
    let diffs: Vec<(String, String)> = ours
        .into_iter()
        .zip(theirs)
        .filter(|(a, b)| a != b)
        .collect();
    Ok(match (diffs.is_empty(), commit_keys_only(&diffs)) {
        (true, _) => Load::Same,
        (_, true) => Load::Keys,
        _ => Load::Beyond,
    })
}

/// Fails unless a case's loads that differ as [`commit_keys_only`] says and
/// those that differ beyond it are the counts [`WRITE_COMMIT_LOADS`] lists for
/// it (none when unlisted).
pub(super) fn write_commit_exact(rom: &Path, model: &str, found: [usize; 2]) -> Result<(), String> {
    let listed = WRITE_COMMIT_LOADS
        .iter()
        .find(|(path, m, ..)| rom.ends_with(path) && *m == model)
        .map_or([0, 0], |e| [e.2, e.3]);
    if found == listed {
        return Ok(());
    }
    Err(format!(
        "WRITE_COMMIT_LOADS lists (frame keys only, beyond them) {listed:?} loads right \
         after an FF0F or FF41 write, {found:?} differ"
    ))
}

#[test]
fn the_write_commit_signature_takes_only_its_frame_keys() {
    let f = |mc: &str, fb: &str| {
        (
            format!("F 5 20 mc={mc} fb={fb}"),
            format!("F 5 20 mc=9 fb={fb}"),
        )
    };
    assert!(commit_keys_only(&[f("1", "7")]));
    let (a, b) = f("1", "7");
    assert!(!commit_keys_only(&[(a.clone(), b.replace("fb=7", "fb=8"))]));
    let moved = (
        a.replace("fb=7", "fb=7 io=1"),
        b.replace("fb=7", "fb=7 io=2"),
    );
    assert!(commit_keys_only(&[moved]), "the I/O hash may move");
    assert!(!commit_keys_only(&[]));
    assert!(!commit_keys_only(&[("M 00".to_owned(), "M 01".to_owned())]));
    assert!(!commit_keys_only(&[
        (a, b),
        ("S 00".to_owned(), "S 01".to_owned())
    ]));
}
