// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! FF0F (IF register) read-view + squash family: the cc+0 FF0F read's verdict
//! laws — the STAT engine-rise PEEK and the line-0 OAM-pulse mask. A third `impl Ppu` block split out of
//! `reclock.rs` for the <1000-line cap (`use super::*` == the `ppu` module,
//! like `reclock.rs`). Consumed by the FF0F read/ack path in
//! `interconnect/bus.rs`.

use super::*;

impl Ppu {
    /// FF0F group-A read PEEK (the FF41-peek shape on the IF register): the
    /// cc+0 FF0F read's VERDICT includes a STAT engine rise whose emission dot
    /// is deterministically known at read time and lands within the read's
    /// reference-frame sample window — verdict-only, no machine advance, no IF
    /// commit (this never moves anything). On hardware the IF read sees the PPU
    /// run to the exact read half-dot with PPU-events-first ordering; our machine
    /// advance stops a hair short of that frame, so a rise at the very next
    /// dot(s) that hardware has already folded reads as clear.
    /// One rise is peeked: the
    /// single-speed window mode-0 rise (below); every other rise is raised on
    /// its own dot.
    /// Caller: the `Bus::read` FF0F peek.
    pub(crate) fn ff0f_stat_peek(&self) -> u8 {
        if !self.enabled || self.glitch_line || self.stat_update.line() {
            return 0;
        }
        // The single-speed mode-0 STAT-IF rise on a line whose flip carries a
        // window's start cost: a cc+0 FF0F read landing in the 2 dots
        // `[R-2, R)` before the flip R observes the bit
        // (`m2int_wxA5/A6_m0irq_2`). Lines without a window keep the rise at R.
        // Verdict-only (`intf`/dispatch untouched; the rise still folds at R);
        // SS-scoped.
        if !self.ds
            && self.window_flip_extended()
            && self.eng_stat & STAT_SRC_HBLANK != 0
            && (1..=143).contains(&self.line)
            && let Some(r) = self.m0_flip_dot()
            && self.dot + 2 >= r
            && self.dot < r
        {
            return IF_STAT;
        }
        0
    }

    /// The current line's mode-0 flip (rise) dot R: the render's own recorded
    /// flip once the visible mode-3→0 flip has fired (`flip_dot`), else its
    /// projection while the render is still active ([`Self::projected_flip_dot`]),
    /// else `None` (no visible mode-3 this line). Used by
    /// [`Self::ff0f_stat_peek`]'s mode-0 STAT-IF DELIVER window.
    pub(in crate::ppu) fn m0_flip_dot(&self) -> Option<u16> {
        if self.line_render_done && self.flip_dot != 0 {
            Some(self.flip_dot)
        } else if self.render.active {
            Some(self.projected_flip_dot())
        } else {
            None
        }
    }
}
