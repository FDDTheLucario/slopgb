// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The STAT interrupt line: boundary of the mechanism the rederivation
//! defines (`docs/rederivation/stat-irq.md`). The line is the OR of the
//! enabled sources that are up, and IF bit 1 is set on its 0 to 1 edge.
//! Everything below is called from outside it and panics until implemented.
//!
//! Callers: `Ppu::tick` (the per-dot driver), the FF0F read in
//! `interconnect/bus.rs`, `ppu/stat_write.rs` (FF41 / FF45 / LCD on-off
//! writes placed on the line), `ppu/line_clock.rs` (two reads of the enables
//! and the LYC latch), `ppu/stat_irq.rs` (the halt-wake peeks) and
//! `ppu/state.rs` (save states).
//!
//! A "mode source" argument names the one mode source the line selects at an
//! instant: 0 HBlank, 1 VBlank, 2 OAM, [`NO_MODE_SOURCE`] none.

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The STAT interrupt line's state. Defined by the rederivation.
#[derive(Clone, Default)]
pub(crate) struct StatEngine {}

/// The mode-source argument value that selects no mode source: only the LYC
/// source can hold the line then.
pub(super) const NO_MODE_SOURCE: u8 = 0xFF;

impl Ppu {
    /// Called once per dot from `Ppu::tick`, after the render step of that
    /// dot and with the LCD on. Brings the line to the level this dot's
    /// sources and enables give, ORs `IF_STAT` into `pending_if` on a 0 to 1
    /// edge, lands a staged CGB FF41 write (see [`Self::stage_stat_write`])
    /// at its instant, and sets the halt tags `stat_halt_late` / `m0_rise`
    /// that `stat_irq.rs` and the interconnect drain.
    pub(super) fn stat_update_tick(&mut self) {
        todo!("rederive: stat-irq")
    }

    /// Called from the CPU's FF0F read (`interconnect/bus.rs`) after the raw
    /// read. The bus ORs the returned bits (0 or `IF_STAT`) into the value
    /// the CPU sees, without changing IF: a STAT rise the read's instant
    /// already has to see. 0 when the raw read needs no help.
    pub(crate) fn ff0f_stat_peek(&self) -> u8 {
        todo!("rederive: stat-irq")
    }

    /// The FF41 enable bits (3-6) as the line currently sees them: `stat_en`
    /// except while a staged CGB write is on its way. Read by
    /// `line_clock::line_144_oam_bridge`, `stat_write.rs` and the halt-wake
    /// peeks.
    pub(super) fn stat_enables(&self) -> u8 {
        todo!("rederive: stat-irq")
    }

    /// Set the enables the line sees, taking effect on the next evaluation.
    /// Called by `stat_write.rs` when a write lands and when the LCD goes
    /// off (with `stat_en`).
    pub(super) fn set_stat_enables(&mut self, _en: u8) {
        todo!("rederive: stat-irq")
    }

    /// Stage a CGB FF41 write made with the LCD on. The enables take effect
    /// on the line some dots later (`docs/hardware-state/line-start-timeline.md`,
    /// D3); [`Self::stat_update_tick`] lands it. Called by
    /// `stat_write::derived_stat_write`.
    pub(super) fn stage_stat_write(&mut self, _data: u8) {
        todo!("rederive: stat-irq")
    }

    /// Drop a staged FF41 write without landing it. Called when the LCD goes
    /// off (`stat_write::derived_lcd_off`, `Ppu::tick` with the LCD off).
    pub(super) fn drop_staged_stat_write(&mut self) {
        todo!("rederive: stat-irq")
    }

    /// The LYC source as a held latch: the LY == LYC match the line last
    /// compared, kept while the comparator holds its result. Read by
    /// `line_clock::line_144_oam_bridge`, `line_clock::derived_lcd_on_stat`
    /// (FF41 with the LCD off: the match the comparator stopped on) and
    /// `stat_write.rs`.
    pub(super) fn lyc_latch(&self) -> bool {
        todo!("rederive: stat-irq")
    }

    /// Set the LYC latch. Called by `stat_write.rs` where the comparator
    /// stops (LCD off), restarts (LCD on) and takes line 144's compare.
    pub(super) fn set_lyc_latch(&mut self, _held: bool) {
        todo!("rederive: stat-irq")
    }

    /// The mode source the line selects now (0, 1, 2 or [`NO_MODE_SOURCE`]).
    /// Called by `stat_write::derived_stat_write` to meet a DMG write with
    /// the sources up at its instant.
    pub(super) fn stat_mode_source(&self) -> u8 {
        todo!("rederive: stat-irq")
    }

    /// The mode source of the previous dot's evaluation. Called by
    /// `stat_write::line_144_compare`.
    pub(super) fn prev_stat_mode_source(&self) -> u8 {
        todo!("rederive: stat-irq")
    }

    /// Select no mode source from now until the line's first mode source
    /// comes up. Called by `stat_write::derived_lcd_on`.
    pub(super) fn clear_stat_mode_source(&mut self) {
        todo!("rederive: stat-irq")
    }

    /// The level of the STAT line now. Called by `stat_write.rs` to decide
    /// whether a write's source finds the line already high (blocked).
    pub(super) fn stat_line_high(&self) -> bool {
        todo!("rederive: stat-irq")
    }

    /// Set the level of the line without an edge: no IF bit is raised for a
    /// 0 to 1 change made here. Called by `stat_write.rs` after it has
    /// decided the write's own edge.
    pub(super) fn force_stat_line(&mut self, _level: bool) {
        todo!("rederive: stat-irq")
    }

    /// The level the line would hold for a mode source, the enables `en` and
    /// a LYC match, without touching state. Called by `stat_write.rs`.
    pub(super) fn stat_level(_mode: u8, _en: u8, _lyc_match: bool) -> bool {
        todo!("rederive: stat-irq")
    }

    /// Recompute the line for those inputs and report whether it went 0 to
    /// 1 (the caller raises `IF_STAT`); a source joining a line already high
    /// reports false. Called by `stat_write::derived_lcd_on`.
    pub(super) fn stat_edge(&mut self, _mode: u8, _en: u8, _lyc_match: bool) -> bool {
        todo!("rederive: stat-irq")
    }

    /// Save-state hole in [`Self::write_state`]: the engine's enables view,
    /// its staged FF41 write and the previous-dot mode source. Written after
    /// `stat_en` and before `scy`.
    pub(super) fn write_stat_enables_state(&self, _w: &mut Writer) {
        todo!("rederive: stat-irq state")
    }

    /// Reads what [`Self::write_stat_enables_state`] wrote, for every stream
    /// version the loader accepts, retired slots of older versions included.
    /// A stream too old to carry it leaves the enables view equal to
    /// `stat_en`.
    pub(super) fn read_stat_enables_state(
        &mut self,
        _r: &mut Reader<'_>,
    ) -> Result<(), StateError> {
        todo!("rederive: stat-irq state")
    }

    /// Save-state hole in [`Self::write_state`]: the mode source, the line
    /// level and the LYC latch. Written after `m0_src` and before `m0_rise`.
    pub(super) fn write_stat_line_state(&self, _w: &mut Writer) {
        todo!("rederive: stat-irq state")
    }

    /// Reads what [`Self::write_stat_line_state`] wrote, for every stream
    /// version the loader accepts, retired slots of older versions between
    /// `m0_src` and `m0_rise` included.
    pub(super) fn read_stat_line_state(&mut self, _r: &mut Reader<'_>) -> Result<(), StateError> {
        todo!("rederive: stat-irq state")
    }
}
