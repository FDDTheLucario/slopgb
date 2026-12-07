// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! MMM01 (types $0B-$0D): the multicart mapper (Pan Docs "MMM01", which
//! credits tauwasser's wiki). It powers up "unmapped", showing the menu in
//! the last 32 KiB of the ROM, and once the menu sets the mapping-enable bit
//! it emulates an MBC1 for the game the extra bank bits select. In mapped
//! mode only the MBC1 fields stay writable.
//!
//! Unverified (Pan Docs leaves them open): whether A000-BFFF reaches RAM
//! while unmapped (here the RAM enable governs it in both modes), whether
//! ROM bank low bit 0 already moves 4000-7FFF while unmapped (here it is
//! always 1, as the addressing diagram shows), and whether the write that
//! enters mapped mode also takes its RAM bank mask bits (here it does; the
//! one cart with RAM writes the same mask twice, so it cannot tell).

use crate::state::{Reader, StateError, Writer};

/// Register 0 (0000-1FFF) bit 6, mapping enable. Bits 0-3 are the RAM
/// enable, 4-5 the RAM bank mask.
const MAPPED: u8 = 0x40;
/// Register 2 (4000-5FFF) bit 6, MBC1 mode write lock. Bits 0-1 are RAM bank
/// low, 2-3 RAM bank high, 4-5 ROM bank high.
const MODE_LOCK: u8 = 0x40;
/// Register 3 (6000-7FFF) bit 6, multiplex enable. Bit 0 is the MBC1 mode,
/// 1-5 the ROM bank mask.
const MULTIPLEX: u8 = 0x40;

#[derive(Clone)]
pub(super) struct Mmm01 {
    /// The 7-bit registers at 0000, 2000, 4000 and 6000, all $00 at
    /// power-up. Register 1 holds ROM bank low (bits 0-4) and mid (5-6).
    regs: [u8; 4],
}

impl Mmm01 {
    pub(super) fn new() -> Self {
        Mmm01 { regs: [0; 4] }
    }

    fn mapped(&self) -> bool {
        self.regs[0] & MAPPED != 0
    }

    /// The ROM bank low bits locked as game select. The mask's lowest bit
    /// always counts as 0, so ROM bank low bit 0 stays writable.
    fn rom_mask(&self) -> u8 {
        self.regs[3] >> 1 & 0x1E
    }

    /// The RAM bank low bits locked as game select.
    fn ram_mask(&self) -> u8 {
        self.regs[0] >> 4 & 0x03
    }

    /// The bits a write may change: the masks lock theirs in both modes;
    /// mapped, everything beyond the MBC1 fields is locked too.
    fn writable(&self, reg: usize) -> u8 {
        // Mapped: RAM enable, ROM bank low, RAM bank low, mode.
        let open = if self.mapped() {
            [0x0F, 0x1F, 0x03, 0x01][reg]
        } else {
            0x7F
        };
        let locked = match reg {
            1 => self.rom_mask(),
            2 => self.ram_mask(),
            3 => u8::from(self.regs[2] & MODE_LOCK != 0),
            _ => 0,
        };
        open & !locked
    }

    pub(super) fn write_rom(&mut self, addr: u16, value: u8) {
        let reg = usize::from(addr >> 13);
        let open = self.writable(reg);
        self.regs[reg] = self.regs[reg] & !open | value & open;
    }

    /// The ROM bank (pre-mask) for 0000-3FFF (`low_area`) or 4000-7FFF.
    /// Unmapped: the last 32 KiB. Mapped: ROM bank high (bits 7-8), mid
    /// (5-6) and low (0-4). 0000-3FFF takes only the masked low bits (game
    /// bank 0); 4000-7FFF maps game bank 0 as bank 1. Multiplex puts RAM
    /// bank low in place of mid; in mode 0 0000-3FFF then sees only its
    /// masked bits.
    pub(super) fn rom_bank(&self, low_area: bool) -> usize {
        if !self.mapped() {
            return usize::MAX << 1 | usize::from(!low_area);
        }
        let [_, rom, ram, mode] = self.regs;
        let low = rom & 0x1F;
        let low = if low_area {
            low & self.rom_mask()
        } else if low & !self.rom_mask() == 0 {
            low | 1
        } else {
            low
        };
        let mid = if mode & MULTIPLEX == 0 {
            rom >> 5
        } else if low_area && mode & 0x01 == 0 {
            ram & self.ram_mask()
        } else {
            ram & 0x03
        };
        usize::from(ram >> 4 & 0x03) << 7 | usize::from(mid) << 5 | usize::from(low)
    }

    /// The RAM bank with RAM enabled ($A in bits 0-3), else `None`: RAM bank
    /// high (bits 2-3) over RAM bank low, masked in mode 0. Multiplex puts
    /// ROM bank mid in place of RAM bank low.
    pub(super) fn ram_bank(&self) -> Option<usize> {
        let [ramg, rom, ram, mode] = self.regs;
        if ramg & 0x0F != 0x0A {
            return None;
        }
        let low = if mode & MULTIPLEX != 0 {
            rom >> 5
        } else if mode & 0x01 == 0 {
            ram & self.ram_mask()
        } else {
            ram & 0x03
        };
        Some(usize::from(ram >> 2 & 0x03) << 2 | usize::from(low))
    }

    pub(super) fn write_state(&self, w: &mut Writer) {
        w.bytes(&self.regs);
    }

    pub(super) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        r.bytes_into(&mut self.regs)?;
        for reg in &mut self.regs {
            *reg &= 0x7F;
        }
        Ok(())
    }
}
