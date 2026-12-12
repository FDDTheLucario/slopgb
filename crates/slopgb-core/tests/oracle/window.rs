// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The window plan's oracle exemptions: the decision table, the mode-0 rise
//! and the helpers that read a dump (`docs/rederivation/ppu-window.md`).

use super::*;

/// What the first differing frame of an exempt `oracle_window` case may hold:
/// the [`dump_diffs`] lines, accepted or not.
pub(super) type Shape = fn(&[(String, String)]) -> bool;

/// The `oracle_window` cases the 2026-12-08 decision exempts
/// (docs/rederivation/ppu-window.md, "Decision (2026-12-08)"): there the
/// window machine follows the netlist and Pan Docs where the oracle keeps an
/// artefact of the ported machine ("Findings: oracle behaviour contrary to
/// the netlist", the finding numbered on each line). Every one passes its
/// gbtr row either way. An exempt case must still differ, and only as its
/// [`Shape`] says, so the list stays exact. The direction of each shape is
/// measured (the first differing frame of each case), except where the
/// finding states it: B finding 3 (the oracle's line ends before the bare
/// one: ours longer), C finding 4 (ours longer), D finding 7 (ours shorter).
pub(super) const WINDOW_DECISION_EXEMPT: &[(&str, &[&str], Shape)] = &[
    // B, finding 3: a CGB LCDC.5 clear inside a WX 1-7 restart.
    (
        "gambatte/window/late_disable_ds_1_cgb04c_out0.gbc",
        CGB_FAMILY,
        ours_mode3,
    ),
    (
        "gambatte/window/late_disable_scx2_1_dmg08_out3_cgb04c_out0.gbc",
        CGB_FAMILY,
        ours_mode3,
    ),
    (
        "gambatte/window/late_disable_scx3_1_dmg08_out3_cgb04c_out0.gbc",
        CGB_FAMILY,
        ours_mode3,
    ),
    (
        "gambatte/window/late_disable_scx5_ds_1_cgb04c_out0.gbc",
        CGB_FAMILY,
        ours_mode3,
    ),
    // C, finding 4: a DMG LCDC.5 clear before the start on an armed line.
    (
        "gambatte/window/late_disable_scx5_0_dmg08_cgb04c_out0.gbc",
        DMG_FAMILY,
        ours_mode3,
    ),
    // D, finding 7: a late SCX write on a DMG window line.
    (
        "gambatte/window/late_scx_late_disable_1_dmg08_out3_cgb04c_out0.gbc",
        DMG_FAMILY,
        ours_mode0,
    ),
    (
        "gambatte/window/late_scx_late_disable_2_dmg08_cgb04c_out3.gbc",
        DMG_FAMILY,
        ours_mode0,
    ),
    // E: the mealybug window ROMs. Finding 3 (CGB, lines 1-4 at SCX 0, and
    // since the de-bias D6 too: its golden line moved with it, and the
    // oracle difference is the same but for one frame's `mc=`); the DMG
    // lines 1-15 are the WX 1-15 family of findings 1-4, not separated.
    (
        "mealybug-tearoom-tests/ppu/m3_lcdc_win_en_change_multiple_wx.gb",
        CGB_FAMILY,
        ours_mode3_picture,
    ),
    (
        "mealybug-tearoom-tests/ppu/m3_lcdc_win_en_change_multiple_wx.gb",
        DMG_FAMILY,
        ours_mode0,
    ),
    // E, finding 6: objects after a WX rewrite inside the drawing window.
    (
        "mealybug-tearoom-tests/ppu/m3_wx_4_change_sprites.gb",
        DMG_FAMILY,
        ours_mode0,
    ),
    (
        "mealybug-tearoom-tests/ppu/m3_wx_4_change_sprites.gb",
        CGB_FAMILY,
        ours_mode0,
    ),
    // E, finding 2: the WX 1-7 start decision instant.
    (
        "mealybug-tearoom-tests/ppu/m3_wx_6_change.gb",
        CGB_FAMILY,
        ours_mode3_picture,
    ),
];

/// The `oracle_window` cases de-bias D6 exempts (docs/rederivation/ppu-window.md,
/// "De-bias: ROM-source analysis"): a CGB clear calls the restart off where
/// it lands for every WX. Each must differ as [`ours_mode3`] says, and
/// still differ.
pub(super) const WINDOW_D6_EXEMPT: &[(&str, &[&str])] = &[
    (
        "gambatte/window/late_disable_late_scx00_wx0f_ds_1_cgb04c_out0.gbc",
        CGB_FAMILY,
    ),
    (
        "gambatte/window/late_disable_late_scx00_wx10_ds_1_cgb04c_out0.gbc",
        CGB_FAMILY,
    ),
];

