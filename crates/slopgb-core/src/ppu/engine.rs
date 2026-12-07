// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

impl Ppu {
    pub fn new(model: Model) -> Self {
        Self {
            model,
            frame_count: 0,
            lcd_regs_written: false,
            lcdc: 0,
            stat_en: 0,
            eng_stat: 0,
            eng_stat_pending: None,
            eng_mfi_prev: 0,
            ack_squash_ppu_mask: 0,
            ack_squash_ppu: 0,
            ly0_pulse_age: 0,
            scy: 0,
            scx: 0,
            ly: 0,
            lyc: 0,
            bgp: 0,
            obp0: 0,
            obp1: 0,
            wy: 0,
            wx: 0,
            vbk: 0,
            opri: 0,
            dmg_compat: false,
            bcps: 0,
            ocps: 0,
            bg_pal_ram: [0xFF; 64],
            obj_pal_ram: [0xFF; 64],
            vram: vec![0u8; 0x4000]
                .into_boxed_slice()
                .try_into()
                .unwrap_or_else(|_| unreachable!()),
            oam: [0; 0xA0],
            dma_freeze: None,
            oam_dma_active: false,
            enabled: false,
            line: 0,
            dot: 0,
            dhalf: 0,
            sb_dsa8: 0,
            glitch_line: false,
            frame_skip: false,
            pending_if: 0,
            m0_src: false,
            m0_rise_dot: false,
            mode_for_interrupt: 0,
            mfi_m0_prev: false,
            stat_update: crate::stat_update::StatUpdate::new(),
            lyc_interrupt_line: false,
            m0_rise: false,
            pal_access_flip: None,
            m0_stat_flip: None,
            lyc_ev_m_staged: None,
            stat_halt_late: false,
            stat_rise_oam: false,
            stat_rise_m0: false,
            read_carried: false,
            line_render_done: true,
            irq_done: true,
            flip_dot: 0,
            vis_early: false,
            vis_hold_until: 0,
            render_finished: true,
            hdma_lead: false,
            pal_open_dot: 0,
            wy_triggered: false,
            wy_trig_dot: 0,
            wy_check_in: 0,
            stop_anchor_set: false,
            stop_anchor_midframe: false,
            stop_leave_lcd_on: false,
            stop_leave_k: 2,
            lcd_enable_in_ds: false,
            staged_ds: false,
            ds: false,
            win_line: 0xFF,
            win_start_pending: false,
            eff: PipeRegs {
                lcdc: 0,
                render_lcdc: 0,
                scy: 0,
                scx: 0,
                bgp: 0,
                obp0: 0,
                obp1: 0,
                wy: 0,
                wx: 0,
            },
            staged: None,
            render_lcdc_pending: None,
            tile_sel_glitch: 0,
            scan_obj_size: false,
            render: Render::new(),
            front: pixel_buffer(0xFF_FFFF),
            back: pixel_buffer(0xFF_FFFF),
            dmg_palette: [0xFF_FFFF, 0xAA_AAAA, 0x55_5555, 0x00_0000],
            sgb_mono: false,
            sgb: matches!(model, Model::Sgb | Model::Sgb2).then(SgbView::new),
        }
    }

