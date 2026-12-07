// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! gambatte suite harness (`gambatte/`, 3524 ROMs).
//!
//! Protocol per the bundle's `gambatte/game-boy-test-roms-howto.md`, the
//! file names, the hwtests print routines and the reference pictures; the
//! specification with its counts is
//! `docs/rederivation/gambatte-suite-harness.md`, "Specification".
//!
//! * **Run length**: the howto's 15 LCD frames, 15 × 70224 = 1 053 360
//!   T-cycles from the post-boot hand-off, then one more frame, whose
//!   picture and raw audio are judged. Measured: every case gives the same
//!   verdict judged after 15 frames as after 16
//!   ([`run_length_decides_no_case`]); the 16th is kept because the golden
//!   fingerprint is taken at that instant. `GameBoy::cycles()` counts
//!   normal-speed dots, so the target measures LCD frames for the `_ds`
//!   ROMs that switch speed.
//! * **Models**: the howto's two devices, `dmg08` on [`Model::Dmg`] and
//!   `cgb04c` (CPU CGB C) on [`Model::Cgb`]. No result names an AGB; the 17
//!   `_gba.png` pictures are no reference.
//! * **Verdicts** ([`verdict`]): `_out<hex>` reads the top tile row in the
//!   ROM's own digit tiles; `_outaudio0` / `_outaudio1` want the judged
//!   frame's raw (pre-resample, pre-high-pass) stream to hold one value /
//!   to change; otherwise a reference picture beside the ROM
//!   ([`harness::expect_frame_png`]).
//! * **Names and pictures** ([`plan`]): a result word applies to the model
//!   words since the previous one. An `x` before a result word or picture
//!   suffix (`xout…`, `_xdmg08.png`, `_xcgb.png`) marks a side no case runs
//!   for. A bare `<stem>.png` is the picture of the model the extension
//!   names (`.gb` DMG, `.gbc` CGB) when that side has no tagged picture.
//! * **DMG palette kernels** (12 ROMs): eight `_dmg08.png` and four bare
//!   PNGs are not what a DMG shows. These ROMs plan no matrix case; the
//!   evidence is at the lists in [`dmg_palette`].
//!   One bare picture is superseded by a tagged capture of the same kernel
//!   and is no reference ([`SUPERSEDED_BARE_PNG`]).
//! * **`_dmg08_cgb_blank`** (2 halt ROMs): the ROM never prints; both
//!   models want a white top tile row ([`verdict::check_blank`]).
//! * **The reference unit** ([`reference_unit`]): CGB cases start with the
//!   one power-on OBJ palette colour a reference picture shows.
//!
//! Result keys are `gambatte/<rel> [Model]`; the known-failure baseline
//! lives in `baselines/gambatte.txt` (one key per line, `#` comments).

use std::path::{Path, PathBuf};

use slopgb_core::{CYCLES_PER_FRAME, GameBoy, Model};

use crate::common::{self, framecmp::CgbColorMap};
use crate::harness::{self, CaseResult};

mod plan;
mod reference_unit;
mod verdict;

use plan::{Check, plan_rom_on_disk};
use reference_unit::boot_on_reference_unit;
use verdict::{check_audio, check_blank, check_hex_screen};

/// The howto's exit condition: 15 LCD frames = 1 053 360 T-cycles.
const RUN_DOTS: u64 = 15 * CYCLES_PER_FRAME as u64;

/// Known-failure baseline (see `harness::assert_against_baseline`).
const BASELINE_TXT: &str = include_str!("baselines/gambatte.txt");

// ---------------------------------------------------------------------------
// case runner
// ---------------------------------------------------------------------------

/// Advance to an absolute dot (normal-speed T-cycle) position;
/// instruction-granular, so the target is overshot by at most one
/// instruction — irrelevant for these static end-state screens.
fn run_to_dot(gb: &mut GameBoy, dot: u64) {
    while gb.cycles() < dot {
        gb.step();
    }
}

