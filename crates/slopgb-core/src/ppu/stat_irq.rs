// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! STAT-side views: HALT's mode-0 entry peek, which the interconnect
//! consults, and the projected mode-0 flip the tests read. The line itself is
//! `stat_engine.rs`;
//! FF41/FF45 writes are `stat_write.rs`; the FF41 read is
//! `Ppu::derived_stat`.

use super::*;

impl Ppu {
    /// The render's projected mode-3→0 flip dot: the flip projection applied
    /// to the current dot.
    #[cfg(test)]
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
            || self.stat_enables() & STAT_SRC_HBLANK == 0
            || self.stat_line_high()
        {
            return false;
        }
        let (proj, lead) = self.irq_projection();
        proj <= lead + u16::from(self.ds) + dots
    }
}
