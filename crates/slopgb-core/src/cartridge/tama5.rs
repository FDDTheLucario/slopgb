// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Bandai TAMA5 (type $FD, the Tamagotchi cart): the TAMA5 bus interface,
//! the TAMA6 microcontroller behind it (32 bytes of battery RAM, the clock
//! commands) and the Toshiba TC8521AM real-time clock.
//!
//! No Pan Docs page exists. Sources: the gbdev forum thread "TAMA5 (WIP)"
//! (topic 469: endrift's register map and command list, skaman's cart-reader
//! RAM sequences, CasualPokePlayer's and Lesserkuma's findings) and
//! tauwasser's board schematic (DMG-AOMJ-JPN): the TAMA5 sees only A15, A14,
//! A0, /CS, /RD, /WR and D0-D3. The game's own driver (bank 0, 1A16-1F1A,
//! in Game de Hakken!! Tamagotchi) is the evidence for the command
//! protocol the forum leaves open. Behaviour neither describes is left out
//! and listed in `docs/hardware-state/mappers.md` §TAMA5.

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The TAMA6's battery-backed RAM (forum: "RAM is 32 bytes").
pub(super) const TAMA5_RAM_LEN: usize = 32;
/// The clock block after the RAM in the battery image: the four pages'
/// 52 nybbles, the PAGE enable bits, the sub-second dot counter (LE u32).
const CLOCK_LEN: usize = 52 + 1 + 4;
/// The battery block: the clock, then the TAMA6's minute/hour buffer and
/// its event table. Images from before the TAMA6 part end after the clock.
pub(super) const TAMA5_SAVE_LEN: usize = CLOCK_LEN + 2 + 16;

/// Wired bits of the TC8521AM's page 0 (timer) and page 1 (alarm)
/// registers 0-C; unwired bits read 0. Pages 2-3 are free 4-bit RAM.
const TIMER_BITS: [u8; 13] = [
    0xF, 0x7, 0xF, 0x7, 0xF, 0x3, 0x7, 0xF, 0x3, 0xF, 0x1, 0xF, 0xF,
];
const ALARM_BITS: [u8; 13] = [
    0x0, 0x0, 0xF, 0x7, 0xF, 0x3, 0x7, 0xF, 0x3, 0x0, 0x1, 0x3, 0x0,
];
/// PAGE register (D) bits: the page select is bits 0-1.
const ALARM_ENABLE: u8 = 0x4;
const TIMER_ENABLE: u8 = 0x8;
/// Timer page: each field's ones digit (its tens digit follows).
const SEC: usize = 0x0;
const MIN: usize = 0x2;
const HOUR: usize = 0x4;
const WEEKDAY: usize = 0x6;
const DAY: usize = 0x7;
const MONTH: usize = 0x9;
const YEAR: usize = 0xB;
/// Alarm page: bit 0 selects 24-hour mode; the leap-year counter (a leap
/// year when 0).
const H24: usize = 0xA;
const LEAP: usize = 0xB;

#[derive(Clone)]
pub(super) struct Tama5 {
    /// The register the last A001 write selected.
    sel: u8,
    /// Register 0 (RA14-RA17) and register 1 bit 0 (RA18).
    romb: u8,
    /// Data in: register 4 (low nybble) and 5 (high).
    data_in: u8,
    /// Register 6: the command's high nybble.
    cmd_hi: u8,
    /// Data out: register C (low nybble) and D (high).
    data_out: u8,
    /// The TAMA6's minutes and hours (BCD, tens in the high nybble).
    time: [u8; 2],
    /// The TAMA6's event table: eight alarm times, minutes then hours.
    events: [u8; 16],
    rtc: Tc8521,
}

/// The TC8521AM as the TAMA6 reaches it.
#[derive(Clone)]
struct Tc8521 {
    pages: [[u8; 13]; 4],
    /// PAGE register bits 2-3.
    enables: u8,
    /// Dots into the current second.
    subsecond: u32,
}

impl Tama5 {
    pub(super) fn new() -> Self {
        Tama5 {
            sel: 0,
            romb: 0,
            data_in: 0,
            cmd_hi: 0,
            data_out: 0,
            time: [0; 2],
            events: [0; 16],
            rtc: Tc8521 {
                pages: [[0; 13]; 4],
                enables: 0,
                subsecond: 0,
            },
        }
    }

    pub(super) fn rom_bank(&self) -> usize {
        usize::from(self.romb)
    }

    /// A000-BFFF, decoded on A0 alone: A001 selects a register, A000 reads
    /// it. Only D0-D3 are driven. Register A reads 1, "ready" (forum: $F1 /
    /// $A1 with the high nybble open bus). The game waits for bits 0-1 = 01
    /// before every exchange (00:1A7D) and reads results only after that
    /// wait; commands finish at once here. C and D read data out. Nothing
    /// describes the other reads, and the game makes none.
    pub(super) fn read(&self, addr: u16, open_bus: u8) -> (u8, bool) {
        let nybble = match (addr & 1, self.sel) {
            (0, 0xA) => 1,
            (0, 0xC) => self.data_out & 0x0F,
            (0, 0xD) => self.data_out >> 4,
            _ => return (open_bus, false),
        };
        (open_bus & 0xF0 | nybble, true)
    }

