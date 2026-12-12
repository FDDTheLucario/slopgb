// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The window machine's internals: the window-mode latch's episodes, the
//! request flip-flop's clocking, the start and its restart, the pixel
//! counter's edges (a second `impl Ppu` block; the fields are in
//! `render/window.rs`).

use super::*;

impl Ppu {
    /// The window logic's LCDC.5 follows the pipeline's render view.
    pub(super) fn window_enable_follows(&mut self) {
        let enable = self.eff.render_lcdc & WIN_EN != 0;
        let w = &mut self.window;
        if enable == w.enable {
            return;
        }
        w.enable_before = w.enable;
        w.enable = enable;
        // Both callers run between dots (`tick` lands the render view before
        // it advances `dot`): the change is the next dot's.
        w.enable_dot = self.dot + 1;
        if enable {
            if !self.render.active || self.glitch_line {
                self.window_mode_set_if_requested();
            }
        } else {
            self.window_mode_clear();
        }
    }

    /// Outside the pixel transfer a held request sets the window-mode latch
    /// as soon as LCDC.5 allows it: an episode with nothing to draw. Without
    /// it 9 DMG rows fail: age `stat-mode-window-dmgC` (verified on DMG-CPU
    /// C) and gambatte `window/on_screen/wxA6_late_we_reenable_{1,2,3}`,
    /// `wxA6_weoff_at_xposA6`, `m2int_wxA6_scx5_m3stat_1` [dmg08].
    pub(super) fn window_mode_set_if_requested(&mut self) {
        let w = &self.window;
        if w.request && w.enable && !w.active {
            self.window_episode_start();
        }
    }

    /// The window-mode latch is held clear (LCDC.5 off, a line start). On a
    /// CGB the restart ends with window mode: one still running is called
    /// off where the clear lands, the line as many dots longer as it ran,
    /// whatever WX (`min(L - T, 6)`: gambatte `late_disable_scx2_1` at most
    /// +5, `late_disable_late_scx03_wx12_2` at least +5,
    /// `late_disable_early_scx03_wx12_2` at least +1,
    /// `late_disable_early_scx03_wx0f_1` +0 [cgb04c]). The DMG's restart
    /// latch has no LCDC.5 input (sheet 27, RYDY) and runs its six dots.
    pub(super) fn window_mode_clear(&mut self) {
        if !self.window.active {
            return;
        }
        if self.model.is_cgb() && self.window.restarting {
            self.window_call_off();
        }
        self.window_episode_end();
    }

    /// The window-mode latch falls.
    pub(super) fn window_episode_end(&mut self) {
        self.window.active = false;
    }

    /// The window-mode latch rises: the row counter steps to the row this
    /// episode draws. `on_screen/wx17_weoff_wxA5_weon` [cgb04c] line 103:
    /// the fetch already under way when an LCDC.5 clear ends the episode
    /// still reads the episode's row.
    pub(super) fn window_episode_start(&mut self) {
        let w = &mut self.window;
        w.active = true;
        w.row = w.row.wrapping_add(1);
    }

    /// CGB: the restart is called off (`Self::window_mode_clear`).
    pub(super) fn window_call_off(&mut self) {
        let Some(mut bg) = self.window.set_aside.take() else {
            return;
        };
        bg.mode3_dot = self.render.mode3_dot;
        bg.pos_dot = self.render.pos_dot;
        self.render = *bg;
        let w = &mut self.window;
        w.restarting = false;
        w.started = false;
        w.fetching = false;
        w.leaving = false;
        w.active = false;
        w.request = false;
    }

    /// The line's last pixel is the next to leave the pipe.
    pub(super) fn at_last_position(&self) -> bool {
        let r = &self.render;
        r.lx == 159 && r.bg_count > 0 && r.discard == 0 && self.fine_scroll_locked()
    }

