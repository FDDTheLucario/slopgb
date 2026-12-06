// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `render_tests` — DMG-family mid-mode-3 LCDC writes as the pixel pipeline
//! sees them (SameBoy `GB_CONFLICT_DMG_LCDC`). Every write goes through
//! `mcycle_write`, so `s` is the dot the CPU's write M-cycle starts after: the
//! new value reaches the pipeline on dot `s + 7`, LCDC.0 sets (and, in the
//! cases below, LCDC.1 clears) on dot `s + 6`.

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

/// The DMG object fetcher reads LCDC.1 once, on its trigger dot (SameBoy
/// display.c:1986), and a clear reaching a fetch already running aborts it
/// (memory.c, the `during_object_fetch` LCDC write) — the pipeline resumes on
/// the dot of the clear, having paid the dots spent so far. Only the fetch's
/// last dot is past saving. One sprite at X=24: trigger dot 113, 6 + 5 dots.
/// Pins gambatte `sprite_late_{enable,disable}_spx*` and
/// `sprite_late_late_disable_spx*` [Dmg] (SameBoy passes all 23).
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

/// LCDC.1 gates object pixels as the pixel pops (SameBoy display.c:706), so a
/// clear blanks the sprite from the pixel popping on dot `s + 7` on. A clear
/// landing while the next pixel out is pixel 0 reaches the mixer one dot
/// sooner on the DMG — and not on the MGB (`GB_CONFLICT_DMG_LCDC`'s
/// `position_in_line == 0` case). Pins mealybug `m3_lcdc_obj_en_change{,_variant}`
/// [Dmg] (pixel-exact against the DMG-blob photos).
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
        "#...................",
        "MGB: no early clear"
    );
    assert_eq!(
        sprite_row_after_write(sgb_on(0x93), 3, 99, 0x91),
        "#...................",
        "SGB: no early clear"
    );
}

/// An LCDC.0 set reaches the DMG and MGB mixer one dot before the rest of the
/// write (SameBoy writes `old | (new & BG_EN)` a T-cycle early); the SGB takes
/// it with the rest (`GB_CONFLICT_SGB_LCDC`). Bare line: pixel `x` pops on dot
/// 97 + x, so a write from dot `s` shows the BG from pixel `s - 91` (`s - 90`
/// on the SGB). Pins mealybug `m3_lcdc_bg_en_change` [Dmg] against SameBoy's
/// frame (the photo itself is missed by both).
#[test]
fn dmg_bg_enable_lands_a_dot_early() {
    fn first_bg_pixel(mut p: Ppu, s: u16) -> usize {
        set_tile_row(&mut p, 0, 0, 3, 0xFF, 0xFF);
        run_to(&mut p, 3, s);
        mcycle_write(&mut p, 0xFF40, 0x91);
        finish_line(&mut p);
        let off = px(&p, 3, 0);
        (0..160).find(|&x| px(&p, 3, x) != off).expect("BG shows")
    }
    for s in [95u16, 100] {
        let early = usize::from(s) - 91;
        assert_eq!(first_bg_pixel(dmg_on(0x90), s), early, "dmg s={s}");
        assert_eq!(first_bg_pixel(mgb_on(0x90), s), early, "mgb s={s}");
        assert_eq!(first_bg_pixel(sgb_on(0x90), s), early + 1, "sgb s={s}");
    }
}