/// Run to `end_dot` and return the raw audio of the frame ending there.
fn run_judged_frame(gb: &mut GameBoy, end_dot: u64) -> Vec<(f32, f32)> {
    run_to_dot(gb, end_dot - u64::from(CYCLES_PER_FRAME));
    let mut samples = Vec::new();
    gb.drain_audio_raw(&mut samples);
    samples.clear();
    run_to_dot(gb, end_dot);
    gb.drain_audio_raw(&mut samples);
    samples
}

/// `check` on the machine's current frame and the judged frame's `samples`.
fn judge(
    check: &Check,
    rom: &[u8],
    rom_path: &Path,
    gb: &GameBoy,
    samples: &[(f32, f32)],
) -> Result<(), String> {
    match check {
        Check::Hex(hex) => check_hex_screen(rom, gb.frame(), hex),
        Check::Audio(expect_sound) => check_audio(samples, *expect_sound),
        Check::Blank => check_blank(gb.frame()),
        Check::Png(suffix) => {
            let stem = rom_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let png = rom_path
                .parent()
                .unwrap_or(Path::new(""))
                .join(format!("{stem}{suffix}.png"));
            // DMG references are the howto's greys (identity); CGB references
            // go through the howto's CGB colour conversion.
            let map = if gb.model().is_cgb() {
                CgbColorMap::Gambatte
            } else {
                CgbColorMap::Identity
            };
            harness::expect_frame_png(gb, &png, map)
        }
    }
}

