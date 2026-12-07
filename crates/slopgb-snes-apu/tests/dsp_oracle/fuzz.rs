// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Seeded S-DSP streams for the oracle differential: random BRR sources
//! (every filter and shift, loop and end flags), voices in every ADSR and GAIN
//! mode, key-on and key-off, pitch modulation, noise, and echo (FIR taps,
//! feedback, EDL, ESA, write-disable), with register and RAM writes at random
//! samples. Register addresses: fullsnes "SNES APU DSP Registers".

use crate::stream::{Event, Item, Stream};

pub const SAMPLES: u32 = 4096;

const MVOLL: u8 = 0x0C;
const MVOLR: u8 = 0x1C;
const EVOLL: u8 = 0x2C;
const EVOLR: u8 = 0x3C;
const KON: u8 = 0x4C;
const KOF: u8 = 0x5C;
const FLG: u8 = 0x6C;
const ENDX: u8 = 0x7C;
const EFB: u8 = 0x0D;
const PMON: u8 = 0x2D;
const NON: u8 = 0x3D;
const EON: u8 = 0x4D;
const DIR: u8 = 0x5D;
const ESA: u8 = 0x6D;
const EDL: u8 = 0x7D;

/// Per-voice register `off` (`VOLL`=0 ... `GAIN`=7) of voice `v`; `FIRn` is
/// `vreg(n, 0x0F)`.
fn vreg(v: u8, off: u8) -> u8 {
    v << 4 | off
}

/// splitmix64.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn byte(&mut self) -> u8 {
        self.next() as u8
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// One BRR sample: 1-12 nine-byte blocks (header `shift << 4 | filter << 2 |
/// loop << 1 | end`, then 16 nibbles). The last block always ends, looping or
/// not; an earlier block ends now and then.
pub fn brr_source(rng: &mut Rng) -> Vec<u8> {
    let blocks = 1 + rng.below(12) as usize;
    let mut out = Vec::with_capacity(blocks * 9);
    for i in 0..blocks {
        let flags = if i + 1 == blocks {
            1 | (rng.below(2) as u8) << 1
        } else if rng.chance(5) {
            rng.below(4) as u8
        } else {
            0
        };
        out.push((rng.below(16) as u8) << 4 | (rng.below(4) as u8) << 2 | flags);
        let style = rng.below(5);
        for _ in 0..8 {
            out.push(match style {
                0 => [0x77, 0x88, 0x7F, 0x80, 0xF7, 0x08][rng.below(6) as usize],
                1 => [0x00, 0x11, 0xFF, 0x1F, 0xF1, 0x01, 0x10][rng.below(7) as usize],
                _ => rng.byte(),
            });
        }
    }
    out
}

struct Gen {
    rng: Rng,
    events: Vec<Event>,
    sources: u8,
}

impl Gen {
    fn reg(&mut self, sample: u32, reg: u8, val: u8) {
        self.events.push(Event {
            sample,
            item: Item::Reg { reg, val },
        });
    }

    fn ram(&mut self, sample: u32, addr: u16, bytes: Vec<u8>) {
        self.events.push(Event {
            sample,
            item: Item::Ram { addr, bytes },
        });
    }

    /// Sample directory at `DIR`, its BRR sources at random addresses, and
    /// sometimes non-zero echo-buffer contents to start from.
    fn memory(&mut self, echo_page: u8) {
        let dir = self.rng.byte();
        self.reg(0, DIR, dir);
        let mut directory = Vec::new();
        for _ in 0..self.sources {
            let start = self.rng.next() as u16;
            let brr = brr_source(&mut self.rng);
            let blocks = (brr.len() / 9) as u64;
            let loop_addr = if self.rng.chance(10) {
                self.rng.next() as u16
            } else {
                start.wrapping_add(9 * self.rng.below(blocks) as u16)
            };
            self.ram(0, start, brr);
            directory.extend(start.to_le_bytes());
            directory.extend(loop_addr.to_le_bytes());
        }
        self.ram(0, u16::from(dir) << 8, directory);
        if self.rng.chance(30) {
            let len = 4 * (1 + self.rng.below(512)) as usize;
            let bytes = (0..len).map(|_| self.rng.byte()).collect();
            self.ram(0, u16::from(echo_page) << 8, bytes);
        }
    }

    fn pitch(&mut self) -> u16 {
        match self.rng.below(10) {
            0..=3 => self.rng.next() as u16 & 0x3FFF,
            4..=7 => 0x0400 + self.rng.below(0x1C00) as u16,
            8 => 0x1000,
            // The register's two top bits are stored but not part of the pitch.
            _ => [0x0000, 0x0001, 0x3FFF, 0xFFFF][self.rng.below(4) as usize],
        }
    }

    fn set_pitch(&mut self, at: u32, v: u8) {
        let p = self.pitch();
        self.reg(at, vreg(v, 2), p as u8);
        self.reg(at, vreg(v, 3), (p >> 8) as u8);
    }

    fn srcn(&mut self) -> u8 {
        if self.rng.chance(10) {
            self.rng.byte()
        } else {
            self.rng.below(u64::from(self.sources)) as u8
        }
    }

    /// Volumes, pitch, source and the envelope: ADSR1 bit 7 picks ADSR, GAIN
    /// bit 7 direct or one of its four modes, all uniformly.
    fn voice(&mut self, v: u8) {
        for off in [0, 1, 5, 6, 7] {
            let val = self.rng.byte();
            self.reg(0, vreg(v, off), val);
        }
        self.set_pitch(0, v);
        let s = self.srcn();
        self.reg(0, vreg(v, 4), s);
    }

