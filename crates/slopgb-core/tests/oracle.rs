// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The rederivation oracle's differential check (`docs/rederivation/README.md`
//! "The oracle"): each case runs in process and through the oracle binary that
//! `SLOPGB_ORACLE` names (an `obs_trace` example build), and the two traces
//! (`oracle/trace.rs`) must agree line for line. On the first differing frame
//! both sides run again with that frame dumped, and the failure names the
//! first differing step or M-cycle. Exempt, each on purpose and each failing
//! once it stops differing: the mode-0 interrupt's rise on a line where the
//! window started (`window_rise`, each case's count of rise steps in
//! `window::RISE_EXEMPT`: 27 ROM cases and 36 `oracle_stat_fuzz` cases), and
//! on a line that fetched an object (`object_lead::OBJECT_RISE_EXEMPT`: the
//! 64 `oracle_stat_fuzz` cases and `oracle_fuzz` seed 1 on two models); the 46 `oracle_window` cases of
//! `WINDOW_DECISION_EXEMPT` and the 6 of `WINDOW_D6_EXEMPT`; the
//! `oracle_fuzz` seed-7 DMG-family case (`FUZZ_DECISION_EXEMPT`); the 35 STAT
//! fuzz instants of `STAT_FUZZ_WINDOW_EXEMPT` (15 on the DMG family, 20 on the
//! CGB family);
//! the loads right after an FF0F or FF41 write of two save-state tests
//! (`write_commit::WRITE_COMMIT_LOADS`: 102 loads that differ in the owed run-ahead dot alone); the
//! `oracle_oam_dma_fuzz` seed-11 CGB-family case (`oam_dma_exempt`);
//! the `oracle_oam_bug_fuzz` seeds 0-7 on CPU CGB E and AGB
//! (`small_items::oam_bug_exempt`); the `oracle_fuzz` seed-3 CGB-family
//! case (`vram_dma_exempt`); and the 11 double-speed LYC ROMs of
//! `oracle_stat_irq` on the CGB family (`lyc_cadence::LYC_CADENCE_EXEMPT`).
//! The trace also reports FF56 on CPU CGB E as the oracle reads it (`trace::io_read`, a deleted revision split).
//!
//! The comparisons are ignored by default:
//! `SLOPGB_ORACLE=<binary> cargo test -p slopgb-core --test oracle -- --ignored`.
//! A test's cases run in parallel ([`check_models`]) and report in case
//! order.

#[allow(dead_code)]
mod common;
#[path = "common/par.rs"]
mod par;
// dead_code: the save state a trace returns is the example's to write.
#[allow(dead_code)]
#[path = "oracle/trace.rs"]
mod trace;

#[path = "oracle/small_items.rs"]
mod small_items;

#[path = "oracle/sgb_hle.rs"]
mod sgb_hle;

#[path = "oracle/write_commit.rs"]
mod write_commit;

#[path = "oracle/window.rs"]
mod window;
use window::*;

#[path = "oracle/boot_handoff.rs"]
mod boot_handoff;
use boot_handoff::*;

#[path = "oracle/object_lead.rs"]
mod object_lead;
use object_lead::*;

#[path = "oracle/stat_fuzz.rs"]
mod stat_fuzz;
use stat_fuzz::*;

#[path = "oracle/oam_dma.rs"]
mod oam_dma;
use oam_dma::*;

#[path = "oracle/vram_dma.rs"]
mod vram_dma;
use vram_dma::*;

#[path = "oracle/dmg0_tile.rs"]
mod dmg0_tile;
use dmg0_tile::*;

#[path = "oracle/interrupts_halt_stop.rs"]
mod interrupts_halt_stop;

#[path = "oracle/lyc_cadence.rs"]
mod lyc_cadence;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use slopgb_core::{CYCLES_PER_FRAME, GameBoy};

/// The corpus: both acid tests and one gambatte ROM per ported subsystem,
/// relative to the game-boy-test-roms collection.
const CORPUS: [&str; 12] = [
    "cgb-acid2/cgb-acid2.gbc",
    "dmg-acid2/dmg-acid2.gb",
    "gambatte/oamdma/late_sp00x_1_dmg08_cgb04c_out0.gbc",
    "gambatte/dma/dma_hiram_read_cgb04c_out7.gbc",
    "gambatte/halt/ifandie_ei_halt_m2int_m0stat_1_dmg08_cgb04c_out0.gbc",
    "gambatte/window/late_disable_1_dmg08_out3_cgb04c_out0.gbc",
    "gambatte/sprites/10spritesPrLine_10xposA6_m0irq_1_dmg08_cgb04c_out0.gbc",
    "gambatte/sound/ch1_duty0_pattern_pos0_dmg08_cgb04c_outaudio0.gbc",
    "gambatte/tima/tc00_1stopstart_ff_tma_1_dmg08_cgb04c_outFF.gbc",
    "gambatte/speedchange/key1_set_dmg08_outFF_cgb04c_out7F.gbc",
    "gambatte/irq_precedence/hdma_vs_m0_scx2_halt_cgb04c_out1234.gbc",
    "gambatte/lcdirq_precedence/lcdirqprecedence_lycirq_ly44_lcdstat58_dmg08_cgb04c_out2.gbc",
];

/// Frames per corpus and fuzz case.
const FRAMES: u32 = 60;

/// Frames the loaded state must track the oracle for.
const FRAMES_AFTER_LOAD: u32 = 30;

#[test]
fn trace_pins_the_suites_power_on_ram() {
    assert_eq!(trace::RAM_SEED, common::PINNED_RAM_SEED);
}

#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_corpus() {
    let Some(root) = corpus_root() else { return };
    check_all(CORPUS.map(|rel| root.join(rel)).iter(), compare);
}

/// Frames per OAM DMA corpus case: every ROM there prints its verdict within
/// a few frames.
const OAM_DMA_FRAMES: u32 = 20;

