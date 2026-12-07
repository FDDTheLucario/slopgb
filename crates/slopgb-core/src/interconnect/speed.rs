// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Interrupt acknowledge, HALT wake and entry, and STOP / CGB speed switch,
//! being re-derived (docs/rederivation/interrupts-halt-stop.md). Only the
//! entry points the rest of the emulator calls remain; each says when it is
//! called and what the caller does with the answer. The `Bus` trait impl
//! (`bus.rs`) and the per-M-cycle advance (`tick.rs`) call them; the CPU
//! side (`cpu/execute.rs`) drives the dispatch, the halt loop and the STOP
//! opcode through `Bus`.

use super::*;
use crate::state::{Reader, StateError, Writer};
use crate::timer::TimerTick;

/// The acknowledge, halt-wake, write-commit and speed-switch state the
/// interconnect carries between M-cycles. Defined by the rederivation.
#[derive(Clone, Default)]
pub(super) struct IrqHaltStop {}

impl Interconnect {
    /// The timer's result for this M-cycle. Called by `tick_machine` once
    /// per M-cycle, right after `Timer::tick` and before the OAM DMA step and
    /// the PPU dots. The caller has not touched IF with it: this ORs its
    /// bits into IF (as an acknowledge that just ran may require) and starts
    /// the M-cycle's interrupt bookkeeping.
    pub(super) fn irq_fold_timer(&mut self, _t: TimerTick) {
        todo!("rederive: interrupts-halt-stop")
    }

    /// The raw IF bits of a completed PPU dot. Called by `fold_ppu_events`
    /// once per completed PPU dot, with `cc` (1..=4) the CPU clock step of
    /// the M-cycle the dot belongs to, before that dot's HBlank-DMA trigger
    /// is evaluated. This ORs the bits into IF, as an acknowledge or a halted
    /// CPU's wake may require.
    pub(super) fn irq_fold_ppu(&mut self, _ppu_if: u8, _cc: u8) {
        todo!("rederive: interrupts-halt-stop")
    }

    /// The serial port's IF bits for this M-cycle. Called by `tick_machine`
    /// once per M-cycle, after the APU step; this ORs them into IF.
    pub(super) fn irq_fold_serial(&mut self, _iff: u8) {
        todo!("rederive: interrupts-halt-stop")
    }

    /// End of a machine M-cycle. Called by `tick_machine` last, after every
    /// peripheral has stepped: ends the M-cycle's bookkeeping and runs
    /// whatever the mechanism has scheduled for that boundary.
    pub(super) fn irq_mcycle_end(&mut self) {
        todo!("rederive: interrupts-halt-stop")
    }

    /// A CPU write to `addr` is being committed. Called by `Bus::write`
    /// after the cycle's `tick_machine` and before the write's exception and
    /// access checks, for every address. IF (FF0F) and STAT (FF41) writes
    /// commit at a fixed instant inside the write M-cycle: this advances
    /// whatever must run ahead of the write for that. PPU dots run ahead are
    /// repaid through [`Self::irq_write_lead_repays`].
    pub(super) fn irq_write_commit_lead(&mut self, _addr: u16) {
        todo!("rederive: interrupts-halt-stop")
    }

    /// Whether the PPU half-dots of CPU clock step `cc` (1..=4) of the
    /// M-cycle being ticked were already run by
    /// [`Self::irq_write_commit_lead`]. Called by `tick_machine` at the top
    /// of each of the four steps; `true` makes it skip that step's PPU
    /// half-dots.
    pub(super) fn irq_write_lead_repays(&mut self, _cc: u8) -> bool {
        todo!("rederive: interrupts-halt-stop")
    }

    /// The CPU core clock was gated (`halted`) or released. Called by
    /// `set_cpu_halted` when the gate changes, before the gate is applied.
    pub(super) fn irq_halt_gate_changed(&mut self, _halted: bool) {
        todo!("rederive: interrupts-halt-stop")
    }

    /// `Bus::pending_halt_wake_mid`: the halted CPU's wake sample, taken
    /// once per idle M-cycle after the cycle's fetch. Returns `IE & IF` as the
    /// wake check sees it, 0 for "stay halted". It may advance the machine
    /// to the instant the hardware samples.
    pub(super) fn halt_wake_mid_impl(&mut self) -> u8 {
        todo!("rederive: interrupts-halt-stop")
    }

    /// `Bus::pending_halt_wake`: the same sample without advancing anything.
    /// Takes no time.
    pub(super) fn halt_wake_impl(&self) -> u8 {
        todo!("rederive: interrupts-halt-stop")
    }

    /// `Bus::ack`: the dispatch chose interrupt `bit` (0..=4) and clears it
    /// from IF, after the PC-low push. Takes no time. A set of the same
    /// source landing around this instant is consumed or kept according to
    /// the mechanism.
    pub(super) fn ack_impl(&mut self, _bit: u8) {
        todo!("rederive: interrupts-halt-stop")
    }

    /// `Bus::stop`: the CPU executed STOP, `skipped_addr` being the byte
    /// after the opcode and `interrupt_pending` the caller's `IE & IF != 0`
    /// sample. Returns true when an armed CGB speed switch was performed
    /// (including its pause, which ticks the machine), false for the plain
    /// stop mode, after which the CPU sleeps until the joypad wakes it.
    /// Takes time: the operand read, the DIV reset, the clock gate and the
    /// pause. It calls the VRAM DMA engine's STOP hooks where their contracts
    /// place them (`vram_dma_stop_begin` first, `vram_dma_stop_operand` after
    /// the operand M-cycle, `vram_dma_stop_unswitched` / `_no_pause` /
    /// `_pause`, `vram_dma_pause_copying` inside the pause and
    /// `vram_dma_unhalt(false)` after it).
    pub(super) fn stop_impl(&mut self, _skipped_addr: u16, _interrupt_pending: bool) -> bool {
        todo!("rederive: interrupts-halt-stop")
    }

    /// `Bus::pending_halt_entry`: HALT's own entry decision with IME clear.
    /// Called by `op_halt`; returns `IE & IF` as the entry decision sees it,
    /// nonzero meaning "do not halt, arm the halt bug". Also called by
    /// [`Self::halt_entry_rewind_impl`].
    pub(super) fn halt_entry_impl(&mut self) -> u8 {
        todo!("rederive: interrupts-halt-stop")
    }

    /// `Bus::halt_entry_rewind`: HALT with IME set (or EI pending). True
    /// when the halt is not entered and PC rewinds onto the HALT so the
    /// dispatched handler returns into it.
    pub(super) fn halt_entry_rewind_impl(&mut self) -> bool {
        todo!("rederive: interrupts-halt-stop")
    }

    /// The acknowledge, halt and STOP portion of the interconnect's
    /// save-state stream, between `ie` and the OAM DMA portion: whatever
    /// state the rederivation (docs/rederivation/interrupts-halt-stop.md)
    /// keeps here, and every byte of the stream's old layout in that span.
    pub(super) fn write_irq_halt_stop_state(&self, _w: &mut Writer) {
        todo!("rederive: interrupts-halt-stop state")
    }

    /// Reads what [`Self::write_irq_halt_stop_state`] writes, for every
    /// stream version that loads.
    pub(super) fn read_irq_halt_stop_state(
        &mut self,
        _r: &mut Reader<'_>,
    ) -> Result<(), StateError> {
        todo!("rederive: interrupts-halt-stop state")
    }
}
