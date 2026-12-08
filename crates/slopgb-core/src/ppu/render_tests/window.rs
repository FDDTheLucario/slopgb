// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! `render_tests` — window tests (split for file size).

use super::*;

/// A window start lengthens mode 3 by its 6-dot restart (Pan Docs
/// "Rendering", mode 3 length) and moves the mode-0 flip by exactly that,
/// also when LCDC.5 is cleared after the restart: the mode-0 interrupt is the
/// pixel counter reaching the line's end with no object fetch pending
/// (furrtek's DMG-CPU B schematics, sheet 21: INT_HBL from WODU = `H == 167`
/// and not FEPO), which no window signal enters. The bare line flips on 254
/// (`window_disabled_by_lcdc5`).
#[test]
fn window_costs_6_dots() {
    let mut p = dmg_on(0xB1); // window on, map 0x9800 for both
    p.write(0xFF4A, 0); // WY=0
    p.write(0xFF4B, 87); // WX: window from pixel 80
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 254 + 6);
    run_to(&mut p, 3, 200); // window drawing since pixel 80
    mcycle_write(&mut p, 0xFF40, 0x91);
    assert_eq!(finish_line(&mut p), 254 + 6, "LCDC.5 cleared in the window");
}

#[test]
fn window_pixels_and_line_counter() {
    let mut p = dmg_on(0xF1); // win map 0x9C00, win on, bg map 0x9800
    p.write(0xFF4A, 1);
    p.write(0xFF4B, 15); // window from pixel 8
    set_map(&mut p, 0x1C00, 0, 0, 2);
    set_tile_row(&mut p, 0, 2, 0, 0xFF, 0xFF); // window line 0: color 3
    set_tile_row(&mut p, 0, 2, 1, 0x00, 0xFF); // window line 1: color 2
    render_line(&mut p, 1);
    assert_eq!(px(&p, 1, 7), WHITE);
    assert_eq!(px(&p, 1, 8), BLACK, "first window line uses row 0");
    render_line(&mut p, 2);
    assert_eq!(
        px(&p, 2, 8),
        DARK,
        "window line counter advances independently of LY/SCY"
    );
}

#[test]
fn window_wx0_starts_at_left_edge() {
    let mut p = dmg_on(0xB1);
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 0);
    set_map(&mut p, 0x1800, 0, 0, 0); // bg tile 0 (white)
    set_tile_row(&mut p, 0, 2, 0, 0xFF, 0xFF);
    for col in 0..21 {
        set_map(&mut p, 0x1800, 0, col, 2); // window map = bg map here
    }
    render_line(&mut p, 0);
    // WX=0: the leading 7 window pixels fall off the left edge but the
    // window occupies the whole line.
    assert_eq!(px(&p, 0, 0), BLACK);
}

#[test]
fn window_disabled_by_lcdc5() {
    let mut p = dmg_on(0x91); // bit 5 clear
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 7);
    set_map(&mut p, 0x1C00, 0, 0, 2);
    set_tile_row(&mut p, 0, 2, 0, 0xFF, 0xFF);
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 254, "no window penalty");
    assert_eq!(px(&p, 2, 0), WHITE);
}

/// A WX<=7 value written before mode 3 triggers at its prefill dot
/// even when WX is rewritten twice more mid-line (the m3_wx_5_change
/// per-line pattern): the prefill match wins and the later rewrites
/// find the window already active.
#[test]
fn wx_prefill_trigger_survives_midline_wx_rewrites() {
    let mut p = dmg_on(0xF3);
    p.write(0xFF4A, 4); // WY=4
    p.write(0xFF4B, 80);
    for r in 0..8 {
        set_tile_row(&mut p, 0, 1, r, 0xFF, 0x00); // BG LIGHT
        set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // window BLACK
    }
    for row in 0..32 {
        for col in 0..32 {
            set_map(&mut p, 0x1800, row, col, 1);
            set_map(&mut p, 0x1C00, row, col, 2);
        }
    }
    // Line 10: WX=5 before mode 3, then WX=10 and WX=80 mid-line.
    run_to(&mut p, 10, 56);
    mcycle_write(&mut p, 0xFF4B, 5);
    run_to(&mut p, 10, 98);
    mcycle_write(&mut p, 0xFF4B, 10);
    run_to(&mut p, 10, 194);
    mcycle_write(&mut p, 0xFF4B, 80);
    finish_line(&mut p);
    assert_eq!(px(&p, 10, 0), BLACK, "WX=5 prefill trigger: window from 0");
    assert_eq!(px(&p, 10, 80), BLACK, "window continues");
}

