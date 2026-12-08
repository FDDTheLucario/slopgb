// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// The window save-state fixtures: each scenario's ROM, the builds it is saved
// from and the continuation a loaded state must reproduce.
// Shared, by `include!`, by `mkstate.rs` (the generator `regen.sh` builds
// against each historical commit) and by a loader test, so it uses only the
// API every version since v1 has. See README.md.

use slopgb_core::{GameBoy, Model};

/// One fixture scenario: a ROM, the model it runs on and the builds (labels
/// of `regen.sh`) it is saved from.
pub struct Scenario {
    pub name: &'static str,
    pub model: Model,
    pub model_name: &'static str,
    pub rom: fn() -> Vec<u8>,
    pub labels: &'static [&'static str],
    /// Steps from power-on before a save point may be taken.
    pub warmup_steps: u32,
    /// Steps the generator searches before giving up.
    pub max_steps: u32,
    /// Steps the continuation runs after the save point (see [`continuation`]).
    pub cont_steps: u32,
}

/// The builds that write each window layout: v1, v2-v13, v14-v15, v16-v24,
/// v25-v35 (two sub-ranges of the latch's dot), v36-v37.
const ALL: &[&str] = &["v01", "v13", "v15", "v24", "v27", "v30", "v35", "v36", "v37"];
/// The builds whose window-Y lag byte holds a CGB write's lag.
const LAG: &[&str] = &["v27", "v30", "v35", "v36", "v37"];

pub fn scenarios() -> Vec<Scenario> {
    let s = |name, model, model_name, rom, labels, cont_steps| Scenario {
        name,
        model,
        model_name,
        rom,
        labels,
        warmup_steps: 500_000,
        max_steps: 2_000_000,
        cont_steps,
    };
    vec![
        s("wy_latched", Model::Dmg, "dmg", rom_window as fn() -> Vec<u8>, ALL, 50_000),
        s("wy_latched_cgb", Model::Cgb, "cgb", rom_window, ALL, 50_000),
        s("win_mode3", Model::Dmg, "dmg", rom_window, ALL, 50_000),
        s("win_mode3_cgb", Model::Cgb, "cgb", rom_window, ALL, 50_000),
        s("wx166_hblank", Model::Dmg, "dmg", rom_wx166, ALL, 50_000),
        s("wx166_mode2", Model::Dmg, "dmg", rom_wx166, ALL, 50_000),
        s("wy_lag_cgb", Model::Cgb, "cgb", rom_wy_lag, LAG, 50_000),
    ]
}

const FNV0: u64 = 0xCBF2_9CE4_8422_2325;

fn fnv(h: u64, bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes
        .into_iter()
        .fold(h, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3))
}

/// PC, SP, A, F, B, C, D, E, H, L.
fn regs(gb: &GameBoy) -> Vec<u8> {
    let r = gb.cpu_regs();
    let mut v = Vec::new();
    v.extend_from_slice(&r.pc.to_le_bytes());
    v.extend_from_slice(&r.sp.to_le_bytes());
    v.extend_from_slice(&[r.a, r.f(), r.b, r.c, r.d, r.e, r.h, r.l]);
    v
}

/// What one instruction step leaves: the registers, the dots since the
/// save point, DIV, TIMA, IF and LY.
fn step_sig(gb: &GameBoy, c0: u64) -> Vec<u8> {
    let mut v = regs(gb);
    v.extend_from_slice(&(gb.cycles() - c0).to_le_bytes());
    v.extend([0xFF04, 0xFF05, 0xFF0F, 0xFF44].map(|a| gb.debug_read(a)));
    v
}

