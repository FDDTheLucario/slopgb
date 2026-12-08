// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! PPU save-state (de)serialization (a second `impl Ppu` block; see
//! `crate::state`). Covers the registers, OAM, both VRAM banks, the CGB palette
//! RAM, the STAT/LYC event ladder, and the sub-dot fetch/FIFO pipeline (`eff`,
//! `staged`, `render`). `model` is ROM-derived (not serialized — a state loads
//! into a same-model machine); every other field of the live struct is
//! serialized in declaration order, so no field is silently dropped from a
//! round-trip. A retired field is no longer written; an older stream's copy
//! is read and dropped (`retired:`). An older stream's fields are read when
//! its version has them (`lib/savestate.rs`).
//! Live-debugger/UI only, so golden-safe.

use super::*;
use crate::state::{Reader, StateError, Writer};

impl PipeRegs {
    pub(super) fn write_state(&self, w: &mut Writer) {
        w.u8(self.lcdc);
        w.u8(self.render_lcdc);
        w.u8(self.scy);
        w.u8(self.scx);
        w.u8(self.bgp);
        w.u8(self.obp0);
        w.u8(self.obp1);
        w.u8(self.wy);
        w.u8(self.wx);
    }
    pub(super) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.lcdc = r.u8()?;
        // v1's renderer read this one LCDC, so its own copy starts there.
        self.render_lcdc = if r.version() >= 2 { r.u8()? } else { self.lcdc };
        self.scy = r.u8()?;
        self.scx = r.u8()?;
        self.bgp = r.u8()?;
        self.obp0 = r.u8()?;
        self.obp1 = r.u8()?;
        self.wy = r.u8()?;
        self.wx = r.u8()?;
        Ok(())
    }
}

impl StagedWrite {
    fn write_state(&self, w: &mut Writer) {
        w.u16(self.addr);
        w.u8(self.value);
        w.u8(self.dots_left);
    }
    fn read_state(r: &mut Reader<'_>) -> Result<Self, StateError> {
        Ok(Self {
            addr: r.u16()?,
            value: r.u8()?,
            dots_left: r.u8()?,
        })
    }
}

impl Ppu {
    /// Serialize every field of the live struct, in declaration order, except
    /// `model` (ROM-derived — a state loads into a same-model machine).
    pub(crate) fn write_state(&self, w: &mut Writer) {
        w.u64(self.frame_count);
        w.bool(self.lcd_regs_written);

        w.u8(self.lcdc);
        w.u8(self.stat_en);
        w.u8(self.eng_stat);
        w.write_opt(&self.eng_stat_pending, |w, p| {
            w.u8(p.phase1);
            w.u8(p.k);
        });
        w.u8(self.eng_mfi_prev);
        w.u8(self.scy);
        w.u8(self.scx);
        w.u8(self.ly);
        w.u8(self.lyc);
        w.u8(self.bgp);
        w.u8(self.obp0);
        w.u8(self.obp1);
        w.u8(self.wy);
        w.u8(self.wx);
        w.u8(self.vbk);
        w.u8(self.opri);
        w.bool(self.dmg_compat);
        w.u8(self.bcps);
        w.u8(self.ocps);
        w.bytes(&self.bg_pal_ram);
        w.bytes(&self.obj_pal_ram);
        w.bytes(&self.vram[..]);
        w.bytes(&self.oam);
        w.write_opt(&self.dma_freeze, |w, &(a, b)| {
            w.u8(a);
            w.u8(b);
        });
        self.write_oam_dma_state(w);

        w.bool(self.enabled);
        w.u8(self.line);
        w.u16(self.dot);
        w.u8(self.dhalf);
        self.write_irq_halt_stop_state(w);
        w.bool(self.glitch_line);
        w.bool(self.frame_skip);
        w.u8(self.pending_if);
        w.bool(self.line_render_done);
        w.bool(self.irq_done);
        w.u16(self.flip_dot);
        w.bool(self.m0_src);
        w.u8(self.mode_for_interrupt);
        self.stat_update.write_state(w);
        w.bool(self.lyc_interrupt_line);
        w.write_opt(&self.lyc_ev_m_staged, |w, &(a, b)| {
            w.u8(a);
            w.u8(b);
        });
        w.bool(self.render_finished);
        w.u16(self.pal_open_dot);

        self.write_window_state(w);
        w.bool(self.ds);

        self.eff.write_state(w);
        match &self.staged {
            Some(s) => {
                w.bool(true);
                s.write_state(w);
            }
            None => w.bool(false),
        }
        w.write_opt(&self.render_lcdc_pending, |w, &(a, b)| {
            w.u8(a);
            w.u8(b);
        });
        w.u8(self.tile_sel_glitch);
        w.bool(self.scan_obj_size);
        self.render.write_state(w);

        w.u32_slice(&self.front[..]);
        w.u32_slice(&self.back[..]);
        w.u32_slice(&self.dmg_palette);
        match &self.sgb {
            Some(s) => {
                w.bool(true);
                s.write_view_state(w);
            }
            None => w.bool(false),
        }
    }