    /// A001 selects a register; A000 writes it. Writing register 7 runs
    /// the command it completes (forum: "Write takes place at the end").
    pub(super) fn write(&mut self, addr: u16, value: u8, ram: &mut [u8]) {
        let v = value & 0x0F;
        if addr & 1 != 0 {
            self.sel = v;
            return;
        }
        match self.sel {
            0x0 => self.romb = self.romb & 0x10 | v,
            0x1 => self.romb = self.romb & 0x0F | (v & 1) << 4,
            0x4 => self.data_in = self.data_in & 0xF0 | v,
            0x5 => self.data_in = self.data_in & 0x0F | v << 4,
            0x6 => self.cmd_hi = v,
            0x7 => self.execute(self.cmd_hi << 4 | v, ram),
            _ => {}
        }
    }

    /// Forum command ranges: $00-$1F RAM write, $20-$3F RAM read, $4x/$5x
    /// TAMA6 clock commands, $80-$87 transparent RTC access (bit 0 read,
    /// bits 1-2 page, register number in $4, value in $5). The game's
    /// driver pins the rest. An RTC read lands in C (00:1B56). Minutes and
    /// hours pass through a TAMA6 buffer, BCD with tens in the high nybble:
    /// $44/$45 fill it and $42 writes it to the clock (00:1CDF); $43 loads
    /// it from the clock and $46/$47 read it (00:1D51). $60-$6F fill the
    /// event table, $70-$7F read it back (00:1E51, 00:1EAF), and $52 counts
    /// the events that fired (04:7419).
    fn execute(&mut self, cmd: u8, ram: &mut [u8]) {
        let (data, lo, hi) = (self.data_in, self.data_in & 0x0F, self.data_in >> 4);
        let rtc = &mut self.rtc;
        match cmd {
            0x00..=0x1F => ram[usize::from(cmd)] = data,
            0x20..=0x3F => self.data_out = ram[usize::from(cmd & 0x1F)],
            0x40 => rtc.enables &= !TIMER_ENABLE,
            0x41 => {
                rtc.enables |= TIMER_ENABLE;
                rtc.pages[0][SEC..SEC + 2].fill(0);
            }
            0x42 => {
                for (at, v) in [MIN, HOUR].into_iter().zip(self.time) {
                    rtc.write(0, at, v & 0x0F);
                    rtc.write(0, at + 1, v >> 4);
                }
            }
            0x43 => self.time = [MIN, HOUR].map(|at| rtc.pages[0][at + 1] << 4 | rtc.pages[0][at]),
            0x44 | 0x45 => self.time[usize::from(cmd & 1)] = data,
            0x46 | 0x47 => self.data_out = self.time[usize::from(cmd & 1)],
            0x50 => rtc.enables &= !ALARM_ENABLE,
            0x51 => rtc.enables |= ALARM_ENABLE,
            // No event comparator or buzzer is modelled, so none fires.
            0x52 => self.data_out = 0,
            0x60..=0x6F => self.events[usize::from(cmd & 0x0F)] = data,
            0x70..=0x7F => self.data_out = self.events[usize::from(cmd & 0x0F)],
            0x80..=0x87 => {
                let (page, reg) = (usize::from(cmd >> 1 & 3), usize::from(lo));
                if cmd & 1 == 0 {
                    rtc.write(page, reg, hi);
                } else {
                    self.data_out = rtc.read(page, reg);
                }
            }
            // $53, $54 (the game sends both) and the rest: effect unknown.
            _ => {}
        }
    }

    pub(super) fn tick(&mut self, dots: u32) {
        self.rtc.tick(dots);
    }

    /// The battery block: see [`TAMA5_SAVE_LEN`].
    pub(super) fn save_block(&self) -> Vec<u8> {
        let rtc = &self.rtc;
        let mut out = rtc.pages.concat();
        out.push(rtc.enables);
        out.extend_from_slice(&rtc.subsecond.to_le_bytes());
        out.extend_from_slice(&self.time);
        out.extend_from_slice(&self.events);
        out
    }

    /// Restore a [`Self::save_block`], or a clock block alone (the TAMA6
    /// part keeps its values). Returns whether it was one.
    pub(super) fn load_block(&mut self, block: &[u8]) -> bool {
        if block.len() != TAMA5_SAVE_LEN && block.len() != CLOCK_LEN {
            return false;
        }
        let (clock, tama6) = block.split_at(CLOCK_LEN);
        let rtc = &mut self.rtc;
        for (page, chunk) in (0..4).zip(clock.chunks_exact(13)) {
            for (reg, &n) in chunk.iter().enumerate() {
                rtc.write(page, reg, n);
            }
        }
        rtc.enables = clock[52] & (ALARM_ENABLE | TIMER_ENABLE);
        rtc.subsecond = u32::from_le_bytes(clock[53..].try_into().unwrap()) % CYCLES_PER_SECOND;
        if let Some((time, events)) = tama6.split_first_chunk() {
            self.time = *time;
            self.events.copy_from_slice(events);
        }
        true
    }

