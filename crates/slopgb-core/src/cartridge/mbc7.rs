// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! MBC7 (cartridge type 0x22): ROM banking, the ADXL202E two-axis
//! accelerometer and the 93LC56 serial EEPROM.
//!
//! Pan Docs "MBC7": A000-AFFF is a register file, not RAM. Address bits 4-7
//! pick the register (bits 0-3 and 8-11 are ignored); B000-BFFF reads $FF.
//! Both enables must be set: $0A at 0000-1FFF and $40 at 4000-5FFF.

use super::*;
use crate::state::{Reader, StateError, Writer};

/// Accelerometer reading at 0 g (Pan Docs: "centered at the value 81D0";
/// the ADXL202E's 50% duty cycle at 0 g). Earth's gravity moves it by
/// roughly 0x70.
const TILT_CENTRE: u16 = 0x81D0;
/// What both axes read after the $55 erase and before the first latch
/// (Pan Docs: "reset back to 8000").
const TILT_ERASED: u16 = 0x8000;

/// EEPROM bytes: a 93LC56 wired for x16 organization, 128 words. Pan Docs
/// names the part; gbhwdb lists an LC56 on the Command Master board too.
pub(super) const MBC7_EEPROM_LEN: usize = 256;
/// Self-timed programming cycles in dots (93LC56 datasheet DS21712C, AC
/// characteristics, typical): TWC 4 ms for ERASE/WRITE, TEC 8 ms for
/// ERAL, TWL 16 ms for WRAL.
pub(super) const EEPROM_TWC: u32 = CYCLES_PER_SECOND / 250;
const EEPROM_TEC: u32 = CYCLES_PER_SECOND / 125;
const EEPROM_TWL: u32 = CYCLES_PER_SECOND / 1000 * 16;

/// A programming instruction fully clocked in, waiting for CS to fall.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Prog {
    Write(u8, u16),
    Erase(u8),
    Eral,
    Wral(u16),
}

/// Where the 93LC56 is in an instruction (datasheet §2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// Waiting for a start bit: CS and DI high on a CLK rise.
    Idle,
    /// Clocking in the 2 opcode + 8 address bits (`bits` counts them).
    Command,
    /// Clocking in 16 data bits for WRITE (`Some(word)`) or WRAL (`None`).
    Data(Option<u8>),
    /// READ: shifting out `word` MSB first, `left` bits still to go; then
    /// the next word follows without a dummy bit (sequential read).
    Read {
        addr: u8,
        word: u16,
        left: u8,
        out: bool,
    },
    /// A programming instruction is loaded; CS falling starts it.
    Pending(Prog),
    /// Instruction complete: CLK and DI are "don't care" until CS falls.
    Done,
}

#[derive(Clone)]
struct Eeprom {
    /// 128 words, each stored high byte first: the order the chip shifts
    /// them out, and the `.sav` layout (mGBA writes MBC7 saves the same way).
    data: [u8; MBC7_EEPROM_LEN],
    cs: bool,
    clk: bool,
    di: bool,
    phase: Phase,
    shift: u16,
    bits: u8,
    /// EWEN/EWDS latch; the chip powers up in EWDS.
    write_enable: bool,
    /// Dots left in the running self-timed programming cycle.
    busy: u32,
    /// CS rose while a cycle ran: DO shows Ready/Busy (datasheet §3.4).
    status: bool,
}

/// The MBC7 controller: banking, the accelerometer latch and the EEPROM pins.
#[derive(Clone)]
pub(super) struct Mbc7 {
    ramg1: bool,
    ramg2: bool,
    romb: u8,
    /// Live sensor input: signed offsets from [`TILT_CENTRE`] (see
    /// [`Cartridge::set_tilt`]).
    tilt: (i16, i16),
    latch: (u16, u16),
    /// The $55 erase arms one $AA latch (Pan Docs: you "cannot re-latch the
    /// accelerometer value without first erasing it"). Set at power-on,
    /// where the latch already holds the erased value.
    erased: bool,
    eeprom: Eeprom,
}