    /// Advance one dot. Returns IF bits to request
    /// (bit 0 = vblank, bit 1 = STAT), 0 if none.
    pub fn tick(&mut self) -> u8 {
        self.strobe_tick();
        // The deferred BG-fetcher LCDC render view catches up: applied
        // before this dot's `render_step` so
        // a write staged K dots ago drives the fetch grid from dot W+K.
        self.tile_sel_glitch = self.tile_sel_glitch.saturating_sub(1);
        let stage = if let Some((_, dots)) = &mut self.render_lcdc_pending {
            *dots -= 1;
            Some(*dots)
        } else {
            None
        };
        if !self.model.is_cgb() && stage == Some(1) {
            let value = self.render_lcdc_pending.map_or(0, |(v, _)| v);
            self.dmg_lcdc_write_conflict(value, false);
        }
        let apply_render_lcdc = stage == Some(0);
        if apply_render_lcdc {
            let value = self.render_lcdc_pending.take().map_or(0, |(v, _)| v);
            let old = self.eff.render_lcdc;
            if self.model.is_cgb() {
                // An LCDC.4 change glitches the tile-data read on the dot it
                // lands (see `Ppu::tile_data_read`), in either direction; with
                // the LCD off only a single-speed clear arms it.
                let falls = old & LCDC_TILE_DATA != 0 && value & LCDC_TILE_DATA == 0;
                let flips = (old ^ value) & LCDC_TILE_DATA != 0;
                if flips && (falls || self.ds || self.enabled) {
                    self.tile_sel_glitch = 1;
                }
                self.eff.render_lcdc = value;
            } else {
                self.dmg_lcdc_write_conflict(value, true);
            }
            // A mid-mode-3 LCDC.5 clear's RENDER re-anchor fires here, at the
            // deferred render frame, when the deferred bit5 view falls 1→0 (the
            // read-law half already fired in `regs.rs::commit_eff`). So the
            // drawn window ends at the render dot, not cc+0
            // (`m3_lcdc_win_en_change_multiple`).
            if old & LCDC_WIN_ENABLE != 0 && value & LCDC_WIN_ENABLE == 0 && self.render.active {
                self.window_abort_render();
            }
        }
        // A CGB LYC write takes effect when its stage counts out (see the
        // FF45 arm of `Ppu::write`); applied before this dot's events.
        if let Some((value, dots)) = &mut self.lyc_ev_m_staged {
            *dots -= 1;
            if *dots == 0 {
                self.lyc = *value;
                self.lyc_ev_m_staged = None;
            }
        }
        if !self.enabled {
            // The comparator is stopped on its last result and the STAT
            // line still sees it (`Ppu::derived_lcd_off`).
            // A staged FF41 engine view must not survive an LCD-off
            // gap and apply at a stale tick after re-enable.
            self.eng_stat = self.stat_en;
            self.eng_stat_pending = None;
            self.ack_squash_ppu = 0;
            self.ack_squash_ppu_mask = 0;
            return std::mem::take(&mut self.pending_if);
        }
        // The SameBoy `double_speed_alignment` shadow (see `sb_dsa8`).
        self.sb_dsa8 = (self.sb_dsa8 + 2) & 7;
        self.dot += 1;
        // A CGB WY write or LCDC.5 enable on its way lands before the line
        // wrap.
        self.wy_check_scheduled_tick();
        let len = self.line_len();
        if self.dot == len {
            self.dot = 0;
            self.glitch_line = false;
            // The window line counter advances at window *activation*
            // (see `win_line`), not at line end.
            self.render.win_active = false;
            self.line = if self.line == 153 { 0 } else { self.line + 1 };
            // Lives across the whole line: a mode-2 clear has to still be
            // visible to the mode-3 re-enable deadline, which `render_init`
            // (mode-3 start) would otherwise wipe.
            self.render.win_disabled_line = false;
            self.start_line();
        }
        self.step_dot();
        // Close this dot's LCDC.2 snapshot for the next dot's OAM scan step
        // (see `scan_obj_size`).
        self.scan_obj_size = self.eff.lcdc & LCDC_OBJ_SIZE != 0;
        // Maintain the decoupled interrupt-facing mode (`mode_for_interrupt`),
        // consulted by the STAT engine on the very next line. Runs after
        // step_dot so it sees this dot's `line_render_done` flip.
        self.update_mode_for_interrupt();
        // The SameBoy `GB_STAT_update` rising-edge engine (production STAT
        // dispatch), off the decoupled `mode_for_interrupt` + the LYC latch.
        self.stat_update_tick();
        // Age the dispatch-ack squash window.
        self.ack_squash_ppu = self.ack_squash_ppu.saturating_sub(1);
        self.ly0_pulse_age = self.ly0_pulse_age.saturating_sub(1);
        std::mem::take(&mut self.pending_if)
    }

