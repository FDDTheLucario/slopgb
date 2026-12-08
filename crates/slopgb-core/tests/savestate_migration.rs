// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Every save-state version slopgb has written loads. The fixtures in
//! `savestate_fixtures/` were recorded by the historical code itself
//! (`regen.sh` builds `mkstate.rs` against each version's last commit): the
//! fixture ROM run to a mid-line save point, packed, with a summary of the
//! machine beside it. Each must restore exactly that machine and run on.

use std::path::{Path, PathBuf};

use slopgb_core::{GameBoy, Model, StateError};

include!("savestate_fixtures/fixture.rs");

/// The interrupt / HALT / STOP fixtures' scenarios and continuation.
#[allow(dead_code, reason = "the generator's search fields")]
mod irq {
    include!("savestate_fixtures/irq/fixture.rs");
}

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/savestate_fixtures");
/// Old-version states saved where the acknowledge / HALT / STOP block holds
/// live values: `v<NN>-<scenario>.{slz,txt}`, the model in the `.txt`
/// (`savestate_fixtures/irq/README.md`).
const IRQ_FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/savestate_fixtures/irq");

/// Reverse `mkstate.rs`'s `pack`: `0, len, bytes` is a literal run, `1, len,
/// dist` repeats `len` bytes from `dist` back; lengths are LEB128.
fn unpack(src: &[u8]) -> Vec<u8> {
    fn varint(src: &[u8], i: &mut usize) -> usize {
        let mut v = 0;
        for shift in (0..).step_by(7) {
            let b = src[*i];
            *i += 1;
            v |= usize::from(b & 0x7F) << shift;
            if b < 0x80 {
                break;
            }
        }
        v
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < src.len() {
        let tag = src[i];
        i += 1;
        let len = varint(src, &mut i);
        if tag == 0 {
            out.extend_from_slice(&src[i..i + len]);
            i += len;
        } else {
            let start = out.len() - varint(src, &mut i);
            for k in start..start + len {
                out.push(out[k]);
            }
        }
    }
    out
}

/// One recorded fixture: `v<NN>[f]-<model>.slz` and its `.txt` summary.
struct Fixture {
    name: String,
    version: u16,
    model: Model,
    state: Vec<u8>,
    summary: String,
}

fn fixtures() -> Vec<Fixture> {
    slz_paths(FIXTURES)
        .iter()
        .map(|p| load_fixture(p))
        .collect()
}

/// The `.slz` files in `dir`, sorted.
fn slz_paths(dir: &str) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("fixture dir")
        .map(|e| e.expect("fixture entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "slz"))
        .collect();
    paths.sort();
    paths
}

fn load_fixture(path: &Path) -> Fixture {
    let name = path.file_stem().unwrap().to_str().unwrap().to_string();
    let (tag, model) = name.split_once('-').expect("v<NN>-<model>");
    let version = tag[1..3].parse().expect("two-digit version");
    let model = match model {
        "dmg" => Model::Dmg,
        "cgb" => Model::Cgb,
        "sgb" => Model::Sgb,
        m => panic!("{name}: unknown model {m}"),
    };
    let state = unpack(&std::fs::read(path).unwrap());
    let summary = std::fs::read_to_string(path.with_extension("txt")).unwrap();
    Fixture {
        name,
        version,
        model,
        state,
        summary,
    }
}

fn machine(model: Model) -> GameBoy {
    GameBoy::new(model, fixture_rom()).unwrap()
}

fn current_version() -> u16 {
    let s = machine(Model::Dmg).save_state();
    u16::from_le_bytes([s[4], s[5]])
}

/// Load `f` and run it `frames` frames on.
fn load_and_run(f: &Fixture, frames: usize) -> GameBoy {
    let mut gb = machine(f.model);
    gb.load_state(&f.state)
        .unwrap_or_else(|e| panic!("{}: {e}", f.name));
    assert_eq!(summary(&gb), f.summary, "{}: restored machine", f.name);
    for _ in 0..frames {
        gb.run_frame();
    }
    gb
}

#[test]
fn every_fixture_restores_its_recorded_machine_and_runs_on() {
    // Each fixture is the same point of the same program, so once its fields
    // are restored (or defaulted) it must run on exactly like the newest
    // version's fixture: same frames, registers and cycle count.
    let all = fixtures();
    for model in [Model::Dmg, Model::Cgb, Model::Sgb] {
        let of_model: Vec<&Fixture> = all.iter().filter(|f| f.model == model).collect();
        let newest = of_model.iter().max_by_key(|f| f.version).expect("fixtures");
        let want = load_and_run(newest, 30);
        for f in of_model {
            let gb = load_and_run(f, 30);
            assert!(gb.frame() == want.frame(), "{}: frame 30 frames on", f.name);
            assert_eq!(gb.cpu_regs(), want.cpu_regs(), "{}: registers", f.name);
            assert_eq!(gb.cycles(), want.cycles(), "{}: cycles", f.name);
        }
    }
}

/// The `key=value` token `key` of an irq fixture's summary (its first
/// occurrence: the save point's, not the continuation's).
fn summary_field<'a>(name: &str, summary: &'a str, key: &str) -> &'a str {
    summary
        .split_whitespace()
        .find_map(|t| t.strip_prefix(key)?.strip_prefix('='))
        .unwrap_or_else(|| panic!("{name}: no {key}= in the summary"))
}

