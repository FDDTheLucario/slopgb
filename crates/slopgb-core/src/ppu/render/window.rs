// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The window machine, as the DMG netlist draws it (furrtek's DMG-CPU B
//! schematics, sheets 21, 24 and 27; docs/rederivation/ppu-window.md,
//! "Specification"):
//!
//! - the window-Y latch: `LY == WY` with LCDC.5 on, sampled every fourth dot
//!   and held for the rest of the frame;
//! - the pixel counter `H` and its comparator against WX, ANDed with that
//!   latch, sampled by a request flip-flop on every pixel-clock edge;
//! - the window-mode latch, set by the request while LCDC.5 is on and held
//!   clear while it is off or a line starts; setting it restarts the fetcher
//!   on the window map and stops the pixel clock for the restarted fetch;
//! - the window row counter, one step each time the window-mode latch rises,
//!   preset to -1 in VBlank.
//!
//! The pixel pipeline (`render.rs`, `render/`) keeps its fetcher, FIFO,
//! fine-scroll hunt and object fetches; a window start drives them through
//! `Render`'s own fields: it empties the pipe and restarts the fetcher, and
//! the pipe pops again when the restarted fetch loads its tile.

use super::*;
use crate::ppu::line_clock;

mod machine;
mod state;

pub(super) use state::{
    EarlierRender, render_bytes_after_fetch_x, render_bytes_after_prefill,
    render_bytes_before_prefill,
};

/// LCDC bit 5, the window enable.
const WIN_EN: u8 = super::super::LCDC_WIN_ENABLE;

/// Dots the window start holds the pixel clock for: the restarted fetch's
/// three reads (Pan Docs "Rendering", mode 3: "after the last non-window
/// pixel is emitted, a 6-dot penalty is incurred"). Rows: the 98
/// `window/m2int_*_m3stat` reads without objects put it in 5..6
/// (`m2int_wx07_m3stat_ds_{1,2}`), the DMG photograph of
/// `m3_lcdc_win_en_change_multiple_wx` at 6.
const RESTART_DOTS: u16 = 6;

/// The pipeline's own dot count (`Render::pos_dot`, which skips stalled
/// dots) on the pixel clock's first edge, where a bare line's fine-scroll
/// walk starts. From there every pipeline dot that is not stalled is an
/// edge: the dot after a prefill object's fetch included (the walk then
/// runs a step ahead of `pos_dot`), and on the LCD-on line, whose walk
/// starts four dots before `pos_dot` does, from the same count
/// (`on_screen/wxA6_wy00` [dmg08]: no window on that line).
const FIRST_SAMPLE_DOT: u16 = 5;

/// The H value on which the line's last pixel leaves the pipe.
const LAST_H: u8 = 167;

/// What one pixel-clock edge sampled into the request flip-flop's inputs.
#[derive(Clone, Copy, Default)]
struct Sample {
    /// The pixel counter on the sampled dot.
    h: u8,
    /// The window-Y latch as the comparator saw it.
    latch: bool,
    /// The pipeline's WX on the sampled dot.
    wx: u8,
    /// The pixel that left the pipe was its tile's last.
    tile_end: bool,
}