    /// Read [`Self::write_state`]'s fields, and of an older stream the ones
    /// its version has (see `lib/savestate.rs`).
    #[expect(
        clippy::too_many_lines,
        reason = "reads every PPU field in format order"
    )]
    pub(crate) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.frame_count = r.u64()?;
        if r.version() >= 2 {
            self.lcd_regs_written = r.bool()?;
        }

        self.lcdc = r.u8()?;
        self.stat_en = r.u8()?;
        if r.version() >= 2 {
            self.read_stat_engine(r)?;
        } else {
            // v1's STAT line read the register itself; the engine's view of
            // it starts there (it only moves on a write).
            self.eng_stat = self.stat_en;
        }
        self.scy = r.u8()?;
        self.scx = r.u8()?;
        self.ly = r.u8()?;
        self.lyc = r.u8()?;
        self.bgp = r.u8()?;
        self.obp0 = r.u8()?;
        self.obp1 = r.u8()?;
        self.wy = r.u8()?;
        self.wx = r.u8()?;
        // Mask to the FF4F-write invariant (bit 0 only): a crafted state must
        // not smuggle vbk >= 2, which would index past the 2-bank VRAM array
        // (`vram_index`). Legit saves only ever hold 0/1, so this is a no-op.
        self.vbk = r.u8()? & 1;
        self.opri = r.u8()?;
        self.dmg_compat = r.bool()?;
        self.bcps = r.u8()?;
        self.ocps = r.u8()?;
        r.bytes_into(&mut self.bg_pal_ram)?;
        r.bytes_into(&mut self.obj_pal_ram)?;
        r.bytes_into(&mut self.vram[..])?;
        r.bytes_into(&mut self.oam)?;
        self.dma_freeze = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.read_oam_dma_state(r)?;

        self.enabled = r.bool()?;
        self.line = r.u8()?;
        self.dot = r.u16()?;
        if r.version() >= 2 {
            self.dhalf = r.u8()?;
            if r.version() < 36 {
                r.skip(2)?; // retired: `lcd_phase_hd`
            }
            self.read_irq_halt_stop_state(r)?;
            if r.version() < 36 {
                r.skip(2)?; // retired: `lcd_shift_dots`
            }
        }
        self.glitch_line = r.bool()?;
        self.frame_skip = r.bool()?;
        let cmp = if r.version() < 36 {
            let cmp = r.bool()?;
            r.skip(1)?; // retired: `stat_line`
            cmp
        } else {
            false
        };
        self.pending_if = r.u8()?;
        if r.version() < 40 {
            r.skip(1)?; // retired: the late-halt tag of a line-start STAT rise
        }
        if r.version() <= 18 {
            r.skip(1)?; // the retired late STAT flag
        }
        if (2..36).contains(&r.version()) {
            r.skip(3)?; // retired: `stat_rise_oam`, `stat_rise_m0`, `read_carried`
        }
        if (5..36).contains(&r.version()) {
            r.skip(1)?; // retired: `halt_refetch`
        }
        self.line_render_done = r.bool()?;
        if r.version() >= 17 {
            self.irq_done = r.bool()?;
        }
        if r.version() >= 2 {
            self.flip_dot = r.u16()?;
            if r.version() < 36 {
                r.skip(3)?; // retired: `vis_early`, `vis_hold_until`
            }
        }
        self.m0_src = r.bool()?;
        if r.version() < 36 {
            r.skip(1)?; // retired: `m0_rise_dot`
        }
        if r.version() >= 2 {
            self.mode_for_interrupt = r.u8()?;
            if r.version() < 36 {
                r.skip(1)?; // retired: `mfi_m0_prev`
            }
            self.stat_update.read_state(r)?;
            self.lyc_interrupt_line = r.bool()?;
        }
        if r.version() < 40 {
            r.skip(1)?; // retired: the mode-0 rise flag (v1 has it too)
        }
        if (2..=5).contains(&r.version()) {
            r.skip(2)?; // two retired clock-mode flags
        }
        if (11..36).contains(&r.version()) {
            r.skip(1)?; // retired: `lyc_rise`
        }
        if r.version() >= 2 {
            if r.version() < 36 {
                r.read_opt(Reader::u8)?; // retired: `m0_access_flip`
            }
            if r.version() < 36 {
                r.read_opt(Reader::u8)?; // retired: `pal_access_flip`
            }
            if r.version() < 36 {
                r.read_opt(Reader::u8)?; // retired: `m0_stat_flip`
            }
        } else {
            r.skip(3)?; // v1 kept the three as flags, not dot offsets
        }
        if r.version() < 36 {
            r.skip(1)?; // retired: `lyc_if_delay`
            if r.version() >= 5 {
                r.skip(2)?; // retired: `l153_lyc_write_dot`
            }
            r.skip(3)?; // retired: `lyc_event`, `cmp_irq`, `stat_ev`
            r.read_opt(|r| r.skip(2))?; // retired: `stat_ev_staged`
            r.skip(1)?; // retired: `lyc_ev_m`
        }
        self.lyc_ev_m_staged = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        if r.version() < 36 {
            r.skip(1)?; // retired: `stat_lyc_ev`
            r.read_opt(|r| r.skip(2))?; // retired: `stat_lyc_ev_staged`
        }
        self.render_finished = r.bool()?;
        if r.version() < 39 {
            r.skip(1)?; // retired: the VRAM DMA engine's PPU-side byte
        }
        if r.version() >= 2 {
            self.pal_open_dot = r.u16()?;
        }

        let mut earlier_window = self.read_window_state(r)?;
        if let Some(latch) = self.skip_retired_stop_fields(r)? {
            earlier_window.push(latch);
        }
        if r.version() < 36 {
            r.skip(1)?; // retired: `staged_ds`
        }
        self.ds = r.bool()?;
        let earlier_tail = Self::read_earlier_window_tail(r)?;

        self.eff.read_state(r)?;
        self.staged = if r.bool()? {
            Some(StagedWrite::read_state(r)?)
        } else {
            None
        };
        if r.version() >= 2 {
            self.render_lcdc_pending = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        }
        if r.version() >= 20 {
            self.tile_sel_glitch = r.u8()?;
        }
        if (12..36).contains(&r.version()) {
            r.skip(1)?; // retired: `obj_en_lag`
        }
        if r.version() >= 13 {
            self.scan_obj_size = r.bool()?;
        }
        let earlier_render = self.render.read_state(r, self.model.is_cgb())?;
        if r.version() <= 37 {
            self.pipeline_state_from_interleaved();
        }
        if r.version() < 41 {
            self.window_from_earlier(r.version(), &earlier_window, &earlier_tail, &earlier_render);
        }

        r.u32_slice_into(&mut self.front[..])?;
        r.u32_slice_into(&mut self.back[..])?;
        r.u32_slice_into(&mut self.dmg_palette)?;
        if r.version() >= 4 {
            self.read_sgb_view(r)?;
        }
        if r.version() <= 28 && !self.enabled {
            // Up to v28 the LCD-off comparator result lived in `cmp` alone,
            // the LYC latch and STAT line held low; they now hold it.
            self.derived_lcd_off(cmp);
        }
        // The border surface is derived (not serialized); recomposite it from
        // the loaded `front` so `sgb_border()` is valid immediately after a
        // load, before the next frame renders. No-op off SGB / no border.
        self.sgb_composite_border();
        Ok(())
    }

    /// The FF41 write engine and the fields after it (v2 on).
    fn read_stat_engine(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.eng_stat = r.u8()?;
        self.eng_stat_pending = r.read_opt(|r| {
            let phase1 = r.u8()?;
            if r.version() < 36 {
                // retired: the final value, the pre-write line level, the mode
                // at the write's instant
                r.skip(3)?;
            }
            Ok(EngStatPending { phase1, k: r.u8()? })
        })?;
        if (5..36).contains(&r.version()) {
            r.read_opt(|r| r.skip(2))?; // retired: `eng_stat_half`
        }
        self.eng_mfi_prev = r.u8()?;
        if r.version() < 36 {
            r.read_opt(|r| r.skip(3))?; // retired: `ff41_ds_drop`
            r.skip(1)?; // retired: `stat_if_squash`
        }
        if r.version() < 36 {
            // retired: the PPU's acknowledge-window masks and `ly0_pulse_age`
            r.skip(3)?;
        }
        if r.version() < 36 {
            r.skip(3)?; // retired: `m0sh_age`, `m0sh_dot`
        }
        Ok(())
    }

    /// The retired STOP / VRAM-write fields that older streams carry after
    /// the window machine's portion.
    /// Skips the retired STOP and VRAM-write bytes; of a v2-v13 stream it
    /// returns the earlier window's immediate-compare latch that sits among
    /// them (`Ppu::window_from_earlier`).
    fn skip_retired_stop_fields(&mut self, r: &mut Reader<'_>) -> Result<Option<u8>, StateError> {
        let v = r.version();
        if (2..36).contains(&v) {
            // retired: `stop_anchor_set`, `stop_anchor_midframe`,
            // `stop_leave_lcd_on`, `stop_leave_k`, `lcd_enable_in_ds`
            r.skip(5)?;
        }
        let mut latch = None;
        if (2..=13).contains(&v) {
            // The earlier window's immediate-compare latch, then its
            // cross-line latch (dropped).
            latch = Some(r.u8()?);
            r.skip(1)?;
        }
        if (2..36).contains(&v) {
            r.skip(3)?; // retired: `vram_wr_line`, `vram_wr_dot`
        }
        Ok(latch)
    }

    /// The SGB view (v4 on). Its presence is the model's (`Ppu::new`), which
    /// the header's model flag checks; v4-v6 have no such flag, so a state
    /// whose view presence disagrees with this machine is rejected here.
    fn read_sgb_view(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        if r.bool()? != self.sgb.is_some() {
            return Err(StateError::ModelMismatch);
        }
        if let Some(s) = self.sgb.as_mut() {
            s.read_view_state(r)?;
        }
        Ok(())
    }
}