/// The lines [`irq::continuation`] prints, as the old build recorded them.
fn recorded_continuation(summary: &str) -> String {
    summary
        .lines()
        .filter(|l| {
            l.starts_with("end")
                || l.strip_prefix("steps")
                    .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The irq README's `native` column for `name`: whether this engine, run
/// from power-on to the save point, continues as the old build recorded.
fn native_run_matches(readme: &str, name: &str) -> bool {
    let row = readme
        .lines()
        .find(|l| l.starts_with(&format!("| `{name}` |")))
        .unwrap_or_else(|| panic!("{name}: no row in the irq README"));
    match row.trim_end().trim_end_matches('|').rsplit('|').next() {
        Some(" matches ") => true,
        Some(" differs ") => false,
        c => panic!("{name}: native column {c:?}"),
    }
}

#[test]
fn irq_block_fixtures_restore_and_agree_per_save_point() {
    // `savestate_fixtures/irq/README.md` § What a loader test checks.
    let scenarios = irq::scenarios();
    let readme = std::fs::read_to_string(Path::new(IRQ_FIXTURES).join("README.md")).unwrap();
    let paths = slz_paths(IRQ_FIXTURES);
    assert_eq!(paths.len(), 36, "irq fixtures found");
    for path in &paths {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let summary = std::fs::read_to_string(path.with_extension("txt")).unwrap();
        let field = |key| summary_field(name, &summary, key);
        let s = scenarios
            .iter()
            .find(|s| s.name == field("scenario"))
            .unwrap_or_else(|| panic!("{name}: no scenario {}", field("scenario")));
        assert_eq!(field("model"), s.model_name, "{name}: model");
        let version: u16 = field("version").parse().unwrap();
        assert_eq!(
            name,
            format!("v{version:02}-{}", s.name),
            "{name}: file name"
        );
        let state = unpack(&std::fs::read(path).unwrap());

        // 1. It loads, as a migration from its version.
        let mut gb = GameBoy::new(s.model, (s.rom)()).unwrap();
        gb.load_state(&state)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            GameBoy::state_migrated_from(&state),
            Some(version),
            "{name}"
        );

        // 2. The plain-storage IO registers as saved.
        let io = field("io_ff00");
        let saved = |a: u16| {
            let i = usize::from(a - 0xFF00) * 2;
            u8::from_str_radix(&io[i..i + 2], 16).unwrap()
        };
        for a in [
            0xFF05, 0xFF06, 0xFF07, 0xFF0F, 0xFF40, 0xFF42, 0xFF43, 0xFF45,
        ]
        .into_iter()
        .chain(0xFF47..=0xFF4B)
        {
            assert_eq!(gb.debug_read(a), saved(a), "{name}: {a:04X}");
        }
        let ie = u8::from_str_radix(field("ie"), 16).unwrap();
        assert_eq!(gb.debug_read(0xFFFF), ie, "{name}: FFFF");

        // 3. The old build's continuation, asserted where this engine run
        // natively to the save point reproduces it too.
        assert_eq!(field("cont_steps"), s.cont_steps.to_string(), "{name}");
        let want = recorded_continuation(&summary);
        let got = irq::continuation(&mut gb, s.cont_steps);
        if native_run_matches(&readme, name) {
            assert_eq!(got, want, "{name}: continuation");
        } else if got != want {
            eprintln!("{name}: the continuation differs (so does the native run)");
        }
    }
}

mod stat {
    #![expect(
        dead_code,
        reason = "the builds and search bounds of a scenario are the generator's"
    )]
    include!("savestate_fixtures/stat/fixture.rs");
}

