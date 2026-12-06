// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! PPU save-state (de)serialization (a second `impl Ppu` block; see
//! `crate::state`). Covers the registers, OAM, both VRAM banks, the CGB palette
//! RAM, the STAT/LYC event ladder, and the sub-dot fetch/FIFO pipeline (`eff`,
//! `staged`, `render`). `model` is ROM-derived (not serialized — a state loads
//! into a same-model machine); every other field of the live struct is
//! serialized in declaration order, so no field is silently dropped from a
//! round-trip. A few fields are dead scratch (`lcd_regs_written`,
//! `ack_squash_ppu*`) kept only for a stable serialized layout; they are
//! serialized like the rest.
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
        self.render_lcdc = r.u8()?;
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
    /// `model` (ROM-derived — a state loads into a same-model machine) and
    /// `line_clock` (a state loads into whichever clock the machine runs).
    #[expect(
        clippy::too_many_lines,
        reason = "writes every PPU field in format order"
    )]
    pub(crate) fn write_state(&self, w: &mut Writer) {
        w.u64(self.frame_count);
        w.bool(self.lcd_regs_written);

        w.u8(self.lcdc);
        w.u8(self.stat_en);
        w.u8(self.eng_stat);
        w.write_opt(&self.eng_stat_pending, |w, p| {
            w.u8(p.phase1);
            w.u8(p.fin);
            w.bool(p.pre_high);
            w.u8(p.mfi_t0);
            w.u8(p.k);
        });
        match self.eng_stat_half {
            Some((v, hd)) => {
                w.bool(true);
                w.u8(v);
                w.u8(hd);
            }
            None => w.bool(false),
        }
        w.u8(self.eng_mfi_prev);
        w.write_opt(&self.ff41_ds_drop, |w, &(a, b)| {
            w.u8(a);
            w.u16(b);
        });
        w.u8(self.stat_if_squash);
        w.u8(self.ack_squash_ppu_mask);
        w.u8(self.ack_squash_ppu);
        w.u8(self.ly0_pulse_age);
        w.u8(self.m0sh_age);
        w.u16(self.m0sh_dot);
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
        w.bool(self.oam_dma_active);

        w.bool(self.enabled);
        w.u8(self.line);
        w.u16(self.dot);
        w.u8(self.dhalf);
        w.u16(self.lcd_phase_hd as u16);
        w.u8(self.sb_dsa8);
        w.u16(self.lcd_shift_dots);
        w.bool(self.glitch_line);
        w.bool(self.frame_skip);
        w.bool(self.cmp);
        w.bool(self.stat_line);
        w.u8(self.pending_if);
        w.bool(self.stat_halt_late);
        w.bool(self.stat_rise_oam);
        w.bool(self.stat_rise_m0);
        w.bool(self.read_carried);
        w.bool(self.halt_refetch);
        w.bool(self.line_render_done);
        w.bool(self.irq_done);
        w.u16(self.flip_dot);
        w.bool(self.vis_early);
        w.u16(self.vis_hold_until);
        w.bool(self.m0_src);
        w.bool(self.m0_rise_dot);
        w.u8(self.mode_for_interrupt);
        w.bool(self.mfi_m0_prev);
        self.stat_update.write_state(w);
        w.bool(self.lyc_interrupt_line);
        w.bool(self.m0_rise);
        w.bool(self.lyc_rise);
        w.write_opt(&self.m0_access_flip, |w, &v| w.u8(v as u8));
        w.write_opt(&self.pal_access_flip, |w, &v| w.u8(v as u8));
        w.write_opt(&self.m0_stat_flip, |w, &v| w.u8(v as u8));
        w.u8(self.lyc_if_delay);
        w.u16(self.l153_lyc_write_dot);
        w.u8(self.lyc_event);
        w.bool(self.cmp_irq);
        w.u8(self.stat_ev);
        w.write_opt(&self.stat_ev_staged, |w, &(a, b)| {
            w.u8(a);
            w.u8(b);
        });
        w.u8(self.lyc_ev_m);
        w.write_opt(&self.lyc_ev_m_staged, |w, &(a, b)| {
            w.u8(a);
            w.u8(b);
        });
        w.u8(self.stat_lyc_ev);
        w.write_opt(&self.stat_lyc_ev_staged, |w, &(a, b)| {
            w.u8(a);
            w.u8(b);
        });
        w.bool(self.render_finished);
        w.bool(self.hdma_lead);
        w.u16(self.pal_open_dot);

        w.bool(self.wy_triggered);
        w.u16(self.wy_trig_dot);
        w.u8(self.wy_check_in);
        w.bool(self.stop_anchor_set);
        w.bool(self.stop_anchor_midframe);
        w.bool(self.stop_leave_lcd_on);
        w.u8(self.stop_leave_k);
        w.bool(self.lcd_enable_in_ds);
        w.u8(self.vram_wr_line);
        w.u16(self.vram_wr_dot);
        w.bool(self.staged_ds);
        w.bool(self.ds);
        w.u8(self.win_line);
        w.bool(self.win_start_pending);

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
        w.u8(self.obj_en_lag);
        w.bool(self.scan_obj_size);
        self.render.write_state(w);

        w.u32_slice(&self.front[..]);
        w.u32_slice(&self.back[..]);
        w.u32_slice(&self.dmg_palette);
        match &self.sgb {
            Some(s) => {
                w.bool(true);
                s.write_state(w);
            }
            None => w.bool(false),
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "reads every PPU field in format order"
    )]
    pub(crate) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.frame_count = r.u64()?;
        self.lcd_regs_written = r.bool()?;

        self.lcdc = r.u8()?;
        self.stat_en = r.u8()?;
        self.eng_stat = r.u8()?;
        self.eng_stat_pending = r.read_opt(|r| {
            Ok(EngStatPending {
                phase1: r.u8()?,
                fin: r.u8()?,
                pre_high: r.bool()?,
                mfi_t0: r.u8()?,
                k: r.u8()?,
            })
        })?;
        self.eng_stat_half = if r.bool()? {
            Some((r.u8()?, r.u8()?))
        } else {
            None
        };
        self.eng_mfi_prev = r.u8()?;
        self.ff41_ds_drop = r.read_opt(|r| Ok((r.u8()?, r.u16()?)))?;
        self.stat_if_squash = r.u8()?;
        self.ack_squash_ppu_mask = r.u8()?;
        self.ack_squash_ppu = r.u8()?;
        self.ly0_pulse_age = r.u8()?;
        self.m0sh_age = r.u8()?;
        self.m0sh_dot = r.u16()?;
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
        self.oam_dma_active = r.bool()?;

        self.enabled = r.bool()?;
        self.line = r.u8()?;
        self.dot = r.u16()?;
        self.dhalf = r.u8()?;
        self.lcd_phase_hd = r.u16()? as i16;
        self.sb_dsa8 = r.u8()?;
        self.lcd_shift_dots = r.u16()?;
        self.glitch_line = r.bool()?;
        self.frame_skip = r.bool()?;
        self.cmp = r.bool()?;
        self.stat_line = r.bool()?;
        self.pending_if = r.u8()?;
        self.stat_halt_late = r.bool()?;
        self.stat_rise_oam = r.bool()?;
        self.stat_rise_m0 = r.bool()?;
        self.read_carried = r.bool()?;
        self.halt_refetch = r.bool()?;
        self.line_render_done = r.bool()?;
        self.irq_done = r.bool()?;
        self.flip_dot = r.u16()?;
        self.vis_early = r.bool()?;
        self.vis_hold_until = r.u16()?;
        self.m0_src = r.bool()?;
        self.m0_rise_dot = r.bool()?;
        self.mode_for_interrupt = r.u8()?;
        self.mfi_m0_prev = r.bool()?;
        self.stat_update.read_state(r)?;
        self.lyc_interrupt_line = r.bool()?;
        self.m0_rise = r.bool()?;
        self.lyc_rise = r.bool()?;
        self.m0_access_flip = r.read_opt(|r| Ok(r.u8()? as i8))?;
        self.pal_access_flip = r.read_opt(|r| Ok(r.u8()? as i8))?;
        self.m0_stat_flip = r.read_opt(|r| Ok(r.u8()? as i8))?;
        self.lyc_if_delay = r.u8()?;
        self.l153_lyc_write_dot = r.u16()?;
        self.lyc_event = r.u8()?;
        self.cmp_irq = r.bool()?;
        self.stat_ev = r.u8()?;
        self.stat_ev_staged = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.lyc_ev_m = r.u8()?;
        self.lyc_ev_m_staged = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.stat_lyc_ev = r.u8()?;
        self.stat_lyc_ev_staged = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.render_finished = r.bool()?;
        self.hdma_lead = r.bool()?;
        self.pal_open_dot = r.u16()?;

        self.wy_triggered = r.bool()?;
        self.wy_trig_dot = r.u16()?;
        self.wy_check_in = r.u8()?;
        self.stop_anchor_set = r.bool()?;
        self.stop_anchor_midframe = r.bool()?;
        self.stop_leave_lcd_on = r.bool()?;
        self.stop_leave_k = r.u8()?;
        self.lcd_enable_in_ds = r.bool()?;
        self.vram_wr_line = r.u8()?;
        self.vram_wr_dot = r.u16()?;
        self.staged_ds = r.bool()?;
        self.ds = r.bool()?;
        self.win_line = r.u8()?;
        self.win_start_pending = r.bool()?;

        self.eff.read_state(r)?;
        self.staged = if r.bool()? {
            Some(StagedWrite::read_state(r)?)
        } else {
            None
        };
        self.render_lcdc_pending = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.tile_sel_glitch = r.u8()?;
        self.obj_en_lag = r.u8()?;
        self.scan_obj_size = r.bool()?;
        self.render.read_state(r)?;

        r.u32_slice_into(&mut self.front[..])?;
        r.u32_slice_into(&mut self.back[..])?;
        r.u32_slice_into(&mut self.dmg_palette)?;
        // The `sgb` presence is model-fixed (set by `Ppu::new`), but the flag
        // is written for a self-describing stream; load into the existing view
        // if both agree, else honor the serialized shape.
        self.sgb = if r.bool()? {
            let mut s = self.sgb.take().unwrap_or_else(SgbView::new);
            s.read_state(r)?;
            Some(s)
        } else {
            None
        };
        // The border surface is derived (not serialized); recomposite it from
        // the loaded `front` so `sgb_border()` is valid immediately after a
        // load, before the next frame renders. No-op off SGB / no border.
        self.sgb_composite_border();
        Ok(())
    }
}
