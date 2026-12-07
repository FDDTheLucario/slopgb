// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// Records one save-state fixture: `regen.sh` copies this file and `fixture.rs`
// into a historical tree as an example and runs it there. It runs the fixture
// ROM to the save point, then writes `<out>.slz`, the state packed by `pack`,
// and `<out>.txt`, the summary the migration test compares after loading.

use slopgb_core::{GameBoy, Model};

include!("fixture.rs");

/// Pack `data` as a token stream the migration test's `unpack` reverses: `0,
/// len, bytes` copies `len` literal bytes; `1, len, dist` repeats `len` bytes
/// from `dist` back. Lengths and distances are LEB128. A state is mostly zero
/// RAM and repeated pixels, so this takes ~220 KB to a few KB.
fn pack(data: &[u8]) -> Vec<u8> {
    fn varint(out: &mut Vec<u8>, mut v: usize) {
        while v >= 0x80 {
            out.push((v as u8 & 0x7F) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    fn literals(out: &mut Vec<u8>, lits: &mut Vec<u8>) {
        if !lits.is_empty() {
            out.push(0);
            varint(out, lits.len());
            out.append(lits);
        }
    }
    let mut out = Vec::new();
    let mut lits = Vec::new();
    let mut seen: std::collections::HashMap<&[u8], Vec<usize>> = Default::default();
    let mut i = 0;
    while i < data.len() {
        let key = data.get(i..i + 4);
        let (mut len, mut dist) = (0, 0);
        for &j in key.and_then(|k| seen.get(k)).into_iter().flatten().rev().take(16) {
            let n = (0..data.len() - i).take_while(|&n| data[j + n] == data[i + n]).count();
            if n > len {
                (len, dist) = (n, i - j);
            }
        }
        let step = if len >= 4 { len } else { 1 };
        for k in i..(i + step).min(data.len().saturating_sub(3)) {
            seen.entry(&data[k..k + 4]).or_default().push(k);
        }
        if len >= 4 {
            literals(&mut out, &mut lits);
            out.push(1);
            varint(&mut out, len);
            varint(&mut out, dist);
        } else {
            lits.push(data[i]);
        }
        i += step;
    }
    literals(&mut out, &mut lits);
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let model = match args[1].as_str() {
        "dmg" => Model::Dmg,
        "cgb" => Model::Cgb,
        "sgb" => Model::Sgb,
        m => panic!("unknown model {m}"),
    };
    let out = &args[2];
    let mut gb = GameBoy::new(model, fixture_rom()).expect("fixture ROM loads");
    run_to_save_point(&mut gb);
    // v1 and v2 serialized the pending audio output; keep it out of the fixture.
    gb.drain_audio(&mut Vec::new());
    gb.drain_audio_raw(&mut Vec::new());
    std::fs::write(format!("{out}.slz"), pack(&gb.save_state())).expect("write state");
    std::fs::write(format!("{out}.txt"), summary(&gb)).expect("write summary");
}
