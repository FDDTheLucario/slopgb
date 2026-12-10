// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The observable trace the rederivation oracle compares
//! (`docs/rederivation/README.md` "The oracle"), shared by the `obs_trace`
//! example (the oracle binary) and `tests/oracle.rs` (the in-process side).
//!
//! A run prints a header line naming [`FORMAT`] and [`MCYCLE_READS`], then
//! one `F` line per frame: the frame count, the T-cycle count, and hashes of
//! every instruction step's CPU state (registers, IME and its EI delay, HALT
//! and STOP, double speed, the T-cycle count), of every M-cycle's trace record
//! ([`GameBoy::set_mcycle_trace`] over [`MCYCLE_READS`]), of the framebuffer
//! and each of its lines, the raw audio, VRAM, OAM, WRAM, HRAM, cartridge RAM,
//! the I/O page with IE, and CGB palette RAM. A frame ends where
//! [`GameBoy::run_frame`] ends it. [`Run::sgb`] adds the SGB observables
//! ([`sgb_fields`]) to the header and every `F` line.
//!
//! Hashes are FNV-1a 64, fixed here so that builds on different toolchains
//! agree. Change [`FORMAT`] with any change to what is hashed or printed: the
//! comparison refuses a binary whose header differs.

use std::fmt::Write as _;

use slopgb_core::{CYCLES_PER_FRAME, GameBoy, Model, RamInit, SCREEN_PIXELS, SCREEN_W};

/// Names the trace format; part of the header line.
pub const FORMAT: &str = "obs-trace 1";

/// Registers read through the debug path at every M-cycle: DIV, TIMA, IF,
/// STAT, LY, HDMA5, NR52, PCM12, PCM34, IE.
pub const MCYCLE_READS: [u16; 10] = [
    0xFF04, 0xFF05, 0xFF0F, 0xFF41, 0xFF44, 0xFF55, 0xFF26, 0xFF76, 0xFF77, 0xFFFF,
];

/// The suites' pinned power-on RAM seed (`tests/common/mod.rs`
/// `PINNED_RAM_SEED`; `tests/oracle.rs` checks they agree).
pub const RAM_SEED: u64 = 0x00C0_FFEE;

/// Model names on the command line.
pub const MODELS: [(&str, Model); 8] = [
    ("dmg0", Model::Dmg0),
    ("dmg", Model::Dmg),
    ("mgb", Model::Mgb),
    ("sgb", Model::Sgb),
    ("sgb2", Model::Sgb2),
    ("cgb", Model::Cgb),
    ("cgbe", Model::CgbE),
    ("agb", Model::Agb),
];

pub fn model(name: &str) -> Option<Model> {
    MODELS.iter().find(|(n, _)| *n == name).map(|&(_, m)| m)
}

/// A machine for `rom` on `model` with the suites' power-on RAM.
pub fn machine(rom: Vec<u8>, model: Model) -> Result<GameBoy, String> {
    let mut gb = GameBoy::new(model, rom).map_err(|e| format!("cartridge rejected: {e}"))?;
    gb.init_ram(RamInit::PowerOn(RAM_SEED));
    Ok(gb)
}

/// What to trace.
#[derive(Clone, Copy)]
pub struct Run {
    /// `F` lines to print after the save, or after the start without one.
    pub frames: u32,
    /// Print this frame's (0-based, counting every `F` line) steps and
    /// M-cycles in full, as `S` and `M` lines ahead of its `F` line.
    pub dump: Option<u32>,
    /// End the frame at the first step boundary at or past this T-cycle,
    /// print `save <cycles>`, and return the machine's state there. Frames
    /// then restart from that instant, as a run on the loaded state does.
    pub save_at: Option<u64>,
    /// Mark the header `sgb` and end every `F` line with [`sgb_fields`].
    pub sgb: bool,
}

pub struct Trace {
    pub lines: Vec<String>,
    pub state: Option<Vec<u8>>,
}

pub fn header() -> String {
    format!("{FORMAT} reads={MCYCLE_READS:04X?}")
}

/// Trace `gb` as `run` says.
pub fn trace(gb: &mut GameBoy, run: Run) -> Trace {
    trace_with(gb, run, |_| {})
}

