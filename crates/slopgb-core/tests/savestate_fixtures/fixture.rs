// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// What a save-state fixture is: the ROM, the point it is saved at and the
// summary recorded beside it. Shared, by `include!`, by the migration test and
// by `mkstate.rs`, the driver `regen.sh` builds against each historical commit,
// so it uses only the API every version since v1 has.

/// Frames the fixture ROM runs before the save point.
pub const FIXTURE_FRAMES: usize = 90;

/// Run a machine built on [`fixture_rom`] to the save point: `FIXTURE_FRAMES`
/// frames, then into mode 3 of line 60, so the PPU pipeline is mid-line.
pub fn run_to_save_point(gb: &mut slopgb_core::GameBoy) {
    for _ in 0..FIXTURE_FRAMES {
        gb.run_frame();
    }
    let mut steps = 0;
    while !(gb.debug_read(0xFF44) == 60 && gb.debug_read(0xFF41) & 3 == 3) {
        gb.step();
        steps += 1;
        assert!(steps < 1_000_000, "never reached line 60 mode 3");
    }
}

fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xCBF2_9CE4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    })
}

/// The machine state a fixture's `.txt` records: counters, registers, the
/// frame, every RAM and the plain-storage IO registers. A load that restores
/// the fixture's state reproduces it.
pub fn summary(gb: &slopgb_core::GameBoy) -> String {
    let r = gb.cpu_regs();
    let pixels = gb.frame().iter().flat_map(|p| p.to_le_bytes());
    let read = |lo: u16, hi: u16| fnv((lo..=hi).map(|a| gb.debug_read(a)));
    let io = [
        0xFF04u16, 0xFF05, 0xFF06, 0xFF40, 0xFF42, 0xFF43, 0xFF45, 0xFF47, 0xFF48, 0xFF49, 0xFF4A,
        0xFF4B, 0xFFFF,
    ];
    let io: Vec<String> = io.iter().map(|&a| format!("{:02x}", gb.debug_read(a))).collect();
    format!(
        "frame_count={}\ncycles={}\nregs={:02x} {:02x} {:02x} {:02x} {:02x} {:02x} {:02x} {:04x} {:04x}\n\
         frame={:016x}\nvram={:016x}\noam={:016x}\nwram={:016x}\nhram={:016x}\ncart_ram={:02x} {:02x}\nio={}\n",
        gb.frame_count(),
        gb.cycles(),
        r.a,
        r.b,
        r.c,
        r.d,
        r.e,
        r.h,
        r.l,
        r.sp,
        r.pc,
        fnv(pixels),
        fnv(gb.vram().iter().copied()),
        fnv(gb.oam().iter().copied()),
        read(0xC000, 0xDFFF),
        read(0xFF80, 0xFFFE),
        gb.debug_read(0xA000),
        gb.debug_read(0xA001),
        io.join(" "),
    )
}

// The ROM zeroes every RAM first, then keeps each serialized subsystem busy:
// the LCD on with BG, window and objects, all four sound channels, the timer,
// VBlank and LYC interrupts (a palette split at line 100), MBC1 cart RAM, and
// a HALT idle loop.

/// `ld a,val ; ldh (port),a`
fn ldh(p: &mut Vec<u8>, port: u8, val: u8) {
    p.extend_from_slice(&[0x3E, val, 0xE0, port]);
}

/// Zero `len` bytes from `start`: `ld hl ; ld bc ; xor a ; ld (hl+),a ;
/// dec bc ; ld a,b ; or c ; jr nz`.
fn clear(p: &mut Vec<u8>, start: u16, len: u16) {
    let [s0, s1] = start.to_le_bytes();
    let [l0, l1] = len.to_le_bytes();
    p.extend_from_slice(&[0x21, s0, s1, 0x01, l0, l1]);
    p.extend_from_slice(&[0xAF, 0x22, 0x0B, 0x78, 0xB1, 0x20, 0xF9]);
}