/// Whether [`WINDOW_D6_EXEMPT`] lists `rom` on `model`.
pub(super) fn window_d6_exempt(rom: &Path, model: &str) -> bool {
    WINDOW_D6_EXEMPT
        .iter()
        .any(|(path, models)| rom.ends_with(path) && models.contains(&model))
}

/// The mode-0/3 flip of [`mode_flip_only`] with our mode 3 where the oracle's
/// is 0 (our line's mode 3 ends later; `F` lines differ in `mc=` alone): the
/// shape of D6's two ROMs (the restart's call-off moves the line's mode-0
/// dot; no row reads that dot) and of the B and C groups.
pub(super) fn ours_mode3(diffs: &[(String, String)]) -> bool {
    mode_flip_only(diffs, Some(3), &[])
}

/// [`ours_mode3`] the other way round: our mode 0 where the oracle's is 3
/// (the D group, `m3_wx_4_change_sprites`, `multiple_wx` on the DMG family).
pub(super) fn ours_mode0(diffs: &[(String, String)]) -> bool {
    mode_flip_only(diffs, Some(0), &[])
}

/// [`ours_mode3`] with the `F` lines' `fb=` and `lines=` also free to differ:
/// the cases whose golden picture moved (`multiple_wx` and `m3_wx_6_change`
/// on the CGB family).
pub(super) fn ours_mode3_picture(diffs: &[(String, String)]) -> bool {
    mode_flip_only(diffs, Some(3), &["fb=", "lines="])
}

/// Whether `diffs` ([`dump_diffs`] of an `oracle_fuzz` case) is the D4
/// signature: the mode-0/3 flip of [`mode_flip_only`], either way round (a
/// WX = 0 window's objects wait a different number of dots, so the line's
/// mode 3 ends on another dot, and nothing the CPU reads moves otherwise).
pub(super) fn d4_signature(diffs: &[(String, String)]) -> bool {
    mode_flip_only(diffs, None, &[])
}

/// A difference of exactly one kind: every differing line is an `M` record
/// with the same access and value whose STAT snapshot alone differs, in the
/// mode bits, as mode 0 against mode 3 (`ours` fixes which side holds that
/// mode if given), or an `F` line differing in its M-cycle hash `mc=` and the
/// `free` keys (`fb=`, `lines=`) alone; and at least one record differs. A flip that moves an IF bit, an access, a
/// register another record reads or any frame hash but `mc=` is not it.
pub(super) fn mode_flip_only(diffs: &[(String, String)], ours: Option<u8>, free: &[&str]) -> bool {
    const STAT: usize = 3; // MCYCLE_READS: DIV, TIMA, IF, STAT, ...
    let mut records = 0;
    for (a, b) in diffs {
        if a.starts_with("F ") && b.starts_with("F ") {
            let (fa, fb): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
            let mc_only = fa.len() == fb.len()
                && fa.iter().zip(&fb).all(|(x, y)| {
                    x == y
                        || ["mc="]
                            .iter()
                            .chain(free)
                            .any(|k| x.starts_with(k) && y.starts_with(k))
                });
            if !mc_only {
                return false;
            }
        } else if let (true, true, Some((ra, aa, va)), Some((rb, ab, vb))) = (
            a.starts_with("M "),
            b.starts_with("M "),
            parse_record(a),
            parse_record(b),
        ) {
            let others = ra.len() == rb.len()
                && (0..ra.len()).all(|k| k == STAT || ra[k] == rb[k])
                && ra[STAT] & !3 == rb[STAT] & !3;
            let modes = (ra[STAT] & 3, rb[STAT] & 3);
            let flips = matches!(modes, (0, 3) | (3, 0)) && ours.is_none_or(|m| modes.0 == m);
            if !(others && flips && aa == ab && va == vb) {
                return false;
            }
            records += 1;
        } else {
            return false;
        }
    }
    records > 0
}

/// The [`Shape`] of [`WINDOW_DECISION_EXEMPT`]'s entry for `rom` on `model`.
pub(super) fn window_decision_exempt(rom: &Path, model: &str) -> Option<Shape> {
    WINDOW_DECISION_EXEMPT
        .iter()
        .find(|(path, models, _)| rom.ends_with(path) && models.contains(&model))
        .map(|e| e.2)
}

