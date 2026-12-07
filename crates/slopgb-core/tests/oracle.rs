// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The rederivation oracle's differential check (`docs/rederivation/README.md`
//! "The oracle"): each case runs in process and through the oracle binary that
//! `SLOPGB_ORACLE` names (an `obs_trace` example build), and the two traces
//! (`oracle/trace.rs`) must agree line for line. On the first differing frame
//! both sides run again with that frame dumped, and the failure names the
//! first differing step or M-cycle.
//!
//! The comparisons are ignored by default:
//! `SLOPGB_ORACLE=<binary> cargo test -p slopgb-core --test oracle -- --ignored`.

#[allow(dead_code)]
mod common;
// dead_code: the save state a trace returns is the example's to write.
#[allow(dead_code)]
#[path = "oracle/trace.rs"]
mod trace;

use std::path::{Path, PathBuf};
use std::process::Command;

use slopgb_core::CYCLES_PER_FRAME;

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

#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_fuzz() {
    let dir = std::env::temp_dir().join(format!("slopgb-oracle-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    let io: Vec<u8> = (0x00..=0x7F).chain([0xFF]).collect();
    let roms: Vec<PathBuf> = (0..8)
        .map(|seed| {
            let path = dir.join(format!("io_seed{seed}.gbc"));
            std::fs::write(&path, fuzz_rom(seed, &io, 200)).expect("write a fuzz ROM");
            path
        })
        .collect();
    check_all(roms.iter(), compare);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_save_state() {
    let Some(root) = corpus_root() else { return };
    let mut rng = Rng(0x5EED_0001);
    let roms = CORPUS.map(|rel| root.join(rel));
    check_all(roms.iter(), |rom, model| {
        let at = 1 + rng_below(&mut rng, 20 * u64::from(CYCLES_PER_FRAME));
        compare_after_load(rom, model, at)
    });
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
    mut check: impl FnMut(&Path, &str) -> Result<(), String>,
) {
    let mut failed = Vec::new();
    for rom in roms {
        for (model, _) in trace::MODELS {
            if let Err(e) = check(rom, model) {
                failed.push(format!("{} [{model}]: {e}", rom.display()));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} case(s) differ from the oracle:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// Trace `rom` through the oracle binary.
fn oracle_trace(
    rom: &Path,
    model: &str,
    frames: u32,
    extra: &[&str],
) -> Result<Vec<String>, String> {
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
    let bytes = std::fs::read(rom).map_err(|e| e.to_string())?;
    let mut gb = trace::machine(bytes, trace::model(model).expect("a model name"))?;
    if let Some(state) = state {
        gb.load_state(state)
            .map_err(|e| format!("loading the oracle's state: {e:?}"))?;
    }
    Ok(trace::trace(&mut gb, run))
}

/// The two traces agree; on a difference, dump the first differing frame on
/// both sides and report its first differing line.
fn compare(rom: &Path, model: &str) -> Result<(), String> {
    let run = trace::Run {
        frames: FRAMES,
        dump: None,
        save_at: None,
    };
    let ours = local_trace(rom, model, run, None)?.lines;
    let theirs = oracle_trace(rom, model, FRAMES, &[])?;
    let Some(i) = first_diff(&ours, &theirs) else {
        return Ok(());
    };
    let first = describe(&ours, &theirs, i);
    if i == 0 {
        return Err(first);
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
    let theirs = oracle_trace(rom, model, FRAMES, &["--dump", &dump])?;
    Err(match first_diff(&ours, &theirs) {
        Some(j) => format!("frame {frame}: {}", describe(&ours, &theirs, j)),
        None => format!("frame {frame}: {first} (the dumped runs agree)"),
    })
}

/// The oracle saves at T-cycle `at`; the state loaded here must then trace
/// like the oracle continuing from the same instant.
fn compare_after_load(rom: &Path, model: &str, at: u64) -> Result<(), String> {
    let file = std::env::temp_dir().join(format!(
        "slopgb-oracle-{}-{model}-{at}.state",
        std::process::id()
    ));
    let file_arg = file.to_string_lossy().into_owned();
    let at_arg = at.to_string();
    let theirs = oracle_trace(
        rom,
        model,
        FRAMES_AFTER_LOAD,
        &["--save-at", &at_arg, &file_arg],
    )?;
    let state = std::fs::read(&file).map_err(|e| format!("{file_arg}: {e}"));
    let _ = std::fs::remove_file(&file);
    let state = state?;
    let saved = theirs
        .iter()
        .position(|l| l.starts_with("save "))
        .ok_or("the oracle printed no save line")?;
    let mut after = vec![theirs[0].clone()];
    after.extend_from_slice(&theirs[saved + 1..]);
    let run = trace::Run {
        frames: FRAMES_AFTER_LOAD,
        dump: None,
        save_at: None,
    };
    let ours = local_trace(rom, model, run, Some(&state))?.lines;
    match first_diff(&ours, &after) {
        None => Ok(()),
        Some(i) => Err(format!(
            "{} after loading at {at}: {}",
            theirs[saved],
            describe(&ours, &after, i)
        )),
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

/// A ROM that writes `writes` random values to random registers `0xFF00 +
/// regs[k]` at random M-cycle offsets (a delay loop of 1-256 iterations and
/// 0-3 NOPs before each write), then spins. A plan's fuzzer passes its
/// subsystem's registers.
fn fuzz_rom(seed: u64, regs: &[u8], writes: usize) -> Vec<u8> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut p = Vec::new();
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
