// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The fetch pipeline's save state (see `crate::state`), every field of
//! [`Render`] in declaration order. An older stream's fields are read when its
//! version has them (`lib/savestate.rs`).

use super::*;
use crate::state::{Reader, StateError, Writer};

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
        w.u8(self.hunt_idx);
        w.bool(self.hunt_done);
        w.u16(self.hunt_match_dot);
        w.u16(self.stall);
        w.u16(self.fetch_run);
        w.u8(self.bg_lo);
        w.u8(self.bg_hi);
        w.u8(self.bg_attr);
        w.u8(self.bg_count);
        w.u8(self.phase.to_u8());
        w.u8(self.fetch_x);
        w.bool(self.win_mode);
        w.bool(self.win_end_pending);
        w.bool(self.first_discard);
        w.u8(self.t_no);
        w.u8(self.t_attr);
        w.u8(self.t_lo);
        w.u8(self.t_hi);
        w.u8(self.t_lcdc);
        w.u8(self.t_scx);
        w.u8(self.t_scy);
        w.u8(self.sel_glitch_data);
        for s in &self.sprites {
            s.write_state(w);
        }
        w.u8(self.n_sprites);
        w.u16(self.fetched);
        w.u8(self.obj_abort);
        w.u8(self.obj_abort_slot);
        for i in 0..10 {
            w.u16(self.obj_lo_at[i]);
            w.u16(self.obj_hi_at[i]);
            w.u8(self.obj_lo[i]);
        }
        w.u64(self.penalty_tiles);
        for p in &self.sp_fifo {
            p.write_state(w);
        }
        w.bool(self.win_active);
        w.bool(self.win_stalled);
        w.bool(self.win_aborted);
        w.bool(self.win_predraw_abort);
        w.u16(self.win_predraw_abort_dot);
        w.u16(self.win_reenable_dot);
        w.bool(self.win_disabled_line);
        w.u16(self.win_enable_dot);
        w.u16(self.wx_write_dot);
        w.u16(self.scx_write_dot);
        w.bool(self.win_match_prev);
        w.u8(self.prefill_pos);
        w.u16(self.wx_match_dot);
        w.u8(self.wx_match_scx);
        w.u16(self.win_pending_until);
    }

    /// `derived` / `cgb`: the machine's line clock and model, for the two
    /// fields v31 re-meant on the derived clock. Up to v30 the tile-data latch
    /// held the last high-plane byte (it now holds the last byte read in the
    /// $8000 mode, which cannot be told apart, so an old one is dropped), and
    /// a CGB object plane's dot was its read (it is now the dot the address
    /// forms on, one earlier).
    pub(in crate::ppu) fn read_state(
        &mut self,
        r: &mut Reader<'_>,
        derived: bool,
        cgb: bool,
    ) -> Result<(), StateError> {
        let v = r.version();
        let remeant = v <= 30 && derived;
        self.active = r.bool()?;
        self.lx = r.u8()?;
        self.discard = r.u8()?;
        self.mode3_dot = r.u16()?;
        self.pos_dot = r.u16()?;
        self.hunt_idx = r.u8()?;
        self.hunt_done = r.bool()?;
        if v >= 2 {
            self.hunt_match_dot = r.u16()?;
        }
        self.stall = r.u16()?;
        self.fetch_run = r.u16()?;
        self.bg_lo = r.u8()?;
        self.bg_hi = r.u8()?;
        self.bg_attr = r.u8()?;
        self.bg_count = r.u8()?;
        self.phase = FetchPhase::from_u8(r.u8()?)?;
        self.fetch_x = r.u8()?;
        self.win_mode = r.bool()?;
        if v >= 25 {
            self.win_end_pending = r.bool()?;
        }
        self.first_discard = r.bool()?;
        self.t_no = r.u8()?;
        self.t_attr = r.u8()?;
        self.t_lo = r.u8()?;
        self.t_hi = r.u8()?;
        if v >= 23 {
            self.t_lcdc = r.u8()?;
            self.t_scx = r.u8()?;
            self.t_scy = r.u8()?;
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
        if v >= 12 {
            self.obj_abort = r.u8()?;
            self.obj_abort_slot = r.u8()?;
        }
        if v >= 21 {
            let lead = u16::from(remeant && cgb);
            for i in 0..10 {
                self.obj_lo_at[i] = r.u16()?.saturating_sub(lead);
                self.obj_hi_at[i] = r.u16()?.saturating_sub(lead);
                self.obj_lo[i] = r.u8()?;
            }
        }
        self.penalty_tiles = r.u64()?;
        for p in &mut self.sp_fifo {
            p.read_state(r)?;
        }
        self.win_active = r.bool()?;
        self.win_stalled = r.bool()?;
        self.win_aborted = r.bool()?;
        if v >= 2 {
            self.win_predraw_abort = r.bool()?;
            self.win_predraw_abort_dot = r.u16()?;
            self.win_reenable_dot = r.u16()?;
        }
        if v >= 15 {
            self.win_disabled_line = r.bool()?;
        }
        if v >= 2 {
            self.win_enable_dot = r.u16()?;
            self.wx_write_dot = r.u16()?;
            self.scx_write_dot = r.u16()?;
        }
        self.win_match_prev = r.bool()?;
        self.prefill_pos = r.u8()?;
        if v >= 2 {
            self.wx_match_dot = r.u16()?;
            self.wx_match_scx = r.u8()?;
        }
        if v >= 14 {
            self.win_pending_until = r.u16()?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
