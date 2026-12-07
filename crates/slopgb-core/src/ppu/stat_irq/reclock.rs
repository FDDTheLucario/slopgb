// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The STAT IRQ engine (SameBoy `GB_STAT_update` port) — the
//! `stat_update_tick` rising-edge dispatch + vblank/OAM direct pokes, the
//! halt-commit masks and the decoupled `mode_for_interrupt` derivation. The
//! sole, production STAT IRQ path; a
//! second `impl Ppu` block split out of `stat_irq.rs` for the <1000-line cap.

use super::*;

impl Ppu {
    /// SameBoy `GB_STAT_update` (`display.c:523`), the production STAT
    /// interrupt dispatch. There is a single STAT
    /// interrupt *line* — the OR of the one mode source selected by
    /// `mode_for_interrupt` and the LYC source — and `IF |= STAT` fires only on
    /// its 0→1 rising edge (the classic STAT-blocking model: a second source
    /// joining an already-high line raises nothing). Driven by
    /// [`StatUpdate`](crate::stat_update); the LYC input is the
    /// [`Self::lyc_interrupt_line`] latch, re-evaluated from
    /// [`Self::derived_lyc_compare`] whenever that names a line and held
    /// while the comparator holds.
    ///
    /// The OAM-DMA mode-2 guard (`display.c:526`) clears only the *visible*
    /// STAT mode bits, not the IRQ line (which reads `mode_for_interrupt`), so
    /// it does not affect this rising edge; the visible-mode side is handled by
    /// the interconnect's OAM-DMA freeze. With the LCD off the tick returns
    /// before this runs, and the line keeps the stopped comparator's result
    /// ([`Self::derived_lcd_off`]).
    ///
    /// The per-source emission masks (`stat_halt_late` / `m0_rise`) for the
    /// halt-wake interaction have no `GB_STAT_update` equivalent and are set by
    /// [`Self::stat_update_halt_masks`] instead.
    pub(super) fn stat_update_tick(&mut self) {
        // Line 144's compare (`Ppu::line_144_compare`): step 1 of the dot's
        // order (`Ppu::mode_rise_follows_write`), so it runs after a write
        // that lands ahead of this dot's events and before one that takes
        // effect on this dot.
        let compare_144 = self.line == 144 && self.dot == line_clock::LINE_IRQ_DOT;
        let lands_ahead = matches!(self.eng_stat_pending, Some(EngStatPending { k: 1, .. }));
        if compare_144 && !lands_ahead {
            self.line_144_compare();
        }
        self.land_staged_stat_write();
        if compare_144 && lands_ahead {
            self.line_144_compare();
        }
        self.eng_mfi_prev = self.mode_for_interrupt;
        // Drain the one-shot mode-0 event flag the gambatte engine would have
        // consumed this dot, so it does not leak into a later tick.
        let _ = std::mem::take(&mut self.m0_rise_dot);
        // `lyc_interrupt_line` latch: the previous match holds through the
        // gap and the line's own compare starts at `p (3, 4]` (line 153:
        // LYC=153, then LYC=0). The only hold left is the one after the LY
        // change (`line_clock::lyc_compare_held`).
        if let Some(ly) = self.derived_lyc_compare()
            && !self.lyc_compare_waits()
        {
            self.lyc_interrupt_line = ly == self.lyc;
        }
        let mfi = self.mode_for_interrupt;
        // The engine reads `eng_stat`, the CGB staged FF41 write view.
        let rose = self
            .stat_update
            .update(mfi, self.eng_stat, self.lyc_interrupt_line);
        if rose && !self.line_144_oam_bridge(mfi) {
            // The dispatch-ack squash (see the `ack_squash_ppu` field doc): a
            // rise of the just-acked STAT bit inside the window merges into
            // the dispatch; past it, it survives and re-sets IF (the
            // retrigger `_1` legs). Mode-0 rises, mode-2 pulses (both speeds)
            // and every double-speed rise sit on the far side of the ack in
            // SameBoy's frame.
            let m0_rise = mfi == 0 && self.eng_stat & STAT_SRC_HBLANK != 0;
            let m2_rise = mfi == 2 && self.eng_stat & STAT_SRC_OAM != 0;
            let acked = self.ack_squash_ppu_mask & IF_STAT != 0 && !m0_rise && !m2_rise && !self.ds;
            if acked && self.ack_squash_ppu >= 1 {
                self.ack_squash_ppu = 0;
            } else {
                self.pending_if |= IF_STAT;
                // Tag the line-0 dot-4 OAM pulse for the
                // co-instant FF0F read-view mask (`ly0_pulse_age`).
                if self.line == 0 && self.dot == 4 && mfi == 2 {
                    // 2: survives this tick's own end-of-tick decrement so
                    // the post-advance deferred read on the same dot sees it
                    // (the dot==4 gate keeps later dots out regardless).
                    self.ly0_pulse_age = 2;
                }
                self.stat_update_halt_masks(mfi);
            }
        }
        self.stat_update_vblank_oam_pulses();
    }

