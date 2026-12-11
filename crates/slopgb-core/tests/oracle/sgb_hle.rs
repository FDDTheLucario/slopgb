// SPDX-License-Identifier: MIT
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

    /// Seven one-packet commands `$1A` (a stub with no effect, Pan Docs
    /// "Undocumented SGB commands", "Stubbed commands"), drawing no random
    /// number: a command pending before them (at most six packets more, Pan
    /// Docs "Packet format") completes, and the rest run as commands of
    /// their own. Seven, not six: the first can be garbled when a raw-write
    /// sequence leaves the receiver held.
    fn drain(&mut self) {
        for _ in 0..7 {
            let mut p = [0; 16];
            p[0] = 0x1A << 3 | 1;
            self.packet(&p, Shape::Full);
        }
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
fn sequence(index: u64, drain: bool) -> Script {
    let mut rng = Rng(index.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5CB0_5CB0_5CB0_5CB1);
    let rng = &mut rng;
    let mut s = Script::default();
    for (k, b) in index.to_le_bytes()[..3].iter().enumerate() {
        s.io("", SEQ_INDEX + k as u8, *b);
    }
    if rng_below(rng, 3) == 0 {
        s.wait(1);
    }
    let kind = rng_below(rng, 16);
    if drain && matches!(kind, 6..=8 | 11..=15) {
        s.drain();
    }
    match kind {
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

/// Sequences `0..n`, packed into ROMs as many as each script space holds,
/// each with a drain before the sequences that cut or malform a packet or
/// write P1 raw when `drained`.
fn sgb_fuzz_roms(n: u64, drained: bool) -> Vec<FuzzRom> {
    let room = 0x8000 - SCRIPT - 4;
    let mut roms = Vec::new();
    let (mut first, mut scripts, mut len) = (0, Vec::new(), 0);
    for i in 0..n {
        let s = sequence(i, drained);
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

/// Sequences of the exempt set ([`SGB_CUT_EXEMPT`]), whatever
/// `SLOPGB_SGB_FUZZ` says.
const SGB_CUT_SEQUENCES: u64 = 2000;

/// The cases `docs/rederivation/sgb-hle.md` ("De-bias: ROM-source analysis",
/// the row "A cut or bad-stop packet drops the pending command") makes differ
/// on purpose: the undrained `sgb_fuzz_<first>` ROMs of
/// `sgb_fuzz_roms(`[`SGB_CUT_SEQUENCES`]`, false)` on `sgb` and `sgb2`. A
/// start that cuts a packet, or a 1 in the stop slot, while a multi-packet
/// command is pending keeps the command here (the SNES program sees only
/// completed packets: fullsnes "SGB Port 6002h", "SGB Port 7000h-700Fh") and
/// drops it in the oracle. Each entry: `first`, the frame of the first
/// difference, its kind (`step` a CPU line, else the first differing field of
/// the frame line) and, for `step`, the line number (0 otherwise; it is the
/// same on `sgb` and `sgb2`).
const SGB_CUT_EXEMPT: [(u64, u32, &str, u32); 33] = [
    (0, 34, "snes", 0),
    (65, 14, "snes", 0),
    (138, 14, "sgb", 0),
    (198, 16, "snes", 0),
    (260, 15, "sgb", 0),
    (330, 13, "step", 4796),
    (392, 7, "sgb", 0),
    (461, 31, "step", 4772),
    (515, 15, "fb", 0),
    (564, 17, "snes", 0),
    (627, 20, "sgb", 0),
    (701, 34, "snes", 0),
    (774, 10, "snes", 0),
    (839, 38, "sgb", 0),
    (894, 19, "fb", 0),
    (939, 12, "snes", 0),
    (999, 26, "step", 4962),
    (1052, 19, "fb", 0),
    (1102, 12, "step", 10927),
    (1160, 15, "fb", 0),
    (1218, 13, "sgb", 0),
    (1278, 29, "snes", 0),
    (1346, 9, "sgb", 0),
    (1402, 44, "fb", 0),
    (1466, 16, "snes", 0),
    (1530, 17, "snes", 0),
    (1588, 11, "sgb", 0),
    (1643, 20, "snes", 0),
    (1696, 9, "snes", 0),
    (1770, 9, "fb", 0),
    (1846, 18, "fb", 0),
    (1906, 10, "sgb", 0),
    (1970, 21, "sgb", 0),
];

/// The kind of the first difference `e` of [`first_difference`] names:
/// `step` for a line other than a frame's, else its first differing field
/// among `fb`, `sgb`, `snes`, `border`.
fn sgb_kind(e: &str) -> Option<&str> {
    let rest = e.split_once(": line ")?.1;
    let fields = match rest.find([':', '\n']) {
        Some(at) if rest.as_bytes()[at] == b'\n' => return Some("step"),
        Some(at) => &rest[at..],
        None => return None,
    };
    ["fb=", "sgb=", "snes=", "border="]
        .into_iter()
        .filter_map(|k| fields.find(k).map(|at| (at, k)))
        .min()
        .map(|(_, k)| k.trim_end_matches('='))
}

/// The CPU line number of a `step` difference `e`, else 0.
fn sgb_line(e: &str) -> u32 {
    let n = e.split_once(": line ").map_or("", |x| x.1);
    let n = &n[..n.find(|c: char| !c.is_ascii_digit()).unwrap_or(n.len())];
    if sgb_kind(e) == Some("step") {
        n.parse().unwrap_or(0)
    } else {
        0
    }
}

/// An exempt case: it must differ, first in the frame and kind of its
/// [`SGB_CUT_EXEMPT`] entry.
fn sgb_exempt_case(first: u64, model: &str, got: Option<(u32, String)>) -> Result<(), String> {
    if !["sgb", "sgb2"].contains(&model) {
        return Err(format!("exempt on sgb and sgb2 only, not {model}"));
    }
    let Some((frame, e)) = got else {
        return Err("exempt but matches the oracle: drop the exemption".to_owned());
    };
    let &(_, want_frame, want_kind, want_line) = SGB_CUT_EXEMPT
        .iter()
        .find(|x| x.0 == first)
        .ok_or("no entry")?;
    match sgb_kind(&e) {
        Some(kind) if frame == want_frame && kind == want_kind && sgb_line(&e) == want_line => {
            Ok(())
        }
        _ => Err(format!(
            "exempt, but first differs beyond its signature (frame {want_frame}, {want_kind}): {e}"
        )),
    }
}

/// The plan's fuzzer: `SLOPGB_SGB_FUZZ` sequences (default
/// [`SGB_FUZZ_SEQUENCES`]), drained, on `sgb` and `sgb2` against the oracle
/// with no exemption; then the undrained ROMs of [`SGB_CUT_EXEMPT`], which
/// must differ as it says. The cases spread over the machine's threads. A
/// difference names the first differing line and the sequences that ran in
/// its frame.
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
    let cut_dir = dir.join("undrained");
    std::fs::create_dir_all(&cut_dir).expect("create the fuzz ROM dir");
    let mut roms = sgb_fuzz_roms(n, true);
    let exact = roms.len();
    let cut = sgb_fuzz_roms(SGB_CUT_SEQUENCES, false);
    assert!(
        cut.iter()
            .all(|r| SGB_CUT_EXEMPT.iter().any(|x| x.0 == r.first)),
        "an undrained ROM has no SGB_CUT_EXEMPT entry"
    );
    let used: std::collections::HashSet<u64> = cut.iter().map(|r| r.first).collect();
    assert_eq!(
        used.len(),
        SGB_CUT_EXEMPT.len(),
        "a SGB_CUT_EXEMPT entry names no undrained ROM"
    );
    roms.extend(cut);
    let paths: Vec<PathBuf> = roms
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let d = if i < exact { &dir } else { &cut_dir };
            let path = d.join(format!("sgb_fuzz_{}.gb", r.first));
            std::fs::write(&path, &r.rom).expect("write a fuzz ROM");
            path
        })
        .collect();
    let cases: Vec<(usize, &str)> = (0..roms.len())
        .flat_map(|r| [(r, "sgb"), (r, "sgb2")])
        .collect();
    let check = |r: usize, model: &str| -> Result<(), String> {
        let run = trace::Run {
            frames: roms[r].frames,
            dump: None,
            save_at: None,
            sgb: true,
        };
        let got = first_difference(&paths[r], model, run)?;
        if r >= exact {
            return sgb_exempt_case(roms[r].first, model, got);
        }
        match got {
            None => Ok(()),
            Some((frame, e)) => Err(format!(
                "{e}\n  sequences in that frame:\n    {}",
                sequences_at(&roms[r], model, frame)?
            )),
        }
    };
    let all: Vec<String> = par::par_map(jobs(), &cases, |&(r, model)| {
        check(r, model)
            .err()
            .map(|e| format!("{} [{model}]: {e}", paths[r].display()))
    })
    .into_iter()
    .flatten()
    .collect();
    let list = dir.join("differences.txt");
    std::fs::write(&list, all.join("\n")).expect("write the difference list");
    eprintln!(
        "oracle_sgb_fuzz: {n} sequences in {exact} ROMs and {} exempt ROMs on sgb and sgb2, {} frames, {:.1} s",
        roms.len() - exact,
        2 * roms.iter().map(|r| u64::from(r.frames)).sum::<u64>(),
        start.elapsed().as_secs_f64()
    );
    assert!(
        all.is_empty(),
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
    for rom in [false, true]
        .iter()
        .flat_map(|&d| sgb_fuzz_roms(150, d).into_iter().take(2))
    {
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
