// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! CGB VRAM DMA (FF51-FF55: HBlank and general-purpose), being re-derived
//! (docs/rederivation/vram-dma.md). Only the entry points the rest of the
//! emulator calls remain; each says when it is called and what the caller
//! does with the answer. The PPU keeps no VRAM-DMA query: the HBlank level
//! the engine watches and the arm and halt windows are part of the
//! rederivation, built from the PPU's own timeline accessors. A block
//! writes VRAM through `Ppu::vram_write_raw` and reads its source the way
//! the CPU's bus would; each M-cycle it steals hands the bytes it moved to
//! `Interconnect::oam_dma_bus_capture`, which a running OAM DMA latches.

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The CGB VRAM DMA engine's state: registers, arming, requests and the
/// HALT/STOP bookkeeping. Defined by the rederivation.
#[derive(Clone, Default)]
pub(super) struct VramDma {}

impl Interconnect {
    /// Service any flagged VRAM-DMA request: the block stalls the CPU
    /// between two of its M-cycles. Called by `Bus::run_dma`, which the CPU
    /// calls after every opcode fetch and at the halt wake (after
    /// [`Self::vram_dma_unhalt`], before any dispatch). Takes no time itself;
    /// the stolen M-cycles are `tick_machine` calls made inside. Copies each
    /// stolen M-cycle's bytes into VRAM and, after that M-cycle's
    /// `tick_machine`, hands its (source address, byte) pairs in order to
    /// [`Self::oam_dma_bus_capture`], which a running OAM DMA latches.
    /// Does nothing while the CPU's interrupt dispatch is in progress
    /// ([`Self::vram_dma_set_dispatching`]) or when nothing is flagged.
    pub(super) fn service_vram_dma(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// The running CPU's interrupt dispatch sequence started (`true`) or
    /// finished (`false`). Called by `Bus::set_dispatching` from the
    /// dispatch routine; takes no time. A block flagged while the dispatch
    /// pushes PC waits for the handler's first opcode fetch. The halt-wake
    /// dispatch is not wrapped.
    pub(super) fn vram_dma_set_dispatching(&mut self, _on: bool) {
        todo!("rederive: vram-dma")
    }

    /// Whether the stolen byte-copy M-cycles of a block are being ticked
    /// (not the trailing one). Asked by the OAM DMA controller in each
    /// M-cycle a transfer counts: from [`Self::oam_dma_tick`] at the head of
    /// the machine M-cycle, and from [`Self::oam_dma_wake`] at a HALT or STOP
    /// wake. While true the controller does not read its source;
    /// [`Self::oam_dma_bus_capture`] supplies the byte instead.
    pub(super) fn vram_dma_has_bus(&self) -> bool {
        todo!("rederive: vram-dma")
    }

    /// FF55 as a CPU or debugger read sees it (CGB mode only). Called by
    /// `io_read`, which is `&self`: it must not change state. The caller
    /// returns the byte as the register's value.
    pub(super) fn vram_dma_read_ff55(&self) -> u8 {
        todo!("rederive: vram-dma")
    }

    /// A write of `value` to FF51-FF55 (`addr`), CGB mode only. Called by
    /// `io_write` inside the write's own M-cycle. FF55 may start a general
    /// transfer, arm or cancel an HBlank one, or request a block at once;
    /// the block itself is served later by [`Self::service_vram_dma`].
    pub(super) fn vram_dma_write(&mut self, _addr: u16, _value: u8) {
        todo!("rederive: vram-dma")
    }

    /// An FF40 write changed the LCD from `was_on` to `now_on`. Called by
    /// `io_write` after `Ppu::write` has applied the write, so
    /// `Ppu::lcd_enabled` already reports the new state. Called for every
    /// FF40 write, changed or not.
    pub(super) fn vram_dma_lcd_change(&mut self, _was_on: bool, _now_on: bool) {
        todo!("rederive: vram-dma")
    }

    /// The head of a machine M-cycle. Called by `tick_machine` right after
    /// [`Self::oam_dma_tick`], before the cycle's PPU dots.
    pub(super) fn vram_dma_mcycle_head(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// The end of a machine M-cycle. Called by `tick_machine` after the
    /// cycle's PPU dots and before the APU, serial and joypad advance.
    pub(super) fn vram_dma_mcycle_tail(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// A PPU dot completed at CPU cc `cc` (1..=4) of the current M-cycle.
    /// Called by `fold_ppu_events` once per completed dot, after the dot's
    /// IF bits are folded, from `tick_machine` and from the speed-switch
    /// realignment dots. This is where the engine watches the PPU and
    /// flags a block request; the CPU services it.
    pub(super) fn vram_dma_hblank_level(&mut self, _cc: u8) {
        todo!("rederive: vram-dma")
    }

    /// The CPU core clock is being gated off by HALT or a deep STOP
    /// (`halted` false to true). Called by `set_cpu_halted` before the gate
    /// engages. Takes no time.
    pub(super) fn vram_dma_halt_enter(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// A HALT executed on a CGB model without holding because IE & IF was
    /// already pending (IME clear). Called by `Bus::pending_halt_entry`
    /// when it reports a wake; takes no time. The CPU's prefetch M-cycle
    /// that follows ticks with the clock still running.
    pub(super) fn vram_dma_halt_not_taken(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// The core clock restarted. Called with `halt_wake` true by
    /// `set_cpu_halted` when a HALT or deep STOP wakes (after the OAM DMA
    /// controller's catch-up), and with `halt_wake` false by `stop_impl` when
    /// the speed-switch pause ends (after the gate is released). A block the
    /// halted period deferred or the wake lands on is flagged here for the
    /// CPU's next [`Self::service_vram_dma`]; the CPU calls that right after
    /// the wake. The two exits do not share their window.
    pub(super) fn vram_dma_unhalt(&mut self, _halt_wake: bool) {
        todo!("rederive: vram-dma")
    }

    /// Whether the halt about to end took a block request in the M-cycle
    /// after the HALT opcode (its prefetch). Called by
    /// `Bus::halt_prefetch_held`, asked before `set_halted(false)`; the CPU
    /// then runs the prefetched byte as read, with PC still on it, and the
    /// opcode fetch that follows reads the same address again. Takes no time.
    pub(super) fn vram_dma_halt_prefetch_held(&mut self) -> bool {
        todo!("rederive: vram-dma")
    }

    /// The operand byte of the STOP just performed, if a block request met
    /// the operand's M-cycle so the byte runs as an opcode instead of being
    /// skipped. Called by `Bus::stop_operand_kept` right after `stop`
    /// returns; one-shot, takes no time.
    pub(super) fn vram_dma_stop_operand_kept(&mut self) -> Option<u8> {
        todo!("rederive: vram-dma")
    }

    /// STOP is executing. Called first in `stop_impl`, before any of its
    /// cycles: the engine records the VRAM-DMA situation at the STOP.
    pub(super) fn vram_dma_stop_begin(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// STOP's operand M-cycle has just been read (`operand`) at the old
    /// speed. Called by `stop_operand_cycle` after its `tick_machine`, only
    /// when no interrupt is pending. `switching` is a KEY1 speed switch,
    /// `entering_ds` one into double speed. A block request this cycle
    /// flagged and the switch keeps is remembered, and the operand with it
    /// ([`Self::vram_dma_stop_operand_kept`]).
    pub(super) fn vram_dma_stop_operand(
        &mut self,
        _operand: u8,
        _switching: bool,
        _entering_ds: bool,
    ) {
        todo!("rederive: vram-dma")
    }

    /// STOP with no speed switch: a deep stop. Called by `stop_impl` just
    /// before it returns false; the CPU's stop idle then gates the core clock
    /// through `set_halted`.
    pub(super) fn vram_dma_stop_unswitched(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// A speed switch taken with IE & IF pending: no pause. Called by
    /// `stop_impl` just before it returns true.
    pub(super) fn vram_dma_stop_no_pause(&mut self) {
        todo!("rederive: vram-dma")
    }

    /// The speed-switch pause is about to start. Called by `stop_impl` after
    /// the core clock gate is engaged, the one internal M-cycle ticked and
    /// the new speed applied (`entering_ds` as above), before the pause's
    /// M-cycles. A block request the switch kept may be served inside the
    /// pause, which counts toward it; the pause's own `tick_machine` calls
    /// follow.
    pub(super) fn vram_dma_stop_pause(&mut self, _entering_ds: bool) {
        todo!("rederive: vram-dma")
    }

    /// The VRAM-DMA portion of the interconnect's save-state stream, between
    /// the OAM DMA portion (which ends with the CGB C extra OAM bytes) and
    /// the RP byte (FF56): whatever state the VRAM DMA rederivation keeps.
    pub(super) fn write_vram_dma_state(&self, _w: &mut Writer) {
        todo!("rederive: vram-dma state")
    }

    /// Reads what [`Self::write_vram_dma_state`] writes, for every stream
    /// version that loads.
    pub(super) fn read_vram_dma_state(&mut self, _r: &mut Reader<'_>) -> Result<(), StateError> {
        todo!("rederive: vram-dma state")
    }

    /// The VRAM-DMA part of the HALT latch group in the interconnect's
    /// stream, after the HALT-entry IF latch (and, before v36, its retired
    /// bytes) and before the STOP DIV-reset countdown.
    pub(super) fn write_vram_dma_halt_state(&self, _w: &mut Writer) {
        todo!("rederive: vram-dma state")
    }

    /// Reads what [`Self::write_vram_dma_halt_state`] writes. `current` is
    /// false for streams older than v26, whose bytes in that slot held other
    /// state: they are consumed and the fresh machine's value stays.
    pub(super) fn read_vram_dma_halt_state(
        &mut self,
        _r: &mut Reader<'_>,
        _current: bool,
    ) -> Result<(), StateError> {
        todo!("rederive: vram-dma state")
    }
}