/// The window machine's state, in the PPU and in the pixel pipeline.
#[derive(Clone)]
pub(in crate::ppu) struct Window {
    /// The window-Y latch: set by a compare that sees `LY == WY` with LCDC.5
    /// on, cleared for VBlank.
    y_latch: bool,
    /// Line and dot of the compare that set [`Self::y_latch`].
    y_latch_line: u8,
    y_latch_dot: u16,
    /// CGB: LCDC.5 as the window-Y compare sees it, and a WY or LCDC write
    /// on its way there: `(value, half-dots left)`.
    compare_enable: bool,
    wy_due: Option<(u8, u8)>,
    enable_due: Option<(bool, u8)>,
    /// The request flip-flop: the comparator's output at the last pixel-clock
    /// edge.
    request: bool,
    /// [`Self::request`] as it stood on the previous pipeline dot.
    request_before: bool,
    /// The last pixel-clock edge's inputs, not yet clocked into the request.
    sample: Option<Sample>,
    /// The window-mode latch.
    active: bool,
    /// The fetch in progress reads the window map and row.
    fetching: bool,
    /// The fetch reads the BG map again from its next tile-number read.
    leaving: bool,
    /// LCDC.5 as the window logic sees it (the pipeline's render view), the
    /// dot it last changed on and its value before that.
    enable: bool,
    enable_dot: u16,
    enable_before: bool,
    /// The window row counter: the row the current (or last) episode draws,
    /// stepped as each episode starts from -1 after VBlank.
    row: u8,
    /// The pixel counter H, and the edges it still holds through (the fine
    /// scroll a WX = 0 window takes over).
    h: u8,
    h_hold: u8,
    /// The dot this pipeline step ran on and its FIFO count before the pop,
    /// checked after the pop for the pixel-clock edge.
    pre_pop: Option<(u16, u8)>,
    /// A window start restarted the fetcher on this line.
    started: bool,
    /// The start's restart is still running.
    restarting: bool,
    /// The output position and mode-3 dot the start happened at.
    start_lx: u8,
    start_m3: u16,
    /// Window pixel index shown at output position 0, as the start set the
    /// tile grid (negative: the window starts right of the left edge).
    grid: i16,
    /// CGB: the BG pipeline a start set aside, restored when an LCDC.5 clear
    /// calls the restart off.
    set_aside: Option<Box<Render>>,
    /// An LCDC.5 clear ended a window on this line after its restart had
    /// loaded the first tile.
    cut_after_load: bool,
    /// A WX = 0 match seen while the pixel counter held 0: the pipeline dot
    /// (`pos_dot`) the request rose on, its start still to come.
    wx0_rise: Option<u16>,
    /// Loaded from a v1-v40 stream, whose pipeline view of LCDC follows the
    /// window block: [`Self::enable`] takes it on the next half-dot.
    enable_unread: bool,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            y_latch: false,
            y_latch_line: 0,
            y_latch_dot: 0,
            compare_enable: false,
            wy_due: None,
            enable_due: None,
            request: false,
            request_before: false,
            sample: None,
            active: false,
            fetching: false,
            leaving: false,
            enable: false,
            enable_dot: 0,
            enable_before: false,
            row: 0xFF,
            h: 0,
            h_hold: 0,
            pre_pop: None,
            started: false,
            restarting: false,
            start_lx: 0,
            start_m3: 0,
            grid: 0,
            set_aside: None,
            cut_after_load: false,
            wx0_rise: None,
            enable_unread: false,
        }
    }
}

impl Ppu {
    /// The window-Y compare instant: called from `step_dot` on every dot for
    /// which `line_clock::wy_compare_dot` is true. The compare reads `wy`,
    /// `lcdc` and `line`, and updates the window-Y condition for the frame.
    ///
    /// The latch is held clear through VBlank (lines 144-153), which covers
    /// line 153's compare on its last dot.
    pub(in crate::ppu) fn window_y_compare(&mut self) {
        if self.line >= 144 {
            self.window.y_latch = false;
            return;
        }
        let wy = self.wy;
        let enable = if self.model.is_cgb() {
            self.window.compare_enable
        } else {
            self.lcdc & WIN_EN != 0
        };
        if enable && wy == self.line && !self.window.y_latch {
            let w = &mut self.window;
            w.y_latch = true;
            w.y_latch_line = self.line;
            w.y_latch_dot = self.dot;
        }
    }

    /// Called once per 8 MHz half-dot while the LCD is on: from `tick` (the
    /// dot-completing half) and from `tick_half` (the other half). Lands a
    /// CGB WY write or LCDC.5 change on the window-Y compare's view
    /// (`line_clock::cgb_write_lag_hd`: from the third compare dot after the
    /// sample in single speed, the second in double speed).
    pub(in crate::ppu) fn window_half_dot(&mut self) {
        if self.window.enable_unread {
            self.window.enable_unread = false;
            self.window.enable = self.eff.render_lcdc & WIN_EN != 0;
            self.window.enable_before = self.window.enable;
        }
        if !self.enabled {
            return;
        }
        let w = &mut self.window;
        if let Some((value, left)) = &mut w.wy_due {
            *left -= 1;
            if *left == 0 {
                self.wy = *value;
                w.wy_due = None;
            }
        }
        if let Some((value, left)) = &mut w.enable_due {
            *left -= 1;
            if *left == 0 {
                w.compare_enable = *value;
                w.enable_due = None;
            }
        }
    }

