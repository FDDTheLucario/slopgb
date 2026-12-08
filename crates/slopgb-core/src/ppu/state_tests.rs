// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The PPU field v29 re-meant, and the current layout.

use super::*;
use crate::stat_update::StatUpdate;

/// Up to v28 an LCD switched off on a LY = LYC match with the LYC source
/// enabled kept the match in `cmp` alone; the reader applies it through
/// [`Ppu::derived_lcd_off`], which moves it onto the latch and the STAT line.
#[test]
fn an_lcd_off_match_lands_on_the_latch_and_the_stat_line() {
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = Ppu::new(model);
        p.enabled = false;
        p.stat_en = STAT_SRC_LYC;
        p.lyc_interrupt_line = false;
        p.stat_update = StatUpdate::new();
        p.derived_lcd_off(true);
        assert!(p.lyc_interrupt_line, "{model:?}: the held match");
        assert!(p.stat_update.line(), "{model:?}: the STAT line sees it");
        assert_ne!(p.read(0xFF41) & 0x04, 0, "{model:?}: FF41 still shows it");
    }
}

/// A v39 block round-trips at v39 and reads whole; a v38 one carries one
/// more byte, the VRAM DMA engine's retired PPU byte.
#[test]
fn the_current_block_round_trips() {
    for model in [Model::Dmg, Model::Cgb] {
        let mut w = Writer::new();
        Ppu::new(model).write_state(&mut w);
        let bytes = w.into_vec();
        let mut p = Ppu::new(model);
        let mut r = Reader::new(&bytes);
        r.set_version(39);
        p.read_state(&mut r).unwrap();
        assert_eq!(r.remaining(), 0, "{model:?}: the whole block is read");
    }
}
