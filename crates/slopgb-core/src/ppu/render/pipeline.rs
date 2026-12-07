// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The pixel pipeline's register-sampling instants and object rules, being
//! re-derived (docs/rederivation/ppu-pipeline.md). Only the entry points the
//! rest of the PPU calls remain; each says when it is called and what the
//! caller does with the answer. The fetcher states, the pixel FIFO, the tile
//! data addressing, the alignment penalty, the sprite mixer and the mode-0
//! flip projection stay as they were.

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The fine-scroll discard and the objects fetched before the first pixel
/// ships. Defined by the rederivation.
#[derive(Clone, Default)]
pub(super) struct FineScroll {}

/// When each fetch step takes LCDC, SCX and SCY. Defined by the
/// rederivation.
#[derive(Clone, Default)]
pub(super) struct FetchSampling {}

/// The object fetch's dots, plane reads and abort window. Defined by the
/// rederivation.
#[derive(Clone, Default)]
pub(super) struct ObjectFetch {}

/// What one fetcher advance reads from the registers, as
/// [`Ppu::fetch_samples`] answers it.
pub(super) struct FetchSamples {
    /// LCDC for the BG map select (bit 3); read on the tile-number step.
    pub map_lcdc: u8,
    /// LCDC for the tile-data area select (bit 4) of the step's data reads.
    pub data_lcdc: u8,
    /// SCY for the BG map row and for the tile-data rows.
    pub scy: u8,
    /// The BG tile-map column, 0-31; read on the tile-number step of a BG
    /// fetch (a window fetch takes its column from `fetch_x`).
    pub map_col: u8,
}

impl Render {
    /// Whether the OAM scan selected an object that can match a pixel
    /// position. Called by [`Ppu::line_fetches_objects`]; a line with no
    /// such object renders and times as a bare line.
    pub(in crate::ppu) fn has_line_objects(&self) -> bool {
        todo!("rederive: ppu-pipeline")
    }

    /// The pipeline's portion of the render save-state block, after the
    /// window fields (the last written by [`Render::write_state`]) and
    /// before the next member of the PPU stream, `Ppu::write_state`'s
    /// closing section. It carries the three placeholder types' state and
    /// no field of any other struct.
    pub(super) fn write_pipeline_state(&self, _w: &mut Writer) {
        todo!("rederive: ppu-pipeline state")
    }

    /// Reads what [`Self::write_pipeline_state`] writes, for every stream
    /// version that loads. `cgb`: the machine is a CGB model.
    pub(super) fn read_pipeline_state(
        &mut self,
        _r: &mut Reader<'_>,
        _cgb: bool,
    ) -> Result<(), StateError> {
        todo!("rederive: ppu-pipeline state")
    }
}

impl Ppu {
    /// Mode 3 begins on this line (`render_init`, after the shared
    /// per-line reset). Resets the pipeline's per-line state from the
    /// pipeline view of the registers (`self.eff`).
    pub(super) fn pipeline_line_init(&mut self) {
        todo!("rederive: ppu-pipeline")
    }

    /// One unstalled mode-3 dot, before the window trigger and the
    /// mid-line object fetches (`render_step`): decides whether the line's
    /// first pixels are still being discarded and fetches the objects at OAM
    /// X 0-7 before any pixel pops. Locks the fine scroll (`discard` takes
    /// the leading pixels to drop) once that is decided. Returns true when an
    /// object fetch started on this dot: the stall is charged, and the
    /// caller ends the dot (the BG fetcher keeps running through it, see
    /// `Render::fetch_run`, as for a mid-line fetch).
    pub(super) fn fine_scroll_prefill_step(&mut self) -> bool {
        todo!("rederive: ppu-pipeline")
    }

    /// One popped BG pixel on a line whose fine scroll has not locked
    /// (`fine_scroll_locked` false) and with no `discard` left: decides
    /// whether the discard is still open. The popped pixel is dropped
    /// either way; locking sets the remaining `discard`. Called by `render_step` in place of the pixel output.
    pub(super) fn fine_scroll_pop_step(&mut self) {
        todo!("rederive: ppu-pipeline")
    }

    /// Whether the fine scroll of this line has locked: the comparator
    /// matched, or a window start ended the BG fetching. Read by the
    /// object-fetch gate in `render_step`, by the window start (the BG
    /// pixels still to drop) and by the DMG write-commit offsets
    /// (`stage_write_dots`, `stage_write`).
    pub(in crate::ppu) fn fine_scroll_locked(&self) -> bool {
        todo!("rederive: ppu-pipeline")
    }

    /// `SCX & 7` as it stood when the fine scroll locked: the alignment of
    /// the output position to the tile grid. Read by the window code
    /// (activation skew, abort and start-call-off costs,
    /// `win_activation_lead`).
    pub(in crate::ppu) fn fine_scroll_value(&self) -> u8 {
        todo!("rederive: ppu-pipeline")
    }