/// `key=value` from a `savestate_fixtures/stat/` summary.
fn value<'a>(txt: &'a str, key: &str) -> &'a str {
    txt.split_whitespace()
        .find_map(|t| t.strip_prefix(key)?.strip_prefix('='))
        .unwrap_or_else(|| panic!("no {key}= in the summary"))
}

#[test]
fn stat_engine_fixtures_load_as_their_old_builds_did() {
    // `savestate_fixtures/stat/`: older states saved where the STAT engine's
    // conversion decides (a CGB FF41 write on its way, the LCD off with the
    // comparator stopped, a line level the earlier engine computed). The
    // README's checks: the load and its version, the registers a misread
    // span shifts, and the old build's continuation, asserted on each line
    // this engine's own run of the scenario from power-on reproduces.
    let dir = Path::new(FIXTURES).join("stat");
    let scenarios = stat::scenarios();
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("stat fixture dir") {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "slz") {
            continue;
        }
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let txt = std::fs::read_to_string(path.with_extension("txt")).unwrap();
        let sc = scenarios
            .iter()
            .find(|s| s.name == value(&txt, "scenario"))
            .unwrap_or_else(|| panic!("{name}: no such scenario"));
        assert_eq!(value(&txt, "model"), sc.model_name, "{name}: model");
        let state = unpack(&std::fs::read(&path).unwrap());
        let version = value(&txt, "version").parse().unwrap();
        assert_eq!(
            GameBoy::state_migrated_from(&state),
            Some(version),
            "{name}"
        );
        let mut gb = GameBoy::new(sc.model, (sc.rom)()).unwrap();
        gb.load_state(&state)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let io = value(&txt, "io_ff00");
        let io = |port: usize| u8::from_str_radix(&io[port * 2..port * 2 + 2], 16).unwrap();
        for port in [0x40, 0x42, 0x43, 0x45, 0x47, 0x48, 0x49, 0x4A, 0x4B] {
            let read = gb.debug_read(0xFF00 | port as u16);
            assert_eq!(read, io(port), "{name}: FF{port:02X}");
        }
        assert_eq!(
            gb.debug_read(0xFF41) & 0x7C,
            io(0x41) & 0x7C,
            "{name}: FF41"
        );
        let ie = u8::from_str_radix(value(&txt, "ie"), 16).unwrap();
        assert_eq!(gb.debug_read(0xFFFF), ie, "{name}: IE");
        let steps = value(&txt, "cont_steps").parse().unwrap();
        let want: Vec<&str> = txt
            .lines()
            .skip_while(|l| !l.starts_with("cont_steps="))
            .skip(1)
            .take_while(|l| !l.starts_with("live"))
            .collect();
        let mut native = GameBoy::new(sc.model, (sc.rom)()).unwrap();
        for _ in 0..value(&txt, "steps").parse::<u32>().unwrap() {
            native.step();
        }
        let native = stat::continuation(&mut native, steps);
        let got = stat::continuation(&mut gb, steps);
        assert_eq!(got.lines().count(), want.len(), "{name}: continuation");
        for ((w, n), g) in want.iter().zip(native.lines()).zip(got.lines()) {
            if n == *w {
                assert_eq!(g, *w, "{name}: continuation");
            } else {
                eprintln!("{name}: not asserted, the scenario's own run differs: {w}");
            }
        }
        checked += 1;
    }
    assert!(checked > 0, "no fixtures in {}", dir.display());
}

/// `state` with the option whose tag byte is at `tag` set, `payload` after it.
fn set_option(state: &[u8], tag: usize, payload: &[u8]) -> Vec<u8> {
    assert_eq!(state[tag], 0, "the fixture's tag at {tag} is clear");
    let mut s = state.to_vec();
    s[tag] = 1;
    s.splice(tag + 1..tag + 1, payload.iter().copied());
    s
}