/// The OAM DMA plan's corpus (docs/rederivation/oam-dma.md §Acceptance): every
/// gambatte `oamdma` ROM, the gambatte `dma/` ROMs that run an OAM DMA, and
/// mooneye's `oam_dma*`, on every model. `SLOPGB_ORACLE_FILTER=<substring>`
/// keeps the ROMs whose path contains it.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_oam_dma() {
    let Some(root) = corpus_root() else { return };
    let filter = std::env::var("SLOPGB_ORACLE_FILTER").unwrap_or_default();
    let list = |dir: &str, pick: fn(&str) -> bool| -> Vec<PathBuf> {
        std::fs::read_dir(root.join(dir))
            .map(|d| {
                d.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.file_name().is_some_and(|n| pick(&n.to_string_lossy())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut roms = list("gambatte/oamdma", |n| n.ends_with(".gbc"));
    roms.extend(list("gambatte/dma", |n| n.contains("oamdma")));
    roms.extend(list("mooneye-test-suite/acceptance", |n| {
        n.starts_with("oam_dma") && n.ends_with(".gb")
    }));
    roms.extend(list("mooneye-test-suite/acceptance/oam_dma", |n| {
        n.ends_with(".gb")
    }));
    roms.retain(|p| p.to_string_lossy().contains(&filter));
    roms.sort();
    assert!(!roms.is_empty(), "no ROM matched");
    check_all(roms.iter(), |rom, model| {
        compare_frames(rom, model, OAM_DMA_FRAMES)
    });
}

/// The OAM DMA corpus ROMs whose transfers meet a HALT, a speed switch, a
/// restart or a VRAM DMA: the oracle's states saved at instants across each
/// of their first two transfers load and trace on like the oracle.
/// `SLOPGB_ORACLE_FILTER` narrows them as for [`oracle_oam_dma`].
///
/// An instant right after a step whose FF0F or FF41 write owes the PPU a dot
/// ([`Step::owes_commit_dot`]) is compared by `write_commit::write_commit_load`:
/// the oracle's v36 state has no field for that dot, so the import may run a
/// dot ahead, as often as `write_commit::WRITE_COMMIT_LOADS` lists for the
/// case, and only so.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_oam_dma_save_state() {
    let Some(root) = corpus_root() else { return };
    let filter = std::env::var("SLOPGB_ORACLE_FILTER").unwrap_or_default();
    let roms: Vec<PathBuf> = [
        "gambatte/oamdma/oamdmasrc80_halt_m2irq_read8000_dmg08_cgb04c_out81.gbc",
        "gambatte/oamdma/oamdma_late_halt_stat_2_dmg08_cgb04c_out3.gbc",
        "gambatte/oamdma/oamdmasrcC0_speedchange_readC000_cgb04c_out11.gbc",
        "gambatte/oamdma/oamdma_src8000_srcchange0000_busyread0000_1_dmg08_cgb04c_out5.gbc",
        "gambatte/oamdma/oamdmasrcC000_hdmasrc0000_cgb04c_out0A940C0D.gbc",
        "gambatte/oamdma/oamdma_srcC000_busypushFEA1_dmg08_out65768700_cgb04c_out65768734.gbc",
        "gambatte/dma/hdma_transition_oamdma_2_cgb04c_out67.gbc",
    ]
    .iter()
    .map(|rel| root.join(rel))
    .filter(|p| p.to_string_lossy().contains(&filter))
    .collect();
    check_all(roms.iter(), |rom, model| {
        let steps = steps(rom, model)?;
        let writes = steps.iter().filter(|s| s.ff46).take(2);
        let mut differing = 0;
        for write in writes {
            for m in [0u64, 1, 2, 3, 40, 159, 160, 161, 162] {
                let at = write.end + 4 * m;
                let Some(saved) = steps.iter().find(|s| s.end >= at) else {
                    continue;
                };
                if saved.owes_commit_dot(rom, model) {
                    let load =
                        write_commit::write_commit_load(rom, model, at, OAM_DMA_FRAMES_AFTER_LOAD)?;
                    differing += usize::from(load);
                } else {
                    compare_after_load(rom, model, at, OAM_DMA_FRAMES_AFTER_LOAD)?;
                }
            }
        }
        write_commit::write_commit_exact(rom, model, differing)
    });
}

/// Frames per STAT corpus case: every ROM there prints its verdict within a
/// few frames.
const STAT_FRAMES: u32 = 20;

/// The STAT interrupt plan's corpus (docs/rederivation/stat-irq.md
/// §Acceptance): the gambatte families that time IF bit 1, the window lines'
/// mode-0 interrupt rows, mooneye `acceptance/ppu`, wilbertpol
/// `acceptance/gpu` and the gbmicrotest interrupt, STAT and LYC files, on
/// every model. `SLOPGB_ORACLE_FILTER=<substring>` keeps the ROMs whose path
/// contains it.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_stat_irq() {
    let Some(root) = corpus_root() else { return };
    let filter = std::env::var("SLOPGB_ORACLE_FILTER").unwrap_or_default();
    let mut roms = Vec::new();
    for dir in [
        "miscmstatirq",
        "lycEnable",
        "m1",
        "m0enable",
        "m2enable",
        "ly0",
        "m2int_m0irq",
        "lcdirq_precedence",
        "lyc153int_m2irq",
        "lycm2int",
        "m0int_m0irq",
        "m0int_m0stat",
        "m0int_m3stat",
        "lycint_ly",
        "lycint_lycflag",
        "lycint_lycirq",
        "lycint_m0stat",
        "lyc0int_m0irq",
        "enable_display",
        "lcd_offset",
        "m2int_m0stat",
        "m2int_m2irq",
        "m2int_m2stat",
        "m2int_m3stat",
    ] {
        roms.extend(list_dir(&root, &format!("gambatte/{dir}"), |n| {
            n.ends_with(".gbc")
        }));
    }
    roms.extend(list_dir(&root, "gambatte/window", |n| {
        n.starts_with("m2int_wx") && n.ends_with(".gbc")
    }));
    roms.extend(list_dir(&root, "mooneye-test-suite/acceptance/ppu", |n| {
        n.ends_with(".gb")
    }));
    roms.extend(list_dir(
        &root,
        "mooneye-test-suite-wilbertpol/acceptance/gpu",
        |n| n.ends_with(".gb"),
    ));
    roms.extend(list_dir(&root, "gbmicrotest", |n| {
        n.ends_with(".gb")
            && [
                "int", "stat", "lyc", "lcdon", "line_144", "hblank", "vblank",
            ]
            .iter()
            .any(|k| n.contains(k))
    }));
    roms.retain(|p| p.to_string_lossy().contains(&filter));
    roms.sort();
    assert!(!roms.is_empty(), "no ROM matched");
    check_all(roms.iter(), |rom, model| {
        if lyc_cadence::exempt(rom, model) {
            exempt_case(rom, model, STAT_FRAMES, lyc_cadence::signature)
        } else {
            compare_frames(rom, model, STAT_FRAMES)
        }
    });
}

/// The files of `root/dir` whose name `pick` keeps.
fn list_dir(root: &Path, dir: &str, pick: fn(&str) -> bool) -> Vec<PathBuf> {
    std::fs::read_dir(root.join(dir))
        .map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.file_name().is_some_and(|n| pick(&n.to_string_lossy())))
                .collect()
        })
        .unwrap_or_default()
}

/// Frames a loaded STAT state must track the oracle for.
const STAT_FRAMES_AFTER_LOAD: u32 = 4;

/// The STAT interrupt plan's save-state check: the oracle's states saved at
/// instants after the first FF41 / FF45 writes of rows that time them load
/// and trace on like the oracle. An instant right after a write the
/// interconnect commits with a one-dot lead is compared as in
/// [`oracle_oam_dma_save_state`] ([`Step::owes_commit_dot`]: every FF0F write,
/// and FF41 on a CGB in single speed). A double-speed CGB FF41 write is still on its way at the
/// step boundary after it, so those rows carry the engine's pending write
/// across the save. A load [`lyc_cadence::departs`] lists must depart from
/// the oracle as that exemption allows, and every other load must match.
/// `SLOPGB_ORACLE_FILTER` narrows the ROMs.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_stat_irq_save_state() {
    let Some(root) = corpus_root() else { return };
    let filter = std::env::var("SLOPGB_ORACLE_FILTER").unwrap_or_default();
    let roms: Vec<PathBuf> = [
        "lycEnable/ff45_enable_weirdpoint_ds_1_cgb04c_out3.gbc",
        "lycEnable/lcdoff_lycirqen_1_dmg08_cgb04c_outE2.gbc",
        "lycEnable/lyc153_late_ff45_enable_3_dmg08_outE0_cgb04c_outE2.gbc",
        "m0enable/disable_ds_1_cgb04c_out1.gbc",
        "m0enable/late_enable_ds_1_cgb04c_out3.gbc",
        "m1/ly143_late_m2enable_ds_1_cgb04c_out3.gbc",
        "m1/m1irq_late_enable_1_dmg08_cgb04c_out2.gbc",
        "m2enable/disable_ly0_1_dmg08_out2_cgb04c_out0.gbc",
        "m2enable/late_enable_1_dmg08_cgb04c_out2.gbc",
        "miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2_cgb04c_outE2.gbc",
    ]
    .iter()
    .map(|rel| root.join("gambatte").join(rel))
    .filter(|p| p.to_string_lossy().contains(&filter))
    .collect();
    check_all(roms.iter(), |rom, model| {
        let steps = steps(rom, model)?;
        let mut differing = 0;
        for (w, write) in steps.iter().filter(|s| s.stat).take(4).enumerate() {
            for m in [0u64, 1, 2, 3, 57, 114] {
                let at = write.end + 4 * m;
                let Some(saved) = steps.iter().find(|s| s.end >= at) else {
                    continue;
                };
                if saved.owes_commit_dot(rom, model) {
                    let load =
                        write_commit::write_commit_load(rom, model, at, STAT_FRAMES_AFTER_LOAD)?;
                    differing += usize::from(load);
                    continue;
                }
                if lyc_cadence::departs(rom, model, w, m) {
                    lyc_cadence::after_load(rom, model, at, STAT_FRAMES_AFTER_LOAD)?;
                } else {
                    compare_after_load(rom, model, at, STAT_FRAMES_AFTER_LOAD)?;
                }
            }
        }
        write_commit::write_commit_exact(rom, model, differing)
    });
}

/// The line's level in a loaded state at a line start: `m0int_m0irq_{1,2}`
/// enable HBlank alone in mode 2 and run NOPs through the next line's first
/// dots, where the mode-0 source still holds the line. Saved on every
/// M-cycle from 98 to 106 after the FF41 write (LY changes at 101-102).
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_stat_irq_save_state_line_start() {
    let Some(root) = corpus_root() else { return };
    let roms: Vec<PathBuf> = ["1_dmg08_cgb04c_out0", "2_dmg08_cgb04c_out2"]
        .iter()
        .map(|n| root.join(format!("gambatte/m0int_m0irq/m0int_m0irq_{n}.gbc")))
        .collect();
    check_all(roms.iter(), |rom, model| {
        let steps = steps(rom, model)?;
        let write = steps.iter().find(|s| s.stat).ok_or("no FF41 write")?;
        for m in 98..=106 {
            compare_after_load(rom, model, write.end + 4 * m, STAT_FRAMES_AFTER_LOAD)?;
        }
        Ok(())
    });
}

/// STAT fuzz programs per run (`SLOPGB_STAT_FUZZ=<n>` overrides); the odd
/// seeds switch a CGB to double speed first.
const STAT_FUZZ_PROGRAMS: u64 = 8;