fn run_case(rom: &[u8], model: Model, check: &Check, rom_path: &Path) -> Result<(), String> {
    let mut gb = boot_on_reference_unit(rom, model);
    let samples = run_judged_frame(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
    judge(check, rom, rom_path, &gb, &samples)
}

// ---------------------------------------------------------------------------
// suite walk + inventory
// ---------------------------------------------------------------------------

/// Every ROM under `gambatte/`, sorted (collect_roms order).
fn suite_roms(root: &Path) -> Vec<PathBuf> {
    let dir = root.join("gambatte");
    let mut roms = Vec::new();
    common::collect_roms(&dir, true, &mut roms)
        .unwrap_or_else(|e| panic!("cannot enumerate ROMs under {}: {e}", dir.display()));
    assert!(
        !roms.is_empty(),
        "gambatte/ exists but contains no ROMs — corrupt checkout?"
    );
    roms
}

/// Bare `<stem>.png` pictures that are not references: each is superseded by
/// a tagged capture of the same kernel that this harness runs.
///
/// `old/offset_3/scx_during_m3_ds_3.png` is a 2007 drawing (svn r6, "Add
/// hwtests"): alone among the directory's `_ds` pictures it carries GIMP's
/// 72.009 dpi tag, and its white is #FFFFFF painted over a gambatte
/// screenshot whose #F8F8F8 survives on two pixels of line 0. Svn r246
/// ("tons of re (cgb _and_ dmg)", 2011-07-23) moved the directory to
/// `old/` and added `scx_0360c0/`, the same seven handlers rung for rung
/// (SCX 3 at `$1000`, `$60` at `$101E + n`, `$C0` at `$106A - n`) over tiles
/// that show the pixel grid, with `_cgb.png` references — `_cgb04c.png`
/// since "hwtests: indicate cgb revision tested" (2015-03-23). Mapped onto
/// the old ROM's two tiles, those captures equal the old pictures on six
/// rungs and differ from this one on lines 1-143, x 141-143: it draws the
/// tile grid three pixels left, where the `_cgb04c` capture has it on the
/// 8-pixel grid. `scx_0360c0/scx_during_m3_ds_3` [Cgb] passes.
const SUPERSEDED_BARE_PNG: &[&str] =
    &["gambatte/scx_during_m3/old/offset_3/scx_during_m3_ds_3.gbc"];

/// The planned (model, check) cases of one ROM.
fn rom_cases(rom_path: &Path) -> Vec<(Model, Check)> {
    if dmg_palette::judged_apart(rom_path) {
        return Vec::new();
    }
    let (mut dmg, mut cgb) = plan_rom_on_disk(rom_path);
    if SUPERSEDED_BARE_PNG
        .iter()
        .any(|rel| rom_path.ends_with(rel))
    {
        dmg = dmg.filter(|c| *c != Check::Png(""));
        cgb = cgb.filter(|c| *c != Check::Png(""));
    }
    let mut cases = Vec::new();
    if let Some(check) = dmg {
        cases.push((Model::Dmg, check));
    }
    if let Some(check) = cgb {
        cases.push((Model::Cgb, check));
    }
    cases
}

pub fn inventory() -> (Vec<String>, Vec<String>) {
    let Some(root) = common::gbtr_root() else {
        return (Vec::new(), Vec::new());
    };
    let mut claimed = Vec::new();
    let mut exempted = Vec::new();
    for rom_path in suite_roms(&root) {
        let rel = harness::rel_unix(&root, &rom_path);
        if rom_cases(&rom_path).is_empty() {
            exempted.push(rel);
        } else {
            claimed.push(rel);
        }
    }
    (claimed, exempted)
}

/// The 51 ROMs that produce no machine-checkable case, by category. The
/// howto defines exactly three verdict mechanisms (audio tag, hex tag,
/// reference PNG); these ROMs have none, or only `x`-marked ones, or only a
/// bare picture that a tagged capture supersedes ([`SUPERSEDED_BARE_PNG`]).
/// The twelve of [`dmg_palette`] are exempt on top of these.
const EXEMPT: &[&str] = &[
    // Fully x-marked PNG references (unverified `_xcgb.png` only).
    "gambatte/bgtiledata/bgtiledata_spx08_ds_1.gbc",
    "gambatte/bgtiledata/bgtiledata_spx08_ds_2.gbc",
    // Root-level dumper / manual-inspection ROMs: they render or store
    // hardware state for a human (or write SRAM) and ship no expectation.
    "gambatte/cgb_bgp_dumper.gbc",
    "gambatte/cgb_objp_dumper.gbc",
    "gambatte/fexx_ffxx_dumper.gbc",
    "gambatte/fexx_read_reset_set_dumper.gbc",
    "gambatte/ioregs_reset_dumper.gbc",
    "gambatte/jpadirq_1.gbc",
    "gambatte/jpadirq_2.gbc",
    // Fully x-marked string tag (`_xout0`, no other expectation).
    "gambatte/m0enable/lycdisable_ff45_ds_2_xout0.gbc",
    // OAM/VRAM dumper ROMs: dump DMA results to the screen for manual
    // comparison; no expectation files exist.
    "gambatte/oamdma/oamdma_src80_oambusy_dumper_1.gbc",
    "gambatte/oamdma/oamdma_srcC0_oambusy_dumper_1.gbc",
    "gambatte/oamdma/oamdmasrc8000_gdmasrcC000_2xgdmalen09_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrc8000_gdmasrcC000_2xgdmalen09_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen04_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen04_oamdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen13_oamdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen13_vramdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_2xgdmalen09_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_2xgdmalen09_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen09_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen09_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_2.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_ds_2.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_ds_3.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_vramdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC0F0_gdmalen13_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC0F0_gdmalen13_vramdumper_1.gbc",
    // Its only picture is superseded (`SUPERSEDED_BARE_PNG`).
    "gambatte/scx_during_m3/old/offset_3/scx_during_m3_ds_3.gbc",
    // Fully x-marked audio tag on both sides (`_dmg08_cgb_xoutaudio1`).
    "gambatte/sound/ch1_duty0_to_duty3_pos3_1_dmg08_cgb_xoutaudio1.gbc",
    // Manual sprite-inspection ROMs: no tag, no reference image.
    "gambatte/sprites/11spritesPrLine_10xposA8.gbc",
    "gambatte/sprites/late_disable_group_image_1.gb",
    "gambatte/sprites/late_disable_group_image_2.gb",
    "gambatte/sprites/late_disable_group_image_3.gb",
    "gambatte/sprites/late_disable_group_image_4.gb",
    "gambatte/sprites/late_disable_group_image_5.gb",
    "gambatte/sprites/late_disable_group_image_6.gb",
    "gambatte/sprites/late_disable_group_image_7.gb",
    "gambatte/sprites/late_disable_group_image_8.gb",
    "gambatte/sprites/late_disable_group_image_9.gb",
    "gambatte/sprites/late_disable_scx5_1.gb",
    "gambatte/sprites/late_disable_scx5_2.gb",
    "gambatte/sprites/late_disable_sp00x18_1.gb",
    "gambatte/sprites/late_disable_sp00x18_2.gb",
    // Fully x-marked string tag (`_dmg08_xout0`, no CGB expectation).
    "gambatte/sprites/sprite_late_enable_spx19_2_dmg08_xout0.gb",
    // More root-level dumpers.
    "gambatte/sram.gbc",
    "gambatte/vram_dumper.gbc",
    "gambatte/wram_dumper.gbc",
];

// ---------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------

// The twelve DMG palette ROMs `rom_cases` plans no case for, and their tests.
mod dmg_palette;

// ---- pinned-behavior tests relocated to child modules (pure code motion) ----
mod eager_web;
mod misc;
mod oam_vram;
mod window;

// The planned case set as one hash.
mod plan_pin;

#[test]
fn gambatte_matrix() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr("gambatte", "game-boy-test-roms collection not present");
        return;
    };
    let roms: Vec<_> = suite_roms(&root)
        .into_iter()
        .filter(|p| !rom_cases(p).is_empty()) // exempt; pinned by gambatte_inventory_is_exact
        .collect();
    let full = roms.len();
    // `SLOPGB_GBTR_FILTER=<substring>` narrows the run to matching paths — a
    // developer loop over one family instead of the whole 5259-case matrix. The
    // count pin below is skipped when it is set, so a filtered run can never be
    // mistaken for a clean matrix.
    let filter = std::env::var("SLOPGB_GBTR_FILTER").ok();
    let roms: Vec<_> = match &filter {
        Some(f) => roms
            .into_iter()
            .filter(|p| harness::rel_unix(&root, p).contains(f.as_str()))
            .collect(),
        None => roms,
    };
    let results = harness::run_cases_parallel(&roms, |rom_path| {
        let rel = harness::rel_unix(&root, rom_path);
        let rom =
            std::fs::read(rom_path).unwrap_or_else(|e| panic!("read {}: {e}", rom_path.display()));
        rom_cases(rom_path)
            .into_iter()
            .map(|(model, check)| CaseResult {
                key: harness::case_key(&rel, model),
                result: harness::catch_case(|| run_case(&rom, model, &check, rom_path)),
            })
            .collect()
    });
    if let Some(f) = &filter {
        println!(
            "gambatte: FILTERED to {f:?} — {}/{full} roms, count pin skipped",
            roms.len()
        );
    } else {
        // Routing pin: 5259 cases = 4674 hex + 361 png + 220 audio + 4 blank
        // over 3461 claimed ROMs (`gambatte_plan_is_pinned` pins each case).
        assert_eq!(results.len(), 5259, "case-matrix drift");
    }
    let passed = results.iter().filter(|c| c.result.is_ok()).count();
    println!("gambatte: {passed}/{} cases pass", results.len());
    harness::assert_against_baseline("gambatte", &results, &harness::parse_baseline(BASELINE_TXT));
}

