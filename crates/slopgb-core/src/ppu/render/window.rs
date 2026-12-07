// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The window machine (the window-Y latch, the WX comparator, the window
//! fetch mode and the window line counter), being re-derived
//! (docs/rederivation/ppu-window.md). Only the entry points the rest of the
//! PPU calls remain; each says when it is called and what the caller does
//! with the answer. The pixel pipeline (`render.rs`, `render/`) keeps its
//! fetcher, FIFO, fine-scroll hunt and sprite fetches: a window start drives
//! them through `Render`'s own fields (`phase`, `fetch_x`, `bg_count`,
//! `discard`, `lx`, `stall`, ...) and [`Ppu::m0_unflip`].

use super::*;

/// The window machine's state, in the PPU and in the pixel pipeline. Defined
/// by the rederivation.
#[derive(Clone, Default)]
pub(in crate::ppu) struct Window {}

impl Ppu {
    /// The window-Y compare instant: called from `step_dot` on every dot for
    /// which `line_clock::wy_compare_dot` is true. The compare reads `wy`,
    /// `lcdc` and `line`, and updates the window-Y condition for the frame.
    pub(in crate::ppu) fn window_y_compare(&mut self) {
        todo!("rederive: ppu-window")
    }

    /// Called once per 8 MHz half-dot while the LCD is on: from `tick` (the
    /// dot-completing half) and from `tick_half` (the other half). The window
    /// machine uses it to land a window-Y input (a WY write, an LCDC.5 enable)
    /// that has not reached the compare yet.
    pub(in crate::ppu) fn wy_check_scheduled_tick(&mut self) {
        todo!("rederive: ppu-window")
    }

    /// The architectural FF4A write of `value`, called from `Ppu::write`.
    /// `wy` is the register the CPU reads back and the window-Y compare
    /// samples: this entry sets it, immediately or when the compare would
    /// see it, so a mid-line write can still reach this line.
    pub(in crate::ppu) fn window_wy_write(&mut self, _value: u8) {
        todo!("rederive: ppu-window")
    }

    /// The architectural FF4B write of `value`, called from `Ppu::write`
    /// before `wx` takes the value. `eff.wx` (the pipeline's view) lands
    /// separately through the write strobe (`stage_write`, `commit_eff`).
    pub(in crate::ppu) fn window_wx_write(&mut self, _value: u8) {
        todo!("rederive: ppu-window")
    }

    /// The architectural FF40 write, called from `Ppu::write_lcdc` right
    /// after `lcdc` took the value (`old` is the previous `lcdc`), before the
    /// LCD-enable edge handling.
    pub(in crate::ppu) fn window_lcdc_write(&mut self, _old: u8, _value: u8) {
        todo!("rederive: ppu-window")
    }

    /// The pipeline's view `eff.lcdc` took `value` (`old` is its previous
    /// value), called from `commit_eff` after the view moved and after the
    /// render view's landing (`render_lcdc`, `render_lcdc_pending`) was
    /// scheduled. Called for every FF40 commit, on any line and in any mode.
    pub(in crate::ppu) fn window_lcdc_commit(&mut self, _old: u8, _value: u8) {
        todo!("rederive: ppu-window")
    }

    /// The render view `eff.render_lcdc` took `value` (`old` is its previous
    /// value), called from `tick` on the dot the deferred view lands, after
    /// the view moved and before the dot's `render_step`. Not called when the
    /// view moves in lockstep with `eff.lcdc` (outside mode 3 and on the
    /// LCD-on line).
    pub(in crate::ppu) fn window_render_lcdc_landed(&mut self, _old: u8, _value: u8) {
        todo!("rederive: ppu-window")
    }

    /// The LCD was switched on (`on`) or off, called from `Ppu::write_lcdc`
    /// after the PPU's own per-edge state was set.
    pub(in crate::ppu) fn window_lcd_switch(&mut self, _on: bool) {
        todo!("rederive: ppu-window")
    }

    /// The line counter wrapped: called from `tick` on the dot that ends a
    /// line, before `line` advances and before `start_line`.
    pub(in crate::ppu) fn window_line_wrap(&mut self) {
        todo!("rederive: ppu-window")
    }

    /// A new line begins: called first thing in `start_line`, with `line`
    /// already the new line (0 is the frame's first, where the frame-level
    /// state resets).
    pub(in crate::ppu) fn window_start_line(&mut self) {
        todo!("rederive: ppu-window")
    }

