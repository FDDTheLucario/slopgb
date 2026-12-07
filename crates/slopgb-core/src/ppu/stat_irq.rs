// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! STAT-side views the IRQ engine (`stat_irq/reclock.rs`) and the
//! interconnect consult: the projected mode-0 flip and the halt-wake peek
//! built on it. FF41/FF45 writes are `stat_write.rs`; the FF41 read is
//! `Ppu::derived_stat`.

use super::*;

impl Ppu {
    /// The render's projected mode-3→0 flip dot: the flip projection applied
    /// to the current dot. Shared by the halt-wake peeks below and the FF0F
    /// peeks (`stat_irq/ff0f.rs`).
    pub(in crate::ppu) fn projected_flip_dot(&self) -> u16 {
        let (proj, lead) = self.flip_projection();
        self.dot + proj.saturating_sub(lead)
    }
}
