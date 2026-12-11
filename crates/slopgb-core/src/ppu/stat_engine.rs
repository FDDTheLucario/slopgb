// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The STAT interrupt: one line and one flag (`docs/rederivation/stat-irq.md`,
//! Specification).
//!
//! The line is the OR of four (enable, source) pairs, and IF bit 1 is a
//! flip-flop clocked by the line's rising edge: a source that comes up while
//! another already holds the line sets nothing (Pan Docs
//! `Interrupt_Sources.md`, "STAT blocking"; mooneye `stat_irq_blocking`).
//! DMG-CPU B schematics, page 21 (the and-or-invert gate forming INT_STAT
//! from the four pairs) and page 2 (IF bit 1 clocked by INT_STAT).
//!
//! The sources are line-clock signals, not decodes of the FF41 mode bits:
//!
//! - the line-start pulse, up for the first 4 dots of every line but the
//!   LCD-on line;
//! - the vblank latch, which changes on dot 2 of lines 144 and 0 (the
//!   "vblank edge");
//! - **OAM** = pulse AND NOT vblank latch: dots 0-3 of lines 1-143, dots 0-1
//!   of line 144, dots 2-3 of line 0, never on lines 145-153;
//! - **mode 1** = the vblank latch;
//! - **mode 0** = the pixel counter at its end value (`irq_done`, from
//!   `Ppu::rise_projection`), held into the next line until its dot 2 (dot 1
//!   in double speed) and cut by the vblank edge after line 143; on the DMG
//!   down while objects matched at that value wait for their fetch;
//! - **LYC** = the LY == LYC comparator registered on the line clock, every
//!   fourth dot.
//!
//! The events of one dot run in a fixed order ([`Ppu::stat_dot_events`]); a
//! step that changes several sources changes the line once.
//!
//! Callers: `Ppu::tick` (the per-dot driver), `ppu/stat_write.rs` (FF41 / FF45 / LCD on-off
//! writes placed on the line), `ppu/line_clock.rs` (the LYC register with the
//! LCD off), `ppu/stat_irq.rs` (HALT's entry peek) and `ppu/state.rs`
//! (save states).

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The STAT interrupt line's state. Every source but the LYC register and
/// the mode-0 source's hold is a function of the line clock.
#[derive(Clone, Default)]
pub(crate) struct StatEngine {
    /// The four enables (FF41 bits 3-6) the line sees.
    enables: u8,
    /// A CGB FF41 write made with the LCD on, landing on the next dot.
    landing: Option<u8>,
    /// The LYC register: LY == LYC as the line clock last took it.
    lyc: bool,
    /// The mode-0 source.
    mode0: bool,
    /// The line's level after its last change.
    high: bool,
}

impl Ppu {
    /// The first dot of a line on which the previous line's mode-0 source is
    /// down: single speed dot 2, before the LYC register; double speed dot 1.
    ///
    /// Single speed: an HBlank enable landing on dot 1 still fires
    /// (`m0enable/late_enable_lcdoffset1_1`), one landing on dot 2 does not
    /// (`late_enable_2` [cgb04c]), and a match the register takes on dot 2
    /// is an edge under STAT=`48` (`lcdirq_precedence/lycirq_ly44_lcdstat48`
    /// [dmg08, cgb04c]). Double speed: landing on dot 0 fires
    /// (`late_enable_ds_lcdoffset1_1`), on dot 1 not (`late_enable_ds_2`).
    fn mode0_fall_dot(&self) -> u16 {
        line_clock::LINE_IRQ_DOT - u16::from(self.ds)
    }

    /// The vblank latch on this dot, before (`edge_done` false) or after the
    /// vblank edge of dot 2. It takes "LY >= 144" half a line-clock period
    /// after the line-start pulse rises, so it changes on dot 2 of lines 144
    /// and 0 only. Constant 3: line 144, a CGB OAM enable landing on dot 1
    /// still meets the pulse (`m1/ly143_late_m2enable_ds_1`) and one on dot
    /// 2 does not (`ly143_late_m2enable_2` [cgb04c]); line 0, an enable
    /// landing on dot 1 still meets mode 1 (`m1/m1irq_late_enable_ds_1`),
    /// one on dot 2 does not (`m1irq_late_enable_2` [cgb04c]).
    fn vblank_latch(&self, edge_done: bool) -> bool {
        let edge = self.dot > line_clock::LINE_IRQ_DOT
            || (self.dot == line_clock::LINE_IRQ_DOT && edge_done);
        match self.line {
            144 => edge,
            145..=153 => true,
            0 => !self.glitch_line && !edge,
            _ => false,
        }
    }

