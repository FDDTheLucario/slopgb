// SPDX-License-Identifier: GPL-2.0-only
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
            0xFF41 => {
                // The halt-woken re-fetch boundary override rides on top
                // of the read-law mode; the sole non-probe consumer.
                let vm = self.vis_mode_read();
                let vm = self.halt_refetch_read_override(vm).unwrap_or(vm);
                0x80 | self.stat_en | (u8::from(self.read_cmp()) << 2) | vm
            }
            0xFF42 => self.scy,
            0xFF43 => self.scx,
            0xFF44 => self.derived_ly().unwrap_or(self.ly),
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
        // A staged mid-mode-3 render write (SCY/SCX/BGP/OBP) SURVIVES the
        // architectural write and strobe-commits at the render frame instead of
        // the leading edge (the io write lands at the write M-cycle's END —
        // `GB_advance_cycles` runs the display coroutine BEFORE the write commits,
        // memory.c / sm83_cpu.c — so the pixel pipe sees the new value only from
        // the next dot). Collapsing it here onto the write's edge would merge the
        // late_scx/late_disable/late_wx render-length legs SameBoy separates by
        // whether the commit lands before/after the fine-scroll comparator's first
        // sample (`late_scx4`). LCDC lands via the split `render_lcdc` view.
        // The render-frame debt ([`Ppu::stage_write`]) keeps the staged commit
        // alive past the write's own `tick_machine` (its `dots_left` exceeds the
        // M-cycle's half-dots), so the stage is still present here and this
        // survive-check holds, letting the debt-delayed strobe commit at the read
        // frame instead of a redundant M-cycle-END (D+4) re-commit clobbering it.
        // On the un-shifted DMG path (debt 0) the stage drains inside
        // `tick_machine`, so this is false and the M-cycle-END commit still runs.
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
                // Record the attempt for the DS line-end VRAM read release
                // (blocked attempts too — the M-cycle cost is what SameBoy
                // spreads).
                self.vram_wr_line = self.line;
                self.vram_wr_dot = self.dot;
                if !self.vram_write_blocked() {
                    self.vram[self.vram_index(addr)] = value;
                }
            }
            0xFE00..=0xFE9F => {
                if !self.oam_write_blocked() {
                    let i = usize::from(addr - 0xFE00);
                    self.oam[i] = value;
                    if self.oam_scan_on_row0() {
                        oam_bug_row0_write_pattern(&mut self.oam, i);
                    }
                }
            }
            0xFF40 => self.write_lcdc(value),
            0xFF41 if self.derived_grid() => self.derived_stat_write(value & STAT_SRC_ALL),
            0xFF41 => self.legacy_stat_write(value),
            0xFF42 => self.scy = value,
            0xFF43 => self.scx = value,
            0xFF44 => {} // LY is read-only.
            0xFF4A => {
                // SameBoy `memory.c:1459`: the write lands architecturally and
                // schedules the window-Y compare (`Ppu::wy_check`) for the next
                // 4-dot boundary, which is how a mid-line WY write can still
                // trigger — or un-trigger — this line's window.
                if !self.derived_grid() {
                    self.wy = value;
                    self.schedule_wy_check();
                } else if self.model.is_cgb() && self.enabled {
                    // Derived clock, CGB: effective two dots on (FF4A reads
                    // the old value until then — no read can land inside).
                    self.wy_check_in = engine::WY_LAG | line_clock::cgb_write_lag_hd(self.ds);
                } else {
                    // Derived clock, DMG: effective at once; the next
                    // compare dot sees it.
                    self.wy = value;
                }
            }
            // Derived clock, CGB: LYC takes effect two dots after the write's
            // sample, with no write-time trigger — the dot-clocked compare
            // raises the interrupt if the new value matches once it is in
            // (`lycEnable/lycwirq_trigger_ly00_stat50_{1,2,3}`: a matching
            // write sampled on line 0's dot 0 fires on CGB because the VBlank
            // source has dropped by dot 2; on DMG it is effective on dot 0,
            // under that source, and does not).
            0xFF45 if self.derived() && self.model.is_cgb() => {
                self.lyc_ev_m_staged = Some((value, line_clock::cgb_lyc_lag_dots(self.ds)));
            }
            0xFF45 if self.derived_grid() => self.derived_lyc_write(value),
            0xFF45 => self.legacy_lyc_write(value),
            0xFF47 => self.bgp = value,
            0xFF48 => self.obp0 = value,
            0xFF49 => self.obp1 = value,
            0xFF4B => {
                // Latch a mid-line WX rewrite for the un-catch law (see
                // `Render::wx_write_dot`; DMG too) at the cc+0 write dot HERE, NOT
                // in `commit_eff`: the render-VIEW `eff.wx` defers to the strobe
                // dot (a WX survive-stage for the window activation comparator —
                // `late_wx_ds`, m3_wx_*), while the un-catch read law is calibrated
                // to the write's cc+0 dot, so its input stays here.
                if self.render.active {
                    self.render.wx_write_dot = self.dot;
                }
                self.window_wx_uncatch();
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
        let win_on = self.lcdc & LCDC_WIN_ENABLE == 0 && value & LCDC_WIN_ENABLE != 0;
        self.lcdc = value;
        // An LCDC write schedules the window-Y compare exactly like a WY one
        // (SameBoy `memory.c:1570`): enabling the window mid-line re-runs the
        // WY == comparison test, so the window can still catch this line.
        // An LCDC write's compare lands one dot later than a WY write's:
        // dual-traced on `window/late_enable_afterVblank_2`, where SameBoy
        // takes the bit-5 enable at the line boundary (`ly0 cfl0`) and its
        // compare falls on the NEXT line (miss, window never draws) while the
        // same write reaches slopgb at `ly0 dot452`, whose compare would still
        // see line 0 and latch.
        if !self.derived_grid() {
            self.schedule_wy_check_at(2);
        } else if self.model.is_cgb() && win_on && was_on {
            // Derived clock, CGB: the window-Y compare sees LCDC.5 two dots
            // on, like a WY write (`late_enable_afterVblank_{1,2,3}`: an
            // enable at the line's dot 448 arms it, at 452 only on DMG).
            self.wy_check_in = engine::WIN_EN_LAG | line_clock::cgb_write_lag_hd(self.ds);
        }
        let now_on = value & LCDC_ENABLE != 0;
        if was_on && !now_on {
            let held = self.derived_grid().then(|| self.derived_lcd_off_match());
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
            self.vis_early = false;
            self.vis_hold_until = 0;
            self.render_finished = true;
            self.m0_src = false;
            self.m0_rise_dot = false;
            self.hdma_lead = false;
            // An in-flight CGB FF45-write IRQ dies with the LCD
            // (gambatte: disabling cancels every scheduled memevent).
            self.lyc_if_delay = 0;
            self.flush_stat_copies();
            self.render.active = false;
            self.render.win_active = false;
            self.win_start_pending = false;
            // The post-switch exit-table latches die with the LCD
            // (the frame they classify is gone; SameBoy's freeze path is
            // LCD-bound).
            self.stop_anchor_set = false;
            self.stop_anchor_midframe = false;
            self.stop_leave_lcd_on = false;
            self.stop_leave_k = 2;
            let white = self.white();
            self.front.fill(white);
            match held {
                Some(held) => self.derived_lcd_off(held),
                None => self.legacy_level_edge(),
            }
        } else if !was_on && now_on {
            // LCD on: glitched first line (`lcdon_timing-GS`); the LYC
            // comparison restarts against LY=0 immediately and can raise
            // the STAT line in this very cycle (`stat_lyc_onoff` round 4).
            self.enabled = true;
            self.line = 0;
            self.dot = 0;
            self.ly = 0;
            // The alignment shadow re-anchors at enable, like
            // SameBoy's `double_speed_alignment = 0` (memory.c:1510).
            self.sb_dsa8 = 0;
            // An enable re-anchors the PPU frame (the e-law: the DS
            // enable quantizes the phase to the 4-dot grid), so the
            // post-switch exit-table latches restart; record the enable's
            // speed (the lcdoff-dance −4 rp class term).
            self.stop_anchor_set = false;
            self.stop_anchor_midframe = false;
            self.stop_leave_lcd_on = false;
            self.stop_leave_k = 2;
            self.lcd_enable_in_ds = self.ds;
            // The event comparator's delayed FF45 copy restarts in sync
            // (gambatte lycIrq.lcdReset).
            self.lyc_event = self.lyc;
            self.glitch_line = true;
            // Hardware keeps the panel blank for the whole first frame
            // after enabling (see `frame_skip`).
            self.frame_skip = true;
            self.line_render_done = false;
            self.irq_done = false;
            self.flip_dot = 0;
            self.vis_early = false;
            self.vis_hold_until = 0;
            self.render_finished = false;
            self.m0_src = false;
            self.m0_rise_dot = false;
            self.hdma_lead = false;
            self.flush_stat_copies();
            self.render.active = false;
            self.wy_triggered = false;
            self.wy_check_in = 0;
            self.win_line = 0xFF;
            self.win_start_pending = false;
            if self.derived_grid() {
                self.derived_lcd_on();
            } else {
                self.legacy_level_edge();
            }
        }
    }
}