#[test]
fn a_v5_to_v35_stream_with_its_optional_slots_set_loads_and_lines_up() {
    // Span A of v5-v35 ends with: the CGB write on its way, `opt<2>` a DMG
    // write on line 153 (value, half-dots left), the mode byte, `opt<3>` the
    // line and dot of a double-speed write that dropped the LYC enable, seven
    // bytes, then SCY to OCPS and the palette RAM (`docs/rederivation/
    // stat-irq.md`, frozen layouts). The tags sit 24 and 22 bytes before the
    // palettes; these builds wrote both clear, so they are set here.
    let dir = Path::new(FIXTURES).join("stat");
    let scenarios = stat::scenarios();
    for name in [
        "v18-ff41_pending",
        "v27-lcdoff_nomatch",
        "v30-lcdoff_match",
        "v35-lcdoff_nomatch",
        "v35-hblank_ds",
    ] {
        let path = dir.join(format!("{name}.slz"));
        let txt = std::fs::read_to_string(path.with_extension("txt")).unwrap();
        let sc = scenarios
            .iter()
            .find(|s| s.name == value(&txt, "scenario"))
            .unwrap();
        let state = unpack(&std::fs::read(&path).unwrap());
        let pal: usize = value(&txt, "pal_at").parse().unwrap();
        let io = value(&txt, "io_ff00");
        let io = |port: usize| u8::from_str_radix(&io[port * 2..port * 2 + 2], 16).unwrap();
        assert_eq!(state[pal - 14], io(0x42), "{name}: SCY 14 bytes before");
        let load = |bytes: &[u8]| {
            let mut gb = GameBoy::new(sc.model, (sc.rom)()).unwrap();
            gb.load_state(bytes)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            gb
        };
        let base = load(&state).save_state();
        // The drop marker: nothing of it is kept.
        let marked = set_option(&state, pal - 22, &[0x99, 0x23, 0x01]);
        assert!(load(&marked).save_state() == base, "{name}: opt<3>");
        if value(&txt, "scenario") == "ff41_pending" {
            continue; // a DMG write and a CGB write on its way never meet
        }
        // The line-153 DMG write lands at once: FF41 and the line take it.
        let stat_en = io(0x41) & 0x78;
        let same = set_option(&marked, pal - 24, &[stat_en, 2]);
        assert!(
            load(&same).save_state() == base,
            "{name}: opt<2>, same value"
        );
        let other = set_option(&marked, pal - 24, &[stat_en ^ 0x40, 2]);
        let gb = load(&other);
        assert_eq!(gb.debug_read(0xFF41) & 0x78, stat_en ^ 0x40, "{name}");
        for port in [0x40, 0x42, 0x43, 0x45, 0x47, 0x48, 0x49, 0x4A, 0x4B] {
            let read = gb.debug_read(0xFF00 | port as u16);
            assert_eq!(read, io(port), "{name}: opt<2>, FF{port:02X}");
        }
    }
}

#[test]
fn fixtures_cover_every_older_version() {
    let have: Vec<(u16, Model)> = fixtures().iter().map(|f| (f.version, f.model)).collect();
    for v in 1..current_version() {
        for model in [Model::Dmg, Model::Cgb] {
            assert!(
                have.contains(&(v, model)),
                "no {model:?} fixture for v{v}: add its line to regen.sh and run it"
            );
        }
    }
}

#[test]
fn fields_an_old_state_lacks_take_a_fresh_machines_values() {
    // The same old state into a fresh machine and into one that has run on:
    // whatever the stream lacks must come out the same, never left over from
    // the machine it was loaded into.
    for f in fixtures() {
        let mut fresh = machine(f.model);
        let mut busy = machine(f.model);
        for _ in 0..3 {
            busy.run_frame();
        }
        for _ in 0..777 {
            busy.step();
        }
        fresh.load_state(&f.state).unwrap();
        busy.load_state(&f.state).unwrap();
        assert!(
            fresh.save_state() == busy.save_state(),
            "{}: the loaded machine kept some of its own state",
            f.name
        );
    }
}

#[test]
fn migration_is_reported_and_the_current_version_is_not() {
    let current = machine(Model::Dmg).save_state();
    assert_eq!(GameBoy::state_migrated_from(&current), None);
    for f in fixtures() {
        assert_eq!(
            GameBoy::state_migrated_from(&f.state),
            Some(f.version),
            "{}",
            f.name
        );
    }
}