    /// The sources up now, as their FF41 enable bits, with the vblank latch
    /// `vblank`. No source but the LYC register exists with the LCD off.
    fn stat_sources(&self, vblank: bool) -> u8 {
        let e = &self.stat_engine;
        let mut up = if e.lyc { STAT_SRC_LYC } else { 0 };
        if !self.enabled {
            return up;
        }
        // The line-start pulse: up for 4 dots from the line clock's edge.
        // Constants 1 and 2: an OAM interrupt is read at dot 0
        // (`m2int_m2irq/m2int_m2irq_2` [dmg08, cgb04c]) and not at dot -1
        // (`lcd_offset/offset1_lyc99int_m2irq_count_1`); an OAM enable landing
        // on dot 3 fires (`m2enable/late_enable_lcdoffset3_1`), one on dot 4
        // does not (`late_enable_lcdoffset2_2`).
        let pulse = !self.glitch_line && self.dot < 4;
        if pulse && !vblank {
            up |= STAT_SRC_OAM;
        }
        if vblank {
            up |= STAT_SRC_VBLANK;
        }
        if e.mode0 && !self.mode0_held_by_objects() {
            up |= STAT_SRC_HBLANK;
        }
        up
    }

    /// DMG: objects matched on the last pixel position (X = 167) hold the
    /// mode-0 source down until their fetches end, where FF41 leaves mode 3.
    /// DMG-CPU B page 21: the source is the pixel counter at its end AND NOT
    /// an object match there (`WODU`, then `TARU`). The flag still sets on the
    /// counter's arrival ([`Self::stat_dot_events`], step 2:
    /// `sprites/10spritesPrLine_10xposA7_m0irq_{1,2}` [dmg08]). The CGB keeps
    /// the source up through those fetches: `m0enable/enable_wxA6_2x_spxA7_{1,2}`
    /// and `_ds_{2,3,4}` [cgb04c] land STAT = `08` after the rise and read the
    /// flag set while FF41 still reads mode 3. The die (a DMG's) does not show
    /// why the CGB differs: that side is not derived.
    fn mode0_held_by_objects(&self) -> bool {
        let r = &self.render;
        !self.model.is_cgb()
            && r.active
            && !self.m0_src
            && self.obj_fetch_enabled()
            && r.sprites[..usize::from(r.n_sprites)]
                .iter()
                .any(|s| s.x == 167)
    }

    /// The sources at rest, after every event of the current dot.
    fn stat_sources_now(&self) -> u8 {
        self.stat_sources(self.vblank_latch(true))
    }

    /// Bring the line to the level the sources `up` give under the enables;
    /// a 0 to 1 change raises `IF_STAT`.
    fn stat_line_to(&mut self, up: u8) {
        let e = &mut self.stat_engine;
        let high = up & e.enables != 0;
        let edge = high && !e.high;
        e.high = high;
        if edge {
            self.pending_if |= IF_STAT;
        }
    }

    /// The LYC register takes `LY == LYC` on this dot: dots `2 mod 4`, the
    /// line clock's phase (constant 9: on dots `1 mod 4` every
    /// `lcd_offset/offset{1,2,3}_lyc*` row departs, on every dot
    /// `lycEnable/late_ff45_enable_1` [cgb04c] does). The line clock is a PPU
    /// signal (DMG-CPU B page 21, `ROPO` on `TALU`) that CPU double speed
    /// does not change, so the cadence holds at both speeds: the one
    /// double-speed ROM that tells a per-dot register apart,
    /// `m0enable/lycdisable_ff45_ds_2_xout0`, expects the cadence's `0`
    /// (no capture; its captured neighbours fit both). Where the comparator
    /// holds (`Ppu::derived_lyc_compare`), it keeps its value.
    fn take_lyc(&mut self) -> bool {
        if self.dot % 4 != line_clock::LINE_IRQ_DOT {
            return false;
        }
        let Some(ly) = self.derived_lyc_compare() else {
            return false;
        };
        let m = ly == self.lyc;
        std::mem::replace(&mut self.stat_engine.lyc, m) != m
    }

