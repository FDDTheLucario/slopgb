// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The SPC700 port-script format and its trace, shared by
//! `examples/spc_trace.rs` and `tests/spc_oracle.rs`
//! (`docs/rederivation/snes-audio.md`, task "IPL clean room").
//!
//! A script drives a power-on [`Spc700`] through its public boundary only:
//! the initial APU RAM, then CPU-side comm-port writes
//! ([`Spc700::snes_write_port`], what the SNES writes to `$2140-$2143`) between
//! instructions. Text, one item per line, `#` comments:
//!
//! ```text
//! script <name> <cycles> <ram-seed>   power-on SPC700; run until <cycles> SPC cycles have elapsed
//! port <cycle> <n> <val>              CPU side writes <val> to port <n> (0-3)
//! ```
//!
//! `<cycles>`, `<ram-seed>` and `<cycle>` are decimal, `<n>` and `<val>` hex.
//! APU RAM starts as zeros for seed 0, else as [`fill`]'s 64 KiB. A write at
//! `<cycle>` lands at the first instruction boundary whose elapsed cycle count
//! is `>= <cycle>`, before that instruction; writes of one boundary apply in
//! file order. Cycles never decrease and stay below `<cycles>`.
//!
//! The trace is what the outside of the SPC700 sees, checked at every
//! instruction boundary (cycles = the count at the end of the instruction):
//!
//! ```text
//! spc-trace v1 <name> <cycles> <ram-seed>
//! port <cycle> <p0> <p1> <p2> <p3>    the CPU-readable ports (snes_read_port), at 0 and on change
//! io <cycle> <32 hex digits>          Spc700::io_snapshot ($F0-$FF), at 0 and on change
//! dsp <cycle> <reg> <val>             a write to the S-DSP register selected by $F2
//! ram <cycle> <addr> <val>            an APU RAM byte changed (writing the value already there is not seen)
//! entry <cycle> <a> <x> <y> <sp> <psw>   port 3 changed: the registers then
//! end <cycle> <FNV-1a 64 of the final RAM>
//! ```
//!
//! Lines of one boundary come in the order dsp, ram (by address), io, port,
//! entry. Port 3 is the uploaded code's marker: a stub that starts with
//! `MOV $F7,#imm` (which changes no register or flag) reports the state it was
//! entered with. No program counter or instruction is ever printed.

use std::cell::RefCell;
use std::rc::Rc;

use slopgb_snes_apu::spc700::{Dsp, Spc700};

/// First word of a dump, naming the format.
pub const HEADER: &str = "spc-trace v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortWrite {
    pub cycle: u64,
    pub port: u8,
    pub val: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub name: String,
    pub cycles: u64,
    pub ram_seed: u64,
    pub writes: Vec<PortWrite>,
}

impl Script {
    pub fn to_text(&self) -> String {
        use std::fmt::Write as _;
        let mut t = format!("script {} {} {}\n", self.name, self.cycles, self.ram_seed);
        for w in &self.writes {
            let _ = writeln!(t, "port {} {:x} {:02x}", w.cycle, w.port, w.val);
        }
        t
    }
}

pub fn parse(text: &str) -> Result<Vec<Script>, String> {
    let mut scripts: Vec<Script> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let bad = |what: &str| format!("line {}: {what}: {raw}", n + 1);
        let f: Vec<&str> = line.split_ascii_whitespace().collect();
        match f[..] {
            ["script", name, cycles, seed] => scripts.push(Script {
                name: name.to_owned(),
                cycles: cycles.parse().map_err(|_| bad("cycle count"))?,
                ram_seed: seed.parse().map_err(|_| bad("RAM seed"))?,
                writes: Vec::new(),
            }),
            ["port", cycle, port, val] => {
                let s = scripts
                    .last_mut()
                    .ok_or_else(|| bad("`port` before `script`"))?;
                let w = PortWrite {
                    cycle: cycle.parse().map_err(|_| bad("cycle"))?,
                    port: u8::from_str_radix(port, 16)
                        .ok()
                        .filter(|&p| p < 4)
                        .ok_or_else(|| bad("port"))?,
                    val: u8::from_str_radix(val, 16).map_err(|_| bad("value"))?,
                };
                let last = s.writes.last().map_or(0, |w| w.cycle);
                if w.cycle < last || w.cycle >= s.cycles {
                    return Err(bad("cycle out of order or past the script"));
                }
                s.writes.push(w);
            }
            _ => return Err(bad("expected `script` or `port`")),
        }
    }
    Ok(scripts)
}

/// The initial APU RAM: zeros for seed 0, else splitmix64 from `seed`, each
/// output little-endian.
pub fn fill(seed: u64) -> Box<[u8; 0x1_0000]> {
    let mut ram = Box::new([0u8; 0x1_0000]);
    if seed != 0 {
        let mut rng = Rng(seed);
        for chunk in ram.chunks_mut(8) {
            chunk.copy_from_slice(&rng.next().to_le_bytes());
        }
    }
    ram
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
}