/// Window at WX=15 (pixel 8), WIN_EN cleared mid-window: the tile in flight
/// still draws the window, then the BG resumes at the column of the output
/// position, without re-showing the columns the window covered.
#[test]
fn win_en_disable_mid_line_finishes_window_tile_then_bg_resumes() {
    let mut p = dmg_on(0xF1); // win map 9C00, win on, data 8000, bg map 9800
    p.write(0xFF4A, 0); // WY=0
    p.write(0xFF4B, 15); // window from pixel 8
    for r in 0..8 {
        set_tile_row(&mut p, 0, 1, r, 0xFF, 0x00); // tile 1: solid LIGHT
        set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // tile 2: solid BLACK
        set_tile_row(&mut p, 0, 3, r, 0x00, 0xFF); // tile 3: solid DARK
    }
    for col in 0..32 {
        set_map(&mut p, 0x1800, 0, col, 1); // BG: LIGHT everywhere...
        set_map(&mut p, 0x1C00, 0, col, 2); // window: BLACK everywhere
    }
    set_map(&mut p, 0x1800, 0, 5, 3); // ...except BG col 5: DARK
    run_to(&mut p, 2, 124);
    mcycle_write(&mut p, 0xFF40, 0xD1);
    let v0 = finish_line(&mut p);
    assert_eq!(px(&p, 2, 7), LIGHT, "BG before the window");
    assert_eq!(px(&p, 2, 8), BLACK, "window from pixel 8");
    assert_eq!(px(&p, 2, 31), BLACK, "current window tile finishes");
    assert_eq!(px(&p, 2, 32), BLACK, "the fetch in flight draws the window");
    assert_eq!(px(&p, 2, 39), BLACK);
    assert_eq!(px(&p, 2, 40), DARK, "BG col 5 follows: columns 0-4 skipped");
    assert_eq!(px(&p, 2, 48), LIGHT, "then col 6");
    assert_eq!(v0, 260, "the 6-dot window penalty is not refunded");
}

/// After a mid-line disable, re-enabling WIN_EN with WX pointing at a
/// not-yet-drawn pixel retriggers the window — drawing the *next*
/// window row on the same scanline.
#[test]
fn win_en_reenable_same_line_draws_next_window_row() {
    let mut p = dmg_on(0xF1);
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 15);
    for r in 0..8 {
        set_tile_row(&mut p, 0, 1, r, 0xFF, 0x00); // BG tile: LIGHT
    }
    set_tile_row(&mut p, 0, 2, 2, 0xFF, 0xFF); // win row 2: BLACK
    set_tile_row(&mut p, 0, 2, 3, 0x00, 0xFF); // win row 3: DARK
    for col in 0..32 {
        set_map(&mut p, 0x1800, 0, col, 1);
        set_map(&mut p, 0x1C00, 0, col, 2);
    }
    run_to(&mut p, 2, 124);
    mcycle_write(&mut p, 0xFF40, 0xD1); // window off mid-tile
    p.write(0xFF4B, 107); // new WX: pixel 100, not yet drawn
    mcycle_write(&mut p, 0xFF40, 0xF1); // window back on
    let v0 = finish_line(&mut p);
    assert_eq!(px(&p, 2, 8), BLACK, "first segment: window row 2");
    assert_eq!(px(&p, 2, 99), LIGHT, "BG between the segments");
    assert_eq!(
        px(&p, 2, 100),
        DARK,
        "second segment retriggers at the new WX with the next row (3)"
    );
    assert_eq!(px(&p, 2, 108), DARK, "window column advances normally");
    assert_eq!(v0, 266, "two window starts");
}

/// A CGB WX=166 start stalls the line end 6 dots, even though at most the
/// last pixel can show window output.
#[test]
fn cgb_wx_166_start_stalls_the_line_end() {
    let mut p = cgb_on(0xB1); // native CGB
    p.write(0xFF4A, 0); // WY=0
    p.write(0xFF4B, 166);
    render_line(&mut p, 0);
    let v0 = render_line(&mut p, 1);
    assert_eq!(v0, 260, "CGB: the WX=166 start stalls the line end 6 dots");
    p.write(0xFF4B, 15); // normal WX on line 2
    render_line(&mut p, 2);
}

