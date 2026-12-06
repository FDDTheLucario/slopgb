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
//! Single speed only: double speed and the LCD-on line keep the legacy
//! model under either clock, and so do the write rules not listed in that
//! document's implementation status.

use super::*;

/// Which line-start timeline the machine runs. Set with
/// `GameBoy::set_line_clock` before the first step; not part of a save
/// state.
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
/// Line 153: the LYC=153 match ends inside `p (6, 9]`. Reads bracket it to
/// `(6, 10]` (`ly0/lycint152_lyc153flag_{2,3}`); a CGB LYC=153 write
/// effective after dot 6 no longer raises the interrupt, one effective after
/// dot 2 does (`lycEnable/lyc153_late_ff45_enable_{3,4}`).
pub(crate) const LYC153_END_DOT: u16 = 7;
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

/// The LYC comparator holds its result from the dot after the LY change
/// to the line's own compare: a new LYC seen on the change dot (`p = 0`)
/// still meets the ending line, one seen later meets nothing until
/// `p (3, 4]`. A CGB write is first seen three dots after its sample
/// ([`CGB_LYC_LAG_DOTS`]): `lycEnable/late_ff45_enable_lcdoffset1_{1,2}`
/// (samples `p = -3` / `1`: interrupt / none) and `late_ff45_enable_{1,2}`
/// [Cgb] (`p = -6` / `-2`: interrupt / none) put the hold's start inside
/// `p (0, 1]`.
pub(crate) fn lyc_compare_held(dot: u16) -> bool {
    dot > LY_CHANGE_DOT
}

/// Whether the window-Y compare (WY against the line) runs on `dot`.
///
/// It runs every fourth dot from the LY change on (`p = 0 mod 4`, dots
/// `2 mod 4`): the compare on `p = 0` still holds the ending line, the one
/// on `p = 4` the new one. Pinned by the `window/late_wy*` and
/// `window/arg/late_wy_*` write ladders, with a DMG write effective on the
/// dot its M-cycle ends (`s`) and a CGB one two dots later (the same lag as
/// STAT and IF writes), a write landing on a compare being too late for it:
///
/// - `late_wy_10to0_ly1`, `late_wy_FFto1_ly2`: a write making WY equal the
///   ending line arms the window at `s = 452` on DMG and `s = 448` on CGB,
///   not at `s = 452` on CGB (effective on dot 454 = `p 0`) nor later;
/// - `late_wy_1toFF`, `late_wy_2toFF`: a WY->FF write disarms the new line
///   at `s = 0` on DMG but not on CGB (effective on dot 2), and at `s = 4`
///   on neither;
/// - `late_wy_FFto2_ly2{,_scx2,_scx3,_scx5,_wx00,_wx0f}`: mid-line, the cut
///   is one M-cycle earlier on CGB than on DMG in all six.
///
/// CGB skips line 0's first compare: there `late_wy_{1,2}` disarm at
/// `s = 0` (effective on dot 2) and not at `s = 4` (dot 6), so the first
/// compare is on dot 6, where DMG's `s = 0` / `s = 4` pair puts it on dot 2.
pub(crate) fn wy_compare_dot(cgb: bool, line: u8, dot: u16) -> bool {
    dot % 4 == 2 && !(cgb && line == 0 && dot == LINE_IRQ_DOT)
}

/// Dots from the end of a CGB FF45 write M-cycle to the first dot whose
/// events see the new LYC: effective two dots on, after that dot's events.
pub(crate) const CGB_LYC_LAG_DOTS: u8 = 3;

/// Dots from a window-Y compare to the window logic seeing its latch: the
/// legacy model runs the compare on dots `0 mod 4` against a window
/// activation instant the mid-line ladders fit; the compare is really two
/// dots earlier (`wy_compare_dot`), and `late_wy_FFto2_ly2_scx{2,3}` (a
/// compare on dot 98 is too late at SCX 2 and 3, the one on 94 in time) and
/// `..._wx00` (86 in time, 90 too late) need the activation to follow by the
/// same two dots.
pub(crate) const WY_LATCH_LAG: u16 = 2;

