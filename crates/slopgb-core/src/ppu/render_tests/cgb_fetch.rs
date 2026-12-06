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

/// Pixels 8-15 of line 3, as BG colour numbers, when the pipeline takes an
/// LCDC write of `lcdc` on dot `dot`, through the path a CPU write takes
/// (`Ppu::tick` applying `render_lcdc_pending`). `latch` is what the last
/// $8000-mode read left. Every map entry is tile $35, whose row 3 is
/// lo $FF / hi $00 in the $8000 area and lo $00 / hi $FF in the $9000 area.
fn tile_1_landing(start: u8, lcdc: u8, dot: u16, latch: u8) -> [u8; 8] {
    let mut p = cgb_on(start);
    for i in 0..0x400 {
        p.vram[0x1800 + i] = 0x35;
    }
    set_tile_row(&mut p, 0, 0x35, 3, 0xFF, 0x00);
    set_tile_row(&mut p, 0, 0x135, 3, 0x00, 0xFF);
    run_to(&mut p, 3, dot - 1);
    p.render.sel_glitch_data = latch;
    p.render_lcdc_pending = Some((lcdc, 1));
    finish_line(&mut p);
    let colours: Vec<u32> = (0..4).map(|c| p.cgb_color(&p.bg_pal_ram, 0, c)).collect();
    std::array::from_fn(|i| {
        let c = px(&p, 3, 8 + i);
        colours.iter().position(|&v| v == c).expect("a BG colour") as u8
    })
}

/// The tile-data address is formed on the step's first dot, area bit
/// included, and an LCDC.4 set landing on the read dot is caught in the
/// read: it returns the last byte read in the $8000 mode. Tile 1's low step
/// is dots 99-100, its high step 101-102.
///
/// Mealybug `m3_lcdc_tile_sel_change2_cgb_c.png`, whose two objects per band
/// move the tile grid one dot a band under writes at fixed `p`: lines 16-23
/// (the set lands a dot before C's low read) show C whole; lines 24-31 (on
/// the read) the object's high plane as C's low plane; lines 32-39 (a dot
/// after) the old area's low plane; lines 40-47 the same on the high read.
/// Age `m3-bg-lcdc` [Cgb] line 64, x 56: the set lands on a low read and the
/// tile is white, the $8000 area's byte of the last tile read from it.
#[test]
fn cgb_tile_sel_set_on_a_read_dot_returns_the_latched_byte() {
    let set = |dot, latch| tile_1_landing(0x81, 0x81 | LCDC_TILE_DATA, dot, latch);
    assert_eq!(set(99, 0x0F), [1; 8], "first dot of the low step: $8000");
    assert_eq!(
        set(100, 0x0F),
        [0, 0, 0, 0, 1, 1, 1, 1],
        "the low read's dot: the latch, then high from $8000"
    );
    assert_eq!(set(101, 0x0F), [0; 8], "after the low read: low $9000");
    assert_eq!(
        set(102, 0x0F),
        [0, 0, 0, 0, 2, 2, 2, 2],
        "the high read's dot: low $9000, the latch as the high plane"
    );
    assert_eq!(set(103, 0x0F), [2; 8], "after the high read: $9000");
}

/// An LCDC.4 clear landing on a read dot returns the tile number (Matt
/// Currie, "The Comprehensive Game Boy PPU Documentation", TILE_SEL; the
/// `$55` stripes of age `m3-bg-lcdc` [Cgb], the tile-number planes of
/// mealybug `m3_lcdc_tile_sel_change2_cgb_c.png` lines 24-31 and 40-47), and
/// the $8000-area byte it would have read is the one a later set returns
/// (the same photo: F's low plane shows D's, I's shows G's).
#[test]
fn cgb_tile_sel_clear_on_a_read_dot_returns_the_tile_number() {
    let clear = |dot| tile_1_landing(0x91, 0x81, dot, 0);
    // Tile $35 = 0011_0101.
    assert_eq!(
        clear(100),
        [2, 2, 3, 3, 2, 3, 2, 3],
        "the low read's dot: the tile number, then high from $9000"
    );
    assert_eq!(clear(99), [2; 8], "first dot of the low step: $9000");
    assert_eq!(clear(101), [3; 8], "after the low read: low $8000");
    let mut p = cgb_on(0x91);
    set_tile_row(&mut p, 0, 0, 3, 0x5A, 0x00);
    run_to(&mut p, 3, 99);
    p.render_lcdc_pending = Some((0x81, 1));
    run_to(&mut p, 3, 100);
    assert_eq!(p.render.t_lo, 0, "the fetcher takes the tile number");
    assert_eq!(p.render.sel_glitch_data, 0x5A, "VRAM was read at $8000");
}