#[test]
fn versions_past_the_current_one_and_zero_are_rejected() {
    let mut gb = machine(Model::Dmg);
    let mut state = gb.save_state();
    for v in [0, current_version() + 1] {
        state[4..6].copy_from_slice(&u16::to_le_bytes(v));
        assert_eq!(gb.load_state(&state), Err(StateError::BadVersion), "v{v}");
    }
}

#[test]
fn an_old_state_that_does_not_end_where_its_layout_does_is_rejected() {
    let f = load_fixture(&Path::new(FIXTURES).join("v05-dmg.slz"));
    let mut gb = machine(Model::Dmg);
    let mut longer = f.state.clone();
    longer.push(0);
    assert_eq!(gb.load_state(&longer), Err(StateError::Truncated));
    let shorter = &f.state[..f.state.len() - 1];
    assert_eq!(gb.load_state(shorter), Err(StateError::Truncated));
}

#[test]
fn an_old_sgb_state_loads_only_into_an_sgb_machine() {
    for f in fixtures().iter().filter(|f| f.model == Model::Sgb) {
        let mut dmg = machine(Model::Dmg);
        assert_eq!(
            dmg.load_state(&f.state),
            Err(StateError::ModelMismatch),
            "{} into a DMG",
            f.name
        );
    }
    for f in fixtures()
        .iter()
        .filter(|f| f.model == Model::Dmg && f.version >= 4)
    {
        let mut sgb = machine(Model::Sgb);
        assert_eq!(
            sgb.load_state(&f.state),
            Err(StateError::ModelMismatch),
            "{} into an SGB",
            f.name
        );
    }
}

/// A 32 KiB ROM: `EI`, `IE = STAT|VBlank`, `pad` NOPs, then an IF write, 8
/// NOPs, an FF41 write, 8 NOPs and a spin. Every NOP is one M-cycle, so a step
/// is one M-cycle after each write.
fn write_rom(pad: usize) -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x40..0x42].copy_from_slice(&[0x04, 0xD9]); // INC B; RETI
    rom[0x48..0x4A].copy_from_slice(&[0x04, 0xD9]);
    let mut code = vec![0xFB, 0x3E, 0x03, 0xE0, 0xFF]; // EI; LD A,3; LDH (FF),A
    code.extend(std::iter::repeat_n(0x00, pad));
    code.extend([0x3E, 0x02, 0xE0, 0x0F]); // LD A,2; LDH (FF0F),A
    code.extend(std::iter::repeat_n(0x00, 8));
    code.extend([0x3E, 0x68, 0xE0, 0x41]); // LD A,$68; LDH (FF41),A
    code.extend(std::iter::repeat_n(0x00, 8));
    code.extend([0x18, 0xFE]); // JR $
    rom[0x100..0x100 + code.len()].copy_from_slice(&code);
    rom
}

/// A write to FF0F or FF41 that has not landed yet when the state is saved
/// must land the same way after the load: save after every step from the
/// first write to the end of the program's NOPs, load into a fresh machine
/// and run both on a frame.
#[test]
fn a_pending_ff0f_or_ff41_write_survives_save_and_load() {
    for model in [Model::Dmg, Model::Cgb] {
        for pad in [0, 1, 2, 3, 37, 101] {
            let rom = write_rom(pad);
            // EI, LD, LDH, pad NOPs, LD A, LDH: the first write has run.
            let first = 5 + pad;
            let last = first + 2 + 8 + 2 + 8;
            let mut gb = GameBoy::new(model, rom.clone()).unwrap();
            for _ in 0..first {
                gb.step();
            }
            for step in first..=last {
                let mut resumed = GameBoy::new(model, rom.clone()).unwrap();
                resumed.load_state(&gb.save_state()).unwrap();
                let mut straight = GameBoy::new(model, rom.clone()).unwrap();
                for _ in 0..step {
                    straight.step();
                }
                for _ in 0..2 {
                    straight.run_frame();
                    resumed.run_frame();
                }
                let at = format!("{model:?} pad {pad} step {step}");
                assert_eq!(
                    straight.debug_read(0xFF0F),
                    resumed.debug_read(0xFF0F),
                    "{at}: IF"
                );
                assert!(straight.frame() == resumed.frame(), "{at}: framebuffer");
                assert!(straight.save_state() == resumed.save_state(), "{at}: state");
                gb.step();
            }
        }
    }
}
