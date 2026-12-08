// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The APU's registers, FF10-FF3F (Pan Docs `Audio_Registers.md`): reads
//! with their unused bits set, writes and their side effects, and NR52's
//! power switch.

use super::*;

/// Bits that read 1 whatever was written, FF10-FF2F (Pan Docs "Audio
/// Registers"; FF15, FF1F and FF27-FF2F are not registers).
const READ_OR: [u8; 32] = [
    0x80, 0x3F, 0x00, 0xFF, 0xBF, // NR10-NR14
    0xFF, 0x3F, 0x00, 0xFF, 0xBF, // -, NR21-NR24
    0x7F, 0xFF, 0x9F, 0xFF, 0xBF, // NR30-NR34
    0xFF, 0xFF, 0x00, 0x00, 0xBF, // -, NR41-NR44
    0x00, 0x00, 0x70, // NR50-NR52
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
];

impl Apu {
    /// Read FF10-FF3F (unused bits read 1, wave RAM access rules apply).
    /// Called by the I/O read dispatch in the CPU's read M-cycle, after
    /// that cycle's [`Self::tick`]; the byte is the CPU's read value.
    pub fn read(&self, addr: u16) -> u8 {
        if addr >= 0xFF30 {
            return self.ch3.read_ram(usize::from(addr - 0xFF30));
        }
        let u = &self.units;
        let len_en = |l: &length::LengthCounter| u8::from(l.enabled) << 6;
        let value = match addr {
            0xFF10 => u.sweep.reg,
            0xFF11 => u.ch1.duty << 6,
            0xFF12 => u.ch1.env.reg,
            0xFF14 => len_en(&u.ch1.length),
            0xFF16 => u.ch2.duty << 6,
            0xFF17 => u.ch2.env.reg,
            0xFF19 => len_en(&u.ch2.length),
            0xFF1A => u8::from(self.ch3.dac) << 7,
            0xFF1C => self.ch3.volume_code << 5,
            0xFF1E => len_en(&self.ch3.length),
            0xFF21 => u.ch4.env.reg,
            0xFF22 => u.ch4.reg,
            0xFF23 => len_en(&u.ch4.length),
            0xFF24 => self.nr50,
            0xFF25 => self.nr51,
            0xFF26 => {
                u8::from(u.powered) << 7
                    | u8::from(u.ch4.on) << 3
                    | u8::from(self.ch3.enabled) << 2
                    | u8::from(u.ch2.on) << 1
                    | u8::from(u.ch1.on)
            }
            _ => 0,
        };
        value | READ_OR[usize::from(addr - 0xFF10)]
    }

    /// Write FF10-FF3F. Called by the I/O write dispatch in the CPU's
    /// write M-cycle, after that cycle's [`Self::tick`]. NR52 and wave RAM
    /// accept writes while the APU is powered off; the other registers
    /// ignore them (the length counters stay writable on DMG).
    pub fn write(&mut self, addr: u16, value: u8) {
        if addr >= 0xFF30 {
            self.ch3.write_ram(usize::from(addr - 0xFF30), value);
            return;
        }
        if addr == 0xFF26 {
            self.write_nr52(value);
            return;
        }
        if !self.units.powered {
            // DMG: the length counters are not part of the power switch
            // (Pan Docs NR52).
            if !self.cgb {
                match addr {
                    0xFF11 => self.units.ch1.length.load(value & 0x3F),
                    0xFF16 => self.units.ch2.length.load(value & 0x3F),
                    0xFF1B => self.ch3.length.load(value),
                    0xFF20 => self.units.ch4.length.load(value & 0x3F),
                    _ => {}
                }
            }
            return;
        }
        match addr {
            0xFF10..=0xFF14 => self.write_ch1(addr, value),
            0xFF16..=0xFF19 => self.write_ch2(addr, value),
            0xFF1A..=0xFF1E => self.write_ch3(addr, value),
            0xFF20..=0xFF23 => self.write_ch4(addr, value),
            0xFF24 => self.nr50 = value,
            0xFF25 => self.nr51 = value,
            _ => {}
        }
    }

    fn write_ch1(&mut self, addr: u16, value: u8) {
        let u = &mut self.units;
        match addr {
            0xFF10 => {
                // Clearing the subtract mode after a subtraction has been
                // calculated disables the channel (Pan Docs §Obscure
                // Behavior; blargg `dmg_sound` 05).
                if u.sweep.negated && value & 8 == 0 && u.sweep.reg & 8 != 0 {
                    u.ch1.on = false;
                }
                u.sweep.reg = value;
            }
            0xFF11 => {
                u.ch1.duty = value >> 6;
                u.ch1.length.load(value & 0x3F);
            }
            0xFF12 => {
                let c = u.revision == Revision::CgbC;
                u.ch1.env.write(value, c);
                if !u.ch1.env.dac_on() {
                    u.ch1.on = false;
                }
            }
            0xFF13 => {
                let open = u.reload_open();
                u.ch1
                    .write_period((u.ch1.period & 0x700) | u16::from(value), open, 0, false);
            }
            _ => {
                let open = u.reload_open();
                u.ch1.write_period(
                    (u.ch1.period & 0xFF) | u16::from(value & 7) << 8,
                    open,
                    u.step_back_open(),
                    value & 0x80 == 0,
                );
                let next = u.seq.next_clocks_length();
                if u.ch1
                    .length
                    .write_nrx4(value & 0x40 != 0, value & 0x80 != 0, next)
                {
                    u.ch1.on = false;
                }
                if value & 0x80 != 0 {
                    let delay = u.start_delay(&u.ch1);
                    u.ch1.trigger(delay, u.odd, u.revision);
                    if !u.sweep.trigger(u.ch1.period) {
                        u.ch1.on = false;
                    }
                }
            }
        }
    }