    /// Land a staged CGB FF41 write (see the `eng_stat_pending` field doc):
    /// a rise fires, a fall is silent.
    fn land_staged_stat_write(&mut self) {
        let Some(EngStatPending { phase1, k }) = self.eng_stat_pending else {
            return;
        };
        let mfi_now = self.mode_for_interrupt;
        let k = k + 1;
        // Single speed: this tick (`k == 1`) is the dot the write takes effect
        // on. It lands here if the dot has a rise that comes after it in the
        // dot's order (`Ppu::mode_rise_follows_write`), else ahead of the next
        // dot's events, which is the same instant for everything ordered
        // before it. A double-speed write takes effect between two dots and
        // shares one with nothing.
        let early = k == 1 && !self.ds && self.mode_rise_follows_write();
        if k != 2 && !early {
            self.eng_stat_pending = Some(EngStatPending { phase1, k });
            return;
        }
        self.eng_stat_pending = None;
        // The write and the mode rise that follows it on this dot are one
        // step for the STAT line, so a source the write takes away has still
        // held it — line 144's OAM source into mode 1
        // (`Ppu::line_144_oam_bridge`; `m1/m1irq_m2disable_lycdisable_2`
        // [Cgb]: STAT `70` to `10` sampled at `p = 2` leaves no STAT flag).
        let held = early && self.line_144_oam_bridge(mfi_now);
        // A source the old enables still held up past its mode
        // (`Ppu::stat_source_tails`) kept the line high.
        let tail_was = self.stat_source_tails(self.eng_stat);
        self.eng_stat = phase1;
        // The write lands between the previous dot's events and this one's,
        // so it meets the previous dot's sources.
        let mfi_now = if early { mfi_now } else { self.eng_mfi_prev };
        let lvl = crate::stat_update::StatUpdate::level(mfi_now, phase1, self.lyc_interrupt_line)
            || self.m0_source_tail(phase1)
            || self.line_144_oam_tail(phase1);
        if lvl && !self.stat_update.line() && !held && !tail_was {
            self.pending_if |= IF_STAT;
            self.stat_update_halt_masks(mfi_now);
        }
        self.stat_update.force_level(lvl);
    }

    /// The vblank-entry OAM (mode-2) STAT pulse the
    /// rising-edge [`Self::stat_update_tick`] engine does not emit.
    ///
    /// In vblank [`Self::update_mode_for_interrupt`] mirrors [`Self::vis_mode`]
    /// (mode 0 across 144:0-3, mode 1 from 144:4), so `mode_for_interrupt` never
    /// selects the OAM (mode-2) source there and the `GB_STAT_update` line never
    /// rises for it. SameBoy raises the 144-entry pulse as a **direct `IF |= 2`
    /// poke** (`display.c:2160`), independent of `stat_interrupt_line`, NOT a
    /// line rise. This reproduces it with the same guard and commit masks the
    /// rising-edge engine applies elsewhere (`vblank_stat_intr-GS` DMG /
    /// `-C` CGB).
    ///
    /// The visible-line m2 pulses (lines 1-143 dot 0) are already covered by the
    /// rising-edge engine (a held source keeps the line high → no edge), so only
    /// the 144:0 slot `mode_for_interrupt` skips is added here. The DMG 145-153
    /// dot-12 pulses are deferred (see below).
    fn stat_update_vblank_oam_pulses(&mut self) {
        // 144-entry OAM pulse (`display.c:2160`), one M-cycle before the vblank
        // IF, on both families. The DMG commit is halt-late so
        // `vblank_stat_intr-GS` observes it together with the vblank IF, but a
        // running CPU dispatches it at the next boundary (gbmicrotest
        // `line_144_oam_int_b/d`); the CGB 144 entry is visible to the halt
        // sampler in its own cycle (`vblank_stat_intr-C`). A glitched
        // LCD-enable line runs no OAM scan, no pulse.
        if self.glitch_line || self.line != 144 || self.dot != 0 {
            return;
        }
        // The pulse is a rise of the one STAT line, so line 143's mode-0
        // source or its held LYC match blocks it.
        if self.eng_stat & STAT_SRC_OAM != 0 && !self.stat_update.line() {
            self.pending_if |= IF_STAT;
            if !self.model.is_cgb() {
                self.stat_halt_late = true;
            }
        }
        // The DMG per-line vblank OAM pulses at dot 12 (`display.c:2185`;
        // `intr_1_2_timing-GS`) are NOT emitted here. Adding them regresses
        // SameBoy-passing rows (gambatte ly0/lycint152_m2irq,
        // lycm2int/lyc0m2int_m2irq, window/late_enable_afterVblank): SameBoy
        // fires them too, but this frame's cc+4 read/halt placement mis-places
        // the read. The 144:0 entry pulse above has no such problem, so it banks
        // standalone.
    }

