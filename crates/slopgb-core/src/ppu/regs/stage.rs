// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Mode-3 write strobe staging (stage_write / commit_eff / strobe_tick),
//! split from regs.rs (register read/write dispatch) to stay under the
//! 1000-line cap. Second `impl Ppu` block via `use super::*`; behaviour-
//! identical. See docs/ARCHITECTURE.md §Mode-3 write strobe.

use super::*;

impl Ppu {
    /// The per-register mid-mode-3 write-commit stage offset (in dots) — a pure
    /// function of `addr` / `scan_pos` / speed. `Bus::write` calls this with its
    /// live `double_speed`; the render-test harness calls it too, so both stage
    /// at the same offset (no duplicated timing constants).
    pub(crate) fn stage_write_dots(&self, addr: u16, double_speed: bool) -> u8 {
        if let (0xFF43, true, true) = (addr, !self.glitch_active(), double_speed) {
            // SCX in DOUBLE SPEED defers +2 (dots=2), not single speed's +4:
            // the DS M-cycle is 2 PPU dots (vs 4), so the write-commit-to-fetch-
            // grid offset halves. dots=2 fixes the 5 `scx_during_m3_ds`
            // fine-scroll pixel legs and holds `late_scx4`'s DS rows (the
            // fine-scroll comparator straddle). SCY/palette keep dots=3 in DS
            // (no DS pixel legs).
            //
            // Line 0's handler starts 2 dots after the other lines' (the OAM
            // rise at `p (2, 3]` against `(0, 1]`), so line 0 defers like the
            // rest: in the `scx_during_m3/scx_0060c0/scx_during_m3_ds_{1..8}`
            // captures line 0's row of each ROM matches the other rows of the
            // ROM whose write is two dots later. With the LCD off (line 0)
            // the write defers nothing.
            if self.line == 0 && !self.enabled {
                0
            } else {
                2
            }
        } else if addr == 0xFF42 && !double_speed && !self.glitch_active() {
            // SCY (FF42) is anchored to the EVEN dot grid
            // (round_up_even(LE)+2: +2 from an EVEN leading edge, +3
            // from an ODD one). On a sprite-stalled line a tile's Lo/Hi data
            // read straddles the deferred SCY-commit dot, re-sampling the NEW
            // scroll while the latched tile NUMBER keeps the old (the mealybug
            // m3_scy_change mixed-fetch behaviour). objectless
            // scy_during_m3_{1,4,5,6} land ODD (want +3); the sprite leg EVEN
            // (want +2). SS only (DS keeps defer=3, the `else` below); CGB
            // single speed overrides it off the LCD-enable line (`stage_write`).
            2 + (self.scan_pos().1 & 1) as u8
        } else if matches!(addr, 0xFF42 | 0xFF43 | 0xFF47..=0xFF49) && !self.glitch_active() {
            // SCX takes the full +4 render-frame deferral so the straddle
            // pairs separate (late_scx4 SS+DS + scx_m3_extend). WX/WY keep the
            // production frame; each register carries its own commit offset.
            3
        } else if addr == 0xFF4B && !self.glitch_active() {
            // WX (FF4B) render-VIEW defer: `eff.wx` survives the arch write and
            // strobe-commits at the production frame — leading+2 at BOTH
            // speeds. stage_write adds the FF4B +1 (WX one dot later than the
            // palette class) → final 2 == leading+2.
            0
        } else if double_speed {
            1
        } else {
            2
        }
    }

