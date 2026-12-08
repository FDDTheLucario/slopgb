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

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/savestate_fixtures");
/// Old-version states saved where the acknowledge / HALT / STOP block holds
/// live values: `v<NN>-<model>-<point>.{slz,txt}`, recorded like the others.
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

/// One recorded fixture: `v<NN>[f]-<model>[-<point>].slz` and its `.txt`
/// summary.
struct Fixture {
    name: String,
    /// The save point: the name without its version.
    point: String,
    version: u16,
    model: Model,
    state: Vec<u8>,
    summary: String,
}

fn fixtures() -> Vec<Fixture> {
    fixtures_in(Path::new(FIXTURES))
}

fn fixtures_in(dir: &Path) -> Vec<Fixture> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("fixture dir")
        .map(|e| e.expect("fixture entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "slz"))
        .collect();
    paths.sort();
    paths.iter().map(|p| load_fixture(p)).collect()
}

fn load_fixture(path: &Path) -> Fixture {
    let name = path.file_stem().unwrap().to_str().unwrap().to_string();
    let (tag, point) = name.split_once('-').expect("v<NN>-<model>");
    let model = point.split('-').next().unwrap();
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
        point: point.to_string(),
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

#[test]
fn irq_block_fixtures_restore_and_agree_per_save_point() {
    // Absent until the old layouts' discriminating fixtures are recorded.
    if !Path::new(IRQ_FIXTURES).is_dir() {
        eprintln!("skip: no {IRQ_FIXTURES}");
        return;
    }
    let all = fixtures_in(Path::new(IRQ_FIXTURES));
    for f in &all {
        let want = all
            .iter()
            .filter(|g| g.point == f.point)
            .max_by_key(|g| g.version)
            .unwrap();
        let (gb, want) = (load_and_run(f, 30), load_and_run(want, 30));
        assert!(gb.frame() == want.frame(), "{}: frame 30 frames on", f.name);
        assert_eq!(gb.cpu_regs(), want.cpu_regs(), "{}: registers", f.name);
        assert_eq!(gb.cycles(), want.cycles(), "{}: cycles", f.name);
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