    /// The halt-sample commit masks for the [`Self::stat_update_tick`] rising
    /// edge — the `stat_halt_late` / `m0_rise` masks that hold the mode-2
    /// line-start pulse out of the halt-exit sampler for one M-cycle. `mfi` is
    /// the [`Ppu::mode_for_interrupt`] that drove this 0→1 rise, so it names the
    /// source.
    ///
    /// SameBoy samples the halt exit mid-cycle (`GB_cpu_run`, `sm83_cpu.c`;
    /// gbmicrotest `int_oam_*`) but the running CPU's dispatch only after
    /// flushing the instruction's last M-cycle, so the pulse is halt-late and
    /// never dispatch-late: delaying the non-halt dispatch too collapses the
    /// separated `m2int_m3stat_1` / `m0int` kernel pair, and with the halt mask
    /// alone mooneye `intr_2_mode0_timing` passes (DMG+CGB). The mode-0
    /// `m0_rise` mask carries the half-cycle halt law.
    fn stat_update_halt_masks(&mut self, mfi: u8) {
        // Record whether THIS STAT 0→1 edge — the
        // one setting the currently-pending STAT bit — is the mode-2 OAM
        // line-start rise. Sticky until the next STAT edge (a held STAT bit
        // raises no new edge, so the flag keeps naming the source of the pending
        // bit). The interconnect's ack (`ack_impl`) keys the per-ISR
        // read carry on it. Line 0's OAM pulse takes no carry
        // (its read frame already matches — same exemption as the halt mask).
        self.stat_rise_oam = mfi == 2 && self.eng_stat & STAT_SRC_OAM != 0 && self.line != 0;
        // The mode-0 HBlank ISR read is +2 dots early (half the mode-2 +4);
        // tagged so `ack_impl` carries it the matching +2.
        self.stat_rise_m0 = mfi == 0 && self.eng_stat & STAT_SRC_HBLANK != 0;
        // The rise's source is unambiguous from `mfi` alone: this runs only on a
        // 0→1 edge, so the line was LOW the previous dot — meaning neither source
        // held it high. If the mode source is enabled with `mfi` selecting it
        // (`mfi == 2 && OAM`, or `mfi == 0 && HBlank`), that source is high NOW
        // yet was low before, so the mode source IS what just rose — it cannot be
        // a "LYC-only" rise (a held-high mode source would have made the previous
        // dot high → not an edge). A pure-LYC rise lands where `mfi` is NONE/1/3
        // and takes no mask. `stat_lyc_onoff` exercises this.
        if mfi == 2 && self.eng_stat & STAT_SRC_OAM != 0 {
            // Mode-2 (OAM) line-start pulse. Lines 1-143 carry it across the
            // line-start window (the halt-exit sampler misses the rise for one
            // M-cycle); line 0's pulse (dot 4) takes no halt mask (SameBoy
            // "except on line 0").
            if self.line != 0 {
                self.stat_halt_late = true;
            }
        } else if mfi == 0 && self.eng_stat & STAT_SRC_HBLANK != 0 {
            // Mode-0 (HBlank) source rise carries the half-cycle halt law
            // (`if_late` via the interconnect's second-half check).
            self.m0_rise = true;
        }
    }