impl Eeprom {
    fn new() -> Self {
        Eeprom {
            // An unprogrammed EEPROM reads all ones, like an erased one.
            data: [0xFF; MBC7_EEPROM_LEN],
            cs: false,
            clk: false,
            di: false,
            phase: Phase::Idle,
            shift: 0,
            bits: 0,
            write_enable: false,
            busy: 0,
            status: false,
        }
    }

    fn word(&self, addr: u8) -> u16 {
        let i = usize::from(addr & 0x7F) * 2;
        u16::from_be_bytes([self.data[i], self.data[i + 1]])
    }

    fn set_word(&mut self, addr: u8, value: u16) {
        let i = usize::from(addr & 0x7F) * 2;
        self.data[i..i + 2].copy_from_slice(&value.to_be_bytes());
    }

    /// The DO pin. It drives only for READ data and Ready/Busy status;
    /// otherwise it floats and the board's pull-up reads 1 (the datasheet
    /// requires one to read Ready after the cycle, and Kirby's save routine
    /// waits for this bit to read 1).
    fn data_out(&self) -> bool {
        match self.phase {
            Phase::Read { out, .. } => out,
            _ => !(self.status && self.busy > 0),
        }
    }

    /// The Ax8x register as read: CS (bit 7), CLK (bit 6), DI (bit 1) and
    /// DO (bit 0). Pan Docs and the gbdev thread say the pin state reads
    /// back; bits 2-5 are unverified and read 0.
    fn read(&self) -> u8 {
        u8::from(self.cs) << 7
            | u8::from(self.clk) << 6
            | u8::from(self.di) << 1
            | u8::from(self.data_out())
    }

    fn write(&mut self, value: u8) {
        let (cs, clk, di) = (value & 0x80 != 0, value & 0x40 != 0, value & 0x02 != 0);
        if self.cs && !cs {
            self.cs_fall();
        } else if !self.cs && cs {
            // Status shows only if a cycle was started by the CS fall.
            self.status = self.busy > 0;
        }
        if cs && clk && !self.clk {
            self.clk_rise(di);
        }
        (self.cs, self.clk, self.di) = (cs, clk, di);
    }

    /// CS low resets the control logic; it also starts a loaded programming
    /// instruction if EWEN is in force (datasheet §2.6-2.9, §3.1).
    fn cs_fall(&mut self) {
        if let Phase::Pending(prog) = self.phase {
            if self.write_enable {
                self.program(prog);
            }
        }
        self.phase = Phase::Idle;
        self.status = false;
    }

    /// Run a programming instruction. The array changes at once; reads are
    /// blocked until `busy` runs out, so the timing of the change within
    /// the cycle is not observable.
    fn program(&mut self, prog: Prog) {
        self.busy = match prog {
            Prog::Write(addr, value) => {
                self.set_word(addr, value);
                EEPROM_TWC
            }
            Prog::Erase(addr) => {
                self.set_word(addr, 0xFFFF);
                EEPROM_TWC
            }
            Prog::Eral => {
                self.data = [0xFF; MBC7_EEPROM_LEN];
                EEPROM_TEC
            }
            Prog::Wral(value) => {
                for addr in 0..0x80 {
                    self.set_word(addr, value);
                }
                EEPROM_TWL
            }
        };
    }

    fn clk_rise(&mut self, di: bool) {
        match self.phase {
            // A busy chip ignores new instructions until its cycle ends.
            Phase::Idle if di && self.busy == 0 => {
                self.phase = Phase::Command;
                self.shift = 0;
                self.bits = 0;
            }
            Phase::Idle | Phase::Pending(_) | Phase::Done => {}
            Phase::Command => {
                self.shift_in(di);
                if self.bits >= 10 {
                    self.decode();
                }
            }
            Phase::Data(addr) => {
                self.shift_in(di);
                if self.bits >= 16 {
                    self.phase = Phase::Pending(match addr {
                        Some(addr) => Prog::Write(addr, self.shift),
                        None => Prog::Wral(self.shift),
                    });
                }
            }
            Phase::Read {
                mut addr,
                mut word,
                mut left,
                ..
            } => {
                if left == 0 {
                    addr = (addr + 1) & 0x7F;
                    word = self.word(addr);
                    left = 16;
                }
                left -= 1;
                let out = word >> left & 1 != 0;
                self.phase = Phase::Read {
                    addr,
                    word,
                    left,
                    out,
                };
            }
        }
    }