    /// Clock the last pixel-clock edge's sample into the request flip-flop.
    /// The comparator reads WX as it stands when the request is taken, on
    /// the dot after the match, except on a single-speed CGB, which reads it
    /// on the match's own dot, for every WX (`late_wx*`: the CGB
    /// single-speed write to a WX 7 window reaches the match a dot later
    /// than the DMG's, the double-speed one as the DMG's; one comparator,
    /// sheet 27 PUKY/NOGY, whatever WX: `late_wx_wx0f_{1,2}` and
    /// `late_wx_ff_0f_{1,2}` bracket WX 15 four dots apart).
    pub(super) fn window_clock_sample(&mut self) -> Option<Sample> {
        let s = self.window.sample.take()?;
        let wx = if self.model.is_cgb() && !self.ds {
            s.wx
        } else {
            self.eff.wx
        };
        self.window.request = s.latch && s.h == wx;
        Some(s)
    }

    /// Whether the window-mode latch sets on this dot. The DMG takes LCDC.5
    /// on the start's own dot, and a set landing inside it still starts the
    /// window a dot late (`m3_lcdc_win_en_change_multiple_wx`, the DMG-blob
    /// photograph, lines 16 and 44; without it that row and gambatte
    /// `window/late_reenable_scx5_2` [dmg08] fail); a CGB's request took
    /// LCDC.5 with the match ([`Self::window_edge`]).
    pub(super) fn window_start_fires(&self) -> bool {
        let w = &self.window;
        if self.model.is_cgb() {
            w.request
        } else {
            w.enable && (w.request || (w.request_before && w.enable_dot == self.dot))
        }
    }

    /// The pipeline dot (`pos_dot`) a WX = 0 request rises on: the walk's
    /// second, or the one the window-Y latch reaches the comparator on if
    /// later.
    pub(super) fn window_wx0_rise(&self) -> u16 {
        let origin = self.dot - self.render.pos_dot;
        let w = &self.window;
        let seen = if w.y_latch_line == self.line {
            (w.y_latch_dot + line_clock::WY_LATCH_LAG).saturating_sub(origin)
        } else {
            0
        };
        seen.max(FIRST_SAMPLE_DOT + 1)
    }

    /// A WX = 0 start comes on the dot its request rose on, before the
    /// fine-scroll discard is over: the discard falls on the window's
    /// pixels (Pan Docs, Window.md: switched to before the fine scroll
    /// adjustment, shifted left by `SCX & 7`), and a pixel more under a fine
    /// scroll, which puts every later pixel a dot later (mealybug
    /// `m3_window_timing_wx_0`, the DMG-blob and CPU CGB C photographs: "the
    /// window activating one T-cycle later when WX = 0 and SCX > 0";
    /// gbmicrotest `win0_scx3_{a,b}`, STAT reads a M-cycle apart around the
    /// line's end checked on DMG-CPU-08, give the line its length; the
    /// photographs place the extra dot as a pixel, not a later start). From
    /// a late window-Y latch the
    /// start waits for the latch (`late_scx_late_wy_FFto4_ly4_wx00_*`).
    pub(super) fn window_wx0_due(&self) -> bool {
        let Some(rise) = self.window.wx0_rise else {
            return false;
        };
        self.render.pos_dot >= rise
    }

    /// LCDC.5 as a WX = 0 start reads it: the DMG on the dot, a CGB as it
    /// stood a dot earlier, where its request takes LCDC.5 with the match
    /// (`Self::window_edge`). The CGB's dot-old read is oracle only: no gbtr
    /// row or golden line moves without it; a CGB WX = 0 window with LCDC.5
    /// set on the start's own dot, read in STAT or photographed, would settle
    /// it.
    pub(super) fn window_wx0_enabled(&self) -> bool {
        let w = &self.window;
        if self.model.is_cgb() && w.enable_dot == self.dot {
            w.enable_before
        } else {
            w.enable
        }
    }

    /// The line's fine scroll: as the walk locked it, or as it stands while
    /// the walk is still on.
    pub(super) fn window_fine(&self) -> u8 {
        if self.fine_scroll_locked() {
            self.fine_scroll_value() & 7
        } else {
            self.eff.scx & 7
        }
    }

