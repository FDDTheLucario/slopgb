// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `render_tests` — window tests (split for file size).

use super::*;

#[test]
fn window_costs_6_dots() {
    let mut p = dmg_on(0xB1); // window on, map 0x9800 for both
    p.write(0xFF4A, 0); // WY=0
    p.write(0xFF4B, 87); // WX: window from pixel 80
    let v0 = render_line(&mut p, 2);
    // Window-stalled lines flip 1 dot before the pipe end (262).
    assert_eq!(v0, 261);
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
    // Line 10: WX=5 early (dot 58), WX=10 at dot 100, WX=80 at dot 196.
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

/// Window at WX=15 (pixel 8); WIN_EN staged off so the render view takes
/// the clear while the window tile covering pixels 24-31 pops and the fetch
/// for 32-39 is past its first dot. That fetch still draws the window; the
/// next fetch's first dot ends it and forms the BG column from the output
/// position (SameBoy `GB_FETCHER_GET_TILE_T1`,
/// `(SCX + position_in_line + 8 - cgb) / 8`), without re-showing the columns
/// the window covered.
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
    // Window triggers at dot 105 (lx==8); window pixel x pops at dot
    // 103+x. Stage the disable at state(124): eff commits at dot 127,
    // while the window tile covering 24-31 pops.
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
    // DMG aborted-window line: the flip lead drops to 0 (end 262).
    assert_eq!(v0, 262, "the 6-dot window penalty is not refunded");
}

/// After a mid-line disable, re-enabling WIN_EN with WX pointing at a
/// not-yet-drawn pixel retriggers the window — drawing the *next*
/// window row on the same scanline (doc §WIN_EN; gambatte plotPixel
/// increments winYPos on every activation).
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
    assert_eq!(p.win_line, 3, "retrigger advanced the line counter");
    // Re-enabled same line: aborted + restarted, DMG lead 0 (end 268).
    assert_eq!(v0, 268, "two window starts: 256 + 6 + 6");
}

/// The window line counter increments at each activation (gambatte
/// plotPixel ++winYPos, init 0xFF at frame start), not at line end:
/// WX=166 activates every line — advancing the counter — even though
/// at most the last pixel can show window output.
#[test]
fn wx_166_advances_window_line_counter_every_line() {
    let mut p = cgb_on(0xB1); // native CGB: no DMG carryover quirk
    p.write(0xFF4A, 0); // WY=0
    p.write(0xFF4B, 166);
    render_line(&mut p, 0);
    assert_eq!(p.win_line, 0, "line 0 activation: 0xFF + 1");
    let v0 = render_line(&mut p, 1);
    assert_eq!(p.win_line, 1);
    assert_eq!(v0, 261, "CGB: the WX=166 start stalls the line end 6 dots");
    p.write(0xFF4B, 15); // normal WX on line 2
    render_line(&mut p, 2);
    assert_eq!(p.win_line, 2, "line 2 draws window row 2: rows 0-1 skipped");
}

/// DMG WX=166 quirk: the start request raised at the match cannot be
/// consumed before the pipeline ends (gambatte handleWinDrawStartReq
/// honors requests at xpos >= 167 only on CGB), so the match line
/// shows no window pixel and, on the derived clock, is a bare line's
/// length (m2int_wxA6_scx{2,3}_m3stat_{1,2} [dmg08]). The request survives to
/// the next line, which starts with the window drawing from the
/// left edge (gambatte M3Start::f0; on_screen/wxA6_wy00), re-arms
/// itself at its own match, and the chain repeats — one window row
/// per line.
#[test]
fn dmg_wx_166_no_window_pixels_counter_advances() {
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
    assert_eq!(v0, 254, "DMG, derived clock: the match holds nothing up");
    assert_eq!(px(&p, 1, 159), WHITE, "no window pixel on the match line");
    assert_eq!(p.win_line, 0, "the activation still counted a row");
    let v0 = render_line(&mut p, 2);
    assert_eq!(px(&p, 2, 0), BLACK, "carryover: window from the left edge");
    assert_eq!(px(&p, 2, 159), BLACK);
    assert_eq!(p.win_line, 1, "mode-3 start consumed the request: ++row");
    assert_eq!(v0, 254, "the re-armed match holds nothing up either");
    // The carried-over activation suppresses the line's own match
    // increment but re-arms the request: one row per line.
    render_line(&mut p, 3);
    assert_eq!(px(&p, 3, 0), BLACK);
    assert_eq!(p.win_line, 2);
}