/// DMG WX=166: the match line shows no window pixel and is a bare line's
/// length (m2int_wxA6_scx{2,3}_m3stat_{1,2} [dmg08]). The next line starts
/// with the window drawing from the left edge (on_screen/wxA6_wy00) and the
/// chain repeats.
#[test]
fn dmg_wx_166_draws_no_window_pixels_on_the_match_line() {
    let mut p = dmg_on(0xF1);
    p.write(0xFF4A, 1); // WY=1: line 0 (the LCD-enable glitch line) is clean
    p.write(0xFF4B, 166);
    for r in 0..8 {
        set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // window: BLACK
    }
    for col in 0..32 {
        set_map(&mut p, 0x1C00, 0, col, 2);
    }
    let v0 = render_line(&mut p, 1);
    assert_eq!(v0, 254, "DMG: the match holds nothing up");
    assert_eq!(px(&p, 1, 159), WHITE, "no window pixel on the match line");
    let v0 = render_line(&mut p, 2);
    assert_eq!(px(&p, 2, 0), BLACK, "the window shows from the left edge");
    assert_eq!(px(&p, 2, 159), BLACK);
    assert_eq!(v0, 254, "the next line's match holds nothing up either");
    render_line(&mut p, 3);
    assert_eq!(px(&p, 3, 0), BLACK);
}

/// The window-Y compare runs every fourth dot (`line_clock::wy_compare_dot`),
/// so a mid-line write that matches LY arms the frame latch even though no
/// fixed per-line sample point is anywhere near it — and a value that is gone
/// again by the next compare does not.
#[test]
fn mid_line_wy_write_arms_the_frame_latch_at_the_next_compare() {
    // WY matches LY only between two boundaries and is gone by the next one:
    // no compare ever sees the match, so the window never arms.
    let mut p = dmg_on(0xB1);
    p.write(0xFF4B, 87); // window at pixel 80
    p.write(0xFF4A, 200); // WY: no match anywhere
    run_to(&mut p, 2, 100);
    p.write(0xFF4A, 2);
    p.write(0xFF4A, 200); // moved away before the next compare runs
    let v0 = render_line(&mut p, 3);
    assert_eq!(v0, 254, "no compare saw the match: the window stays bare");
    // A WY write left standing arms the latch at the next compare, and the
    // latch is sticky for the rest of the frame.
    run_to(&mut p, 4, 100);
    p.write(0xFF4A, 4);
    run_to(&mut p, 5, 0);
    p.write(0xFF4A, 200);
    let v0 = render_line(&mut p, 6);
    assert_eq!(v0, 260, "the next compare armed the frame latch");
}

/// The compare has to land before the window's WX match to catch
/// that line: a WY write whose next compare falls past the match leaves the
/// line bare, and the window only draws from the next line on.
#[test]
fn wy_write_past_the_wx_match_misses_its_own_line() {
    // Window at pixel 80.
    let mut p = cgb_on(0xB1);
    p.write(0xFF4B, 87);
    p.write(0xFF4A, 200);
    // WY=2 written too late for any compare before the match.
    run_to(&mut p, 2, 177);
    p.write(0xFF4A, 2);
    let v0 = finish_line(&mut p);
    assert_eq!(v0, 254, "the compare landed after the WX match");
    // The same write a boundary earlier catches the line.
    let mut p = cgb_on(0xB1);
    p.write(0xFF4B, 87);
    p.write(0xFF4A, 200);
    run_to(&mut p, 3, 168);
    p.write(0xFF4A, 3);
    let v0 = finish_line(&mut p);
    assert_eq!(v0, 260, "the compare landed before the WX match");
}

/// WX reaches the pipeline one dot later than the palette strobe
/// (see `stage_write`): a WX rewrite in time for the WX=6 match is too
/// late for the WX=5 one (mealybug m3_wx_4/5/6_change).
#[test]
fn wx_commit_is_one_dot_later_than_palettes() {
    for (early_wx, hits) in [(5u8, true), (6, false)] {
        let mut p = dmg_on(0xB1);
        p.write(0xFF4A, 0);
        p.write(0xFF4B, early_wx);
        run_to(&mut p, 2, 92);
        mcycle_write(&mut p, 0xFF4B, 200);
        let v0 = finish_line(&mut p);
        if hits {
            assert_eq!(v0, 260, "wx=5 matched before the rewrite");
        } else {
            assert_eq!(v0, 260, "wx=6's match already saw the rewrite");
        }
    }
}

/// A WX match while the window is already drawing ("reactivation"),
/// landing on the dot that ships the first pixel of a window tile,
/// emits one color-0 pixel and pushes the rest of the line out by a
/// dot; off-boundary matches do nothing (mealybug m3_wx_5_change
/// asm note + reference photos).
#[test]
fn window_reactivation_zero_pixel_on_tile_boundary() {
    let mut p = dmg_on(0xF1);
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 15); // window from pixel 8
    for r in 0..8 {
        set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // window: BLACK
    }
    for col in 0..32 {
        set_map(&mut p, 0x1C00, 0, col, 2);
    }
    // Window tile boundaries at pixels 8, 16, 24...; WX=23 matches on
    // pixel 16.
    run_to(&mut p, 2, 112);
    mcycle_write(&mut p, 0xFF4B, 23);
    let v0 = finish_line(&mut p);
    assert_eq!(px(&p, 2, 15), BLACK, "window before the reactivation");
    assert_eq!(px(&p, 2, 16), BLACK, "the inserted zero pixel");
    assert_eq!(px(&p, 2, 17), BLACK, "window resumes, shifted one dot");
    assert_eq!(v0, 260, "zero pixel does not extend mode 3");
}

