// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! FF41, FF45 and LCD on/off writes.
//!
//! There is one STAT line: the OR of the enabled sources that are up, and
//! IF bit 1 is set when it rises. A write is placed on that line at the
//! instant it takes effect and decides nothing else:
//!
//! - a DMG write takes effect on its sample, after that dot's events; a CGB
//!   one two dots later (one in double speed), between two dots' events
//!   (`docs/hardware-state/line-start-timeline.md`, "The CPU side", D3);
//! - a DMG FF41 write has every source enabled for an instant before its
//!   value lands (Pan Docs, "STAT bug");
//! - the LYC comparator runs only with the LCD on. Switching the LCD off
//!   freezes its result, FF45 writes do not reach it there, and the enabling
//!   write compares against LY 0.

use super::*;

impl Ppu {
    /// FF41 written. A CGB write with the LCD on lands on a later dot
    /// ([`Self::stage_stat_write`]); a DMG one, and any with the LCD off,
    /// lands now ([`Self::land_stat_enables`]).
    pub(super) fn derived_stat_write(&mut self, data: u8) {
        self.stat_en = data;
        if self.enabled && self.model.is_cgb() {
            self.stage_stat_write(data);
        } else {
            self.drop_staged_stat_write();
            self.land_stat_enables(data);
        }
    }

    /// FF45 written with the LCD off or on a DMG. (A CGB write with
    /// the LCD on is staged by `Ppu::write` and lands in `Ppu::tick`.)
    ///
    /// LCD off: the comparator is stopped and keeps its result
    /// (`lycEnable/lcdoff_lycirqen_{1,2}`; mooneye `stat_lyc_onoff` rounds
    /// 1-3).
    ///
    /// DMG, LCD on: the LYC register sees the value from the next dot and
    /// takes it on its next dot `2 mod 4` (`Ppu::stat_dot_events`), ahead
    /// of that dot's mode-0 rise. `m0enable/lycdisable_ff45{,_scx1,_scx2,
    /// _scx3}_{1,2,3,4}` [dmg08] write LYC=`FF` under a held match with
    /// STAT=`48`: sampled at `p = 254` (dot 252, taken on 254) the rise finds
    /// a gap at SCX 0 (dot 254) and at SCX 3 (dot 257); sampled at 258 (dot
    /// 256, taken on 258) it finds none at SCX 3.
    pub(super) fn derived_lyc_write(&mut self, value: u8) {
        self.lyc = value;
    }

    /// The LY value the comparator compares on this dot, `None` while it
    /// holds its result. The LCD-on line is LY 0 throughout
    /// (`enable_display/ly`).
    pub(super) fn derived_lyc_compare(&self) -> Option<u8> {
        if self.glitch_line {
            return Some(0);
        }
        if line_clock::lyc_compare_held(self.dot) {
            return None;
        }
        line_clock::lyc_compare(self.line, self.dot)
    }

    /// The FF41 LYC flag with the LCD on.
    fn derived_lyc_flag(&self) -> bool {
        if self.glitch_line {
            self.lyc == 0
        } else {
            line_clock::lyc_flag(self.ly_late(), self.line, self.dot) == Some(self.lyc)
        }
    }

    /// The FF41 LYC flag with the LCD on: what a save state older than v36
    /// gives the LYC register ([`Self::stat_state_from_older`]).
    pub(super) fn derived_lcd_off_match(&self) -> bool {
        self.derived_lyc_flag()
    }

    /// The LCD went off: the mode sources are gone and the comparator stops
    /// on `held`, which FF41 keeps showing and the STAT line keeps seeing
    /// (mooneye `stat_lyc_onoff` rounds 1 and 2;
    /// `enable_display/disable_display_regs_{1,2,3}`;
    /// `lycEnable/lcdoff_lycirqen_{1,3}`).
    pub(super) fn derived_lcd_off(&mut self, held: bool) {
        self.stat_lcd_off(held);
    }

    /// The LCD came on: the comparator restarts against LY 0 in the
    /// enabling M-cycle, and a match that was not held is a rise
    /// (`enable_display/lcdcenable_lyc0irq_1`: `E2`; `lcdcenable_lyc0irq_2`,
    /// a match held from before the LCD went off: `E0`; mooneye
    /// `stat_lyc_onoff` rounds 2-4).
    pub(super) fn derived_lcd_on(&mut self) {
        self.stat_lcd_on();
    }
}

#[cfg(test)]
#[path = "stat_write_tests.rs"]
mod tests;
