// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The fine-scroll comparator, the map read's register samples before the
//! first pixel, the DMG LCDC.1 abort's landing dots and the WX 166 interrupt
//! latch (`render/pipeline.rs`).

use super::*;

/// The dot the line's last pixel leaves the pipe on.
fn pipe_end(p: &mut Ppu) -> u16 {
    let mut guard = 0u32;
    while p.render.active {
        p.tick();
        guard += 1;
        assert!(guard < 2_000, "mode 3 never finished");
    }
    p.dot
}

/// The LCD-on line's first four mode-3 dots are stalled, and the fine-scroll
/// comparator still makes its first compare on mode-3 dot 5: the compare of
/// value `k` falls on that line's dot `83 + k`. Gambatte
/// `enable_display/ly0_late_scx7_m3stat_scx1_{1,2}`: SCX 1 rewritten to 7
/// landing on dot 84 misses the compare of 1 and lengthens the line; one
/// landing on dot 88 does not.
#[test]
fn lcd_on_line_compares_from_mode3_dot_5() {
    let locked_after = |land: u16| {
        let mut p = Ppu::new(Model::Dmg);
        p.write(0xFF43, 1);
        p.write(0xFF40, 0x91);
        run_to(&mut p, 0, land - 1);
        p.eff.scx = 7;
        p.tick();
        p.tick();
        (p.fine_scroll_locked(), p.fine_scroll_value())
    };
    assert_eq!(locked_after(84), (false, 1), "compare of 1 sees SCX 7");
    assert_eq!(
        locked_after(85),
        (true, 1),
        "compare of 1 on dot 84 matched"
    );
}

/// Before the line's first pixel the fine-scroll value is the `SCX & 7` the
/// line started with (the window code reads it ahead of the match).
#[test]
fn fine_scroll_value_starts_as_the_lines_scx() {
    let mut p = dmg_on(0x91);
    p.write(0xFF43, 5);
    run_to(&mut p, 2, 86);
    assert!(!p.fine_scroll_locked());
    assert_eq!(p.fine_scroll_value(), 5);
}

/// DMG: before the line's first pixel the map read takes SCX as it stood two
/// dots before its tile-number step began. With SCX 3 the tile at x 5-12 is
/// read on dot 98: an SCX of `$63` in place by dot 95 moves it to map column
/// 13, one landing on dot 96 leaves it on column 1. Gambatte
/// `scx_during_m3/scx_0363c0/scx_during_m3_{4,5}` [dmg08]: the write landing
/// on dot 95 (lines 1-143 of `_4`) shows the new column, on 96 (`_5`) the
/// old one.
#[test]
fn dmg_map_read_before_the_first_pixel_takes_scx_two_dots_early() {
    let shade_x5 = |land: u16| {
        let mut p = dmg_on(0x91);
        set_tile_row(&mut p, 0, 1, 1, 0xFF, 0xFF); // tile 1 row 1: black
        set_map(&mut p, 0x1800, 0, 13, 1);
        p.write(0xFF43, 3);
        run_to(&mut p, 1, land - 1);
        p.eff.scx = 0x63;
        finish_line(&mut p);
        px(&p, 1, 5)
    };
    assert_eq!(shade_x5(95), BLACK, "landing on 95: column 13");
    assert_eq!(shade_x5(96), WHITE, "landing on 96: column 1");
}

/// CGB: the line's first tile takes SCX for its map read from two dots
/// before its tile-number step (dot 91): an SCX of `$60` in place by dot 89
/// shows column 12 at x 0, one landing on dot 90 column 0. Gambatte
/// `scx_during_m3/scx_0060c0/scx_during_m3_ds_{2,3}` [cgb04c]: the write
/// landing on dot 89 (lines 1-143 of `_ds_2`) reads the new column, on 91
/// (`_ds_3`) the old one.
#[test]
fn cgb_first_tile_takes_scx_two_dots_before_its_step() {
    let shade_x0 = |land: u16| {
        let mut p = cgb_on(0x91);
        set_tile_row(&mut p, 0, 1, 3, 0xFF, 0xFF); // tile 1 row 3: colour 3
        set_map(&mut p, 0x1800, 0, 12, 1);
        run_to(&mut p, 3, land - 1);
        p.eff.scx = 0x60;
        finish_line(&mut p);
        px(&p, 3, 0)
    };
    assert_eq!(shade_x0(89), BLACK, "landing on 89: column 12");
    assert_eq!(shade_x0(90), CGB_WHITE, "landing on 90: column 0");
}