    /// The window start: the pipe is emptied and the fetcher restarts on
    /// window column 0; the pixel clock holds until that fetch loads its
    /// tile. The pipeline's other counters run on through the restart
    /// (`pos_dot` equals `mode3_dot` on a window line, and a prefill object
    /// is fetched during it). Oracle only (its v36 states): no row moves when
    /// that object waits for the restart's end; a STAT row or photograph with
    /// an object at OAM X 0-7 over a WX 0-7 window would settle it.
    pub(super) fn window_restart(&mut self) {
        let h = self.window.h;
        let wx0 = self.window.wx0_rise.is_some();
        let fine = self.window_fine();
        let (drop, grid) = if wx0 {
            // A WX = 0 start: window pixel `7 + SCX & 7` at output position
            // 0, one more under a fine scroll; objects align on the window's
            // tiles from that pixel (Pan Docs "OBJ penalty algorithm", step
            // 1: the tile, background or window, under the object's first
            // pixel).
            let drop = 7 + fine + u8::from(fine > 0);
            (drop, i16::from(drop))
        } else {
            // WX 1-166: the window's first `8 - H` pixels drop (one more
            // fails 55 rows: `dmg-acid2`, `cgb-acid2`, age
            // `stat-mode-window-*` on every verified model) and objects take
            // the grid from H (one less fails 11 [cgb04c] rows, gambatte
            // `sprites/space/10spritesPrLine_wx*_m3stat_ds_*` and mealybug
            // `m3_lcdc_tile_sel_win_change{,2}` [Cgb]).
            (8u8.saturating_sub(h), 8 - i16::from(h))
        };
        let aside = self.model.is_cgb().then(|| Box::new(self.render.clone()));
        let r = &mut self.render;
        r.phase = FetchPhase::TileNoWait;
        r.fetch_x = 0;
        r.first_discard = false;
        r.discard = drop;
        r.penalty_tiles = 0;
        r.bg_count = 0;
        self.lock_fine_scroll();
        self.window_episode_start();
        let w = &mut self.window;
        w.fetching = true;
        w.leaving = false;
        w.started = true;
        w.restarting = true;
        w.start_lx = self.render.lx;
        w.grid = grid;
        if wx0 {
            // The counter reads `x + 8` on the output pixels from here on:
            // held through the fine-scroll pixels still to drop.
            w.h = 1;
            w.h_hold = fine + u8::from(fine > 0);
        }
        w.set_aside = aside;
        self.m0_unflip();
    }

    /// A pixel-clock edge: record the comparator's inputs for the request
    /// flip-flop and step the pixel counter (held at 0 until the fine-scroll
    /// discard is over). A CGB's request takes LCDC.5 with the match: a set
    /// must land by the match (`late_reenable_1`, `late_reenable_scx3_2`
    /// [cgb04c]), also when an object fetch holds the pixel clock after it,
    /// and a match with LCDC.5 clear neither starts the window nor holds a
    /// tile load (`cgb-acid2`'s footer, below its chin).
    pub(super) fn window_edge(&mut self, tile_end: bool) {
        let latch = self.window_latch_seen() && (!self.model.is_cgb() || self.window.enable);
        let locked = self.fine_scroll_locked();
        let w = &mut self.window;
        w.sample = Some(Sample {
            h: w.h,
            latch,
            wx: self.eff.wx,
            tile_end,
        });
        if w.h_hold > 0 {
            w.h_hold -= 1;
        } else if locked {
            w.h = w.h.saturating_add(1);
        }
    }

    /// The window-Y latch as the comparator sees it on this dot: two dots
    /// after the compare that set it (`line_clock::WY_LATCH_LAG`).
    pub(super) fn window_latch_seen(&self) -> bool {
        let w = &self.window;
        w.y_latch
            && (w.y_latch_line != self.line || w.y_latch_dot + line_clock::WY_LATCH_LAG <= self.dot)
    }

