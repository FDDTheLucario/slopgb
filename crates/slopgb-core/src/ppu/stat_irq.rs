// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! STAT-side views: the projected mode-0 flip the tests read. The line
//! itself is `stat_engine.rs`;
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
}
