// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! STAT-side views the IRQ engine (`stat_irq/reclock.rs`) and the
//! interconnect consult: the projected mode-0 flip and the halt-wake peeks
//! built on it, and the per-tick drains (`take_stat_halt_late`,
//! `take_m0_rise`). FF41/FF45 writes are `stat_write.rs`; the FF41 read is
//! `Ppu::derived_stat`.

use super::*;

impl Ppu {
    /// Whether the STAT IF bit handed out by the last [`Self::tick`] was a
    /// second-half commit that the halt-exit sampler must miss for one
    /// M-cycle (see the `stat_halt_late` field docs). Drained by the
    /// interconnect into its `if_late` halt-wake mask.
    pub(crate) fn take_stat_halt_late(&mut self) -> bool {
        std::mem::take(&mut self.stat_halt_late)
    }

    /// The render's projected mode-3→0 flip dot: the flip projection applied
    /// to the current dot. Shared by the halt-wake peeks below and the FF0F
    /// peeks (`stat_irq/ff0f.rs`).
    pub(in crate::ppu) fn projected_flip_dot(&self) -> u16 {
        let (proj, lead) = self.flip_projection();
        self.dot + proj.saturating_sub(lead)
    }

    /// Whether the mode-0 HBlank STAT rise lands within the next `dots` dots —
    /// a pure VALUE peek of the emergent mode-3 exit, advancing nothing.
    ///
    /// SameBoy's `halt()` samples `IE & IF` *after* the prefetch `cycle_read`
    /// walked the machine through the HALT fetch M-cycle (t0+4). Our entry
    /// sample sits at t0 and would miss a rise that lands inside the fetch, so
    /// we reconstruct the rise's VALUE at t0+4 to restore the SameBoy view
    /// without fabricating machine time (advancing the clock here would tick
    /// the timers 4 T early and break the TIMA-counted rows).
    ///
    /// Mirrors the DS FF0F read-view peek in `stat_irq/ff0f.rs` (`rise <= dot + 1`).
    pub(crate) fn stat_m0_rise_within(&self, dots: u16) -> bool {
        self.eng_stat & STAT_SRC_HBLANK != 0
            && self.line <= 143
            && !self.line_render_done
            && self.render.active
            && self.projected_flip_dot() <= self.dot + dots
    }

    /// Whether `self.dot` sits in the M-cycle that contains the current line's
    /// mode-0 (HBlank) STAT flip — a pure dot-space peek robust after the render
    /// completes (unlike [`Self::stat_m0_rise_within`], which needs
    /// `!line_render_done`). The whole-M-cycle wake commits the mode-0 IF at the
    /// END of the M-cycle containing the flip, so two lines whose flips differ
    /// by <4 dots (an SCX&7 delta) wake at the same boundary; this recovers the
    /// flip's own dot (`flip_dot` once recorded, else the projection) and
    /// confines the wake peek to the flip's own M-cycle `[flip, flip+4)`
    /// (single-speed) so the wake lands at the sub-M-cycle wake instant instead
    /// of the whole-M-cycle IF commit — and does NOT re-fire on the stale,
    /// already-passed flip after a halt rewind.
    pub(crate) fn m0_stat_flip_reached(&self) -> bool {
        if self.eng_stat & STAT_SRC_HBLANK == 0 || self.line > 143 {
            return false;
        }
        let flip = if self.line_render_done {
            if self.flip_dot == 0 {
                return false;
            }
            self.flip_dot
        } else if self.render.active {
            self.projected_flip_dot()
        } else {
            return false;
        };
        flip <= self.dot && self.dot < flip + 4
    }

    /// Whether the STAT IF bit handed out by the last [`Self::tick`] came
    /// from the mode-0 source rise (`m0_flip_events`). The interconnect
    /// drains this and, when the rise landed in the second half of the
    /// CPU's M-cycle, masks it from the halt-exit sampler for one
    /// M-cycle (see the `m0_rise` field docs).
    pub(crate) fn take_m0_rise(&mut self) -> bool {
        std::mem::take(&mut self.m0_rise)
    }
}
