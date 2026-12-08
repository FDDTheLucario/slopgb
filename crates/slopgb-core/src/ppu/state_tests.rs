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

/// The current block round-trips at the current version and reads whole.
/// (The v36-v39 block, two bytes longer, and v38's, one more still with the
/// VRAM DMA engine's retired PPU byte, are pinned by the `v36` to `v39`
/// fixtures of `tests/savestate_migration.rs`.)
#[test]
fn the_current_block_round_trips() {
    for model in [Model::Dmg, Model::Cgb] {
        let mut ppu = Ppu::new(model);
        ppu.lcd_half_dots = 6;
        let mut w = Writer::new();
        ppu.write_state(&mut w);
        let bytes = w.into_vec();
        let mut p = Ppu::new(model);
        let mut r = Reader::new(&bytes);
        r.set_version(crate::STATE_VERSION);
        p.read_state(&mut r).unwrap();
        assert_eq!(r.remaining(), 0, "{model:?}: the whole block is read");
        assert_eq!(p.lcd_half_dots, 6, "{model:?}: the LCD half-dot count");
    }
}
