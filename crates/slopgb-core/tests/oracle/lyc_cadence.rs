// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The STAT corpus cases the double-speed LYC cadence departs on
//! (`docs/rederivation/stat-irq.md`, "De-bias: ROM-source analysis", item 1)
//! and the one way each may depart.

use super::*;

/// The [`super::oracle_stat_irq`] cases the de-bias departs on
/// (docs/rederivation/stat-irq.md, "De-bias: ROM-source analysis", item 1):
/// in double speed the LYC register takes `LY == LYC` on the line clock's
/// 4-dot cadence, as in single speed, where the oracle takes it on every dot,
/// so IF bit 1 rises up to two M-cycles later; on `lycdisable_ff45_ds_2_xout0`
/// not before its FF0F read, which reads the file name's `0`. No gbtr verdict
/// moves. On the CGB family; each must still depart, and only so
/// ([`signature`]), so the list stays exact.
const LYC_CADENCE_EXEMPT: &[&str] = &[
    "gambatte/lycEnable/ff45_enable_weirdpoint_ds_4_cgb04c_out3.gbc",
    "gambatte/lycEnable/ff45_enable_weirdpoint_ds_lcdoffset1_4_cgb04c_out2.gbc",
    "gambatte/lycEnable/late_ff45_enable_ds_lcdoffset1_1_cgb04c_out2.gbc",
    "gambatte/lycEnable/lyc153_late_ff45_enable_ds_4_cgb04c_outE2.gbc",
    "gambatte/lycEnable/lyc153_late_ff45_enable_ds_lcdoffset1_1_cgb04c_outE2.gbc",
    "gambatte/lycEnable/lycwirq_trigger_ly00_stat50_ds_2_cgb04c_outE2.gbc",
    "gambatte/lycEnable/lycwirq_trigger_ly00_stat50_ds_lcdoffset1_2_cgb04c_outE2.gbc",
    "gambatte/miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_1_cgb04c_outE0.gbc",
    "gambatte/miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2_cgb04c_outE2.gbc",
    "gambatte/miscmstatirq/lycwirq_trigger_m0_late_ly44_lyc45_ds_4_cgb04c_outE2.gbc",
    "gambatte/m0enable/lycdisable_ff45_ds_2_xout0.gbc",
];

/// Whether [`LYC_CADENCE_EXEMPT`] lists `rom` on `model`.
pub(super) fn exempt(rom: &Path, model: &str) -> bool {
    CGB_FAMILY.contains(&model) && LYC_CADENCE_EXEMPT.iter().any(|path| rom.ends_with(path))
}

/// Whether `diffs` ([`dump_diffs`] of an [`LYC_CADENCE_EXEMPT`] case) is
/// its signature: `M` lines that differ only in IF bit 1
/// ([`if_bit_1_apart`]) up to an FF0F read that differs so too, the verdict
/// read, after which the ROM's verdict follows (its step's `S` line, printed
/// ahead of its `M` lines, holds the value read); or, where that read
/// agrees, those lines and `F` lines that differ only in the `mc=` hash.
pub(super) fn signature(diffs: &[(String, String)]) -> bool {
    let if_only = |(a, b): &(String, String)| a.starts_with("M ") && if_bit_1_apart(a, b);
    let verdict = |d: &(String, String)| if_only(d) && d.0.contains(" r FF0F ");
    for (k, (a, b)) in diffs.iter().enumerate() {
        if verdict(&diffs[k]) {
            return true;
        }
        if if_only(&diffs[k]) {
            continue;
        }
        if a.starts_with("S ") && b.starts_with("S ") {
            let rest = &diffs[k + 1..];
            let n = rest
                .iter()
                .take_while(|d| if_only(d) && !verdict(d))
                .count();
            return rest.get(n).is_some_and(verdict);
        }
        let mc_only = a.starts_with("F ")
            && b.starts_with("F ")
            && a.split(' ').count() == b.split(' ').count()
            && a.split(' ')
                .zip(b.split(' '))
                .all(|(x, y)| x == y || (x.starts_with("mc=") && y.starts_with("mc=")));
        if !mc_only {
            return false;
        }
    }
    diffs.iter().any(|(a, _)| a.starts_with("M "))
}

/// The one [`LYC_CADENCE_EXEMPT`] ROM `oracle_stat_irq_save_state` loads.
const SAVE_STATE_ROM: &str =
    "miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2_cgb04c_outE2.gbc";

/// The loads of [`SAVE_STATE_ROM`] on the CGB family that depart from the
/// oracle, as `(write, m)`: the STAT write's index among the ROM's STAT
/// writes, and the M-cycles after its end the state is saved at. Writes 0 and
/// 1 at every `m` the test tries, and write 2 at `m = 0`.
const DEPARTING_LOADS: &[(usize, u64)] = &[
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (0, 57),
    (0, 114),
    (1, 0),
    (1, 1),
    (1, 2),
    (1, 3),
    (1, 57),
    (1, 114),
    (2, 0),
];