/// Frames per STAT fuzz program.
const STAT_FUZZ_FRAMES: u32 = 60;

/// The STAT interrupt plan's fuzzer (docs/rederivation/stat-irq.md
/// §Acceptance): [`stat_fuzz_rom`] programs on every model, against the
/// oracle, each resynced at every window-line rise the CPU saw
/// ([`compare_frames`]). `SLOPGB_STAT_FUZZ_FIRST=<seed>` starts the seeds
/// there; `SLOPGB_STAT_FUZZ_FROM=<T-cycle>` starts each case from the
/// oracle's state there (a resync instant a run printed, to go on from it).
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_stat_fuzz() {
    let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse().ok());
    let n = env("SLOPGB_STAT_FUZZ").unwrap_or(STAT_FUZZ_PROGRAMS);
    let first = env("SLOPGB_STAT_FUZZ_FIRST").unwrap_or(0);
    let from = env("SLOPGB_STAT_FUZZ_FROM");
    let dir = std::env::temp_dir().join(format!("slopgb-stat-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    let roms: Vec<PathBuf> = (first..first + n)
        .map(|seed| {
            let path = dir.join(format!("stat_seed{seed}.gbc"));
            std::fs::write(&path, stat_fuzz_rom(seed)).expect("write a fuzz ROM");
            path
        })
        .collect();
    check_all(roms.iter(), |rom, model| {
        compare_frames_from(rom, model, STAT_FUZZ_FRAMES, from)
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program that puts random objects in OAM, switches a CGB to double speed
/// on odd seeds, enables the VBlank and STAT interrupts (their vectors return
/// at once), and then writes random values to LCDC, STAT, SCX, LYC, WY, WX
/// and IF at random M-cycle offsets (as [`fuzz_rom`]), STAT and LYC most
/// often.
fn stat_fuzz_rom(seed: u64) -> Vec<u8> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x57A7_57A7);
    let mut p = vec![0xF3, 0x31, 0xFE, 0xFF]; // di ; ld sp,$FFFE
    if seed % 2 == 1 {
        // cp $11 ; jr nz,+5 ; ld a,1 ; ldh ($4D),a ; stop: CGB models only.
        p.extend([0xFE, 0x11, 0x20, 0x05, 0x3E, 0x01, 0xE0, 0x4D, 0x10, 0x00]);
    }
    p.extend([0xAF, 0xE0, 0x40, 0x21, 0x00, 0xFE]); // LCD off ; ld hl,$FE00
    for i in 0..160 {
        let v = match i % 4 {
            0 => rng_below(&mut rng, 168) as u8,
            1 => rng_below(&mut rng, 176) as u8,
            _ => rng_below(&mut rng, 256) as u8,
        };
        p.extend([0x3E, v, 0x22]); // ld a,v ; ld (hl+),a
    }
    let scx = rng_below(&mut rng, 256) as u8;
    p.extend([0x3E, scx, 0xE0, 0x43, 0x3E, 0x93, 0xE0, 0x40]); // SCX ; LCD on
    // IE = VBlank | STAT, then ei: every rise dispatches, so each one shows
    // in the CPU trace rather than behind a flag already set.
    p.extend([0x3E, 0x03, 0xE0, 0xFF, 0xFB]);
    let regs = [0x40, 0x41, 0x41, 0x41, 0x45, 0x45, 0x43, 0x4A, 0x4B, 0x0F];
    for _ in 0..300 {
        let delay = rng_below(&mut rng, 256) as u8;
        p.extend([0x06, delay, 0x05, 0x20, 0xFD]);
        p.extend(std::iter::repeat_n(0x00, rng_below(&mut rng, 4) as usize));
        let reg = regs[rng_below(&mut rng, regs.len() as u64) as usize];
        let mut value = rng_below(&mut rng, 256) as u8;
        if reg == 0x40 && rng_below(&mut rng, 4) != 0 {
            value |= 0x80; // mostly keep the LCD on
        }
        p.extend([0x3E, value, 0xE0, reg]);
    }
    p.extend([0x18, 0xFE]); // jr -2
    let mut rom = vec![0; 0x8000];
    for v in [0x40, 0x48, 0x50, 0x58, 0x60] {
        rom[v] = 0xD9; // reti
    }
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // nop ; jp $0150
    rom[0x143] = 0x80; // CGB features on the CGB models
    rom[0x150..0x150 + p.len()].copy_from_slice(&p);
    rom
}

/// Frames a loaded OAM DMA state must track the oracle for.
const OAM_DMA_FRAMES_AFTER_LOAD: u32 = 4;

/// Frames per window corpus case: every gambatte `window` ROM prints its
/// verdict and every mealybug ROM reaches its breakpoint within them.
const WINDOW_FRAMES: u32 = 24;

/// The DMG-family models of [`trace::MODELS`].
const DMG_FAMILY: &[&str] = &["dmg0", "dmg", "mgb", "sgb", "sgb2"];
/// The CGB-family models of [`trace::MODELS`].
const CGB_FAMILY: &[&str] = &["cgb", "cgbe", "agb"];

/// The window plan's corpus (docs/rederivation/ppu-window.md §Acceptance):
/// every gambatte `window` ROM, the mealybug window ROMs, the acid tests and
/// age `stat-mode-window`, on every model, but for
/// [`WINDOW_DECISION_EXEMPT`]. `SLOPGB_ORACLE_FILTER=<substring>` keeps the
/// ROMs whose path contains it.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_window() {
    let Some(root) = corpus_root() else { return };
    let filter = std::env::var("SLOPGB_ORACLE_FILTER").unwrap_or_default();
    let mut roms = Vec::new();
    let mut walk = vec![root.join("gambatte/window")];
    while let Some(dir) = walk.pop() {
        for p in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = p.path();
            if p.is_dir() {
                walk.push(p);
            } else if p.extension().is_some_and(|e| e == "gbc" || e == "gb") {
                roms.push(p);
            }
        }
    }
    let mealybug = root.join("mealybug-tearoom-tests/ppu");
    for p in std::fs::read_dir(&mealybug).into_iter().flatten().flatten() {
        let p = p.path();
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
        if name
            .as_deref()
            .is_some_and(|n| n.ends_with(".gb") && (n.contains("win") || n.contains("_wx_")))
        {
            roms.push(p);
        }
    }
    for rel in [
        "cgb-acid2/cgb-acid2.gbc",
        "dmg-acid2/dmg-acid2.gb",
        "cgb-acid-hell/cgb-acid-hell.gbc",
        "age-test-roms/stat-mode-window/stat-mode-window-dmgC.gb",
        "age-test-roms/stat-mode-window/stat-mode-window-cgbBCE.gb",
        "age-test-roms/stat-mode-window/stat-mode-window-ds-cgbBCE.gb",
        "age-test-roms/stat-mode-window/stat-mode-window-ncmBCE.gb",
    ] {
        roms.push(root.join(rel));
    }
    roms.retain(|p| p.exists() && p.to_string_lossy().contains(&filter));
    roms.sort();
    assert!(!roms.is_empty(), "no ROM matched");
    check_all(roms.iter(), |rom, model| {
        if window_d6_exempt(rom, model) {
            return exempt_case(rom, model, WINDOW_FRAMES, ours_mode3);
        }
        match window_decision_exempt(rom, model) {
            Some(shape) => exempt_case(rom, model, WINDOW_FRAMES, shape),
            None => compare_frames(rom, model, WINDOW_FRAMES),
        }
    });
}

/// One CPU step of a local run: its closing T-cycle, whether it wrote FF46,
/// whether it wrote FF0F or FF41, and whether FF41 or FF45.
struct Step {
    end: u64,
    ff46: bool,
    if_stat_write: bool,
    stat: bool,
}

impl Step {
    /// Whether this step's write leaves a commit owed one PPU dot at its end
    /// (`Interconnect::irq_write_commit_lead`): FF0F on any model, FF41 on a
    /// CGB in single speed (a DMG FF41 write owes none; in double speed the
    /// engine's pending write is in the state instead).
    fn owes_commit_dot(&self, rom: &Path, model: &str) -> bool {
        let ds = rom.to_string_lossy().contains("_ds_");
        let cgb = !matches!(model, "dmg0" | "dmg" | "mgb" | "sgb" | "sgb2");
        let ff41_borrow = self.if_stat_write && cgb && !ds;
        let ff0f = self.if_stat_write && !self.stat;
        ff41_borrow || ff0f
    }
}

