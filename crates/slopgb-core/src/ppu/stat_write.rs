// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! FF41, FF45 and LCD on/off writes on the derived line clock.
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
use crate::stat_update::{MODE_FOR_INTERRUPT_NONE, StatUpdate};

impl Ppu {
    /// The STAT line for the enables `en`, as a write finds it: the source
    /// `mfi` selects, the LYC match, and the two sources that outlast the
    /// mode that drives them ([`Self::m0_source_tail`],
    /// [`Self::line_144_oam_tail`]).
    pub(super) fn stat_line_for(&self, mfi: u8, en: u8) -> bool {
        StatUpdate::level(mfi, en, self.lyc_interrupt_line) || self.stat_source_tails(en)
    }

    /// The sources `mode_for_interrupt` no longer selects that are still
    /// up for the enables `en`. The dot-clocked line does not carry them
    /// (no rise can fall inside them), so a write adds them on both sides
    /// of its edge.
    pub(super) fn stat_source_tails(&self, en: u8) -> bool {
        self.m0_source_tail(en) || self.line_144_oam_tail(en)
    }

    /// An FF41 write taking effect now, against the mode source `mfi`.
    ///
    /// DMG: every source is enabled for an instant first, so the flag is
    /// raised if any source is up and the old enables did not already hold
    /// the line. gbmicrotest `stat_write_glitch_l{0,1,143}_*` (a write in
    /// mode 0 or mode 1 raises it, one in mode 3 or at `p = 6` of a visible
    /// line does not); `lycEnable/lcdoff_lycirqen_4` (STAT=`00` over `00`
    /// with the LCD off and a match held: `E2` on `dmg08`, `E0` on
    /// `cgb04c`); `m2enable/late_enable_{1,2}` [dmg08] (sampled at `p = 2`,
    /// under the OAM source, it fires; at 6 it does not).
    ///
    /// CGB: the new enables alone.
    pub(super) fn stat_write_lands(&mut self, mfi: u8, data: u8) {
        let was = self.stat_update.line() || self.stat_source_tails(self.eng_stat);
        let during = if self.model.is_cgb() {
            data
        } else {
            STAT_SRC_ALL
        };
        if !was && self.stat_line_for(mfi, during) {
            self.pending_if |= IF_STAT;
        }
        self.eng_stat = data;
        self.stat_update.force_level(self.stat_line_for(mfi, data));
    }

    /// FF41 written on the derived clock.
    pub(super) fn derived_stat_write(&mut self, data: u8) {
        self.stat_en = data;
        if !self.enabled {
            self.eng_stat_pending = None;
            self.stat_write_lands(MODE_FOR_INTERRUPT_NONE, data);
        } else if self.model.is_cgb() {
            // Lands in `stat_update_tick`, ahead of the events of the dot
            // after the one it takes effect on.
            self.eng_stat_pending = Some(EngStatPending {
                phase1: data,
                fin: data,
                pre_high: self.stat_update.line(),
                mfi_t0: 0,
                k: 0,
            });
        } else {
            self.stat_write_lands(self.mode_for_interrupt, data);
        }
    }

    /// FF45 written on the derived clock, LCD off or DMG. (A CGB write with
    /// the LCD on is staged by `Ppu::write` and lands in `Ppu::tick`.)
    ///
    /// LCD off: the comparator is stopped and keeps its result
    /// (`lycEnable/lcdoff_lycirqen_{1,2}`; mooneye `stat_lyc_onoff` rounds
    /// 1-3).
    ///
    /// DMG, LCD on: the next dot's compare sees the value, after that dot's
    /// mode events — a match the write ends on the dot of a mode-0 rise
    /// leaves no gap under it. `m0enable/lycdisable_ff45{,_scx1,_scx2,_scx3}_
    /// {1,2,3,4}` [dmg08] write LYC=`FF` under a held match with STAT=`48`:
    /// sampled at `p = 254` (dot 252) the rise finds a gap at SCX 0 (dot
    /// 254) and at SCX 3 (dot 257); sampled at 258 (dot 256) it finds none
    /// at SCX 3.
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

