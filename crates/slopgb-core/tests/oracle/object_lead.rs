// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The mode-0 lead's oracle exemption (`docs/rederivation/final-debias.md`,
//! PIPE-10): the oracle raises the mode-0 interrupt one dot earlier on a line
//! that fetched an object, this tree on the bare line's dot. DMG-CPU B sheet
//! 21 drives the interrupt (`TARU`) and FF41's mode (`XYMU`, through `VOGA`)
//! from one source, `WODU`, with no input that remembers an object fetch
//! (`Ppu::projection`); FF41's reads agree with the oracle on every line.

use super::*;

/// The cases whose comparison passes over an object line's rise
/// ([`rise_kinds`]): the ROM (a path suffix; `stat_seedN.gbc` is
/// `oracle_stat_fuzz`'s, `io_seedN.gbc` `oracle_fuzz`'s), the models, the
/// number of distinct exempt steps (a step's closing T-cycle, counted once
/// however many stretches look at it) and [`instants_hash`] of them. A
/// compared case that passes over one and is not here fails, and so does a
/// listed case whose steps moved, so a case that stops differing, starts, or
/// differs at another instant shows. Each count and hash comes from a run
/// from power-on: with `SLOPGB_STAT_FUZZ_FROM` set these checks are skipped,
/// and such a run anchors its frame count at the resume point, so it
/// compares a different span. The STAT fuzz programs dispatch every
/// STAT rise, so each rise a dot later that crosses an M-cycle moves the CPU
/// and the comparison resyncs there.
pub(super) const OBJECT_RISE_EXEMPT: &[(&str, &[&str], usize, u64)] = &[
    // Frame 4, the step ending at T-cycle 345068: LY 140, STAT `88`.
    ("io_seed1.gbc", &["dmg", "mgb"], 1, 0xD506_DEF1_4E97_D435),
    ("stat_seed0.gbc", DMG_FAMILY, 1192, 0x3576_9C07_7C6E_72C6),
    ("stat_seed0.gbc", CGB_FAMILY, 1249, 0x18D6_76A6_2761_2777),
    ("stat_seed1.gbc", DMG_FAMILY, 1141, 0x894C_435C_0503_B55A),
    ("stat_seed1.gbc", CGB_FAMILY, 3208, 0xA47E_4BEB_E11F_EC7A),
    ("stat_seed2.gbc", DMG_FAMILY, 27, 0x695E_4A00_9719_A849),
    ("stat_seed2.gbc", CGB_FAMILY, 70, 0xD037_1B5B_006E_6BF2),
    ("stat_seed3.gbc", DMG_FAMILY, 35, 0x39E9_98E5_85AA_139A),
    ("stat_seed3.gbc", CGB_FAMILY, 123, 0x94C3_2BEB_5F3C_42BC),
    // Includes the write shape at T-cycle 251040 (line 82, FF41 = `12`).
    ("stat_seed4.gbc", DMG_FAMILY, 64, 0x3A99_12F1_178A_2BC0),
    ("stat_seed4.gbc", CGB_FAMILY, 162, 0xFDF6_7043_DB09_7A3D),
    ("stat_seed5.gbc", DMG_FAMILY, 60, 0x8B90_A3A7_1430_FDE2),
    ("stat_seed5.gbc", CGB_FAMILY, 171, 0x8A1C_65FD_EA46_FD95),
    ("stat_seed6.gbc", DMG_FAMILY, 60, 0xBC74_9C49_3E66_6004),
    ("stat_seed6.gbc", CGB_FAMILY, 1665, 0xF43E_ED27_0BD1_3C6A),
    ("stat_seed7.gbc", DMG_FAMILY, 84, 0xA6E5_196F_EE19_7419),
    ("stat_seed7.gbc", CGB_FAMILY, 140, 0xA748_27E8_6534_B400),
];

/// FNV-1a over the sorted instants' little-endian bytes.
pub(super) fn instants_hash(instants: &[u64]) -> u64 {
    let bytes = instants.iter().flat_map(|t| t.to_le_bytes());
    bytes.fold(0xCBF2_9CE4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    })
}

/// Fails unless the exempt object-line rise steps `rises` of one compared
/// case are exactly the ones [`OBJECT_RISE_EXEMPT`] lists for it (none when
/// unlisted).
pub(super) fn object_rise_exempt_exact(
    rom: &Path,
    model: &str,
    rises: &mut Vec<u64>,
) -> Result<(), String> {
    rises.sort_unstable();
    rises.dedup();
    let listed = OBJECT_RISE_EXEMPT
        .iter()
        .find(|(path, models, ..)| rom.ends_with(path) && models.contains(&model))
        .map_or((0, instants_hash(&[])), |e| (e.2, e.3));
    let seen = (rises.len(), instants_hash(rises));
    if seen == listed {
        return Ok(());
    }
    let ends: Vec<u64> = rises
        .iter()
        .take(3)
        .chain(rises.iter().rev().take(1))
        .copied()
        .collect();
    Err(format!(
        "OBJECT_RISE_EXEMPT lists {} exempt object-line rise steps (hash {:#018X}) for \
         this case, the comparison passed over {} (hash {:#018X}; first three and last: {ends:?})",
        listed.0, listed.1, seen.0, seen.1
    ))
}