/// The `oracle_fuzz` cases where the window machine follows the evidence
/// against the oracle (docs/rederivation/ppu-window.md, "De-bias: ROM-source
/// analysis", the item on each line). An exempt case must still differ, and
/// only as [`d4_signature`] says.
pub(super) const FUZZ_DECISION_EXEMPT: &[(&str, &[&str])] = &[
    // D4: a WX = 0 window aligns objects on its own tiles.
    ("io_seed7.gbc", DMG_FAMILY),
];

/// Whether [`FUZZ_DECISION_EXEMPT`] lists `rom` on `model`.
pub(super) fn fuzz_decision_exempt(rom: &Path, model: &str) -> bool {
    FUZZ_DECISION_EXEMPT
        .iter()
        .any(|(name, models)| rom.ends_with(name) && models.contains(&model))
}

/// The cases that differ in the window-line rise ([`window_rise`]), each with
/// the number of distinct exempt rise steps its comparison passes over (the
/// step's closing T-cycle, counted once however many stretches look at it):
/// the ROM (a path suffix; `stat_seedN.gbc` is `oracle_stat_fuzz`'s), the
/// model and the count. A compared case that passes over a rise and is not
/// here fails, and so does a listed case whose count moved, so a case that
/// stops differing (or starts) shows. `STAT-6` and `D2` of the plans own the
/// rows; the fuzz programs differ from the oracle's CPU path after a rise the
/// dispatch sees, which is the same mechanism. A window line that also
/// fetched an object rises on the oracle's dot (the oracle's object lead
/// cancels its window lag there: `object_lead.rs`), so it is not counted.
pub(super) const RISE_EXEMPT: &[(&str, &str, usize)] = &[
    ("enable_wxA6_2x_spxA7_ds_1_cgb04c_out2.gbc", "agb", 1),
    ("enable_wxA6_2x_spxA7_ds_1_cgb04c_out2.gbc", "cgb", 1),
    ("enable_wxA6_2x_spxA7_ds_1_cgb04c_out2.gbc", "cgbe", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "agb", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "cgb", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "cgbe", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "dmg", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "dmg0", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "mgb", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "sgb", 1),
    ("m2int_wxA5_m0irq_1_dmg08_cgb04c_out0.gbc", "sgb2", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "agb", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "cgb", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "cgbe", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "dmg", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "dmg0", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "mgb", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "sgb", 1),
    ("m2int_wxA5_m0irq_2_dmg08_cgb04c_out2.gbc", "sgb2", 1),
    ("win_without_bg.gb", "agb", 2),
    ("win_without_bg.gb", "cgb", 2),
    ("win_without_bg.gb", "cgbe", 2),
    ("win_without_bg.gb", "dmg", 2),
    ("win_without_bg.gb", "dmg0", 2),
    ("win_without_bg.gb", "mgb", 2),
    ("win_without_bg.gb", "sgb", 2),
    ("win_without_bg.gb", "sgb2", 2),
    ("stat_seed1.gbc", "agb", 5),
    ("stat_seed1.gbc", "cgb", 5),
    ("stat_seed1.gbc", "cgbe", 5),
    ("stat_seed1.gbc", "dmg", 13),
    ("stat_seed1.gbc", "dmg0", 13),
    ("stat_seed1.gbc", "mgb", 13),
    ("stat_seed1.gbc", "sgb", 13),
    ("stat_seed1.gbc", "sgb2", 13),
    ("stat_seed2.gbc", "agb", 16),
    ("stat_seed2.gbc", "cgb", 16),
    ("stat_seed2.gbc", "cgbe", 16),
    ("stat_seed2.gbc", "dmg", 50),
    ("stat_seed2.gbc", "dmg0", 50),
    ("stat_seed2.gbc", "mgb", 50),
    ("stat_seed2.gbc", "sgb", 50),
    ("stat_seed2.gbc", "sgb2", 50),
    ("stat_seed3.gbc", "dmg", 26),
    ("stat_seed3.gbc", "dmg0", 26),
    ("stat_seed3.gbc", "mgb", 26),
    ("stat_seed3.gbc", "sgb", 26),
    ("stat_seed3.gbc", "sgb2", 26),
    ("stat_seed4.gbc", "dmg", 1),
    ("stat_seed4.gbc", "dmg0", 1),
    ("stat_seed4.gbc", "mgb", 1),
    ("stat_seed4.gbc", "sgb", 1),
    ("stat_seed4.gbc", "sgb2", 1),
    ("stat_seed5.gbc", "dmg", 19),
    ("stat_seed5.gbc", "dmg0", 19),
    ("stat_seed5.gbc", "mgb", 19),
    ("stat_seed5.gbc", "sgb", 19),
    ("stat_seed5.gbc", "sgb2", 19),
    ("stat_seed6.gbc", "dmg", 1),
    ("stat_seed6.gbc", "dmg0", 1),
    ("stat_seed6.gbc", "mgb", 1),
    ("stat_seed6.gbc", "sgb", 1),
    ("stat_seed6.gbc", "sgb2", 1),
];

