// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The window save-state fixtures (`tests/savestate_fixtures/window/`, its
//! README): states old builds saved where their window bytes matter, each
//! loaded here and run on, against what the old build recorded.
//!
//! Every fixture must load, migrate from its version and read back its
//! registers. From v16 the continuation is asserted where this engine, run
//! natively from power-on to the save point, already continues as the old
//! build did; elsewhere the old engine differs on its own and the fixture
//! checks no reader, so it is only reported. v1-v15 are reported too: their
//! streams lack PPU fields outside the window that later versions added
//! (`docs/rederivation/ppu-window.md`, "Frozen save-state layouts (old
//! versions)", "Checked").

use std::path::{Path, PathBuf};

include!("savestate_fixtures/window/fixture.rs");

const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/savestate_fixtures/window"
);

/// Reverse `mkstate.rs`'s `pack` (as `tests/savestate_migration.rs` does).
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

/// `key=value` of the summary's first lines.
fn field<'a>(summary: &'a str, key: &str) -> &'a str {
    summary
        .split_whitespace()
        .find_map(|w| w.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
        .unwrap_or_else(|| panic!("no {key}= in the summary"))
}

/// The recorded continuation lines.
fn recorded(summary: &str) -> String {
    summary
        .lines()
        .filter(|l| !l.starts_with("steps="))
        .filter(|l| ["steps", "frame", "end"].iter().any(|p| l.starts_with(p)))
        .map(|l| format!("{l}\n"))
        .collect()
}

fn hex_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

fn summaries() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(DIR)
        .expect("the window fixture dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    paths.sort();
    paths
}

/// One fixture: `Ok(true)` when it continues as recorded, `Ok(false)` when
/// it does not but is no check of the reader (see the module doc), `Err`
/// otherwise.
fn check(path: &Path) -> Result<bool, String> {
    let summary = std::fs::read_to_string(path).expect("summary");
    let name = field(&summary, "scenario");
    let scenario = scenarios()
        .into_iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("unknown scenario {name}"));
    let version: u16 = field(&summary, "version").parse().expect("version");
    let state = unpack(&std::fs::read(path.with_extension("slz")).expect("state"));
    let want = recorded(&summary);
    let cont: u32 = field(&summary, "cont_steps").parse().expect("cont_steps");

    let mut gb = GameBoy::new(scenario.model, (scenario.rom)()).expect("cartridge");
    gb.load_state(&state).map_err(|e| format!("load: {e:?}"))?;
    if GameBoy::state_migrated_from(&state) != Some(version) {
        return Err(format!("not migrated from v{version}"));
    }
    let io = hex_bytes(field(&summary, "io_ff00"));
    for a in [0x40u16, 0x42, 0x43, 0x45, 0x47, 0x48, 0x49, 0x4B] {
        let got = gb.debug_read(0xFF00 + a);
        if got != io[usize::from(a)] {
            return Err(format!(
                "FF{a:02X} reads {got:02X}, saved {:02X}",
                io[usize::from(a)]
            ));
        }
    }
    let loaded = continuation(&mut gb, cont);
    if loaded == want {
        return Ok(true);
    }
    let steps: u64 = field(&summary, "steps").parse().expect("steps");
    let mut native = GameBoy::new(scenario.model, (scenario.rom)()).expect("cartridge");
    for _ in 0..steps {
        native.step();
    }
    if continuation(&mut native, cont) == want && version >= 16 {
        Err("continues unlike the old build, which this engine matches natively".into())
    } else {
        Ok(false)
    }
}

#[test]
fn window_fixtures_load_and_continue() {
    let mut failed = Vec::new();
    let mut engine_differs = Vec::new();
    for path in summaries() {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        match check(&path) {
            Ok(true) => {}
            Ok(false) => engine_differs.push(name),
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    eprintln!(
        "{} fixture(s) not checked (the engine differs natively, or v1-v15): {}",
        engine_differs.len(),
        engine_differs.join(" ")
    );
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
