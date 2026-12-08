// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The SGB HLE plan's packet fuzzer (`docs/rederivation/sgb-hle.md`,
//! Acceptance): random P1 write sequences on `sgb` and `sgb2`, traced here
//! and by the oracle with the SGB observables ([`trace::Run::sgb`]).
//!
//! A fuzz ROM is [`INTERPRETER`] over a script of sequences ([`sequence`])
//! and a random screen. Each sequence first stores its index in FF80-FF82,
//! so a difference is reported with the sequences that ran during its
//! frame, in the probe notation of the plan's Specification: `P(…)` a
//! packet, `P1(…)` with a 1 in the stop slot, `P-(…)` with no stop slot,
//! `P|k(…)` cut after k bits, `P~(…)` with no reset pulse, `w:` raw P1
//! writes, `R` a P1 read, `Wn` a wait for n VBlank starts, `Dn` a delay of
//! n loop turns, `BGP=`/`SCX=`/`SCY=` a register write.

use super::*;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Sequences per run (`SLOPGB_SGB_FUZZ=<n>` overrides).
const SGB_FUZZ_SEQUENCES: u64 = 2000;

/// Differences listed in the failure message; the count covers them all.
const SGB_FUZZ_SHOWN: usize = 20;

/// Where the ROM's screen image (tiles $8000-$97FF, map $9800-$9BFF) is.
const IMAGE: usize = 0x0200;
const IMAGE_LEN: usize = 0x1C00;
/// Where the script starts; it runs to the end of the 32 KiB ROM.
const SCRIPT: usize = IMAGE + IMAGE_LEN;

/// Script opcodes: below `OP_READ` a byte is written to P1 as it is.
const OP_READ: u8 = 0x40;
const OP_WAIT: u8 = 0x41;
const OP_IO: u8 = 0x42;
const OP_DELAY: u8 = 0x43;
const OP_END: u8 = 0xFF;

/// HRAM the script keeps: the running sequence's index (FF80-FF82,
/// [`BEFORE_FIRST`] until the first starts) and the end marker (FF83 = 1).
const SEQ_INDEX: u8 = 0x80;
const BEFORE_FIRST: u64 = 0xFF_FFFF;
const DONE: u8 = 0x83;

/// M-cycles before the script starts: up to a frame waiting for VBlank,
/// then the 12-M-cycle copy loop over the image.
const INIT_MCYCLES: u64 = 17_556 + 12 * IMAGE_LEN as u64 + 100;

/// The fuzz ROM's code at $0150. After the header jump: DI, SP = FFFE, FF80-
/// FF82 = FF, LCD off at VBlank, the image copied to $8000-$9BFF, BGP =
/// $E4, LCDC = $91, IE = VBlank, HL = the script. Then each script byte:
/// below $40 written to P1; $40 read P1; $41 n wait for n VBlank starts
/// (IF cleared, HALT with IME off); $42 r v write v to FF00+r; $43 n a
/// delay loop of n turns (4 M-cycles each, 0 = 256); anything else spins.
#[rustfmt::skip]
const INTERPRETER: &[u8] = &[
    0xF3, // di
    0x31, 0xFE, 0xFF, // ld sp,$FFFE
    0x3E, 0xFF, 0xE0, 0x80, 0xE0, 0x81, 0xE0, 0x82, // FF80-FF82 = FF
    0xF0, 0x44, 0xFE, 0x90, 0x38, 0xFA, // wv: ldh a,(LY) ; cp 144 ; jr c,wv
    0xAF, 0xE0, 0x40, // xor a ; ldh (LCDC),a
    0x21, IMAGE as u8, (IMAGE >> 8) as u8, // ld hl,IMAGE
    0x11, 0x00, 0x80, // ld de,$8000
    0x2A, 0x12, 0x13, 0x7A, 0xFE, 0x9C, 0x20, 0xF8, // copy until DE = $9C00
    0x3E, 0xE4, 0xE0, 0x47, // BGP
    0x3E, 0x91, 0xE0, 0x40, // LCDC
    0x3E, 0x01, 0xE0, 0xFF, // IE
    0x21, SCRIPT as u8, (SCRIPT >> 8) as u8, // ld hl,SCRIPT
    // next:
    0x2A, // ld a,(hl+)
    0xFE, OP_READ, 0x38, 0x10, 0x28, 0x12, // cp $40 ; jr c,write ; jr z,read
    0xFE, OP_WAIT, 0x28, 0x12, // jr z,wait
    0xFE, OP_IO, 0x28, 0x1A, // jr z,io
    0xFE, OP_DELAY, 0x28, 0x1C, // jr z,delay
    0x18, 0xFE, // end: jr end
    0xE0, 0x00, 0x18, 0xE7, // write: ldh (P1),a ; jr next
    0xF0, 0x00, 0x18, 0xE3, // read: ldh a,(P1) ; jr next
    0x46, 0x23, // wait: ld b,(hl) ; inc hl
    0xAF, 0xE0, 0x0F, 0x76, 0x00, 0x05, 0x20, 0xF8, // xor a ; ldh (IF),a ; halt ; nop ; dec b ; jr nz
    0x18, 0xD7, // jr next
    0x4E, 0x23, 0x2A, 0xE2, 0x18, 0xD1, // io: ld c,(hl) ; inc hl ; ld a,(hl+) ; ldh (c),a ; jr next
    0x46, 0x23, 0x05, 0x20, 0xFD, 0x18, 0xCA, // delay: ld b,(hl) ; inc hl ; dec b ; jr nz ; jr next
];

