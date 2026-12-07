// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Hudson Soft HuC3 (type $FE): ROM/RAM banking, the infrared port and the
//! real-time-clock microcontroller (Pan Docs "HuC-3"; the hardware findings
//! in the gbdev forum thread it cites, topic 744).
//!
//! 0000-1FFF selects what A000-BFFF reaches (low nibble): $0 RAM read-only,
//! $A RAM read/write, $B/$C the MCU mailbox, $D the MCU semaphore, $E IR;
//! anything else leaves the bus undriven. The chip has no D7 line, so in the
//! register modes bit 7 reads open bus and writes ignore it.
//!
//! IR between two emulated machines is not implemented: the receiver (bit 0
//! of mode $E) always reads 0, "no light", as hardware does with nothing in
//! front of it; writes to the transmitter reach no receiver.
//!
//! The tone generator (extended command $E, played from the MCU's speaker
//! pins) is not audible: no source gives its waveforms or frequencies. The
//! command is accepted and does nothing.

use super::*;
use crate::state::{Reader, StateError, Writer};

/// Dots per RTC minute: the MCU counts whole minutes (Pan Docs: the minute
/// of day rolls over at 1440).
const DOTS_PER_MINUTE: u32 = 60 * CYCLES_PER_SECOND;
/// Minutes in a day / days the 12-bit day counter holds.
const DAY: u32 = 1440;
const DAYS: u32 = 0x1000;

/// MCU memory map (nybble addresses, Pan Docs "RTC Location Map").
const SCRATCH: usize = 0x00;
const CLOCK: usize = 0x10;
const EVENT: usize = 0x58;
/// $08-$1F is read-only to the write commands (forum: CasualPokePlayer).
const READ_ONLY: std::ops::RangeInclusive<usize> = 0x08..=0x1F;

/// Size of the RTC block appended to the battery image: the 256 nybbles
/// packed two per byte, then the sub-minute dot counter (LE u32).
pub(super) const HUC3_SAVE_LEN: usize = 128 + 4;
/// mGBA's HuC3 footer: the same 128 packed bytes, then a 64-bit host
/// timestamp (ignored: this RTC never reads the host clock).
const MGBA_SAVE_LEN: usize = 128 + 8;

#[derive(Clone)]
pub(super) struct HuC3 {
    /// 0000-1FFF register, low nibble.
    mode: u8,
    /// 7 bits; bank 0 maps as itself ("Like the MBC5").
    romb: u8,
    /// "At least 2 bits"; mirrored at the RAM size.
    ramb: u8,
    /// The 7-bit mailbox behind modes $B/$C: command in bits 6-4, argument
    /// or response in bits 3-0. One register: a $B write is what $C reads
    /// until a command's response replaces the low nibble (forum: "you're
    /// just seeing the same register").
    mailbox: u8,
    /// MCU memory: 256 nybbles, one per byte.
    mem: [u8; 256],
    /// The access address the read/write commands use.
    addr: u8,
    /// Dots into the current minute.
    subminute: u32,
}

impl HuC3 {
    pub(super) fn new() -> Self {
        let mut mem = [0; 256];
        // Read-only constants seen in a hardware dump (forum: $08-$09 = 0, 1;
        // $1E-$1F = E, 1).
        mem[0x09] = 0x1;
        mem[0x1E] = 0xE;
        mem[0x1F] = 0x1;
        HuC3 {
            mode: 0,
            romb: 1,
            ramb: 0,
            mailbox: 0,
            mem,
            addr: 0,
            subminute: 0,
        }
    }

    pub(super) fn rom_bank(&self) -> usize {
        usize::from(self.romb)
    }