/// Zero every RAM the power-on image fills, so a fixture is the same on every
/// version and compresses: WRAM banks 7..1 (DMG: SVBK is inert), then bank 0,
/// HRAM below the stack, then, with the LCD off at LY 144, both VRAM banks.
fn clear_ram(p: &mut Vec<u8>) {
    for bank in (1..=7).rev() {
        ldh(p, 0x70, bank);
        clear(p, 0xD000, 0x1000);
    }
    clear(p, 0xC000, 0x1000);
    clear(p, 0xFF80, 0x7E);
    p.extend_from_slice(&[0xF0, 0x44, 0xFE, 0x90, 0x20, 0xFA]); // ldh a,(44) ; cp 144 ; jr nz
    p.extend_from_slice(&[0xAF, 0xE0, 0x40]); // xor a ; ldh (40),a
    ldh(p, 0x4F, 1); // VBK 1 (DMG: inert)
    clear(p, 0x8000, 0x2000);
    ldh(p, 0x4F, 0);
    clear(p, 0x8000, 0x2000);
}

/// Tiles, map, objects, palettes and scroll, with the LCD off.
fn setup_video(p: &mut Vec<u8>) {
    // Tile 1 at $8010: alternating $3C/$C3 rows.
    p.extend_from_slice(&[0x21, 0x10, 0x80, 0x06, 0x10, 0x3E, 0x3C]); // ld hl ; ld b,16 ; ld a
    p.extend_from_slice(&[0x22, 0x2F, 0x05, 0x20, 0xFB]); // ld (hl+),a ; cpl ; dec b ; jr nz
    // BG map $9800-$9BFF: tile = L & 1 (a checkerboard of columns).
    p.extend_from_slice(&[0x21, 0x00, 0x98, 0x01, 0x00, 0x04]); // ld hl,$9800 ; ld bc,$400
    p.extend_from_slice(&[0x7D, 0xE6, 0x01, 0x22, 0x0B, 0x78, 0xB1, 0x20, 0xF7]);
    // OAM: clear all 160 bytes, then place three objects.
    p.extend_from_slice(&[0x21, 0x00, 0xFE, 0x06, 0xA0, 0xAF]); // ld hl,$FE00 ; ld b,160 ; xor a
    p.extend_from_slice(&[0x22, 0x05, 0x20, 0xFC]); // ld (hl+),a ; dec b ; jr nz
    p.extend_from_slice(&[0x21, 0x00, 0xFE]); // ld hl,$FE00
    for b in [40, 40, 1, 0x00, 76, 80, 1, 0x20, 90, 100, 1, 0x10] {
        p.extend_from_slice(&[0x3E, b, 0x22]); // ld a,b ; ld (hl+),a
    }
    ldh(p, 0x47, 0xE4); // BGP
    ldh(p, 0x48, 0xD2); // OBP0
    ldh(p, 0x49, 0x1B); // OBP1
    // CGB palettes 0 (BG and OBJ), auto-increment (DMG: the ports are inert).
    ldh(p, 0x68, 0x80);
    for b in [0xFF, 0x7F, 0x1F, 0x02, 0xE0, 0x03, 0x00, 0x00] {
        ldh(p, 0x69, b);
    }
    ldh(p, 0x6A, 0x80);
    for b in [0x00, 0x00, 0x1F, 0x00, 0xE0, 0x03, 0x00, 0x7C] {
        ldh(p, 0x6B, b);
    }
    ldh(p, 0x4A, 80); // WY
    ldh(p, 0x4B, 87); // WX
    ldh(p, 0x43, 3); // SCX
}

/// Every sound channel on (ch1 with sweep, ch3 with a ramp waveform), then
/// the timer at 262144 Hz.
fn setup_sound_and_timer(p: &mut Vec<u8>) {
    let before_wave = [
        (0x26, 0x80),
        (0x24, 0x77),
        (0x25, 0xFF),
        (0x10, 0x15),
        (0x11, 0x80),
        (0x12, 0xF3),
        (0x13, 0x00),
        (0x14, 0x87),
        (0x16, 0x40),
        (0x17, 0xA7),
        (0x18, 0x50),
        (0x19, 0x86),
        (0x1A, 0x00),
    ];
    for (port, val) in before_wave {
        ldh(p, port, val);
    }
    for i in 0..16u8 {
        ldh(p, 0x30 + i, i.wrapping_mul(0x11));
    }
    let after_wave = [
        (0x1A, 0x80),
        (0x1B, 0x00),
        (0x1C, 0x20),
        (0x1D, 0x00),
        (0x1E, 0x87),
        (0x20, 0x00),
        (0x21, 0xF1),
        (0x22, 0x55),
        (0x23, 0x80),
        (0x06, 0x80), // TMA
        (0x07, 0x05), // TAC: on, 262144 Hz
    ];
    for (port, val) in after_wave {
        ldh(p, port, val);
    }
}

