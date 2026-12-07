// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The STAT IRQ engine (SameBoy `GB_STAT_update` port) — the
//! `stat_update_tick` rising-edge dispatch + vblank/OAM direct pokes and the decoupled `mode_for_interrupt` derivation. The
//! sole, production STAT IRQ path; a
//! second `impl Ppu` block split out of `stat_irq.rs` for the <1000-line cap.

use super::*;

impl Ppu {
    /// The production STAT interrupt dispatch. There is a single STAT
    /// interrupt *line* — the OR of the one mode source selected by
    /// `mode_for_interrupt` and the LYC source — and `IF |= STAT` fires only on
    /// its 0→1 rising edge (the classic STAT-blocking model: a second source
    /// joining an already-high line raises nothing). Driven by
    /// [`StatUpdate`](crate::stat_update); the LYC input is the
    /// [`Self::lyc_interrupt_line`] latch, re-evaluated from
    /// [`Self::derived_lyc_compare`] whenever that names a line and held
    /// while the comparator holds.
    ///
    /// The OAM-DMA mode-2 guard clears only the *visible*
    /// STAT mode bits, not the IRQ line (which reads `mode_for_interrupt`), so
    /// it does not affect this rising edge; the visible-mode side is handled by
    /// the interconnect's OAM-DMA freeze. With the LCD off the tick returns
    /// before this runs, and the line keeps the stopped comparator's result
    /// ([`Self::derived_lcd_off`]).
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
            self.pending_if |= IF_STAT;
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
        }
        self.stat_update.force_level(lvl);
    }

    /// The vblank-entry OAM (mode-2) STAT pulse the
    /// rising-edge [`Self::stat_update_tick`] engine does not emit.
    ///
    /// In vblank [`Self::update_mode_for_interrupt`] mirrors the visible mode
    /// (mode 0 across 144:0-3, mode 1 from 144:4), so `mode_for_interrupt` never
    /// selects the OAM (mode-2) source there and the STAT line never
    /// rises for it. Hardware raises the 144-entry pulse as a **direct `IF |= 2`
    /// poke**, independent of the STAT line, NOT a line rise. This reproduces it with the same guard and commit masks the
    /// rising-edge engine applies elsewhere (`vblank_stat_intr-GS` DMG /
    /// `-C` CGB).
    ///
    /// The visible-line m2 pulses (lines 1-143 dot 0) are already covered by the
    /// rising-edge engine (a held source keeps the line high → no edge), so only
    /// the 144:0 slot `mode_for_interrupt` skips is added here. The DMG 145-153
    /// dot-12 pulses are deferred (see below).
    fn stat_update_vblank_oam_pulses(&mut self) {
        // 144-entry OAM pulse (`display.c:2160`), one M-cycle before the vblank
        // IF, on both families (`vblank_stat_intr-GS`/`-C`, gbmicrotest
        // `line_144_oam_int_b/d`). A glitched LCD-enable line runs no OAM
        // scan, no pulse.
        if self.glitch_line || self.line != 144 || self.dot != 0 {
            return;
        }
        // The pulse is a rise of the one STAT line, so line 143's mode-0
        // source or its held LYC match blocks it.
        if self.eng_stat & STAT_SRC_OAM != 0 && !self.stat_update.line() {
            self.pending_if |= IF_STAT;
        }
        // The DMG per-line vblank OAM pulses at dot 12 (`intr_1_2_timing-GS`)
        // are NOT emitted here. Adding them regresses passing rows (gambatte
        // ly0/lycint152_m2irq, lycm2int/lyc0m2int_m2irq,
        // window/late_enable_afterVblank): the pulses exist on hardware, but
        // this frame's cc+4 read/halt placement mis-places the read. The 144:0 entry pulse above has no such problem, so it banks
        // standalone.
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
    /// against the visible mode. Consumed every dot by the
    /// STAT engine ([`Self::stat_update_tick`]).
    pub(super) fn update_mode_for_interrupt(&mut self) {
        // The mode-0 IRQ fires at `irq_done` (dot 254, the dot the mode-0 halt
        // grids pin: gbmicrotest int_hblank_halt, mooneye hblank_ly_scx_timing);
        // a one-dot lag would put the mode-0 STAT IF a dot late and break
        // `hblank_ly_scx_timing`.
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
            // VBlank. The visible mode IS the IRQ mode here:
            // `line_clock::line_start_mode` yields line 144's HBlank carryover
            // (mode 0) flipping to the VBlank source (mode 1) at `p (3, 4]`
            // (`LINE_IRQ_DOT`), and mode 1 for every later vblank line
            // (145-153) — there is no mode-2 carryover into vblank
            // and no `-1` gap. The per-line
            // DMG OAM vblank pulses + the line-144 OAM IF pokes are direct
            // `IF |= 2` writes, handled in the STAT
            // engine, not `mode_for_interrupt` transitions.
            line_clock::line_start_mode(self.ly_late(), self.line, self.dot).unwrap_or(1)
        } else if self.dot < 84 {
            // Mode-2 region, in dots (`dot = p - 2`; the line-start table of
            // `docs/hardware-state/line-start-timeline.md`). The OAM source is
            // high on dots 0-3 and NONE for the rest of the OAM scan, so a later
            // LYC rise can still fire (STAT blocking): the IRQ mode drops
            // to -1 after the line-start step.
            let line0_dot = line_clock::LINE_IRQ_DOT;
            if self.line == 0 {
                // Line 0 has no carry from line 153: its OAM source rises at
                // `p (3, 4]` (`LINE_IRQ_DOT`), a dot after STAT reads mode 2,
                // and holds to dot 3 like lines 1-143.
                //
                // Before that it carries the VBlank (mode-1) source, held
                // from the line-144 entry to line 0's OAM step, so with
                // VBlank enabled the STAT line stays high from line 144 through
                // the OAM rise and no fresh edge fires (`m1/m2m1irq_ifw_2`:
                // OAM IRQs on ly1-143, not ly0). With VBlank disabled the carried
                // source contributes nothing and the OAM rise fires its own
                // edge. The IRQ side is decoupled from the FF41 read.
                //
                // The source drops on the dot lines 1-143 drop theirs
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
                // Lines 1-143: the OAM source rises at `p (1, 2]` (dot 0), a
                // dot before STAT reads mode 2 (`MODE2_DOT`), and stays high to
                // dot 3. The IRQ mode is 2 from the prior line's end (not
                // after line 153) and again at the line top: the "OAM int 1
                // T-cycle before STAT" lead.
                2
            } else {
                crate::stat_update::MODE_FOR_INTERRUPT_NONE // OAM-search body: no source
            }
        } else if !prev_done {
            // Mode 3 holds for the IRQ side one dot past the visible 3→0 flip
            // (the mode-0 lag).
            3
        } else {
            0
        };
    }
}
