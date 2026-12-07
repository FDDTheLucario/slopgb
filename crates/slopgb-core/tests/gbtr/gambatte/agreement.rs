// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Temporary: the replaced harness and the derived one side by side over
//! the corpus and over seeded corruptions. Deleted with the replaced code.

use super::*;

/// A plan side as text, for comparing the two planners' check types.
fn side(check: Option<String>) -> String {
    check.unwrap_or_else(|| "-".to_owned())
}

fn old_text(c: &Check) -> String {
    match c {
        Check::Hex(h) => format!("hex {}", h.to_ascii_uppercase()),
        Check::Png(s) => format!("png {s:?}"),
        Check::Audio(a) => format!("audio {a}"),
        Check::Blank => "blank".to_owned(),
    }
}

fn new_text(c: &plan::Check) -> String {
    match c {
        plan::Check::Hex(h) => format!("hex {}", h.to_ascii_uppercase()),
        plan::Check::Png(s) => format!("png {s:?}"),
        plan::Check::Audio(a) => format!("audio {a}"),
        plan::Check::Blank => "blank".to_owned(),
    }
}

/// One captured case: the ROM, the model, its check, and what the replaced
/// machine and the derived machine show at the judged instant.
struct Capture {
    key: String,
    rom: Vec<u8>,
    model: Model,
    check: Check,
    frame: Vec<u32>,
    audio: Vec<(f32, f32)>,
    same_machine_output: bool,
}