    /// The order of the STAT events that share a dot, as far as rows resolve
    /// it:
    ///
    /// 1. the LYC compare, and a mode-0 rise;
    /// 2. a single-speed CGB FF41 write taking effect, two dots after its
    ///    sample (`docs/hardware-state/line-start-timeline.md`, D3);
    /// 3. line 0's OAM rise and line 144's mode-1 rise.
    ///
    /// Step 1 before 2: `m0enable/disable_2` [cgb04c] (STAT=`00` sampled two
    /// dots before the mode-0 rise does not stop it) and
    /// `lycEnable/lyc153_late_m1disable_2` (the LYC rise still finds the
    /// VBlank source the write removes). Step 2 before 3:
    /// `m2enable/disable_ly0_1` and `m1/m1irq_disable_1` [cgb04c] (the same
    /// write, the same two dots ahead, does stop line 0's OAM rise and line
    /// 144's mode-1 rise). No row puts another rise in step 3.
    ///
    /// A DMG write takes effect on its sample and a double-speed CGB one
    /// between two dots (D3), so neither shares a dot's order: the DMG
    /// write follows all of its dot's events
    /// (`m2enable/disable_ly0_1` [dmg08] fires), and
    /// `miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_{1,2}`
    /// (an LYC enable sampled at `p = 0` meets line 0's mode-1 source, one
    /// at 2 does not) put the double-speed one ahead of them.
    ///
    /// Whether this dot has a step-3 rise.
    pub(super) fn mode_rise_follows_write(&self) -> bool {
        self.dot == line_clock::LINE_IRQ_DOT && matches!(self.line, 0 | 144)
    }

    /// Line 144, `p (3, 4]`: the compare that ends line 143's match, taken
    /// ahead of the dot's mode-1 rise. Called with `eng_mfi_prev` still the
    /// dot before's source.
    ///
    /// With only the LYC and mode-1 sources enabled, mode 1 is then an edge
    /// (`m1/m1irq_m2enable_lyc_3`: STAT=`50` with LYC=143 raises the flag),
    /// while a write two dots earlier still finds the match holding the
    /// line: `m1irq_m2enable_lyc_2` [dmg08] (STAT `50` to `70` sampled at
    /// `p = 2` raises nothing, there or at the mode-1 start) and
    /// `m1/lyc143_late_m0enable_lycdisable_ds_1` (STAT `40` to `08` sampled
    /// at `p = 1`, landing between the dots before this one: no flag). The
    /// line's OAM source is up until mode 1 starts
    /// ([`Self::line_144_oam_bridge`]).
    pub(super) fn line_144_compare(&mut self) {
        self.lyc_interrupt_line = self.derived_lyc_compare() == Some(self.lyc);
        if self.eng_stat & STAT_SRC_OAM == 0
            && !StatUpdate::level(self.eng_mfi_prev, self.eng_stat, self.lyc_interrupt_line)
        {
            self.stat_update.force_level(false);
        }
    }

    /// STAT reads mode 2 or 3 on this visible line.
    pub(super) fn scanning_or_drawing(&self) -> bool {
        if !self.derived() {
            return self.vis_mode() >= 2;
        }
        let mode = if self.glitch_line {
            (self.dot < line_clock::LCD_ON_MODE3_DOT).then_some(0)
        } else {
            line_clock::line_start_mode(self.model.is_cgb(), self.line, self.dot)
        };
        mode.map_or(!self.line_render_done, |m| m == 2)
    }

    /// The FF41 LYC flag with the LCD on.
    fn derived_lyc_flag(&self) -> bool {
        if self.glitch_line {
            self.lyc == 0
        } else {
            line_clock::lyc_flag(self.ly_late(), self.line, self.dot) == Some(self.lyc)
        }
    }

    /// The comparator's result as the LCD goes off; `Ppu::write_lcdc` asks
    /// before it resets the scan position.
    pub(super) fn derived_lcd_off_match(&self) -> bool {
        self.derived_lyc_flag()
    }

    /// The LCD went off: the mode sources are gone and the comparator stops
    /// on `held`, which FF41 keeps showing and the STAT line keeps seeing
    /// (mooneye `stat_lyc_onoff` rounds 1 and 2;
    /// `enable_display/disable_display_regs_{1,2,3}`;
    /// `lycEnable/lcdoff_lycirqen_{1,3}`).
    pub(super) fn derived_lcd_off(&mut self, held: bool) {
        self.lyc_interrupt_line = held;
        self.eng_stat = self.stat_en;
        self.eng_stat_pending = None;
        self.stat_update.force_level(StatUpdate::level(
            MODE_FOR_INTERRUPT_NONE,
            self.stat_en,
            held,
        ));
    }

    /// The LCD came on: the comparator restarts against LY 0 in the
    /// enabling M-cycle, and a match that was not held is a rise
    /// (`enable_display/lcdcenable_lyc0irq_1`: `E2`; `lcdcenable_lyc0irq_2`,
    /// a match held from before the LCD went off: `E0`; mooneye
    /// `stat_lyc_onoff` rounds 2-4).
    pub(super) fn derived_lcd_on(&mut self) {
        self.lyc_interrupt_line = self.lyc == 0;
        // No mode source until the line's mode 3.
        self.mode_for_interrupt = MODE_FOR_INTERRUPT_NONE;
        if self.stat_update.update(
            MODE_FOR_INTERRUPT_NONE,
            self.eng_stat,
            self.lyc_interrupt_line,
        ) {
            self.pending_if |= IF_STAT;
        }
    }
}

#[cfg(test)]
#[path = "stat_write_tests.rs"]
mod tests;