    /// Advance one 8 MHz HALF-dot — the PPU's tick grain: two half-dots
    /// per whole dot (single speed = 2 half-dots per CPU-T; double speed = 1).
    /// The first half of a dot (`dhalf 0→1`) does no structural work and the
    /// second (`dhalf 1→0`) runs the whole-dot [`Self::tick`] body, so a run of
    /// aligned half-dots is byte-identical to the whole-dot advance; the seam is
    /// that a mode-3-exit / read boundary can sit on the odd half-dot. This is
    /// the emulation loop's only PPU tick path: the per-M-cycle machine advance
    /// (`interconnect::tick`), the mid-M-cycle write strobe (`interconnect::bus`)
    /// and the STOP dance (`interconnect::speed`) all drive it. (The post-boot
    /// LCD warmup in `interconnect::boot` is the one caller that advances whole
    /// dots through [`Self::tick`] directly, since it only needs to reach a
    /// known line/dot.) Returns the IF bits produced (0 on the non-completing
    /// half).
    pub(crate) fn tick_half(&mut self) -> u8 {
        if self.dhalf == 0 {
            self.dhalf = 1;
            // The odd half-dot's position; the even one is taken by `tick`.
            self.wy_check_scheduled_tick();
            // Advance the write STROBE on the non-completing half too, so a
            // staged mid-mode-3 register commit lands at its true half-dot, not
            // only at whole-dot boundaries (`stage_write` doubles `dots_left`
            // for the ×2 grid).
            self.strobe_tick();
            return 0;
        }
        self.dhalf = 0;
        self.tick()
    }

    /// SameBoy `wy_check` (`display.c:508`): latch the frame-sticky
    /// [`Self::wy_triggered`] when the window is enabled and WY equals the
    /// line. Both operands are architectural (SameBoy reads `io_registers`),
    /// so a write is visible to the very next compare.
    fn wy_check(&mut self) {
        if self.lcdc & LCDC_WIN_ENABLE == 0 || self.wy_check_in & WIN_EN_LAG != 0 {
            return;
        }
        if self.wy == self.line {
            if !self.wy_triggered {
                self.wy_trig_dot = self.dot;
            }
            self.wy_triggered = true;
        }
    }
}

/// Marks [`Ppu::wy_check_in`] as counting a CGB WY write's lag (the low bits
/// are half-dots left).
pub(in crate::ppu) const WY_LAG: u8 = 0x80;
/// The same for a CGB LCDC.5 enable the compare cannot see yet.
pub(in crate::ppu) const WIN_EN_LAG: u8 = 0x40;

impl Ppu {
    /// Dots slopgb's WX comparator match leads SameBoy's window activation.
    /// A WX <= 7 window matches during the prefill, and SameBoy's
    /// `position_in_line` only reaches that position after the SCX fine-scroll
    /// discard has been waited out, so its activation sits `SCX & 7` dots later
    /// than slopgb's fixed `pos_dot == WX + 6` match. Dual-traced on
    /// `gambatte/window/arg/late_wy_FFto2_ly2{,_scx2,_scx3,_scx5}`: SameBoy
    /// activates a WX=7 window at dot 97, 99, 100, 102 for SCX&7 = 0, 2, 3, 5
    /// where slopgb matches at 97 throughout. A WX >= 8 window matches on the
    /// output position `lx`, which has already absorbed the discard, so it
    /// leads by nothing (`..._wx0f`: both activate at 105).
    pub(in crate::ppu) fn win_activation_lead(&self) -> u16 {
        if self.eff.wx <= 7 {
            // The discard the fine-scroll comparator actually locked in, not
            // the read-time SCX: a mid-line SCX rewrite that missed the hunt
            // does not move the window's fetch
            // (`late_scx_late_wy_FFto4_ly4_wx00`). No WX < 7 column cut: the
            // CGB write lag alone separates
            // `late_scx_late_wy_FFto4_ly4_wx00_{1,2}` (effective on dots 86
            // and 90, either side of the compare on 90).
            u16::from(self.render.hunt_fine & 7)
        } else {
            0
        }
    }

    /// The window-Y latch as the window logic sees it: it arrives
    /// `WY_LATCH_LAG` dots after the compare that set it (`wy_trig_dot` is 0
    /// for a latch carried in from an earlier line).
    pub(super) fn wy_triggered_for_activation(&self) -> bool {
        self.wy_triggered && self.wy_trig_dot + line_clock::WY_LATCH_LAG <= self.dot
    }

    /// Count a CGB WY write or LCDC.5 enable still on its way
    /// ([`Self::wy_check_in`]) down one half-dot. It lands once the dot it
    /// takes effect on has run, so a compare on that dot still saw the old
    /// value.
    pub(super) fn wy_check_scheduled_tick(&mut self) {
        if self.wy_check_in == 0 {
            return;
        }
        let lag = self.wy_check_in & (WY_LAG | WIN_EN_LAG);
        let left = (self.wy_check_in & !lag).saturating_sub(1);
        if left == 0 {
            self.wy_check_in = 0;
            if lag == WY_LAG {
                self.wy = self.eff.wy;
            }
        } else {
            self.wy_check_in = lag | left;
        }
    }