fn judged(mut gb: GameBoy) -> (Vec<u32>, Vec<(f32, f32)>) {
    run_to_dot(&mut gb, RUN_DOTS);
    let mut audio = Vec::new();
    gb.drain_audio_raw(&mut audio);
    audio.clear();
    run_to_dot(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
    gb.drain_audio_raw(&mut audio);
    (gb.frame().to_vec(), audio)
}

fn bits(audio: &[(f32, f32)]) -> Vec<(u32, u32)> {
    audio
        .iter()
        .map(|&(l, r)| (l.to_bits(), r.to_bits()))
        .collect()
}

fn old_verdict(c: &Capture, frame: &[u32], audio: &[(f32, f32)], check: &Check) -> bool {
    match check {
        Check::Hex(h) => check_hex_screen(frame, h, c.model.is_cgb()).is_ok(),
        Check::Audio(s) => check_audio(audio, *s).is_ok(),
        Check::Blank => check_blank(frame).is_ok(),
        Check::Png(_) => unreachable!("PNG verdicts are one function on both sides"),
    }
}

fn new_verdict(c: &Capture, frame: &[u32], audio: &[(f32, f32)], check: &Check) -> bool {
    match check {
        Check::Hex(h) => verdict::check_hex_screen(&c.rom, frame, h).is_ok(),
        Check::Audio(s) => verdict::check_audio(audio, *s).is_ok(),
        Check::Blank => verdict::check_blank(frame).is_ok(),
        Check::Png(_) => unreachable!("PNG verdicts are one function on both sides"),
    }
}

/// xorshift64.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// A colour the machine can show: a DMG grey, or a CGB colour's 5→8 expansion.
fn legal_colour(model: Model, r: u64) -> u32 {
    if model.is_cgb() {
        let c = (r & 0x7FFF) as u32;
        let ex = |v: u32| (v << 3) | (v >> 2);
        (ex(c & 0x1F) << 16) | (ex((c >> 5) & 0x1F) << 8) | ex((c >> 10) & 0x1F)
    } else {
        [0x00FF_FFFF, 0x00AA_AAAA, 0x0055_5555, 0][(r & 3) as usize]
    }
}

/// Corrupted inputs for one capture; returns (class, old verdict, new verdict).
fn corruptions(c: &Capture, seed: &mut u64) -> (&'static str, bool, bool) {
    let r = next(seed);
    match &c.check {
        Check::Hex(h) => {
            let width = 8 * h.len();
            let mut frame = c.frame.clone();
            let mut check = c.check.clone();
            let class = match r % 4 {
                0 | 1 => {
                    // ink <-> paper flips in the printed digits
                    for _ in 0..=(next(seed) % 4) {
                        let at =
                            (next(seed) % 8) as usize * SCREEN_W + (next(seed) as usize % width);
                        frame[at] = if frame[at] & 0x00F8_F8F8 == 0 {
                            0x00FF_FFFF
                        } else {
                            0
                        };
                    }
                    "hex: ink/paper flips"
                }
                2 => {
                    let at = (next(seed) % 8) as usize * SCREEN_W + (next(seed) as usize % width);
                    frame[at] = legal_colour(c.model, next(seed));
                    "hex: one pixel recoloured"
                }
                _ => {
                    let i = (next(seed) as usize) % h.len();
                    let mut digits: Vec<char> = h.chars().collect();
                    let d = digits[i].to_digit(16).unwrap();
                    digits[i] =
                        char::from_digit((d + 1 + (next(seed) % 15) as u32) % 16, 16).unwrap();
                    check = Check::Hex(digits.into_iter().collect());
                    "hex: wrong digit expected"
                }
            };
            (
                class,
                old_verdict(c, &frame, &c.audio, &check),
                new_verdict(c, &frame, &c.audio, &check),
            )
        }
        Check::Audio(sound) => {
            let mut audio = c.audio.clone();
            let mut check = c.check.clone();
            let class = match r % 4 {
                0 if !audio.is_empty() => {
                    let at = next(seed) as usize % audio.len();
                    audio[at].0 = f32::from_bits(audio[at].0.to_bits() ^ (1 << (next(seed) % 32)));
                    "audio: one sample bit flipped"
                }
                1 if !audio.is_empty() => {
                    let first = audio[0];
                    audio.fill(first);
                    "audio: stream flattened"
                }
                2 => {
                    audio.truncate(next(seed) as usize % 2);
                    "audio: stream cut to 0-1 samples"
                }
                _ => {
                    check = Check::Audio(!sound);
                    "audio: expectation inverted"
                }
            };
            (
                class,
                old_verdict(c, &c.frame, &audio, &check),
                new_verdict(c, &c.frame, &audio, &check),
            )
        }
        Check::Blank => {
            let mut frame = c.frame.clone();
            let at = (next(seed) as usize) % (16 * SCREEN_W);
            frame[at] = legal_colour(c.model, next(seed));
            let class = if at < 8 * SCREEN_W {
                "blank: top-row pixel recoloured"
            } else {
                "blank: pixel below the top row recoloured"
            };
            (
                class,
                old_verdict(c, &frame, &c.audio, &c.check),
                new_verdict(c, &frame, &c.audio, &c.check),
            )
        }
        Check::Png(_) => unreachable!(),
    }
}

/// ROMs the two planners plan differently.
fn planner_diffs(roms: &[PathBuf]) -> usize {
    let mut plan_diffs = 0;
    for rom in roms {
        let (od, oc) = plan_rom_on_disk(rom);
        let (nd, nc) = plan::plan_rom_on_disk(rom);
        let old = (
            side(od.as_ref().map(old_text)),
            side(oc.as_ref().map(old_text)),
        );
        let new = (
            side(nd.as_ref().map(new_text)),
            side(nc.as_ref().map(new_text)),
        );
        if old != new {
            plan_diffs += 1;
            println!("PLAN {}: old {old:?} new {new:?}", rom.display());
        }
    }
    plan_diffs
}

/// Every case on both machines.
fn capture_all(root: &Path, roms: &[PathBuf]) -> Vec<Capture> {
    harness::par_map(roms, |rom_path| {
        let rom = std::fs::read(rom_path).unwrap();
        let rel = harness::rel_unix(root, rom_path);
        rom_cases(rom_path)
            .into_iter()
            .map(|(model, check)| {
                let (mut frame, mut audio) = judged(boot_on_reference_unit(&rom, model));
                let (nf, na) = judged(reference_unit::boot_on_reference_unit(&rom, model));
                let same_machine_output = nf == frame && bits(&na) == bits(&audio);
                // Keep only what the check judges (memory).
                match check {
                    Check::Audio(_) => frame = Vec::new(),
                    _ => audio = Vec::new(),
                }
                if matches!(check, Check::Png(_)) {
                    frame = Vec::new();
                }
                frame.truncate(16 * SCREEN_W);
                Capture {
                    key: harness::case_key(&rel, model),
                    same_machine_output,
                    rom: if matches!(check, Check::Hex(_)) {
                        rom[..0x8000].to_vec()
                    } else {
                        Vec::new()
                    },
                    model,
                    check,
                    frame,
                    audio,
                }
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect()
}

#[test]
#[ignore = "temporary agreement run, minutes"]
fn old_and_derived_harness_agree() {
    let root = common::gbtr_root().expect("bundle");
    let roms = suite_roms(&root);
    let plan_diffs = planner_diffs(&roms);
    let captures = capture_all(&root, &roms);
    let machine_diffs: Vec<&str> = captures
        .iter()
        .filter(|c| !c.same_machine_output)
        .map(|c| c.key.as_str())
        .collect();
    let mut verdict_diffs = 0;
    let mut per_kind = std::collections::BTreeMap::<&str, usize>::new();
    for c in captures
        .iter()
        .filter(|c| !matches!(c.check, Check::Png(_)))
    {
        let kind = match c.check {
            Check::Hex(_) => "hex",
            Check::Audio(_) => "audio",
            _ => "blank",
        };
        *per_kind.entry(kind).or_default() += 1;
        let (o, n) = (
            old_verdict(c, &c.frame, &c.audio, &c.check),
            new_verdict(c, &c.frame, &c.audio, &c.check),
        );
        if o != n || !o {
            verdict_diffs += 1;
            println!("VERDICT {}: old {o} new {n}", c.key);
        }
    }
    // 3. 1000 corruptions per check kind.
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut classes = std::collections::BTreeMap::<&str, [usize; 4]>::new();
    for kind in ["hex", "audio", "blank"] {
        let pool: Vec<&Capture> = captures
            .iter()
            .filter(|c| match c.check {
                Check::Hex(_) => kind == "hex",
                Check::Audio(_) => kind == "audio",
                Check::Blank => kind == "blank",
                Check::Png(_) => false,
            })
            .collect();
        for _ in 0..1000 {
            let c = pool[next(&mut seed) as usize % pool.len()];
            let (class, o, n) = corruptions(c, &mut seed);
            // [both pass, both fail, old pass/new fail, old fail/new pass]
            let slot = match (o, n) {
                (true, true) => 0,
                (false, false) => 1,
                (true, false) => 2,
                (false, true) => 3,
            };
            classes.entry(class).or_default()[slot] += 1;
        }
    }
    println!("cases judged by a replaced verdict: {per_kind:?}");
    println!(
        "planner diffs {plan_diffs}, machine output diffs {} {:?}, verdict diffs or failures {verdict_diffs}",
        machine_diffs.len(),
        machine_diffs
    );
    for (class, [pp, ff, pf, fp]) in &classes {
        println!(
            "{class}: both pass {pp}, both fail {ff}, old pass/new fail {pf}, old fail/new pass {fp}"
        );
    }
    assert_eq!((plan_diffs, machine_diffs.len(), verdict_diffs), (0, 0, 0));
    assert!(
        classes.values().all(|c| c[2] == 0 && c[3] == 0),
        "corrupted inputs disagree"
    );
}

/// The tightening on CGB ink: the five 15-bit colours a CGB frame can show
/// that the replaced comparison took for black.
#[test]
#[ignore = "temporary agreement run"]
fn near_black_cgb_ink() {
    let root = common::gbtr_root().expect("bundle");
    let rel = "gambatte/tima/tc00_late_tc01_8_dmg08_cgb04c_outFF.gbc";
    let rom = std::fs::read(root.join(rel)).unwrap();
    let (frame, _) = judged(reference_unit::boot_on_reference_unit(&rom, Model::Cgb));
    let ink_at = (0..8 * SCREEN_W)
        .find(|&i| frame[i] & 0x00FF_FFFF == 0)
        .unwrap();
    let mut differ = Vec::new();
    for c in 0..0x8000u32 {
        let ex = |v: u32| (v << 3) | (v >> 2);
        let px = (ex(c & 0x1F) << 16) | (ex((c >> 5) & 0x1F) << 8) | ex((c >> 10) & 0x1F);
        let mut f = frame.clone();
        f[ink_at] = px;
        let o = check_hex_screen(&f, "FF", true).is_ok();
        let n = verdict::check_hex_screen(&rom, &f, "FF").is_ok();
        if o != n {
            differ.push((c, o, n));
        }
    }
    println!("CGB colours judged differently at an ink pixel: {differ:04X?}");
}