    pub(super) fn write_rom(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x1FFF => self.mode = value & 0x0F,
            0x2000..=0x3FFF => self.romb = value & 0x7F,
            0x4000..=0x5FFF => self.ramb = value,
            // Games write $01 at start-up; no observable effect (Pan Docs).
            _ => {}
        }
    }

    /// The RAM bank in modes $0/$A, `None` otherwise.
    pub(super) fn ram_bank(&self) -> Option<usize> {
        matches!(self.mode, 0x0 | 0xA).then_some(usize::from(self.ramb))
    }

    /// Mode $0 maps RAM read-only.
    pub(super) fn ram_writable(&self) -> bool {
        self.mode == 0xA
    }

    /// A000-BFFF in a register mode: `Some((byte, driven))`, or `None` in a
    /// RAM mode. Bits 6-2 of $D and $E are the mailbox's (forum: modes $B/$D
    /// and $C/$E "share bits 2-6"); $D bit 1 reads 1 and bit 0 is the
    /// semaphore, always 1 (ready) because commands finish at once; $E
    /// bits 1-0 read 0 with no IR light.
    pub(super) fn read_io(&self, open_bus: u8) -> Option<(u8, bool)> {
        let low = match self.mode {
            0x0 | 0xA => return None,
            0xB | 0xC => self.mailbox,
            0xD => self.mailbox & 0x7C | 0x03,
            0xE => self.mailbox & 0x7C,
            _ => return Some((open_bus, false)),
        };
        Some((open_bus & 0x80 | low, true))
    }

    /// A000-BFFF writes outside mode $A. A $D write with bit 0 clear runs
    /// the mailbox command; $C, $E and the unmapped modes take nothing the
    /// emulation can observe.
    pub(super) fn write_io(&mut self, value: u8) {
        match self.mode {
            0xB => self.mailbox = value & 0x7F,
            0xD if value & 0x01 == 0 => self.execute(),
            _ => {}
        }
    }

    /// Run the mailbox command (Pan Docs "RTC Communication Protocol"; the
    /// forum adds $0/$2, read/write without the address increment).
    fn execute(&mut self) {
        let (cmd, arg) = (self.mailbox >> 4 & 0x07, self.mailbox & 0x0F);
        let at = usize::from(self.addr);
        match cmd {
            0x0 | 0x1 => self.respond(self.mem[at]),
            0x2 | 0x3 => {
                if !READ_ONLY.contains(&at) {
                    // $07: only one bit is writable (forum).
                    self.mem[at] = if at == 0x07 { arg & 0x01 } else { arg };
                }
            }
            0x4 => self.addr = self.addr & 0xF0 | arg,
            0x5 => self.addr = self.addr & 0x0F | arg << 4,
            0x6 => self.extended(arg),
            // $7: no effect, the response is untouched (forum).
            _ => {}
        }
        if matches!(cmd, 0x1 | 0x3) {
            self.addr = self.addr.wrapping_add(1);
        }
    }

    fn respond(&mut self, nybble: u8) {
        self.mailbox = self.mailbox & 0x70 | nybble & 0x0F;
    }

    fn extended(&mut self, arg: u8) {
        match arg {
            // Latch: the clock's six nybbles into $00-$05 ($06-$07 untouched).
            0x0 => self.mem.copy_within(CLOCK..CLOCK + 6, SCRATCH),
            0x1 => self.set_clock(),
            // Status: the games refuse to start unless it answers 1.
            0x2 => self.respond(0x1),
            _ => {}
        }
    }

    /// Extended command $1: load the clock from $00-$05. Runs only with
    /// $06 = 1 and $07 = 0, then clears $06 (forum: CasualPokePlayer). The
    /// event time moves by the same amount, keeping the time left until it
    /// (Pan Docs). The minute restarts, as a write to it would.
    fn set_clock(&mut self) {
        if self.mem[0x06] != 1 || self.mem[0x07] != 0 {
            return;
        }
        let old = self.total(CLOCK);
        self.mem.copy_within(SCRATCH..SCRATCH + 6, CLOCK);
        let new = self.total(CLOCK);
        // Fields past 1439 minutes can make `old` exceed the wrap: go signed.
        let delta = i64::from(new) - i64::from(old);
        let event = (i64::from(self.total(EVENT)) + delta).rem_euclid(i64::from(DAY * DAYS));
        self.store(EVENT, event as u32);
        self.mem[0x06] = 0;
        self.subminute = 0;
    }

    /// A 12-bit minute + 12-bit day pair at `at` (LSB nybble first), as
    /// minutes. Out-of-range minutes count as they stand.
    fn total(&self, at: usize) -> u32 {
        let field =
            |i: usize| (0..3).fold(0, |v, n| v | u32::from(self.mem[i + n] & 0x0F) << (4 * n));
        field(at + 3) * DAY + field(at)
    }

    fn store(&mut self, at: usize, minutes: u32) {
        let (days, mins) = (minutes / DAY % DAYS, minutes % DAY);
        for n in 0..3 {
            self.mem[at + n] = (mins >> (4 * n) & 0x0F) as u8;
            self.mem[at + 3 + n] = (days >> (4 * n) & 0x0F) as u8;
        }
    }

    /// Advance wall time: whole minutes step the clock (minute of day rolls
    /// into the 12-bit day counter, which wraps).
    pub(super) fn tick(&mut self, t_cycles: u32) {
        let total = u64::from(self.subminute) + u64::from(t_cycles);
        self.subminute = (total % u64::from(DOTS_PER_MINUTE)) as u32;
        let minutes = (total / u64::from(DOTS_PER_MINUTE)) as u32;
        if minutes > 0 {
            // An out-of-range minute (> 1439) folds into the day count here.
            let now = self.total(CLOCK);
            self.store(CLOCK, (now + minutes) % (DAY * DAYS));
        }
    }

    /// The battery block: see [`HUC3_SAVE_LEN`].
    pub(super) fn save_block(&self) -> Vec<u8> {
        let mut out: Vec<u8> = self.mem.chunks_exact(2).map(|p| p[0] | p[1] << 4).collect();
        out.extend_from_slice(&self.subminute.to_le_bytes());
        out
    }

    /// Restore our block or mGBA's footer. Returns whether it was one.
    pub(super) fn load_block(&mut self, block: &[u8]) -> bool {
        if block.len() != HUC3_SAVE_LEN && block.len() != MGBA_SAVE_LEN {
            return false;
        }
        for (pair, &b) in self.mem.chunks_exact_mut(2).zip(&block[..128]) {
            (pair[0], pair[1]) = (b & 0x0F, b >> 4);
        }
        self.subminute = if block.len() == HUC3_SAVE_LEN {
            u32::from_le_bytes(block[128..].try_into().unwrap()) % DOTS_PER_MINUTE
        } else {
            0
        };
        true
    }

    pub(super) fn write_state(&self, w: &mut Writer) {
        w.u8(self.mode);
        w.u8(self.romb);
        w.u8(self.ramb);
        w.u8(self.mailbox);
        w.bytes(&self.mem);
        w.u8(self.addr);
        w.u32(self.subminute);
    }

    pub(super) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.mode = r.u8()? & 0x0F;
        self.romb = r.u8()? & 0x7F;
        self.ramb = r.u8()?;
        self.mailbox = r.u8()? & 0x7F;
        r.bytes_into(&mut self.mem)?;
        for n in &mut self.mem {
            *n &= 0x0F;
        }
        self.addr = r.u8()?;
        self.subminute = r.u32()? % DOTS_PER_MINUTE;
        Ok(())
    }
}
