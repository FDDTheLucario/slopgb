// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! OAM DMA (FF46), being re-derived (docs/rederivation/oam-dma.md). Only the
//! entry points the rest of the emulator calls remain; each says when it is
//! called and what the caller does with the answer. What the PPU's OAM scan
//! sees during a transfer belongs to this rederivation too: the PPU's only
//! OAM DMA inputs left are `Ppu::oam_dma_write` (a store that ignores the
//! mode locks) and `Ppu::set_oam_dma_freeze`.

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The OAM DMA controller's state, and the CPU CGB C extra OAM RAM behind
/// FEA0-FEFF. Defined by the rederivation.
#[derive(Clone, Default)]
pub(super) struct OamDma {}

impl Interconnect {
    /// FF46 was written with `value` (`dma_reg` already holds it). Called
    /// from the I/O write dispatch, inside the write's own M-cycle.
    pub(super) fn oam_dma_ff46_write(&mut self, _value: u8) {
        todo!("rederive: oam-dma")
    }

    /// Advance the controller by one M-cycle. Called by `tick_machine` at
    /// the head of every machine M-cycle, after the timer and before the
    /// cycle's PPU dots; also during HALT/STOP (`cpu_halted`) and during
    /// the byte-copy M-cycles of a VRAM DMA (`vram_dma_owns_bus`).
    pub(super) fn oam_dma_tick(&mut self) {
        todo!("rederive: oam-dma")
    }

    /// Whether the OAM DMA takes the CPU's access to `addr` in this
    /// M-cycle instead of the addressed memory. Queried after the cycle's
    /// `tick_machine`: by `read_no_tick` and `write_no_tick` before they
    /// decode `addr` (a taken access goes to [`Self::oam_dma_cpu_read`] /
    /// [`Self::oam_dma_cpu_write`] and nowhere else), by `Bus::write`
    /// (a taken write does not drive the cartridge bus), and by
    /// `maybe_oam_bug` (a taken access does not corrupt OAM).
    pub(super) fn oam_dma_claims(&self, _addr: u16) -> bool {
        todo!("rederive: oam-dma")
    }

    /// The value a CPU read of `addr` returns when [`Self::oam_dma_claims`]
    /// takes it.
    pub(super) fn oam_dma_cpu_read(&mut self, _addr: u16) -> u8 {
        todo!("rederive: oam-dma")
    }

    /// The effect of a CPU write of `value` to `addr` when
    /// [`Self::oam_dma_claims`] takes it.
    pub(super) fn oam_dma_cpu_write(&mut self, _addr: u16, _value: u8) {
        todo!("rederive: oam-dma")
    }

    /// One M-cycle of a VRAM DMA that owns the bus: the (address, byte)
    /// pairs it moved, in order (two at single speed, one in double speed,
    /// fewer on a transfer's last cycle). Called after that cycle's
    /// `tick_machine`, also while `cpu_halted` (the speed-switch pause).
    pub(super) fn oam_dma_bus_capture(&mut self, _bus: &[(u16, u8)]) {
        todo!("rederive: oam-dma")
    }

    /// A HALT or STOP wake released the core clock (`set_cpu_halted(false)`).
    /// Not called when the speed-switch pause ends.
    pub(super) fn oam_dma_wake(&mut self) {
        todo!("rederive: oam-dma")
    }

    /// For the PPU when the core clock stops: the OAM index the transfer
    /// was about to store and the byte it read for it, or `None` when no
    /// store is in progress (see `Ppu::set_oam_dma_freeze`).
    pub(super) fn oam_dma_frozen_access(&self) -> Option<(u8, u8)> {
        todo!("rederive: oam-dma")
    }

    /// A transfer is in progress. Read only by the debugger's "OAM DMA bad
    /// access" exception break.
    pub(super) fn oam_dma_running(&self) -> bool {
        todo!("rederive: oam-dma")
    }

    /// CPU CGB C ([`Model::Cgb`]) read of the extra OAM RAM at `addr`
    /// (FEA0-FEFF), the PPU's OAM lock already checked by the caller.
    pub(super) fn cgb_extra_oam_read(&self, _addr: u16) -> u8 {
        todo!("rederive: oam-dma")
    }

    /// CPU CGB C write of the extra OAM RAM, the PPU's OAM lock already
    /// checked by the caller.
    pub(super) fn cgb_extra_oam_write(&mut self, _addr: u16, _value: u8) {
        todo!("rederive: oam-dma")
    }

    /// The OAM DMA portion of the interconnect's save-state stream, between
    /// the acknowledge-window bytes and the VRAM DMA counters. It carries
    /// this module's state, the extra OAM RAM, `dma_reg` and `cpu_halted`.
    pub(super) fn write_oam_dma_state(&self, _w: &mut Writer) {
        todo!("rederive: oam-dma state")
    }

    /// Reads what [`Self::write_oam_dma_state`] writes, for every stream
    /// version that loads.
    pub(super) fn read_oam_dma_state(&mut self, _r: &mut Reader<'_>) -> Result<(), StateError> {
        todo!("rederive: oam-dma state")
    }
}
