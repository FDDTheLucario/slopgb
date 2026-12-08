// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The S-DSP trace format, shared by `examples/dsp_trace.rs` and
//! `tests/dsp_oracle.rs` (`docs/rederivation/snes-audio.md` task 2).
//!
//! A stream drives [`SDsp`] through its public boundary only: register and
//! APU RAM writes in, one [`SDsp::sample`] per output sample, then the live
//! `ENVX`, `OUTX` and `ENDX` reads. Text, one item per line, `#` comments:
//!
//! ```text
//! stream <name> <samples>          power-on SDsp, RAM = the base image, run <samples> samples
//! ram <sample> <addr> <hexbytes>   write the bytes from <addr> (wrapping) before sample <sample>
//! reg <sample> <reg> <val>         SDsp::write(<reg>, <val>) before sample <sample>
//! ```
//!
//! `<sample>` is decimal, `<addr>`, `<reg>`, `<val>` and the bytes hex. Items
//! of one sample apply in file order; sample indices never decrease.

use slopgb_snes_apu::dsp::SDsp;

pub type Aram = [u8; 0x1_0000];

/// First word of a dump, naming the format.
pub const HEADER: &str = "dsp-trace v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Ram { addr: u16, bytes: Vec<u8> },
    Reg { reg: u8, val: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub sample: u32,
    pub item: Item,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    pub name: String,
    pub samples: u32,
    pub events: Vec<Event>,
}

impl Stream {
    pub fn to_text(&self) -> String {
        use std::fmt::Write as _;
        let mut t = format!("stream {} {}\n", self.name, self.samples);
        for e in &self.events {
            match &e.item {
                Item::Ram { addr, bytes } => {
                    let _ = write!(t, "ram {} {addr:04x} ", e.sample);
                    for b in bytes {
                        let _ = write!(t, "{b:02x}");
                    }
                    t.push('\n');
                }
                Item::Reg { reg, val } => {
                    let _ = writeln!(t, "reg {} {reg:02x} {val:02x}", e.sample);
                }
            }
        }
        t
    }
}

pub fn parse(text: &str) -> Result<Vec<Stream>, String> {
    let mut streams: Vec<Stream> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let bad = |what: &str| format!("line {}: {what}: {raw}", n + 1);
        let f: Vec<&str> = line.split_ascii_whitespace().collect();
        if let ["stream", name, samples] = f[..] {
            let samples = samples.parse().map_err(|_| bad("sample count"))?;
            streams.push(Stream {
                name: name.to_owned(),
                samples,
                events: Vec::new(),
            });
            continue;
        }
        let s = streams
            .last_mut()
            .ok_or_else(|| bad("item before `stream`"))?;
        let (kind, sample, a, b) = match f[..] {
            [kind @ ("ram" | "reg"), sample, a, b] => (kind, sample, a, b),
            _ => return Err(bad("expected `ram` or `reg` with three fields")),
        };
        let sample: u32 = sample.parse().map_err(|_| bad("sample index"))?;
        let last = s.events.last().map_or(0, |e| e.sample);
        if sample < last || sample >= s.samples {
            return Err(bad("sample index out of order or past the stream"));
        }
        let item = if kind == "reg" {
            Item::Reg {
                reg: u8::from_str_radix(a, 16).map_err(|_| bad("register"))?,
                val: u8::from_str_radix(b, 16).map_err(|_| bad("value"))?,
            }
        } else {
            Item::Ram {
                addr: u16::from_str_radix(a, 16).map_err(|_| bad("address"))?,
                bytes: hex_bytes(b).ok_or_else(|| bad("hex bytes"))?,
            }
        };
        s.events.push(Event { sample, item });
    }
    Ok(streams)
}

pub fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || s.len() > 2 * 0x1_0000 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// What one sample makes observable at the boundary.
pub struct Record {
    pub l: i16,
    pub r: i16,
    pub envx_reads: [u8; 8],
    pub outx_reads: [u8; 8],
    pub endx_read: u8,
}

