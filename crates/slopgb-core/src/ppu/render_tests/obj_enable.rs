// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `render_tests` — DMG-family mid-mode-3 LCDC writes as the pixel pipeline
//! sees them. Every write goes through `mcycle_write`, so `s` is the dot the
//! CPU's write M-cycle starts after: the new value reaches the pipeline on
//! dot `s + 7`; the first pixel, the object planes and, in the cases below,
//! LCDC.1 clears see it on dot `s + 6`.

use super::*;

/// `.` where the pixel matches the line's last (background) pixel, `#` elsewhere.
fn row(p: &Ppu, line: usize, x0: usize, n: usize) -> String {
    let bg = px(p, line, 159);
    (x0..x0 + n)
        .map(|x| if px(p, line, x) == bg { '.' } else { '#' })
        .collect()
}

fn sgb_on(lcdc: u8) -> Ppu {
    let mut p = Ppu::new(Model::Sgb);
    p.write(0xFF47, 0xE4);
    p.write(0xFF40, lcdc);
    p
}

/// One solid black sprite at OAM X `x` on line 3, then an LCDC write of
/// `value` from dot `s` of that line. Returns the line's first 20 pixels.
fn sprite_row_after_write(mut p: Ppu, x: u8, s: u16, value: u8) -> String {
    p.write(0xFF48, 0xE4);
    set_tile_row(&mut p, 0, 1, 0, 0xFF, 0xFF);
    sprite(&mut p, 0, 19, x, 1, 0);
    run_to(&mut p, 3, s);
    mcycle_write(&mut p, 0xFF40, value);
    finish_line(&mut p);
    row(&p, 3, 0, 20)
}

/// The DMG object fetcher reads LCDC.1 once, on its trigger dot, and a clear
/// reaching a fetch already running aborts it — the pipeline resumes on
/// the dot of the clear, having paid the dots spent so far. Only the fetch's
/// last dot is past saving. One sprite at X=24: trigger dot 113, 6 + 5 dots.
/// Pins gambatte `sprite_late_{enable,disable}_spx*` and
/// `sprite_late_late_disable_spx*` [Dmg].
#[test]
fn dmg_obj_fetch_reads_lcdc1_at_its_trigger_and_aborts_on_a_later_clear() {
    fn flip(lcdc: u8, s: u16, value: u8) -> u16 {
        let mut p = dmg_on(lcdc);
        sprite(&mut p, 0, 19, 24, 0, 0);
        run_to(&mut p, 3, s);
        mcycle_write(&mut p, 0xFF40, value);
        finish_line(&mut p)
    }
    // Enable: the new value must reach the fetcher by the trigger dot.
    assert_eq!(flip(0x91, 106, 0x93), 264, "set by dot 113: full stall");
    assert_eq!(flip(0x91, 107, 0x93), 254, "set on dot 114: no fetch");
    // Disable: the fetch starts, then aborts on the clear's dot, which is
    // 113 + the dots paid. The aborted sprite still counts as fetched for the
    // DMG flip lead (3), so each paid dot moves the flip one dot from 253.
    assert_eq!(flip(0x93, 108, 0x91), 254, "aborted after 1 dot");
    assert_eq!(flip(0x93, 109, 0x91), 255, "aborted after 2 dots");
    assert_eq!(flip(0x93, 117, 0x91), 263, "aborted after 10 dots");
    assert_eq!(
        flip(0x93, 118, 0x91),
        264,
        "clear on the last dot: too late"
    );
}

/// LCDC.1 gates object pixels as the pixel pops, so a
/// clear blanks the sprite from the pixel popping on dot `s + 7` on. A clear
/// landing while the next pixel out is pixel 0 reaches the mixer one dot
/// sooner: the first pixel is latched past the write of its own dot. Pins
/// mealybug `m3_lcdc_obj_en_change{,_variant}` [Dmg] (pixel-exact against
/// the DMG-blob photos); the MGB and the SGB have no capture and are taken
/// to latch pixel 0 as the DMG does, as they do for LCDC.0 and BGP.
#[test]
fn dmg_obj_clear_gates_pixels_at_the_pop_and_reaches_pixel_0_a_dot_early() {
    // X=16: pixels 8-15, fetched on dot 105, paying 6 + 5, so pixel 8 pops
    // on dot 116.
    assert_eq!(
        sprite_row_after_write(dmg_on(0x93), 16, 110, 0x91),
        "........#...........",
        "clear on dot 117: pixel 8 shows, pixel 9 does not"
    );
    assert_eq!(
        sprite_row_after_write(dmg_on(0x93), 16, 111, 0x91),
        "........##..........",
    );
    // X=3: fetched in the prefill, so pixels 0-2 show its last three pixels;
    // pixel 0 pops on dot 105.
    assert_eq!(
        sprite_row_after_write(dmg_on(0x93), 3, 100, 0x91),
        "##..................",
        "clear on dot 107"
    );
    assert_eq!(
        sprite_row_after_write(dmg_on(0x93), 3, 99, 0x91),
        "....................",
        "clear due on dot 106 with pixel 0 next: lands on 105"
    );
    assert_eq!(
        sprite_row_after_write(mgb_on(0x93), 3, 99, 0x91),
        "....................",
        "MGB: lands on 105"
    );
    assert_eq!(
        sprite_row_after_write(sgb_on(0x93), 3, 99, 0x91),
        "....................",
        "SGB: lands on 105"
    );
}

