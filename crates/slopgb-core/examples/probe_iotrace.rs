// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Print the CPU-side instant of every I/O register access, interrupt
//! dispatch, HALT and STOP a ROM performs — the instrument behind
//! `docs/hardware-state/line-start-timeline.md`. CPU instruction timing is
//! the trusted part of the machine, so the instants printed here are what a
//! hardware-captured ROM's rungs are placed on; the values and PPU positions
//! printed next to them are this emulator's answer, not evidence.
//!
//! Every traced instruction performs its register access in its last M-cycle,
//! so the access M-cycle is `[t1 - mlen, t1)` with `t1` the T-cycle count at
//! the instruction boundary.
//!
//! ```sh
//! cargo run -p slopgb-core --example probe_iotrace -- <rom> [dmg|cgb|cgbe|agb] [frames] [max_events]
//! ```
//!
//! Lines (all times in T-cycles = dots since power-on):
//! - `R|W t0 mlen addr val pc ly dot` — access M-cycle start, its length, the
//!   value moved, and our scan position at the M-cycle's END.
//! - `IRQ vec t0 t_isr` — dispatch step start and the vector fetch's start.
//! - `HALT t1`, `WAKE t0`, `STOP t0 t1`.
//! - `RES a b c` — HRAM `FF80..FF82` at exit (the gbmicrotest verdict).

use slopgb_core::{CYCLES_PER_FRAME, GameBoy, Model};

/// M-cycles of the unconditional instructions an ISR vector usually holds;
/// 0 = not tabulated (the vector fetch instant is then left unknown).
fn mcycles(op: u8) -> u64 {
    match op {
        0x00 | 0xF3 | 0xFB | 0x3C | 0x3D | 0x04 | 0x05 | 0x0C | 0x0D | 0xAF | 0x76 => 1,
        0x40..=0x7F if op & 7 != 6 && op >> 3 != 0x0E => 1,
        0x80..=0xBF if op & 7 != 6 => 1,
        0x3E | 0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6
        | 0xEE | 0xF6 | 0xFE | 0xF2 | 0xE2 | 0x7E | 0x77 | 0x0A | 0x1A | 0x03 | 0x13 | 0x23
        | 0x33 => 2,
        0x46 | 0x4E | 0x56 | 0x5E | 0x66 | 0x6E | 0x70..=0x75 | 0x22 | 0x2A | 0x32 | 0x3A => 2,
        0xF0 | 0xE0 | 0x01 | 0x11 | 0x21 | 0x31 | 0x36 | 0x18 | 0xC1 | 0xD1 | 0xE1 | 0xF1
        | 0x34 | 0x35 => 3,
        0xFA | 0xEA | 0xC3 | 0xC9 | 0xD9 | 0xC5 | 0xD5 | 0xE5 | 0xF5 => 4,
        0xCD => 6,
        _ => 0,
    }
}

fn traced(addr: u16, mem: bool) -> bool {
    matches!(addr, 0xFF00..=0xFF0F | 0xFF40..=0xFF7F | 0xFFFF)
        || (mem && matches!(addr, 0x8000..=0x9FFF | 0xFE00..=0xFE9F))
}