    /// the write M-cycle and commits via [`Self::write`] afterwards, so
    /// the pixel pipeline sees the new value land mid-cycle exactly as the
    /// bus drives it on hardware (gbctr "Memory access timing"), while
    /// everything the tick-then-access contract calibrates (STAT, IRQ,
    /// access blocking, LCDC.7 enable/disable) keeps the architectural
    /// commit point. `dots` is 2 at normal speed, 1 in double speed (the
    /// second half of the M-cycle either way).
    ///
    /// Non-rendering addresses are ignored; rendering registers are FF40
    /// (pipeline bits only — bit 7 acts at the commit), FF42/FF43 and
    /// FF47-FF4B.
    pub(crate) fn stage_write(&mut self, addr: u16, value: u8, dots: u8) {
        if !matches!(addr, 0xFF40 | 0xFF42 | 0xFF43 | 0xFF47..=0xFF4B) {
            return;
        }
        // WX reaches the pixel pipeline one dot later than the palette
        // class — at the architectural tick's strobe point rather than
        // mid-cycle (mealybug m3_wx_4/5/6_change).
        let dots = if addr == 0xFF4B { dots + 1 } else { dots };
        // The write strobe advances per half-dot ([`Ppu::tick_half`]), so the
        // staged commit debt is measured in 8-MHz half-dots — double the
        // whole-dot offset. A run of aligned half-dots then still commits at the
        // same whole dot as the whole-dot strobe.
        let dots = {
            // The write commit must land in the SAME cc+4 frame the FF41/
            // accessibility reads observe the mode-3 length in (they sample after
            // the M-cycle's ticks: +8hd SS / +4hd DS from its start): the render
            // latches (`scx_write_dot`/…) are recorded at the render
            // dot (cc+0), but the reads sample the length that much later, so add
            // the same debt to separate the render-length pairs. The DMG window/palette render lengths (the fetch
            // phase + the palette pop-grid) are calibrated one fetch-step ahead
            // of CGB, so DMG carries a separate per-register debt below — a uniform
            // +8hd over-shifts 5 rows (`late_enable_afterVblank`/
            // `late_disable`/`late_scx_late_disable`).
            let debt = if addr == 0xFF40 && self.model.is_cgb() && self.enabled {
                // A CGB LCDC write reaches every consumer
                // from the architectural write at the M-cycle's end
                // (`Ppu::write`); the stage only marks it as on the bus, its
                // count the half-dots to that end.
                let mcycle = if self.ds { 4 } else { 8 };
                mcycle - i32::from(dots) * 2
            } else if !self.model.is_cgb() {
                // DMG: give the mid-mode-3 render registers the render-frame debt
                // so their commit lands at the render position instead of ~4 dots
                // (8hd SS) early. The debt shifts only the pixel-view `eff` commit.
                // FF40 (LCDC) stays at ZERO debt: it drives the window bit5
                // abort/reenable at the control commit, and a debt there breaks the
                // `late_enable_afterVblank` gambatte set. SCX (FF43) also stays
                // zero-debt — its render IS the length (below).
                match addr {
                    // The palettes read `old | new` on one dot
                    // (`strobe_tick`), the same distance from every write
                    // M-cycle whatever stage `dots` it was given.
                    0xFF47..=0xFF49 => {
                        (i32::from(line_clock::dmg_palette_blend_lag()) - i32::from(dots)) * 2
                    }
                    // SCY: the full cc+0→cc+4 frame debt. Its stage is
                    // dots ≈ 2 (`2 + parity`), so 8hd SS lands it at the render
                    // frame's ~12hd absolute.
                    0xFF42 => {
                        if self.ds {
                            4
                        } else {
                            8
                        }
                    }
                    // WX SS: the render stage is the smallest (dots=0, +1 in
                    // `stage_write` for the FF4B palette-class offset), so it needs
                    // the largest frame debt (12hd) to reach the ~14hd absolute
                    // render-commit the window start reads WX at (pins
                    // m3_wx_4/5/6_change + _sprites; `ppu/render/window.rs`).
                    0xFF4B if !self.ds => 12,
                    // SCX (FF43) after this line's fine scroll locked: the
                    // discard is fixed, so the change is a pure coarse/pixel
                    // tile shift with no mode-3-length effect and takes the
                    // render-frame debt (m3_scx_high_5_bits). The lock-dot
                    // guard rejects the line-start write (dot 80), whose lock
                    // is stale from the previous line.
                    0xFF43
                        if !self.ds
                            && self.fine_scroll_locked()
                            && self.dot > self.fine_scroll_lock_dot() =>
                    {
                        6
                    }
                    // SCX (FF43) before the lock on a plain BG line (not the
                    // LCD-enable line, no window): not length-coupled, so it
                    // takes the same debt and lands after the lock
                    // (`m3_scx_low_3_bits`). The excluded lines are
                    // length-coupled (`ly0_late_scx7`, `late_scx_late_disable`).
                    0xFF43
                        if !self.ds
                            && !self.fine_scroll_locked()
                            && !self.glitch_line
                            && !self.window_y_latched() =>
                    {
                        6
                    }
                    _ => 0,
                }
            } else if self.ds {
                // CGB double speed. LCD on: WX reaches the window comparator a
                // dot later, as far past the write M-cycle as in single speed.
                // gambatte `window/late_wx_ds_{1,2}` [cgb04c] (and the
                // `window/on_screen/late_wx_ds_{1,2}` images): a WX 7 -> FF
                // rewrite sampled at `p = 93` stops the window, one at 95
                // does not.
                if addr == 0xFF4B && self.enabled {
                    8
                } else {
                    self.cgb_pipeline_write_debt(addr, dots)
                }
            } else if matches!(addr, 0xFF47..=0xFF49)
                || (!self.glitch_line && matches!(addr, 0xFF42 | 0xFF43))
            {
                // CGB single speed: the pipeline view takes the palettes, SCY
                // and SCX on its own schedule. The LCD-enable line keeps its
                // own scroll commit (see `Ppu::glitch_active`).
                self.cgb_pipeline_write_debt(addr, dots)
            } else {
                // CGB single speed, the rest. WX (FF4B): its render stage is the
                // smallest, so it needs the largest debt to reach the window
                // start (m3_window_timing, m3_wx_4_change_sprites).
                match addr {
                    0xFF4B => 12,
                    // The LCD-on line: SCX reaches the
                    // fine-scroll compare one dot after a DMG write does.
                    // `enable_display/ly0_late_scx7_m3stat_scx{0,1,3}_*`
                    // write SCX=7 80 / 84 / 88 dots after the enable: from
                    // SCX 0 the line is extended by the write at 84 on
                    // `dmg08` and only by the one at 80 on `cgb04c`; from
                    // SCX 1 and 3 by the write at 84 and not at 88 on both.
                    // With the compare one dot per SCX step that is one dot
                    // between the models.
                    0xFF43 if self.glitch_line => 2,
                    _ => 8,
                }
            };
            (i32::from(dots) * 2 + debt).clamp(0, 255) as u8
        };
        // One bus op per M-cycle: a previous stage has always expired or
        // been architecturally committed by now; flush defensively if not.
        if let Some(s) = self.staged.take() {
            self.commit_eff(s.addr, s.value);
        }
        self.staged = Some(StagedWrite {
            addr,
            value,
            dots_left: dots,
        });
    }