    /// Mode 3 starts: called at the end of `render_init` (dot 84, or the
    /// glitched LCD-enable line's dot 78) after the pipeline's own per-line
    /// state was reset. The window machine resets its per-line state here and
    /// may start the line with the window already drawing, by setting the
    /// pipeline's fetch fields (`fetch_x`, ...) as a start would.
    pub(in crate::ppu) fn window_render_init(&mut self) {
        todo!("rederive: ppu-window")
    }

    /// One pipeline dot's window step: called from `render_step` on every dot
    /// the pipeline advances, after `render.pos_dot` was incremented and the
    /// prefill hunt ran, before the sprite-fetch trigger and the pixel pop.
    /// Returns true when the dot is consumed (the caller's `render_step` ends
    /// without popping or fetching).
    pub(in crate::ppu) fn window_trigger_step(&mut self) -> bool {
        todo!("rederive: ppu-window")
    }

    /// Called at the start of every `fetcher_step`, before the step reads
    /// anything (`render.phase` says which step it is). The window machine may
    /// change the fetch mode here.
    pub(in crate::ppu) fn window_fetch_begin(&mut self) {
        todo!("rederive: ppu-window")
    }

    /// Whether the fetcher reads the window map (and the window row) instead
    /// of the BG's. Called by `fetcher_step` (tile-number read), `bg_tile_addr`,
    /// `push_allowed`, `render_step` (the fine-scroll test before a sprite
    /// trigger) and `penalty_pos`.
    pub(in crate::ppu) fn window_fetch_active(&self) -> bool {
        todo!("rederive: ppu-window")
    }

    /// The window line counter: the window row the window fetch reads (tile
    /// row `>> 3`, pixel row `& 7`). Called by `fetcher_step` and
    /// `bg_tile_addr` while [`Self::window_fetch_active`] holds.
    pub(in crate::ppu) fn window_row(&self) -> u8 {
        todo!("rederive: ppu-window")
    }

    /// The fetcher-grid position the sprite alignment penalty is measured
    /// from for an object at OAM X `x`, when the window owns the fetcher's
    /// tile phase; `None` when the BG's grid applies. Called by `penalty_pos`.
    pub(in crate::ppu) fn window_penalty_pos(&self, _x: u8) -> Option<u16> {
        todo!("rederive: ppu-window")
    }

    /// Dots a window start still ahead adds to the pipe's remaining length,
    /// 0 when none is. Called by the flip projection (`projection`, every
    /// mode-3 dot and every mid-render read).
    pub(in crate::ppu) fn window_flip_projection_dots(&self) -> u16 {
        todo!("rederive: ppu-window")
    }

    /// Dots a window on this line takes off the mode-0 flip lead over the
    /// pipe end (2, minus 1 in double speed, minus 1 with objects). Called by
    /// the flip projection.
    pub(in crate::ppu) fn window_flip_lead_cut(&self) -> u16 {
        todo!("rederive: ppu-window")
    }

    /// Whether a window is active on this line yet renders nothing, so that
    /// the IRQ-side mode-0 latch flips where a bare line would end while the
    /// visible mode keeps the render's own flip. Called by `m0_flip_events`.
    pub(in crate::ppu) fn window_draws_nothing(&self) -> bool {
        todo!("rederive: ppu-window")
    }

    /// Whether this line's mode-0 flip carries a window's start cost (it sits
    /// later than a bare line's). Called by `ff0f_stat_peek` on every FF0F
    /// read inside a visible line's mode 3.
    pub(in crate::ppu) fn window_flip_extended(&self) -> bool {
        todo!("rederive: ppu-window")
    }

    /// Whether the frame's window-Y condition holds (the window is armed for
    /// the rest of the frame). Called by `stage_write_dots`, which picks the
    /// SCX commit debt by it.
    pub(in crate::ppu) fn window_y_latched(&self) -> bool {
        todo!("rederive: ppu-window")
    }

    /// The window machine's portion of the PPU save-state stream. Written
    /// after `pal_open_dot` and before `ds`; it carries every window-owned
    /// field the PPU and the pixel pipeline hold, so `Render`'s own block
    /// has none.
    pub(in crate::ppu) fn write_window_state(&self, _w: &mut crate::state::Writer) {
        todo!("rederive: ppu-window state")
    }

    /// Reads what [`Self::write_window_state`] wrote, at the same position
    /// (after `pal_open_dot`, before the retired STOP fields and `ds`). A
    /// stream older than the current version carries window bytes inside
    /// `Render`'s block as well; the implementation reads or skips them.
    pub(in crate::ppu) fn read_window_state(
        &mut self,
        _r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        todo!("rederive: ppu-window state")
    }
}