/// Fails unless the exempt rise steps `rises` of one compared case are
/// exactly the count [`RISE_EXEMPT`] lists for it (none when unlisted).
pub(super) fn rise_exempt_exact(
    rom: &Path,
    model: &str,
    rises: &mut Vec<u64>,
) -> Result<(), String> {
    rises.sort_unstable();
    rises.dedup();
    let listed = RISE_EXEMPT
        .iter()
        .find(|(path, m, _)| rom.ends_with(path) && *m == model)
        .map_or(0, |e| e.2);
    if rises.len() == listed {
        return Ok(());
    }
    Err(format!(
        "RISE_EXEMPT lists {listed} exempt window-line rise steps for this case, \
         the comparison passed over {}: {rises:?}",
        rises.len()
    ))
}

/// How a dumped frame differs from the oracle's, read by [`window_rise`].
#[derive(PartialEq)]
pub(super) enum Rise {
    /// Its only differences are exempt records (and the frame's M-cycle hash).
    Converged,
    /// It differs first in an exempt record, then elsewhere: the CPU saw the
    /// earlier rise (a dispatch, a HALT wake or an FF0F read moved).
    Diverged,
    /// It differs first somewhere else.
    Other,
}

/// The one difference from the oracle this tree makes on purpose
/// (`docs/rederivation/stat-irq.md`, Analysis of task 3, "Verdict on the FF0F
/// read arm"): on a line where the window started, the mode-0 source raises
/// IF bit 1 on dot `260 + SCX mod 8` (the pixel counter reaching its end,
/// stalled six dots by the window's first tile fetch), where the oracle
/// raises it one dot later and lets only FF0F reads see it on time
/// (`window/m2int_wxA5_m0irq_{1,2}` [dmg08, cgb04c] bracket it to dots
/// 257..260 with plain reads). On a DMG line whose started window an LCDC.5
/// clear aborted, the rise is two dots ahead of the oracle's (no row reads
/// it; `Ppu::rise_projection`). Where WX is written past the line's end after
/// the window started (STAT fuzz seed 2, DMG family, line 115: WX `4F` then
/// `CA` in mode 3), the oracle's rise comes at the bare line's dot, ahead of
/// its own FF41 flip, which still waits out the stall; here it stays with
/// the flip (the stall, once started, runs its six dots whatever WX does
/// next: the Analysis, "The mechanism on the die", items 3 and 4). A record
/// is exempt when it is that rise: IF differs only in bit 1; set here and
/// clear in the oracle, which sets it on its next record, or set in the
/// oracle and clear here, set here within the next three records (six dots
/// at two dots a record in double speed); FF41 has the mode-0 source enabled
/// (bit 3); LY is a visible line; an FF0F read in it differs only in that
/// bit; and the window started on that line, or (oracle first only) an
/// object was fetched on it, the mode-0 lead of `object_lead.rs`
/// ([`rise_kinds`] checks each exempt record's step, returned here). That
/// lead also gives the record right after a DMG FF41 write a shape of its
/// own ([`Lead::OracleWrite`]).
///
/// Lines are grouped by step, each step's M-cycles before its CPU state (the
/// dump prints the state first).
pub(super) fn window_rise(ours: &[String], theirs: &[String]) -> (Rise, Vec<RiseAt>) {
    let (a, b) = (steps_of(ours), steps_of(theirs));
    let ours_m: Vec<&str> = a.iter().flat_map(|s| s.1.iter().copied()).collect();
    let oracle_m: Vec<&str> = b.iter().flat_map(|s| s.1.iter().copied()).collect();
    let mut lines = Vec::new();
    let mut m_index = 0;
    for (sa, sb) in a.iter().zip(&b) {
        for (ma, mb) in sa.1.iter().zip(&sb.1) {
            m_index += 1;
            if ma == mb {
                continue;
            }
            match exempt_record(&ours_m, &oracle_m, m_index - 1) {
                Some((ly, lead)) => lines.push((step_cycles(sa.0), ly, lead)),
                None => return (rise_after(&lines), lines),
            }
        }
        if sa.1.len() != sb.1.len() || sa.0 != sb.0 {
            return (rise_after(&lines), lines);
        }
    }
    if a.len() != b.len() || frame_after_steps(ours) != frame_after_steps(theirs) {
        return (rise_after(&lines), lines);
    }
    let rise = if lines.is_empty() {
        Rise::Other
    } else {
        Rise::Converged
    };
    (rise, lines)
}