    /// The architectural FF4A write of `value`, called from `Ppu::write`.
    /// `wy` is the register the CPU reads back and the window-Y compare
    /// samples: on the DMG it takes the value at once, on a CGB with the LCD
    /// on after the write lag (`line_clock::cgb_write_lag_hd`), FF4A reading
    /// the old value until then (oracle only below an M-cycle: a debugger
    /// snapshot taken on the write's own M-cycle end).
    pub(in crate::ppu) fn window_wy_write(&mut self, value: u8) {
        if self.model.is_cgb() && self.enabled {
            self.window.wy_due = Some((value, line_clock::cgb_write_lag_hd(self.ds)));
        } else {
            self.wy = value;
            self.window.wy_due = None;
        }
    }

    /// The architectural FF4B write of `value`, called from `Ppu::write`
    /// before `wx` takes the value. The comparator reads the pipeline's view
    /// `eff.wx`, which the write strobe lands (`stage_write`, `commit_eff`).
    pub(in crate::ppu) fn window_wx_write(&mut self, _value: u8) {}

    /// The architectural FF40 write, called from `Ppu::write_lcdc` right
    /// after `lcdc` took the value (`old` is the previous `lcdc`), before the
    /// LCD-enable edge handling. The CGB window-Y compare sees LCDC.5 with
    /// WY's lag.
    pub(in crate::ppu) fn window_lcdc_write(&mut self, _old: u8, value: u8) {
        let enable = value & WIN_EN != 0;
        if self.model.is_cgb() && self.enabled {
            self.window.enable_due = Some((enable, line_clock::cgb_write_lag_hd(self.ds)));
        } else {
            self.window.compare_enable = enable;
            self.window.enable_due = None;
        }
    }

    /// The pipeline's view `eff.lcdc` took `value` (`old` is its previous
    /// value), called from `commit_eff` after the view moved and after the
    /// render view's landing was scheduled. Outside mode 3 the render view
    /// moves with it, and so does the window logic's LCDC.5.
    pub(in crate::ppu) fn window_lcdc_commit(&mut self, _old: u8, _value: u8) {
        self.window_enable_follows();
    }

    /// The render view `eff.render_lcdc` took `value`, called from `tick` on
    /// the dot the deferred view lands, before the dot's `render_step`.
    pub(in crate::ppu) fn window_render_lcdc_landed(&mut self, _old: u8, _value: u8) {
        self.window_enable_follows();
    }

    /// The LCD was switched on (`on`) or off: a video reset clears every
    /// element of the window machine.
    pub(in crate::ppu) fn window_lcd_switch(&mut self, _on: bool) {
        if let Some((value, _)) = self.window.wy_due {
            self.wy = value;
        }
        let compare_enable = self.lcdc & WIN_EN != 0;
        self.window = Window {
            compare_enable,
            enable: self.eff.render_lcdc & WIN_EN != 0,
            ..Window::default()
        };
    }

    /// The line counter wrapped: called from `tick` on the dot that ends a
    /// line, before `line` advances. The line-start pulse holds the
    /// window-mode latch clear: an episode still running ends here.
    pub(in crate::ppu) fn window_line_wrap(&mut self) {
        self.window_mode_clear();
    }

    /// A new line begins: called first thing in `start_line`, with `line`
    /// already the new line. VBlank clears the window-Y latch and presets the
    /// row counter to -1, the counter's clear reaching past line 0's
    /// line-start pulse
    /// (`on_screen/wxA6_wy00` [dmg08]: the request carried from line 143
    /// draws row 0 on line 0); after the line-start pulse a request still
    /// held sets the window-mode latch again (the DMG WX = 166 carry-over).
    pub(in crate::ppu) fn window_start_line(&mut self) {
        if self.line >= 144 {
            self.window.y_latch = false;
        }
        if self.line >= 144 || self.line == 0 {
            self.window.row = 0xFF;
        }
        // The last LCDC.5 change is a dot of the line it landed on: no start
        // of a later line compares against it (`late_reenable_scx3_2`
        // [cgb04c]: a set landing on the start dot leaves that line bare and
        // the next ones start the window). Dot 0 is never a pipeline dot.
        self.window.enable_dot = 0;
        self.window_mode_set_if_requested();
    }

