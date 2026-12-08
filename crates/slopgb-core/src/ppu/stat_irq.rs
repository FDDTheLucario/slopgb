// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! STAT-side views the IRQ engine (`stat_irq/reclock.rs`) and the
//! interconnect consult: the projected mode-0 flip and HALT's mode-0 entry
//! peek. FF41/FF45 writes are `stat_write.rs`; the FF41 read is
//! `Ppu::derived_stat`.

use super::*;

impl Ppu {
    /// The render's projected mode-3→0 flip dot: the flip projection applied
    /// to the current dot. Used by the FF0F peeks (`stat_irq/ff0f.rs`).
    pub(in crate::ppu) fn projected_flip_dot(&self) -> u16 {
        let (proj, lead) = self.flip_projection();
        self.dot + proj.saturating_sub(lead)
    }

    /// Whether the mode-0 STAT source raises the STAT interrupt within the
    /// next `dots` dots: the render's interrupt projection reaches its
    /// lead in that span on a visible line whose STAT line is low with the
    /// mode-0 source enabled. HALT's entry decision looks this far ahead.
    pub(crate) fn m0_irq_rise_within(&self, dots: u16) -> bool {
        if !self.enabled
            || self.line > 143
            || self.irq_done
            || !self.render.active
            || self.eng_stat & STAT_SRC_HBLANK == 0
            || self.stat_update.line()
        {
            return false;
        }
        let (proj, lead) = self.irq_projection();
        proj <= lead + u16::from(self.ds) + dots
    }
}
