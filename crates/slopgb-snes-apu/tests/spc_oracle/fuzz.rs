// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Seeded port scripts for the IPL oracle. A CPU-side uploader plays the
//! documented boot protocol (fullsnes "SNES APU Main CPU Communication Port",
//! the uploader) against a running [`Spc700`], reacting to the ports it reads
//! at instruction boundaries, and its writes are recorded with their cycles:
//! replayed, the script reproduces the run exactly on the same IPL.
//!
//! Covered: one to three boot sessions on zeroed or random RAM; zero to three
//! data blocks of 1 to 1056 bytes (page crossings, writes under the boot ROM,
//! the wrap from `$FFFF` to `$0000`, the stack page, the I/O registers); the
//! documented kick and the bad ones (the next index, zero, far ahead, behind);
//! a start command sent before the ready signal, a wrong first kick, skipped
//! and repeated indices, the index sent before its data byte, junk on ports 0
//! and 1, unacknowledged bytes; delays of up to 209 cycles between writes and
//! between the writes of one command. Every session ends by executing an
//! uploaded stub (`MOV $F7,#marker`, an optional register scramble, then
//! `BRA $`, `SLEEP`, `JMP $FFC0`, `JMP $FFC9` or a fall from `$FFBF` into
//! `$FFC0`), or the restart entry `$FFC0` directly; between blocks it may
//! execute at `$FFC9`, the dummy entry fullsnes documents.
//!
//! The script ends early at the first instruction that is neither the boot
//! ROM's (mapped, entered from outside only at `$FFC0` or `$FFC9`) nor one of
//! an intact stub's, or that is the handoff of an execute inside the ROM
//! (`$FFC1-$FFFF` but `$FFC9`), which a stale `$CC` in port 0 can start from a
//! mix of old and new port values. Execution of anything else would show the
//! ROM's layout, which the oracle does not constrain.

use slopgb_snes_apu::spc700::Spc700;

use crate::script::{PortWrite, Rng, Script, power_on};

/// The longest script, in SPC cycles.
pub const LIMIT: u64 = 250_000;
const READY_WAIT: u64 = 20_000;
const ACK_WAIT: u64 = 2_000;

struct Stub {
    addr: u16,
    bytes: Vec<u8>,
    /// Instruction start addresses.
    starts: Vec<u16>,
}

struct Driver {
    spc: Spc700,
    cycle: u64,
    writes: Vec<PortWrite>,
    stubs: Vec<Stub>,
    /// The last checked instruction was the boot ROM's.
    in_rom: bool,
    done: bool,
}

impl Driver {
    fn ports(&self) -> [u8; 4] {
        std::array::from_fn(|n| self.spc.snes_read_port(n))
    }

    fn write(&mut self, port: u8, val: u8) {
        if !self.done {
            self.spc.snes_write_port(usize::from(port), val);
            self.writes.push(PortWrite {
                cycle: self.cycle,
                port,
                val,
            });
        }
    }

    /// The next instruction is the mapped boot ROM's or an intact stub's, and
    /// not the handoff of an execute inside the ROM: from the ROM to the
    /// address in RAM `$0000-$0001`, in `$FFC1-$FFFF` but `$FFC9`, with the
    /// handoff's A = X = Y = 0 (`docs/rederivation/snes-audio.md`, IPL
    /// "Handoff" and "Outside the bar"). Without the registers, a transfer
    /// whose destination word names a ROM address would match too.
    fn allowed(&mut self) -> bool {
        let pc = self.spc.pc;
        if self.spc.stopped {
            return true;
        }
        let rom = pc >= 0xFFC0 && self.spc.io_snapshot()[1] & 0x80 != 0;
        let was = std::mem::replace(&mut self.in_rom, rom);
        let ram = self.spc.apu_ram();
        if rom {
            let spc = &self.spc;
            let handoff = pc == u16::from_le_bytes([ram[0], ram[1]]) && spc.a | spc.x | spc.y == 0;
            return pc == 0xFFC0 || pc == 0xFFC9 || (was && !handoff);
        }
        self.stubs.iter().any(|s| {
            s.starts.contains(&pc)
                && s.bytes
                    .iter()
                    .enumerate()
                    .all(|(i, &b)| ram[usize::from(s.addr.wrapping_add(i as u16))] == b)
        })
    }

    fn step(&mut self) {
        if self.done || self.cycle >= LIMIT || !self.allowed() {
            self.done = true;
            return;
        }
        self.cycle += u64::from(self.spc.step());
    }