    /// Mode 3 starts: called at the end of `render_init`. Resets the line's
    /// pixel counter and start bookkeeping; a window-mode latch already set
    /// (a carried request) fetches the window from the line's first tile,
    /// whose first load, the prefill tile, is column 0.
    pub(in crate::ppu) fn window_render_init(&mut self) {
        let w = &mut self.window;
        w.h = 0;
        w.h_hold = 0;
        w.sample = None;
        w.pre_pop = None;
        w.started = false;
        w.restarting = false;
        w.start_lx = 0;
        w.start_m3 = 0;
        w.grid = 0;
        w.set_aside = None;
        w.cut_after_load = false;
        w.wx0_rise = None;
        w.leaving = false;
        w.fetching = w.active;
        if w.fetching {
            self.render.fetch_x = 1;
        }
    }

    /// One pipeline dot's window step: called from `render_step` on every dot
    /// the pipeline advances, after `render.pos_dot` was incremented and the
    /// prefill hunt ran, before the sprite-fetch trigger and the pixel pop.
    /// Returns true when the dot is consumed.
    pub(in crate::ppu) fn window_trigger_step(&mut self) -> bool {
        let dot = self.dot;
        if self.window_call_off_due() {
            self.window_call_off();
        }
        let clocked = self.window_clock_sample();
        let held_zero = clocked.is_some_and(|s| s.h == 0) && self.window.request;
        if !self.window.active
            && self.window.wx0_rise.is_none()
            && self.eff.wx == 0
            && self.window.h == 0
            && self.window_latch_seen()
            && self.window_wx0_enabled()
        {
            // WX = 0 matches while the counter holds 0 through the
            // fine-scroll discard (`window_wx0_due`).
            self.window.wx0_rise = Some(self.window_wx0_rise());
        }
        if self.eff.wx != 0 {
            // WX moved off 0 before the start: the comparator no longer
            // matches.
            self.window.wx0_rise = None;
        }
        if !self.window.active && self.window_wx0_due() {
            self.window_restart();
            self.window.wx0_rise = None;
        } else if !self.window.active && self.window_start_fires() && !held_zero {
            if !self.model.is_cgb() && self.at_last_position() {
                // DMG: the request lands on the line's last pixel, where the
                // pixel clock stops: the latch sets with nothing left to
                // draw, and the request is held into the next line.
                self.window_episode_start();
            } else if self.model.is_cgb() && !self.window.enable {
                // CGB: the start was decided on the match and an LCDC.5
                // clear landed on its first dot: called off at once.
                self.window_episode_start();
                self.window_episode_end();
            } else {
                // The restarted fetch's first step is this dot's.
                self.window_restart();
            }
        } else if let Some(s) = clocked
            && self.window_holds_tile_load(s)
        {
            self.window_hold_pixel();
            return true;
        }
        if self.model.is_cgb() && self.at_last_position() {
            // CGB: the last pixel's edge samples a counter WX never matches.
            self.window.request = false;
        }
        let w = &mut self.window;
        w.request_before = w.request;
        w.pre_pop = Some((dot, self.render.bg_count));
        false
    }

    /// Called at the start of every `fetcher_step`, before the step reads
    /// anything. On a dot whose pixel just left the pipe this is the
    /// pixel-clock edge; on a tile-number read it is where the fetcher
    /// takes LCDC.5 (the DMG on the read's own dot, a CGB on the step's
    /// first dot, where it forms the address).
    pub(in crate::ppu) fn window_fetch_begin(&mut self) {
        if let Some((dot, count)) = self.window.pre_pop.take()
            && dot == self.dot
            && self.render.stall == 0
            && self.render.pos_dot >= FIRST_SAMPLE_DOT
            && !self.window.restarting
        {
            let tile_end = count > 0 && self.render.bg_count == 0;
            self.window_edge(tile_end);
        }
        if self.window.restarting && self.render.phase == FetchPhase::Hi {
            // The restarted fetch loads its tile on this step.
            self.window.restarting = false;
            self.window.set_aside = None;
        }
        let decide = if self.model.is_cgb() {
            FetchPhase::TileNoWait
        } else {
            FetchPhase::TileNo
        };
        let w = &mut self.window;
        if w.fetching && !w.active && self.render.phase == decide {
            w.fetching = false;
            w.leaving = true;
        }
        if w.leaving && self.render.phase == FetchPhase::TileNo {
            w.leaving = false;
            self.render.fetch_x = self.window_bg_column_after();
        }
    }

