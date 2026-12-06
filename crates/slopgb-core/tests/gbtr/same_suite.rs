// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! same-suite — SameBoy's SameSuite ROMs (`same-suite/` in the collection).
//!
//! Protocol (same-suite/game-boy-test-roms-howto.md): every ROM executes
//! `LD B,B` when finished; pass ⇔ B,C,D,E,H,L = 3,5,8,13,21,34 — the
//! mooneye Fibonacci signature. Standard mooneye timeout applies
//! (120 emulated seconds, `common::TIMEOUT_TCYCLES`).
//!
//! Model routing follows the revisions each ROM is verified on
//! (docs/ARCHITECTURE.md §CGB revision policy, "same-suite" row):
//!
//! * unsuffixed `apu/` ROMs: same-suite/apu/README.md "Results" verifies
//!   every one on CPU-CGB-E → [`Model::CgbE`]; CPU-CGB-C only "passes the
//!   channel 3 tests and non-channel-specific tests", so `apu/channel_3/`
//!   and the top-level `apu/*.gb` also run on [`Model::Cgb`]. The channel
//!   1/2/4 ones fail on CPU-CGB-C through its PCM12/PCM34 read glitch;
//!   `same_suite_cgb_c_matches_sameboy` pins that leg against SameBoy;
//! * `-cgb<revs>` names the CGB revision set a ROM passes on: `C` in the set
//!   runs on [`Model::Cgb`], else `E` on [`Model::CgbE`]; a set with neither
//!   (`-cgb0`, `-cgb0B`, `-cgbB` — the extra_length_clocking hole) is a
//!   revision-skip with a loud note;
//! * `-A` → [`Model::Agb`];
//! * `sgb/` (the MLT_REQ command tests — MLT_REQ is a Super Game Boy
//!   command, Pan Docs "SGB Command MLT_REQ") → [`Model::Sgb`];
//! * everything else (`dma/`, `interrupt/`, `ppu/`) → [`Model::Cgb`].

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use slopgb_core::Model;

use crate::common;
use crate::harness::{self, CaseResult};

/// Collection-relative directory of this suite.
const SUITE_DIR: &str = "same-suite";

/// Where one ROM runs, decided purely from its collection-relative path.
#[derive(Debug, PartialEq, Eq)]
enum Route<'a> {
    /// Run on each of these models.
    Run(&'static [Model]),
    /// ARCHITECTURE.md §CGB revision policy skip: the ROM's CGB revision
    /// set (carried here, e.g. `"0B"`) has neither C nor E.
    RevisionSkip(&'a str),
}

/// Parse a SameSuite CGB revision-set suffix: `cgb` followed by one or more
/// revision letters out of 0/A/B/C/D/E (the silicon revisions that exist,
/// gbhwdb). Returns the letter set, or `None` for non-revision tokens.
fn cgb_revision_set(sfx: &str) -> Option<&str> {
    let revs = sfx.strip_prefix("cgb")?;
    let valid = !revs.is_empty()
        && revs
            .chars()
            .all(|c| matches!(c, '0' | 'A' | 'B' | 'C' | 'D' | 'E'));
    valid.then_some(revs)
}

/// Model routing for one same-suite ROM (collection-relative, forward
/// slashes) per the module docs.
fn route(rel: &str) -> Route<'_> {
    let sub = rel.strip_prefix(SUITE_DIR).unwrap_or(rel);
    if sub.starts_with("/sgb/") {
        return Route::Run(&[Model::Sgb]);
    }
    let stem = Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if let Some((_, sfx)) = stem.rsplit_once('-') {
        if sfx == "A" {
            return Route::Run(&[Model::Agb]);
        }
        if let Some(revs) = cgb_revision_set(sfx) {
            return if revs.contains('C') {
                Route::Run(&[Model::Cgb])
            } else if revs.contains('E') {
                Route::Run(&[Model::CgbE])
            } else {
                Route::RevisionSkip(revs)
            };
        }
    }
    match sub.strip_prefix("/apu/") {
        // README "Results": CPU-CGB-C passes channel 3 and the
        // non-channel-specific tests; CPU-CGB-E passes all.
        Some(apu) if apu.starts_with("channel_3/") || !apu.contains('/') => {
            Route::Run(&[Model::Cgb, Model::CgbE])
        }
        Some(_) => Route::Run(&[Model::CgbE]),
        None => Route::Run(&[Model::Cgb]),
    }
}