/// Half-dots from the end of a CGB write M-cycle to the dot after the one
/// it takes effect on: effective two dots on, and an event on that dot
/// still sees the old value.
pub(crate) const CGB_WRITE_LAG_HD: u8 = 5;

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

    /// A CGB halt-woken stream's re-fetch override is armed: its first FF41
    /// read keeps the legacy value under either clock, because the wake
    /// itself is not one M-cycle late as on hardware.
    pub(crate) fn halt_refetch_armed(&self) -> bool {
        self.halt_refetch
    }

    /// The derived timeline governs this dot: single speed, LCD on, past
    /// the LCD-on line, on a model the captures cover.
    pub(crate) fn derived(&self) -> bool {
        self.derived_grid() && self.enabled && !self.ds && !self.glitch_line
    }

    /// The machine runs the derived clock at all: the CPU grid keeps its
    /// real phase across a speed switch, whatever the PPU is doing.
    fn derived_grid(&self) -> bool {
        // The captures are CPU CGB C and the DMG family; CGB E and the AGB
        // have their own ladders (age `*-cgbE`) and stay on the legacy clock.
        self.line_clock == LineClock::Derived && !matches!(self.model, Model::CgbE | Model::Agb)
    }

    /// Half-dots the PPU is advanced by when the CPU leaves double speed,
    /// asked once the PPU is back in single speed; `None` on the legacy
    /// clock (and with the LCD off, where an enable re-anchors the frame).
    ///
    /// The single-speed grid the CPU lands on samples where the `stop`'s own
    /// double-speed M-cycle did. Double speed still runs the legacy frame,
    /// which sits one dot off the hardware one in a direction that depends on
    /// how it was set up, so the leave makes the difference good:
    ///
    /// - entered by `stop` with the LCD running, the legacy frame trails by
    ///   one dot (`speedchange_ly44_m3_stat_{1,2}` read mode 0 / 2 across
    ///   the double-speed mode-2 start at `p (1, 2]` from legacy dots 454
    ///   and 0, where a single-speed sample at `p` sees dot `p - 2`): +1.
    ///   `lcd_offset/offset1_*`, `offset2_*` and `offset3_*` then sample at
    ///   `p = 1, 0, 3 mod 4` (the `m0stat_count` SCX ladders and the
    ///   `ly_count` rows).
    /// - LCD enabled in double speed (line 1's `p = 0` is 451 dots after the
    ///   enabling M-cycle starts, 450 in single speed), it leads by one dot:
    ///   -1, taken as +3. `speedchange2_lcdoff_m2int_m3stat_scx{2_2,3_1}`
    ///   (`stop` 12 dots after the enable) read mode 0 / 3 on one sample,
    ///   `p = 257`; `..._lcdoff_nop_..._scx1_1` / `scx4_2` (14 dots) read
    ///   mode 3 at SCX 1 and, four dots on, mode 0 at SCX 4: `p = 255, 259`.
    pub(crate) fn derived_leave_hd(&self) -> Option<u64> {
        // An earlier leave since the enable means double speed was re-entered
        // by `stop`.
        let enabled_in_ds = self.lcd_enable_in_ds && !self.stop_leave_lcd_on;
        // Not `derived()`: the grid is the CPU's, so a pause an interrupt
        // ends on the LCD-on line leaves by the same constant.
        (self.derived_grid() && self.enabled).then_some(if enabled_in_ds { 6 } else { 2 })
    }

    /// The dots a post-switch access is mapped back by before the
    /// frame-anchored laws classify it (see [`Self::law_pos`]). The derived
    /// clock keeps the CPU grid's real phase across a switch, so there the
    /// laws read the access where it is.
    pub(in crate::ppu) fn law_shift(&self) -> u16 {
        if self.derived_grid() && !self.ds {
            0
        } else {
            self.lcd_shift_dots
        }
    }

    /// A STAT write enabling the mode-0 source lands while the ending
    /// line's HBlank still drives it: the source lasts to `p (3, 4]` of
    /// lines 1-143, past the OAM rise at `(1, 2]`. Called on the dot whose
    /// events follow the write.
    ///
    /// `m0enable/late_enable_lcdoffset1_{1,2}` [Cgb]: a write sampled at
    /// `p = 1` (landing before dot 2's events) fires, one at `p = 5` does
    /// not; `m0enable/late_enable_{1,2,3}`: the aligned CGB write at
    /// `p = 2` (landing after dot 2's events) does not, the DMG one,
    /// effective on its sample, does, and neither at `p = 6`. Line 144's
    /// HBlank source ends on the same dot, where mode 1 begins
    /// (`m1/ly143_late_m0enable{,_lcdoffset1}_{1,2}`).
    pub(in crate::ppu) fn m0_source_tail(&self, stat: u8) -> bool {
        stat & STAT_SRC_HBLANK != 0 && (1..=143).contains(&self.line) && self.dot <= LINE_IRQ_DOT
    }

    /// FF44 under the derived clock.
    pub(in crate::ppu) fn derived_ly(&self) -> Option<u8> {
        self.derived()
            .then(|| ly(self.model.is_cgb(), self.line, self.dot))
    }

    /// FF41 under the derived clock, sampled where every other register is:
    /// after the M-cycle's ticks. `None` where the legacy read still
    /// answers — a line whose mode-3 length the render extends (sprites, a
    /// window), whose exit is not placed on this clock.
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