    /// Whether the fetcher reads the window map (and the window row) instead
    /// of the BG's.
    pub(in crate::ppu) fn window_fetch_active(&self) -> bool {
        self.window.fetching
    }

    /// The window line counter: the window row the window fetch reads (tile
    /// row `>> 3`, pixel row `& 7`).
    pub(in crate::ppu) fn window_row(&self) -> u8 {
        self.window.row
    }

    /// The fetcher-grid position the sprite alignment penalty is measured
    /// from for an object at OAM X `x`, once a window start restarted the
    /// fetcher on this line: its tiles stay on the window's grid to the end
    /// of the line, whatever map they read.
    pub(in crate::ppu) fn window_penalty_pos(&self, x: u8) -> Option<u16> {
        self.window
            .started
            .then(|| (i16::from(x) + self.window.grid).max(0) as u16)
    }

    /// Dots a window start still ahead adds to the pipe's remaining length,
    /// 0 when none is.
    pub(in crate::ppu) fn window_flip_projection_dots(&self) -> u16 {
        if self.window_start_ahead() {
            RESTART_DOTS
        } else {
            0
        }
    }

    /// Dots a window start on this line takes off the mode-0 flip lead over
    /// the pipe end: one (`window_costs_6_dots`: the single-speed window line
    /// flips a dot before its pipe end), two once an LCDC.5 clear has ended a
    /// window after its first tile loaded, for the rest of the line. Oracle
    /// only: the rows read FF41 a whole M-cycle apart around these flips; a
    /// read on the flip's own dot (the `offset` grids) would settle it.
    pub(in crate::ppu) fn window_flip_lead_cut(&self) -> u16 {
        let w = &self.window;
        if w.cut_after_load {
            2
        } else {
            u16::from(w.started || self.window_start_ahead())
        }
    }

    /// Whether the line's window starts on the last pixel position (CGB, WX
    /// 166): the mode-0 interrupt is the pixel position reaching the line's
    /// end and does not wait for the restart, while FF41 and the locks do
    /// (`window/m2int_wxA6_m0irq{,2}` against `m2int_wxA6_m3stat` [cgb04c]).
    pub(in crate::ppu) fn window_draws_nothing(&self) -> bool {
        if !self.model.is_cgb() {
            return false;
        }
        let w = &self.window;
        if w.started {
            return w.start_lx >= 159;
        }
        self.window_start_ahead() && self.eff.wx == LAST_H - 1
    }

    /// A window started on this line and its first tile fetch stalled the
    /// pixel counter (`Ppu::rise_projection`). Pure accessor.
    pub(crate) fn window_started(&self) -> bool {
        self.window.started
    }

    /// Test set-up: a window started on this line; with `cut_after_load` an
    /// LCDC.5 clear then ended it after its first tile loaded.
    #[cfg(test)]
    pub(in crate::ppu) fn set_window_started(&mut self, cut_after_load: bool) {
        self.window.started = true;
        self.window.cut_after_load = cut_after_load;
    }

    /// Whether the window is armed, for `stage_write_dots`'s SCX commit
    /// debt: the window-mode latch, set on a line only from a carried
    /// request before mode 3. An SCX write on a line the frame's window-Y
    /// latch arms (but no window has started on) commits like a bare line's,
    /// after the fine-scroll lock (`late_scx_late_disable_0` [dmg08]: SCX 4
    /// sampled at `p` = 90 leaves the line's fine scroll 0).
    pub(in crate::ppu) fn window_y_latched(&self) -> bool {
        self.window.active
    }
}