/// Every ROM of the suite as (absolute path, collection-relative key),
/// sorted (collect_roms sorts). An empty or unreadable directory panics:
/// that is a corrupt checkout, not a green suite.
fn suite_roms(root: &Path) -> Vec<(PathBuf, String)> {
    let dir = root.join(SUITE_DIR);
    let mut paths = Vec::new();
    common::collect_roms(&dir, true, &mut paths)
        .unwrap_or_else(|e| panic!("same-suite: cannot enumerate {}: {e}", dir.display()));
    assert!(
        !paths.is_empty(),
        "{} exists but contains no .gb/.gbc ROMs — corrupt checkout?",
        dir.display()
    );
    paths
        .into_iter()
        .map(|p| {
            let rel = harness::rel_unix(root, &p);
            (p, rel)
        })
        .collect()
}

/// One ROM on one model through the breakpoint protocol. Per-case panics (a
/// core regression mid-suite) are caught so one broken ROM cannot mask the
/// other cases' results — same rationale as the mooneye harness's run_group.
fn run_case(path: &Path, model: Model) -> Result<(), String> {
    let rom = std::fs::read(path)
        .unwrap_or_else(|e| panic!("same-suite: cannot read {}: {e}", path.display()));
    harness::catch_case(|| {
        let mut gb = harness::boot(&rom, model);
        harness::run_until_breakpoint(&mut gb, common::TIMEOUT_TCYCLES)
            .and_then(|()| harness::check_fib(&gb))
    })
}

/// Known-failure baseline (see `harness::assert_against_baseline`),
/// discovered by running the full matrix; shrinking it is progress,
/// growing it a regression. Empty: every routed case passes.
///
/// The APU legs pass through SameBoy 1.0.2's countdown machinery (src/apu/)
/// with its CGB-revision splits — CPU CGB C and E differ in the noise
/// trigger/NR43 tables, the NRx2 zombie write, the sweep and NRx4 trigger
/// paths and the PCM12/PCM34 read glitch (docs/hardware-state/apu.md has the
/// table). `channel_1_sweep_restart_2` passes on CgbE although the README
/// says even SameBoy-E fails it (SameBoy 1.0.2 passes it).
const BASELINE: &[&str] = &[];

/// Full breakpoint-protocol matrix: every routed rom×model case runs to
/// `LD B,B` (or the 120-emulated-second mooneye timeout) and is checked for
/// the Fibonacci signature; results are ratcheted against the baseline.
/// Revision-skips are announced loudly, never silently dropped.
#[test]
fn same_suite_breakpoint_matrix() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "same_suite_breakpoint_matrix",
            "test-roms/game-boy-test-roms-v7.0 not present",
        );
        return;
    };
    let mut results: Vec<CaseResult> = Vec::new();
    for (path, rel) in suite_roms(&root) {
        let models = match route(&rel) {
            Route::Run(models) => models,
            Route::RevisionSkip(revs) => {
                println!(
                    "note: {rel} skipped — passes only on CGB revision(s) {revs}; \
                     Model::Cgb models CPU CGB C and Model::CgbE CPU CGB E \
                     (ARCHITECTURE.md §CGB revision policy)"
                );
                continue;
            }
        };
        for &model in models {
            results.push(CaseResult {
                key: harness::case_key(&rel, model),
                result: run_case(&path, model),
            });
        }
    }
    harness::assert_against_baseline("same-suite", &results, BASELINE);
}

/// The unsuffixed channel 1/2/4 ROMs SameBoy 1.0.2 passes at CPU CGB C
/// (`mooneyerun --cgbc`); it fails the other 32. Real CPU-CGB-C fails "most"
/// of them (apu/README.md) through the PCM12/PCM34 read glitch.
const SAMEBOY_CGB_C_PASSES: &[&str] = &[
    "same-suite/apu/channel_1/channel_1_nrx2_speed_change.gb",
    "same-suite/apu/channel_1/channel_1_restart_nrx2_glitch.gb",
    "same-suite/apu/channel_1/channel_1_sweep_restart_2.gb",
    "same-suite/apu/channel_1/channel_1_volume_div.gb",
    "same-suite/apu/channel_2/channel_2_nrx2_speed_change.gb",
    "same-suite/apu/channel_2/channel_2_restart_nrx2_glitch.gb",
    "same-suite/apu/channel_2/channel_2_volume_div.gb",
    "same-suite/apu/channel_4/channel_4_delay.gb",
    "same-suite/apu/channel_4/channel_4_lfsr.gb",
    "same-suite/apu/channel_4/channel_4_lfsr15.gb",
    "same-suite/apu/channel_4/channel_4_volume_div.gb",
];

