// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Mode-3 write strobe staging (stage_write / commit_eff / strobe_tick),
//! split from regs.rs (register read/write dispatch) to stay under the
//! 1000-line cap. Second `impl Ppu` block via `use super::*`; behaviour-
//! identical. See docs/ARCHITECTURE.md §Mode-3 write strobe.

use super::*;

impl Ppu {
    /// The stage offset of a write to a rendering register, in dots: the
    /// first term of the half-dots [`Self::stage_write`] counts before the
    /// pipeline view takes the write. `Bus::write` calls it with its
    /// `double_speed` (equal to the PPU's at every staged write of the gbtr
    /// census) and the render tests call it too, so both stage alike.
    ///
    /// Only the sum with `stage_write`'s debt is observable, and each sum
    /// cites its rows there. The two terms are how this file is built, not
    /// two hardware delays: for the CGB palettes, SCY and SCX and for the
    /// DMG palettes the debt subtracts this value again.
    pub(crate) fn stage_write_dots(&self, addr: u16, double_speed: bool) -> u8 {
        if addr == 0xFF42 && !double_speed && !self.glitch_active() {
            // SCY on a DMG. With the 8 half-dots `stage_write` adds, the
            // fetcher takes the write 12 half-dots after the stage: gambatte
            // `scy/scy_during_m3_{1..6}`, `scy/scx3/*` and mealybug
            // `m3_scy_change` [Dmg] fail one dot sooner (24 rows) and one dot
            // later (6 rows). A CGB's total does not depend on this value
            // (`Ppu::cgb_pipeline_write_debt` subtracts it again).
            2
        } else if matches!(addr, 0xFF42 | 0xFF43 | 0xFF47..=0xFF49) && !self.glitch_active() {
            // SCX and the palettes, and SCY in double speed. On a DMG SCX
            // reaches the fetcher 6 half-dots after the stage where a write
            // can change the line's length (the debt 0 arm of `stage_write`)
            // and 12 where it cannot. A CGB's total does not depend on this
            // value (`Ppu::cgb_pipeline_write_debt` subtracts it again), nor
            // does a DMG palette's (`line_clock::dmg_palette_blend_lag`).
            3
        } else if addr == 0xFF4B && !self.glitch_active() {
            // WX: `stage_write` adds one dot and the debt.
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
        // WX: one more dot, part of the totals cited at its debts below.
        let dots = if addr == 0xFF4B { dots + 1 } else { dots };
        // The write strobe advances per half-dot ([`Ppu::tick_half`]), so the
        // staged commit debt is measured in 8-MHz half-dots — double the
        // whole-dot offset. A run of aligned half-dots then still commits at the
        // same whole dot as the whole-dot strobe.
        let dots = {
            // The debt: half-dots added to the stage offset. Each total
            // below is the distance from the stage to the pipeline view,
            // with the rows that fail one dot sooner and one dot later
            // (docs/rederivation/final-debias.md, mutation census).
            let debt = if addr == 0xFF40 && self.model.is_cgb() && self.enabled {
                // A CGB LCDC write reaches every consumer
                // from the architectural write at the M-cycle's end
                // (`Ppu::write`); the stage only marks it as on the bus, its
                // count the half-dots to that end.
                let mcycle = if self.ds { 4 } else { 8 };
                mcycle - i32::from(dots) * 2
            } else if !self.model.is_cgb() {
                // DMG. LCDC and WY carry no debt (4 half-dots in all); SCX
                // carries none where a write can still change the line's
                // length (6 in all).
                match addr {
                    // The palettes read `old | new` on one dot
                    // (`strobe_tick`), the same distance from every write
                    // M-cycle whatever stage `dots` it was given.
                    0xFF47..=0xFF49 => {
                        (i32::from(line_clock::dmg_palette_blend_lag()) - i32::from(dots)) * 2
                    }
                    // SCY: 12 half-dots in all (`stage_write_dots` cites the
                    // rows on both sides).
                    0xFF42 => {
                        if self.ds {
                            4
                        } else {
                            8
                        }
                    }
                    // WX: 14 half-dots in all. One dot sooner fails gambatte
                    // `window/late_wx_scx2_2` [dmg08] and mealybug
                    // `m3_wx_{5,6}_change` [Dmg]; one dot later,
                    // `window/late_wx_scx3_2` [dmg08] and `m3_wx_6_change`.
                    0xFF4B if !self.ds => 12,
                    // SCX after this line's fine scroll locked: the discard is
                    // fixed, so the write moves tiles and not the line's
                    // length, and reaches the fetcher 12 half-dots after the
                    // stage. One dot sooner fails 54 rows (age `m3-bg-scx`
                    // [Dmg], gambatte `scx_during_m3/scx_m3_extend_1` [dmg08],
                    // mealybug `m3_scx_high_5_bits` [Dmg] among them), one
                    // dot later 12 (the gambatte `scx_during_m3` pictures and
                    // `m3_scx_high_5_bits`). The lock-dot guard rejects the
                    // line-start write (dot 80), whose lock is stale from
                    // the previous line.
                    0xFF43
                        if !self.ds
                            && self.fine_scroll_locked()
                            && self.dot > self.fine_scroll_lock_dot() =>
                    {
                        6
                    }
                    // SCX before the lock on a plain line (not the LCD-on
                    // line, no window armed): the same total, landing after
                    // the lock. Without this arm 28 rows fail: gambatte
                    // `m2int_m3stat/scx/late_scx4_2` and
                    // `scx_during_m3/scx_m3_extend_1` [dmg08], mealybug
                    // `m3_scx_low_3_bits` [Dmg]. On the excluded lines the
                    // write changes the length (`ly0_late_scx7_*`,
                    // `window/late_scx_late_disable_*`).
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
                // does not. A dot sooner fails `late_wx_ds_2`; a dot later,
                // `window/late_wx_scx5_ds_1` [cgb04c].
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
                // CGB single speed, the rest.
                match addr {
                    // WX: 14 half-dots in all. One dot sooner fails gambatte
                    // `window/late_wx_scx3_2` [cgb04c]; one dot later,
                    // `window/late_wx_1`, `late_wx_ff_07_1`, `late_wx_ff_0f_1`,
                    // `late_wx_wx03_1` and `late_wx_wx0f_1` [cgb04c].
                    0xFF4B => 12,
                    // The LCD-on line: SCX reaches the
                    // fine-scroll compare one dot after a DMG write does.
                    // `enable_display/ly0_late_scx7_m3stat_scx{0,1,3}_*`
                    // write SCX=7 80 / 84 / 88 dots after the enable: from
                    // SCX 0 the line is extended by the write at 84 on
                    // `dmg08` and only by the one at 80 on `cgb04c`; from
                    // SCX 1 and 3 by the write at 84 and not at 88 on both.
                    // With the compare one dot per SCX step that is one dot
                    // between the models. A dot sooner fails
                    // `ly0_late_scx7_m3stat_scx0_2` [cgb04c]; a dot later,
                    // `ly0_late_scx7_m3stat_scx1_1` [cgb04c].
                    0xFF43 if self.glitch_line => 2,
                    // WY, SCY on the LCD-on line and LCDC with the LCD off:
                    // 12 half-dots in all. Oracle only: a dot either way
                    // moves no row and no golden line. A WY write one
                    // M-cycle either side of the line's first window-Y
                    // compare, with the window's first line photographed or
                    // FF41 read, would settle WY's.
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