/// What a read caught in an LCDC.4 set returns is the last tile-data byte
/// read in the $8000 addressing mode: an object's planes, or a BG plane read
/// while LCDC.4 was set. Reads in the $8800 mode leave it alone (mealybug
/// `m3_lcdc_tile_sel_change2_cgb_c.png` lines 24-31: two tiles are read from
/// $9000 between D's glitched read and the set that returns D's byte).
#[test]
fn obj_area_latch_keeps_the_last_8000_mode_read() {
    let line = |lcdc: u8, with_sprite: bool| {
        let mut p = cgb_on(lcdc);
        for row in 0..8 {
            set_tile_row(&mut p, 0, 0, row, 0x11, 0x22); // $8000 area
            set_tile_row(&mut p, 0, 0x100, row, 0x33, 0x44); // $9000 area
            set_tile_row(&mut p, 0, 1, row, 0x55, 0x66); // the object's tile
        }
        if with_sprite {
            sprite(&mut p, 0, 19, 24, 1, 0);
        }
        run_to(&mut p, 3, 84);
        p.render.sel_glitch_data = 0xEE;
        run_to(&mut p, 3, 130);
        p.render.sel_glitch_data
    };
    assert_eq!(line(0x91, false), 0x22, "$8000 mode: the last plane read");
    assert_eq!(line(0x81, false), 0xEE, "$8800 mode: untouched");
    assert_eq!(line(0x83, true), 0x66, "the object's high plane");
}

/// A CGB object fetch forms each plane's address a dot before the read, as
/// the BG steps do: four and two dots before the pipeline resumes. One
/// object at X 24 on line 3 (the pipeline resumes on dot 124) whose row is
/// tile 3's under 8x16 and tile 2's under 8x8.
///
/// Mealybug `m3_lcdc_obj_size_change_scx_cgb_c.png`, 8x16 → 8x8 sampled at
/// `p` = 138: lines 64-79 (the X 32 object's planes one dot later than on
/// lines 80-127) still read the low plane 8x16, as lines 80-127 do, and the
/// high plane 8x8. `m3_lcdc_obj_size_change_cgb_c.png`, 8x8 → 8x16 at
/// `p` = 150: lines 0-15 read low 8x8 / high 8x16, lines 16-31 (planes two
/// dots earlier) both 8x8.
#[test]
fn cgb_object_plane_addresses_form_a_dot_before_the_reads() {
    fn colour(s: u16) -> u8 {
        let mut p = cgb_on(0x97);
        set_tile_row(&mut p, 0, 2, 0, 0xFF, 0x00); // 8x8: colour 1
        set_tile_row(&mut p, 0, 3, 0, 0x00, 0xFF); // 8x16: colour 2
        sprite(&mut p, 0, 11, 24, 2, 0); // line 3 = row 8 tall, row 0 short
        run_to(&mut p, 3, s - 1);
        p.render_lcdc_pending = Some((0x93, 1));
        finish_line(&mut p);
        let c = px(&p, 3, 16);
        (0..4)
            .find(|&i| p.cgb_color(&p.obj_pal_ram, 0, i) == c)
            .expect("an object colour")
    }
    assert_eq!(colour(120), 1, "landing on the low address dot: both 8x8");
    assert_eq!(colour(121), 0, "after it: low 8x16 ($00), high 8x8 ($00)");
    assert_eq!(colour(122), 0, "the high address dot still takes it");
    assert_eq!(colour(123), 2, "after both: 8x16");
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