    fn globals(&mut self, echo_page: u8) {
        let noise_rate = self.rng.below(32) as u8;
        let echo_off = if self.rng.chance(25) { 0x20 } else { 0 };
        let mute = if self.rng.chance(3) { 0x40 } else { 0 };
        self.reg(0, FLG, noise_rate | echo_off | mute);
        for reg in [MVOLL, MVOLR, EVOLL, EVOLR, EFB] {
            let val = self.rng.byte();
            self.reg(0, reg, val);
        }
        let sane_fir = self.rng.chance(50);
        for n in 0..8 {
            let tap = match (sane_fir, n) {
                (false, _) => self.rng.byte(),
                (true, 0) => 0x7F - self.rng.below(0x20) as u8,
                (true, _) => (self.rng.below(64) as i8 - 32) as u8,
            };
            self.reg(0, vreg(n, 0x0F), tap);
        }
        let modulated = if self.rng.chance(30) {
            self.rng.byte()
        } else {
            0
        };
        let non = if self.rng.chance(20) {
            self.rng.byte() & self.rng.byte()
        } else {
            0
        };
        let echo_on = if self.rng.chance(60) {
            self.rng.byte()
        } else {
            0
        };
        self.reg(0, PMON, modulated);
        self.reg(0, NON, non);
        self.reg(0, EON, echo_on);
        self.reg(0, ESA, echo_page);
        let delay = if self.rng.chance(10) {
            self.rng.byte()
        } else {
            self.rng.below(16) as u8
        };
        self.reg(0, EDL, delay);
    }

    /// One write (or a key-off/key-on pair) at sample `at`.
    fn event(&mut self, at: u32) {
        let v = self.rng.below(8) as u8;
        match self.rng.below(100) {
            0..=19 => {
                let mask = self.rng.byte() & self.rng.byte() | 1 << v;
                self.reg(at, KON, mask);
            }
            20..=31 => {
                let mask = if self.rng.chance(50) {
                    0
                } else {
                    self.rng.byte()
                };
                self.reg(at, KOF, mask);
            }
            32..=46 => self.set_pitch(at, v),
            47..=54 => {
                let (off, val) = (self.rng.below(2) as u8, self.rng.byte());
                self.reg(at, vreg(v, off), val);
            }
            55..=64 => {
                let (off, val) = (5 + self.rng.below(3) as u8, self.rng.byte());
                self.reg(at, vreg(v, off), val);
            }
            65..=67 => {
                let s = self.srcn();
                self.reg(at, vreg(v, 4), s);
            }
            68..=77 => self.global(at),
            78..=80 => {
                let val = self.rng.byte();
                self.reg(at, ENDX, val);
            }
            81..=86 => {
                let (reg, val) = (self.rng.byte(), self.rng.byte());
                self.reg(at, reg, val);
            }
            87..=93 => {
                let addr = self.rng.next() as u16;
                let bytes = (0..1 + self.rng.below(16))
                    .map(|_| self.rng.byte())
                    .collect();
                self.ram(at, addr, bytes);
            }
            _ => {
                let mask = self.rng.byte() | 1 << v;
                self.reg(at, KOF, mask);
                self.reg(at, KOF, 0);
                self.reg(at, KON, mask);
            }
        }
    }

    fn global(&mut self, at: u32) {
        let val = self.rng.byte();
        let reg = match self.rng.below(12) {
            0 => {
                // Noise rate and echo-write-disable mostly; mute and soft reset rarely.
                let keep = if self.rng.chance(10) { 0xE0 } else { 0x20 };
                self.reg(at, FLG, val & (0x1F | keep));
                return;
            }
            1 => PMON,
            2 => NON,
            3 => EON,
            4 => EFB,
            5 => vreg(self.rng.below(8) as u8, 0x0F),
            6 => EDL,
            7 => ESA,
            8 => [MVOLL, MVOLR][self.rng.below(2) as usize],
            9 => [EVOLL, EVOLR][self.rng.below(2) as usize],
            10 => DIR,
            _ => FLG,
        };
        self.reg(at, reg, val);
    }
}

/// The stream for `seed`: `SAMPLES` samples, set up at sample 0 (memory,
/// every voice, the globals, a key-on in the first 16 samples), then 10-160
/// writes at random samples.
pub fn stream(seed: u64) -> Stream {
    let mut g = Gen {
        rng: Rng(seed ^ 0xD5B0_A11D_0000_0000),
        events: Vec::new(),
        sources: 0,
    };
    g.sources = 1 + g.rng.below(8) as u8;
    let echo_page = g.rng.byte();
    g.memory(echo_page);
    for v in 0..8 {
        g.voice(v);
    }
    g.globals(echo_page);
    let first_kon = g.rng.byte() | 1 << g.rng.below(8);
    let at = g.rng.below(16) as u32;
    g.reg(at, KON, first_kon);
    for _ in 0..10 + g.rng.below(151) {
        let at = g.rng.below(u64::from(SAMPLES)) as u32;
        g.event(at);
    }
    // Stable: writes of one sample keep the order they were made in.
    g.events.sort_by_key(|e| e.sample);
    Stream {
        name: format!("seed{seed}"),
        samples: SAMPLES,
        events: g.events,
    }
}
