// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Hudson Soft HuC1 (type $FF): ROM/RAM banking and the infrared port.
//!
//! IR between two emulated machines is not implemented: no partner ever
//! shines, so the receiver always reports "no light" ($C0), exactly as
//! hardware does with nothing in front of it. Writes to the IR register
//! ($01 lights the transmitter, $00 darkens it) reach no receiver.

use crate::state::{Reader, StateError, Writer};

/// HuC1 (Pan Docs "HuC1"; jrra.zone "HuC1"). No RAM enable: 0000-1FFF only
/// switches A000-BFFF between cart RAM and the IR register.
#[derive(Clone)]
pub(super) struct HuC1 {
    /// $0E written to 0000-1FFF: A000-BFFF is the IR register.
    ir_mode: bool,
    /// "At least 6 bits"; bank 0 maps as itself (unverified, as on HuC3).
    romb: u8,
    /// "At least 2 bits".
    ramb: u8,
}

impl HuC1 {
    pub(super) fn new() -> Self {
        HuC1 {
            ir_mode: false,
            romb: 1,
            ramb: 0,
        }
    }

    pub(super) fn rom_bank(&self) -> usize {
        usize::from(self.romb)
    }

    pub(super) fn write_rom(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x1FFF => self.ir_mode = value == 0x0E,
            0x2000..=0x3FFF => self.romb = value & 0x3F,
            0x4000..=0x5FFF => self.ramb = value & 0x03,
            // Pan Docs: writes here "seem to have no effect".
            _ => {}
        }
    }

    /// The RAM bank in RAM mode, `None` in IR mode (IR writes then drop).
    pub(super) fn ram_bank(&self) -> Option<usize> {
        (!self.ir_mode).then_some(usize::from(self.ramb))
    }

    /// The IR register in IR mode: $C1 = light seen, $C0 = none. With no
    /// link partner nothing is ever seen.
    pub(super) fn read_ir(&self) -> Option<u8> {
        self.ir_mode.then_some(0xC0)
    }

    pub(super) fn write_state(&self, w: &mut Writer) {
        w.bool(self.ir_mode);
        w.u8(self.romb);
        w.u8(self.ramb);
    }

    pub(super) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.ir_mode = r.bool()?;
        self.romb = r.u8()? & 0x3F;
        self.ramb = r.u8()? & 0x03;
        Ok(())
    }
}