/// [`trace`], showing `after_step` the machine after each step (the trace
/// itself is the same).
pub fn trace_with(gb: &mut GameBoy, run: Run, mut after_step: impl FnMut(&GameBoy)) -> Trace {
    gb.set_mcycle_trace(Some(MCYCLE_READS.to_vec()));
    let mut lines = vec![header()];
    if run.sgb {
        lines[0].push_str(" sgb");
    }
    let mut state = None;
    let mut audio = Vec::new();
    let mut n = 0;
    let mut left = run.frames;
    while left > 0 {
        let dumping = run.dump == Some(n);
        let (mut steps, mut mcycles, mut p1) = (Fnv::new(), Fnv::new(), Fnv::new());
        let target = gb.frame_count() + 1;
        let deadline = gb.cycles() + u64::from(CYCLES_PER_FRAME);
        let mut cut = false;
        while gb.frame_count() != target && gb.cycles() < deadline && !cut {
            gb.step();
            after_step(gb);
            let mc = gb.take_mcycle_trace();
            let st = step_record(gb);
            steps.write(st);
            mcycles.write(mc.iter().copied());
            if run.sgb {
                p1.write(p1_reads(&mc));
            }
            if dumping {
                lines.push(format!("S {}", hex(&st)));
                lines.extend(mc.chunks(MCYCLE_READS.len() + 4).map(mcycle_line));
            }
            cut = state.is_none() && run.save_at.is_some_and(|t| gb.cycles() >= t);
        }
        gb.drain_audio_raw(&mut audio);
        let mut line = frame_line(gb, steps.0, mcycles.0, &audio);
        if run.sgb {
            line.push_str(&sgb_fields(gb, p1.0));
        }
        lines.push(line);
        audio.clear();
        if cut {
            state = Some(gb.save_state());
            lines.push(format!("save {}", gb.cycles()));
            left = run.frames;
        } else if state.is_some() || run.save_at.is_none() {
            left -= 1;
        }
        n += 1;
    }
    gb.set_mcycle_trace(None);
    Trace { lines, state }
}

/// The CPU state after one step.
fn step_record(gb: &GameBoy) -> [u8; 25] {
    let r = gb.cpu_regs();
    let (halted, stopped) = gb.cpu_sleep();
    let [spl, sph] = r.sp.to_le_bytes();
    let [pcl, pch] = r.pc.to_le_bytes();
    let mut s = [0; 25];
    s[..17].copy_from_slice(&[
        r.a,
        r.f(),
        r.b,
        r.c,
        r.d,
        r.e,
        r.h,
        r.l,
        spl,
        sph,
        pcl,
        pch,
        gb.ime().into(),
        gb.ime_pending().into(),
        halted.into(),
        stopped.into(),
        gb.double_speed().into(),
    ]);
    s[17..].copy_from_slice(&gb.cycles().to_le_bytes());
    s
}

/// One M-cycle record as `M <reads> <access>`.
fn mcycle_line(rec: &[u8]) -> String {
    let (reads, access) = rec.split_at(MCYCLE_READS.len());
    let kind = match access[0] {
        1 => 'r',
        2 => 'w',
        _ => '-',
    };
    let addr = u16::from_le_bytes([access[1], access[2]]);
    format!("M {} {kind} {addr:04X} {:02X}", hex(reads), access[3])
}

fn frame_line(gb: &GameBoy, steps: u64, mcycles: u64, audio: &[(f32, f32)]) -> String {
    let fb = gb.frame();
    let mut per_line = String::with_capacity(fb.len() / SCREEN_W * 8);
    for row in fb.chunks(SCREEN_W) {
        let h = fnv(row.iter().flat_map(|p| p.to_le_bytes()));
        let _ = write!(per_line, "{:08x}", h as u32);
    }
    let read = |range: std::ops::RangeInclusive<u16>| fnv(range.map(|a| gb.debug_read(a)));
    let wram_banks = gb.region_bank_count(0xD000);
    let wram = fnv((0xC000..=0xCFFF).map(|a| gb.debug_read(a)).chain(
        (0..wram_banks).flat_map(|b| (0xD000..=0xDFFF).map(move |a| gb.debug_read_banked(b, a))),
    ));
    let (bg, obj) = gb.cgb_palette_ram();
    format!(
        "F {} {} steps={steps:016x} mc={mcycles:016x} fb={:016x} au={:016x} vram={:016x} \
         oam={:016x} wram={wram:016x} hram={:016x} sram={:016x} io={:016x} pal={:016x} \
         lines={per_line}",
        gb.frame_count(),
        gb.cycles(),
        fnv(fb.iter().flat_map(|p| p.to_le_bytes())),
        fnv(audio
            .iter()
            .flat_map(|&(l, r)| [l.to_bits(), r.to_bits()])
            .flat_map(u32::to_le_bytes)),
        fnv(gb.vram().iter().copied()),
        fnv(gb.oam().iter().copied()),
        read(0xFF80..=0xFFFE),
        fnv(gb.save_data().unwrap_or_default()),
        fnv((0xFF00..=0xFF7F).chain([0xFFFF]).map(|a| io_read(gb, a))),
        fnv(bg.iter().chain(obj).copied()),
    )
}