/// CPU CGB C on the channel 1/2/4 ROMs the README verifies only on CGB-E:
/// no hardware verdict exists per ROM, so `Model::Cgb` is pinned to SameBoy
/// 1.0.2's CGB-C verdict on every one of them, passes and failures alike —
/// the check that the CGB-C revision splits (above all the PCM read glitch)
/// land on the same 2 MHz cycles as SameBoy's.
#[test]
fn same_suite_cgb_c_matches_sameboy() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "same_suite_cgb_c_matches_sameboy",
            "test-roms/game-boy-test-roms-v7.0 not present",
        );
        return;
    };
    let mut mismatches = Vec::new();
    let mut checked = 0;
    for (path, rel) in suite_roms(&root) {
        let suffixed = Path::new(&rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.contains('-'));
        if route(&rel) != Route::Run(&[Model::CgbE]) || suffixed {
            continue;
        }
        checked += 1;
        let pass = run_case(&path, Model::Cgb).is_ok();
        if pass != SAMEBOY_CGB_C_PASSES.contains(&rel.as_str()) {
            mismatches.push(format!("{rel}: ours {pass}"));
        }
    }
    assert_eq!(checked, 43, "unsuffixed channel 1/2/4 ROM count drift");
    assert!(
        mismatches.is_empty(),
        "Model::Cgb disagrees with SameBoy 1.0.2 CGB-C: {mismatches:#?}"
    );
}

/// Inventory: (claimed, exempted) collection-relative paths of
/// every `.gb`/`.gbc` under `same-suite/`. Claimed ROMs produce one
/// rom×model case per routed model in `same_suite_breakpoint_matrix`;
/// exempted ROMs are the documented §CGB-revision-policy skips (their
/// suffix revision set has neither C nor E — the extra_length_clocking hole).
pub fn inventory() -> (Vec<String>, Vec<String>) {
    let Some(root) = common::gbtr_root() else {
        return (Vec::new(), Vec::new());
    };
    let mut claimed = Vec::new();
    let mut exempted = Vec::new();
    for (_, rel) in suite_roms(&root) {
        match route(&rel) {
            Route::Run(_) => claimed.push(rel),
            Route::RevisionSkip(_) => exempted.push(rel),
        }
    }
    (claimed, exempted)
}

/// Self-check ahead of the global inventory guard: the inventory partitions
/// the on-disk ROM set exactly (claimed ∩ exempted = ∅, claimed ∪ exempted
/// = every `.gb`/`.gbc` under `same-suite/`), the exempt set is pinned to
/// the five documented revision-skips and the partition sizes to the v7.0
/// checkout, so a re-pinned collection or a routing change fails loudly.
#[test]
fn same_suite_inventory_partitions_disk_exactly() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "same_suite_inventory_partitions_disk_exactly",
            "test-roms/game-boy-test-roms-v7.0 not present",
        );
        return;
    };
    let (claimed, exempted) = inventory();
    let claimed_set: BTreeSet<&str> = claimed.iter().map(String::as_str).collect();
    let exempted_set: BTreeSet<&str> = exempted.iter().map(String::as_str).collect();
    assert_eq!(
        claimed_set.len(),
        claimed.len(),
        "duplicate claimed entries"
    );
    assert_eq!(
        exempted_set.len(),
        exempted.len(),
        "duplicate exempted entries"
    );
    let overlap: Vec<&&str> = claimed_set.intersection(&exempted_set).collect();
    assert!(overlap.is_empty(), "claimed ∩ exempted ≠ ∅: {overlap:?}");
    let on_disk: BTreeSet<String> = suite_roms(&root).into_iter().map(|(_, rel)| rel).collect();
    let union: BTreeSet<&str> = claimed_set.union(&exempted_set).copied().collect();
    let on_disk_refs: BTreeSet<&str> = on_disk.iter().map(String::as_str).collect();
    assert_eq!(
        union, on_disk_refs,
        "inventory does not cover the on-disk ROM set exactly"
    );
    // The exempt set is exactly the five on-disk revision-skips of the
    // module docs (suffix sets with neither C nor E), in collect_roms walk
    // order.
    assert_eq!(
        exempted,
        [
            "same-suite/apu/channel_1/channel_1_extra_length_clocking-cgb0B.gb",
            "same-suite/apu/channel_2/channel_2_extra_length_clocking-cgb0B.gb",
            "same-suite/apu/channel_3/channel_3_extra_length_clocking-cgb0.gb",
            "same-suite/apu/channel_3/channel_3_extra_length_clocking-cgbB.gb",
            "same-suite/apu/channel_4/channel_4_extra_length_clocking-cgb0B.gb",
        ],
        "exempt set drifted from the five documented revision-skips"
    );
    assert_eq!(on_disk.len(), 78, "same-suite ships 78 ROMs in v7.0");
    assert_eq!(claimed.len(), 73, "claimed-ROM count drift");
}