/// Run `steps` instruction steps from a save point and describe them: a hash
/// of every step's [`step_sig`] up to steps 8, 64 and 512, the picture at each
/// of the first two frame ends (the step it ended on), then at `steps` the
/// dots elapsed, the registers, WRAM, HRAM and the frame.
pub fn continuation(gb: &mut GameBoy, steps: u32) -> String {
    let c0 = gb.cycles();
    let mut h = FNV0;
    let mut out = String::new();
    let mut frames = 0;
    for i in 1..=steps.max(512) {
        let f0 = gb.frame_count();
        gb.step();
        if gb.frame_count() != f0 && frames < 2 {
            frames += 1;
            let pixels = gb.frame().iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<_>>();
            out += &format!("frame{frames}@{i}={:016x}\n", fnv(FNV0, pixels));
        }
        if i <= 512 {
            h = fnv(h, step_sig(gb, c0));
        }
        if [8, 64, 512].contains(&i) {
            out += &format!("steps{i}={h:016x}\n");
        }
        if i == steps.max(512) {
            let ram = |lo: u16, hi: u16| fnv(FNV0, (lo..=hi).map(|a| gb.debug_read(a)));
            let pixels = gb.frame().iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<_>>();
            out += &format!(
                "end{i}: dots=+{} regs={:016x} wram={:016x} hram={:016x} ie={:02x} log={:016x}\n",
                gb.cycles() - c0,
                fnv(FNV0, regs(gb)),
                ram(0xC000, 0xDFFF),
                ram(0xFF80, 0xFFFE),
                gb.debug_read(0xFFFF),
                ram(0xC000, 0xC1FF),
            );
            out += &format!("end{i}.frame={:016x}\n", fnv(FNV0, pixels));
        }
    }
    out
}

// ---- ROM building -------------------------------------------------------

/// WRAM: $C000 the log index, $C001 the iteration counter, $C100-$C1FF the
/// log ring the handlers write.
const LOG_IDX: u16 = 0xC000;
const COUNTER: u16 = 0xC001;
/// A 64-NOP sled at $0700 ending in `ret`; `jp hl` at $0750.
const SLED: u16 = 0x0700;
const TRAMP: u16 = 0x0750;
/// The handlers' entry points (the vectors jump here).
const VBLANK_H: u16 = 0x0400;
const STAT_H: u16 = 0x0480;
const TIMER_H: u16 = 0x0500;

struct Asm {
    rom: Vec<u8>,
    written: Vec<bool>,
    at: usize,
}

