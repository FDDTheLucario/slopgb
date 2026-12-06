// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! CGB single-speed fetch sequencing against SameBoy's T-cycle model: the
//! object fetch cost, each fetch step's address-forming dot, and the dots the
//! pixel pipeline sees mid-mode-3 register writes.

use super::super::{LCDC_BG_MAP, LCDC_TILE_DATA};
use super::*;

/// Every object fetch costs 6 dots on CGB-C too, the line's first included: a
/// sprite at OAM X 8 waits 5 dots for the BG fetcher to reach its high-plane
/// read and 6 more for its own fetch, so pixel 0 pops on dot 108 (SameBoy
/// display.c:1989-2047; traced on gambatte `bgtiledata_spx08_1` [Cgb] line 0,
/// object fetch at cfl 97-107, pixel 0 at 108). The mode-0 flip stays at 264.
#[test]
fn cgb_first_object_fetch_costs_six_dots() {
    let mut p = cgb_on(0x93);
    sprite(&mut p, 0, 19, 8, 0, 0);
    run_to(&mut p, 3, 107);
    assert_eq!(p.render.lx, 0, "pixel 0 still held on dot 107");
    run_to(&mut p, 3, 108);
    assert_eq!(p.render.lx, 1, "pixel 0 pops on dot 108");
    assert_eq!(finish_line(&mut p), 264);
}

/// Pixels 8-15 of line 3 after the fetcher's render view takes `lcdc` at the
/// end of dot `dot`. The tile fetched for them runs its tile-number step on
/// dots 97-98, low plane 99-100 and high plane 101-102.
fn tile_1_after(start: u8, lcdc: u8, dot: u16, vram: impl Fn(&mut Ppu)) -> [u32; 8] {
    let mut p = cgb_on(start);
    vram(&mut p);
    run_to(&mut p, 3, dot);
    p.eff.render_lcdc = lcdc;
    finish_line(&mut p);
    std::array::from_fn(|i| px(&p, 3, 8 + i))
}

/// The tile-number step forms its map address on its first dot (SameBoy
/// `GB_FETCHER_GET_TILE_T1`), so a map-select change landing between the
/// step's two dots misses that tile.
#[test]
fn cgb_tile_number_address_is_formed_on_the_first_dot() {
    // Map 9800 holds tile 0 (white), map 9C00 tile 1 (solid colour 3).
    let vram = |p: &mut Ppu| {
        for row in 0..8 {
            set_tile_row(p, 0, 1, row, 0xFF, 0xFF);
        }
        for col in 0..32 {
            set_map(p, 0x1C00, 0, col, 1);
        }
    };
    let new_map = 0x91 | LCDC_BG_MAP;
    assert_eq!(
        tile_1_after(0x91, new_map, 96, vram),
        [BLACK; 8],
        "change before the first dot: new map"
    );
    assert_eq!(
        tile_1_after(0x91, new_map, 97, vram),
        [CGB_WHITE; 8],
        "change between the two dots: old map"
    );
}

/// The tile-data area bit is read on the data read's own dot: a 0→1 change
/// between the low plane's two dots already switches that read, where
/// SameBoy forms the address on the first dot and reads the old area. Pinned
/// by the age `m3-bg-lcdc` [Cgb] photo (white where SameBoy draws colour 1).
#[test]
fn cgb_tile_data_area_is_read_on_the_read_dot() {
    // Tile 0 row 3: $8000 area lo $FF / hi $00, $9000 area lo $00 / hi $FF.
    let vram = |p: &mut Ppu| {
        set_tile_row(p, 0, 0, 3, 0xFF, 0x00);
        set_tile_row(p, 0, 0x100, 3, 0x00, 0xFF);
    };
    let colour = |c: u8| {
        let p = cgb_on(0x81);
        p.cgb_color(&p.bg_pal_ram, 0, c)
    };
    let new_area = 0x81 | LCDC_TILE_DATA;
    assert_eq!(
        tile_1_after(0x81, new_area, 99, vram),
        [colour(1); 8],
        "change between the low plane's dots: both planes from $8000"
    );
    assert_eq!(
        tile_1_after(0x81, new_area, 100, vram),
        [colour(0); 8],
        "change after the low read: low $9000, high $8000"
    );
}

/// The dot from which the pipeline view shows a mid-mode-3 write to `addr`
/// staged on dot `s` (the interconnect's path: stage, the write M-cycle's
/// half-dots, the architectural write), counted from `s`.
fn view_lands(addr: u16) -> u16 {
    view_lands_at(addr, false)
}