/// The first-pixel latch takes LCDC.1 in both directions, as it does LCDC.0:
/// an object already fetched shows on pixel 0 when a set lands on its dot.
/// An X 3 object fetched in the prefill (pixel 0 pops on dot 105), the
/// pipeline view's LCDC.1 cleared after its fetch and a set landing on dot
/// 106 through the view (first landing dot 105).
#[test]
fn dmg_first_pixel_sees_an_obj_enable_set_a_dot_ahead() {
    for model in [Model::Dmg, Model::Mgb, Model::Sgb] {
        let mut p = Ppu::new(model);
        p.write(0xFF47, 0xE4);
        p.write(0xFF48, 0xE4);
        p.write(0xFF40, 0x93);
        set_tile_row(&mut p, 0, 1, 0, 0xFF, 0xFF);
        sprite(&mut p, 0, 19, 3, 1, 0);
        run_to(&mut p, 3, 104);
        p.eff.render_lcdc = 0x91;
        p.render_lcdc_pending = Some((0x93, 2));
        finish_line(&mut p);
        assert_eq!(row(&p, 3, 0, 20), "###.................", "{model:?}");
    }
}

/// LCDC.0 reaches the mixer with the rest of the write, in both directions.
/// Bare line: pixel `x` pops on dot 97 + x, so a write from dot `s` shows the
/// BG from pixel `s - 90`.
///
/// Mealybug `m3_lcdc_bg_en_change_dmg_blob.png`: BG off sampled at `p` = 106
/// and 126, on at 118 and 134, the object of each 8-line band moving the
/// pixels one dot. Every band's BG comes back on the pixel after the one an
/// LCDC.0 set a dot early would give (x 10 and 26 on lines 0-7, 11 and 27 on
/// lines 8-15, ...), and goes off where a set-and-clear landing on one dot
/// puts it.
#[test]
fn dmg_bg_enable_lands_with_the_rest_of_the_write() {
    fn first_bg_pixel(mut p: Ppu, s: u16) -> usize {
        set_tile_row(&mut p, 0, 0, 3, 0xFF, 0xFF);
        run_to(&mut p, 3, s);
        mcycle_write(&mut p, 0xFF40, 0x91);
        finish_line(&mut p);
        let off = px(&p, 3, 0);
        (0..160).find(|&x| px(&p, 3, x) != off).expect("BG shows")
    }
    for s in [95u16, 100] {
        let x = usize::from(s) - 90;
        assert_eq!(first_bg_pixel(dmg_on(0x90), s), x, "dmg s={s}");
        assert_eq!(first_bg_pixel(mgb_on(0x90), s), x, "mgb s={s}");
        assert_eq!(first_bg_pixel(sgb_on(0x90), s), x, "sgb s={s}");
    }
}

/// The first pixel sees an LCDC.0 write a dot ahead: one landing on the dot
/// after pixel 0 pops already shows there, as a BGP write does
/// (`dmg_first_pixel_shows_no_bgp_blend`).
///
/// Mealybug `m3_lcdc_bg_en_change_dmg_blob.png`, BG off sampled at `p` = 106:
/// with an X 2 object (lines 16-23) pixel 0 pops on the dot before the write
/// lands and is blank (x 0, lines 19-22, where the `A` tile has ink); with
/// an X 3 object (lines 24-31) it is pixel 1 that pops there, and it shows
/// the tile.
#[test]
fn dmg_first_pixel_sees_bg_enable_a_dot_ahead() {
    fn bg_pixels(s: u16) -> usize {
        let mut p = dmg_on(0x91);
        set_tile_row(&mut p, 0, 0, 3, 0xFF, 0xFF);
        run_to(&mut p, 3, s);
        mcycle_write(&mut p, 0xFF40, 0x90);
        finish_line(&mut p);
        (0..160).filter(|&x| px(&p, 3, x) == BLACK).count()
    }
    assert_eq!(bg_pixels(92), 2, "lands on dot 99: pixels 0 and 1 show");
    assert_eq!(
        bg_pixels(91),
        0,
        "lands on dot 98: pixel 0 is already blank"
    );
    assert_eq!(bg_pixels(90), 0, "lands on dot 97, with pixel 0");
}