    /// Whether the half-dot just advanced by [`Self::tick_half`] completed a
    /// whole dot (the whole-dot body ran). The caller folds the PPU's IF /
    /// accessibility edges only on a completing half.
    pub(crate) fn dot_completed(&self) -> bool {
        self.dhalf == 0
    }

    /// The read's EXACT half-dot position within the current line:
    /// `2*dot + dhalf` on the 8 MHz grid. The machine is advanced T-granularly
    /// to the read's sample instant (the `GB_display_sync` analogue), so at
    /// that instant this IS the read's true half-dot — a DS read landing on an
    /// odd CPU-T resolves mid-dot (`dhalf == 1`), which the whole-dot
    /// `self.dot` alone cannot represent (the "+3 not +4" DS ISR read offset).
    /// Every half-dot read-position law compares against this ONE value; the
    /// per-ISR sub-M-cycle carry is [`Self::isr_read_carry_hd`], kept separate
    /// so polled reads stay uncarried.
    pub(crate) fn read_pos_hd(&self) -> i32 {
        // The cc+0 read → deferred read-debt in 8 MHz half-dots. Single speed:
        // an M-cycle is 4 dots (8 hd), so the deferred read lands 4 dots (8 hd)
        // ahead of cc+0. Double speed: the CPU M-cycle is 2 dots (4 hd — the
        // CPU runs 2×), so the deferred DS read lands only 2 dots (4 hd) ahead;
        // the DS exit constants (`vis_exit_hd`'s `ds1`/DS arms) are calibrated
        // to that +2-dot position, so the DS read must advance the matching
        // +4 hd to resolve them on the same frame.
        const EAGER_READ_DEBT_HD_SS: i32 = 8;
        const EAGER_READ_DEBT_HD_DS: i32 = 4;
        let base = 2 * i32::from(self.dot) + i32::from(self.dhalf);
        // `Bus::read` samples FF41 at cc+0, one M-cycle (SS 4 dots / DS 2 dots)
        // before the deferred read the [`Ppu::vis_exit_hd`] exit constants are
        // calibrated against. Advance the read position by that debt (SS +8 hd /
        // DS +4 hd) so the exit constants resolve on the same frame — the
        // coupled render-length + read-exit laws then separate the window
        // `_1`/`_2` pairs at both speeds. The residual DS sub-dot (`sb_dsa8`
        // mid-dot / `read_carried` ISR carry) is not reconstructed on the
        // whole-dot clock, so a handful of DS pre-draw-abort / STOP-shift legs
        // stay parked.
        base + if self.ds {
            EAGER_READ_DEBT_HD_DS
        } else {
            EAGER_READ_DEBT_HD_SS
        }
    }

    /// The per-ISR deferred-read sub-M-cycle carry (8 MHz half-dots), applied
    /// ON TOP of [`Self::read_pos_hd`] by the laws that model a STAT-ISR
    /// handler's first FF41 read. Measured offsets: a carried (`read_carried`)
    /// mode-2 OAM-ISR read sits +4 hd late of the polled frame at single speed,
    /// a mode-0 HBlank-ISR read +2 hd; none in double speed. 0 for
    /// polled/uncarried reads.
    pub(super) fn isr_read_carry_hd(&self) -> i32 {
        if !self.read_carried || self.ds {
            0
        } else if self.stat_rise_oam {
            4
        } else if self.stat_rise_m0 {
            2
        } else {
            0
        }
    }

    /// The SameBoy `double_speed_alignment` shadow, mod 8 (see
    /// [`Self::sb_dsa8`]). Read by the STOP leave shift; the −4-per-pause
    /// correction is applied by [`Self::dsa_pause_correction`].
    pub(crate) fn sb_dsa(&self) -> u8 {
        self.sb_dsa8
    }

    /// Apply the per-STOP-pause alignment correction (−4 mod 8, the measured
    /// SameBoy-vs-slopgb pause delta).
    pub(crate) fn dsa_pause_correction(&mut self) {
        self.sb_dsa8 = (self.sb_dsa8 + 4) & 7;
    }