/// Each exempt record's step of [`window_rise`] as `(cycles, object line)`,
/// or `None` when one is neither kind. At the end of its step the PPU must
/// still be on the record's line, and on it a window started (a rise,
/// either side first: `RISE_EXEMPT`), or else an object was fetched and the
/// oracle's bit is the one set first (its rise a dot ahead), the
/// [`Lead::OracleWrite`] shape only on the DMG family (the write glitch is
/// the DMG's: `Ppu::stat_write`). `windows` are our steps' [`Window`]s.
pub(super) fn rise_kinds(
    model: &str,
    windows: &[Window],
    at: &[RiseAt],
) -> Option<Vec<(u64, bool)>> {
    let dmg = DMG_FAMILY.contains(&model);
    at.iter()
        .map(|&(cycles, ly, lead)| {
            let i = windows.binary_search_by_key(&cycles, |w| w.0).ok()?;
            let w = &windows[i];
            let object = w.5
                && match lead {
                    Lead::Ours => false,
                    Lead::Oracle => true,
                    Lead::OracleLate => false,
                    Lead::OracleWrite => dmg,
                };
            match (w.1 == ly, w.2 && lead != Lead::OracleWrite, object) {
                (true, true, _) => Some((cycles, false)),
                (true, false, true) => Some((cycles, true)),
                _ => None,
            }
        })
        .collect()
}

#[test]
fn an_object_line_rise_is_exempt_only_with_the_oracle_first() {
    use Lead::*;
    let w = |cycles, ly, window, object| (cycles, ly, window, 0, 0, object);
    let windows = [
        w(10, 5, false, true),
        w(20, 6, true, false),
        w(30, 7, false, false),
    ];
    let kinds = |model, at: &[RiseAt]| rise_kinds(model, &windows, at);
    assert_eq!(kinds("dmg", &[(10, 5, Oracle)]), Some(vec![(10, true)]));
    assert_eq!(kinds("cgb", &[(10, 5, Oracle)]), Some(vec![(10, true)]));
    assert_eq!(
        kinds("dmg", &[(10, 5, OracleWrite)]),
        Some(vec![(10, true)])
    );
    assert_eq!(kinds("dmg", &[(20, 6, Ours)]), Some(vec![(20, false)]));
    assert_eq!(kinds("dmg", &[(20, 6, Oracle)]), Some(vec![(20, false)]));
    assert_eq!(
        kinds("dmg", &[(20, 6, OracleLate)]),
        Some(vec![(20, false)])
    );
    // This tree first on an object line, the write shape on a CGB or on a
    // window line without an object, a line without either, a step that ends
    // on another line, a step not in the run.
    assert_eq!(kinds("dmg", &[(10, 5, Ours)]), None);
    assert_eq!(kinds("cgb", &[(10, 5, OracleWrite)]), None);
    assert_eq!(kinds("dmg", &[(20, 6, OracleWrite)]), None);
    assert_eq!(kinds("dmg", &[(10, 5, OracleLate)]), None);
    assert_eq!(kinds("dmg", &[(30, 7, Oracle)]), None);
    assert_eq!(kinds("dmg", &[(10, 4, Oracle)]), None);
    assert_eq!(kinds("dmg", &[(11, 5, Oracle)]), None);
    assert_eq!(kinds("dmg", &[(10, 5, Oracle), (30, 7, Oracle)]), None);
}

#[test]
fn the_write_shape_needs_an_ff41_write_before_and_no_later_rise_here() {
    let m =
        |if_: u8, stat: u8, access: &str| format!("M 3500{if_:02X}{stat:02X}52FFF1000003 {access}");
    let write = m(0xE8, 0x90, "w FF41 12");
    let (ours_r, theirs_r) = (m(0xE8, 0x90, "r 077D 06"), m(0xEA, 0x90, "r 077D 06"));
    let later = m(0xE8, 0x90, "- 0000 00");
    let ours = [write.as_str(), ours_r.as_str(), later.as_str()];
    let theirs = [write.as_str(), theirs_r.as_str(), later.as_str()];
    assert_eq!(
        exempt_record(&ours, &theirs, 1),
        Some((0x52, Lead::OracleWrite))
    );
    // No FF41 write before it, or a rise here later (then the plain shape,
    // which needs STAT bit 3).
    let read = m(0xE8, 0x90, "r FF41 90");
    assert_eq!(
        exempt_record(&[&read, &ours_r, &later], &[&read, &theirs_r, &later], 1),
        None
    );
    let set = m(0xEA, 0x90, "- 0000 00");
    assert_eq!(exempt_record(&[&write, &ours_r, &set], &theirs, 1), None);
}