/// Whether the load after STAT write `write` plus `m` M-cycles of `rom` on
/// `model` is listed in [`DEPARTING_LOADS`].
pub(super) fn departs(rom: &Path, model: &str, write: usize, m: u64) -> bool {
    CGB_FAMILY.contains(&model)
        && rom.ends_with(SAVE_STATE_ROM)
        && DEPARTING_LOADS.contains(&(write, m))
}

/// [`compare_after_load`] for a [`DEPARTING_LOADS`] load: the run on from
/// the oracle's state saved at `at` must depart from the oracle's, in its
/// first differing frame by two lines that [`signature`] allows.
pub(super) fn after_load(rom: &Path, model: &str, at: u64, frames: u32) -> Result<(), String> {
    let saved = oracle_from(rom, model, at, frames)?;
    let ours = local_trace(rom, model, run_of(frames, None), Some(&saved.state))?.lines;
    let Some(i) = first_diff(&ours, &saved.lines) else {
        return Err(format!(
            "listed load at {at} matches the oracle: drop it from DEPARTING_LOADS"
        ));
    };
    let frame = ours[..i].iter().filter(|l| l.starts_with("F ")).count() as u32;
    let ours = local_trace(
        rom,
        model,
        run_of(frame + 1, Some(frame)),
        Some(&saved.state),
    )?;
    let theirs = saved.dump(rom, model, frame, &mut Dumps::default())?;
    // The dumped frame's steps and `F` line: our run prints the frames
    // before it too.
    let steps = |v: &[String]| -> Vec<String> {
        v.iter()
            .skip_while(|l| !l.starts_with("S "))
            .cloned()
            .collect()
    };
    let (ours, theirs) = (steps(&ours.lines), steps(&theirs));
    let diffs: Vec<(String, String)> = ours
        .iter()
        .cloned()
        .zip(theirs.iter().cloned())
        .filter(|(a, b)| a != b)
        .collect();
    if ours.len() == theirs.len() && diffs.len() == 2 && signature(&diffs) {
        Ok(())
    } else {
        Err(format!(
            "save {} after loading at {at}: frame {frame} differs beyond its signature \
             ({} lines against the oracle's {}, first: {:.200?})",
            saved.at,
            ours.len(),
            theirs.len(),
            diffs.first()
        ))
    }
}

/// Two M-cycle records that differ only in IF bit 1, in the IF read and in
/// the value an FF0F read returns.
fn if_bit_1_apart(ours: &str, theirs: &str) -> bool {
    const IF: usize = 2; // MCYCLE_READS: DIV, TIMA, IF, ...
    let (Some((ra, aa, va)), Some((rb, ab, vb))) = (parse_record(ours), parse_record(theirs))
    else {
        return false;
    };
    let reads = ra.len() == rb.len()
        && (0..ra.len()).all(|k| ra[k] == rb[k] || (k == IF && ra[k] ^ rb[k] == 0x02));
    reads && aa == ab && (va == vb || (aa == "r FF0F" && va ^ vb == 0x02))
}

#[test]
fn the_lyc_cadence_signature_takes_if_bit_1_alone() {
    let plain = "M 0800E0C888FFF1000002 r 10D5 00";
    assert!(if_bit_1_apart(plain, "M 0800E2C888FFF1000002 r 10D5 00"));
    assert!(!if_bit_1_apart(plain, "M 0800E1C888FFF1000002 r 10D5 00"));
    assert!(!if_bit_1_apart(plain, "M 0800E2C988FFF1000002 r 10D5 00"));
    assert!(!if_bit_1_apart(plain, "M 0800E2C888FFF1000002 r 10D6 00"));
    let read = "M 0800E0C888FFF1000002 r FF0F E0";
    assert!(if_bit_1_apart(read, "M 0800E2C888FFF1000002 r FF0F E2"));
    assert!(!if_bit_1_apart(read, "M 0800E2C888FFF1000002 r FF0F E3"));
    assert!(!if_bit_1_apart(
        "M 0800E0C888FFF1000002 r 10D5 E0",
        "M 0800E2C888FFF1000002 r 10D5 E2"
    ));
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let rise = pair(plain, "M 0800E2C888FFF1000002 r 10D5 00");
    let f_mc = pair("F 0 70224 mc=01 fb=02", "F 0 70224 mc=03 fb=02");
    let f_fb = pair("F 0 70224 mc=01 fb=02", "F 0 70224 mc=01 fb=04");
    let verdict = pair(read, "M 0800E2C888FFF1000002 r FF0F E2");
    let after = pair("S 00", "S 01");
    assert!(signature(&[rise.clone(), f_mc.clone()]));
    assert!(signature(&[
        rise.clone(),
        verdict.clone(),
        after.clone(),
        f_fb.clone()
    ]));
    assert!(signature(&[
        rise.clone(),
        after.clone(),
        rise.clone(),
        verdict.clone()
    ]));
    assert!(!signature(&[
        rise.clone(),
        after.clone(),
        rise.clone(),
        f_mc.clone()
    ]));
    assert!(!signature(&[rise.clone(), after]));
    assert!(!signature(&[rise, f_fb]));
    assert!(!signature(&[f_mc]));
}
