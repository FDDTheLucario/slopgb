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
    #[expect(
        clippy::too_many_lines,
        reason = "one match over every PPU register write"
    )]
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
            0xFF41 => {
                let old = self.stat_en;
                let data = value & STAT_SRC_ALL;
                if self.enabled {
                    let fire = if self.model.is_cgb() {
                        // Retroactive pulse reach: the CGB line-start m2
                        // pulse sits a sub-cycle after our dot-0 tick, so
                        // a write committing in that same M-cycle still
                        // decides it (the un-fire direction is
                        // unrepresentable — m2enable disable_1 stays a
                        // documented swap).
                        let retro = self.dot == 0
                            && !self.glitch_line
                            && (1..=143).contains(&self.line)
                            && old & STAT_SRC_HBLANK == 0
                            && !self.m2_pulse_fires(old)
                            && self.m2_pulse_fires(data);
                        // (The FF45-write edge-only engine-line guard does
                        // NOT port here: the FF41 retro/m2 pulse reach is
                        // event-like in the pinned m2enable cells — the guard
                        // was built + measured +3 fails there.)
                        retro || self.stat_write_trigger_cgb(old, data)
                    } else {
                        // The glitch trigger, plus the DMG pulse reach:
                        // an m2 enable committing at the pulse's M-cycle
                        // or the one after re-decides a pulse that did
                        // not exist under the old enables (old m2en off),
                        // blocked by the held LYC match — through the
                        // *new* lyc enable at dot 0, either enable at
                        // dot 4 (the m2enable late_enable /
                        // late_enable_after_lycint(_disable) dmg08 cell
                        // grids pin all eleven cells).
                        // The cc+0 write records the STAT-enable a full M-cycle
                        // (4 dots) EARLIER than the cc+4 frame the {0,4} window +
                        // the data-only dot-0 lycen were calibrated against, so add
                        // the +4 read-debt (`rd`) so the retro resolves in that
                        // frame: late_enable_2 (dot4 → rd8, out of window, want
                        // no-fire) + late_enable_after_lycint_disable_2 (dot0 → rd4,
                        // held-LYC suppressed via the data|old lycen, want no-fire).
                        let rd = self.dot + 4;
                        let retro = (rd == 0 || rd == 4)
                            && !self.glitch_line
                            && (1..=144).contains(&self.line)
                            && old & (STAT_SRC_OAM | STAT_SRC_HBLANK) == 0
                            && data & STAT_SRC_OAM != 0
                            && data & STAT_SRC_HBLANK == 0
                            && {
                                let lycen = if rd == 0 { data } else { data | old };
                                !(lycen & STAT_SRC_LYC != 0 && self.lyc_ev_m == self.line - 1)
                            };
                        retro || self.stat_write_trigger_dmg(old)
                    };
                    if fire {
                        self.pending_if |= IF_STAT;
                    }
                    // Seed the held-high engine level for
                    // the suppressed DS line-start carryover enable (the
                    // `lyc_carryover` DS dots-0-1 suppression in
                    // `stat_write_trigger_cgb`): hardware's line is still
                    // HIGH from the previous line's mode-0 there, so the
                    // post-write level (fresh bit6 + the held carryover
                    // match) continues it — without the seed the next dot's
                    // engine tick re-fires the same edge as a spurious 0→1.
                    if self.model.is_cgb()
                        && self.ds
                        && self.dot < 2
                        && old & STAT_SRC_HBLANK != 0
                        && old & STAT_SRC_LYC == 0
                        && data & STAT_SRC_LYC != 0
                        && (1..=143).contains(&self.line)
                        && self.lyc == self.line - 1
                    {
                        self.stat_update.force_level(true);
                    }
                    self.stat_en = data;
                    // The CGB FF41 two-phase write for the engine
                    // view (see `eng_stat_pending` for the full schedule):
                    // phase-1 (mode bits new, bit6 old) applies at engine
                    // tick commit+2 (= SameBoy T0), the final value at
                    // commit+4, externals in between edging against the
                    // armed phase-1.
                    if self.model.is_cgb() && self.law_shift() == 0 && (!self.ds || self.derived())
                    {
                        // Single speed: the two-phase engine view (see the
                        // `eng_stat_pending` field doc for the schedule).
                        // phase-1 = mode bits NEW, LYC enable (bit 6) OLD —
                        // SameBoy `GB_CONFLICT_STAT_CGB` holds bit 6 one T
                        // past the mode bits.
                        //
                        // Double speed: 1 T = half a dot — the whole window is
                        // sub-dot, and the deferred DS write commit (+1 dot)
                        // already lands at the hardware instant: the engine
                        // sees the new value from the next tick (immediate),
                        // with the write-after-tick order giving the
                        // display-step-first collision semantics the
                        // `lyc0_m1disable_ds` / `lyc153_m1disable_ds` pairs
                        // pin (together with the DS line-153 lyfc table).
                        // Derived clock: bit 6 takes effect with the
                        // rest (`lycEnable/late_ff41_enable_lcdoffset1_1`:
                        // an LYC enable sampled at `p = 1` is in by 3).
                        let phase1 = if self.derived() {
                            data
                        } else {
                            (old & STAT_SRC_LYC) | (data & !STAT_SRC_LYC)
                        };
                        self.eng_stat_pending = Some(EngStatPending {
                            phase1,
                            fin: data,
                            pre_high: self.stat_update.line(),
                            mfi_t0: 0,
                            k: 0,
                        });
                    } else if !self.model.is_cgb()
                        && self.line == 153
                        && !self.glitch_line
                        && !self.derived()
                    {
                        // On LINE 153 the DMG FF41
                        // engine-view (`eng_stat`) write commits its
                        // disable/enable ~2 dots LATER than the cc+4 whole-
                        // dot landing — the line-153 write quirk. SameBoy's
                        // VBLANK-disable on line 153 lands COINCIDENT with the
                        // LYC=153 re-latch (dot 6), so the held LYC match keeps
                        // the STAT line high across the disable → no fresh edge
                        // (`lycEnable/lyc153_late_m1disable_3` want E0; slopgb's
                        // whole-dot cc+4 commit at dot 4 dropped the line 2 dots
                        // before the LYC re-latch → spurious edge → E2). Deferring
                        // ONLY the engine `eng_stat` view via the odd-half
                        // `stat_update_half` resolves it at the
                        // coincident sub-dot without moving the whole-dot cc+4
                        // FF41-read frame. Line-153-scoped (the write side of the
                        // documented line-153 LYC side-effect zone). The sibling
                        // `m0enable/lycdisable_ff41_2` (line 1) is untouched.
                        self.eng_stat_half = Some((data, 2));
                        self.eng_stat_pending = None;
                    } else {
                        self.eng_stat = data;
                        self.eng_stat_pending = None;
                        // Record a DS LYC-enable DROP for the
                        // m0-flip dip (see `ff41_ds_drop`).
                        if self.model.is_cgb()
                            && self.ds
                            && old & STAT_SRC_LYC != 0
                            && data & STAT_SRC_LYC == 0
                        {
                            self.ff41_ds_drop = Some((self.line, self.dot));
                        }
                    }
                    self.stage_stat_copies();
                    self.refresh_cmp(false);
                    if fire {
                        // When the write-trigger fired, re-sync the [`StatUpdate`]
                        // line to the post-write level so the next dot-clocked
                        // `stat_update_tick` does NOT re-fire the SAME edge — else
                        // enabling a source whose condition is already met fires IF
                        // twice (`ff41_enable_lyc_fires_once`). The edge is
                        // discarded; this only seeds the line level. Gated on `fire`:
                        // a write that does NOT trigger here must leave the line
                        // untouched so a legitimate dot-engine rise next tick still
                        // fires (the un-gated sync suppressed 15 lifts).
                        let _ = self.stat_update.update(
                            self.mode_for_interrupt,
                            data,
                            self.lyc_interrupt_line,
                        );
                    }
                    // Suppress the spurious mid-mode-2 OAM rise. Lines 1-143 carry
                    // the OAM (mode-2) STAT source high only across the line-start
                    // window (dots 0-3), then drop to NONE
                    // (`update_mode_for_interrupt`). A FRESH OAM enable landing in
                    // that window (the cc+0 write records it 4 dots before its true
                    // cc+4 commit at dot 4, where mfi is already NONE) makes the
                    // dot-engine see a 0→1 edge one dot later and fire IF — but the
                    // line-start m2 pulse already passed, so SameBoy raises nothing
                    // (`m2enable/late_enable_m0disable_2` want 0: enable at ly2 dot
                    // 0, old=HBLANK excludes retro). When neither retro nor the
                    // write-trigger fired (`!fire`), seed the engine line HIGH (STAT
                    // blocking, no edge) so the post-window rise is spent; the line
                    // falls silently at dot 4. A carried-from-prev-line OAM
                    // (`old & OAM != 0`) fires its real dot-0 pulse and is excluded.
                    if !self.model.is_cgb()
                        && !fire
                        && self.dot < 4
                        && (1..=143).contains(&self.line)
                        && !self.glitch_line
                        && old & STAT_SRC_OAM == 0
                        && data & STAT_SRC_OAM != 0
                    {
                        self.stat_update.force_level(true);
                    }
                } else {
                    self.stat_en = data;
                    self.eng_stat = data;
                    self.eng_stat_pending = None;
                    self.flush_stat_copies();
                    self.legacy_level_edge();
                }
            }
            0xFF42 => self.scy = value,
            0xFF43 => self.scx = value,
            0xFF44 => {} // LY is read-only.
            0xFF4A => {
                // SameBoy `memory.c:1459`: the write lands architecturally and
                // schedules the window-Y compare (`Ppu::wy_check`) for the next
                // 4-dot boundary, which is how a mid-line WY write can still
                // trigger — or un-trigger — this line's window.
                if !self.derived() {
                    self.wy = value;
                    self.schedule_wy_check();
                } else if self.model.is_cgb() {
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
            0xFF45 => {
                let old = self.lyc;
                self.lyc = value;
                // Fresh-write signal for the line-153 STAT-delivery retime
                // (see `l153_lyc_write_dot`). CGB only.
                if self.model.is_cgb() && self.line == 153 {
                    self.l153_lyc_write_dot = self.dot;
                }
                // The comparison retriggers immediately on LYC writes while
                // the comparison clock runs (`stat_lyc_onoff`).
                if self.enabled && old != value {
                    let before = self.pending_if;
                    if self.model.is_cgb() {
                        self.write_lyc_cgb(old, value);
                    } else {
                        self.write_lyc_dmg(old, value);
                    }
                    if (self.pending_if & !before) & IF_STAT != 0 {
                        // `& !before` keys on a NEWLY-set STAT bit (the trigger
                        // fired this call), not one already pending from an earlier
                        // tick this M-cycle, so the sync only fires for the
                        // double-fire case (the un-gated form dropped 15
                        // SameBoy-passing rows). The FF45 analogue of the FF41
                        // re-sync above: the LYC-write trigger just fired, so
                        // re-derive `lyc_interrupt_line` for the NEW LYC and re-sync
                        // the `StatUpdate` line so the next dot tick does NOT re-fire
                        // the same match (`ff45_match_fires_once`). The edge
                        // is discarded.
                        let ly = self.ly_for_comparison();
                        if ly != -1 {
                            self.lyc_interrupt_line = ly == i16::from(self.lyc);
                        }
                        let _ = self.stat_update.update(
                            self.mode_for_interrupt,
                            self.stat_en,
                            self.lyc_interrupt_line,
                        );
                    }
                } else {
                    self.lyc_event = value;
                    self.lyc_ev_m = value;
                    self.legacy_level_edge();
                }
            }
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
        if !self.derived() {
            self.schedule_wy_check_at(2);
        } else if self.model.is_cgb() && win_on {
            // Derived clock, CGB: the window-Y compare sees LCDC.5 two dots
            // on, like a WY write (`late_enable_afterVblank_{1,2,3}`: an
            // enable at the line's dot 448 arms it, at 452 only on DMG).
            self.wy_check_in = engine::WIN_EN_LAG | line_clock::cgb_write_lag_hd(self.ds);
        }
        let now_on = value & LCDC_ENABLE != 0;
        if was_on && !now_on {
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
            self.legacy_level_edge();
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
            self.legacy_level_edge();
        }
    }
}
