// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! What RAM holds when the machine powers up: a fresh power-on image
//! ([`RamInit`]) or, after a quick power cycle, what it held before
//! (`docs/hardware-state/power-on-ram.md`).

use super::*;

impl GameBoy {
    /// Re-fill the memory the boot ROM leaves uninitialised per `init` (see
    /// [`RamInit`]); the constructors already applied [`RamInit::default`].
    /// Call this before the machine runs and before any `.sav` load, which
    /// overwrites cartridge SRAM afterwards.
    pub fn init_ram(&mut self, init: RamInit) {
        let model = self.model();
        let power_on = self.bus.boot_active();
        let mut rng = init.rng();
        self.bus
            .fill_uninit(power_on, |mem, i, _| init.byte(model, &mut rng, mem, i));
    }

    /// Fill the same memory as [`Self::init_ram`] with what it held in
    /// `previous`, the same cart switched off a moment ago: static RAM keeps
    /// its cells through a short power cycle (Pan Docs "Power Up Sequence":
    /// turning the system off and on again "has proven reliable enough to
    /// carry over RAM from one game to another"). Every cell is kept; how
    /// fast they decay with the time off is unmeasured. Cart RAM, WRAM, HRAM,
    /// VRAM, OAM, wave RAM and CGB palette RAM all carry over; a byte
    /// `previous` lacks (another model's extra WRAM banks or palette RAM)
    /// keeps this machine's fill. Call it before the machine runs.
    pub fn retain_ram_from(&mut self, previous: &GameBoy) {
        let power_on = self.bus.boot_active();
        self.bus.retain_ram_from(power_on, &previous.bus);
    }
}