    fn run(&mut self, cycles: u64) {
        let end = self.cycle + cycles;
        while !self.done && self.cycle < end {
            self.step();
        }
    }

    /// Step until `until` holds on the ports (`true`) or `timeout` cycles pass.
    fn wait(&mut self, timeout: u64, until: impl Fn([u8; 4]) -> bool) -> bool {
        let end = self.cycle + timeout;
        while !self.done && self.cycle < end {
            if until(self.ports()) {
                return true;
            }
            self.step();
        }
        false
    }
}

/// The script for `seed`.
pub fn script(seed: u64) -> Script {
    let mut rng = Rng(seed);
    let ram_seed = if rng.chance(50) { 0 } else { rng.next().max(1) };
    let mut d = Driver {
        spc: power_on(ram_seed).0,
        cycle: 0,
        writes: Vec::new(),
        stubs: Vec::new(),
        in_rom: false,
        done: false,
    };
    let sessions = 1 + rng.below(3);
    for s in 0..sessions {
        session(&mut d, &mut rng, s + 1 == sessions);
    }
    let tail = 200 + rng.below(2000);
    d.run(tail);
    let cycles = d.cycle;
    d.writes.retain(|w| w.cycle < cycles);
    Script {
        name: format!("seed{seed}"),
        cycles,
        ram_seed,
        writes: d.writes,
    }
}

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

fn ready(p: [u8; 4]) -> bool {
    p[0] == 0xAA && p[1] == 0xBB
}

fn delay(rng: &mut Rng) -> u64 {
    match rng.below(10) {
        0..=5 => 0,
        6..=8 => 1 + rng.below(10),
        _ => 10 + rng.below(200),
    }
}

fn session(d: &mut Driver, rng: &mut Rng, last: bool) {
    if rng.chance(10) {
        // The start command before the ready signal.
        d.run(rng.below(3000));
        let addr = data_addr(rng);
        command(d, rng, addr, 1, 0xCC);
    }
    d.wait(READY_WAIT, ready);
    let wait = delay(rng);
    d.run(wait);
    if rng.chance(10) {
        // Any first kick but $CC.
        let wrong = 0xCDu8.wrapping_add(rng.below(0xFF) as u8);
        d.write(0, wrong);
        d.run(rng.below(500));
    }
    let mut kick = 0xCC;
    for _ in 0..rng.below(4) {
        let data: Vec<u8> = (0..data_len(rng)).map(|_| rng.next() as u8).collect();
        let addr = data_addr(rng);
        kick = block(d, rng, kick, addr, &data, true);
        if rng.chance(8) {
            execute(d, rng, 0xFFC9, kick);
            d.wait(READY_WAIT, ready);
            kick = 0xCC;
        }
    }
    let marker = d.ports()[3];
    if rng.chance(8) {
        execute(d, rng, 0xFFC0, kick);
        return;
    }
    let prev = d.stubs.last().map(|s| s.addr);
    let addr = match prev {
        // Execute without an upload, at the previous session's stub.
        Some(addr) if rng.chance(10) => addr,
        _ => {
            let s = stub(rng, last, marker);
            kick = block(d, rng, kick, s.addr, &s.bytes, false);
            let addr = s.addr;
            d.stubs.push(s);
            addr
        }
    };
    execute(d, rng, addr, kick);
    d.wait(ACK_WAIT, |p| p[3] != marker);
}

/// Ports 2-3 = `addr`, port 1 = `cmd` (in a random order, possibly spread),
/// then port 0 = `kick`, which starts the command.
fn command(d: &mut Driver, rng: &mut Rng, addr: u16, cmd: u8, kick: u8) {
    let [lo, hi] = addr.to_le_bytes();
    let mut writes = [(2, lo), (3, hi), (1, cmd)];
    let first = rng.below(3) as usize;
    writes.swap(0, first);
    if rng.chance(50) {
        writes.swap(1, 2);
    }
    for (port, val) in writes {
        d.write(port, val);
        if rng.chance(20) {
            d.run(rng.below(60));
        }
    }
    d.write(0, kick);
}

fn execute(d: &mut Driver, rng: &mut Rng, addr: u16, kick: u8) {
    command(d, rng, addr, 0, kick);
    d.wait(ACK_WAIT, |p| p[0] == kick);
}