    /// Called once per dot from `Ppu::tick`, after the render step of that
    /// dot and with the LCD on: the dot's STAT events in order, each a step
    /// of the line.
    ///
    /// 1. The line clock: the OAM pulse's edges, then the mode-0 source's
    ///    fall at a line start, then the DMG LYC register.
    /// 2. The mode-0 rise.
    /// 3. The CGB LYC register.
    /// 4. (An FF0F write landing: the interconnect's.)
    /// 5. The vblank edge, in one step with a single-speed CGB FF41 write
    ///    landing on this dot.
    /// 6. A double-speed CGB FF41 write landing.
    ///
    /// The DMG FF41 write lands after all of them, at the write itself.
    /// Constant 11 orders the two registers around the mode-0 rise: LYC=`FF`
    /// taken on the SCX-0 rise's dot leaves a gap on DMG
    /// (`m0enable/lycdisable_ff45_3` [dmg08], `out2`) and none on CGB
    /// (`lycdisable_ff45_2` [cgb04c], `out0`). Constant 5 puts the
    /// single-speed CGB write in one step with the vblank edge
    /// (`m2enable/late_m1disable_ly0_2`, `disable_ly0_1` [cgb04c]); constant 6
    /// the double-speed one after it
    /// (`miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2`).
    pub(super) fn stat_dot_events(&mut self) {
        let cgb = self.model.is_cgb();
        let before_edge = self.vblank_latch(false);
        // 1. The line clock.
        self.stat_line_to(self.stat_sources(before_edge));
        if (1..=143).contains(&self.line) && self.dot == self.mode0_fall_dot() {
            self.stat_engine.mode0 = false;
            self.stat_line_to(self.stat_sources(before_edge));
        }
        if !cgb && self.take_lyc() {
            self.stat_line_to(self.stat_sources(before_edge));
        }
        // 2. The mode-0 rise (and a stall re-armed after it, its fall). The
        // counter's arrival is up before an object match there settles.
        if self.line <= 143 && (self.line == 0 || self.dot >= self.mode0_fall_dot()) {
            let m0 = self.irq_done;
            if std::mem::replace(&mut self.stat_engine.mode0, m0) != m0 {
                let up = self.stat_sources(before_edge);
                if m0 {
                    self.stat_line_to(up | STAT_SRC_HBLANK);
                }
                self.stat_line_to(up);
            }
        }
        // 3. The CGB LYC register.
        if cgb && self.take_lyc() {
            self.stat_line_to(self.stat_sources(before_edge));
        }
        // 5. The vblank edge, with a single-speed CGB FF41 write.
        let vblank = self.vblank_latch(true);
        if vblank != before_edge && self.line == 144 {
            self.stat_engine.mode0 = false;
        }
        if !self.ds
            && let Some(data) = self.stat_engine.landing.take()
        {
            self.stat_engine.enables = data;
        }
        self.stat_line_to(self.stat_sources(vblank));
        // 6. A double-speed CGB FF41 write.
        if let Some(data) = self.stat_engine.landing.take() {
            self.stat_engine.enables = data;
            self.stat_line_to(self.stat_sources(vblank));
        }
    }

    /// An FF41 write's enables `data` landing on the line now. A DMG write
    /// first has every source enabled for an instant: the flag sets if any
    /// source is up and the old enables did not hold the line (Pan Docs
    /// `STAT.md`, "Spurious STAT interrupts"; constant 15: gbmicrotest
    /// `stat_write_glitch_*`, `lycEnable/lcdoff_lycirqen_4` `E2` on dmg08 and
    /// `E0` on cgb04c). Leaving that instant never raises it.
    pub(super) fn land_stat_enables(&mut self, data: u8) {
        let up = self.stat_sources_now();
        if !self.model.is_cgb() && !self.stat_engine.high && up != 0 {
            self.pending_if |= IF_STAT;
            self.stat_engine.high = true;
        }
        self.stat_engine.enables = data;
        self.stat_line_to(up);
    }

    /// The LCD went off: the OAM, mode-1 and mode-0 sources drop, and the
    /// LYC register stops on `held` (`Ppu::derived_lcd_off`). No edge.
    pub(super) fn stat_lcd_off(&mut self, held: bool) {
        let e = &mut self.stat_engine;
        e.lyc = held;
        e.mode0 = false;
        e.landing = None;
        e.enables = self.stat_en;
        e.high = held && e.enables & STAT_SRC_LYC != 0;
    }