    /// Latch the post-switch exit-table anchor at a switching STOP (see
    /// [`Self::stop_anchor_midframe`]). Called at the STOP decision point; the
    /// FIRST LCD-on switching STOP since the last LCD enable pins the dance's
    /// calibration class.
    pub(crate) fn note_switch_stop(&mut self) {
        if self.enabled && !self.stop_anchor_set {
            self.stop_anchor_set = true;
            self.stop_anchor_midframe = self.line < 144;
        }
    }

    /// Record a DS→SS STOP leave (see [`Self::stop_leave_lcd_on`]); `k` = the
    /// applied leave advance in half-dots.
    pub(crate) fn note_switch_leave(&mut self, k: u8) {
        if self.enabled {
            self.stop_leave_lcd_on = true;
            self.stop_leave_k = k;
        }
    }

    fn step_dot(&mut self) {
        if self.dot == 4 {
            // The mode-0 IRQ source level (raised by the previous line's
            // `m0_flip_events`) drops when the mode-2 window becomes
            // visible.
            self.m0_src = false;
        }
        // The frame-sticky window-Y latch clears at the frame top
        // (`display.c:1686`, the VBlank exit) and is compared on its own
        // cadence (`line_clock::wy_compare_dot`).
        let compare = line_clock::wy_compare_dot(self.model.is_cgb(), self.line, self.dot);
        if compare {
            self.wy_check();
        }
        if self.line <= 143 {
            if self.glitch_line {
                if self.dot == GLITCH_MODE3_START {
                    self.render_init();
                } else if self.render.active {
                    self.render_step();
                }
            } else {
                match self.dot {
                    // Serial OAM scan: one entry latched + evaluated per
                    // 2 dots (see `scan_latch_dot` in render.rs); the last
                    // entry is consumed before mode 3 starts at dot 84.
                    d if d < 84 => self.oam_scan_step(),
                    84 => self.render_init(),
                    d => {
                        if self.render.active && d > 84 {
                            self.render_step();
                        }
                    }
                }
            }
            // Visible mode-0 flip + IRQ-source rise (after the dot's
            // render step so the projection sees this dot's state).
            self.m0_flip_events();
        }
        if self.model.is_cgb() && !self.ds && self.line == 152 && self.dot == 454 {
            // CGB-C single speed loads LY=153 two dots before line 153
            // starts: the readable window is dots -2..3 around the
            // boundary, which is how wilbertpol ly_new_frame-C's
            // frame-anchored reads (the boot grid sits 2 dots off the
            // M-cycle lattice, see Model::post_boot_state) catch 153 on
            // two consecutive M-cycles while age ly-dmgC-cgbBC's
            // enable-anchored ladder sees it exactly once.
            self.ly = 153;
        }
        if self.line == 153 {
            // Line 153 quirk: LY reads 0 from dot 4 (TCAGBD §8.9). In
            // CGB double speed the wrap comes 2 dots later — age
            // ly-dmgC-cgbBC's ds ladder reads 153 at three consecutive
            // 2-dot-spaced points; SameBoy display.c holds LY=153 for
            // the longer sleep when `cgb_double_speed`, and at either
            // speed on CPU CGB E and the AGB (`model > GB_MODEL_CGB_C`).
            let late = self.ds || matches!(self.model, Model::CgbE | Model::Agb);
            let wrap = if self.model.is_cgb() && late { 6 } else { 4 };
            if self.dot == wrap {
                self.ly = 0;
            }
        }
        // VBlank IF: `p (3, 4]`.
        if self.line == 144 && self.dot == line_clock::LINE_IRQ_DOT {
            // VBlank interrupt: 4 dots after LY becomes 144, together with the
            // visible mode 1 (TCAGBD; `vblank_stat_intr-GS`). A vblank-vector
            // ack 1-2 dots earlier (SS) merges this raise into the dispatch it
            // interrupted (`lycint_vblankirq_late_retrigger_2` want 0: ack
            // 144:2, raise 144:4 consumed; the `_ds_1` ack at 144:3 DELIVERS —
            // DS window 0).
            let w = if self.ack_squash_ppu_mask & IF_VBLANK != 0 && !self.ds {
                2
            } else {
                0
            };
            if w > 0 && self.ack_squash_ppu >= 3 - w {
                self.ack_squash_ppu = 0;
            } else {
                self.pending_if |= IF_VBLANK;
            }
        }
    }
}