/// LCDC.0 does not gate the window *machine* on DMG: with BG/window
/// display disabled the pixels blank, but the fetch stall still happens
/// (the BG-enable bit masks pixels at output).
#[test]
fn dmg_lcdc0_off_window_still_stalls() {
    let mut p = dmg_on(0xB0); // window on, BG/window display off
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 87); // window from pixel 80
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 260, "window penalty applies with LCDC.0 clear");
    assert_eq!(px(&p, 2, 80), WHITE, "pixels blank through LCDC.0");
}

#[test]
fn cgb_dmg_compat_lcdc0_gates_window() {
    // DMG compatibility mode: LCDC.0 clear blanks BG *and* window
    // pixels (Pan Docs "LCDC.0 — BG and Window enable/priority"), but
    // the window *machine* — trigger, 6-dot stall — only looks at
    // LCDC.5, exactly as on DMG.
    let mut p = cgb_on(0xB0); // LCD on, window on, LCDC.0 = 0
    p.set_dmg_compat(true);
    p.write(0xFF4A, 0); // WY = 0
    p.write(0xFF4B, 87); // WX: window from pixel 80
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 260, "window stall applies in compat mode, LCDC.0=0");
    assert_eq!(px(&p, 2, 80), CGB_WHITE, "pixels blank through LCDC.0");

    // Native CGB mode: LCDC.0 is only priority — window unaffected.
    let mut p = cgb_on(0xB0);
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 87);
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 260, "native CGB: window triggers despite LCDC.0=0");
}

#[test]
fn window_start_preempts_same_dot_sprite_trigger() {
    // m3_lcdc_win_map_change band 8 (sprite X=8, WX=7): the WX match
    // and the sprite land on the same pixel, and the reference shows the
    // window's first tile fetched from the old map, ahead of the sprite
    // stall: the window start preempts the sprite fetch.
    let mut p = dmg_on(0xF3); // LCD + WIN ($9C00) + $8000 tiles + OBJ + BG
    set_tile_row(&mut p, 0, 0, 2, 0x00, 0x00); // tile 0: white
    set_tile_row(&mut p, 0, 1, 2, 0xFF, 0xFF); // tile 1: black
    // Window map $9C00: tile 0 (white); the toggled map $9800: tile 1
    // (black).
    for col in 0..32 {
        set_map(&mut p, 0x1800, 0, col, 1);
        set_map(&mut p, 0x1C00, 0, col, 0);
    }
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 7);
    sprite(&mut p, 0, 18, 8, 2, 0); // X=8: on pixel 0
    run_to(&mut p, 0, 2); // WY matches line 0
    run_to(&mut p, 2, 104);
    mcycle_write(&mut p, 0xFF40, 0xB3); // win map -> $9800 (black)
    for _ in 0..4 {
        p.tick();
    }
    mcycle_write(&mut p, 0xFF40, 0xF3);
    finish_line(&mut p);
    assert_eq!(
        px(&p, 2, 0),
        WHITE,
        "window col 0 tile number read before the toggle: old map"
    );
}

#[test]
fn wx7_window_trigger_survives_prefill_sprite_stall() {
    // LCD + WIN (map $9C00) + unsigned tiles + OBJ + BG.
    let mut p = dmg_on(0xF3);
    // On line 2 the window has drawn on lines 0 and 1, so its fetch reads
    // tile row 2.
    set_tile_row(&mut p, 0, 0, 2, 0xFF, 0xFF); // tile 0: black (window)
    for col in 0..32 {
        set_map(&mut p, 0x1800, 0, col, 1); // BG: tile 1 = white
        set_map(&mut p, 0x1C00, 0, col, 0); // window: tile 0 = black
    }
    p.write(0xFF4A, 0); // WY = 0
    p.write(0xFF4B, 7); // WX = 7: window from lx 0
    sprite(&mut p, 0, 18, 1, 2, 0); // X=1 prefill sprite, transparent
    run_to(&mut p, 0, 2); // WY matches line 0
    render_line(&mut p, 2);
    assert_eq!(
        px(&p, 2, 0),
        BLACK,
        "window starts: the WX=7 match survives the object stall"
    );
    assert_eq!(px(&p, 2, 100), BLACK, "window holds to the right edge");
}