    fn shift_in(&mut self, di: bool) {
        self.shift = self.shift << 1 | u16::from(di);
        self.bits += 1;
    }

    /// Decode opcode + address (datasheet table 1-3, x16: `op X A6..A0`).
    fn decode(&mut self) {
        // x16 93LC56: 2 opcode bits, then 8 address bits whose top bit is
        // ignored. The 00 opcodes are told apart by the first 2 of those.
        let (op, sub, addr) = (
            self.shift >> 8,
            self.shift >> 6 & 0b11,
            (self.shift & 0x7F) as u8,
        );
        self.shift = 0;
        self.bits = 0;
        self.phase = match op {
            // READ: a dummy zero precedes the data (datasheet §2.4).
            0b10 => Phase::Read {
                addr,
                word: self.word(addr),
                left: 16,
                out: false,
            },
            0b01 => Phase::Data(Some(addr)),
            0b11 => Phase::Pending(Prog::Erase(addr)),
            _ => match sub {
                0b11 => {
                    self.write_enable = true;
                    Phase::Done
                }
                0b00 => {
                    self.write_enable = false;
                    Phase::Done
                }
                0b10 => Phase::Pending(Prog::Eral),
                _ => Phase::Data(None),
            },
        };
    }
}

impl Mbc7 {
    pub(super) fn new() -> Self {
        Mbc7 {
            ramg1: false,
            ramg2: false,
            romb: 1,
            tilt: (0, 0),
            latch: (TILT_ERASED, TILT_ERASED),
            erased: true,
            eeprom: Eeprom::new(),
        }
    }

    /// The bank at 4000-7FFF. "Same as for MBC5" (Pan Docs): bank 0 maps
    /// as itself; 7 bits wide (banks 00-7F).
    pub(super) fn rom_bank(&self) -> usize {
        usize::from(self.romb)
    }

