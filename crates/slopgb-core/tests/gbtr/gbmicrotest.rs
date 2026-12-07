// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! GBMicrotest suite harness (`gbmicrotest/`, 513 flat ROMs).
//!
//! Protocol (`gbmicrotest/game-boy-test-roms-howto.md`): a test writes its
//! result to HRAM — $FF80 actual value, $FF81 expected value, $FF82 verdict
//! ($01 pass, $FF fail). Only $FF82 may be trusted ("You should only check
//! `0xFF82` when evaluating test results"); $FF80/$FF81 are reported in
//! failure messages purely for triage. A test stores each byte once
//! (`test_end2`, gbmicrotest `macros.inc`) and then loops forever; there is
//! no completion signal and no "not done" value, since $FF82 holds power-on
//! HRAM until the verdict store. So every ROM runs the howto's two frames,
//! the [`LONG_RUNNERS`] on to [`DEADLINE_TCYCLES`], and then $FF82 is read
//! once.
//!
//! Model routing: the howto pins the verified hardware to a DMG-CPU-08
//! board, i.e. a DMG-CPU B or C SoC — every ROM therefore runs on
//! [`Model::Dmg`] only (docs/ARCHITECTURE.md §CGB revision policy has no
//! gbmicrotest row: the suite never touches a CGB model).

use slopgb_core::{CLOCK_HZ, Model};

use crate::common;
use crate::harness::{self, CaseResult};

/// 0.6 emulated seconds from boot: the [`LONG_RUNNERS`] run, the howto's
/// ~380 ms with >50% margin.
const DEADLINE_TCYCLES: u64 = CLOCK_HZ as u64 * 3 / 5;

/// The howto's one exception to the two-frame run ("Exit Condition": about
/// 380 ms emulated); it runs to [`DEADLINE_TCYCLES`].
const LONG_RUNNERS: &[&str] = &["is_if_set_during_ime0.gb"];

/// ROMs that depend on OAM they never write. Each writes at most four
/// entries, enables objects and reads STAT on line 1 expecting mode 3 to have
/// ended; any unwritten entry with a visible Y and X < 168 adds an object
/// penalty that lengthens mode 3 (Pan Docs "Object Attribute Memory (OAM)",
/// "Rendering overview"). The DMG boot ROM leaves OAM as it found it; the
/// DMG-CPU-08 post-boot OAM (gambatte `fexx_ffxx_dumper_dmg08.bin`) fails all
/// of them and a cleared OAM passes, so [`run_case`] clears it. The `_a`
/// siblings expect mode 3 and need none.
const OAM_CLEARED: &[&str] = &[
    "ppu_sprite0_scx0_b.gb",
    "ppu_sprite0_scx1_b.gb",
    "ppu_sprite0_scx2_b.gb",
    "ppu_sprite0_scx3_b.gb",
    "ppu_sprite0_scx4_b.gb",
    "ppu_sprite0_scx5_b.gb",
    "ppu_sprite0_scx6_b.gb",
    "ppu_sprite0_scx7_b.gb",
    "sprite4_0_b.gb",
    "sprite4_1_b.gb",
    "sprite4_2_b.gb",
    "sprite4_3_b.gb",
    "sprite4_4_b.gb",
    "sprite4_5_b.gb",
    "sprite4_6_b.gb",
    "sprite4_7_b.gb",
    "sprite_0_b.gb",
    "sprite_1_b.gb",
];

