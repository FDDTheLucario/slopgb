// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Interconnect save-state (de)serialization (a second `impl Interconnect`
//! block; see `crate::state`). Delegates the peripherals to their own
//! serializers and writes the interconnect's own volatile state (WRAM/HRAM, IF/
//! IE, the STAT sub-dot edges, the OAM-DMA + VRAM-DMA
//! engines, CGB misc regs).
//!
//! NOT serialized: `model`/`cgb_mode` (ROM-derived — a state loads into a
//! same-model machine), `boot_rom`/`boot_active` (the opt-in boot-ROM
//! attachment is machine *construction*, like the ROM itself — a state loads
//! into a machine already built with the same boot-ROM-or-not configuration),
//! and the debugger-only fields (watchpoints, profiler, exception mask) —
//! those are live UI state, left untouched by a load. Every other field is
//! serialized (the VRAM-DMA engine's through `write_vram_dma_state`). Fields
//! that stopped being written (v36) are skipped when an older stream carries
//! them.

use super::*;
use crate::state::{Reader, StateError, Writer};

impl Interconnect {
    pub(crate) fn write_state(&self, w: &mut Writer) {
        self.cart.write_state(w);
        self.ppu.write_state(w);
        self.apu.write_state(w);
        self.timer.write_state(w);
        self.serial.write_state(w);
        self.joypad.write_state(w);

        w.u64(self.cycles);
        w.bool(self.double_speed);
        w.bool(self.key1_armed);

        w.u32(self.wram.len() as u32);
        w.bytes(&self.wram);
        w.u8(self.svbk);
        w.bytes(&self.hram);
        w.u8(self.ext_bus);
        w.u64(self.ext_bus_at);
        w.u8(self.intf);
        w.u8(self.ie);
        w.u8(self.if_late);
        w.u8(self.halt_entry_if);
        w.u8(self.stop_div_reset_in);
        w.u8(self.ack_squash_mask);
        w.u8(self.ack_squash_ticks);
        w.u8(self.ack_squash_dots);

        self.write_oam_dma_state(w);

        self.write_vram_dma_state(w);

        w.u8(self.rp);
        w.u8(self.ff72);
        w.u8(self.ff73);
        w.u8(self.ff74);
        w.u8(self.ff75);
    }

    pub(crate) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.cart.read_state(r)?;
        self.ppu.read_state(r)?;
        self.apu.read_state(r)?;
        self.timer.read_state(r)?;
        self.serial.read_state(r)?;
        self.joypad.read_state(r)?;

        self.cycles = r.u64()?;
        if (2..36).contains(&r.version()) {
            r.skip(12)?; // retired: the deferred-commit clock (u64 + u32)
        }
        // Two retired clock-mode flags: v2-v4 had both, v5 the first.
        match r.version() {
            2..=4 => r.skip(2)?,
            5 => r.skip(1)?,
            _ => {}
        }
        self.double_speed = r.bool()?;
        if r.version() < 36 {
            r.skip(1)?; // retired: `dot_phase`
        }
        self.key1_armed = r.bool()?;

        let wram_len = r.u32()? as usize;
        if wram_len != self.wram.len() {
            return Err(StateError::RomMismatch);
        }
        r.bytes_into(&mut self.wram)?;
        self.svbk = r.u8()?;
        r.bytes_into(&mut self.hram)?;
        if r.version() >= 30 {
            self.ext_bus = r.u8()?;
            self.ext_bus_at = r.u64()?;
        }
        self.intf = r.u8()?;
        self.ie = r.u8()?;
        self.if_late = r.u8()?;
        if r.version() >= 2 {
            self.read_halt_latches(r)?;
        }
        if r.version() <= 18 {
            r.skip(1)?; // the retired late STAT IF copy
        }
        if r.version() < 36 {
            r.read_opt(Reader::u8)?; // retired: the OAM/VRAM unblock stamp
        }
        if r.version() < 36 {
            r.read_opt(Reader::u8)?; // retired: the palette unblock stamp
        }
        if r.version() < 36 {
            r.read_opt(Reader::u8)?; // retired: the FF41 mode-bit stamp
        }
        self.ack_squash_mask = r.u8()?;
        self.ack_squash_ticks = r.u8()?;
        self.ack_squash_dots = r.u8()?;
        if (2..36).contains(&r.version()) {
            r.skip(1)?; // retired: `deferred_squash`
        }

        self.read_oam_dma_state(r)?;

        self.read_vram_dma_state(r)?;

        self.rp = r.u8()?;
        self.ff72 = r.u8()?;
        self.ff73 = r.u8()?;
        self.ff74 = r.u8()?;
        self.ff75 = r.u8()?;
        Ok(())
    }

    /// The HALT-entry IF latch and the fields around it (v2 on). It held other
    /// HALT state until it was re-meant in place late in v25, so up to v25 it
    /// is dropped and keeps the fresh value; so is the byte after it, which v2
    /// to v38 carry (the VRAM DMA engine's unheld-HALT countdown until v39).
    fn read_halt_latches(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let current = r.version() >= 26;
        let halt_entry_if = r.u8()?;
        if r.version() < 36 {
            // retired: `ack_squash_deadline_t` (8), `wake_skew` (4),
            // `machine_now` (8), a VRAM-DMA request copy (1), `stat_vis_from_t` (8)
            r.skip(29)?;
        }
        // The VRAM DMA engine's unheld-HALT countdown, in the VRAM DMA
        // portion from v39.
        let vram_dma_halt = if r.version() < 39 { r.u8()? } else { 0 };
        if current {
            self.halt_entry_if = halt_entry_if;
            self.read_vram_dma_halt_byte_v38(vram_dma_halt);
        }
        if r.version() >= 28 {
            self.stop_div_reset_in = r.u8()?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