impl Record {
    fn line(&self, i: u32, voices: bool) -> String {
        let mut s = format!("{i} {} {}", self.l, self.r);
        if voices {
            let hex = |v: &[u8]| v.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>();
            s += &format!(
                " | {} | {} | {:02x}",
                hex(&self.envx_reads).join(" "),
                hex(&self.outx_reads).join(" "),
                self.endx_read
            );
        }
        s
    }
}

impl Record {
    /// Add the record to `h` the way `--hash` does: L, R (little-endian),
    /// ENVX 0-7, OUTX 0-7, ENDX.
    pub fn hash(&self, h: &mut Fnv) {
        h.bytes(&self.l.to_le_bytes());
        h.bytes(&self.r.to_le_bytes());
        h.bytes(&self.envx_reads);
        h.bytes(&self.outx_reads);
        h.bytes(&[self.endx_read]);
    }
}

/// Apply the stream's items for sample `i`, in file order.
pub fn apply(stream: &Stream, i: u32, dsp: &mut SDsp, ram: &mut Aram) {
    let first = stream.events.partition_point(|e| e.sample < i);
    for e in stream.events[first..].iter().take_while(|e| e.sample == i) {
        match &e.item {
            Item::Reg { reg, val } => dsp.write(*reg, *val),
            Item::Ram { addr, bytes } => {
                for (k, &b) in bytes.iter().enumerate() {
                    ram[usize::from(addr.wrapping_add(k as u16))] = b;
                }
            }
        }
    }
}

/// Run one sample, then read ENDX, ENVX and OUTX.
pub fn sample(dsp: &mut SDsp, ram: &mut Aram) -> Record {
    let (l, r) = dsp.sample(ram);
    let mut rec = Record {
        l,
        r,
        envx_reads: [0; 8],
        outx_reads: [0; 8],
        endx_read: dsp.read(0x7C),
    };
    for v in 0..8u8 {
        rec.envx_reads[usize::from(v)] = dsp.read(v << 4 | 0x08);
        rec.outx_reads[usize::from(v)] = dsp.read(v << 4 | 0x09);
    }
    rec
}

/// Run `stream` from power-on with `base` as the initial RAM, calling `each`
/// after every sample; returns the final RAM (the echo buffer lives there).
pub fn run(stream: &Stream, base: &Aram, mut each: impl FnMut(u32, &Record)) -> Box<Aram> {
    let mut dsp = SDsp::new();
    let mut ram = Box::new(*base);
    for i in 0..stream.samples {
        apply(stream, i, &mut dsp, &mut ram);
        each(i, &sample(&mut dsp, &mut ram));
    }
    ram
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

/// The FNV-1a hash of the whole 64 KiB RAM.
pub fn ram_hash(ram: &Aram) -> u64 {
    let mut a = Fnv::new();
    a.bytes(&ram[..]);
    a.0
}

/// `<name> <hash of every sample's record> <hash of the final RAM>`.
pub fn hash_line(stream: &Stream, base: &Aram) -> String {
    let mut h = Fnv::new();
    let ram = run(stream, base, |_, rec| rec.hash(&mut h));
    format!("{} {:016x} {:016x}", stream.name, h.0, ram_hash(&ram))
}

/// The header, one line per sample (`<i> <L> <R>`, with `voices`
/// `| ENVX 0-7 | OUTX 0-7 | ENDX` in hex) and `aram <hash of the final RAM>`.
pub fn dump(stream: &Stream, base: &Aram, voices: bool) -> Vec<String> {
    let mut lines = vec![format!("{HEADER} {} {}", stream.name, stream.samples)];
    let ram = run(stream, base, |i, rec| lines.push(rec.line(i, voices)));
    lines.push(format!("aram {:016x}", ram_hash(&ram)));
    lines
}