    /// The LCD came on: the enabling M-cycle compares LYC with 0, a rise
    /// only from "no match" (`Ppu::derived_lcd_on`).
    pub(super) fn stat_lcd_on(&mut self) {
        self.stat_engine.lyc = self.lyc == 0;
        self.stat_engine.mode0 = false;
        self.stat_line_to(self.stat_sources_now());
    }

    /// The FF41 enable bits (3-6) as the line currently sees them: `stat_en`
    /// except while a CGB write is on its way.
    #[cfg(test)]
    pub(super) fn stat_enables(&self) -> u8 {
        self.stat_engine.enables
    }

    /// Set the enables the line sees, taking effect on the next evaluation.
    /// Called with the LCD off.
    pub(super) fn set_stat_enables(&mut self, en: u8) {
        self.stat_engine.enables = en;
    }

    /// Stage a CGB FF41 write made with the LCD on: it lands on the next
    /// dot, single speed in one step with the vblank edge and double speed
    /// after it ([`Self::stat_dot_events`]). With the write's sample on dot
    /// `d` that is dot `d + 2` single speed, `d + 1` double speed (the
    /// interconnect's write borrows a dot in single speed). Constant 13: one
    /// dot earlier departs at `m0enable/disable_2`, `late_enable_2` [cgb04c];
    /// one later at `m0enable/disable_scx1_1`, `late_enable_lcdoffset1_1`.
    pub(super) fn stage_stat_write(&mut self, data: u8) {
        self.stat_engine.landing = Some(data);
    }

    /// Drop a staged FF41 write without landing it.
    pub(super) fn drop_staged_stat_write(&mut self) {
        self.stat_engine.landing = None;
    }

    /// The LYC register: the LY == LYC match the line clock last took.
    pub(super) fn lyc_latch(&self) -> bool {
        self.stat_engine.lyc
    }

    /// Set the LYC register.
    #[cfg(test)]
    pub(super) fn set_lyc_latch(&mut self, held: bool) {
        self.stat_engine.lyc = held;
    }

    /// The level of the STAT line now.
    #[cfg(test)]
    pub(super) fn stat_line_high(&self) -> bool {
        self.stat_engine.high
    }

    /// Set the level of the line without an edge.
    #[cfg(test)]
    pub(super) fn force_stat_line(&mut self, level: bool) {
        self.stat_engine.high = level;
    }

    /// Save-state hole in [`Self::write_state`], after `stat_en` and before
    /// `scy`: the enables and a CGB write on its way.
    pub(super) fn write_stat_enables_state(&self, w: &mut Writer) {
        w.u8(self.stat_engine.enables);
        w.write_opt(&self.stat_engine.landing, |w, &v| w.u8(v));
    }