/// ROMs with no $FF82 verdict: testbenches/visual experiments shipped
/// alongside the pass/fail tests (the howto's protocol does not apply).
/// None uses `test_end2`, and no image stores a verdict to $FF82 (no
/// `LDH ($82),A` = E0 82, `LD ($FF82),A` = EA 82 FF or `LD HL,$FF82` =
/// 21 82 FF), so no emulator fix can make them report. `dma_basic.gb` does
/// write $FF80-$FF83, but with the routine it then jumps to: E0 46
/// (`LDH ($46),A`, start OAM DMA) and 18 FE (`JR` to itself), so $FF82 holds
/// the `JR` opcode for good.
const TESTBENCHES: &[&str] = &[
    "000-oam_lock.gb",
    "000-write_to_x8000.gb",
    "001-vram_unlocked.gb",
    "002-vram_locked.gb",
    "004-tima_boot_phase.gb",
    "004-tima_cycle_timer.gb",
    "007-lcd_on_stat.gb",
    "400-dma.gb",
    "500-scx-timing.gb",
    "800-ppu-latch-scx.gb",
    "801-ppu-latch-scy.gb",
    "802-ppu-latch-tileselect.gb",
    "803-ppu-latch-bgdisplay.gb",
    "audio_testbench.gb",
    "cpu_bus_1.gb",
    "dma_basic.gb",
    "flood_vram.gb",
    "lcdon_write_timing.gb",
    "ly_while_lcd_off.gb",
    "minimal.gb",
    "mode2_stat_int_to_oam_unlock.gb",
    "oam_sprite_trashing.gb",
    "poweron.gb",
    "ppu_scx_vs_bgp.gb",
    "ppu_sprite_testbench.gb",
    "ppu_spritex_vs_scx.gb",
    "ppu_win_vs_wx.gb",
    "ppu_wx_early.gb",
    "temp.gb",
    "toggle_lcdc.gb",
    "wave_write_to_0xC003.gb",
];

/// ROMs that compare against a value their own code path cannot produce, so
/// $FF82 = $FF on any machine. Upstream ships them unchanged; the builds
/// with the one operand corrected are [`CORRECTED_FIXTURES`]
/// (`roms/gbmicrotest-fixed/README.md` has the derivations).
///
/// * `halt_op_dupe_delay.gb` wants DIV = $55 at a read 64 M-cycles after it
///   resets DIV (`halt` with IME off and a STAT interrupt pending, the `nop`
///   after it twice, 58 more, `ldh a,(DIV)`). DIV counts once per 64
///   M-cycles: `div_inc_timing_b` reads 1 at that distance.
/// * `stat_write_glitch_l154_d.gb` wants IF = $E0 a frame after it switches
///   the LCD on, with IE 0, interrupts off and no IF write in between, so
///   line 144's VBlank bit is still set. Its own header table records E1
///   there, and `stat_write_glitch_l154_c` is the same read after a
///   `clear_if`.
const STALE_EXPECTATIONS: &[&str] = &["halt_op_dupe_delay.gb", "stat_write_glitch_l154_d.gb"];

/// The [`STALE_EXPECTATIONS`] ROMs rebuilt from upstream's source with the
/// expected value corrected, committed under `<repo>/roms/gbmicrotest-fixed/`.
const CORRECTED_FIXTURES: &[&str] = &[
    "halt_op_dupe_delay_fixed.gb",
    "stat_write_glitch_l154_d_fixed.gb",
];

/// Judge the HRAM result block: `status` ($FF82) $01 passes, $FF fails, any
/// other byte is no verdict. `actual`/`expected` ($FF80/$FF81) are
/// diagnostics only (some tests set $FF80 == $FF81 even on failure).
fn verdict(actual: u8, expected: u8, status: u8) -> Result<(), String> {
    match status {
        0x01 => Ok(()),
        0xFF => Err(format!(
            "$FF82=$FF (fail): actual $FF80={actual:#04x}, expected $FF81={expected:#04x}"
        )),
        other => Err(format!(
            "$FF82={other:#04x} (no verdict, neither $01 pass nor $FF fail): \
             actual $FF80={actual:#04x}, expected $FF81={expected:#04x}"
        )),
    }
}

/// Known-failure baseline (ratchet): the rom×model cases that currently
/// fail. Shrinking this file is progress; growing it is a regression
/// (`harness::assert_against_baseline`).
const BASELINE_TXT: &str = include_str!("baselines/gbmicrotest.txt");

/// Run the ROM at collection-relative `rel` on DMG per the howto (module
/// docs): two frames, then on to [`long_run`]'s T-cycles from boot if it has
/// any, then judge $FF82 once. [`OAM_CLEARED`] ROMs start with OAM zeroed.
fn run_case(rel: &str, rom: &[u8]) -> Result<(), String> {
    let mut gb = harness::boot(rom, Model::Dmg);
    if OAM_CLEARED.contains(&file_name(rel)) {
        harness::clear_oam(&mut gb);
    }
    let start = gb.cycles();
    harness::run_for_frames(&mut gb, 2);
    if let Some(run) = long_run(rel) {
        let deadline = start.saturating_add(run);
        while gb.cycles() < deadline {
            gb.step();
        }
    }
    verdict(
        gb.peek_no_io(0xFF80),
        gb.peek_no_io(0xFF81),
        gb.peek_no_io(0xFF82),
    )
}