/// A script: its bytes, its notation, and an upper bound on its run time
/// in M-cycles (a wait counted as whole frames).
#[derive(Default)]
struct Script {
    bytes: Vec<u8>,
    notation: Vec<String>,
    mcycles: u64,
}

/// How a packet is sent.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Full,
    StopOne,
    NoStop,
    Cut(usize),
    NoReset,
}

impl Script {
    /// P1 writes the notation does not list (a packet's).
    fn raw(&mut self, values: &[u8]) {
        assert!(values.iter().all(|&v| v < OP_READ));
        self.bytes.extend_from_slice(values);
        self.mcycles += 13 * values.len() as u64;
    }

    fn writes(&mut self, values: &[u8]) {
        self.raw(values);
        let hex: Vec<String> = values.iter().map(|v| format!("{v:02X}")).collect();
        self.notation.push(format!("w:{}", hex.join(",")));
    }

    fn read(&mut self) {
        self.bytes.push(OP_READ);
        self.mcycles += 15;
        self.notation.push("R".into());
    }

    fn wait(&mut self, frames: u8) {
        assert!(frames > 0);
        self.bytes.extend([OP_WAIT, frames]);
        self.mcycles += 60 + u64::from(frames) * u64::from(CYCLES_PER_FRAME / 4);
        self.notation.push(format!("W{frames}"));
    }

    fn delay(&mut self, turns: u8) {
        self.bytes.extend([OP_DELAY, turns]);
        self.mcycles += 30 + 4 * if turns == 0 { 256 } else { u64::from(turns) };
        self.notation.push(format!("D{turns}"));
    }

    /// FF00+`reg` = `value`, noted as `name=` unless `name` is empty.
    fn io(&mut self, name: &str, reg: u8, value: u8) {
        self.bytes.extend([OP_IO, reg, value]);
        self.mcycles += 30;
        if !name.is_empty() {
            self.notation.push(format!("{name}={value:02X}"));
        }
    }

    /// One packet, LSB first: the reset pulse `w:00,30`, per bit `w:10,30`
    /// for 1 or `w:20,30` for 0, then the stop bit `w:20,30` (Pan Docs "SGB
    /// Command Packet"), reshaped as `shape` says.
    fn packet(&mut self, p: &[u8; 16], shape: Shape) {
        if shape != Shape::NoReset {
            self.raw(&[0x00, 0x30]);
        }
        let bits = if let Shape::Cut(k) = shape { k } else { 128 };
        for i in 0..bits {
            self.raw(&[
                if p[i / 8] >> (i % 8) & 1 == 1 {
                    0x10
                } else {
                    0x20
                },
                0x30,
            ]);
        }
        match shape {
            Shape::Full | Shape::NoReset => self.raw(&[0x20, 0x30]),
            Shape::StopOne => self.raw(&[0x10, 0x30]),
            Shape::NoStop | Shape::Cut(_) => {}
        }
        let tag = match shape {
            Shape::Full => "P".to_string(),
            Shape::StopOne => "P1".into(),
            Shape::NoStop => "P-".into(),
            Shape::Cut(k) => format!("P|{k}"),
            Shape::NoReset => "P~".into(),
        };
        let hex: String = p.iter().map(|b| format!("{b:02X}")).collect();
        self.notation.push(format!("{tag}({hex})"));
    }

    fn append(&mut self, other: Script) {
        self.bytes.extend(other.bytes);
        self.notation.extend(other.notation);
        self.mcycles += other.mcycles;
    }
}

fn byte(rng: &mut Rng) -> u8 {
    rng_below(rng, 256) as u8
}