    /// Reads what [`Self::write_stat_enables_state`] wrote, for every stream
    /// version the loader accepts, retired slots of older versions included
    /// (`docs/rederivation/stat-irq.md`, "Frozen save-state layouts", span A).
    ///
    /// v2-v41 hold the same enables and write. The write's payload: v42 the
    /// value; v36-v41 the value and the dots elapsed (0 at every instruction
    /// boundary: it lands on the next dot); v2-v35 the value it lands first,
    /// the final value, the level and mode source at the write and the dots
    /// elapsed. After it, v36-v41 hold a retired mode byte; v2-v35 from v5 a
    /// DMG write on line 153, a mode byte, a double-speed drop marker and
    /// seven retired bytes. v1 has no slot: nothing is on its way. With
    /// nothing on its way the enables are `stat_en`, as here, whatever an
    /// older stream stored.
    pub(super) fn read_stat_enables_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let e = &mut self.stat_engine;
        e.landing = None;
        e.enables = self.stat_en;
        let version = r.version();
        if version < 2 {
            return Ok(());
        }
        e.enables = r.u8()?;
        e.landing = r.read_opt(|r| {
            let first = r.u8()?;
            match version {
                42.. => Ok(first),
                36..=41 => r.skip(1).map(|()| first),
                // The derived clock (v26-v35) stored the written value twice.
                26..=35 => r.skip(4).map(|()| first),
                // The earlier clock (v2-v25) landed the mode-source bits
                // first with the old LYC enable, then the whole value; one
                // landing here takes the whole value.
                _ => {
                    let last = r.u8()?;
                    r.skip(3).map(|()| last)
                }
            }
        })?;
        if version < 42 && e.landing.is_none() {
            e.enables = self.stat_en;
        }
        match version {
            42.. => {}
            36..=41 => r.skip(1)?,
            _ => {
                if version >= 5 {
                    // A DMG write on line 153 that the earlier clock landed
                    // two half-dots late (value, half-dots left). A DMG write
                    // lands on its own sample here, so FF41 and the line take
                    // it now and the delay has no counterpart.
                    let line_153 = r.read_opt(|r| {
                        let v = r.u8()?;
                        r.skip(1).map(|()| v & STAT_SRC_ALL)
                    })?;
                    if let Some(v) = line_153 {
                        self.stat_en = v;
                        self.stat_engine.enables = v;
                    }
                }
                r.skip(1)?;
                // The line (`u8`) and dot (`u16`) of the last double-speed
                // write that dropped the LYC enable: a record of a past write
                // for the earlier clock. This engine's line depends only on
                // the enables, a write on its way and the sources, so it is
                // dropped.
                r.read_opt(|r| r.skip(3))?;
                r.skip(7)?;
            }
        }
        Ok(())
    }

    /// Save-state hole in [`Self::write_state`], after `m0_src`: the line's
    /// level, the LYC register and the mode-0 source.
    pub(super) fn write_stat_line_state(&self, w: &mut Writer) {
        w.bool(self.stat_engine.high);
        w.bool(self.stat_engine.lyc);
        w.bool(self.stat_engine.mode0);
    }

    /// Reads what [`Self::write_stat_line_state`] wrote, for every stream
    /// version the loader accepts, retired slots of older versions after
    /// `m0_src` included.
    ///
    /// v36-v41: a retired mode byte, the earlier engine's level (dropped)
    /// and the LYC register. v2-v35: two retired bytes, the level and the
    /// LYC register (v2-v5: two more retired bytes); the register is kept
    /// only from a v29-v35 stream saved with the LCD off, where it is the
    /// stopped comparator FF41 bit 2 reads (v1-v28 held it low and restore
    /// it through `Ppu::derived_lcd_off`). What an older stream lacks,
    /// [`Self::stat_state_from_older`] derives once the PPU is read.
    pub(super) fn read_stat_line_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let e = &mut self.stat_engine;
        match r.version() {
            42.. => {
                e.high = r.bool()?;
                e.lyc = r.bool()?;
                e.mode0 = r.bool()?;
            }
            36..=41 => {
                r.skip(2)?;
                e.lyc = r.bool()?;
            }
            29..=35 => {
                r.skip(3)?;
                let lyc = r.bool()?;
                if !self.enabled {
                    e.lyc = lyc;
                }
            }
            6..=28 => r.skip(4)?,
            2..=5 => r.skip(6)?,
            _ => {}
        }
        Ok(())
    }

    /// The engine state a stream older than v42 lacks, from the PPU it
    /// loaded: the mode-0 source from the line clock and the render's
    /// IRQ-side flag; before v36, with the LCD on, the LYC register as
    /// FF41's flag; and the level, a function of the sources and the
    /// enables. The stored level of v36-v41 is the earlier engine's, low
    /// where the sources here are up and enabled: dots 0-1 of lines 1-143
    /// with HBlank alone (the mode-0 source held into the line), line 144's
    /// dots 0-1 with OAM alone, and the end of line 0 with HBlank alone
    /// (`oracle_stat_irq_save_state_line_start`). Kept, it would raise IF
    /// bit 1 on the first dot after the load.
    pub(super) fn stat_state_from_older(&mut self, version: u16) {
        self.stat_engine.mode0 = self.enabled
            && match self.line {
                0 => self.irq_done,
                1..=143 => self.dot < self.mode0_fall_dot() || self.irq_done,
                144 => self.dot < line_clock::LINE_IRQ_DOT,
                _ => false,
            };
        if version < 36 && self.enabled {
            self.stat_engine.lyc = self.derived_lcd_off_match();
        }
        self.stat_engine.high = self.stat_sources_now() & self.stat_engine.enables != 0;
    }
}

#[cfg(test)]
#[path = "stat_engine_tests.rs"]
mod tests;