fn view_lands_at(addr: u16, ds: bool) -> u16 {
    view_lands_on(Model::Cgb, addr, ds)
}

fn view_lands_on(model: Model, addr: u16, ds: bool) -> u16 {
    let mut p = cgb_on(0x91);
    p.model = model;
    p.ds = ds;
    run_to(&mut p, 3, 120);
    let s = p.dot;
    let dots = p.stage_write_dots(addr, ds);
    p.stage_write(addr, 0x5A, dots);
    for _ in 0..if ds { 4 } else { 8 } {
        p.tick_half();
    }
    p.write(addr, 0x5A);
    loop {
        let view = match addr {
            0xFF42 => p.eff.scy,
            0xFF43 => p.eff.scx,
            0xFF48 => p.eff.obp0,
            0xFF49 => p.eff.obp1,
            _ => p.eff.bgp,
        };
        if view == 0x5A {
            return p.dot - s;
        }
        assert!(p.dot < s + 16, "{addr:04X} never reached the pipeline view");
        p.tick_half();
        p.tick_half();
    }
}

/// SCY and SCX reach the pixel pipeline where SameBoy's write lands, at the
/// end of the write M-cycle (`GB_CONFLICT_READ_OLD`, 8 dots after the stage),
/// and a palette one T-cycle earlier (CGB-C `GB_CONFLICT_PALETTE_CGB`,
/// `pending_cycles - 1`, sm83_cpu.c). Traced: mealybug `m3_bgp_change` [Cgb]
/// line 5, SameBoy's pop takes BGP from `s + 7`.
#[test]
fn cgb_render_registers_land_on_sameboy_write_instants() {
    assert_eq!(view_lands(0xFF47), 7, "BGP");
    assert_eq!(view_lands(0xFF42), 8, "SCY");
    assert_eq!(view_lands(0xFF43), 8, "SCX");
}

/// CPU CGB D and E show a single-speed palette write one pixel before CPU CGB
/// C does. Age `m3-bg-bgp-ncmE.png` against `-ncmBC.png` (one ROM): both edges
/// of the `$FF` BGP pulse sit one pixel to the left on each of the 72 test
/// lines. Mealybug `m3_bgp_change{,_sprites}_cgb_d.png` and
/// `m3_obp0_change_cgb_d.png` against the `_cgb_c` photos: every palette
/// transition column is one pixel earlier.
#[test]
fn later_cgb_revisions_show_a_palette_write_one_dot_earlier() {
    for model in [Model::CgbE, Model::Agb] {
        for addr in [0xFF47, 0xFF48, 0xFF49] {
            assert_eq!(view_lands_on(model, addr, false), 6, "{model:?} {addr:04X}");
        }
        assert_eq!(view_lands_on(model, 0xFF42, false), 8, "{model:?} SCY");
    }
}

/// The double-speed `tile_sel` glitch (SameBoy `GB_CONFLICT_LCDC_CGB_DOUBLE` +
/// `data_for_tile_sel_glitch`): the read in the T-cycle the render view takes
/// an LCDC.4 change, in either direction, returns the tile number when the
/// step formed its address in the $8000 area and the last tile-data byte read
/// when it formed it in the $8800 area.
#[test]
fn ds_tile_sel_glitch_reads_by_the_steps_area() {
    let mut p = cgb_on(0x91);
    p.ds = true;
    p.vram[0x10] = 0x99;
    p.render.t_no = 0x01;
    p.render.sel_glitch_data = 0x3C;
    p.tile_sel_glitch = 1;
    p.render.t_lcdc = 0x91;
    assert_eq!(p.tile_data_read(0x10), 0x01, "$8000 area: tile number");
    p.render.t_lcdc = 0x81;
    assert_eq!(p.tile_data_read(0x10), 0x3C, "$8800 area: last data byte");
    p.tile_sel_glitch = 0;
    assert_eq!(p.tile_data_read(0x10), 0x99, "no glitch: VRAM");
}

/// Double speed: SCX reaches the pipeline one dot before the 2-dot write
/// M-cycle ends (SameBoy `GB_CONFLICT_SCX_DMG_AND_CGB_DOUBLE`,
/// `pending_cycles - 2`), on lines 1-143 `s + 5` (traced: `bgtiledata_spx09_ds_1`
/// [Cgb], SameBoy's LCDC partial write lands on the same dot).
#[test]
fn ds_scx_lands_on_sameboy_write_instant() {
    assert_eq!(view_lands_at(0xFF43, true), 5);
}