/// DMG: the line's first tile reads its planes, like its map entry, on the
/// hardware's steps two dots ahead of this fetcher's, so SCY for each plane
/// is taken from three advances back. Tile 0 is white on row 3 and black on
/// row 4; SCY 0 → 1 moves line 3 between them. Landing on dot 95 (sampled at
/// `p` = 94) misses all three reads: white. Landing on 91 (`p` = 90) reaches
/// both planes: black. The live SCY gave the high plane alone the new row
/// (dark). Oracle only: fuzz ROM `sgb_fuzz_31321`, frame 47, line 7.
#[test]
fn dmg_first_tile_planes_take_scy_with_its_map_read() {
    let shade_x0 = |land: u16| {
        let mut p = dmg_on(0x91);
        set_tile_row(&mut p, 0, 0, 4, 0xFF, 0xFF);
        run_to(&mut p, 3, land - 1);
        p.eff.scy = 1;
        finish_line(&mut p);
        px(&p, 3, 0)
    };
    assert_eq!(shade_x0(95), WHITE, "landing on 95: old row on both planes");
    assert_eq!(shade_x0(91), BLACK, "landing on 91: new row on both planes");
}

/// SCX 6 → 5 landing on dot 95 misses the compares of 5 and 6, so the hunt
/// matches value 5 a tile period later, on dot 102. The fetch read before
/// that (the tile at x 0-2) is made with `H` still 0: the adder gives SCX's
/// own tile, column 0 (white), not the column counter's next one, column 1
/// (black), which shows from x 3. Oracle only: fuzz ROMs `sgb_fuzz_22826`
/// (frame 54, line 7) and `sgb_fuzz_30474`; probes `scx_during_m3/
/// scx_0761c0/scx_during_m3_4` with the `$61` rewrite patched to `$62`-`$65`
/// on `dmg` and `cgb`.
#[test]
fn fetch_during_a_missed_hunt_reads_scx_own_tile() {
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = if model == Model::Dmg {
            dmg_on(0x91)
        } else {
            cgb_on(0x91)
        };
        set_tile_row(&mut p, 0, 1, 3, 0xFF, 0xFF);
        set_map(&mut p, 0x1800, 0, 1, 1);
        p.write(0xFF43, 6);
        run_to(&mut p, 3, 94);
        p.render.scx_write_dot = p.dot;
        p.eff.scx = 5;
        finish_line(&mut p);
        assert_eq!(p.fine_scroll_value(), 5, "{model:?}: matched value");
        assert_eq!(px(&p, 3, 0), WHITE, "{model:?}: x 0, column 0");
        assert_eq!(px(&p, 3, 3), BLACK, "{model:?}: x 3, column 1");
    }
}

/// DMG: SCX 7 → `$62` landing on dot 91 is matched by the compare of 2 on
/// that dot, ahead of this fetcher's read of the line's first tile (dot 92).
/// The hardware reads that tile two dots earlier, with `H` still 0, so the
/// adder gives column 0 (SCX 7's tile, white at x 0), not `(1 + 7) >> 3` =
/// column 1 (black). Oracle only: probe `scx_during_m3/scx_0761c0/
/// scx_during_m3_3` with the `$61` rewrite patched to `$62` [dmg].
#[test]
fn dmg_first_tile_column_takes_h_zero() {
    let mut p = dmg_on(0x91);
    set_tile_row(&mut p, 0, 1, 3, 0xFF, 0xFF);
    set_map(&mut p, 0x1800, 0, 1, 1);
    p.write(0xFF43, 7);
    run_to(&mut p, 3, 90);
    p.render.scx_write_dot = p.dot;
    p.eff.scx = 0x62;
    finish_line(&mut p);
    assert_eq!(p.fine_scroll_value(), 2, "matched value");
    assert_eq!(px(&p, 3, 0), WHITE, "x 0: column 0");
}

