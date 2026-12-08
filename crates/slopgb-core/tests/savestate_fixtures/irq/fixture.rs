// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// The interrupt / HALT / STOP save-state fixtures: each scenario's ROM, the
// builds it is saved from and the continuation a loaded state must reproduce.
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
        s(
            "halt_gate",
            Model::Dmg,
            "dmg",
            rom_halt_gate as fn() -> Vec<u8>,
            &[
                "v01", "v04", "v18", "v24", "v27", "v30", "v35", "v36", "v37",
            ][..],
            50_000,
        ),
        s(
            "hdma_gate",
            Model::Cgb,
            "cgb",
            rom_hdma_gate,
            &["v27", "v30", "v35", "v37"],
            50_000,
        ),
        s(
            "pause_gate",
            Model::Cgb,
            "cgb",
            rom_pause_gate,
            &["v27", "v30", "v35", "v37"],
            600,
        ),
        s(
            "stop_div",
            Model::Cgb,
            "cgb",
            rom_stop_div,
            &["v28", "v30", "v35", "v37"],
            50_000,
        ),
        s(
            "lcdoff_realign",
            Model::Cgb,
            "cgb",
            rom_lcdoff_realign,
            &["v18", "v27", "v30", "v35", "v36", "v37"],
            2_000,
        ),
        s(
            "edges",
            Model::Cgb,
            "cgb",
            rom_edges,
            &["v01", "v04", "v18", "v24", "v30", "v35"],
            50_000,
        ),
        s(
            "ff0f_write",
            Model::Dmg,
            "dmg",
            rom_ff0f_write,
            &["v30", "v37"],
            50_000,
        ),
        s(
            "ff0f_write_cgb",
            Model::Cgb,
            "cgb",
            rom_ff0f_write,
            &["v30", "v37"],
            50_000,
        ),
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
/// of every step's [`step_sig`] up to steps 8, 64 and 512, then at
/// `steps` the dots elapsed, the registers, WRAM, HRAM and the frame.
pub fn continuation(gb: &mut GameBoy, steps: u32) -> String {
    let c0 = gb.cycles();
    let mut h = FNV0;
    let mut out = String::new();
    for i in 1..=steps.max(512) {
        gb.step();
        if i <= 512 {
            h = fnv(h, step_sig(gb, c0));
        }
        if [8, 64, 512].contains(&i) {
            out += &format!("steps{i}={h:016x}\n");
        }
        if i == steps.max(512) {
            let ram = |lo: u16, hi: u16| fnv(FNV0, (lo..=hi).map(|a| gb.debug_read(a)));
            let pixels = gb
                .frame()
                .iter()
                .flat_map(|p| p.to_le_bytes())
                .collect::<Vec<_>>();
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
        let mut a = Self {
            rom: vec![0; 0x8000],
            written: vec![false; 0x8000],
            at: 0,
        };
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
    /// Re-arm a 128-block HBlank DMA from $C800 to $8800 once FF55 reads
    /// it finished (clobbers A).
    fn rearm_hdma(&mut self) {
        self.b(&[0xF0, 0x55, 0xCB, 0x7F]); // ldh a,(55) ; bit 7,a
        let skip = self.here();
        self.b(&[0x28, 0x00]); // jr z, past (patched)
        for (p, v) in [
            (0x51, 0xC8),
            (0x52, 0x00),
            (0x53, 0x08),
            (0x54, 0x00),
            (0x55, 0xFF),
        ] {
            self.ldh(p, v);
        }
        let d = self.here() - (skip + 2);
        self.rom[usize::from(skip) + 1] = d as u8; // the placeholder written above
    }
    /// `ld a,1 ; ldh (KEY1),a ; stop`
    fn switch_speed(&mut self) {
        self.ldh(0x4D, 0x01);
        self.b(&[0x10, 0x00]);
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
        self.rom[0x134..0x143].copy_from_slice(b"SLOPGBIRQSTATE\0");
        self.rom[0x143] = 0x80;
        let hdr = self.rom[0x134..0x14D]
            .iter()
            .fold(0u8, |x, &b| x.wrapping_sub(b).wrapping_sub(1));
        self.rom[0x14D] = hdr;
        let sum = self
            .rom
            .iter()
            .fold(0u16, |s, &b| s.wrapping_add(u16::from(b)));
        self.rom[0x14E..0x150].copy_from_slice(&sum.to_be_bytes());
        self.rom
    }
}

/// The main loop `ei ; halt ; nop ; jr -4` (`search.rs` finds it by these
/// bytes).
fn halt_loop(a: &mut Asm) {
    a.b(&[0xFB]); // ei
    let top = a.here();
    a.b(&[0x76, 0x00]);
    a.jr(0x18, top);
}

/// DMG, mode-0 STAT interrupts wake a HALT loop; the handler logs TIMA and
/// LY, then waits 1-64 M-cycles and, once per sweep of those, moves SCX, so
/// HALT is entered at every distance before the next line's mode-0 rise, at
/// each of its four dot phases. The timer runs and VBlank
/// raises IF with neither enabled, so the IF bits standing when the core
/// clock gates are not empty.
pub fn rom_halt_gate() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    a.ldh(0x07, 0x05);
    a.ldh(0x41, 0x08);
    a.ldh(0xFF, 0x02);
    a.ldh(0x0F, 0x00);
    a.ldh(0x40, 0x91);
    halt_loop(&mut a);
    a.org(STAT_H);
    a.b(&[0xF5, 0xE5]);
    a.log(&[0x05, 0x44]);
    a.ld_a_mem(COUNTER);
    a.b(&[0xCB, 0x37, 0x0F, 0x0F, 0xE6, 0x03, 0xE0, 0x43]); // SCX = counter >> 6
    a.sled(63);
    a.b(&[0xE1, 0xF1, 0xD9]);
    a.finish()
}

/// CGB, IME = 0: a HALT loop with the mode-0 STAT flag always pending, so
/// no HALT holds; an HBlank DMA stays armed. The sled moves HALT against
/// the line.
pub fn rom_hdma_gate() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    a.ldh(0x41, 0x08);
    a.ldh(0xFF, 0x02);
    a.ldh(0x40, 0x91);
    let top = a.here();
    a.rearm_hdma();
    a.sled(63);
    a.b(&[0x76, 0x00]); // halt ; nop
    a.jr(0x18, top);
    a.finish()
}

