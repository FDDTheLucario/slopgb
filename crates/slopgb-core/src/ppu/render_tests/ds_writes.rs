// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Mid-line rendering-register writes under the derived line clock, double
//! speed first (docs/hardware-state/line-start-timeline.md, "Render-register
//! writes"). A write is named by the sample instant `p` of its M-cycle; the
//! PPU is at dot `p - 1` when a double-speed M-cycle ends.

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
fn ds_write(ppu: &mut Ppu, line: u8, p: u16, addr: u16, value: u8) {
    run_to(ppu, line, p - 3);
    let dots = ppu.stage_write_dots(addr, true);
    ppu.stage_write(addr, value, dots);
    for _ in 0..4 {
        ppu.tick_half();
    }
    assert_eq!(ppu.dot, p - 1);
    ppu.write(addr, value);
}

/// Run the line's mode 3 out on the half-dot clock the machine drives (a
/// staged write lands on a half-dot).
fn finish_ds(ppu: &mut Ppu) {
    while !ppu.line_render_done || ppu.render.active {
        ppu.tick_half();
        ppu.tick_half();
    }
}

fn line_px(p: &Ppu, line: u8) -> Vec<u32> {
    (0..crate::SCREEN_W)
        .map(|x| px(p, usize::from(line), x))
        .collect()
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
        ds_write(&mut p, line, p_w, 0xFF42, 0x90 - line);
        finish_ds(&mut p);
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
        ds_write(&mut p, line, p_w, 0xFF4B, 0xFF);
        finish_ds(&mut p);
        let l = usize::from(line);
        assert_eq!(px(&p, l - 1, 80), BLACK, "the line before shows the window");
        assert_eq!(px(&p, l, 80), want, "write at p={p_w}");
    }
}

/// gambatte `sprites/late_sizechange{,_sp00,_sp01,_sp39}_ds_{1,2}` and
/// `late_sizechange2_sp{00,01,39}_ds_{1,2}` [cgb04c]: OAM entry `n`'s height
/// compare takes an LCDC.2 write sampled at `p = 3 + 2n` and misses one at
/// `p = 5 + 2n`, shrinking or growing.
#[test]
fn ds_obj_size_write_reaches_entry_n_when_sampled_by_p_3_plus_2n() {
    let line = 10u8;
    for slot in [0u8, 1, 39] {
        let n = u16::from(slot);
        for (from, to, p_w, selected) in [
            (0x97u8, 0x93u8, 3 + 2 * n, false),
            (0x97, 0x93, 5 + 2 * n, true),
            (0x93, 0x97, 3 + 2 * n, true),
            (0x93, 0x97, 5 + 2 * n, false),
        ] {
            let mut p = cgb_ds(from);
            // Rows 0-15 when 16 pixels tall: on `line` only as a tall object.
            sprite(&mut p, slot, 16, 40, 0, 0);
            ds_write(&mut p, line, p_w, 0xFF40, to);
            run_to(&mut p, line, 100);
            assert_eq!(
                p.render.n_sprites == 1,
                selected,
                "entry {slot}: {from:02X} -> {to:02X} at p={p_w}"
            );
        }
    }
}

/// gambatte `sprites/late_disable_ds_1`, `sprites/enable/late_disable_ds_
/// {3,4}`, `oamdma/late_sp39x_4` [cgb04c]: a CGB fetches a line's objects
/// with LCDC.1 clear — mode 3 is as long as with it set — and only their
/// pixels are hidden.
#[test]
fn cgb_fetches_objects_with_lcdc1_clear() {
    for ds in [false, true] {
        let run = |lcdc: u8, with_obj: bool| {
            let mut p = cgb_on(lcdc);
            p.set_line_clock(LineClock::Derived);
            p.ds = ds;
            set_tile_row(&mut p, 0, 0, 0, 0xFF, 0xFF);
            if with_obj {
                sprite(&mut p, 0, 19, 40, 0, 0); // row 0 on line 3
            }
            let end = render_line(&mut p, 3);
            (end, px(&p, 3, 33))
        };
        let (bare, _) = run(0x91, false);
        let (on, on_px) = run(0x93, true);
        let (off, off_px) = run(0x91, true);
        assert!(on > bare, "ds={ds}: the object lengthens mode 3");
        assert_eq!(off, on, "ds={ds}: LCDC.1 clear, same mode-3 length");
        assert_eq!(on_px, BLACK, "ds={ds}: object pixel shown");
        assert_eq!(off_px, CGB_WHITE, "ds={ds}: object pixel hidden");
    }
}

/// Line 0 renders like any other line. With the fine scroll rewritten behind
/// the comparator's count (SCX 3 → `$60` sampled at `p = 89`) the first tile
/// shifts out whole and the map column is held back one, on line 0 too:
/// gambatte `scx_during_m3/scx_0360c0/scx_during_m3_ds_2` [cgb04c] shows on
/// line 0 what `_ds_3` shows on the others.
#[test]
fn ds_line_0_holds_the_map_column_like_every_line() {
    let row = |line: u8| {
        let mut p = cgb_ds(0x91);
        for r in 0..8 {
            set_tile_row(&mut p, 0, 1, r, 0xFF, 0xFF);
        }
        for col in (0..32).step_by(2) {
            set_map(&mut p, 0x1800, 0, col, 1);
        }
        p.write(0xFF43, 0xC0);
        // Into the second frame: the first line after the LCD-on is its own.
        run_to(&mut p, 100, 0);
        ds_write(&mut p, line, 25, 0xFF43, 0x03);
        ds_write(&mut p, line, 89, 0xFF43, 0x60);
        finish_ds(&mut p);
        line_px(&p, line)
    };
    assert_eq!(row(0), row(5));
}