/// The fixture ROM: 32 KiB, MBC1 + 8 KiB RAM + battery, CGB-enhanced and
/// SGB-flagged.
pub fn fixture_rom() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x40..0x43].copy_from_slice(&[0xC3, 0x00, 0x04]); // VBlank: jp $0400
    rom[0x48..0x4B].copy_from_slice(&[0xC3, 0x40, 0x04]); // STAT: jp $0440
    rom[0x50..0x53].copy_from_slice(&[0xC3, 0x20, 0x04]); // timer: jp $0420
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // nop ; jp $0150

    let mut p = vec![0xF3, 0x31, 0xFE, 0xFF]; // di ; ld sp,$FFFE
    clear_ram(&mut p);
    setup_video(&mut p);
    setup_sound_and_timer(&mut p);
    p.extend_from_slice(&[0x3E, 0x0A, 0xEA, 0x00, 0x00]); // MBC1 RAM enable
    clear(&mut p, 0xA000, 0x2000);
    ldh(&mut p, 0x45, 100); // LYC
    ldh(&mut p, 0x41, 0x40); // STAT: the LYC source
    ldh(&mut p, 0xFF, 0x07); // IE: VBlank + STAT + timer
    ldh(&mut p, 0x0F, 0x00); // IF
    ldh(&mut p, 0x40, 0xF3); // LCDC: on, window at $9C00, $8000 tiles, OBJ + BG on
    p.push(0xFB); // ei
    p.extend_from_slice(&[0x76, 0x00, 0x18, 0xFC]); // halt ; nop ; jr -4
    assert!(0x150 + p.len() <= 0x400, "program overruns the handlers");
    rom[0x150..0x150 + p.len()].copy_from_slice(&p);

    // VBlank: restore BGP, scroll one pixel and count frames in cart RAM.
    let vblank = [
        0xF5, 0x3E, 0xE4, 0xE0, 0x47, 0xF0, 0x43, 0x3C, 0xE0, 0x43, 0xFA, 0x00, 0xA0, 0x3C, 0xEA,
        0x00, 0xA0, 0xF1, 0xD9,
    ];
    rom[0x400..0x400 + vblank.len()].copy_from_slice(&vblank);
    // Timer: count in cart RAM; retrigger ch2 every 64th interrupt.
    let timer = [
        0xF5, 0xFA, 0x01, 0xA0, 0x3C, 0xEA, 0x01, 0xA0, 0xE6, 0x3F, 0x20, 0x04, 0x3E, 0x86, 0xE0,
        0x19, 0xF1, 0xD9,
    ];
    rom[0x420..0x420 + timer.len()].copy_from_slice(&timer);
    // STAT (LY = LYC = 100): invert BGP for the rest of the frame.
    let stat = [0xF5, 0x3E, 0x1B, 0xE0, 0x47, 0xF1, 0xD9];
    rom[0x440..0x440 + stat.len()].copy_from_slice(&stat);

    rom[0x134..0x13F].copy_from_slice(b"SLOPGBSTATE");
    rom[0x143] = 0x80; // CGB-enhanced
    rom[0x146] = 0x03; // SGB functions
    rom[0x147] = 0x03; // MBC1 + RAM + battery
    rom[0x148] = 0x00; // 32 KiB ROM
    rom[0x149] = 0x02; // 8 KiB RAM
    rom[0x14B] = 0x33; // old licensee code 0x33, which SGB functions need
    let hdr = rom[0x134..0x14D]
        .iter()
        .fold(0u8, |x, &b| x.wrapping_sub(b).wrapping_sub(1));
    rom[0x14D] = hdr;
    let sum = rom.iter().fold(0u16, |s, &b| s.wrapping_add(u16::from(b)));
    rom[0x14E..0x150].copy_from_slice(&sum.to_be_bytes());
    rom
}