/// The pixel-reference pin for the render-reclock rows.
fn assert_pixel_leg_eager(root: &Path, rel: &str, model: Model) {
    assert_pixel_leg(root, rel, model, harness::boot, "eager");
}

/// Shared body of the render-reclock pixel pins: boot via `boot`, render the
/// suite's evaluated frame, and assert it matches the sibling reference PNG.
fn assert_pixel_leg(
    root: &Path,
    rel: &str,
    model: Model,
    boot: fn(&[u8], Model) -> GameBoy,
    clock: &str,
) {
    let path = root.join(rel);
    let rom = std::fs::read(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
    let mut gb = boot(&rom, model);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let (png, map) = if rel.starts_with("mealybug-tearoom-tests/") {
        // Mealybug protocol: run to LD B,B then one settled frame; Identity map.
        harness::run_until_breakpoint(&mut gb, common::TIMEOUT_TCYCLES)
            .unwrap_or_else(|e| panic!("{rel} [{model:?}] no breakpoint: {e}"));
        harness::run_for_frames(&mut gb, 1);
        let suffix = if model.is_cgb() {
            "_cgb_c"
        } else {
            "_dmg_blob"
        };
        (
            path.with_file_name(format!("{stem}{suffix}.png")),
            CgbColorMap::Identity,
        )
    } else {
        // Gambatte protocol: 15-frame warmup + 1 evaluated frame; Png ref via
        // `plan_rom_on_disk`; DMG Identity, CGB Gambatte colour map.
        run_to_dot(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
        let (dmg, cgb) = plan_rom_on_disk(&path);
        let Some(Check::Png(suffix)) = (if model.is_cgb() { cgb } else { dmg }) else {
            panic!("{rel} [{model:?}] is not a Png-reference leg");
        };
        let map = if model.is_cgb() {
            CgbColorMap::Gambatte
        } else {
            CgbColorMap::Identity
        };
        (
            path.parent()
                .unwrap_or(Path::new(""))
                .join(format!("{stem}{suffix}.png")),
            map,
        )
    };
    harness::expect_frame_png(&gb, &png, map)
        .unwrap_or_else(|e| panic!("{rel} [{model:?}] {clock} render: {e}"));
}

/// Self-verifying inventory: claimed ∩ exempted = ∅ and claimed ∪ exempted
/// covers the on-disk ROM set exactly, with the exemptions pinned to the
/// documented lists: [`EXEMPT`] and the twelve of [`dmg_palette`].
#[test]
fn gambatte_inventory_is_exact() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "gambatte_inventory_is_exact",
            "game-boy-test-roms collection not present",
        );
        return;
    };
    let (claimed, exempted) = inventory();
    let mut on_disk: Vec<String> = suite_roms(&root)
        .iter()
        .map(|p| harness::rel_unix(&root, p))
        .collect();
    on_disk.sort();
    let mut union: Vec<String> = claimed.iter().chain(&exempted).cloned().collect();
    union.sort();
    assert_eq!(union, on_disk, "claimed ∪ exempted ≠ on-disk ROM set");
    assert!(
        claimed.iter().all(|c| !exempted.contains(c)),
        "claimed ∩ exempted ≠ ∅"
    );
    let mut exempted_sorted = exempted.clone();
    exempted_sorted.sort();
    let mut expected: Vec<&str> = EXEMPT.to_vec();
    expected.extend(dmg_palette::NO_BLEND_PIXEL);
    expected.extend(dmg_palette::CGB_PICTURE);
    expected.sort_unstable();
    assert_eq!(
        exempted_sorted, expected,
        "exempt set drifted from the documented list"
    );
    assert_eq!(claimed.len(), 3461, "claimed-ROM count drift");
    assert_eq!(on_disk.len(), 3524, "gambatte suite ROM count drift");
}

