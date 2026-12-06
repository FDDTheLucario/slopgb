// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Double-speed mid-mode-3 register writes under the derived line clock
//! (docs/hardware-state/line-start-timeline.md, "Render-register writes").
//! A write is named by the sample instant `p` of its M-cycle; the PPU is at
//! dot `p - 1` when a double-speed M-cycle ends.

use super::*;
use crate::debug::LineClock;

/// A CGB in double speed on the derived clock, LCD on with `lcdc`.
fn cgb_ds(lcdc: u8) -> Ppu {
    let mut p = cgb_on(lcdc);
    p.set_line_clock(LineClock::Derived);
    p.ds = true;
    p
}

/// One double-speed write M-cycle sampled at `p` of `line`.
fn ds_write_at(ppu: &mut Ppu, line: u8, p: u16, addr: u16, value: u8) {
    run_to(ppu, line, p - 3);
    let dots = ppu.stage_write_dots(addr, true);
    ppu.stage_write(addr, value, dots);
    for _ in 0..4 {
        ppu.tick_half();
    }
    assert_eq!(ppu.dot, p - 1);
    ppu.write(addr, value);
    // The staged write lands on a half-dot, so the rest of the line runs on
    // the half-dot clock the machine drives.
    while !ppu.line_render_done || ppu.render.active {
        ppu.tick_half();
    }
}

/// Map row 18 holds a tile whose top row is colour 3; every other tile is
/// blank. An SCY of `0x90 - line` shows that row on `line`.
fn scy_scene() -> Ppu {
    let mut p = cgb_ds(0x91);
    set_tile_row(&mut p, 0, 1, 0, 0xFF, 0xFF);
    for col in 0..32 {
        set_map(&mut p, 0x1800, 18, col, 1);
    }
    p
}

/// gambatte `scy/scy_during_m3_ds_{2,3}` and `_{6,7}` [cgb04c]: tile `n`'s
/// map read takes an SCY write sampled at `p = 87 + 8n` and misses one at
/// `p = 89 + 8n` — the first tile like every other.
#[test]
fn ds_scy_write_reaches_tile_n_when_sampled_by_p_87_plus_8n() {
    let line = 5u8;
    for (p_w, tile0, tile1) in [
        (87, BLACK, BLACK),
        (89, CGB_WHITE, BLACK),
        (95, CGB_WHITE, BLACK),
        (97, CGB_WHITE, CGB_WHITE),
    ] {
        let mut p = scy_scene();
        ds_write_at(&mut p, line, p_w, 0xFF42, 0x90 - line);
        let l = usize::from(line);
        assert_eq!(px(&p, l, 0), tile0, "write at p={p_w}: tile 0");
        assert_eq!(px(&p, l, 8), tile1, "write at p={p_w}: tile 1");
        assert_eq!(px(&p, l, 16), BLACK, "write at p={p_w}: tile 2");
    }
}

/// gambatte `window/late_wx_ds_{1,2}`, `window/on_screen/late_wx_ds_{1,2}`
/// [cgb04c]: with WX = 7 a rewrite sampled at `p = 93` is in time to stop
/// the window starting, one at `p = 95` is not.
#[test]
fn ds_wx_write_stops_the_wx7_window_when_sampled_by_p_93() {
    let line = 5u8;
    for (p_w, want) in [(93, CGB_WHITE), (95, BLACK)] {
        let mut p = cgb_on(0x00);
        p.set_line_clock(LineClock::Derived);
        p.ds = true;
        // Window map ($9C00) all tile 1, solid colour 3; BG blank.
        for row in 0..8 {
            set_tile_row(&mut p, 0, 1, row, 0xFF, 0xFF);
        }
        for i in 0..0x400 {
            p.vram[0x1C00 + i] = 1;
        }
        p.write(0xFF4A, 0);
        p.write(0xFF4B, 7);
        p.write(0xFF40, 0xF1);
        ds_write_at(&mut p, line, p_w, 0xFF4B, 0xFF);
        let l = usize::from(line);
        assert_eq!(px(&p, l - 1, 80), BLACK, "the line before shows the window");
        assert_eq!(px(&p, l, 80), want, "write at p={p_w}");
    }
}