impl Asm {
    fn new() -> Self {
        let mut a = Self { rom: vec![0; 0x8000], written: vec![false; 0x8000], at: 0 };
        for (vec, target) in [(0x40, VBLANK_H), (0x48, STAT_H), (0x50, TIMER_H)] {
            a.org(vec);
            a.jp(target);
        }
        a.org(0x58);
        a.b(&[0xD9]); // serial: reti
        a.org(0x60);
        a.b(&[0xD9]); // joypad: reti
        a.org(SLED);
        a.b(&[0x00; 64]);
        a.b(&[0xC9]); // ret
        a.org(TRAMP);
        a.b(&[0xE9]); // jp hl
        a.org(0x100);
        a.b(&[0x00]);
        a.jp(0x150);
        a.org(0x150);
        a
    }
    fn org(&mut self, at: u16) {
        self.at = usize::from(at);
    }
    fn here(&self) -> u16 {
        self.at as u16
    }
    fn b(&mut self, bytes: &[u8]) {
        for &x in bytes {
            assert!(!self.written[self.at], "code overlaps at {:04x}", self.at);
            self.written[self.at] = true;
            self.rom[self.at] = x;
            self.at += 1;
        }
    }
    fn jp(&mut self, to: u16) {
        let [lo, hi] = to.to_le_bytes();
        self.b(&[0xC3, lo, hi]);
    }
    fn call(&mut self, to: u16) {
        let [lo, hi] = to.to_le_bytes();
        self.b(&[0xCD, lo, hi]);
    }
    /// `jr <cond>, to` (`op` 0x18 always, 0x20 nz, 0x28 z).
    fn jr(&mut self, op: u8, to: u16) {
        let d = i32::from(to) - (self.at as i32 + 2);
        assert!((-128..=127).contains(&d), "jr out of range");
        self.b(&[op, d as i8 as u8]);
    }
    /// `ld a,val ; ldh (port),a`
    fn ldh(&mut self, port: u8, val: u8) {
        self.b(&[0x3E, val, 0xE0, port]);
    }
    /// `ld a,(nn)` / `ld (nn),a`.
    fn ld_a_mem(&mut self, addr: u16) {
        let [lo, hi] = addr.to_le_bytes();
        self.b(&[0xFA, lo, hi]);
    }
    fn ld_mem_a(&mut self, addr: u16) {
        let [lo, hi] = addr.to_le_bytes();
        self.b(&[0xEA, lo, hi]);
    }
    /// Zero `len` bytes from `start`.
    fn clear(&mut self, start: u16, len: u16) {
        let [s0, s1] = start.to_le_bytes();
        let [l0, l1] = len.to_le_bytes();
        self.b(&[0x21, s0, s1, 0x01, l0, l1]);
        self.b(&[0xAF, 0x22, 0x0B, 0x78, 0xB1, 0x20, 0xF9]);
    }
    /// Fill `len` (< 256) bytes from `start` with `first`, `first + step`, ...
    fn fill_seq(&mut self, start: u16, len: u8, first: u8, step: u8) {
        let [s0, s1] = start.to_le_bytes();
        self.b(&[0x21, s0, s1, 0x06, len, 0x3E, first]);
        self.b(&[0x22, 0xC6, step, 0x05, 0x20, 0xFA]);
    }
    /// `ldh a,(LY) ; cp line ; jr nz` until LY reads `line`.
    fn wait_ly(&mut self, line: u8) {
        self.b(&[0xF0, 0x44, 0xFE, line, 0x20, 0xFA]);
    }
    /// Append `ldh a,(p)` for each port of `ports` to the log ring
    /// (clobbers A, HL).
    fn log(&mut self, ports: &[u8]) {
        self.ld_a_mem(LOG_IDX);
        self.b(&[0x6F, 0x26, 0xC1]); // ld l,a ; ld h,$C1
        for &p in ports {
            self.b(&[0xF0, p, 0x22]); // ldh a,(p) ; ld (hl+),a
        }
        self.b(&[0x7D]); // ld a,l
        self.ld_mem_a(LOG_IDX);
    }
    /// Bump the iteration counter and run `64 - (counter & mask)` NOPs
    /// (clobbers A, HL).
    fn sled(&mut self, mask: u8) {
        self.ld_a_mem(COUNTER);
        self.b(&[0x3C]); // inc a
        self.ld_mem_a(COUNTER);
        self.b(&[0xE6, mask, 0x6F, 0x26, (SLED >> 8) as u8]); // and ; ld l,a ; ld h
        self.call(TRAMP);
    }
    /// Zero WRAM and VRAM, sign HRAM and OAM (the generator finds the
    /// stream's interconnect and PPU blocks by them), draw a checkerboard
    /// background, set the palettes. Leaves the LCD off.
    fn init(&mut self) {
        self.b(&[0xF3, 0x31, 0xF0, 0xDF]); // di ; ld sp,$DFF0
        for bank in (1..=7).rev() {
            self.ldh(0x70, bank);
            self.clear(0xD000, 0x1000);
        }
        self.clear(0xC000, 0x1000);
        self.fill_seq(0xFF80, 127, 0xA5, 0x3B);
        self.wait_ly(144);
        self.b(&[0xAF, 0xE0, 0x40]); // xor a ; ldh (40),a
        self.ldh(0x4F, 1);
        self.clear(0x8000, 0x2000);
        self.ldh(0x4F, 0);
        self.clear(0x8000, 0x2000);
        self.fill_seq(0xFE00, 160, 0x11, 0x29);
        // Tile 1 at $8010: alternating $3C/$C3 rows; map tile = L & 1.
        self.b(&[0x21, 0x10, 0x80, 0x06, 0x10, 0x3E, 0x3C]);
        self.b(&[0x22, 0x2F, 0x05, 0x20, 0xFB]);
        self.b(&[0x21, 0x00, 0x98, 0x01, 0x00, 0x04]);
        self.b(&[0x7D, 0xE6, 0x01, 0x22, 0x0B, 0x78, 0xB1, 0x20, 0xF7]);
        self.ldh(0x47, 0xE4);
        self.ldh(0x48, 0xD2);
        self.ldh(0x68, 0x80);
        for b in [0xFF, 0x7F, 0x1F, 0x02, 0xE0, 0x03, 0x00, 0x00] {
            self.ldh(0x69, b);
        }
        self.ldh(0x6A, 0x80);
        for b in [0x00, 0x00, 0x1F, 0x00, 0xE0, 0x03, 0x00, 0x7C] {
            self.ldh(0x6B, b);
        }
    }
    /// A handler that logs `ports`, bumps the counter, runs the sled and
    /// returns with `reti`.
    fn handler(&mut self, at: u16, ports: &[u8], mask: u8) {
        self.org(at);
        self.b(&[0xF5, 0xE5]); // push af ; push hl
        self.log(ports);
        self.sled(mask);
        self.b(&[0xE1, 0xF1, 0xD9]); // pop hl ; pop af ; reti
    }
    /// The header (CGB-enhanced, ROM only) and both checksums.
    fn finish(mut self) -> Vec<u8> {
        self.rom[0x134..0x143].copy_from_slice(b"SLOPGBWINSTATE\0");
        self.rom[0x143] = 0x80;
        let hdr = self.rom[0x134..0x14D]
            .iter()
            .fold(0u8, |x, &b| x.wrapping_sub(b).wrapping_sub(1));
        self.rom[0x14D] = hdr;
        let sum = self.rom.iter().fold(0u16, |s, &b| s.wrapping_add(u16::from(b)));
        self.rom[0x14E..0x150].copy_from_slice(&sum.to_be_bytes());
        self.rom
    }
}