    /// A start is still to come on this line: the comparator will match (or
    /// has, and the request is not yet taken) with the window-mode latch
    /// clear and LCDC.5 on. A CGB start at WX 166 still lengthens the line
    /// (at 165 as the last, age `stat-mode-window-{cgbBCE,ds-cgbBCE,ncmBCE}`
    /// [Cgb, CgbE] and gambatte `window/m2int_wxA6_scx{2,3,5}_m3stat_2`
    /// [cgb04c] fail). The DMG's match on the last position starts no
    /// restart: oracle only here, no row moves with 166 as the DMG's last
    /// either (a DMG STAT read at the end of a WX 166 line with SCX 2-5
    /// would settle it).
    pub(super) fn window_start_ahead(&self) -> bool {
        let w = &self.window;
        if w.active || !w.enable || !self.render.active {
            return false;
        }
        if w.wx0_rise.is_some() {
            return true;
        }
        let last = if self.model.is_cgb() {
            LAST_H - 1
        } else {
            LAST_H - 2
        };
        let wx = self.eff.wx;
        if let Some(s) = w.sample
            && s.latch
            && s.h == wx
            && wx <= last
        {
            return true;
        }
        self.window_latch_seen() && wx >= w.h && wx <= last
    }

    /// The tile-load hold: a comparator match that starts no window on a
    /// tile's last pixel holds the next tile's load for a pixel, so one
    /// colour-0 pixel shows and the rest of the line moves a pixel right
    /// (`m3_lcdc_win_en_change_multiple_wx`, DMG-blob photograph lines 15
    /// and 39). Taken for WX above 7 only: below it the match falls among
    /// the pixels the pipe drops before output position 0. A CGB's request
    /// carries LCDC.5, so it holds only for a re-match inside a window
    /// already drawing (mealybug `m3_wx_4_change_sprites` [Cgb]: the
    /// colour-0 pixels at `x = LY - 7` on the lines `LY & 7 = 4`; `cgb-acid2`
    /// keeps its tile grid under a match with LCDC.5 clear).
    pub(super) fn window_holds_tile_load(&self, s: Sample) -> bool {
        self.window.request && s.tile_end && s.h > 7
    }

    /// Output the held load's colour-0 pixel: a pixel-clock edge with the
    /// FIFO untouched.
    pub(super) fn window_hold_pixel(&mut self) {
        self.output_pixel(0, 0);
        self.advance_lx();
        self.window.request_before = self.window.request;
        self.window_edge(false);
    }
    /// The background tile column the first fetch after a mid-line window
    /// end reads, as the tile counter `fetch_x` (added to `SCX >> 3`).
    ///
    /// The BG map's X address is the pixel counter summed with SCX, bits 3-7
    /// of the sum (furrtek's DMG-CPU B schematics, sheet 26: the adder
    /// ATAD..ACUL of H0-7 and FF43_D0-7 drives MA0-4). Here the fetched tile
    /// is the BG tile under the output position its first pixel will take,
    /// the pixels still queued in the pipe included (none after a restart the
    /// clear cut off), plus the pipeline's one-dot DMG lag that `bg_map_col`'s
    /// position form also carries (anchor 7 against the CGB's 6): the DMG
    /// forms the address on the tile-number read's dot, a CGB on the step's
    /// first dot, as for every BG fetch. No row moves with the two lags
    /// swapped; the oracle agrees:
    /// probes clearing LCDC.5 at `p` 130 and 146 under SCX 0-15 and WX 8-40
    /// (`docs/rederivation/ppu-window/fix_probes.py`, `perline`) put every
    /// line's column on this sum, `+ 1` on the DMG and `+ 0` on the CGB;
    /// a photograph scanning the clear across one tile under SCX 1-7 would
    /// settle it.
    pub(super) fn window_bg_column_after(&self) -> u8 {
        let r = &self.render;
        let lag = u8::from(!self.model.is_cgb());
        ((r.lx + r.bg_count + (self.fine_scroll_value() & 7) + lag) >> 3) & 31
    }
}