    /// The machine dot (`self.dot`) on which the fine scroll locked, 0 when
    /// it has not. Read by the DMG SCX write-commit offset in
    /// `stage_write`.
    pub(in crate::ppu) fn fine_scroll_lock_dot(&self) -> u16 {
        todo!("rederive: ppu-pipeline")
    }

    /// A window start takes over the BG fetching mid-line: the fine scroll
    /// counts as locked
    /// (`window_trigger_step`, which sets the window's own `discard`).
    pub(super) fn lock_fine_scroll(&mut self) {
        todo!("rederive: ppu-pipeline")
    }

    /// What this fetcher advance takes from LCDC, SCX and SCY. Called once
    /// per fetcher advance (`fetcher_step`, every `FetchPhase`, after the
    /// window-abort re-anchor and before the phase arm), also on advances
    /// that run during an object-fetch stall. The caller reads the BG map
    /// select and column on the tile-number step and the tile-data select
    /// and SCY on the low and high plane steps; the answer follows the
    /// model, the speed and the pipeline view of the registers
    /// (`self.eff`, including the pending LCDC).
    pub(super) fn fetch_samples(&mut self) -> FetchSamples {
        todo!("rederive: ppu-pipeline")
    }

    /// The fetcher-grid position the OBJ alignment penalty of an object at
    /// OAM X `x` is measured from, when the BG (not a window) owns the
    /// fetcher. Called by [`Ppu::penalty_pos`], so by the penalty charged
    /// at a fetch and by the flip projection ([`Ppu::flip_projection`]).
    pub(super) fn bg_penalty_pos(&self, _x: u8) -> u16 {
        todo!("rederive: ppu-pipeline")
    }

    /// Whether an object at OAM X `x` matches the pixel position about to
    /// ship (`render.lx`) for the mid-line fetch trigger. Called by
    /// `render_step` for each unfetched object when the FIFO holds pixels,
    /// no discard is left and the fine scroll has locked.
    pub(super) fn object_at_position(&self, _x: u8) -> bool {
        todo!("rederive: ppu-pipeline")
    }

    /// Start the fetch of the object in slot `i`, picked by `render_step`
    /// at the current position: marks it fetched, charges the object-fetch
    /// stall (`OBJ_FETCH_DOTS` plus `sprite_penalty`) onto
    /// `render.stall`, and arms the object plane reads and the abort
    /// window. Called for each picked object, in pick order.
    pub(super) fn fetch_picked_sprite(&mut self, _i: usize) {
        todo!("rederive: ppu-pipeline")
    }

    /// One stalled dot, before the stall counter drops (`stall_tick`):
    /// runs the object row reads due on this dot (merging via
    /// `merge_sprite_row`) and advances the abort window.
    pub(super) fn object_fetch_dot(&mut self) {
        todo!("rederive: ppu-pipeline")
    }

    /// A DMG-family LCDC write as the pixel pipeline sees it, from
    /// `Ppu::tick` on the pipeline view's two landing dots: `last` false
    /// one dot before `eff.render_lcdc` takes `value`, true on the dot it
    /// takes it (the implementation sets `eff.render_lcdc`). Not called on
    /// a CGB. May cancel a running object fetch.
    pub(in crate::ppu) fn dmg_lcdc_write_conflict(&mut self, _value: u8, _last: bool) {
        todo!("rederive: ppu-pipeline")
    }

    /// The pixel at `render.lx` has shipped: advance the output position.
    /// Called by `render_step` and by the window start that skips pixels.
    /// On the 160th pixel the render ends (`render.active` false,
    /// `render_finished`, `pal_open_dot`, and the mode-0 flip if the
    /// projection has not already fired it); the pixel before it raises
    /// `hdma_lead`.
    pub(super) fn advance_lx(&mut self) {
        todo!("rederive: ppu-pipeline")
    }

    /// A window with WX >= 0xA6 is active on a visible line whose mode-0
    /// IRQ latch (`irq_done`) has not flipped (`m0_flip_events`, each
    /// mode-3 dot). Flips the IRQ-side latch where this line's interrupt
    /// belongs, which can differ from the visible flip (`line_render_done`).
    pub(super) fn wx166_irq_latch(&mut self) {
        todo!("rederive: ppu-pipeline")
    }

    /// Half-dots between the architectural commit of a CGB write to FF42,
    /// FF43 or FF47-FF49 and the pipeline view (`eff`) taking it, beyond
    /// the `dots` the stage already carries. `stage_write` calls it for
    /// those registers at single speed (SCY and SCX off the LCD-enable
    /// line) and, in double speed, for every staged register other than WX
    /// with the LCD on and LCDC with the LCD on; the caller turns the
    /// answer into `StagedWrite::dots_left`.
    pub(in crate::ppu) fn cgb_pipeline_write_debt(&self, _addr: u16, _dots: u8) -> i32 {
        todo!("rederive: ppu-pipeline")
    }
}
