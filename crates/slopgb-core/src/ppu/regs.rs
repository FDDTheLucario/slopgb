// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! PPU register read/write dispatch (FF40-FF4B) + LCDC.7 enable/disable. The
//! mode-3 write strobe staging (stage_write/commit_eff/strobe_tick) lives in
//! regs/stage.rs. docs/ARCHITECTURE.md §Mode-3 write strobe. Oracle: mealybug m3_*, gambatte scx/scy/dmgpalette during_m3.

use super::*;

impl Ppu {
    /// Read VRAM (0x8000-0x9FFF, current bank), OAM (0xFE00-0xFE9F), or a
    /// PPU register (FF40-FF4B, FF4F, FF68-FF6B). Mode-based access blocking
    /// applies to VRAM/OAM.
    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            0x8000..=0x9FFF => {
                if self.vram_read_blocked() {
                    0xFF
                } else {
                    self.vram[self.vram_index(addr)]
                }
            }
            0xFE00..=0xFE9F => {
                if self.oam_read_blocked() {
                    0xFF
                } else {
                    self.oam[usize::from(addr - 0xFE00)]
                }
            }
            0xFF40 => self.lcdc,
            0xFF41 => self.derived_stat(),
            0xFF42 => self.scy,
            0xFF43 => self.scx,
            0xFF44 => self.derived_ly(),
            0xFF45 => self.lyc,
            0xFF47 => self.bgp,
            0xFF48 => self.obp0,
            0xFF49 => self.obp1,
            0xFF4A => self.wy,
            0xFF4B => self.wx,
            0xFF4F if self.model.is_cgb() => 0xFE | self.vbk,
            0xFF68 if self.model.is_cgb() => 0x40 | self.bcps,
            0xFF69 if self.model.is_cgb() => {
                if self.pal_ram_blocked() {
                    0xFF
                } else {
                    self.bg_pal_ram[usize::from(self.bcps & 0x3F)]
                }
            }
            0xFF6A if self.model.is_cgb() => 0x40 | self.ocps,
            0xFF6B if self.model.is_cgb() => {
                if self.pal_ram_blocked() {
                    0xFF
                } else {
                    self.obj_pal_ram[usize::from(self.ocps & 0x3F)]
                }
            }
            0xFF6C if self.model.is_cgb() => 0xFE | self.opri,
            _ => 0xFF,
        }
    }

    /// Write counterpart of [`Self::read`]. Returns IF bits raised by the
    /// write itself (same encoding as [`Self::tick`]): STAT/LYC/LCDC writes
    /// can raise the STAT line in the very M-cycle of the write —
    /// `stat_lyc_onoff` round 4 needs that interrupt to dispatch before the
    /// next instruction — so the caller must OR the returned bits into IF
    /// immediately, like a `tick` result.
    pub fn write(&mut self, addr: u16, value: u8) -> u8 {
        // Architectural commit point: converge the pipeline view with the
        // registers (the staged copy of this same write may already have
        // expired into it — see `stage_write`; writes that never went
        // through the staging path land in both views here).
        //
        // A staged mid-mode-3 render write (SCY/SCX/BGP/OBP) survives the
        // architectural write and commits when its strobe counts out
        // ([`Ppu::stage_write`]), not at the write's own edge. LCDC lands via
        // the split `render_lcdc` view. Where the stage has already drained
        // (no debt) the commit here still runs.
        let staged_pending = matches!(addr, 0xFF42 | 0xFF43 | 0xFF47..=0xFF49 | 0xFF4B)
            && !self.glitch_line
            && self
                .staged
                .as_ref()
                .is_some_and(|s| s.addr == addr && s.value == value);
        if !staged_pending {
            if self.staged.as_ref().is_some_and(|s| s.addr == addr) {
                self.staged = None;
            }
            self.commit_eff(addr, value);
        }
        match addr {
            0x8000..=0x9FFF => {
                if !self.vram_write_blocked() {
                    self.vram[self.vram_index(addr)] = value;
                }
            }
            0xFE00..=0xFE9F => {
                if !self.oam_write_blocked() {
                    let i = usize::from(addr - 0xFE00);
                    self.oam[i] = value;
                    self.oam_write_line_start_glitch(i);
                }
            }
            0xFF40 => self.write_lcdc(value),
            0xFF41 => self.derived_stat_write(value & STAT_SRC_ALL),
            0xFF42 => self.scy = value,
            0xFF43 => self.scx = value,
            0xFF44 => {} // LY is read-only.
            0xFF4A => {
                self.window_wy_write(value);
            }
            // CGB: LYC takes effect two dots after the write's
            // sample, with no write-time trigger — the dot-clocked compare
            // raises the interrupt if the new value matches once it is in
            // (`lycEnable/lycwirq_trigger_ly00_stat50_{1,2,3}`: a matching
            // write sampled on line 0's dot 0 fires on CGB because the VBlank
            // source has dropped by dot 2; on DMG it is effective on dot 0,
            // under that source, and does not).
            0xFF45 if self.enabled && self.model.is_cgb() => {
                self.lyc_ev_m_staged = Some((value, line_clock::cgb_lyc_lag_dots(self.ds)));
            }
            0xFF45 => self.derived_lyc_write(value),
            0xFF47 => self.bgp = value,
            0xFF48 => self.obp0 = value,
            0xFF49 => self.obp1 = value,
            0xFF4B => {
                self.window_wx_write(value);
                self.wx = value;
            }
            0xFF4F if self.model.is_cgb() => self.vbk = value & 1,
            0xFF68 if self.model.is_cgb() => self.bcps = value & 0xBF,
            0xFF69 if self.model.is_cgb() => {
                if !self.pal_ram_blocked() {
                    self.bg_pal_ram[usize::from(self.bcps & 0x3F)] = value;
                }
                // Auto-increment happens even when the write is blocked
                // (Pan Docs, "LCD Color Palettes (CGB only)").
                if self.bcps & 0x80 != 0 {
                    self.bcps = 0x80 | (self.bcps.wrapping_add(1) & 0x3F);
                }
            }
            0xFF6A if self.model.is_cgb() => self.ocps = value & 0xBF,
            0xFF6B if self.model.is_cgb() => {
                if !self.pal_ram_blocked() {
                    self.obj_pal_ram[usize::from(self.ocps & 0x3F)] = value;
                }
                if self.ocps & 0x80 != 0 {
                    self.ocps = 0x80 | (self.ocps.wrapping_add(1) & 0x3F);
                }
            }
            0xFF6C if self.model.is_cgb() => self.opri = value & 1,
            _ => {}
        }
        std::mem::take(&mut self.pending_if)
    }

    fn write_lcdc(&mut self, value: u8) {
        let was_on = self.lcdc & LCDC_ENABLE != 0;
        let old = self.lcdc;
        self.lcdc = value;
        self.window_lcdc_write(old, value);
        let now_on = value & LCDC_ENABLE != 0;
        if was_on && !now_on {
            // The LYC register keeps what it last took: FF41 bit 2 reads it
            // and its clock, the line clock, stops (DMG-CPU B page 21: `ROPO`
            // on `TALU`, read through `RUPO` and `SEGO`).
            let held = self.lyc_latch();
            // LCD off: LY=0, mode 0, instantly; the comparison clock stops
            // with the flag frozen (`stat_lyc_onoff`); the displayed frame
            // goes white.
            self.enabled = false;
            self.line = 0;
            self.dot = 0;
            self.ly = 0;
            self.glitch_line = false;
            // Invariant hygiene: frame_skip only matters while enabled and
            // every enable re-arms it; don't leave it stale across off.
            self.frame_skip = false;
            self.line_render_done = true;
            self.irq_done = true;
            self.flip_dot = 0;
            self.render_finished = true;
            self.m0_src = false;
            self.lyc_ev_m_staged = None;
            self.render.active = false;
            self.window_lcd_switch(false);
            let white = self.white();
            self.front.fill(white);
            self.derived_lcd_off(held);
        } else if !was_on && now_on {
            // LCD on: glitched first line (`lcdon_timing-GS`); the LYC
            // comparison restarts against LY=0 immediately and can raise
            // the STAT line in this very cycle (`stat_lyc_onoff` round 4).
            self.enabled = true;
            self.line = 0;
            self.dot = 0;
            self.ly = 0;
            self.lcd_half_dots = 0;
            self.glitch_line = true;
            // Hardware keeps the panel blank for the whole first frame
            // after enabling (see `frame_skip`).
            self.frame_skip = true;
            self.line_render_done = false;
            self.irq_done = false;
            self.flip_dot = 0;
            self.render_finished = false;
            self.m0_src = false;
            self.lyc_ev_m_staged = None;
            self.render.active = false;
            self.window_lcd_switch(true);
            self.derived_lcd_on();
        }
    }
}