/// Every step of the first [`OAM_DMA_FRAMES`] frames of `rom` on `model`.
fn steps(rom: &Path, model: &str) -> Result<Vec<Step>, String> {
    // The machine the comparisons start from ([`local_machine`]), so the
    // instants are the oracle's where the hand-off moved.
    let mut gb = local_machine(rom, model, None)?;
    gb.set_mcycle_trace(Some(Vec::new()));
    let end = u64::from(OAM_DMA_FRAMES) * u64::from(CYCLES_PER_FRAME);
    let mut steps = Vec::new();
    while gb.cycles() < end {
        gb.step();
        let writes: Vec<u16> = gb
            .take_mcycle_trace()
            .chunks(4)
            .filter(|a| a[0] == 2)
            .map(|a| u16::from_le_bytes([a[1], a[2]]))
            .collect();
        steps.push(Step {
            end: gb.cycles(),
            ff46: writes.contains(&0xFF46),
            if_stat_write: writes.iter().any(|a| matches!(a, 0xFF0F | 0xFF41)),
            stat: writes.iter().any(|a| matches!(a, 0xFF41 | 0xFF45)),
        });
    }
    Ok(steps)
}

#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_fuzz() {
    let dir = std::env::temp_dir().join(format!("slopgb-oracle-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    let io: Vec<u8> = (0x00..=0x7F).chain([0xFF]).collect();
    let roms: Vec<PathBuf> = (0..8)
        .map(|seed| {
            let path = dir.join(format!("io_seed{seed}.gbc"));
            std::fs::write(&path, fuzz_rom(seed, &[], &io, 200)).expect("write a fuzz ROM");
            path
        })
        .collect();
    check_all(roms.iter(), |rom, model| {
        if vram_dma_exempt(rom, model) {
            exempt_case(rom, model, FRAMES, vram_dma_signature)
        } else if fuzz_decision_exempt(rom, model) {
            exempt_case(rom, model, FRAMES, d4_signature)
        } else {
            compare(rom, model)
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The APU's register fuzz (`docs/rederivation/apu.md` §Acceptance): seeded
/// programs of 300 writes to FF10-FF26 and DIV on the four APU revisions,
/// `SLOPGB_APU_FUZZ_SEEDS` seeds (default 100), run in parallel. A failing
/// program is kept as `apu_seed<n>.gbc` under the temp dir's
/// `slopgb-apu-fuzz` for a trace by hand.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_apu_fuzz() {
    apu_fuzz("apu", &[], 24);
}

/// [`oracle_apu_fuzz`]'s programs run after a switch to double speed
/// (`ld a,1 ; ldh (KEY1),a ; stop` first; the DMG ignores it), kept as
/// `ds_seed<n>.gbc`.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_apu_fuzz_double_speed() {
    apu_fuzz("ds", &[0x3E, 0x01, 0xE0, 0x4D, 0x10, 0x00], 30);
}

/// Run the APU fuzz programs, `prefix` first, as `<name>_seed<n>.gbc` for
/// `frames` frames on each APU revision.
fn apu_fuzz(name: &str, prefix: &[u8], frames: u32) {
    const MODELS: [&str; 4] = ["dmg", "cgb", "cgbe", "agb"];
    let seeds: u64 = std::env::var("SLOPGB_APU_FUZZ_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(100);
    let dir = std::env::temp_dir().join("slopgb-apu-fuzz");
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    let regs: Vec<u8> = (0x10..=0x26)
        .filter(|r| ![0x15, 0x1F].contains(r))
        .chain([0x04])
        .collect();
    let roms: Vec<PathBuf> = (0..seeds)
        .map(|seed| {
            let path = dir.join(format!("{name}_seed{seed}.gbc"));
            let rom = fuzz_rom(0xA9_0000 + seed, prefix, &regs, 300);
            std::fs::write(&path, rom).expect("write a fuzz ROM");
            path
        })
        .collect();
    check_models(roms.iter(), &MODELS, |rom, model| {
        compare_frames(rom, model, frames)
    });
}

#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_save_state() {
    let Some(root) = corpus_root() else { return };
    let mut rng = Rng(0x5EED_0001);
    let roms = CORPUS.map(|rel| root.join(rel));
    let mut draw = || 1 + rng_below(&mut rng, 20 * u64::from(CYCLES_PER_FRAME));
    // One instant per case, drawn in case order (ROM-major, as `check_all`).
    let at: HashMap<(&Path, &str), u64> = roms
        .iter()
        .flat_map(|rom| trace::MODELS.map(|(m, _)| (rom.as_path(), m)))
        .map(|case| (case, draw()))
        .collect();
    check_all(roms.iter(), |rom, model| {
        compare_after_load(rom, model, at[&(rom, model)], FRAMES_AFTER_LOAD)
    });
}

/// Sound ROMs for the APU state check: blargg's two suites drive every
/// channel through its registers, the same-suite rows hold notes mid-period.
const SOUND: [&str; 6] = [
    "blargg/dmg_sound/dmg_sound.gb",
    "blargg/cgb_sound/cgb_sound.gb",
    "same-suite/apu/channel_1/channel_1_duty.gb",
    "same-suite/apu/channel_2/channel_2_freq_change.gb",
    "same-suite/apu/channel_4/channel_4_lfsr15.gb",
    "gambatte/sound/ch1_duty0_pattern_pos0_dmg08_cgb04c_outaudio0.gbc",
];

/// States the oracle saves at seeded instants of the sound ROMs load here
/// and run on like the oracle's: the channel block converts from the
/// oracle's layout (`docs/rederivation/apu.md` §Save states).
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_apu_state_runs_on() {
    let Some(root) = corpus_root() else { return };
    let mut rng = Rng(0x5EED_0A9C);
    let mut failed = Vec::new();
    for _ in 0..200 {
        let rom = root.join(SOUND[rng_below(&mut rng, SOUND.len() as u64) as usize]);
        let (model, _) = trace::MODELS[rng_below(&mut rng, trace::MODELS.len() as u64) as usize];
        let at = 1 + rng_below(&mut rng, 40 * u64::from(CYCLES_PER_FRAME));
        if let Err(e) = compare_after_load(&rom, model, at, FRAMES_AFTER_LOAD) {
            failed.push(format!("{} [{model}]: {e}", rom.display()));
        }
    }
    assert!(
        failed.is_empty(),
        "{} state(s) run on differently:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

fn corpus_root() -> Option<PathBuf> {
    let root = common::gbtr_root();
    if root.is_none() {
        common::skip_or_fail_gbtr("oracle", "the game-boy-test-roms collection is missing");
    }
    root
}

/// Run `check` on every ROM × model and fail listing every case that failed.
fn check_all<'a>(
    roms: impl Iterator<Item = &'a PathBuf>,
    check: impl Fn(&Path, &str) -> Result<(), String> + Sync,
) {
    check_models(roms, &trace::MODELS.map(|(m, _)| m), check);
}

/// [`check_all`] on the named models only. The cases run on
/// `SLOPGB_ORACLE_JOBS` threads (default: every hardware thread) under the
/// gbtr's machine-wide lock (`common/par.rs`), and the failures are listed
/// ROM-major. `SLOPGB_ORACLE_MODEL=<name>` keeps one model.
fn check_models<'a>(
    roms: impl Iterator<Item = &'a PathBuf>,
    models: &[&str],
    check: impl Fn(&Path, &str) -> Result<(), String> + Sync,
) {
    let only = std::env::var("SLOPGB_ORACLE_MODEL").ok();
    let cases: Vec<(&PathBuf, &str)> = roms
        .flat_map(|rom| models.iter().map(move |&model| (rom, model)))
        .filter(|(_, m)| only.as_deref().is_none_or(|o| o == *m))
        .collect();
    let failed: Vec<String> = par::par_map(jobs(), &cases, |&(rom, model)| {
        check(rom, model)
            .err()
            .map(|e| format!("{} [{model}]: {e}", rom.display()))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(
        failed.is_empty(),
        "{} case(s) differ from the oracle:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// `SLOPGB_ORACLE_JOBS=<n>`: the threads a test's cases run on.
fn jobs() -> Option<usize> {
    std::env::var("SLOPGB_ORACLE_JOBS")
        .ok()
        .and_then(|v| v.parse().ok())
}

/// Trace `rom` through the oracle binary; where the hand-off moved
/// ([`hand_off_moved`]) and `extra` saves nothing, from the oracle's state
/// after its first step ([`oracle_after_hand_off`]).
fn oracle_trace(
    rom: &Path,
    model: &str,
    frames: u32,
    extra: &[&str],
) -> Result<Vec<String>, String> {
    if !extra.contains(&"--save-at") && hand_off_moved(rom, model)? {
        return oracle_after_hand_off(rom, model, frames, extra);
    }
    oracle_run(rom, model, frames, extra)
}

/// Run the oracle binary on `rom` as asked.
fn oracle_run(rom: &Path, model: &str, frames: u32, extra: &[&str]) -> Result<Vec<String>, String> {
    let bin = std::env::var_os("SLOPGB_ORACLE")
        .expect("set SLOPGB_ORACLE to the oracle's obs_trace binary (docs/rederivation/README.md)");
    let out = Command::new(&bin)
        .arg(rom)
        .arg(model)
        .arg(frames.to_string())
        .args(extra)
        .output()
        .map_err(|e| format!("{}: {e}", PathBuf::from(&bin).display()))?;
    if !out.status.success() {
        return Err(format!(
            "oracle failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_owned)
        .collect())
}

/// Trace `rom` in process, after loading `state` if given.
fn local_trace(
    rom: &Path,
    model: &str,
    run: trace::Run,
    state: Option<&[u8]>,
) -> Result<trace::Trace, String> {
    Ok(trace::trace(&mut local_machine(rom, model, state)?, run))
}

/// A machine for `rom` on `model`, with `state` loaded if given; without
/// one, where the hand-off moved, at the oracle's state after its first step
/// ([`after_hand_off`]), as [`oracle_trace`] runs the oracle.
fn local_machine(rom: &Path, model: &str, state: Option<&[u8]>) -> Result<GameBoy, String> {
    let bytes = std::fs::read(rom).map_err(|e| e.to_string())?;
    let mut gb = trace::machine(bytes, trace::model(model).expect("a model name"))?;
    if model == "dmg0" {
        if gb.vram()[0x190..0x1A0] != [0; 16] {
            return Err("the DMG0 boot no longer leaves tile $19 clear: \
                 drop ORACLE_DMG0_TILE_19"
                .to_owned());
        }
        for (addr, b) in (0x8190..).zip(ORACLE_DMG0_TILE_19) {
            gb.debug_write_banked(0, addr, b);
        }
    }
    match state {
        Some(state) => gb
            .load_state(state)
            .map_err(|e| format!("loading the oracle's state: {e:?}"))?,
        None if hand_off_moved(rom, model)? => return after_hand_off(rom, model, gb),
        None => {}
    }
    Ok(gb)
}

/// The two traces agree; on a difference, dump the first differing frame on
/// both sides and report its first differing line.
fn compare(rom: &Path, model: &str) -> Result<(), String> {
    compare_frames(rom, model, FRAMES)
}

/// [`compare`] over `frames` frames, with the mode-0 rise on a window line
/// and on an object line exempt ([`window_rise`], [`rise_kinds`]). A frame whose only differences are exempt
/// records is passed over. Where the CPU takes another path after one (a
/// dispatch, a HALT wake or an FF0F read saw the earlier rise), the oracle's
/// state saved just after that rise ([`resume_after`]) is loaded here and
/// the comparison goes on against the oracle continuing from the same
/// instant, again at each later such rise, to the case's last frame.
fn compare_frames(rom: &Path, model: &str, frames: u32) -> Result<(), String> {
    compare_frames_from(rom, model, frames, None)
}

/// [`compare_frames`], from the oracle's state saved at T-cycle `from` if
/// given, to the end of the case's frame `frames - 1`.
fn compare_frames_from(
    rom: &Path,
    model: &str,
    frames: u32,
    from: Option<u64>,
) -> Result<(), String> {
    let mut done = 0;
    if let Some(t) = from {
        done = oracle_from(rom, model, t, 1)?.before - 1;
        if done >= frames {
            return Ok(());
        }
    }
    let (mut at, mut resyncs, start) = (from, 0, done);
    let (mut dumps, mut hits, mut rises) = (Dumps::default(), Vec::new(), Vec::new());
    while let Some((frame, resume)) = compare_stretch(
        rom,
        model,
        at,
        frames - done,
        (&mut dumps, &mut hits, &mut rises),
    )? {
        if resyncs == 0 {
            eprintln!(
                "{} [{model}]: without a resync compared to frame {} of {frames}",
                rom.display(),
                done + frame
            );
        }
        (at, done, resyncs) = (Some(resume), done + frame, resyncs + 1);
    }
    if let Some(t) =
        window_decision_instants(rom, model).find(|t| *t >= from.unwrap_or(0) && !hits.contains(t))
    {
        return Err(format!(
            "STAT_FUZZ_WINDOW_EXEMPT lists the step ending at {t}, \
             which no longer differs: drop it"
        ));
    }
    if from.is_none() {
        let (mut objects, mut windows) = (Vec::new(), Vec::new());
        for &(t, object) in &rises {
            if object { &mut objects } else { &mut windows }.push(t);
        }
        rise_exempt_exact(rom, model, &mut windows)?;
        object_rise_exempt_exact(rom, model, &mut objects)?;
    }
    if resyncs > 0 {
        eprintln!(
            "{} [{model}]: frames {start} to {} compared, {resyncs} resyncs",
            rom.display(),
            frames - 1
        );
    }
    Ok(())
}

fn run_of(frames: u32, dump: Option<u32>) -> trace::Run {
    trace::Run {
        frames,
        dump,
        save_at: None,
        sgb: false,
    }
}

/// One stretch of [`compare_frames`]: `frames` frames from power-on (`at`
/// `None`), or from the oracle's state saved at T-cycle `at`, loaded here.
/// `Some((frame, resume))` when the CPU took another path after an exempt
/// rise in the stretch's frame `frame`: the next stretch starts at `resume`.
/// A stretch from a saved state looks at its first frame alone first: where
/// exempt rises are dense the next one is there, and the oracle's run is then
/// one frame past the save instead of the case's remaining frames.
fn compare_stretch(
    rom: &Path,
    model: &str,
    at: Option<u64>,
    frames: u32,
    (dumps, hits, rises): (&mut Dumps, &mut Vec<u64>, &mut Vec<(u64, bool)>),
) -> Result<Option<(u32, u64)>, String> {
    if at.is_some() && frames > 1 {
        let ahead = compare_stretch(rom, model, at, 1, (dumps, hits, rises))?;
        if ahead.is_some() {
            return Ok(ahead);
        }
    }
    let saved = at.map(|t| oracle_from(rom, model, t, frames)).transpose()?;
    let state = saved.as_ref().map(|s| &s.state[..]);
    let theirs = match &saved {
        None => oracle_trace(rom, model, frames, &[])?,
        Some(s) => s.lines.clone(),
    };
    // A one-frame stretch dumps that frame on its one run.
    let dump_first = (frames == 1).then_some(0);
    let (first_run, first_windows) = local_windows(rom, model, run_of(frames, dump_first), state)?;
    let ours: Vec<String> = first_run
        .iter()
        .filter(|l| !l.starts_with("S ") && !l.starts_with("M "))
        .cloned()
        .collect();
    let loaded = at.map_or(String::new(), |t| format!("from the state at {t}: "));
    let mut from = 0;
    while let Some(i) = first_diff(&ours[from..], &theirs[from..]).map(|i| i + from) {
        let first = describe(&ours, &theirs, i);
        if i == 0 {
            return Err(first);
        }
        let frame = ours[..i].iter().filter(|l| l.starts_with("F ")).count() as u32;
        let (ours, windows) = if dump_first == Some(frame) {
            (first_run.clone(), first_windows.clone())
        } else {
            local_windows(rom, model, run_of(frame + 1, Some(frame)), state)?
        };
        let theirs = match &saved {
            None => {
                let run = dumps.natural(rom, model, frame)?;
                let f_lines = run.iter().enumerate().filter(|(_, l)| l.starts_with("F "));
                let last = f_lines.map(|(i, _)| i).nth(frame as usize);
                run[..=last.unwrap_or(run.len() - 1)].to_vec()
            }
            Some(s) => s.dump(rom, model, frame, dumps)?,
        };
        let (rise, lines) = window_rise(&ours, &theirs);
        let kinds = rise_kinds(model, &windows, &lines).filter(|_| rise != Rise::Other);
        let Some(kinds) = kinds else {
            // The dumped frame alone: an earlier frame of the stretch may
            // differ in an exempt rise, and a saved stretch's dump has no
            // earlier frame lines.
            let dumped = |v: &[String]| -> Vec<String> {
                let s = v
                    .iter()
                    .position(|l| l.starts_with("S "))
                    .unwrap_or(v.len());
                v[..1].iter().chain(&v[s..]).cloned().collect()
            };
            let (ours, theirs) = (dumped(&ours), dumped(&theirs));
            let j = first_diff(&ours, &theirs);
            if let Some((step, resume)) =
                j.and_then(|j| window_decision(rom, model, (&ours, &theirs), j, &windows))
            {
                eprintln!(
                    "{} [{model}]: {loaded}frame {frame}: window decision exempt \
                     at the step ending {step}",
                    rom.display()
                );
                hits.push(step);
                return Ok(Some((frame, resume)));
            }
            return Err(match j {
                Some(j) => format!(
                    "{loaded}frame {frame}: {} (the oracle's step ends at {})",
                    describe(&ours, &theirs, j),
                    step_at(&theirs, j).map_or(0, step_cycles)
                ),
                None => format!("{loaded}frame {frame}: {first} (the dumped runs agree)"),
            });
        };
        let how = if rise == Rise::Diverged {
            "the CPU saw it"
        } else {
            "nothing else differs"
        };
        let steps = |object: bool| {
            let at: Vec<u64> = kinds
                .iter()
                .filter(|k| k.1 == object)
                .map(|k| k.0)
                .collect();
            at.iter().map(u64::to_string).collect::<Vec<_>>().join(",")
        };
        eprintln!(
            "{} [{model}]: {loaded}frame {frame}: mode-0 rise exempt ({how}), \
             window line [{}], object line [{}]",
            rom.display(),
            steps(false),
            steps(true)
        );
        rises.extend(kinds);
        if rise == Rise::Diverged {
            return Ok(Some((frame, resume_after(&theirs, lines[0].0))));
        }
        from = i + 1;
    }
    Ok(None)
}

/// Where the two traces of `run` first differ: the frame (counting `F`
/// lines from 0) and, from both sides re-run with that frame dumped, its
/// first differing line. `None` when they agree.
fn first_difference(
    rom: &Path,
    model: &str,
    run: trace::Run,
) -> Result<Option<(u32, String)>, String> {
    let sgb: &[&str] = if run.sgb { &["--sgb"] } else { &[] };
    let ours = local_trace(rom, model, run, None)?.lines;
    let theirs = oracle_trace(rom, model, run.frames, sgb)?;
    let Some(i) = first_diff(&ours, &theirs) else {
        return Ok(None);
    };
    let first = describe(&ours, &theirs, i);
    if i == 0 {
        return Ok(Some((0, first)));
    }
    let frame = ours[..i].iter().filter(|l| l.starts_with("F ")).count() as u32;
    let dump = frame.to_string();
    let ours = local_trace(
        rom,
        model,
        trace::Run {
            dump: Some(frame),
            ..run
        },
        None,
    )?
    .lines;
    let theirs = oracle_trace(rom, model, run.frames, &[sgb, &["--dump", &dump]].concat())?;
    Ok(Some((
        frame,
        match first_diff(&ours, &theirs) {
            Some(j) => format!("frame {frame}: {}", describe(&ours, &theirs, j)),
            None => format!("frame {frame}: {first} (the dumped runs agree)"),
        },
    )))
}

/// Every line of `rom`'s first `frames` frames, with `frame` dumped, that
/// differs from the oracle's, as `(ours, oracle's)`. Fewer or more lines on
/// either side is an error.
fn dump_diffs(
    rom: &Path,
    model: &str,
    frames: u32,
    frame: u32,
) -> Result<Vec<(String, String)>, String> {
    let ours = local_trace(rom, model, run_of(frames, Some(frame)), None)?.lines;
    let theirs = oracle_trace(rom, model, frames, &["--dump", &frame.to_string()])?;
    if ours.len() != theirs.len() {
        return Err(format!(
            "{} lines against the oracle's {}",
            ours.len(),
            theirs.len()
        ));
    }
    Ok(ours
        .into_iter()
        .zip(theirs)
        .filter(|(a, b)| a != b)
        .collect())
}

/// The frame a [`compare_frames`] error names (`frame N: ...`).
fn error_frame(err: &str) -> Option<u32> {
    err.strip_prefix("frame ")?.split(':').next()?.parse().ok()
}

/// The oracle saves at T-cycle `at`; the state loaded here must then trace
/// like the oracle continuing from the same instant.
fn compare_after_load(rom: &Path, model: &str, at: u64, frames: u32) -> Result<(), String> {
    let saved = oracle_from(rom, model, at, frames)?;
    let after = saved.lines;
    let ours = local_trace(rom, model, run_of(frames, None), Some(&saved.state))?.lines;
    match first_diff(&ours, &after) {
        None => Ok(()),
        Some(i) => Err(format!(
            "save {} after loading at {at}: {}",
            saved.at,
            describe(&ours, &after, i)
        )),
    }
}

/// The oracle's run on from a state it saved.
struct Saved {
    /// The header, then the lines after the `save` line.
    lines: Vec<String>,
    state: Vec<u8>,
    /// The T-cycle it saved at.
    at: u64,
    /// The `F` lines before the save.
    before: u32,
}

/// The oracle saving its state at the first step boundary at or past T-cycle
/// `at`, and tracing `frames` frames on.
fn oracle_from(rom: &Path, model: &str, at: u64, frames: u32) -> Result<Saved, String> {
    // Numbered: cases in parallel can share a ROM name, a model and an instant.
    static STATES: AtomicUsize = AtomicUsize::new(0);
    let file = std::env::temp_dir().join(format!(
        "slopgb-oracle-{}-{}-{}-{model}-{at}.state",
        std::process::id(),
        STATES.fetch_add(1, Ordering::Relaxed),
        rom.file_stem().unwrap_or_default().to_string_lossy()
    ));
    let file_arg = file.to_string_lossy().into_owned();
    let at_arg = at.to_string();
    let theirs = oracle_trace(rom, model, frames, &["--save-at", &at_arg, &file_arg])?;
    let state = std::fs::read(&file).map_err(|e| format!("{file_arg}: {e}"));
    let _ = std::fs::remove_file(&file);
    let saved = theirs
        .iter()
        .position(|l| l.starts_with("save "))
        .ok_or("the oracle printed no save line")?;
    let mut lines = vec![theirs[0].clone()];
    lines.extend_from_slice(&theirs[saved + 1..]);
    Ok(Saved {
        lines,
        state: state?,
        at: theirs[saved][5..].parse().map_err(|_| "a bad save line")?,
        before: theirs[..saved]
            .iter()
            .filter(|l| l.starts_with("F "))
            .count() as u32,
    })
}

/// The T-cycle count an `F` line ends its frame on.
fn frame_cycles(f: &str) -> u64 {
    f.split(' ')
        .nth(2)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0)
}

impl Saved {
    /// Frame `frame` after the save, dumped as `--dump` prints it. The oracle
    /// takes no `--dump` with `--save-at`, and saving does not change its run,
    /// so the steps come from dumps of its run without a save: those ending
    /// inside the frame's T-cycles, out of each frame of that run the range
    /// overlaps (with the LCD on, the frame `before - 1 + frame` alone: a
    /// save cuts one frame in two and the rest keep their ends).
    fn dump(
        &self,
        rom: &Path,
        model: &str,
        frame: u32,
        dumps: &mut Dumps,
    ) -> Result<Vec<String>, String> {
        let f_lines: Vec<&String> = self.lines.iter().filter(|l| l.starts_with("F ")).collect();
        let end = frame_cycles(f_lines[frame as usize]);
        let start = frame
            .checked_sub(1)
            .map_or(self.at, |f| frame_cycles(f_lines[f as usize]));
        let guess = self.before - 1 + frame;
        let whole = frame_ends(dumps.natural(rom, model, guess)?);
        if whole.last().is_none_or(|&e| e < end) {
            return Err(format!("the oracle's frames end before T-cycle {end}"));
        }
        let mut out = vec![trace::header()];
        for (k, &e) in whole.iter().enumerate() {
            let s = k.checked_sub(1).map_or(0, |p| whole[p]);
            if e <= start || s >= end {
                continue;
            }
            let mut keep = false;
            for l in dumps.natural(rom, model, k as u32)? {
                if l.starts_with("S ") {
                    keep = (start + 1..=end).contains(&step_cycles(l));
                }
                if keep && (l.starts_with("S ") || l.starts_with("M ")) {
                    out.push(l.clone());
                }
            }
        }
        out.push(f_lines[frame as usize].clone());
        Ok(out)
    }
}

/// The T-cycle each `F` line of `lines` ends its frame on.
fn frame_ends(lines: &[String]) -> Vec<u64> {
    lines
        .iter()
        .filter(|l| l.starts_with("F "))
        .map(|l| frame_cycles(l))
        .collect()
}

/// The oracle's dumps of frames of its run from power-on, the last two kept:
/// a case's stretches move forward through them.
#[derive(Default)]
struct Dumps(Vec<(u32, Vec<String>)>);

impl Dumps {
    /// Frame `k` dumped, with the frames up to `k + 1` (their ends place a
    /// saved stretch's frame: [`Saved::dump`]).
    fn natural(&mut self, rom: &Path, model: &str, k: u32) -> Result<&[String], String> {
        let i = match self.0.iter().position(|(f, _)| *f == k) {
            Some(i) => i,
            None => {
                let run = oracle_trace(rom, model, k + 2, &["--dump", &k.to_string()])?;
                if self.0.len() == 2 {
                    self.0.remove(0);
                }
                self.0.push((k, run));
                self.0.len() - 1
            }
        };
        Ok(&self.0[i].1)
    }
}

fn first_diff(a: &[String], b: &[String]) -> Option<usize> {
    (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i))
}

/// Line `i` of both traces; for frame lines, only the fields that differ
/// (the per-line framebuffer hashes as the scanlines that differ).
fn describe(ours: &[String], theirs: &[String], i: usize) -> String {
    let (a, b) = (
        ours.get(i).map_or("<end>", String::as_str),
        theirs.get(i).map_or("<end>", String::as_str),
    );
    if !(a.starts_with("F ") && b.starts_with("F ")) {
        return format!("line {i}\n  ours:   {a}\n  oracle: {b}");
    }
    let mut fields = Vec::new();
    for (x, y) in a.split(' ').zip(b.split(' ')) {
        match (x.strip_prefix("lines="), y.strip_prefix("lines=")) {
            (Some(lx), Some(ly)) => {
                let rows: Vec<String> = (0..lx.len().max(ly.len()) / 8)
                    .filter(|r| lx.get(r * 8..r * 8 + 8) != ly.get(r * 8..r * 8 + 8))
                    .map(|r| r.to_string())
                    .collect();
                fields.push(format!("scanlines {}", rows.join(",")));
            }
            _ if x != y => fields.push(format!("{x} (oracle {y})")),
            _ => {}
        }
    }
    format!("line {i}: {}", fields.join(", "))
}

/// OAM DMA fuzz programs per run (`SLOPGB_OAM_DMA_FUZZ=<n>` overrides).
const OAM_DMA_FUZZ_PROGRAMS: u64 = 16;

/// Frames per OAM DMA fuzz program: its rounds, HALTs and speed switches end
/// within two.
const OAM_DMA_FUZZ_FRAMES: u32 = 4;

/// The OAM DMA plan's fuzzer (docs/rederivation/oam-dma.md §Acceptance):
/// [`oam_dma_fuzz_rom`] programs on every model, against the oracle, but for
/// the cases the interrupts / HALT / STOP de-bias exempts
/// ([`interrupts_halt_stop::check`]).
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_oam_dma_fuzz() {
    let n = std::env::var("SLOPGB_OAM_DMA_FUZZ")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(OAM_DMA_FUZZ_PROGRAMS);
    let dir = std::env::temp_dir().join(format!("slopgb-oamdma-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    let roms: Vec<PathBuf> = (0..n)
        .map(|seed| {
            let path = dir.join(format!("oamdma_seed{seed}.gbc"));
            std::fs::write(&path, oam_dma_fuzz_rom(seed)).expect("write a fuzz ROM");
            path
        })
        .collect();
    check_all(roms.iter(), |rom, model| {
        interrupts_halt_stop::check(rom, model, OAM_DMA_FUZZ_FRAMES)
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where an OAM DMA fuzz round's routine runs: HRAM, the one region no
/// transfer can conflict with, so the CPU's own fetches stay its own.
const FUZZ_HRAM: u16 = 0xFF80;
/// Where the routine keeps the SP it restores (FFFC-FFFD).
const FUZZ_SAVED_SP: u8 = 0xFC;
/// Bytes a round's random accesses may take: the routine and its frame must
/// fit in FF80-FFF9, below the caller's return address.
const FUZZ_BODY: usize = 96;

/// A program of 24 rounds. Each copies a routine to HRAM and calls it; the
/// routine writes FF46 with a random page, then makes random reads, writes,
/// pushes and pops at random addresses below FF00 (SP moved there and
/// restored), with a HALT (the timer wakes it, IME off), a STOP (a speed
/// switch on CGB, a timer-woken stop elsewhere) and a second FF46 write
/// mixed in, and waits out the transfer before it returns. No calls: a call
/// whose stack meets the transfer's bus loses its return address (the
/// `busycall` rows) and the program with it. The cartridge is an MBC5 with
/// RAM, enabled, so cartridge-RAM sources and bank writes are live.
fn oam_dma_fuzz_rom(seed: u64) -> Vec<u8> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x0A3D_0A3D);
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // nop ; jp $0150
    rom[0x143] = 0x80; // CGB features on the CGB models
    rom[0x147] = 0x1B; // MBC5 + RAM + battery
    rom[0x149] = 0x03; // 32 KiB RAM
    let tma = 0xF0 | rng_below(&mut rng, 16) as u8;
    let mut main = vec![
        0xF3, // di
        0x31, 0xFC, 0xFF, // ld sp,$FFFC
        0x3E, 0x0A, 0xEA, 0x00, 0x00, // ld a,$0A ; ld ($0000),a: RAM on
        0x3E, tma, 0xE0, 0x06, // TMA
        0x3E, 0x05, 0xE0, 0x07, // TAC: on, 16 T
        0x3E, 0x04, 0xE0, 0xFF, // IE: timer
    ];
    for round in 0..24u16 {
        let routine = fuzz_routine(&mut rng);
        let src = 0x1000 + 0x80 * round;
        rom[usize::from(src)..usize::from(src) + routine.len()].copy_from_slice(&routine);
        main.extend([0x21, src as u8, (src >> 8) as u8]); // ld hl,src
        main.extend([0x0E, FUZZ_HRAM as u8, 0x06, routine.len() as u8]); // ld c ; ld b
        main.extend([0x2A, 0xE2, 0x0C, 0x05, 0x20, 0xFA]); // copy loop
        main.extend([0xCD, FUZZ_HRAM as u8, (FUZZ_HRAM >> 8) as u8]); // call
    }
    main.extend([0x18, 0xFE]); // jr -2
    rom[0x150..0x150 + main.len()].copy_from_slice(&main);
    rom
}

/// One round's HRAM routine (see [`oam_dma_fuzz_rom`]).
fn fuzz_routine(rng: &mut Rng) -> Vec<u8> {
    let page = |rng: &mut Rng| rng_below(rng, 256) as u8;
    let addr = |rng: &mut Rng| rng_below(rng, 0xFF00) as u16;
    let mut r = vec![0x08, FUZZ_SAVED_SP, 0xFF]; // ld ($FFFC),sp
    r.extend([0x3E, page(rng), 0xE0, 0x46]); // ld a,page ; ldh ($46),a
    let mut body = Vec::new();
    while body.len() < FUZZ_BODY - 8 {
        let a = addr(rng);
        let (lo, hi) = (a as u8, (a >> 8) as u8);
        let sp = (a & !1).max(2);
        match rng_below(rng, 24) {
            0..=5 => body.extend([0xFA, lo, hi]),  // ld a,(a)
            6..=10 => body.extend([0xEA, lo, hi]), // ld (a),a
            11..=13 => body.extend([0x31, sp as u8, (sp >> 8) as u8, 0xF5]), // push af
            14..=16 => body.extend([0x31, sp as u8, (sp >> 8) as u8, 0xC1]), // pop bc
            17 => body.extend([0xAF, 0xE0, 0x0F, 0x76, 0x00]), // IF = 0 ; halt ; nop
            18 => body.extend([0x3E, 0x01, 0xE0, 0x4D, 0x10, 0x00]), // KEY1 ; stop
            19 => body.extend([0x3E, page(rng), 0xE0, 0x46]), // FF46 again
            _ => body.extend(std::iter::repeat_n(0x00, 1 + rng_below(rng, 3) as usize)),
        }
    }
    r.extend(body);
    // ldh a,($FC) ; ld l,a ; ldh a,($FD) ; ld h,a ; ld sp,hl
    r.extend([
        0xF0,
        FUZZ_SAVED_SP,
        0x6F,
        0xF0,
        FUZZ_SAVED_SP + 1,
        0x67,
        0xF9,
    ]);
    r.extend([0x06, 0x30, 0x05, 0x20, 0xFD]); // 192 M-cycles: the transfer ends
    r.push(0xC9); // ret
    assert!(usize::from(FUZZ_HRAM) + r.len() <= 0xFFFA);
    r
}

/// A ROM that runs `prefix`, then writes `writes` random values to random
/// registers `0xFF00 + regs[k]` at random M-cycle offsets (a delay loop of
/// 1-256 iterations and 0-3 NOPs before each write), then spins. A plan's
/// fuzzer passes its subsystem's registers.
fn fuzz_rom(seed: u64, prefix: &[u8], regs: &[u8], writes: usize) -> Vec<u8> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut p = prefix.to_vec();
    for _ in 0..writes {
        let delay = rng_below(&mut rng, 256) as u8;
        p.extend([0x06, delay, 0x05, 0x20, 0xFD]); // ld b,n ; dec b ; jr nz,-3
        p.extend(std::iter::repeat_n(0x00, rng_below(&mut rng, 4) as usize));
        let reg = regs[rng_below(&mut rng, regs.len() as u64) as usize];
        let value = rng_below(&mut rng, 256) as u8;
        p.extend([0x3E, value, 0xE0, reg]); // ld a,n ; ldh (reg),a
    }
    p.extend([0x18, 0xFE]); // jr -2
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // nop ; jp $0150
    rom[0x143] = 0x80; // CGB features on the CGB models
    rom[0x150..0x150 + p.len()].copy_from_slice(&p);
    rom
}

/// Frames per interrupt / HALT / STOP case: two speed switches and their
/// LCD-off variants fit in it.
const IRQ_FRAMES: u32 = 30;

/// The interrupts / HALT / STOP plan's corpus
/// (docs/rederivation/interrupts-halt-stop.md §Acceptance): the gambatte
/// `halt`, `irq_precedence`, `lcdirq_precedence`, `speedchange`, `lcd_offset`,
/// `tima` and `serial` ROMs, mooneye's interrupt, HALT, EI / DI and
/// interrupt-timing tests, gbmicrotest `int_*` and `halt_*`, and age
/// `speed-switch` and `halt`, on every model, but for the cases the plan's
/// de-bias exempts ([`interrupts_halt_stop::check`]). `SLOPGB_ORACLE_FILTER`
/// keeps the ROMs whose path contains it.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_irq_halt_stop() {
    let Some(root) = corpus_root() else { return };
    let filter = std::env::var("SLOPGB_ORACLE_FILTER").unwrap_or_default();
    let list = |dir: &str, pick: fn(&str) -> bool| -> Vec<PathBuf> {
        std::fs::read_dir(root.join(dir))
            .map(|d| {
                d.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.file_name().is_some_and(|n| pick(&n.to_string_lossy())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let rom = |n: &str| n.ends_with(".gb") || n.ends_with(".gbc");
    let mut roms = Vec::new();
    for dir in [
        "halt",
        "irq_precedence",
        "lcdirq_precedence",
        "speedchange",
        "lcd_offset",
        "tima",
        "serial",
    ] {
        roms.extend(list(&format!("gambatte/{dir}"), rom));
    }
    roms.extend(list("mooneye-test-suite/acceptance", |n| {
        ["halt_", "ei_", "di_", "rapid_di_ei", "intr_timing", "reti"]
            .iter()
            .any(|p| n.starts_with(p))
            && n.ends_with(".gb")
    }));
    roms.extend(list("mooneye-test-suite/acceptance/interrupts", rom));
    roms.extend(list("gbmicrotest", |n| {
        (n.starts_with("int_") || n.starts_with("halt_")) && n.ends_with(".gb")
    }));
    for dir in ["speed-switch", "speed-switch/caution", "halt"] {
        roms.extend(list(&format!("age-test-roms/{dir}"), rom));
    }
    roms.retain(|p| p.to_string_lossy().contains(&filter));
    roms.sort();
    assert!(!roms.is_empty(), "no ROM matched");
    check_all(roms.iter(), |rom, model| {
        interrupts_halt_stop::check(rom, model, IRQ_FRAMES)
    });
}

/// Interrupt fuzz programs per run (`SLOPGB_IRQ_FUZZ=<n>` overrides).
const IRQ_FUZZ_PROGRAMS: u64 = 16;

/// The interrupts / HALT / STOP plan's fuzzer: [`irq_fuzz_rom`] programs on
/// every model, against the oracle, with CGB features off and on, but for
/// the cases the plan's de-bias exempts ([`interrupts_halt_stop::check`]).
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_irq_fuzz() {
    let n = std::env::var("SLOPGB_IRQ_FUZZ")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(IRQ_FUZZ_PROGRAMS);
    let dir = std::env::temp_dir().join(format!("slopgb-irq-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    let roms: Vec<PathBuf> = (0..n)
        .flat_map(|seed| [false, true].map(|cgb| (seed, cgb)))
        .map(|(seed, cgb)| {
            let path = dir.join(format!("irq_seed{seed}_{}.gbc", u8::from(cgb)));
            std::fs::write(&path, irq_fuzz_rom(seed, cgb)).expect("write a fuzz ROM");
            path
        })
        .collect();
    check_all(roms.iter(), |rom, model| {
        interrupts_halt_stop::check(rom, model, 20)
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program of 150 random steps against the interrupt sources: IE, IF, STAT,
/// LYC, TAC, TIMA, TMA and DIV writes, EI / DI, HALTs with a wake source
/// armed, speed switches (CGB features on), LCD off / on, SCX and delay
/// loops. Each handler records IF and STAT in WRAM and returns with RETI.
fn irq_fuzz_rom(seed: u64, cgb: bool) -> Vec<u8> {
    let mut rng = Rng((seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(cgb)) | 1);
    let mut rom = vec![0; 0x8000];
    for (i, vector) in [0x40u16, 0x48, 0x50, 0x58, 0x60].into_iter().enumerate() {
        let handler = 0x70 + 0x10 * i;
        let v = usize::from(vector);
        rom[v..v + 3].copy_from_slice(&[0xC3, handler as u8, 0x00]); // jp handler
        // push af ; ldh a,(0F) ; ld (hl+),a ; ld a,h ; and 1F ; or C0 ; ld h,a
        // ldh a,(41) ; ld (hl+),a ; pop af ; reti
        rom[handler..handler + 15].copy_from_slice(&[
            0xF5, 0xF0, 0x0F, 0x22, 0x7C, 0xE6, 0x1F, 0xF6, 0xC0, 0x67, 0xF0, 0x41, 0x22, 0xF1,
            0xD9,
        ]);
    }
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // nop ; jp $0150
    if cgb {
        rom[0x143] = 0x80;
    }
    let below = |rng: &mut Rng, n: u64| rng_below(rng, n) as u8;
    let mut p = vec![0xF3, 0x31, 0xFE, 0xFF, 0x21, 0x00, 0xC0]; // di ; ld sp ; ld hl,$C000
    let w = |p: &mut Vec<u8>, reg: u8, v: u8| p.extend([0x3E, v, 0xE0, reg]);
    let tac = 0x05 | below(&mut rng, 4);
    w(&mut p, 0x07, tac);
    for _ in 0..150 {
        match rng_below(&mut rng, 40) {
            0..=3 => w(&mut p, 0xFF, below(&mut rng, 32)),
            4..=7 => w(&mut p, 0x0F, below(&mut rng, 32)),
            8..=10 => w(&mut p, 0x41, below(&mut rng, 256)),
            11..=12 => w(&mut p, 0x45, below(&mut rng, 154)),
            13..=14 => w(&mut p, 0x07, 0x04 | below(&mut rng, 4)),
            15..=16 => w(&mut p, 0x05, 0xF0 | below(&mut rng, 16)),
            17 => w(&mut p, 0x06, 0xF0 | below(&mut rng, 16)),
            18 => w(&mut p, 0x04, 0),
            19..=20 => p.push(0xFB), // ei
            21 => p.push(0xF3),      // di
            22..=26 => {
                // HALT with the timer armed to wake it.
                w(&mut p, 0xFF, 0x04 | below(&mut rng, 32));
                w(&mut p, 0x07, 0x04 | below(&mut rng, 4));
                p.extend(std::iter::repeat_n(0x00, usize::from(below(&mut rng, 3))));
                p.extend([0x76, [0x00, 0x3C, 0x04][usize::from(below(&mut rng, 3))]]);
            }
            27..=28 if cgb => {
                w(&mut p, 0x4D, 1);
                p.extend(std::iter::repeat_n(0x00, usize::from(below(&mut rng, 2))));
                p.extend([0x10, [0x00, 0x3C][usize::from(below(&mut rng, 2))]]); // stop
            }
            29 => w(
                &mut p,
                0x40,
                [0x00, 0x91, 0x91][usize::from(below(&mut rng, 3))],
            ),
            30 => w(&mut p, 0x43, below(&mut rng, 8)),
            31..=32 => p.extend([0x06, below(&mut rng, 256), 0x05, 0x20, 0xFD]),
            _ => p.extend(std::iter::repeat_n(
                0x00,
                1 + usize::from(below(&mut rng, 4)),
            )),
        }
    }
    p.extend([0xF3, 0x3E, 0x91, 0xE0, 0x40, 0x18, 0xFE]); // di ; LCD on ; jr -2
    rom[0x150..0x150 + p.len()].copy_from_slice(&p);
    rom
}

/// xorshift64*, as `tests/fuzz.rs`.
struct Rng(u64);

fn rng_below(rng: &mut Rng, n: u64) -> u64 {
    let mut x = rng.0;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    rng.0 = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D) % n
}