/// Enumerate the suite directory as collection-relative forward-slash
/// paths, sorted (via `collect_roms`). Panics on a missing/unreadable
/// directory — callers check `gbtr_root()` first.
fn suite_roms(root: &std::path::Path) -> Vec<String> {
    let dir = root.join("gbmicrotest");
    let mut paths = Vec::new();
    common::collect_roms(&dir, false, &mut paths)
        .unwrap_or_else(|e| panic!("cannot enumerate {}: {e}", dir.display()));
    assert!(
        !paths.is_empty(),
        "{} exists but contains no .gb/.gbc ROMs — corrupt checkout?",
        dir.display()
    );
    paths
        .iter()
        .map(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).expect("utf-8 name");
            format!("gbmicrotest/{name}")
        })
        .collect()
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// Not run by the matrix: [`TESTBENCHES`] and [`STALE_EXPECTATIONS`].
fn is_exempt(rel: &str) -> bool {
    let name = file_name(rel);
    TESTBENCHES.contains(&name) || STALE_EXPECTATIONS.contains(&name)
}

/// T-cycles from boot to run a [`LONG_RUNNERS`] ROM; `None` = two frames.
fn long_run(rel: &str) -> Option<u64> {
    LONG_RUNNERS
        .contains(&file_name(rel))
        .then_some(DEADLINE_TCYCLES)
}

/// Inventory hook for the coverage guard: (claimed, exempted)
/// collection-relative paths of every `.gb`/`.gbc` under `gbmicrotest/`.
/// Exempted = [`is_exempt`]; everything else produces exactly one DMG case.
pub fn inventory() -> (Vec<String>, Vec<String>) {
    let Some(root) = common::gbtr_root() else {
        return (Vec::new(), Vec::new());
    };
    suite_roms(&root)
        .into_iter()
        .partition(|rel| !is_exempt(rel))
}

/// Full matrix: every claimed ROM × DMG through the $FF82 protocol,
/// ratcheted against the known-failure baseline.
#[test]
fn gbmicrotest_dmg_matrix() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "gbmicrotest",
            &format!("test-roms/{} not present", common::GBTR_DIR),
        );
        return;
    };
    let mut results: Vec<CaseResult> = Vec::new();
    for rel in suite_roms(&root) {
        if is_exempt(&rel) {
            // No verdict to read (TESTBENCHES), or one that cannot be a pass
            // (STALE_EXPECTATIONS).
            continue;
        }
        let path = root.join(&rel);
        let rom = std::fs::read(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        results.push(CaseResult {
            key: harness::case_key(&rel, Model::Dmg),
            result: harness::catch_case(|| run_case(&rel, &rom)),
        });
    }
    harness::assert_against_baseline(
        "gbmicrotest",
        &results,
        &harness::parse_baseline(BASELINE_TXT),
    );
}

/// The corrected builds of the [`STALE_EXPECTATIONS`] ROMs pass. They are
/// committed, so this never skips.
#[test]
fn corrected_fixtures_pass() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../roms/gbmicrotest-fixed");
    for name in CORRECTED_FIXTURES {
        let path = dir.join(name);
        let rom = std::fs::read(&path).unwrap_or_else(|e| {
            panic!(
                "cannot read {}: {e} (rebuild per roms/gbmicrotest-fixed/README.md)",
                path.display()
            )
        });
        assert_eq!(run_case(name, &rom), Ok(()), "{name}");
    }
}