/// Clearing LCDC.5 on a line the window is not armed for (WY never matched)
/// has nothing to abort: the line renders exactly as without the write.
/// Pins cgb-acid-hell line 71, whose LCDC.5 toggles land on such a line.
#[test]
fn lcdc5_clear_without_an_armed_window_changes_nothing() {
    fn row3(write: Option<u16>) -> Vec<u32> {
        let mut p = cgb_on(0xB1);
        p.write(0xFF4A, 0xFF); // WY never matches
        p.write(0xFF43, 0x04); // fine scroll 4
        set_tile_row(&mut p, 0, 0, 3, 0x80, 0x00); // one dot per tile
        if let Some(s) = write {
            run_to(&mut p, 3, s);
            mcycle_write(&mut p, 0xFF40, 0x91);
        } else {
            run_to(&mut p, 3, 84);
        }
        finish_line(&mut p);
        (0..160).map(|x| px(&p, 3, x)).collect()
    }
    let bare = row3(None);
    for s in 86..110 {
        assert_eq!(row3(Some(s)), bare, "LCDC.5 clear from dot {s}");
    }
}

/// The flip projection a mode-3 read takes before a late window has started
/// must land on the line's real flip (age stat-mode-window WX 162-166: the
/// read before the start projected one dot short of the flip the render then
/// took).
#[test]
fn pending_window_projection_lands_on_the_flip() {
    for wx in [150u8, 162, 166] {
        for scx in 0..8u8 {
            let mut p = cgb_on(0xA1);
            p.write(0xFF4A, 0);
            p.write(0xFF4B, wx);
            p.write(0xFF43, scx);
            run_to(&mut p, 2, 200);
            let mut seen = Vec::new();
            while !p.line_render_done {
                seen.push(p.projected_flip_dot());
                p.tick();
            }
            let flip = p.flip_dot;
            assert!(
                seen.iter().all(|&d| d == flip),
                "WX {wx} SCX {scx}: projections {seen:?} vs flip {flip}"
            );
        }
    }
}

/// The DMG takes LCDC.5 on a window tile-number read's own dot, as it takes
/// the map selects: a clear landing by then ends the window before that
/// tile, one landing a dot later after it. Window from pixel 8, its fourth
/// tile pixels 32-39.
///
/// Mealybug `m3_lcdc_win_en_change_multiple_wx_dmg_blob.png`, WX = LY and
/// LCDC.5 cleared at `p` = 98 and 126, each line's window one dot later than
/// the last: line 1 keeps a second window tile and line 2 does not; lines
/// 17-21 show three tiles and line 22 two; lines 23-29 two and line 30 one.
#[test]
fn dmg_window_clear_on_a_tile_number_read_dot_ends_the_window_there() {
    fn window_end(s: u16) -> usize {
        let mut p = dmg_on(0xF1); // win map 9C00, win on, data 8000, bg map 9800
        p.write(0xFF4A, 0);
        p.write(0xFF4B, 15); // window from pixel 8
        for r in 0..8 {
            set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // tile 2: solid BLACK
        }
        for col in 0..32 {
            set_map(&mut p, 0x1C00, 0, col, 2); // window: BLACK everywhere
        }
        run_to(&mut p, 2, s);
        mcycle_write(&mut p, 0xFF40, 0xD1);
        finish_line(&mut p);
        (8..160)
            .find(|&x| px(&p, 2, x) != BLACK)
            .expect("the window ends")
    }
    assert_eq!(window_end(120), 32, "write from dot 120");
    assert_eq!(window_end(121), 32, "write from dot 121");
    assert_eq!(window_end(122), 40, "write from dot 122: that tile shows");
}