/// An I/O register as the oracle reports it: the debug-path read, except
/// FF56 (RP) on CPU CGB E in CGB mode, where the oracle reads bit 4 as 0. That
/// revision split had no evidence and is deleted since
/// (docs/rederivation/carryover.md, S5); here the trace keeps the oracle's
/// value so the comparison stays open on that model. A CPU read of FF56 there
/// still differs (its value reaches the registers).
fn io_read(gb: &GameBoy, addr: u16) -> u8 {
    let v = gb.debug_read(addr);
    if addr == 0xFF56 && gb.model() == Model::CgbE && gb.cgb_mode() {
        v & !0x10
    } else {
        v
    }
}

/// The values the CPU read from P1 (FF00) in one step's M-cycle records.
fn p1_reads(mc: &[u8]) -> impl Iterator<Item = u8> + '_ {
    mc.chunks(MCYCLE_READS.len() + 4)
        .map(|rec| &rec[MCYCLE_READS.len()..])
        .filter(|a| a[..3] == [1, 0x00, 0xFF])
        .map(|a| a[3])
}

/// The SGB observables as ` sgb= snes= p1= border=` hashes: the command
/// state ([`split_view`]), the rest of the SGB view, the frame's P1 reads
/// ([`p1_reads`]) and the bordered 256×224 frame
/// ([`GameBoy::sgb_border`]). 0 for a machine with no SGB view.
fn sgb_fields(gb: &GameBoy, p1: u64) -> String {
    let (sgb, snes) = gb.sgb_view_state().map_or((0, 0), |v| split_view(&v));
    let border = gb
        .sgb_border()
        .map_or(0, |b| fnv(b.iter().flat_map(|p| p.to_le_bytes())));
    format!(" sgb={sgb:016x} snes={snes:016x} p1={p1:016x} border={border:016x}")
}

/// [`GameBoy::sgb_view_state`] hashed as (command state, rest). The view
/// state is, in order: the screen palettes (16 × u32), the attribute map
/// (360), the mask, the last frame's shades, the pending `*_TRN` capture
/// (presence byte and destination) and its countdown (u32), the system
/// palettes (4096), the attribute files (4050), the border tiles (8192), the
/// border map and palettes (2176), the two border-landed flags, then the
/// SNES-side payloads, queues and flags. The command state is the palettes
/// to the mask and the system palettes to the landed flags.
fn split_view(v: &[u8]) -> (u64, u64) {
    let (head, rest) = v.split_at(64 + 360 + 1);
    let (shades, rest) = rest.split_at(SCREEN_PIXELS);
    let (pending, rest) = rest.split_at(1 + usize::from(rest[0] != 0) + 4);
    let (tail, snes) = rest.split_at(4096 + 4050 + 8192 + 2176 + 2);
    (
        fnv(head.iter().chain(tail).copied()),
        fnv(shades.iter().chain(pending).chain(snes).copied()),
    )
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .fold(String::with_capacity(b.len() * 2), |mut s, x| {
            let _ = write!(s, "{x:02X}");
            s
        })
}

/// FNV-1a, 64-bit.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xCBF2_9CE4_8422_2325)
    }

    fn write(&mut self, bytes: impl IntoIterator<Item = u8>) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
}

fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    let mut h = Fnv::new();
    h.write(bytes);
    h.0
}