/// The S-DSP writes `(raw $F2 value, value)` the SPC700 made, oldest first.
pub type DspWrites = Rc<RefCell<Vec<(u8, u8)>>>;

/// The S-DSP as the SPC700 sees it: logs every write, reads back the last
/// value written to the register.
struct DspLog {
    regs: [u8; 128],
    writes: DspWrites,
}

impl Dsp for DspLog {
    fn read(&mut self, addr: u8) -> u8 {
        self.regs[usize::from(addr & 0x7F)]
    }

    fn write(&mut self, addr: u8, val: u8) {
        if addr < 0x80 {
            self.regs[usize::from(addr)] = val;
        }
        self.writes.borrow_mut().push((addr, val));
    }
}

/// A power-on SPC700 with `seed`'s RAM and the logging S-DSP attached; the
/// log is the second value.
pub fn power_on(seed: u64) -> (Spc700, DspWrites) {
    let mut spc = Spc700::new();
    spc.apu_ram_mut().copy_from_slice(&fill(seed)[..]);
    let writes = Rc::new(RefCell::new(Vec::new()));
    spc.attach_dsp(Box::new(DspLog {
        regs: [0; 128],
        writes: Rc::clone(&writes),
    }));
    (spc, writes)
}

fn ports(spc: &Spc700) -> [u8; 4] {
    std::array::from_fn(|n| spc.snes_read_port(n))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Run `script`, handing every trace line to `each`; the SPC700 at the end.
pub fn run(script: &Script, mut each: impl FnMut(String)) -> Spc700 {
    let (mut spc, dsp) = power_on(script.ram_seed);
    let mut ram = spc.apu_ram().to_vec();
    let (mut port, mut io) = (ports(&spc), spc.io_snapshot());
    each(format!(
        "{HEADER} {} {} {}",
        script.name, script.cycles, script.ram_seed
    ));
    each(format!(
        "port 0 {:02x} {:02x} {:02x} {:02x}",
        port[0], port[1], port[2], port[3]
    ));
    each(format!("io 0 {}", hex(&io)));
    let mut writes = script.writes.iter().peekable();
    let mut cycle = 0u64;
    while cycle < script.cycles {
        while let Some(w) = writes.next_if(|w| w.cycle <= cycle) {
            spc.snes_write_port(usize::from(w.port), w.val);
        }
        cycle += u64::from(spc.step());
        for (reg, val) in dsp.borrow_mut().drain(..) {
            each(format!("dsp {cycle} {reg:02x} {val:02x}"));
        }
        let now = spc.apu_ram();
        if now[..] != ram[..] {
            for (i, (n, r)) in now.chunks(64).zip(ram.chunks_mut(64)).enumerate() {
                if n != r {
                    for (j, (&a, &b)) in n.iter().zip(r.iter()).enumerate() {
                        if a != b {
                            each(format!("ram {cycle} {:04x} {a:02x}", i * 64 + j));
                        }
                    }
                    r.copy_from_slice(n);
                }
            }
        }
        if spc.io_snapshot() != io {
            io = spc.io_snapshot();
            each(format!("io {cycle} {}", hex(&io)));
        }
        let p = ports(&spc);
        if p != port {
            each(format!(
                "port {cycle} {:02x} {:02x} {:02x} {:02x}",
                p[0], p[1], p[2], p[3]
            ));
            if p[3] != port[3] {
                each(format!(
                    "entry {cycle} {:02x} {:02x} {:02x} {:02x} {:02x}",
                    spc.a,
                    spc.x,
                    spc.y,
                    spc.sp,
                    spc.psw.to_byte()
                ));
            }
            port = p;
        }
    }
    let mut h = Fnv::new();
    h.bytes(&spc.apu_ram()[..]);
    each(format!("end {cycle} {:016x}", h.0));
    spc
}

/// FNV-1a, 64-bit: stable across toolchains, unlike `DefaultHasher`.
pub struct Fnv(pub u64);

impl Fnv {
    pub fn new() -> Self {
        Fnv(0xCBF2_9CE4_8422_2325)
    }

    pub fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x0100_0000_01B3);
        }
    }
}

pub fn dump(script: &Script) -> Vec<String> {
    let mut lines = Vec::new();
    run(script, |l| lines.push(l));
    lines
}

/// `<name> <FNV-1a 64 of the trace, each line followed by a newline>`.
pub fn hash_line(script: &Script) -> String {
    let mut h = Fnv::new();
    run(script, |l| {
        h.bytes(l.as_bytes());
        h.bytes(b"\n");
    });
    format!("{} {:016x}", script.name, h.0)
}
