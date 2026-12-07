// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU RAM + the 64-byte IPL boot ROM overlay, and the address decoder.
//!
//! Memory map (fullsnes, "SNES APU Memory Map"):
//! - `$0000-$00EF` — RAM (direct page 0)
//! - `$00F0-$00FF` — I/O registers (see [`super::ports`])
//! - `$0100-$01FF` — RAM (page 1, stack; direct page 1 when `P=1`)
//! - `$0200-$FFBF` — RAM
//! - `$FFC0-$FFFF` — IPL ROM when `$F1` bit 7 is set, else RAM
//!
//! RAM underlies the whole space, including the IPL region: reads there return
//! the ROM while it's mapped, but writes always fall through to RAM.

use super::*;

/// The 64 bytes the SPC700 reads at `$FFC0-$FFFF` while `$F1` bit 7 is set:
/// the boot program the SNES side uploads through, which uploaded code may
/// jump back into; its last two bytes are the reset vector
/// [`Spc700::reset`] reads. Called by [`Spc700::read8`] for every read in
/// that range. The behaviour it must give, at the comm ports, in RAM and at
/// the handoff to uploaded code, is the "IPL clean room" task of
/// `docs/rederivation/snes-audio.md`, checked by `ipl_matches_oracle`.
pub(super) fn ipl_rom() -> [u8; 64] {
    todo!("rederive: ipl")
}

impl Spc700 {
    /// `true` when the IPL ROM is currently mapped over `$FFC0-$FFFF`.
    pub(super) fn ipl_enabled(&self) -> bool {
        self.control & 0x80 != 0
    }

    /// Read a byte with full address decoding (I/O ports + IPL overlay). In
    /// flat-memory mode every address is plain RAM (`SingleStepTests` harness).
    pub(super) fn read8(&mut self, addr: u16) -> u8 {
        if self.flat_mem {
            return self.ram[addr as usize];
        }
        match addr {
            0x00F0..=0x00FF => self.io_read(addr as u8),
            0xFFC0..=0xFFFF if self.ipl_enabled() => ipl_rom()[usize::from(addr - 0xFFC0)],
            _ => self.ram[addr as usize],
        }
    }

    /// Write a byte with full address decoding. Writes to the IPL region fall
    /// through to the underlying RAM (the ROM shadows reads only).
    pub(super) fn write8(&mut self, addr: u16, v: u8) {
        if self.flat_mem {
            self.ram[addr as usize] = v;
            return;
        }
        match addr {
            0x00F0..=0x00FF => self.io_write(addr as u8, v),
            _ => self.ram[addr as usize] = v,
        }
    }
}