/// CGB: back-to-back speed switches with an HBlank DMA armed, the sled
/// moving each STOP against the line.
pub fn rom_pause_gate() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    a.ldh(0x40, 0x91);
    let top = a.here();
    a.rearm_hdma();
    a.sled(63);
    a.switch_speed();
    a.jr(0x18, top);
    a.finish()
}

/// CGB: a speed switch taken with the timer flag pending (`ei ; stop`, IF
/// and IE written first): no pause, the divider clear two M-cycles on, the
/// handler logging DIV and TIMA after it.
pub fn rom_stop_div() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    a.ldh(0x07, 0x05);
    a.ldh(0x40, 0x91);
    let top = a.here();
    a.sled(15);
    a.ldh(0x0F, 0x04);
    a.ldh(0xFF, 0x04);
    a.ldh(0x4D, 0x01);
    a.b(&[0xFB, 0x10, 0x00, 0xF3]); // ei ; stop ; (nop) ; di
    a.jr(0x18, top);
    a.handler(TIMER_H, &[0x04, 0x05], 0);
    a.finish()
}

/// CGB: enter double speed with the LCD on, wait 1-8 M-cycles, turn the
/// LCD off at LY 144, leave double speed with it off, turn it on and log
/// eight FF41 reads.
pub fn rom_lcdoff_realign() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    a.ldh(0x40, 0x91);
    let top = a.here();
    a.switch_speed();
    a.sled(7);
    a.wait_ly(144);
    a.b(&[0xAF, 0xE0, 0x40]); // xor a ; ldh (40),a
    a.b(&[0x00; 4]);
    a.switch_speed();
    a.ldh(0x40, 0x91);
    a.log(&[0x41; 8]);
    a.wait_ly(10);
    a.jr(0x18, top);
    a.finish()
}

/// CGB: objects on, an HBlank DMA armed, a NOP loop, so a step can end in
/// the M-cycle of a mode-3 end.
pub fn rom_edges() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    a.ldh(0x40, 0x93);
    let top = a.here();
    a.rearm_hdma();
    a.sled(63);
    a.jr(0x18, top);
    a.finish()
}

/// The address right after the `ldh (IF),a` of [`rom_ff0f_write`]'s loop.
pub const FF0F_WRITE_END: u16 = 0x0384;

/// DMG / CGB: a loop writing IF ($E0) and FF41 ($08 / $00), the LCD on.
pub fn rom_ff0f_write() -> Vec<u8> {
    let mut a = Asm::new();
    a.init();
    a.ldh(0x40, 0x91);
    a.jp(FF0F_WRITE_END - 4);
    a.org(FF0F_WRITE_END - 4);
    let top = a.here();
    a.ldh(0x0F, 0xE0);
    assert_eq!(a.here(), FF0F_WRITE_END);
    a.ldh(0x41, 0x08);
    a.sled(7);
    a.ldh(0x41, 0x00);
    a.jr(0x18, top);
    a.finish()
}