    fn write_ch2(&mut self, addr: u16, value: u8) {
        let u = &mut self.units;
        match addr {
            0xFF16 => {
                u.ch2.duty = value >> 6;
                u.ch2.length.load(value & 0x3F);
            }
            0xFF17 => {
                let c = u.revision == Revision::CgbC;
                u.ch2.env.write(value, c);
                if !u.ch2.env.dac_on() {
                    u.ch2.on = false;
                }
            }
            0xFF18 => {
                let open = u.reload_open();
                u.ch2
                    .write_period((u.ch2.period & 0x700) | u16::from(value), open, 0, false);
            }
            _ => {
                let open = u.reload_open();
                u.ch2.write_period(
                    (u.ch2.period & 0xFF) | u16::from(value & 7) << 8,
                    open,
                    u.step_back_open(),
                    value & 0x80 == 0,
                );
                let next = u.seq.next_clocks_length();
                if u.ch2
                    .length
                    .write_nrx4(value & 0x40 != 0, value & 0x80 != 0, next)
                {
                    u.ch2.on = false;
                }
                if value & 0x80 != 0 {
                    let delay = u.start_delay(&u.ch2);
                    u.ch2.trigger(delay, u.odd, u.revision);
                }
            }
        }
    }

    fn write_ch3(&mut self, addr: u16, value: u8) {
        let ch3 = &mut self.ch3;
        match addr {
            0xFF1A => {
                ch3.dac = value & 0x80 != 0;
                if !ch3.dac {
                    ch3.enabled = false;
                }
            }
            0xFF1B => ch3.length.load(value),
            0xFF1C => ch3.volume_code = (value >> 5) & 3,
            0xFF1D => ch3.freq = (ch3.freq & 0x700) | u16::from(value),
            _ => {
                ch3.freq = (ch3.freq & 0xFF) | u16::from(value & 7) << 8;
                let next = self.units.seq.next_clocks_length();
                if ch3
                    .length
                    .write_nrx4(value & 0x40 != 0, value & 0x80 != 0, next)
                {
                    ch3.enabled = false;
                }
                if value & 0x80 != 0 {
                    ch3.trigger();
                }
            }
        }
    }

    fn write_ch4(&mut self, addr: u16, value: u8) {
        let u = &mut self.units;
        match addr {
            0xFF20 => u.ch4.length.load(value & 0x3F),
            0xFF21 => {
                let c = u.revision == Revision::CgbC;
                u.ch4.env.write(value, c);
                if !u.ch4.env.dac_on() {
                    u.ch4.on = false;
                }
            }
            0xFF22 => {
                let (rev, phase) = (u.revision, u.phase);
                u.ch4.write_nr43(value, rev, phase);
            }
            _ => {
                let next = u.seq.next_clocks_length();
                if u.ch4
                    .length
                    .write_nrx4(value & 0x40 != 0, value & 0x80 != 0, next)
                {
                    u.ch4.on = false;
                }
                if value & 0x80 != 0 {
                    let (rev, phase, odd, ds) = (u.revision, u.phase, u.odd, u.double_speed);
                    u.ch4.trigger(rev, phase, odd, ds);
                }
            }
        }
    }

    /// NR52: only bit 7 is writable. Power-off is the APU reset: every
    /// channel register and unit clears (the DMG keeps its length
    /// counters), wave RAM and the divider are untouched. Power-on
    /// releases the clocks and the sequencer from reset.
    fn write_nr52(&mut self, value: u8) {
        let on = value & 0x80 != 0;
        let u = &mut self.units;
        if on == u.powered {
            return;
        }
        u.powered = on;
        if on {
            // Power-on clears the wave channel's sample buffer; its position
            // survives (oracle; same-suite `channel_3_delay` retriggers after
            // a power cycle and reads 0 until the first fetch).
            self.ch3.sample_byte = 0;
            let u = &mut self.units;
            u.seq.reset();
            u.phase = 0;
            let dmg = u.revision == Revision::Dmg;
            u.ch4.power_on(dmg);
            if u.revision != Revision::CgbC {
                u.odd = false;
            }
            return;
        }
        if u.revision == Revision::CgbC {
            u.odd = false;
        }
        let clear_length = self.cgb;
        u.ch1.power_off(clear_length);
        u.ch2.power_off(clear_length);
        u.ch4.power_off(clear_length);
        u.sweep = Sweep::default();
        self.ch3.power_off(clear_length);
        self.nr50 = 0;
        self.nr51 = 0;
    }
}