    pub(super) fn write_rom(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x1FFF => self.ramg1 = value == 0x0A,
            0x2000..=0x3FFF => self.romb = value & 0x7F,
            0x4000..=0x5FFF => self.ramg2 = value == 0x40,
            _ => {}
        }
    }

    /// Read A000-BFFF: `None` when the window is disabled (the cart leaves
    /// the bus undriven), else the register value.
    pub(super) fn read(&self, addr: u16) -> Option<u8> {
        if !(self.ramg1 && self.ramg2) {
            return None;
        }
        if addr >= 0xB000 {
            return Some(0xFF);
        }
        let [x_lo, x_hi] = self.latch.0.to_le_bytes();
        let [y_lo, y_hi] = self.latch.1.to_le_bytes();
        Some(match addr >> 4 & 0x0F {
            0x2 => x_lo,
            0x3 => x_hi,
            0x4 => y_lo,
            0x5 => y_hi,
            0x6 => 0x00,
            0x8 => self.eeprom.read(),
            _ => 0xFF,
        })
    }

    pub(super) fn write(&mut self, addr: u16, value: u8) {
        if !(self.ramg1 && self.ramg2) || addr >= 0xB000 {
            return;
        }
        match (addr >> 4 & 0x0F, value) {
            (0x0, 0x55) => {
                self.latch = (TILT_ERASED, TILT_ERASED);
                self.erased = true;
            }
            (0x1, 0xAA) if self.erased => {
                let axis = |offset: i16| TILT_CENTRE.wrapping_add_signed(offset);
                self.latch = (axis(self.tilt.0), axis(self.tilt.1));
                self.erased = false;
            }
            (0x8, _) => self.eeprom.write(value),
            _ => {}
        }
    }

    pub(super) fn set_tilt(&mut self, x: i16, y: i16) {
        self.tilt = (x, y);
    }

    pub(super) fn tick(&mut self, t_cycles: u32) {
        self.eeprom.busy = self.eeprom.busy.saturating_sub(t_cycles);
    }

    pub(super) fn eeprom(&self) -> &[u8] {
        &self.eeprom.data
    }

    pub(super) fn eeprom_mut(&mut self) -> &mut [u8; MBC7_EEPROM_LEN] {
        &mut self.eeprom.data
    }

    pub(super) fn write_state(&self, w: &mut Writer) {
        w.bool(self.ramg1);
        w.bool(self.ramg2);
        w.u8(self.romb);
        w.u16(self.tilt.0 as u16);
        w.u16(self.tilt.1 as u16);
        w.u16(self.latch.0);
        w.u16(self.latch.1);
        w.bool(self.erased);
        let e = &self.eeprom;
        w.bytes(&e.data);
        w.bool(e.cs);
        w.bool(e.clk);
        w.bool(e.di);
        e.phase.write_state(w);
        w.u16(e.shift);
        w.u8(e.bits);
        w.bool(e.write_enable);
        w.u32(e.busy);
        w.bool(e.status);
    }

    pub(super) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.ramg1 = r.bool()?;
        self.ramg2 = r.bool()?;
        self.romb = r.u8()? & 0x7F;
        self.tilt = (r.u16()? as i16, r.u16()? as i16);
        self.latch = (r.u16()?, r.u16()?);
        self.erased = r.bool()?;
        let e = &mut self.eeprom;
        r.bytes_into(&mut e.data)?;
        e.cs = r.bool()?;
        e.clk = r.bool()?;
        e.di = r.bool()?;
        e.phase = Phase::read_state(r)?;
        e.shift = r.u16()?;
        // A corrupt count only ends the phase at the next clock (`clk_rise`
        // compares with `>=`), so it cannot run the counter past u8.
        e.bits = r.u8()?.min(16);
        e.write_enable = r.bool()?;
        e.busy = r.u32()?;
        e.status = r.bool()?;
        Ok(())
    }
}

impl Phase {
    fn write_state(self, w: &mut Writer) {
        let (tag, a, b, c) = match self {
            Phase::Idle => (0, 0, 0, 0),
            Phase::Command => (1, 0, 0, 0),
            Phase::Data(None) => (2, 0, 0, 0),
            Phase::Data(Some(addr)) => (3, addr, 0, 0),
            Phase::Read {
                addr,
                word,
                left,
                out,
            } => (4, addr, word, left << 1 | u8::from(out)),
            Phase::Pending(Prog::Write(addr, word)) => (5, addr, word, 0),
            Phase::Pending(Prog::Erase(addr)) => (6, addr, 0, 0),
            Phase::Pending(Prog::Eral) => (7, 0, 0, 0),
            Phase::Pending(Prog::Wral(word)) => (8, 0, word, 0),
            Phase::Done => (9, 0, 0, 0),
        };
        w.u8(tag);
        w.u8(a);
        w.u16(b);
        w.u8(c);
    }

    fn read_state(r: &mut Reader<'_>) -> Result<Self, StateError> {
        let (tag, a, b, c) = (r.u8()?, r.u8()? & 0x7F, r.u16()?, r.u8()?);
        Ok(match tag {
            0 => Phase::Idle,
            1 => Phase::Command,
            2 => Phase::Data(None),
            3 => Phase::Data(Some(a)),
            4 => Phase::Read {
                addr: a,
                word: b,
                left: (c >> 1).min(16),
                out: c & 1 != 0,
            },
            5 => Phase::Pending(Prog::Write(a, b)),
            6 => Phase::Pending(Prog::Erase(a)),
            7 => Phase::Pending(Prog::Eral),
            8 => Phase::Pending(Prog::Wral(b)),
            9 => Phase::Done,
            _ => return Err(StateError::Truncated),
        })
    }
}