    pub(super) fn write_state(&self, w: &mut Writer) {
        for v in [
            self.sel,
            self.romb,
            self.data_in,
            self.cmd_hi,
            self.data_out,
        ] {
            w.u8(v);
        }
        w.bytes(&self.save_block());
    }

    pub(super) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.sel = r.u8()? & 0x0F;
        self.romb = r.u8()? & 0x1F;
        self.data_in = r.u8()?;
        self.cmd_hi = r.u8()? & 0x0F;
        self.data_out = r.u8()?;
        // Version 35 added the TAMA6 buffer and event table.
        let len = if r.version() >= 35 {
            TAMA5_SAVE_LEN
        } else {
            CLOCK_LEN
        };
        self.load_block(&r.bytes_vec(len)?);
        Ok(())
    }
}

impl Tc8521 {
    /// Registers 0-C of `page`; D is the PAGE register; TEST (E) and RESET
    /// (F) are not readable (forum: they read 0).
    fn read(&self, page: usize, reg: usize) -> u8 {
        match reg {
            0x0..=0xC => self.pages[page][reg],
            0xD => self.enables | page as u8,
            _ => 0,
        }
    }

    /// Registers 0-C keep their wired bits. The TAMA6 filters writes to D
    /// and F (forum); a TEST write is dropped too (no test mode modelled).
    fn write(&mut self, page: usize, reg: usize, value: u8) {
        let bits = match page {
            0 => TIMER_BITS,
            1 => ALARM_BITS,
            _ => [0xF; 13],
        };
        if let Some(&mask) = bits.get(reg) {
            self.pages[page][reg] = value & mask;
        }
    }

    /// Wall time in dots; the clock counts only with TIMER ENABLE set.
    fn tick(&mut self, dots: u32) {
        if self.enables & TIMER_ENABLE == 0 {
            return;
        }
        let total = u64::from(self.subsecond) + u64::from(dots);
        self.subsecond = (total % u64::from(CYCLES_PER_SECOND)) as u32;
        for _ in 0..total / u64::from(CYCLES_PER_SECOND) {
            self.step_second();
        }
    }

    /// One second: the BCD counters carry seconds into minutes, hours and
    /// the date.
    fn step_second(&mut self) {
        let t = &mut self.pages[0];
        if count(t, SEC, 0x59, 0x00) && count(t, MIN, 0x59, 0x00) && self.step_hour() {
            self.step_day();
        }
    }

    /// 24-hour mode counts 00-23. In 12-hour mode the hour tens digit's
    /// bit 1 is PM (forum) and the hours run 12, 1 ... 11; 11 PM carries
    /// into the next day.
    fn step_hour(&mut self) -> bool {
        let h24 = self.pages[1][H24] & 1 != 0;
        let t = &mut self.pages[0];
        if h24 {
            return count(t, HOUR, 0x23, 0x00);
        }
        let pm = t[HOUR + 1] & 0x2 != 0;
        let (hour, pm, carry) = match (t[HOUR + 1] & 0x1) << 4 | t[HOUR] {
            0x11 => (0x12, !pm, pm),
            0x12 => (0x01, pm, false),
            h => (bcd_inc(h), pm, false),
        };
        t[HOUR] = hour & 0x0F;
        t[HOUR + 1] = (hour >> 4 & 0x1) | u8::from(pm) << 1;
        carry
    }

    /// The day of week (0-6), then day, month and year, the year carry
    /// stepping the leap-year counter. February has 29 days when it is 0.
    fn step_day(&mut self) {
        let leap = self.pages[1][LEAP] == 0;
        let t = &mut self.pages[0];
        t[WEEKDAY] = if t[WEEKDAY] >= 6 { 0 } else { t[WEEKDAY] + 1 };
        let last = match t[MONTH + 1] << 4 | t[MONTH] {
            0x02 if leap => 0x29,
            0x02 => 0x28,
            0x04 | 0x06 | 0x09 | 0x11 => 0x30,
            _ => 0x31,
        };
        if count(t, DAY, last, 0x01) && count(t, MONTH, 0x12, 0x01) && count(t, YEAR, 0x99, 0x00) {
            self.pages[1][LEAP] = (self.pages[1][LEAP] + 1) & 0x3;
        }
    }
}

/// Step the two-digit BCD field whose ones digit is `t[i]` (tens at
/// `t[i + 1]`): past `last` it restarts at `first` and carries. Digits
/// outside BCD count on in binary; the forum's (unconfirmed) probes of them
/// show other carries, not modelled.
fn count(t: &mut [u8; 13], i: usize, last: u8, first: u8) -> bool {
    let v = t[i + 1] << 4 | t[i];
    let (v, carry) = if v == last {
        (first, true)
    } else {
        (bcd_inc(v), false)
    };
    t[i] = v & TIMER_BITS[i];
    t[i + 1] = v >> 4 & TIMER_BITS[i + 1];
    carry
}

fn bcd_inc(v: u8) -> u8 {
    if v & 0x0F == 9 {
        (v & 0xF0).wrapping_add(0x10)
    } else {
        v.wrapping_add(1)
    }
}