/// DMG sprite0 mode-3→0 boundary read (`ppu_sprite0_scx{2,6}_b`). Each `_b`
/// ROM reads STAT with its measurement `ldh a,(FF41)` landing exactly on the
/// bare-line mode-0 flip and wants mode 0 (`$80`); its `_a` sibling reads one
/// M-cycle earlier and wants mode 3 (`$83`) — the pair brackets `flip_dot`.
/// The mode-0 flip is inclusive (mode 0 is visible AT `flip_dot`), so the
/// CPU-visible boundary sits at `read_pos_hd` == `2*flip`. The bare-exit arm's
/// emergent `2*flip + 2` over-holds by 2hd, forcing mode 3 (`$83`, wrong); the
/// `- carry` term lands the carried partners (`gambatte late_scx4_1`/
/// `m2int_m3stat_1`, same `read_pos_hd` 512 wanting mode 3) at `2*flip - 2`, so
/// dropping the `+2` for the POLLED read (`!read_carried`) is the exact
/// discriminator. DMG-scoped (`!is_cgb`) + polled; fails with the `+2`
/// restored. SameBoy passes these on real DMG.
#[test]
fn eager_dmg_sprite0_passes() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "eager_dmg_sprite0",
            &format!("test-roms/{} not present", common::GBTR_DIR),
        );
        return;
    };
    for name in ["ppu_sprite0_scx2_b", "ppu_sprite0_scx6_b"] {
        let rel = format!("gbmicrotest/{name}.gb");
        let rom = std::fs::read(root.join(&rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        assert_eq!(run_case(&rel, &rom), Ok(()), "{rel}");
    }
}

/// Self-verifying coverage: claimed ∩ exempted = ∅ and claimed ∪ exempted
/// equals the on-disk ROM set, with the suite size and both exempt counts
/// pinned so a changed checkout or a typo in an exempt list fails loudly.
#[test]
fn gbmicrotest_inventory_covers_directory() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "gbmicrotest_inventory",
            &format!("test-roms/{} not present", common::GBTR_DIR),
        );
        return;
    };
    let (claimed, exempted) = inventory();
    for c in &claimed {
        assert!(!exempted.contains(c), "{c} both claimed and exempted");
    }
    let mut union: Vec<String> = claimed.iter().chain(&exempted).cloned().collect();
    union.sort();
    let on_disk = suite_roms(&root);
    assert_eq!(union, on_disk, "inventory does not cover gbmicrotest/");
    // Every exempt name must actually exist on disk (typo guard), and the
    // partition sizes are pinned to the v7.0 release contents: 513 ROMs =
    // 480 claimed pass/fail tests + 31 no-verdict testbenches + 2 stale
    // expectations.
    assert_eq!(
        exempted.len(),
        TESTBENCHES.len() + STALE_EXPECTATIONS.len(),
        "missing exempt ROM"
    );
    assert_eq!(TESTBENCHES.len(), 31, "testbench set changed");
    assert_eq!(STALE_EXPECTATIONS.len(), 2, "stale-expectation set changed");
    assert_eq!(on_disk.len(), 513, "gbmicrotest ROM count changed");
    assert_eq!(claimed.len(), 480);
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- $FF82 verdict interpretation (howto "Test Success/Failure") ---

    #[test]
    fn verdict_passes_on_01_only() {
        assert!(verdict(0x12, 0x12, 0x01).is_ok());
        // $FF80/$FF81 must not influence the verdict: tests exist that set
        // actual == expected on failure, and vice versa.
        assert!(verdict(0x00, 0xFF, 0x01).is_ok());
        assert!(verdict(0x12, 0x12, 0xFF).is_err());
    }

    #[test]
    fn verdict_failure_carries_actual_and_expected() {
        let err = verdict(0xAB, 0xCD, 0xFF).unwrap_err();
        assert!(err.contains("$FF80=0xab"), "{err}");
        assert!(err.contains("$FF81=0xcd"), "{err}");
    }

    #[test]
    fn verdict_rejects_non_verdict_bytes() {
        // $00 included: power-on HRAM, not a "not done yet" marker.
        for status in [0x00, 0x42] {
            let err = verdict(0x00, 0x00, status).unwrap_err();
            assert!(err.contains("no verdict"), "{err}");
            assert!(err.contains(&format!("$FF82={status:#04x}")), "{err}");
        }
    }

    // --- run length ---

    #[test]
    fn only_the_howto_long_runner_gets_the_deadline_run() {
        assert_eq!(LONG_RUNNERS, ["is_if_set_during_ime0.gb"]);
        assert_eq!(
            long_run("gbmicrotest/is_if_set_during_ime0.gb"),
            Some(DEADLINE_TCYCLES)
        );
        assert_eq!(long_run("gbmicrotest/ppu_sprite0_scx2_b.gb"), None);
        assert!(!is_exempt("gbmicrotest/is_if_set_during_ime0.gb"));
    }

    #[test]
    fn deadline_covers_documented_outlier_with_margin() {
        // is_if_set_during_ime0.gb needs ~380 ms emulated (howto); 0.6 s in
        // T-cycles must exceed that by a healthy margin.
        let outlier = (0.380 * f64::from(CLOCK_HZ)) as u64;
        assert!(DEADLINE_TCYCLES > outlier + outlier / 2);
    }
}
