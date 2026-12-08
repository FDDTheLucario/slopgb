// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The fetch pipeline's save state (see `crate::state`), the fields of
//! [`Render`] in declaration order, the pipeline's portion in one block
//! ([`Render::write_pipeline_state`]). The window machine's fields are
//! `Ppu::write_window_state`'s; up to v40 the block also held the earlier
//! window machine's bytes, returned for the window to convert
//! (`window::render_bytes_*`, `window::EarlierRender`). An older stream's
//! fields are read when its version has them (`lib/savestate.rs`).

use super::*;
use crate::state::{Reader, StateError, Writer};
use pipeline::InterleavedPart;

impl Sprite {
    fn write_state(&self, w: &mut Writer) {
        w.u8(self.y);
        w.u8(self.x);
        w.u8(self.tile);
        w.u8(self.flags);
        w.u8(self.idx);
    }
    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.y = r.u8()?;
        self.x = r.u8()?;
        self.tile = r.u8()?;
        self.flags = r.u8()?;
        self.idx = r.u8()?;
        Ok(())
    }
}

impl SpritePixel {
    fn write_state(&self, w: &mut Writer) {
        w.u8(self.color);
        w.u8(self.palette);
        w.bool(self.bg_priority);
        w.u8(self.oam_idx);
    }
    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.color = r.u8()?;
        self.palette = r.u8()?;
        self.bg_priority = r.bool()?;
        self.oam_idx = r.u8()?;
        Ok(())
    }
}

impl FetchPhase {
    fn to_u8(self) -> u8 {
        match self {
            FetchPhase::TileNoWait => 0,
            FetchPhase::TileNo => 1,
            FetchPhase::LoWait => 2,
            FetchPhase::Lo => 3,
            FetchPhase::HiWait => 4,
            FetchPhase::Hi => 5,
            FetchPhase::Push => 6,
        }
    }
    fn from_u8(v: u8) -> Result<Self, StateError> {
        Ok(match v {
            0 => FetchPhase::TileNoWait,
            1 => FetchPhase::TileNo,
            2 => FetchPhase::LoWait,
            3 => FetchPhase::Lo,
            4 => FetchPhase::HiWait,
            5 => FetchPhase::Hi,
            6 => FetchPhase::Push,
            _ => return Err(StateError::Truncated),
        })
    }
}

impl Render {
    pub(in crate::ppu) fn write_state(&self, w: &mut Writer) {
        w.bool(self.active);
        w.u8(self.lx);
        w.u8(self.discard);
        w.u16(self.mode3_dot);
        w.u16(self.pos_dot);
        w.u16(self.stall);
        w.u16(self.fetch_run);
        w.u8(self.bg_lo);
        w.u8(self.bg_hi);
        w.u8(self.bg_attr);
        w.u8(self.bg_count);
        w.u8(self.phase.to_u8());
        w.u8(self.fetch_x);
        w.bool(self.first_discard);
        w.u8(self.t_no);
        w.u8(self.t_attr);
        w.u8(self.t_lo);
        w.u8(self.t_hi);
        w.u8(self.sel_glitch_data);
        for s in &self.sprites {
            s.write_state(w);
        }
        w.u8(self.n_sprites);
        w.u16(self.fetched);
        w.u64(self.penalty_tiles);
        for p in &self.sp_fifo {
            p.write_state(w);
        }
        w.u16(self.scx_write_dot);
        self.write_pipeline_state(w);
    }

    /// `cgb`: the machine's model, for the pipeline's portion. Up to v30 the
    /// tile-data latch held the last high-plane byte (it now holds the last
    /// byte read in the $8000 mode, which cannot be told apart, so an old one
    /// is dropped).
    pub(in crate::ppu) fn read_state(
        &mut self,
        r: &mut Reader<'_>,
        cgb: bool,
    ) -> Result<window::EarlierRender, StateError> {
        let v = r.version();
        let remeant = v <= 30;
        // Up to v37 the pipeline's fields sat at three places inside the
        // block (`Render::read_interleaved_pipeline_state`); from v38 they
        // follow it as one portion.
        let interleaved = v <= 37;
        self.active = r.bool()?;
        self.lx = r.u8()?;
        self.discard = r.u8()?;
        self.mode3_dot = r.u16()?;
        self.pos_dot = r.u16()?;
        if interleaved {
            self.read_interleaved_pipeline_state(r, InterleavedPart::FineScroll, cgb)?;
        }
        self.stall = r.u16()?;
        self.fetch_run = r.u16()?;
        self.bg_lo = r.u8()?;
        self.bg_hi = r.u8()?;
        self.bg_attr = r.u8()?;
        self.bg_count = r.u8()?;
        self.phase = FetchPhase::from_u8(r.u8()?)?;
        self.fetch_x = r.u8()?;
        let after_fetch_x = r.bytes_vec(window::render_bytes_after_fetch_x(v))?;
        self.first_discard = r.bool()?;
        self.t_no = r.u8()?;
        self.t_attr = r.u8()?;
        self.t_lo = r.u8()?;
        self.t_hi = r.u8()?;
        if interleaved {
            self.read_interleaved_pipeline_state(r, InterleavedPart::Sampling, cgb)?;
        }
        if v >= 24 {
            let latch = r.u8()?;
            if !remeant {
                self.sel_glitch_data = latch;
            }
        }
        for s in &mut self.sprites {
            s.read_state(r)?;
        }
        self.n_sprites = r.u8()?;
        self.fetched = r.u16()?;
        if interleaved {
            self.read_interleaved_pipeline_state(r, InterleavedPart::Objects, cgb)?;
        }
        self.penalty_tiles = r.u64()?;
        for p in &mut self.sp_fifo {
            p.read_state(r)?;
        }
        let before_prefill = r.bytes_vec(window::render_bytes_before_prefill(v))?;
        if interleaved {
            self.read_interleaved_pipeline_state(r, InterleavedPart::Window, cgb)?;
        }
        let after_prefill = r.bytes_vec(window::render_bytes_after_prefill(v))?;
        if v >= 41 {
            self.scx_write_dot = r.u16()?;
        } else if let Some(dot) = earlier_scx_write_dot(v, &before_prefill) {
            self.scx_write_dot = dot;
        }
        if !interleaved {
            self.read_pipeline_state(r, cgb)?;
        }
        Ok(window::EarlierRender {
            after_fetch_x,
            before_prefill,
            after_prefill,
        })
    }
}

/// `scx_write_dot` in a v2-v40 stream: among the earlier window machine's
/// bytes after `sp_fifo` ([`window::render_bytes_before_prefill`]), behind
/// four flags, the LCDC.5 re-enable dot and the WX write dot (`u16`s), up to
/// v35 two retired `u16`s more and from v15 one `bool` more. v1 has none.
fn earlier_scx_write_dot(version: u16, bytes: &[u8]) -> Option<u16> {
    let at = match version {
        1 => return None,
        2..=14 => 12,
        15..=35 => 13,
        _ => 9,
    };
    Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