/// The 16th frame decides no case: judged after 15 frames (the audio over
/// frame 15), every case gives the verdict it gives after 16. Measured
/// 2026-12-07: all 5259 agree, so no ROM prints or changes its sound in the
/// 16th frame here. Ignored because it replays the whole matrix.
#[test]
#[ignore = "replays the whole gambatte matrix (~1 min)"]
fn run_length_decides_no_case() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "run_length_decides_no_case",
            "game-boy-test-roms collection not present",
        );
        return;
    };
    let roms = suite_roms(&root);
    let decided: Vec<String> = harness::par_map(&roms, |rom_path| {
        let rom =
            std::fs::read(rom_path).unwrap_or_else(|e| panic!("read {}: {e}", rom_path.display()));
        let rel = harness::rel_unix(&root, rom_path);
        rom_cases(rom_path)
            .into_iter()
            .filter_map(|(model, check)| {
                let mut gb = boot_on_reference_unit(&rom, model);
                let samples = run_judged_frame(&mut gb, RUN_DOTS);
                let after_15 = judge(&check, &rom, rom_path, &gb, &samples).is_ok();
                let samples = run_judged_frame(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
                let after_16 = judge(&check, &rom, rom_path, &gb, &samples).is_ok();
                (after_15 != after_16).then(|| harness::case_key(&rel, model))
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(decided.is_empty(), "the 16th frame decides {decided:?}");
}