/// A payload byte, biased toward the small values flags, counts, palette
/// numbers and cell coordinates take.
fn payload_byte(rng: &mut Rng) -> u8 {
    match rng_below(rng, 4) {
        0 => rng_below(rng, 4) as u8,
        1 => rng_below(rng, 20) as u8,
        _ => byte(rng),
    }
}

/// `count` packets of command `code`: the first with the header byte
/// `code * 8 + count`, the rest continuation packets.
fn packets(rng: &mut Rng, code: u8, count: u8) -> Vec<[u8; 16]> {
    (0..count.max(1))
        .map(|i| {
            let mut p = [0; 16];
            p.iter_mut().for_each(|b| *b = payload_byte(rng));
            if i == 0 {
                p[0] = code << 3 | count;
            }
            p
        })
        .collect()
}

/// [`packets`] of a random command code, $00-$1F.
fn command(rng: &mut Rng, count: u8) -> Vec<[u8; 16]> {
    let code = rng_below(rng, 32) as u8;
    packets(rng, code, count)
}

/// A packet count: 1 most often, else 0-7.
fn count(rng: &mut Rng) -> u8 {
    if rng_below(rng, 2) == 0 {
        1
    } else {
        rng_below(rng, 8) as u8
    }
}

/// The `*_TRN` commands: SOU, PAL, DATA, CHR, PCT, ATTR, OBJ.
const TRN: [u8; 7] = [0x09, 0x0B, 0x10, 0x13, 0x14, 0x15, 0x18];

/// Fuzz sequence `index`, seeded by its index alone: its index stored, an
/// optional wait, one of the kinds below, then one or two P1 reads.
fn sequence(index: u64) -> Script {
    let mut rng = Rng(index.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5CB0_5CB0_5CB0_5CB1);
    let rng = &mut rng;
    let mut s = Script::default();
    for (k, b) in index.to_le_bytes()[..3].iter().enumerate() {
        s.io("", SEQ_INDEX + k as u8, *b);
    }
    if rng_below(rng, 3) == 0 {
        s.wait(1);
    }
    match rng_below(rng, 16) {
        // A command of any code, every packet sent.
        0..=3 => {
            let n = count(rng);
            for p in command(rng, n) {
                s.packet(&p, Shape::Full);
                if rng_below(rng, 4) == 0 {
                    s.delay(byte(rng));
                }
            }
        }
        // A multi-packet command cut short.
        4 | 5 => {
            let n = 2 + rng_below(rng, 6) as u8;
            let sent = 1 + rng_below(rng, u64::from(n) - 1) as usize;
            for p in &command(rng, n)[..sent] {
                s.packet(p, Shape::Full);
            }
        }
        // A malformed packet, then maybe a good one.
        6..=8 => {
            let shape = match rng_below(rng, 4) {
                0 => Shape::StopOne,
                1 => Shape::NoStop,
                2 => Shape::Cut(rng_below(rng, 128) as usize),
                _ => Shape::NoReset,
            };
            let n = count(rng);
            s.packet(&command(rng, n)[0], shape);
            if rng_below(rng, 2) == 0 {
                s.packet(&command(rng, 1)[0], Shape::Full);
            }
        }
        9 | 10 => trn(rng, &mut s),
        11 | 12 => mlt_req(rng, &mut s),
        // Raw P1 writes, mostly without returning to $30.
        _ => {
            for _ in 0..1 + rng_below(rng, 40) {
                let v = if rng_below(rng, 3) == 0 {
                    0x10 * rng_below(rng, 4) as u8
                } else {
                    rng_below(rng, 0x40) as u8
                };
                s.writes(&[v]);
                if rng_below(rng, 4) == 0 {
                    s.read();
                }
            }
        }
    }
    for _ in 0..1 + rng_below(rng, 2) {
        s.read();
    }
    s
}

/// A `*_TRN` command, the screen's palette or scroll flipped at random
/// points of the capture window, then maybe a PAL_SET or ATTR_SET.
fn trn(rng: &mut Rng, s: &mut Script) {
    let code = TRN[rng_below(rng, TRN.len() as u64) as usize];
    s.packet(&packets(rng, code, 1)[0], Shape::Full);
    s.wait(1);
    for _ in 0..rng_below(rng, 5) {
        s.delay(byte(rng));
        let (name, reg) = [("BGP", 0x47), ("SCX", 0x43), ("SCY", 0x42)][rng_below(rng, 3) as usize];
        s.io(name, reg, byte(rng));
    }
    s.wait(1 + rng_below(rng, 2) as u8);
    match rng_below(rng, 3) {
        0 => s.packet(&packets(rng, 0x0A, 1)[0], Shape::Full),
        1 => s.packet(&packets(rng, 0x16, 1)[0], Shape::Full),
        _ => {}
    }
}