/// The address of the `nop` after the main loop's `halt` (`halt ; nop ;
/// jr -4` at the end of [`halt_loop`]).
fn halt_loop(a: &mut Asm) -> u16 {
    a.b(&[0xFB]); // ei
    let top = a.here();
    a.b(&[0x76, 0x00]);
    a.jr(0x18, top);
    top + 1
}

/// Window tiles 2 and 3 with sixteen distinct rows between them and the
/// window map at $9C00 alternating them by map row, so every row the row
/// counter selects draws differently; the scroll and palette registers
/// signed for `search.rs` (SCY $13, SCX 5, OBP1 $1B), WY, WX, then the LCD
/// on with the window ($F1: window map $9C00, $8000 tiles, BG on).
fn window_setup(a: &mut Asm, wy: u8, wx: u8) {
    a.fill_seq(0x8020, 32, 0x07, 0x3B);
    a.b(&[0x21, 0x00, 0x9C, 0x01, 0x00, 0x04]); // ld hl,$9C00 ; ld bc,$400
    // ld a,l ; swap a ; rrca ; and 1 ; add a,2 ; ld (hl+),a ; dec bc ; ld a,b ; or c ; jr nz
    a.b(&[0x7D, 0xCB, 0x37, 0x0F, 0xE6, 0x01, 0xC6, 0x02, 0x22, 0x0B, 0x78, 0xB1, 0x20, 0xF2]);
    a.ldh(0x42, 0x13);
    a.ldh(0x43, 0x05);
    a.ldh(0x49, 0x1B);
    a.ldh(0x4A, wy);
    a.ldh(0x4B, wx);
    a.ldh(0x41, 0x08);
    a.ldh(0xFF, 0x02);
    a.ldh(0x0F, 0x00);
    a.ldh(0x40, 0xF1);
}

/// DMG / CGB: a window from line $10 at WX $30; mode-0 STAT interrupts wake
/// a HALT loop, the handler logs LY and FF41 and waits 1-64 M-cycles.
pub fn rom_window() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    window_setup(&mut a, 0x10, 0x30);
    halt_loop(&mut a);
    a.handler(STAT_H, &[0x44, 0x41], 63);
    a.finish()
}

/// DMG: the window at WX 166 from line $10 (each line's match carries a
/// start request into the next line); the same HALT loop.
pub fn rom_wx166() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    window_setup(&mut a, 0x10, 0xA6);
    halt_loop(&mut a);
    a.handler(STAT_H, &[0x44, 0x41], 63);
    a.finish()
}

/// CGB: the VBlank handler moves WY off screen ($FF); each mode-0 handler
/// writes WY = LY + 1 after a 1-64 M-cycle wait, so the frame's first such
/// write sets the window-Y latch a line later, and a step can end with the
/// write still on its way to the compare.
pub fn rom_wy_lag() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    window_setup(&mut a, 0xFF, 0x30);
    a.ldh(0xFF, 0x03);
    halt_loop(&mut a);
    a.org(VBLANK_H);
    a.b(&[0xF5]); // push af
    a.ldh(0x4A, 0xFF);
    a.b(&[0xF1, 0xD9]); // pop af ; reti
    a.org(STAT_H);
    a.b(&[0xF5, 0xE5]); // push af ; push hl
    a.log(&[0x44, 0x41]);
    a.sled(63);
    a.b(&[0xF0, 0x44, 0x3C, 0xE0, 0x4A]); // ldh a,(LY) ; inc a ; ldh (WY),a
    a.b(&[0xE1, 0xF1, 0xD9]); // pop hl ; pop af ; reti
    a.finish()
}
