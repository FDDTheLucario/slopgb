// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! FF0F (IF register) read-view + squash family: the cc+0 FF0F read's verdict
//! laws — the STAT engine-rise PEEK and the line-0 OAM-pulse mask. A third `impl Ppu` block split out of
//! `reclock.rs` for the <1000-line cap (`use super::*` == the `ppu` module,
//! like `reclock.rs`/`read_laws.rs`). Consumed by the FF0F read/ack path in
//! `interconnect/bus.rs`.

use super::*;

impl Ppu {
    /// FF0F group-A read PEEK (the FF41-peek shape on the IF register): the
    /// cc+0 FF0F read's VERDICT includes a STAT engine rise whose emission dot
    /// is deterministically known at read time and lands within the read's
    /// SameBoy-frame sample window — verdict-only, no machine advance, no IF
    /// commit (this never moves anything). SameBoy's
    /// `read_high_memory` samples IF after `GB_display_sync` runs the PPU to the
    /// exact read half-dot with PPU-events-first ordering; our machine advance
    /// stops a hair short of that frame, so a rise at the very next dot(s) that
    /// SameBoy has already folded reads as clear. One rise is peeked: the
    /// single-speed window mode-0 rise (below); every other rise is raised on
    /// its own dot.
    /// Caller: the `Bus::read` FF0F peek.
    pub(crate) fn ff0f_stat_peek(&self) -> u8 {
        if !self.enabled || self.glitch_line || self.stat_update.line() {
            return 0;
        }
        // The single-speed WINDOW mode-0 STAT-IF DELIVER window
        // (CGB + DMG). When a window is active the mode-0 flip R is
        // window-elevated (`flip_projection` adds the window start cost), but
        // SameBoy rises the mode-0 STAT source exactly 2 dots (half an M-cycle)
        // EARLIER, at R-2 (measured m0rise: wxA5 261→259, wxA6 257→255). So a
        // cc+0 FF0F read landing in that 2-dot gap `[R-2, R)` observes clear
        // where SameBoy's events-first cc+4 frame has already delivered the bit
        // (`m2int_wxA5/A6_m0irq_2`: read R-1, want E2, E0 without this arm). NON-window
        // rows keep R == SameBoy's rise (no back-date), so the gap is empty and
        // the plain `m0irq_1`/`scx2_1` reads (which want CLEAR) never trip this
        // arm — the `win_active` gate is the discriminator. The `_1` window
        // siblings read one M-cycle earlier (below R-2) and also stay clear.
        // Verdict-only (`intf`/dispatch untouched; the rise still folds at R);
        // SS-scoped.
        if !self.ds
            && self.render.win_active
            // (A DMG WX 166 line is a bare line, with a bare line's rise —
            // `window/m2int_wxA6_m0irq{,2}_{1,2}`.)
            && !(!self.model.is_cgb() && self.eff.wx == 166)
            && self.eng_stat & STAT_SRC_HBLANK != 0
            && (1..=143).contains(&self.line)
            && let Some(r) = self.m0_flip_dot()
                && self.dot + 2 >= r && self.dot < r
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

    /// The co-instant line-0 dot-4 OAM-pulse read-view mask (see the
    /// `ly0_pulse_age` field doc): an FF0F read landing on the pulse's own dot
    /// returns the bit CLEAR (CPU-read-first at the shared instant,
    /// SameBoy-measured). Verdict-only.
    pub(crate) fn ff0f_ly0_pulse_mask(&self) -> u8 {
        // LYC==153 names the anchor: only the LYC-153 ISR's read lands
        // BEFORE the pulse in SameBoy's frame (line-0 dot 3, rise −1;
        // `lyc153int_m2irq_1` want 0). The LYC-152 ISR's `_2` read — the
        // same slopgb dot-4 collapse — lands 4 dots AFTER the rise on
        // SameBoy (SBREAD fp = rise fp + 8) and must SEE it
        // (`lycint152_m2irq_2`/`_ds_2` want E2).
        // The DMG line-0 dot-4 OAM-pulse mask is DISABLED: the dot-4 LYC=153
        // IF-emission decouple moves the LYC-153 ISR's ly0 reads a full M-cycle
        // earlier, so `_1` (want 0) reads dot 0 (before the pulse — naturally
        // clear, no mask needed) while `_2` (want E2) reads dot 4 co-instant
        // with the pulse and must SEE it (`lyc153int_m2irq_2`). CGB keeps the
        // mask: its read frame is unmoved.
        if self.model.is_cgb()
            && self.ly0_pulse_age > 0
            && self.line == 0
            && self.dot == 4
            && self.lyc == 153
        {
            IF_STAT
        } else {
            0
        }
    }
}
