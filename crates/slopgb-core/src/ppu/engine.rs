// SPDX-License-Identifier: MIT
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
            oam_scan_cut: false,
            enabled: false,
            line: 0,
            dot: 0,
            dhalf: 0,
            lcd_half_dots: 0,
            glitch_line: false,
            frame_skip: false,
            pending_if: 0,
            m0_src: false,
            stat_engine: StatEngine::default(),
            lyc_ev_m_staged: None,
            line_render_done: true,
            irq_done: true,
            flip_dot: 0,
            render_finished: true,
            pal_open_dot: 0,
            ds: false,
            window: Window::default(),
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
                // the LCD off only a single-speed clear arms it (oracle only:
                // arming a set there too moves no row and no golden line; no
                // ROM writes LCDC.4 with the LCD off and reads tile data
                // through the next line).
                let falls = old & LCDC_TILE_DATA != 0 && value & LCDC_TILE_DATA == 0;
                let flips = (old ^ value) & LCDC_TILE_DATA != 0;
                if flips && (falls || self.ds || self.enabled) {
                    self.tile_sel_glitch = 1;
                }
                self.eff.render_lcdc = value;
            } else {
                self.dmg_lcdc_write_conflict(value, true);
            }
            self.window_render_lcdc_landed(old, value);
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
            self.set_stat_enables(self.stat_en);
            self.drop_staged_stat_write();
            return std::mem::take(&mut self.pending_if);
        }
        self.dot += 1;
        // A CGB WY write or LCDC.5 enable on its way lands before the line
        // wrap.
        self.window_half_dot();
        let len = self.line_len();
        if self.dot == len {
            self.dot = 0;
            self.glitch_line = false;
            self.window_line_wrap();
            self.line = if self.line == 153 { 0 } else { self.line + 1 };
            self.start_line();
        }
        self.step_dot();
        // Close this dot's LCDC.2 snapshot for the next dot's OAM scan step
        // (see `scan_obj_size`).
        self.scan_obj_size = self.eff.lcdc & LCDC_OBJ_SIZE != 0;
        // Runs after step_dot so it sees this dot's render events.
        self.stat_dot_events();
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
        if self.enabled {
            self.lcd_half_dots = (self.lcd_half_dots + 1) & 7;
        }
        if self.dhalf == 0 {
            self.dhalf = 1;
            // The odd half-dot's position; the even one is taken by `tick`.
            self.window_half_dot();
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
}

impl Ppu {
    /// Whether the half-dot just advanced by [`Self::tick_half`] completed a
    /// whole dot (the whole-dot body ran). The caller folds the PPU's IF /
    /// accessibility edges only on a completing half.
    pub(crate) fn dot_completed(&self) -> bool {
        self.dhalf == 0
    }

    fn step_dot(&mut self) {
        if self.dot == 4 {
            // The mode-0 source level (raised by the previous line's
            // `m0_flip_events`) drops here. Never dropping it fails 161
            // rows (age `halt-m0-interrupt` and `stat-int`, gambatte `halt`,
            // `irq_precedence`, `enable_display` among them). The dot is
            // oracle only: at 3 or 5 no row and no golden line moves. An
            // STAT = `08` write on each of dots 0-7 of a line after a mode-0
            // rise, with FF0F read back, would settle it.
            self.m0_src = false;
        }
        // The window-Y compare runs on its own cadence
        // (`line_clock::wy_compare_dot`).
        let compare = line_clock::wy_compare_dot(self.model.is_cgb(), self.line, self.dot);
        if compare {
            self.window_y_compare();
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
        // VBlank IF: `p (3, 4]`.
        if self.line == 144 && self.dot == line_clock::LINE_IRQ_DOT {
            // VBlank interrupt: 4 dots after LY becomes 144, together with the
            // visible mode 1 (TCAGBD; `vblank_stat_intr-GS`).
            self.pending_if |= IF_VBLANK;
        }
    }
}