#[test]
fn same_suite_route_unsuffixed_apu_follows_the_readme() {
    // Channel 1/2/4: verified on CPU-CGB-E only.
    for rel in [
        "same-suite/apu/channel_1/channel_1_align.gb",
        "same-suite/apu/channel_2/channel_2_duty.gb",
        "same-suite/apu/channel_4/channel_4_lfsr_15_7.gb",
    ] {
        assert_eq!(route(rel), Route::Run(&[Model::CgbE]), "{rel}");
    }
    // Channel 3 and the non-channel-specific tests: CPU-CGB-C and E.
    for rel in [
        "same-suite/apu/channel_3/channel_3_delay.gb",
        "same-suite/apu/div_write_trigger_10.gb",
    ] {
        assert_eq!(route(rel), Route::Run(&[Model::Cgb, Model::CgbE]), "{rel}");
    }
}

#[test]
fn same_suite_route_other_dirs_stay_on_cgb() {
    for rel in [
        "same-suite/dma/hdma_mode0.gb",
        "same-suite/interrupt/ei_delay_halt.gb",
        "same-suite/ppu/blocking_bgpi_increase.gb",
    ] {
        assert_eq!(route(rel), Route::Run(&[Model::Cgb]), "{rel}");
    }
}

#[test]
fn same_suite_route_revision_sets_pick_c_then_e() {
    assert_eq!(
        route("same-suite/apu/channel_1/channel_1_freq_change_timing-cgb0BC.gb"),
        Route::Run(&[Model::Cgb])
    );
    assert_eq!(
        route("same-suite/apu/channel_1/channel_1_freq_change_timing-cgbDE.gb"),
        Route::Run(&[Model::CgbE])
    );
}

#[test]
fn same_suite_route_revision_sets_without_c_or_e_are_skips() {
    // The on-disk skip set; each carries its revision letters for the note.
    assert_eq!(
        route("same-suite/apu/channel_3/channel_3_extra_length_clocking-cgb0.gb"),
        Route::RevisionSkip("0")
    );
    assert_eq!(
        route("same-suite/apu/channel_1/channel_1_extra_length_clocking-cgb0B.gb"),
        Route::RevisionSkip("0B")
    );
    assert_eq!(
        route("same-suite/apu/channel_3/channel_3_extra_length_clocking-cgbB.gb"),
        Route::RevisionSkip("B")
    );
}

#[test]
fn same_suite_route_a_suffix_is_agb() {
    assert_eq!(
        route("same-suite/apu/channel_1/channel_1_freq_change_timing-A.gb"),
        Route::Run(&[Model::Agb])
    );
}

#[test]
fn same_suite_route_sgb_dir_is_sgb() {
    assert_eq!(
        route("same-suite/sgb/command_mlt_req.gb"),
        Route::Run(&[Model::Sgb])
    );
    assert_eq!(
        route("same-suite/sgb/command_mlt_req_1_incrementing.gb"),
        Route::Run(&[Model::Sgb])
    );
}

#[test]
fn same_suite_route_non_revision_dash_token_is_part_of_the_name() {
    // A dash token that is not a revision suffix (hypothetical) is part of
    // the name, not routing information.
    assert_eq!(
        route("same-suite/apu/some-test.gb"),
        Route::Run(&[Model::Cgb, Model::CgbE])
    );
    // "cgb" with no letters or with letters outside 0/A/B/C/D/E is not a
    // revision set either.
    assert_eq!(cgb_revision_set("cgb"), None);
    assert_eq!(cgb_revision_set("cgbX"), None);
    assert_eq!(cgb_revision_set("agb"), None);
}
