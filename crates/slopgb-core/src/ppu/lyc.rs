// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The FF41 read-law LYC flag (`read_cmp`) and its compare tables. Oracle: gbtr age ly/ly-ncm, wilbertpol -C LY, mooneye LYC.

use super::*;

impl Ppu {
    /// LY value the LYC comparator's *readable flag* sees, or None while
    /// the delayed-LY value is invalid (flag forced to 0). See module
    /// docs. The DMG table is [`Self::compare_ly_irq`].
    pub(super) fn compare_ly(&self) -> Option<u8> {
        if self.glitch_line {
            // A glitch-line FF41 read in the last 4 dots is the cc+0 view of
            // what its cc+4 trailing edge sees 4 dots later — the *next* line
            // (line 1) at dots 0-3 (the −4 read offset, the same mode
            // back-date). Back-date the readable compare to that line-1
            // dots-0-3 value: DMG forces the coincidence flag invalid there
            // (None), CGB holds 0 (its readable flag = LY−1 = 0 across dots 0-3,
            // so no change). Single speed only (the DS read offset differs); the
            // −4 back-date is what makes `lcdon_timing-GS`'s round-3 STAT read
            // keep the LYC=0 coincidence bit ($84 not $80).
            if !self.ds && self.dot >= GLITCH_LINE_DOTS - 4 {
                return if self.model.is_cgb() { Some(0) } else { None };
            }
            // LCD enable: the comparison runs immediately with LY=0
            // (`stat_lyc_onoff` rounds 1-4).
            return Some(0);
        }
        if self.model.is_cgb() {
            // CGB-C: no forced-invalid gaps in the *readable* flag — it
            // holds the previous line's value through dots 0-3 and
            // switches at dot 4; line 153 holds 153 through dot 11
            // (twice the DMG window) before switching to 0 at dot 12
            // (wilbertpol ly_lyc-C/ly_lyc_144-C/ly_lyc_153-C rounds 7-8
            // pin the holds; ly_lyc_0-C's expectations equal the -GS
            // build's, so the 0-compare start stays at 153:12).
            return Some(match (self.line, self.dot) {
                (0, _) => 0,
                (153, 0..=3) => 152,
                (153, 4..=11) => 153,
                (153, _) => 0,
                (line, 0..=3) => line - 1,
                (line, _) => line,
            });
        }
        self.compare_ly_irq()
    }

    /// The LYC-coincidence bit (FF41 bit 2) as an FF41 read sees it. The read
    /// samples cc+0, but the CPU-visible value is the cc+4 one — the SAME +4
    /// (SS) / +2 (DS) read-debt the mode bits take via [`Self::read_pos_hd`].
    /// The CGB readable compare switches from `L-1` to `L` at line-start dot 4
    /// ([`Self::compare_ly`]), so a cc+0 line-start read must back-date the
    /// coincidence to the debt-shifted dot to match SameBoy's real cc+4 read
    /// (`lycint_lycflag`, `lycEnable` STAT bytes). CGB-only (the DMG readable
    /// flag drops at line starts, a different frame); glitch lines read
    /// [`Self::compare_ly`], which carries their own back-date.
    pub(super) fn read_cmp(&self) -> bool {
        if self.enabled && !self.glitch_line {
            if self.model.is_cgb() {
                let debt = if self.ds { 2 } else { 4 };
                return self.compare_ly_shift(debt) == Some(self.lyc);
            }
            // DMG: the readable flag drops at line starts (`compare_ly_irq`
            // forced-invalid gaps), a different frame than CGB's held compare,
            // so shift that table by the +4-dot debt (DMG is single-speed). The
            // line wrap folds a 153→0 boundary read to the cc+4 line-0 Some(0)
            // (`ly0/lycint152_lyc0flag`/`lyc153flag`, `lycint_lycflag`).
            return self.compare_ly_irq_shift(4) == Some(self.lyc);
        }
        if self.enabled {
            self.compare_ly() == Some(self.lyc)
        } else {
            // LCD off: the stopped comparator's result (`stat_write.rs`).
            self.lyc_interrupt_line
        }
    }

    /// The DMG readable-flag LY ([`Self::compare_ly_irq`] table) evaluated at
    /// the read's cc+4 position — the DMG twin of [`Self::compare_ly_shift`],
    /// for [`Self::read_cmp`].
    fn compare_ly_irq_shift(&self, debt: u16) -> Option<u8> {
        let mut d = self.dot + debt;
        let mut l = u16::from(self.line);
        while d >= LINE_DOTS {
            d -= LINE_DOTS;
            l += 1;
        }
        if l >= 154 {
            l -= 154;
        }
        match l {
            0 => Some(0),
            153 => match d {
                0..=3 => None,
                4..=7 => Some(153),
                8..=11 => None,
                _ => Some(0),
            },
            _ if d < 4 => None,
            _ => Some(l as u8),
        }
    }

    /// The CGB readable-compare LY ([`Self::compare_ly`] CGB arm) evaluated at
    /// the read's cc+4 position — the current dot advanced by `debt` on the
    /// 154×456 grid — for [`Self::read_cmp`].
    fn compare_ly_shift(&self, debt: u16) -> Option<u8> {
        let mut d = self.dot + debt;
        let mut l = u16::from(self.line);
        while d >= LINE_DOTS {
            d -= LINE_DOTS;
            l += 1;
        }
        if l >= 154 {
            l -= 154;
        }
        Some(match (l, d) {
            (0, _) => 0,
            (153, 0..=3) => 152,
            (153, 4..=11) => 153,
            (153, _) => 0,
            (line, 0..=3) => (line - 1) as u8,
            (line, _) => line as u8,
        })
    }

    /// LY value the IRQ-side comparator sees (and the DMG readable
    /// flag). Unlike the CGB readable flag it drops at line starts —
    /// gambatte's lyc and m1 IRQs are separate events, and the m1 event
    /// at 144:4 fires even when LYC matched line 143 (lycint143_m1irq
    /// expects both IRQs; a held level would swallow the m1 edge).
    pub(super) fn compare_ly_irq(&self) -> Option<u8> {
        if self.glitch_line {
            return Some(0);
        }
        match self.line {
            0 => Some(0),
            153 => match self.dot {
                0..=3 => None,
                4..=7 => Some(153),
                8..=11 => None,
                _ => Some(0),
            },
            _ => {
                if self.dot < 4 {
                    None
                } else {
                    Some(self.line)
                }
            }
        }
    }
}