/// A non-exempt difference: a consequence of an earlier exempt record, or
/// none came before it.
pub(super) fn rise_after(lines: &[RiseAt]) -> Rise {
    if lines.is_empty() {
        Rise::Other
    } else {
        Rise::Diverged
    }
}

/// The dumped steps: each `S` line with the `M` lines after it.
pub(super) fn steps_of(lines: &[String]) -> Vec<(&str, Vec<&str>)> {
    let mut steps: Vec<(&str, Vec<&str>)> = Vec::new();
    for l in lines {
        if l.starts_with("S ") {
            steps.push((l, Vec::new()));
        } else if l.starts_with("M ")
            && let Some(step) = steps.last_mut()
        {
            step.1.push(l);
        }
    }
    steps
}

/// The dumped frame's `F` line with its M-cycle hash blanked: the one field
/// an exempt record changes.
pub(super) fn frame_after_steps(lines: &[String]) -> Option<String> {
    let last_step = lines
        .iter()
        .rposition(|l| l.starts_with("S ") || l.starts_with("M "))?;
    let f = lines.get(last_step + 1)?;
    Some(
        f.split(' ')
            .filter(|x| !x.starts_with("mc="))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// The T-cycle count an `S` line ends its step on.
pub(super) fn step_cycles(s: &str) -> u64 {
    let hex = &s[2..];
    let byte = |i: usize| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(0);
    u64::from_le_bytes(std::array::from_fn(|k| byte(17 + k)))
}

/// An exempt record's step: its closing T-cycle, the record's LY, and which
/// side's IF bit 1 is set ([`Lead`]).
pub(super) type RiseAt = (u64, u8, Lead);

/// Which side of an exempt record has IF bit 1 set.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Lead {
    /// This tree's, the oracle's on its next record.
    Ours,
    /// The oracle's, this tree's on the very next record: the one-dot lead
    /// crosses at most one record boundary (4 dots a record, 2 in double
    /// speed).
    Oracle,
    /// The oracle's, this tree's on record i + 2 or i + 3: only a window
    /// start moves a rise by that much.
    OracleLate,
    /// The oracle's, on the record right after an FF41 write, and not this
    /// tree's within the next three records: the DMG write glitch (every source enabled for the write's
    /// dot, `Ppu::stat_write`) saw the oracle's mode-0 level up and not this
    /// tree's, the FF41 mode read already 0 on both. Any FF41 value.
    OracleWrite,
}

/// The LY of record `i` when it is exempt (see [`window_rise`]), and which
/// side's bit is set; or `None`.
pub(super) fn exempt_record(ours: &[&str], theirs: &[&str], i: usize) -> Option<(u8, Lead)> {
    // MCYCLE_READS: DIV, TIMA, IF, STAT, LY, ...
    let (if_, stat, ly) = (2, 3, 4);
    let (ra, aa, va) = parse_record(ours[i])?;
    let (rb, ab, vb) = parse_record(theirs[i])?;
    let set_in = |l: Option<&&str>| {
        l.and_then(|l| parse_record(l))
            .is_some_and(|(r, ..)| r[if_] & 0x02 != 0)
    };
    let others_agree = (0..ra.len()).all(|k| k == if_ || ra[k] == rb[k]);
    let ff0f_read = aa == "r FF0F";
    let access_agrees = aa == ab && (va == vb || (ff0f_read && va ^ vb == 0x02));
    let lead = if ra[if_] ^ rb[if_] != 0x02 {
        None
    } else if ra[if_] & 0x02 != 0 {
        set_in(theirs.get(i + 1)).then_some(Lead::Ours)
    } else if set_in(ours.get(i + 1)) {
        Some(Lead::Oracle)
    } else if (i + 2..=i + 3).any(|k| set_in(ours.get(k))) {
        Some(Lead::OracleLate)
    } else {
        let write = i
            .checked_sub(1)
            .and_then(|k| parse_record(ours[k]))
            .is_some_and(|r| r.1 == "w FF41");
        write.then_some(Lead::OracleWrite)
    };
    let enabled = ra[stat] & 0x08 != 0 || lead == Some(Lead::OracleWrite);
    let lead = lead.filter(|_| others_agree && access_agrees && enabled && ra[ly] <= 143)?;
    Some((ra[ly], lead))
}

/// An `M` line's register reads ([`trace::MCYCLE_READS`]), its access (`r
/// FF0F`, `w C000`, `- 0000`) and the value read or written.
pub(super) fn parse_record(l: &str) -> Option<(Vec<u8>, String, u8)> {
    let mut f = l.split(' ').skip(1);
    let reads = f.next()?;
    let reads = (0..reads.len() / 2)
        .map(|i| u8::from_str_radix(&reads[2 * i..2 * i + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    let access = format!("{} {}", f.next()?, f.next()?);
    let value = u8::from_str_radix(f.next()?, 16).ok()?;
    Some((reads, access, value))
}

/// After a step: its closing T-cycle, LY, whether a window started on that
/// line (`GameBoy::ppu_window_started`), FF4B (WX) and FF43 (SCX), and
/// whether an object was fetched on that line (`GameBoy::ppu_object_fetched`).
pub(super) type Window = (u64, u8, bool, u8, u8, bool);

/// [`local_trace`]'s lines with each step's [`Window`].
pub(super) fn local_windows(
    rom: &Path,
    model: &str,
    run: trace::Run,
    state: Option<&[u8]>,
) -> Result<(Vec<String>, Vec<Window>), String> {
    let mut gb = local_machine(rom, model, state)?;
    let mut windows = Vec::new();
    let lines = trace::trace_with(&mut gb, run, |gb| {
        windows.push((
            gb.cycles(),
            gb.ppu_scan_pos().0,
            gb.ppu_window_started(),
            gb.debug_read(0xFF4B),
            gb.debug_read(0xFF43),
            gb.ppu_object_fetched(),
        ));
    })
    .lines;
    Ok((lines, windows))
}

#[test]
fn the_mode_flip_signature_takes_only_a_mode_flip() {
    let m = |stat: u8, access: &str| format!("M 3100E9{stat:02X}36FFF1FFFF00 {access}");
    let f = |mc: &str, vram: &str| format!("F 5 206172 mc={mc} vram={vram}");
    let flip = (m(0x80, "r 04EA FD"), m(0x83, "r 04EA FD"));
    let hash = (f("1", "7"), f("2", "7"));
    assert!(d4_signature(&[flip.clone(), hash.clone()]));
    assert!(d4_signature(&[(flip.1.clone(), flip.0.clone())]));
    // Either way round for D4, ours in mode 3 for D6.
    assert!(!ours_mode3(std::slice::from_ref(&flip)));
    // Ours mode 0 is the other direction; the picture keys `fb=` and `lines=`
    // are free only to the picture shape, `vram=` to none.
    assert!(ours_mode0(std::slice::from_ref(&flip)));
    assert!(!ours_mode0(&[(flip.1.clone(), flip.0.clone())]));
    let pic = |fb: &str, vram: &str| format!("F 5 206172 mc=1 fb={fb} vram={vram} lines=a");
    let (p1, p2) = (pic("1", "7"), pic("2", "7"));
    let swapped = (flip.1.clone(), flip.0.clone());
    assert!(ours_mode3_picture(&[
        swapped.clone(),
        (p1.clone(), p2.clone())
    ]));
    assert!(!ours_mode3(&[swapped.clone(), (p1.clone(), p2.clone())]));
    assert!(!ours_mode0(&[flip.clone(), (p1.clone(), p2)]));
    assert!(!ours_mode3_picture(&[swapped, (p1.clone(), pic("1", "8"))]));
    assert!(ours_mode3(&[
        (flip.1.clone(), flip.0.clone()),
        hash.clone()
    ]));
    // No flip at all, a flip of other bits, an access or a hash that moved.
    assert!(!d4_signature(&[]));
    assert!(!d4_signature(std::slice::from_ref(&hash)));
    assert!(!d4_signature(&[(
        m(0x80, "r 04EA FD"),
        m(0x81, "r 04EA FD")
    )]));
    assert!(!d4_signature(&[(
        m(0x80, "r 04EA FD"),
        m(0x83, "r 04EA FE")
    )]));
    assert!(!d4_signature(&[flip.clone(), (f("1", "7"), f("2", "8"))]));
    assert!(!d4_signature(&[
        flip,
        ("S 00".to_owned(), "S 01".to_owned())
    ]));
}