#[expect(
    clippy::too_many_lines,
    reason = "a probe: argument parsing and the trace loop in sequence"
)]
fn main() {
    let mut args = std::env::args().skip(1);
    let rom_path = args
        .next()
        .expect("usage: probe_iotrace <rom> [model] [frames] [max]");
    let model = match args.next().as_deref() {
        Some("dmg") => Model::Dmg,
        Some("cgbe") => Model::CgbE,
        Some("agb") => Model::Agb,
        _ => Model::Cgb,
    };
    let frames: u64 = args.next().and_then(|f| f.parse().ok()).unwrap_or(16);
    let mut budget: u64 = args.next().and_then(|f| f.parse().ok()).unwrap_or(4000);
    // `SLOPGB_IOTRACE_MEM=1` also traces VRAM and OAM accesses.
    let mem = std::env::var("SLOPGB_IOTRACE_MEM").is_ok();
    let rom = std::fs::read(&rom_path).expect("read rom");
    let mut gb = GameBoy::new(model, rom).expect("load rom");
    // `SLOPGB_LINE_CLOCK=legacy` traces the legacy line clock, not the default.
    if std::env::var("SLOPGB_LINE_CLOCK").is_ok_and(|v| v == "legacy") {
        gb.set_line_clock(slopgb_core::debug::LineClock::Legacy);
    }
    let target = frames * u64::from(CYCLES_PER_FRAME);
    let mut was_idle = false;
    while gb.cycles() < target && budget > 0 {
        let r0 = gb.cpu_regs();
        let t0 = gb.cycles();
        let ime0 = gb.ime() || gb.ime_pending();
        gb.step();
        let r1 = gb.cpu_regs();
        let t1 = gb.cycles();
        let mlen: u64 = if gb.double_speed() { 2 } else { 4 };
        let same = r0.pc == r1.pc && r0.sp == r1.sp && r0.a == r1.a;
        let idle = same && t1 - t0 == mlen;
        if idle {
            was_idle = true;
            continue;
        }
        if was_idle {
            println!("WAKE {t0}");
            budget -= 1;
        }
        was_idle = false;
        // A dispatch precedes the instruction inside the same step: IME drops
        // and the stack moves. Find the vector whose first instruction lands
        // on the PC we ended at.
        let mut ipc = r0.pc;
        if ime0 && !gb.ime() && r1.sp != r0.sp {
            let ret = u16::from(gb.debug_read(r0.sp.wrapping_sub(2)))
                | (u16::from(gb.debug_read(r0.sp.wrapping_sub(1))) << 8);
            let vec = [0x40u16, 0x48, 0x50, 0x58, 0x60].into_iter().find(|&v| {
                let op = gb.debug_read(v);
                let imm = u16::from(gb.debug_read(v + 1)) | (u16::from(gb.debug_read(v + 2)) << 8);
                let next = match op {
                    0xC3 => imm,
                    0xC9 | 0xD9 => ret,
                    0x18 => (v + 2).wrapping_add(gb.debug_read(v + 1) as i8 as u16),
                    0xF0 | 0xE0 | 0x3E | 0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0xC6
                    | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => v + 2,
                    0xFA | 0xEA | 0x01 | 0x11 | 0x21 | 0x31 => v + 3,
                    _ => v + 1,
                };
                next == r1.pc
            });
            if let Some(v) = vec {
                let mc = mcycles(gb.debug_read(v));
                let t_isr = if mc == 0 { 0 } else { t1 - mc * mlen };
                println!("IRQ {v:02X} {t0} {t_isr}");
                budget -= 1;
                ipc = v;
            } else {
                println!("IRQ ?? {t0} 0");
                continue;
            }
        }
        let op = gb.debug_read(ipc);
        let imm8 = gb.debug_read(ipc.wrapping_add(1));
        let imm16 = u16::from(imm8) | (u16::from(gb.debug_read(ipc.wrapping_add(2))) << 8);
        let hl = (u16::from(r0.h) << 8) | u16::from(r0.l);
        let bc = (u16::from(r0.b) << 8) | u16::from(r0.c);
        let de = (u16::from(r0.d) << 8) | u16::from(r0.e);
        let hi = |n: u8| 0xFF00 | u16::from(n);
        let acc: Option<(char, u16, u8)> = match op {
            0xF0 => Some(('R', hi(imm8), r1.a)),
            0xFA => Some(('R', imm16, r1.a)),
            0xF2 => Some(('R', hi(r0.c), r1.a)),
            0x7E | 0x2A | 0x3A => Some(('R', hl, r1.a)),
            0x0A => Some(('R', bc, r1.a)),
            0x1A => Some(('R', de, r1.a)),
            0x46 => Some(('R', hl, r1.b)),
            0x4E => Some(('R', hl, r1.c)),
            0x56 => Some(('R', hl, r1.d)),
            0x5E => Some(('R', hl, r1.e)),
            0x66 => Some(('R', hl, r1.h)),
            0x6E => Some(('R', hl, r1.l)),
            0xE0 => Some(('W', hi(imm8), r0.a)),
            0xEA => Some(('W', imm16, r0.a)),
            0xE2 => Some(('W', hi(r0.c), r0.a)),
            0x77 | 0x22 | 0x32 => Some(('W', hl, r0.a)),
            0x02 => Some(('W', bc, r0.a)),
            0x12 => Some(('W', de, r0.a)),
            0x70 => Some(('W', hl, r0.b)),
            0x71 => Some(('W', hl, r0.c)),
            0x72 => Some(('W', hl, r0.d)),
            0x73 => Some(('W', hl, r0.e)),
            0x74 => Some(('W', hl, r0.h)),
            0x75 => Some(('W', hl, r0.l)),
            0x36 => Some(('W', hl, imm8)),
            // ALU / BIT on (HL): a read whose value is not recoverable.
            0x86 | 0x8E | 0x96 | 0x9E | 0xA6 | 0xAE | 0xB6 | 0xBE => Some(('r', hl, 0)),
            0xCB if imm8 & 7 == 6 => Some((if imm8 & 0xC0 == 0x40 { 'r' } else { 'w' }, hl, 0)),
            0x34 | 0x35 => Some(('w', hl, 0)),
            0x76 => {
                println!("HALT {t1}");
                None
            }
            0x10 => {
                println!("STOP {t0} {t1} ds={}", u8::from(gb.double_speed()));
                None
            }
            _ => None,
        };
        if let Some((k, addr, val)) = acc {
            if traced(addr, mem) {
                let (ly, dot) = gb.ppu_scan_pos();
                println!(
                    "{k} {} {mlen} {addr:04X} {val:02X} {ipc:04X} {ly} {dot}",
                    t1 - mlen
                );
                budget -= 1;
            }
        }
    }
    println!(
        "RES {:02X} {:02X} {:02X}",
        gb.debug_read(0xFF80),
        gb.debug_read(0xFF81),
        gb.debug_read(0xFF82)
    );
}