/// MLT_REQ with a random player byte (mostly 0-3), then P1 probes: a
/// release to $30 and a read, after a P14 or P15 pulse or none.
fn mlt_req(rng: &mut Rng, s: &mut Script) {
    let mut p = packets(rng, 0x11, 1)[0];
    p[1] = if rng_below(rng, 5) < 3 {
        rng_below(rng, 4) as u8
    } else {
        byte(rng)
    };
    s.packet(&p, Shape::Full);
    for _ in 0..2 + rng_below(rng, 11) {
        match rng_below(rng, 5) {
            0 => s.writes(&[0x30]),
            1 => s.writes(&[0x20, 0x30]),
            2 => s.writes(&[0x10, 0x30]),
            3 => s.writes(&[0x00, 0x30]),
            _ => {}
        }
        s.read();
    }
}

/// A fuzz ROM: its bytes, the index of its first sequence, each sequence's
/// notation, and the frames that cover its run.
struct FuzzRom {
    rom: Vec<u8>,
    first: u64,
    notation: Vec<String>,
    frames: u32,
}

/// A ROM running `scripts` (sequences `first..`) over a random screen
/// seeded by `first`, the header unlocking the SGB functions (Pan Docs "SGB
/// Unlocking": $146 = $03, $14B = $33).
fn sgb_fuzz_rom(first: u64, scripts: Vec<Script>) -> FuzzRom {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // nop ; jp $0150
    rom[0x146] = 0x03;
    rom[0x14B] = 0x33;
    rom[0x150..0x150 + INTERPRETER.len()].copy_from_slice(INTERPRETER);
    let mut rng = Rng(first.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
    rom[IMAGE..SCRIPT]
        .iter_mut()
        .for_each(|b| *b = byte(&mut rng));
    let mut all = Script::default();
    let mut notation = Vec::new();
    for s in scripts {
        notation.push(s.notation.join(" "));
        all.append(s);
    }
    all.io("", DONE, 1);
    all.bytes.push(OP_END);
    rom[SCRIPT..SCRIPT + all.bytes.len()].copy_from_slice(&all.bytes);
    let mcycles = INIT_MCYCLES + all.mcycles;
    FuzzRom {
        rom,
        first,
        notation,
        frames: (mcycles / u64::from(CYCLES_PER_FRAME / 4)) as u32 + 3,
    }
}

/// Sequences `0..n`, packed into ROMs as many as each script space holds.
fn sgb_fuzz_roms(n: u64) -> Vec<FuzzRom> {
    let room = 0x8000 - SCRIPT - 4;
    let mut roms = Vec::new();
    let (mut first, mut scripts, mut len) = (0, Vec::new(), 0);
    for i in 0..n {
        let s = sequence(i);
        if len + s.bytes.len() > room {
            roms.push(sgb_fuzz_rom(first, std::mem::take(&mut scripts)));
            (first, len) = (i, 0);
        }
        len += s.bytes.len();
        scripts.push(s);
    }
    if !scripts.is_empty() {
        roms.push(sgb_fuzz_rom(first, scripts));
    }
    roms
}

/// The sequence index the ROM holds in FF80-FF82.
fn sequence_index(gb: &slopgb_core::GameBoy) -> u64 {
    (0..3).fold(0, |i, k| {
        i | u64::from(gb.debug_read(0xFF80 + k)) << (8 * k)
    })
}

/// The sequences that ran during `frame` of `rom` on `model`: from the one
/// running at the end of the frame before to the one running at its end.
fn sequences_at(rom: &FuzzRom, model: &str, frame: u32) -> Result<String, String> {
    let mut gb = trace::machine(rom.rom.clone(), trace::model(model).expect("a model"))?;
    let run = |frames| trace::Run {
        frames,
        dump: None,
        save_at: None,
        sgb: false,
    };
    trace::trace(&mut gb, run(frame));
    let from = sequence_index(&gb);
    trace::trace(&mut gb, run(1));
    let to = sequence_index(&gb);
    if to == BEFORE_FIRST {
        return Ok("none (the ROM's start-up)".into());
    }
    let from = if from == BEFORE_FIRST {
        rom.first
    } else {
        from
    };
    let notes: Vec<String> = (from..=to)
        .map(|i| format!("#{i} {}", rom.notation[(i - rom.first) as usize]))
        .collect();
    Ok(notes.join("\n    "))
}

/// The plan's fuzzer: `SLOPGB_SGB_FUZZ` sequences (default
/// [`SGB_FUZZ_SEQUENCES`]) on `sgb` and `sgb2` against the oracle, the
/// cases spread over the machine's threads. A difference names the first
/// differing line and the sequences that ran in its frame.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary with --sgb>"]
fn oracle_sgb_fuzz() {
    let n = std::env::var("SLOPGB_SGB_FUZZ")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(SGB_FUZZ_SEQUENCES);
    assert!(
        n < BEFORE_FIRST,
        "SLOPGB_SGB_FUZZ: under {BEFORE_FIRST} sequences"
    );
    let start = std::time::Instant::now();
    let dir = std::env::temp_dir().join(format!("slopgb-sgb-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    let roms = sgb_fuzz_roms(n);
    let paths: Vec<PathBuf> = roms
        .iter()
        .map(|r| {
            let path = dir.join(format!("sgb_fuzz_{}.gb", r.first));
            std::fs::write(&path, &r.rom).expect("write a fuzz ROM");
            path
        })
        .collect();
    let cases: Vec<(usize, &str)> = (0..roms.len())
        .flat_map(|r| [(r, "sgb"), (r, "sgb2")])
        .collect();
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::new());
    let check = |r: usize, model: &str| -> Result<(), String> {
        let run = trace::Run {
            frames: roms[r].frames,
            dump: None,
            save_at: None,
            sgb: true,
        };
        match first_difference(&paths[r], model, run)? {
            None => Ok(()),
            Some((frame, e)) => Err(format!(
                "{e}\n  sequences in that frame:\n    {}",
                sequences_at(&roms[r], model, frame)?
            )),
        }
    };
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(&(r, model)) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(e) = check(r, model) {
                        let case = format!("{} [{model}]: {e}", paths[r].display());
                        failed
                            .lock()
                            .expect("no panics hold it")
                            .push((r, model, case));
                    }
                }
            });
        }
    });
    let mut failed = failed.into_inner().expect("no panics hold it");
    failed.sort_by_key(|&(r, model, _)| (r, model));
    let all: Vec<&str> = failed.iter().map(|(.., case)| case.as_str()).collect();
    let list = dir.join("differences.txt");
    std::fs::write(&list, all.join("\n")).expect("write the difference list");
    eprintln!(
        "oracle_sgb_fuzz: {n} sequences in {} ROMs on sgb and sgb2, {} frames, {:.1} s",
        roms.len(),
        2 * roms.iter().map(|r| u64::from(r.frames)).sum::<u64>(),
        start.elapsed().as_secs_f64()
    );
    assert!(
        failed.is_empty(),
        "{} of {} cases differ from the oracle (all in {}); the first {}:\n{}",
        all.len(),
        cases.len(),
        list.display(),
        SGB_FUZZ_SHOWN.min(all.len()),
        all[..SGB_FUZZ_SHOWN.min(all.len())].join("\n")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fuzz ROMs run here to their end marker within their frames, through
/// every sequence; a PAL01 packet sent through the interpreter sets
/// palette 0's colour 1 (Pan Docs "SGB Command $00").
#[test]
fn sgb_fuzz_roms_run_their_scripts() {
    let run = |frames| trace::Run {
        frames,
        dump: None,
        save_at: None,
        sgb: false,
    };
    for rom in sgb_fuzz_roms(150).iter().take(2) {
        let mut gb = trace::machine(rom.rom.clone(), slopgb_core::Model::Sgb).expect("a machine");
        trace::trace(&mut gb, run(rom.frames));
        assert_eq!(
            gb.debug_read(0xFF83),
            1,
            "ROM {} ran out of frames",
            rom.first
        );
        let last = rom.first + rom.notation.len() as u64 - 1;
        assert_eq!(sequence_index(&gb), last);
    }
    let mut pal01 = Script::default();
    let mut p = [0; 16];
    p[0] = 0x01; // PAL01, one packet
    p[3..5].copy_from_slice(&0x001Fu16.to_le_bytes()); // palette 0 colour 1: red
    pal01.packet(&p, Shape::Full);
    let rom = sgb_fuzz_rom(0, vec![pal01]);
    let mut gb = trace::machine(rom.rom, slopgb_core::Model::Sgb).expect("a machine");
    trace::trace(&mut gb, run(rom.frames));
    let view = gb.sgb_view_state().expect("an SGB view");
    assert_eq!(view[4..8], 0x00FF_0000u32.to_le_bytes());
}