/// Mealybug `m3_lcdc_win_en_change_multiple_wx` on a bare `Ppu`: WY 0, each
/// line writes WX = LY in the M-cycle ending on dot 84 (sample `p` = 86),
/// clears LCDC.5 in those ending on 96 and 124 (`p` = 98, 126) and sets it
/// again in those ending on 104 and 132 (`p` = 106, 134). BG light grey,
/// window black. Returns the first `lines` rows.
fn win_en_multiple_wx_rows(lines: u8) -> Vec<Vec<u32>> {
    let mut p = dmg_on(0xE1); // win map 9C00, win on, data 8800, bg map 9800
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 144); // what the line-144 handler leaves
    for r in 0..8 {
        set_tile_row(&mut p, 0, 256, r, 0xFF, 0x00); // tile 0: LIGHT
        set_tile_row(&mut p, 0, 257, r, 0xFF, 0xFF); // tile 1: BLACK
    }
    for i in 0..0x400 {
        p.vram[0x1800 + i] = 0;
        p.vram[0x1C00 + i] = 1;
    }
    // The machine's own cadence: two half-dot ticks a dot, a write staged
    // at its M-cycle's start and committed at its end.
    fn to(p: &mut Ppu, line: u8, dot: u16) {
        let mut guard = 0u32;
        while !(p.line == line && p.dot == dot) {
            p.tick_half();
            p.tick_half();
            guard += 1;
            assert!(guard < 200_000, "to({line},{dot}) never reached");
        }
    }
    fn write(p: &mut Ppu, addr: u16, value: u8) {
        let dots = p.stage_write_dots(addr, false);
        p.stage_write(addr, value, dots);
        for _ in 0..8 {
            p.tick_half();
        }
        p.write(addr, value);
    }
    // One whole frame first (line 0 after the LCD-on write is its own
    // case); its line-144 handler leaves WX = 144 for the next line 0.
    for line in (0..=144).chain(0..lines) {
        to(&mut p, line, 80);
        write(&mut p, 0xFF4B, line);
        for (s, v) in [(92, 0xC1), (100, 0xE1), (120, 0xC1), (128, 0xE1)] {
            to(&mut p, line, s);
            write(&mut p, 0xFF40, v);
        }
        to(&mut p, line, 400);
    }
    (0..usize::from(lines))
        .map(|y| (0..160).map(|x| px(&p, y, x)).collect())
        .collect()
}

