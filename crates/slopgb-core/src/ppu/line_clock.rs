// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The hardware-derived line-start timeline behind [`LineClock::Derived`].
//!
//! Every instant here is a row of the table in
//! `docs/hardware-state/line-start-timeline.md`, which cites the captured
//! ROM rungs that bracket it. That document counts dots `p` from the LY
//! change; the PPU's own dot counter, seen after an M-cycle's ticks, is
//! `dot = p - 2` (the aligned single-speed grid samples at `p = 2 mod 4`,
//! which is `dot = 0 mod 4`). A bracket `(a, b]` in `p` is therefore the
//! single dot `b - 2`: the state changes on that dot's tick and a register
//! read or interrupt check after the tick sees it.
//!
//! Single speed only. Double speed, the LCD-on line and the STAT/LYC write
//! rules keep the legacy model under either clock.

use super::*;

/// Which line-start timeline the machine runs. Chosen at construction and
/// not part of a save state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineClock {
    /// The calibrated model: line-start interrupt rises on M-cycle
    /// boundaries, FF41 read at the M-cycle's leading edge through the
    /// read-law tables.
    #[default]
    Legacy,
    /// The timeline derived from hardware captures: one sample instant for
    /// every register read and the dispatch check, events at their derived
    /// dots.
    Derived,
}

/// LY changes at `p = 0`: two dots before the line's dot 0.
pub(crate) const LY_CHANGE_DOT: u16 = LINE_DOTS - 2;
/// STAT reads mode 2 from `p (2, 3]`.
pub(crate) const MODE2_DOT: u16 = 1;
/// The LYC interrupt, line 0's OAM interrupt, VBlank IF, the mode-1 STAT
/// interrupt and the mode-1 reading all rise at `p (3, 4]`.
pub(crate) const LINE_IRQ_DOT: u16 = 2;
/// Line 153: LY reads 0 from `p (5, 6]`.
pub(crate) const LY153_RESET_DOT: u16 = 4;
/// Line 153: the LYC=153 match ends at `p (6, 10]` (double speed narrows it
/// to `(9, 11]`; the two overlap at 10).
pub(crate) const LYC153_END_DOT: u16 = 8;
/// Line 153: the LYC=0 match starts at `p (10, 14]`; the ordinary compare
/// delayed by the 8 dots the LYC=153 match lasts puts it at 12.
pub(crate) const LYC0_START_DOT: u16 = 10;
/// STAT reads mode 3 from `p (82, 83]`.
pub(crate) const MODE3_DOT: u16 = 81;

/// FF44 at `(line, dot)`. LY=153 lasts 6 dots; a CGB read on the change
/// dot itself returns `old & new`
/// (`lcd_offset/offset2_lyc98int_ly_count_2`).
pub(crate) fn ly(cgb: bool, line: u8, dot: u16) -> u8 {
    let cur = if line == 153 && dot >= LY153_RESET_DOT {
        0
    } else {
        line
    };
    if dot < LY_CHANGE_DOT {
        return cur;
    }
    let next = if line == 153 { 0 } else { line + 1 };
    if cgb && dot == LY_CHANGE_DOT {
        cur & next
    } else {
        next
    }
}

/// The LY value the LYC comparator holds at `(line, dot)`, `None` in the
/// gap between the previous line's match ending (`p (1, 2]`) and this
/// line's starting. The flag sets inside `p (2, 6]`; it is placed with the
/// interrupt it raises.
pub(crate) fn lyc_compare(line: u8, dot: u16) -> Option<u8> {
    match line {
        0 => Some(0),
        153 => match dot {
            d if d < LINE_IRQ_DOT => None,
            d if d < LYC153_END_DOT => Some(153),
            d if d < LYC0_START_DOT => None,
            _ => Some(0),
        },
        _ if dot < LINE_IRQ_DOT => None,
        _ => Some(line),
    }
}

/// The STAT mode bits outside the pixel transfer: `None` from the mode-3
/// start of a visible line on, where the render decides.
///
/// Line 0's last dot before mode 2 is contested on CGB: the shared
/// `ly0/lycint152_ly0stat_2` capture reads mode 0 there, while mooneye
/// `ppu/stat_irq_blocking` (its mode-0 poll lands on that dot and must not
/// end) and wilbertpol `ly00_mode1_2-C` need it non-zero. DMG reads 0
/// (gbmicrotest `lcdon_to_stat1_d`); CGB keeps mode 1.
pub(crate) fn line_start_mode(cgb: bool, line: u8, dot: u16) -> Option<u8> {
    match line {
        144 => Some(u8::from(dot >= LINE_IRQ_DOT)),
        145..=153 => Some(1),
        0 if dot < MODE2_DOT => Some(u8::from(cgb)),
        _ if dot < MODE2_DOT => Some(0),
        _ if dot < MODE3_DOT => Some(2),
        _ => None,
    }
}

impl Ppu {
    pub(crate) fn line_clock(&self) -> LineClock {
        self.line_clock
    }

    pub(crate) fn set_line_clock(&mut self, clock: LineClock) {
        self.line_clock = clock;
    }

    /// A CGB halt-woken stream's re-fetch override is armed (the HALT wake is
    /// stage 3 of the plan and still legacy).
    pub(crate) fn halt_refetch_armed(&self) -> bool {
        self.halt_refetch
    }

    /// The derived timeline governs this dot: single speed, LCD on, past
    /// the LCD-on line, on a model the captures cover.
    pub(in crate::ppu) fn derived(&self) -> bool {
        // The captures are CPU CGB C and the DMG family; CGB E and the AGB
        // have their own ladders (age `*-cgbE`) and stay on the legacy clock.
        self.line_clock == LineClock::Derived
            && self.enabled
            && !self.ds
            && !self.glitch_line
            && !matches!(self.model, Model::CgbE | Model::Agb)
    }

    /// FF44 under the derived clock.
    pub(in crate::ppu) fn derived_ly(&self) -> Option<u8> {
        self.derived()
            .then(|| ly(self.model.is_cgb(), self.line, self.dot))
    }

    /// FF41 under the derived clock, sampled where every other register is:
    /// after the M-cycle's ticks. `None` where the legacy read still
    /// answers — a line whose mode-3 length the render extends (sprites, a
    /// window), which stage 7 of the plan covers.
    pub(crate) fn derived_stat(&self) -> Option<u8> {
        if !self.derived() {
            return None;
        }
        let mode = match line_start_mode(self.model.is_cgb(), self.line, self.dot) {
            Some(m) => m,
            None => {
                let r = &self.render;
                if r.has_line_objects()
                    || r.win_active
                    || r.win_aborted
                    || r.win_stalled
                    || (self.wy_triggered && self.eff.wx < 167)
                {
                    return None;
                }
                // Mode 0 reads from `p (254, 255] + SCX`, one dot before the
                // mode-0 interrupt (`irq_done`) at `(255, 256] + SCX`.
                let flipped = self.line_render_done
                    || (self.render.active && self.projected_flip_dot() <= self.dot + 1);
                if flipped { 0 } else { 3 }
            }
        };
        let cmp = lyc_compare(self.line, self.dot) == Some(self.lyc);
        Some(0x80 | self.stat_en | (u8::from(cmp) << 2) | mode)
    }
}

#[cfg(test)]
#[path = "line_clock_tests.rs"]
mod tests;