impl Ppu {
    /// The OAM DMA portion of the PPU's save-state stream, between
    /// `dma_freeze` and `enabled`: `oam_scan_cut`, one byte in every version.
    fn write_oam_dma_state(&self, w: &mut Writer) {
        w.bool(self.oam_scan_cut);
    }

    /// Reads what [`Self::write_oam_dma_state`] writes, for every stream
    /// version that loads.
    fn read_oam_dma_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.oam_scan_cut = r.bool()?;
        Ok(())
    }

    /// The speed-switch portion of the PPU's save-state stream, between
    /// `dhalf` and the retired `lcd_shift_dots` bytes: the LCD half-dot count
    /// ([`Self::lcd_half_dots`]).
    fn write_irq_halt_stop_state(&self, w: &mut Writer) {
        w.u8(self.lcd_half_dots);
    }

    /// Reads what [`Self::write_irq_halt_stop_state`] writes. Every stream
    /// from v2 on holds one byte here, the count the LCD-off realignment
    /// reads, kept with the same meaning. Up to v39 two retired flags follow
    /// further on (the late-halt tag of a line-start STAT rise after
    /// `pending_if`, the mode-0 rise flag after `lyc_interrupt_line`, v1
    /// included), skipped in place by [`Self::read_state`].
    fn read_irq_halt_stop_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.lcd_half_dots = r.u8()? & 7;
        Ok(())
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