/// `objects` objects at OAM X 13 on line 3 (no alignment wait: the fetches
/// proper run six dots each from dot 102), LCDC.1 cleared through the
/// pipeline view so that the object side takes it
/// (`dmg_lcdc_write_conflict`, first landing dot) on `first` and the rest of
/// the pipeline a dot later. Returns the dot the line's pixels end on.
fn obj_clear_end_n(model: Model, objects: u8, first: u16) -> u16 {
    let mut p = Ppu::new(model);
    p.write(0xFF47, 0xE4);
    p.write(0xFF40, 0x93);
    for i in 0..objects {
        sprite(&mut p, i, 19, 13, 0, 0);
    }
    run_to(&mut p, 3, first - 1);
    p.render_lcdc_pending = Some((0x91, 2));
    pipe_end(&mut p)
}

fn obj_clear_end(model: Model, first: u16) -> u16 {
    obj_clear_end_n(model, 1, first)
}

/// LCDC.1 gates the object comparators, which stop the shifter clock, so a
/// clear reaching them during a fetch lets the shifter resume on that dot,
/// whichever of the six it is, on every DMG-family model: the line pays the
/// dots fetched so far (docs/rederivation/ppu-pipeline.md, M6; gambatte
/// `sprite_late_disable_spx*`, `sprite_late_late_disable_spx*` [dmg08]
/// bracket the cost to four dots).
#[test]
fn obj_clear_resumes_on_the_dot_it_lands_on_every_fetch_dot() {
    for model in [Model::Dmg0, Model::Dmg, Model::Mgb, Model::Sgb, Model::Sgb2] {
        let full = obj_clear_end(model, 200);
        for first in 103..=108 {
            assert_eq!(
                obj_clear_end(model, first),
                full - 6 + (first - 102),
                "{model:?}: clear on dot {first}"
            );
        }
    }
}

/// The gate holds every object matched at the position, not only the first:
/// a clear landing during the second object's fetch ends the stall there and
/// the rest of the group is not fetched. Two objects at X 13: fetches on
/// dots 102-107 and 108-113.
#[test]
fn obj_clear_cancels_whichever_object_of_the_group_is_fetching() {
    let full = obj_clear_end_n(Model::Dmg, 2, 200);
    assert_eq!(
        obj_clear_end_n(Model::Dmg, 2, 110),
        full - 12 + 8,
        "8 dots paid"
    );
    assert_eq!(
        obj_clear_end_n(Model::Dmg, 2, 104),
        full - 12 + 2,
        "2 dots paid"
    );
}

/// A clear whose first landing is the trigger dot itself, ahead of the
/// fetch, stops it on its second landing: the line pays one dot. Gambatte
/// `sprites/sprite_late_disable_spx19_1` [dmg08] (`out0`) against `_2`.
#[test]
fn dmg_obj_clear_landing_on_the_trigger_dot_stops_the_fetch_a_dot_in() {
    let full = {
        let mut p = dmg_on(0x93);
        sprite(&mut p, 0, 19, 13, 0, 0);
        run_to(&mut p, 3, 84);
        pipe_end(&mut p)
    };
    assert_eq!(
        obj_clear_end(Model::Dmg, 200),
        full,
        "a clear after the fetch"
    );
    assert_eq!(obj_clear_end(Model::Dmg, 102), full - 5, "paid one of six");
}

/// The WX 166 interrupt latch rises only once the pixel position has reached
/// the line's last (`lx` 159): a DMG line whose window the previous line's
/// WX 166 match started at the left edge keeps the line's own interrupt.
#[test]
fn wx166_latch_waits_for_the_last_pixel_position() {
    let mut p = dmg_on(0x91);
    run_to(&mut p, 3, 120);
    p.irq_done = false;
    p.render.lx = 40;
    p.wx166_irq_latch();
    assert!(!p.irq_done, "mid-line: not yet");
    p.render.lx = 159;
    p.wx166_irq_latch();
    assert!(p.irq_done, "on the last position");
}