/// A WY write schedules its compare for the next 4-dot boundary (SameBoy
/// `wy_check_scheduled`), so a mid-line write that matches LY arms the frame
/// latch even though no fixed per-line sample point is anywhere near it — and
/// a value that is gone again by that boundary does not.
#[test]
fn mid_line_wy_write_arms_the_frame_latch_at_its_scheduled_check() {
    // WY matches LY only between two boundaries and is gone by the next one:
    // no compare ever sees the match, so the window never arms.
    let mut p = dmg_on(0xB1);
    p.write(0xFF4B, 87); // window at pixel 80
    p.write(0xFF4A, 200); // WY: no match anywhere
    run_to(&mut p, 2, 100);
    p.write(0xFF4A, 2);
    p.write(0xFF4A, 200); // moved away before the scheduled compare runs
    let v0 = render_line(&mut p, 3);
    assert_eq!(v0, 254, "no compare saw the match: the window stays bare");
    // A WY write left standing arms the latch at its scheduled compare, and
    // the latch is sticky for the rest of the frame.
    run_to(&mut p, 4, 100);
    p.write(0xFF4A, 4);
    run_to(&mut p, 5, 0);
    p.write(0xFF4A, 200);
    let v0 = render_line(&mut p, 6);
    assert_eq!(v0, 261, "the scheduled compare armed the frame latch");
}

/// The scheduled compare has to land before the window's WX comparator match
/// to catch that line: a WY write whose 4-dot boundary falls past the match
/// leaves the line bare, and the window only draws from the next line on.
#[test]
fn wy_write_past_the_wx_match_misses_its_own_line() {
    // Window at pixel 80 → WX match at dot 177 on CGB.
    let mut p = cgb_on(0xB1);
    p.write(0xFF4B, 87);
    p.write(0xFF4A, 200);
    // Commit WY=2 at dot 177: the next 4-dot boundary (180) is past the match.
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
    assert_eq!(v0, 261, "the compare landed before the WX match");
}

/// WX reaches the pipeline one dot later than the palette strobe
/// (see `stage_write`): a WX=LY rewrite committing at the WX=6
/// prefill comparator dot beats the wx=6 match but not the wx=5 one
/// (mealybug m3_wx_4/5/6_change).
#[test]
fn wx_commit_is_one_dot_later_than_palettes() {
    for (early_wx, hits) in [(5u8, true), (6, false)] {
        let mut p = dmg_on(0xB1);
        p.write(0xFF4A, 0);
        p.write(0xFF4B, early_wx);
        // Stage WX=200 at state(92): the +1 commit lands at dot 96 =
        // prefill position dot for WX=6 (mode-3 dot 12), one past
        // the WX=5 dot (11).
        run_to(&mut p, 2, 92);
        mcycle_write(&mut p, 0xFF4B, 200);
        let v0 = finish_line(&mut p);
        if hits {
            assert_eq!(v0, 261, "wx=5 matched at dot 95, before the commit");
        } else {
            assert_eq!(v0, 261, "wx=6's match dot 96 already saw the rewrite");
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
    // Window tile boundaries at pixels 8, 16, 24...; pixel 16 pops
    // at dot 119 with bg_count == 8. Stage WX=23 so the comparator
    // matches lx==16 exactly there.
    run_to(&mut p, 2, 112);
    mcycle_write(&mut p, 0xFF4B, 23);
    let v0 = finish_line(&mut p);
    assert_eq!(px(&p, 2, 15), BLACK, "window before the reactivation");
    assert_eq!(px(&p, 2, 16), BLACK, "the inserted zero pixel");
    assert_eq!(px(&p, 2, 17), BLACK, "window resumes, shifted one dot");
    // The injected pixel replaces a FIFO pixel at the line's tail:
    // mode-3 length is unchanged.
    assert_eq!(v0, 261, "zero pixel does not extend mode 3");
}

/// LCDC.0 does not gate the window *machine* on DMG: with BG/window
/// display disabled the pixels blank, but the fetch stall and the
/// line-counter advance still happen (gambatte ppu.cpp lcdcWinEn
/// checks only LCDC.5; the bgen bit masks pixels at output).
#[test]
fn dmg_lcdc0_off_window_still_stalls_and_counts() {
    let mut p = dmg_on(0xB0); // window on, BG/window display off
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 87); // window from pixel 80
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 261, "window penalty applies with LCDC.0 clear");
    assert_eq!(p.win_line, 2, "line counter advances (lines 0-2)");
    assert_eq!(px(&p, 2, 80), WHITE, "pixels blank through LCDC.0");
}

#[test]
fn cgb_dmg_compat_lcdc0_gates_window() {
    // DMG compatibility mode: LCDC.0 clear blanks BG *and* window
    // pixels (Pan Docs "LCDC.0 — BG and Window enable/priority"), but
    // the window *machine* — trigger, 6-dot stall, line counter — only
    // looks at LCDC.5, exactly as on DMG (gambatte lcdcWinEn).
    let mut p = cgb_on(0xB0); // LCD on, window on, LCDC.0 = 0
    p.set_dmg_compat(true);
    p.write(0xFF4A, 0); // WY = 0
    p.write(0xFF4B, 87); // WX: window from pixel 80
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 261, "window stall applies in compat mode, LCDC.0=0");
    assert_eq!(p.win_line, 2, "line counter advances (lines 0-2)");
    assert_eq!(px(&p, 2, 80), CGB_WHITE, "pixels blank through LCDC.0");

    // Native CGB mode: LCDC.0 is only priority — window unaffected.
    let mut p = cgb_on(0xB0);
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 87);
    let v0 = render_line(&mut p, 2);
    assert_eq!(v0, 261, "native CGB: window triggers despite LCDC.0=0");
    assert_eq!(p.win_line, 2, "lines 0, 1 and 2 advanced the counter");
}