/// Send one transfer block, `breaks` allowing one protocol break in it;
/// returns the kick for the next command.
fn block(d: &mut Driver, rng: &mut Rng, kick: u8, addr: u16, data: &[u8], breaks: bool) -> u8 {
    let cmd = 1 + rng.below(255) as u8;
    command(d, rng, addr, cmd, kick);
    d.wait(ACK_WAIT, |p| p[0] == kick);
    // At most one byte per block breaks the protocol.
    let bad = (breaks && rng.chance(15)).then(|| rng.below(data.len() as u64) as usize);
    for (i, &b) in data.iter().enumerate() {
        let idx = i as u8;
        let wait = delay(rng);
        d.run(wait);
        match (bad == Some(i), rng.below(100)) {
            (true, 0..=19) => d.write(0, idx.wrapping_add(1)),
            (true, 20..=39) => d.write(0, idx.wrapping_sub(1)),
            (true, 40..=59) => d.write(rng.below(2) as u8, rng.next() as u8),
            (true, 60..=79) => {
                // No wait for the acknowledge.
                d.write(1, b);
                d.write(0, idx);
                d.run(rng.below(30));
                continue;
            }
            // The index before its data byte.
            (true, _) | (false, 0) => {
                d.write(0, idx);
                d.run(1 + rng.below(40));
                d.write(1, b);
            }
            (false, _) => {
                d.write(1, b);
                if rng.chance(15) {
                    d.run(1 + rng.below(40));
                }
                d.write(0, idx);
            }
        }
        if !d.wait(ACK_WAIT, |p| p[0] == idx) {
            break;
        }
    }
    let len = data.len() as u8;
    match rng.below(50) {
        // Bad: the next index, zero, behind the last index.
        0 => len,
        1 => 0,
        2 => len.wrapping_add(129 + rng.below(126) as u8),
        3..=5 => len.wrapping_add(2 + rng.below(120) as u8),
        // The documented uploader's kick.
        _ => len.wrapping_add(2) | 1,
    }
}

/// A block's start, always below the boot ROM: entering the ROM elsewhere
/// than its documented entries is outside the oracle's bar.
fn data_addr(rng: &mut Rng) -> u16 {
    let r = match rng.below(20) {
        0 => 0x0002 + rng.below(0xEE),
        1 => 0x0100 + rng.below(0x100),
        2 => 0xFF00 + rng.below(0xC0),
        3 => 0x00E0 + rng.below(0x10),
        _ => 0x0200 + rng.below(0xFDC0 - 0x0200),
    };
    r as u16
}

fn data_len(rng: &mut Rng) -> usize {
    (match rng.below(10) {
        0 => 257 + rng.below(800),
        1 | 2 => 65 + rng.below(192),
        _ => 1 + rng.below(64),
    }) as usize
}

/// `MOV $F7,#marker` (a new port 3 value), maybe `MOV A,#; MOV X,#; MOV Y,#;
/// MOV SP,X`, then the tail: the last session parks (`BRA $` or `SLEEP`), the
/// others re-enter the boot ROM (`JMP $FFC0`, `JMP $FFC9`, or a `NOP` at
/// `$FFBF` that runs on into `$FFC0`).
fn stub(rng: &mut Rng, last: bool, marker: u8) -> Stub {
    let marker = marker.wrapping_add(1 + rng.below(255) as u8);
    let mut code = vec![vec![0x8F, marker, 0xF7]];
    if rng.chance(50) {
        let mut r = || rng.next() as u8;
        code.extend([
            vec![0xE8, r()],
            vec![0xCD, r()],
            vec![0x8D, r()],
            vec![0xBD],
        ]);
    }
    let fall = !last && rng.chance(20);
    code.push(match (last, fall, rng.below(10)) {
        (true, _, 0..=4) => vec![0x2F, 0xFE],
        (true, _, _) => vec![0xEF],
        (false, true, _) => vec![0x00],
        (false, false, 0..=6) => vec![0x5F, 0xC0, 0xFF],
        (false, false, _) => vec![0x5F, 0xC9, 0xFF],
    });
    let len = code.iter().map(Vec::len).sum::<usize>() as u16;
    let addr = if fall {
        0xFFC0 - len
    } else {
        0x0200 + rng.below(u64::from(0xFDC0 - 0x0200 - len)) as u16
    };
    let mut starts = Vec::new();
    let mut at = addr;
    for c in &code {
        starts.push(at);
        at += c.len() as u16;
    }
    Stub {
        addr,
        bytes: code.concat(),
        starts,
    }
}