    /// Interrupt-facing mode ([`Ppu::mode_for_interrupt`]) for the current
    /// dot — the decoupled view the STAT engine will read. Exposed for the
    /// divergence test; not yet consulted in production.
    #[cfg(test)]
    pub(crate) fn mode_for_interrupt(&self) -> u8 {
        self.mode_for_interrupt
    }

    /// Test view of the [`StatUpdate`](crate::stat_update) interrupt-line
    /// level (the STAT engine's `stat_interrupt_line`).
    #[cfg(test)]
    pub(crate) fn stat_update_line(&self) -> bool {
        self.stat_update.line()
    }

    /// Recompute the interrupt-facing mode ([`Ppu::mode_for_interrupt`])
    /// for the current dot, applying the mode-2 lead / mode-0 lag anchor swing
    /// against the CPU-visible [`Self::vis_mode`]. Consumed every dot by the
    /// STAT engine ([`Self::stat_update_tick`]).
    pub(super) fn update_mode_for_interrupt(&mut self) {
        // `mfi_m0_prev` lags `line_render_done` by one dot: read the previous
        // dot's value for this dot's mode-0 decision, then latch this dot's.
        self.mfi_m0_prev = self.line <= 143 && self.line_render_done;
        // The mode-0 IRQ fires at `line_render_done` (our dot 254 = the
        // gambatte-calibrated `m0_rise_dot` frame the mode-0 halt grids pin:
        // gbmicrotest int_hblank_halt, mooneye hblank_ly_scx_timing), NOT the
        // +1-dot `mfi_m0_prev` lag (255). The lag models SameBoy's mode-0 IRQ 1 dot
        // after the visible flip (`display.c:2108` vs `:2091`), but over-applies
        // here — `line_render_done` is ALREADY the gambatte IRQ dot, so the lag put
        // the `StatUpdate` mode-0 STAT IF one dot late and broke
        // `hblank_ly_scx_timing` (kernel `m0int` and the canonical both hold at
        // 254). So `prev_done` reads `line_render_done` directly, no lag.
        let prev_done = self.line <= 143 && self.irq_done;
        self.mode_for_interrupt = if self.glitch_line {
            // The LCD-on line: no mode source
            // until mode 3 (no OAM interrupt:
            // `enable_display/enable_display_ly0_m2irq`; no mode-0 one
            // ahead of mode 3: `enable_display_ly0_m0irq_trigger`,
            // `ly0_m0irq_scx{0,1}{,_ds}_1`), then mode 0 from the rise
            // `m0_flip_events` places.
            if self.dot < line_clock::LCD_ON_MODE3_DOT {
                crate::stat_update::MODE_FOR_INTERRUPT_NONE
            } else if self.irq_done {
                0
            } else {
                3
            }
        } else if self.line >= 144 {
            // VBlank. The visible mode IS the IRQ mode here: `vis_mode` already
            // yields line 144's HBlank carryover (mode 0, dots 0-3) flipping to
            // the VBlank source (mode 1) at the vblank-entry step
            // (`display.c:2178`, ~dot 4), and mode 1 for every later vblank line
            // (145-153) — there is no mode-2 carryover into vblank
            // (`display.c:2138` skips `LINES-1`) and no `-1` gap. The per-line
            // DMG OAM vblank pulses + the line-144 OAM IF pokes are direct
            // `IF |= 2` writes (`display.c:2160`, `:2185`), handled in the STAT
            // engine, not `mode_for_interrupt` transitions. Mode 1 (and its
            // STAT source) starts at `p (3, 4]` of line 144.
            line_clock::line_start_mode(self.ly_late(), self.line, self.dot).unwrap_or(1)
        } else if self.dot < 84 {
            // Mode-2 region. SameBoy holds the OAM STAT source high across the
            // line-start window, then sets `mode_for_interrupt = -1` (NONE) for
            // the rest of the OAM search (`display.c:1781` → `:1799`) — so the
            // source level falls and a later LYC rise can re-fire (STAT
            // blocking), rather than staying high across all of mode 2. On lines
            // 1-143 the source is carried high across dots 0-3 (set at the prior
            // line's end `display.c:2138`, re-set at the line top `:1781`) — the
            // "OAM int 1 T-cycle before STAT" lead (`display.c:1778`) as a
            // sustained window, leading the visible mode→2 edge at dot 4. Line 0
            // has no prior-line carryover and no early lead ("except on line
            // 0"), but SameBoy's `GB_SLEEP 7,1` step (`display.c:1789`) still
            // sets `mode_for_interrupt = 2` unconditionally (`:1781`) at the
            // step the visible byte flips to 2 (`:1792`), so line 0 pulses *at*
            // dot 4 — matching `ModeTimeline::mode2_irq_offset(0) == 0`. (Whole-
            // dot caveat for the engine wiring: SameBoy drops the source back to -1
            // at the *same* cycle as the line-0 rise, so its NONE/re-fire window
            // opens a dot earlier than this pulse — revisit if a line-0 dot-4
            // LYC=0 re-fire ever needs it.)
            // Line 0's OAM rise: `p (3, 4]`.
            let line0_dot = line_clock::LINE_IRQ_DOT;
            if self.line == 0 {
                // Line 0: no prior-line OAM carryover (line 153 runs no
                // `display.c:2138` set) and no early lead (`display.c:1778`
                // "except on line 0"). Its OWN OAM pulse fires AT the visible
                // mode→2 edge (dot 4, the unconditional `:1792`/`:1781` set),
                // then falls to NONE.
                //
                // The line-0 VBlank carry.
                // Dots 0-3 carry the **VBlank (mode-1) source**, not `vis_mode`.
                // SameBoy never re-sets `mode_for_interrupt` between the line-144
                // entry (`display.c:2215`, `= 1`) and line 0's `GB_SLEEP 7,1` OAM
                // step (`:1828`, `= 2`): it holds 1 across all of vblank AND line
                // 0's first dots. So when VBlank is enabled the STAT line stays
                // continuously HIGH from line 144 through the line-0 OAM rise —
                // the dot-4 OAM pulse joins an already-high line and raises NO
                // fresh 0→1 edge (`m1/m2m1irq_ifw_2`: SameBoy fires ly1-143, NOT
                // ly0; slopgb's `vis_mode`=0 here dropped the line at dot 0 and
                // re-raised it at dot 4 → spurious ly0 OAM IRQ → `got=3` for
                // `want=1`). With VBlank disabled the carried mode-1 source
                // contributes nothing, so the line is low into dot 4 and the OAM
                // pulse fires its real edge (matching SameBoy's vblank-off rows).
                // `vis_mode` differs only for DMG (CGB line-0 dots 0-3 already
                // read mode 1); the IRQ side is decoupled from the FF41 read, so
                // the visible DMG line-0 mode-0 window is untouched.
                // The source stays up to the dot lines 1-143 drop theirs on
                // (`m2enable/late_enable_ly0_{1,2}`: an enable sampled on dot 0
                // still fires, one on dot 4 does not).
                let held = self.dot > line0_dot && self.dot < 4;
                if self.dot == line0_dot || held {
                    2
                } else if self.dot < line0_dot {
                    1
                } else {
                    crate::stat_update::MODE_FOR_INTERRUPT_NONE
                }
            } else if self.dot < 4 {
                // Lines 1-143: the OAM (mode-2) IRQ source is carried high
                // across the whole line-start window (dots 0-3). SameBoy sets
                // `mode_for_interrupt = 2` at the prior line's end
                // (`display.c:2138`, skipped only for `LINES-1`) and re-sets it
                // at the line top (`display.c:1781`), so the source leads the
                // visible mode→2 edge (dot 4) by the entire window — the "OAM
                // int 1 T-cycle before STAT" glitch (`display.c:1778`) seen as a
                // sustained carryover, not only the dot-3 lead.
                2
            } else {
                crate::stat_update::MODE_FOR_INTERRUPT_NONE // OAM-search body: no source
            }
        } else if !prev_done {
            // Mode 3 holds for the IRQ side one dot past the visible 3→0 flip
            // (`display.c:2091` visible vs `:2108` IRQ — the mode-0 lag).
            3
        } else {
            0
        };
    }
}