#[test]
fn window_start_preempts_same_dot_sprite_trigger() {
    // m3_lcdc_win_map_change band 8 (sprite X=8, WX=7): the WX match
    // and the sprite trigger land on the same dot (97), and the
    // reference shows the window's first tile fetched *before* the
    // sprite stall — its NO read sits at dot 99, ahead of a write
    // whose eff commit lands at 107 — so the window start preempts
    // the sprite fetch on the shared dot.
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
    sprite(&mut p, 0, 18, 8, 2, 0); // X=8: triggers at lx 0 (dot 97)
    run_to(&mut p, 0, 2); // latch WY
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
        "window col 0 NO read at dot 99 precedes the toggle: old map"
    );
}

#[test]
fn wx7_window_trigger_survives_prefill_sprite_stall() {
    // LCD + WIN (map $9C00) + unsigned tiles + OBJ + BG.
    let mut p = dmg_on(0xF3);
    // Window line counter reaches 2 on line 2 (one activation per
    // line from line 0): the window fetch reads tile row 2.
    set_tile_row(&mut p, 0, 0, 2, 0xFF, 0xFF); // tile 0: black (window)
    for col in 0..32 {
        set_map(&mut p, 0x1800, 0, col, 1); // BG: tile 1 = white
        set_map(&mut p, 0x1C00, 0, col, 0); // window: tile 0 = black
    }
    p.write(0xFF4A, 0); // WY = 0
    p.write(0xFF4B, 7); // WX = 7: window from lx 0
    sprite(&mut p, 0, 18, 1, 2, 0); // X=1 prefill sprite, transparent
    run_to(&mut p, 0, 2); // latch WY at line 0 dot 2
    render_line(&mut p, 2);
    assert_eq!(
        px(&p, 2, 0),
        BLACK,
        "window starts: the WX=7 match shifted by the 10-dot stall"
    );
    assert_eq!(px(&p, 2, 100), BLACK, "window holds to the right edge");
}

/// Clearing LCDC.5 on a line the window is not armed for (WY never matched)
/// has nothing to abort: the line renders exactly as without the write
/// (SameBoy only acts on WIN_EN for a `wy_triggered` window, display.c:1910).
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
/// must land on the line's real flip: the WX comparator fires the dot AFTER
/// the pixel at `WX - 7` pops, so a pending start costs that dot on top of the
/// 6-dot fetch restart (age stat-mode-window WX 162-166: the read before the
/// start projected one dot short of the flip the render then took).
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

/// An LCDC.5 clear reaching a window fetch past its first dot leaves that
/// fetch drawing the window; the window ends on the next fetch's first dot
/// (SameBoy `GB_FETCHER_GET_TILE_T1`: `if (!(LCDC & WIN_ENABLE))
/// wx_triggered = false`). gambatte `on_screen/wx17_weoff_wxA5_weon` [Cgb].
#[test]
fn window_clear_after_a_fetchs_first_dot_keeps_that_tile() {
    let mut p = cgb_on(0xF1); // window map 9C00, window on, BG map 9800
    p.write(0xFF4A, 0);
    p.write(0xFF4B, 23); // window from pixel 16
    for row in 0..8 {
        set_tile_row(&mut p, 0, 2, row, 0xFF, 0xFF);
    }
    for col in 0..32 {
        set_map(&mut p, 0x1C00, 0, col, 2);
    }
    run_to(&mut p, 2, 84);
    while !(p.render.win_mode
        && p.render.lx >= 40
        && p.render.phase_of() == super::super::FetchPhase::TileNo)
    {
        p.tick();
    }
    let tile = usize::from(p.render.lx) + usize::from(p.render.bg_count);
    p.eff.render_lcdc &= !0x20;
    p.window_abort_render();
    finish_line(&mut p);
    assert_eq!(
        px(&p, 2, tile),
        BLACK,
        "the in-flight fetch draws the window"
    );
    assert_eq!(px(&p, 2, tile + 7), BLACK);
    assert_eq!(px(&p, 2, tile + 8), CGB_WHITE, "the next fetch is BG");
}

/// The DMG takes LCDC.5 on a window tile-number read's own dot, as it takes
/// the map selects: a clear landing by then ends the window before that
/// tile, one landing a dot later after it. Window from pixel 8, its fourth
/// tile (pixels 32-39) read on dot 128; a write from dot `s` lands on
/// `s + 7`.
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
    assert_eq!(window_end(120), 32, "lands on the step's first dot");
    assert_eq!(window_end(121), 32, "lands on the read dot");
    assert_eq!(window_end(122), 40, "lands after the read: that tile shows");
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
