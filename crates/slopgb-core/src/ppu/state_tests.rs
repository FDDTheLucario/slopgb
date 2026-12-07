// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The PPU field v29 re-meant. Its layout has not changed since v25, so
//! today's bytes read as a v28 stream are a v28 stream.

use super::*;
use crate::stat_update::StatUpdate;

/// What v28 stored for an LCD switched off on a LY = LYC match with the LYC
/// source enabled: the match in `cmp`, the latch and the STAT line low.
/// `cmp` is retired, so its byte is found next to `frame_skip`'s.
fn v28_lcd_off(model: Model) -> Vec<u8> {
    let state = |frame_skip: bool| {
        let mut p = Ppu::new(model);
        p.enabled = false;
        p.frame_skip = frame_skip;
        p.stat_en = STAT_SRC_LYC;
        p.lyc_interrupt_line = false;
        p.stat_update = StatUpdate::new();
        let mut w = Writer::new();
        p.write_state(&mut w);
        w.into_vec()
    };
    let mut bytes = state(false);
    let skip = state(true);
    let at = (0..bytes.len()).find(|&i| bytes[i] != skip[i]).unwrap();
    bytes[at + 1] = 1;
    bytes
}

fn read_as(bytes: &[u8], model: Model, version: u16) -> Ppu {
    let mut p = Ppu::new(model);
    let mut r = Reader::new(bytes);
    r.set_version(version);
    p.read_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "v{version} reads the whole PPU block");
    p
}

#[test]
fn a_v28_lcd_off_match_moves_onto_the_latch_and_the_stat_line() {
    for model in [Model::Dmg, Model::Cgb] {
        let bytes = v28_lcd_off(model);
        let p = read_as(&bytes, model, 28);
        assert!(p.lyc_interrupt_line, "{model:?}: the held match");
        assert!(p.stat_update.line(), "{model:?}: the STAT line sees it");
        assert_ne!(p.read(0xFF41) & 0x04, 0, "{model:?}: FF41 still shows it");
    }
}

#[test]
fn v29_keeps_the_stored_lcd_off_latch() {
    let bytes = v28_lcd_off(Model::Dmg);
    let p = read_as(&bytes, Model::Dmg, 29);
    assert!(!p.lyc_interrupt_line);
    assert!(!p.stat_update.line());
}