    /// Fold an expired staged write into the pipeline-view registers.
    pub(super) fn commit_eff(&mut self, addr: u16, value: u8) {
        match addr {
            0xFF40 => {
                let old = self.eff.lcdc;
                self.eff.lcdc = value;
                // The pixel pipeline takes the write on one dot
                // (`line_clock::lcdc_pipe_lag`) and each consumer reads it at
                // its own step: the fetcher's selects, the object size, the
                // mixer's enables. The window enable test keeps `eff.lcdc`,
                // set above. Outside mode 3 and on
                // the LCD-on line the view moves in lockstep.
                if self.render.active && !self.glitch_line {
                    let lag = line_clock::lcdc_pipe_lag(self.model.is_cgb(), self.ds);
                    self.render_lcdc_pending = Some((value, lag));
                } else {
                    self.eff.render_lcdc = value;
                    self.render_lcdc_pending = None;
                }
                self.window_lcdc_commit(old, value);
            }
            0xFF42 => self.eff.scy = value,
            0xFF43 => {
                // Flag a mid-mode-3 SCX rewrite (`late_scx_*`); see
                // `Render::scx_write_dot`.
                if self.render.active && (self.eff.scx & 7) != (value & 7) {
                    self.render.scx_write_dot = self.dot;
                }
                self.eff.scx = value;
            }
            0xFF47 => self.eff.bgp = value,
            0xFF48 => self.eff.obp0 = value,
            0xFF49 => self.eff.obp1 = value,
            0xFF4A => self.eff.wy = value,
            0xFF4B => self.eff.wx = value,
            _ => {}
        }
    }

    /// Advance the in-flight write strobe by one step, a half-dot
    /// ([`Self::tick_half`] and [`Self::tick`] each take one). The dot on
    /// which `dots_left` hits 0 is the transition dot: on the DMG family a
    /// palette register reads `old | new` for that one dot
    /// (`line_clock::dmg_palette_blend_lag`); the CGB family switches
    /// clean (age `m3-bg-bgp`, verified on CPU CGB B, C and E in non-CGB mode,
    /// fails with the blend on Cgb and CgbE), and from the next dot on
    /// the new value drives the pipeline view.
    pub(super) fn strobe_tick(&mut self) {
        let Some(s) = &mut self.staged else { return };
        if s.dots_left > 0 {
            s.dots_left -= 1;
            if s.dots_left == 0 && !self.model.is_cgb() {
                match s.addr {
                    0xFF47 => self.eff.bgp |= s.value,
                    0xFF48 => self.eff.obp0 |= s.value,
                    0xFF49 => self.eff.obp1 |= s.value,
                    _ => {}
                }
            }
        } else {
            let (addr, value) = (s.addr, s.value);
            self.staged = None;
            let render_pending = self.render_lcdc_pending;
            self.commit_eff(addr, value);
            if addr == 0xFF40 && !self.model.is_cgb() {
                // The DMG render view is timed off the architectural commit:
                // `Ppu::write`'s `commit_eff` re-arms it at the M-cycle end and
                // `Ppu::dmg_lcdc_write_conflict` applies it, so the strobe must
                // not start that countdown early. sprites/late_disable_{1,2},
                // sprite_late_disable_spx{18,19}_{1,2} and
                // sprite_late_late_disable_spx{18,19}_{1,2} (dmg08) clear
                // OBJ_EN in mode 3 around an 8x16 object's fetch: `_1` ends
                // mode 3 before the STAT read (out0); `_2`, written one
                // M-cycle later, does not (out3).
                self.render_lcdc_pending = render_pending;
            }
        }
    }
}