/// The DMG window start against LCDC.5 and WX writes, half a dot at a time.
///
/// An LCDC write sampled at `p` lands half a dot after the pixel popping on
/// dot `p` leaves the pipe, on the edge the window logic's own latches
/// clock on, and loses to them. With `T` the dot a WX match starts the
/// window on (`w - 7` pops there on a bare line, `T = 90 + w`):
///
/// - a clear at `p = T + 1` lands on the first window tile's number latch:
///   that tile still shows the window (lines 7, 35), where one at `p = T`
///   calls the start off (lines 8, 36);
/// - a set at `p = T` lands inside the start's own dot: the window starts
///   one pixel late (lines 16, 44), where one at `p = T + 1` is too late
///   (lines 15, 43) and one at `p = T - 1` in time (lines 17, 45);
/// - a WX match with LCDC.5 clear on a BG tile boundary holds that tile's
///   load back a dot: one colour-0 pixel (lines 15, 39);
/// - a WX <= 7 window starts `w + 1` dots after the pixel clock does
///   (`T = 90 + w` there too), so lines 0 and 1 have a second window tile's
///   number latched by the clear at 98 and lines 2-7 do not.
///
/// Mealybug `m3_lcdc_win_en_change_multiple_wx`, the DMG-blob photograph
/// and `_dmg_blob.png`; the DMG-CPU B photograph of the same ROM starts
/// lines 16 and 44 in time. Gambatte `window/late_reenable_scx5_2` [dmg08]
/// is the set at `p = T` (WX 7, `T = 97 + SCX`): the window starts.
#[test]
fn dmg_window_start_against_lcdc5_and_wx_writes() {
    let rows = win_en_multiple_wx_rows(48);
    let mut bad = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        // (first, last) window pixel, and the lone colour-0 pixel.
        let (window, blank): (Option<(usize, usize)>, Option<usize>) = match y {
            0 | 1 => (Some((0, y + 8)), None),
            2..=7 => (Some((0, y)), None),
            15 => (None, Some(8)),
            39 => (None, Some(32)),
            8..=14 | 36..=43 => (None, None),
            16 => (Some((10, 33)), None),
            17..=21 => (Some((y - 7, y + 16)), None),
            22..=29 => (Some((y - 7, y + 8)), None),
            30..=35 => (Some((y - 7, y)), None),
            44 => (Some((38, 159)), None),
            _ => (Some((y - 7, 159)), None),
        };
        let want: Vec<u32> = (0..160)
            .map(|x| {
                if window.is_some_and(|(a, b)| (a..=b).contains(&x)) {
                    BLACK
                } else if blank == Some(x) {
                    WHITE
                } else {
                    LIGHT
                }
            })
            .collect();
        let runs = |row: &[u32]| {
            let mut out = Vec::new();
            let mut s = 0;
            for x in 1..=160 {
                if x == 160 || row[x] != row[s] {
                    out.push(format!("{s}-{}:{:02x}", x - 1, row[s] & 0xFF));
                    s = x;
                }
            }
            out.join(" ")
        };
        if *row != want {
            bad.push(format!("line {y}: {} (want {})", runs(row), runs(&want)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// After a mid-line LCDC.5 clear the first BG fetch reads the BG tile under
/// the output position its first pixel takes (the pixels still queued in the
/// pipe counted), SCX's fine scroll carried into the sum, plus the DMG
/// pipeline's one-dot lag (`Ppu::window_bg_column_after`; oracle probes,
/// `docs/rederivation/ppu-window/fix_probes.py perline`). Window from pixel
/// 8, SCX 7, BG column 5 dark (BG x 40-47): the first dark pixel.
/// `Some(33)` would be a bare line's column 5.
#[test]
fn bg_after_a_window_clear_reads_the_tile_under_its_first_pixel() {
    fn first_dark(model: Model, clear_dot: u16) -> Option<usize> {
        first_dark_at(model, 15, 7, clear_dot)
    }
    fn first_dark_at(model: Model, wx: u8, scx: u8, clear_dot: u16) -> Option<usize> {
        let mut p = if model.is_cgb() {
            cgb_on(0xF1)
        } else {
            dmg_on(0xF1)
        };
        p.write(0xFF4A, 0);
        p.write(0xFF4B, wx);
        p.write(0xFF43, scx);
        for r in 0..8 {
            set_tile_row(&mut p, 0, 1, r, 0xFF, 0x00); // tile 1: LIGHT
            set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // tile 2: BLACK
            set_tile_row(&mut p, 0, 3, r, 0x00, 0xFF); // tile 3: DARK
        }
        for col in 0..32 {
            set_map(&mut p, 0x1800, 0, col, 1);
            set_map(&mut p, 0x1C00, 0, col, 2);
        }
        set_map(&mut p, 0x1800, 0, 5, 3);
        run_to(&mut p, 2, clear_dot);
        mcycle_write(&mut p, 0xFF40, 0xD1);
        finish_line(&mut p);
        let (light, window) = (px(&p, 2, 0), px(&p, 2, 8));
        (9..160).find(|&x| ![light, window].contains(&px(&p, 2, x)))
    }
    for (model, dot, want) in [
        // In the window: six pixels queued at the read; the DMG's tile is
        // the one under pixel 32 plus its lag (BG x 40), the CGB's BG x 39.
        (Model::Dmg, 116, Some(32)),
        (Model::Cgb, 116, Some(40)),
        // A tile later the DMG has passed column 5.
        (Model::Dmg, 129, None),
        (Model::Cgb, 129, Some(40)),
    ] {
        assert_eq!(
            first_dark(model, dot),
            want,
            "{model:?} clear from dot {dot}"
        );
    }
    // WX 40, SCX 0: a clear on the start's own pixel lets the restart run
    // and cuts its tile to the BG with nothing queued: column 4 is fetched
    // for pixel 33 and column 5 follows at 41.
    assert_eq!(first_dark_at(Model::Dmg, 40, 0, 124), Some(41));
}

/// An LCDC.5 change is the dot it lands on, on that line only: a set that
/// comes too late for its own line's start leaves every later line's start
/// alone. Gambatte `window/late_reenable_scx3_2` [cgb04c] (WX 7, SCX 3, the
/// set landing on the start dot): that line is bare and the next starts the
/// window; the oracle shows the window on every later line. LCDC.5 is
/// cleared in line 2's mode 2 and set again from `dot`.
#[test]
fn a_late_lcdc5_set_does_not_reach_later_lines() {
    for model in [Model::Dmg, Model::Cgb] {
        for dot in 80..140 {
            let mut p = if model.is_cgb() {
                cgb_on(0xF1)
            } else {
                dmg_on(0xF1)
            };
            p.write(0xFF4A, 0);
            p.write(0xFF4B, 7);
            p.write(0xFF43, 3);
            for r in 0..8 {
                set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // window: BLACK
            }
            for col in 0..32 {
                set_map(&mut p, 0x1C00, 0, col, 2);
            }
            run_to(&mut p, 2, 40);
            mcycle_write(&mut p, 0xFF40, 0xD1);
            run_to(&mut p, 2, dot);
            mcycle_write(&mut p, 0xFF40, 0xF1);
            finish_line(&mut p);
            for line in 3..6 {
                render_line(&mut p, line);
                assert_eq!(
                    px(&p, usize::from(line), 0),
                    BLACK,
                    "{model:?} set from dot {dot}: line {line} has the window"
                );
            }
        }
    }
}

/// One comparator takes WX at one instant for every WX: a `$FF` write
/// cancels a WX 15 start until eight dots after it cancels a WX 7 one (the
/// match is eight pixels later), on both models; WX 7 matches before the
/// first output pixel, WX 15 after it. Gambatte
/// `late_wx_wx03_{1,2}`, `late_wx_scx3_{2,3}` (WX 7) and `late_wx_wx0f_{1,2}`,
/// `late_wx_ff_0f_{1,2}` (WX 15) bracket both on both models four dots apart;
/// sheet 27 (PUKY/NOGY into PYCO) has no term that depends on WX.
#[test]
fn a_wx_write_reaches_the_match_at_one_offset_for_every_wx() {
    fn cut(model: Model, wx: u8) -> u16 {
        (60..160)
            .find(|&d| {
                let mut p = if model.is_cgb() {
                    cgb_on(0xB1)
                } else {
                    dmg_on(0xB1)
                };
                p.write(0xFF4A, 0);
                p.write(0xFF4B, wx);
                run_to(&mut p, 2, d);
                mcycle_write(&mut p, 0xFF4B, 0xFF);
                finish_line(&mut p) >= 258
            })
            .expect("a write late enough leaves the start")
    }
    for model in [Model::Dmg, Model::Cgb] {
        assert_eq!(cut(model, 15), cut(model, 7) + 8, "{model:?}");
    }
}

/// The object alignment wait on a WX = 0 window is measured on the window's
/// tiles: the tile under the object's first pixel (Pan Docs "OBJ penalty
/// algorithm", step 1, "the tile (background or window) that The Pixel is
/// within"), window pixel `7` at x 0, `8 + SCX & 7` under a fine scroll
/// (mealybug `m3_window_timing_wx_0`). OAM X 17 puts that pixel at x 9.
#[test]
fn a_wx0_window_aligns_objects_on_its_own_tiles() {
    fn obj_cost(scx: u8, x: u8) -> u16 {
        let line = |obj: bool| {
            let mut p = dmg_on(0xB3); // window, OBJ, BG on; tiles at $8000
            p.write(0xFF4A, 0);
            p.write(0xFF4B, 0);
            p.write(0xFF43, scx);
            if obj {
                sprite(&mut p, 0, 18, x, 2, 0);
            }
            render_line(&mut p, 2)
        };
        line(true) - line(false)
    }
    // SCX 0: x 9 is window pixel 16, a tile's first: a wait of 7 - 2. SCX
    // 4: window pixel 12 at x 0, x 9 is pixel 21, two pixels from its
    // tile's right edge: no wait.
    assert_eq!(obj_cost(0, 17), obj_cost(4, 17) + 5);
}

/// A CGB LCDC.5 clear landing in a started restart calls it off on the dot
/// it lands, whatever WX: the line is `min(L - T, 6)` dots over bare for a
/// WX 15 start as for a WX 7 one (gambatte `late_disable_early_scx03_wx0f_1`
/// +0, `late_disable_early_scx03_wx12_2` at least +1,
/// `late_disable_late_scx03_wx12_2` at least +5, `late_disable_scx2_1` at
/// most +5 [cgb04c]).
#[test]
fn a_cgb_clear_calls_the_restart_off_where_it_lands_for_every_wx() {
    fn extra(wx: u8, d: u16) -> u16 {
        let mut p = cgb_on(0xB1);
        p.write(0xFF4A, 0);
        p.write(0xFF4B, wx);
        run_to(&mut p, 2, d);
        mcycle_write(&mut p, 0xFF40, 0x91);
        finish_line(&mut p)
    }
    let wx7: Vec<u16> = (86..112).map(|d| extra(7, d)).collect();
    let wx15: Vec<u16> = (94..120).map(|d| extra(15, d)).collect();
    assert_eq!(wx7, wx15);
}

/// The CGB samples LCDC.5 with the WX match: a set landing while an object
/// fetch on the pixel after the match holds the pipeline starts no window,
/// as it starts none without the object (a CGB set must land by the match:
/// gambatte `late_reenable_1`, `late_reenable_scx3_2` [cgb04c]). Window from
/// pixel 8 (WX 15), object at pixel 8.
#[test]
fn a_cgb_late_set_during_an_object_fetch_starts_no_window() {
    fn window_drawn(obj: bool, d: u16) -> bool {
        let mut p = cgb_on(0xF3); // window on, map 9C00, OBJ on, tiles at $8000
        p.write(0xFF4A, 0);
        p.write(0xFF4B, 15);
        for r in 0..8 {
            set_tile_row(&mut p, 0, 2, r, 0xFF, 0xFF); // tile 2: colour 3
        }
        for col in 0..32 {
            set_map(&mut p, 0x1C00, 0, col, 2);
        }
        if obj {
            sprite(&mut p, 0, 18, 16, 3, 0); // tile 3: transparent
        }
        run_to(&mut p, 2, 40); // the window-Y latch set on line 0
        mcycle_write(&mut p, 0xFF40, 0xD3);
        run_to(&mut p, 2, d);
        mcycle_write(&mut p, 0xFF40, 0xF3);
        finish_line(&mut p);
        let bg = px(&p, 2, 0);
        (16..150).any(|x| px(&p, 2, x) != bg)
    }
    for d in 80..130 {
        assert_eq!(
            window_drawn(true, d),
            window_drawn(false, d),
            "set from dot {d}"
        );
    }
}
