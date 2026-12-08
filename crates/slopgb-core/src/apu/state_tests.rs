// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The v1-v30 channel block against the recorded fixtures
//! (`tests/savestate_fixtures`): each loads consuming exactly its layout's
//! bytes, and the APU's registers and wave RAM then read what the block
//! holds (docs/rederivation/apu.md §Frozen save-state layout, v1-v30).

use std::cell::Cell;

use crate::{GameBoy, Model};

thread_local! {
    /// The reader's remaining bytes before and after the last old channel
    /// block read.
    pub(super) static CHANNEL_BLOCK: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/savestate_fixtures");

/// `mkstate.rs`'s packing undone: `0, len, bytes` is a literal run, `1, len,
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
    let mut out: Vec<u8> = Vec::new();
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

/// The fixtures' program (`tests/savestate_fixtures/fixture.rs`).
#[allow(dead_code)]
mod fixture {
    use crate as slopgb_core;
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/savestate_fixtures/fixture.rs"
    ));
}

/// The block's layout sizes for `version`: one pulse channel, the noise
/// channel, the trailer (to its edge tag).
fn layout(version: u16) -> (usize, usize, usize) {
    match version {
        ..=17 => (40, 32, 9),
        18..=21 => (40, 32, 11),
        _ => (42, 29, 11),
    }
}

/// What the registers read, decoded from the block (`b`, starting at the
/// power flag) as the frozen layout lays it out.
fn expected_reads(b: &[u8], version: u16) -> Vec<(u16, u8)> {
    let (p, n, _) = layout(version);
    let p1 = &b[1..=p];
    let p2 = &b[1 + p..=2 * p];
    let w = &b[1 + 2 * p..1 + 2 * p + 37];
    let nz = &b[1 + 2 * p + 37..1 + 2 * p + 37 + n];
    let t = &b[1 + 2 * p + 37 + n..];
    let env = |e: &[u8]| e[0] << 4 | e[1] << 3 | e[2];
    let len_en = |l: &[u8]| l[4] << 6;
    let sweep = &p1[p - 15..];
    let on = u8::from(b[0] != 0);
    vec![
        (0xFF10, 0x80 | sweep[0] << 4 | sweep[1] << 3 | sweep[2]),
        (0xFF11, p1[2] << 6 | 0x3F),
        (0xFF12, env(&p1[10..])),
        (0xFF14, len_en(&p1[5..]) | 0xBF),
        (0xFF16, p2[2] << 6 | 0x3F),
        (0xFF17, env(&p2[10..])),
        (0xFF19, len_en(&p2[5..]) | 0xBF),
        (0xFF1A, w[2] << 7 | 0x7F),
        (0xFF1C, w[3] << 5 | 0x9F),
        (0xFF1E, len_en(&w[6..]) | 0xBF),
        (0xFF21, env(&nz[7..])),
        (0xFF22, nz[15] << 4 | nz[16] << 3 | nz[17]),
        (0xFF23, len_en(&nz[2..]) | 0xBF),
        (0xFF24, t[0]),
        (0xFF25, t[1]),
        (
            0xFF26,
            on << 7
                | 0x70
                | (nz[0] & on) << 3
                | (w[1] & on) << 2
                | (p2[0] & on) << 1
                | (p1[0] & on),
        ),
    ]
}

#[test]
fn every_v1_to_v30_fixture_reads_back_its_channel_block() {
    let mut seen = 0;
    for entry in std::fs::read_dir(FIXTURES).expect("fixture dir") {
        let path = entry.expect("fixture entry").path();
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        if path.extension().is_none_or(|e| e != "slz") {
            continue;
        }
        let version: u16 = name[1..3].parse().expect("v<NN>");
        if version > 30 {
            continue;
        }
        let model = match name.rsplit('-').next() {
            Some("dmg") => Model::Dmg,
            Some("cgb") => Model::Cgb,
            Some("sgb") => Model::Sgb,
            m => panic!("{name}: model {m:?}"),
        };
        let state = unpack(&std::fs::read(&path).unwrap());
        let mut gb = GameBoy::new(model, fixture::fixture_rom()).unwrap();
        gb.load_state(&state)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let (before, after) = CHANNEL_BLOCK.get();
        let block = &state[state.len() - before..state.len() - after];
        let (p, n, t) = layout(version);
        let tag = if version >= 18 {
            block[1 + 2 * p + 37 + n + t - 1]
        } else {
            0
        };
        assert_eq!(
            block.len(),
            1 + 2 * p + 37 + n + t + usize::from(tag != 0),
            "{name}: the block's bytes"
        );
        for (addr, want) in expected_reads(block, version) {
            assert_eq!(gb.debug_read(addr), want, "{name}: {addr:04X}");
        }
        let w = &block[1 + 2 * p..];
        assert_eq!(gb.wave_ram(), w[17..33], "{name}: wave RAM");
        seen += 1;
    }
    assert!(seen >= 60, "{seen} v1-v30 fixtures");
}

/// The fixture `name`'s state and its machine loaded from it, with the old
/// channel block's span in the stream.
fn load(name: &str, model: Model) -> (Vec<u8>, GameBoy, std::ops::Range<usize>) {
    let path = std::path::Path::new(FIXTURES).join(format!("{name}.slz"));
    let state = unpack(&std::fs::read(path).unwrap());
    let mut gb = GameBoy::new(model, fixture::fixture_rom()).unwrap();
    gb.load_state(&state).unwrap();
    let (before, after) = CHANNEL_BLOCK.get();
    let span = state.len() - before..state.len() - after;
    (state, gb, span)
}

#[test]
fn a_pending_sequencer_edge_is_read_with_its_offset_and_taken_at_load() {
    // From v18 the trailer's edge tag (its last byte) is followed by an i8
    // offset when it is not 0: a state saved in the machine cycle after a
    // fall holds the fall still to act.
    for name in ["v18-cgb", "v30-dmg", "v36-cgb"] {
        let model = if name.ends_with("dmg") {
            Model::Dmg
        } else {
            Model::Cgb
        };
        let (mut state, plain, span) = load(name, model);
        assert_eq!(state[span.end - 1], 0, "{name}: the fixture holds no edge");
        state[span.end - 1] = 1;
        state.insert(span.end, 0xFE);
        let mut gb = GameBoy::new(model, fixture::fixture_rom()).unwrap();
        gb.load_state(&state)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let step = |gb: &GameBoy| gb.bus.apu().div_step();
        assert_eq!(step(&gb), (step(&plain) + 1) & 7, "{name}: the fall acted");
        assert_eq!(gb.cycles(), plain.cycles(), "{name}: the stream after it");
    }
}
