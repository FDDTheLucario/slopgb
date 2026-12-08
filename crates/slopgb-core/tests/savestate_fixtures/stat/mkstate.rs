// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// Records this directory's save-state fixtures: `regen.sh` copies this file,
// `fixture.rs` and `search.rs` into a historical tree as an example and runs
// it there with the build's label. For each scenario saved from that build it
// steps the ROM from power-on and, at every step boundary past the warm-up,
// asks `search.rs` whether the stream holds the fields the scenario wants
// non-zero. A candidate whose fields must matter is kept only when zeroing
// one of them in the stream changes what this same build does after loading
// it. It writes `<label>-<scenario>.slz` (packed as `../mkstate.rs` packs)
// and `.txt`: the state at the save point, the stream bytes around the
// fields, and the continuation this build runs from the loaded stream.

include!("fixture.rs");

/// Where the blocks the fields sit in start, found by the content the ROMs
/// sign.
pub struct Anchors {
    pub version: u16,
    /// Just past HRAM: the interconnect's own fields (from v30 the cart bus
    /// byte and its u64 stamp, then IF, IE, then the interrupt span).
    pub ic: usize,
    /// Just past OAM: the PPU's OAM DMA view, then its line clock.
    pub ppu: usize,
    /// The start of the BG palette RAM (64 bytes, then the OBJ palette's
    /// 64), when that content is unique in the stream.
    pub pal: Option<usize>,
}

/// A field of the stream: `section` "ic", "ppu" or "pal", the offset from
/// that anchor (negative: before it), the length.
pub struct Field {
    pub label: &'static str,
    pub section: &'static str,
    pub off: isize,
    pub len: usize,
}

pub enum Select {
    Skip,
    Take {
        fields: Vec<Field>,
        need_sensitive: bool,
    },
}

include!("search.rs");

/// Candidates whose fields did not matter, tried before giving up.
const MAX_TRIES: u32 = 1_500;

/// The token packing `../mkstate.rs` uses (the migration test's `unpack`
/// reverses it).
fn pack(data: &[u8]) -> Vec<u8> {
    fn varint(out: &mut Vec<u8>, mut v: usize) {
        while v >= 0x80 {
            out.push((v as u8 & 0x7F) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    fn literals(out: &mut Vec<u8>, lits: &mut Vec<u8>) {
        if !lits.is_empty() {
            out.push(0);
            varint(out, lits.len());
            out.append(lits);
        }
    }
    let mut out = Vec::new();
    let mut lits = Vec::new();
    let mut seen: std::collections::HashMap<&[u8], Vec<usize>> = Default::default();
    let mut i = 0;
    while i < data.len() {
        let key = data.get(i..i + 4);
        let (mut len, mut dist) = (0, 0);
        for &j in key
            .and_then(|k| seen.get(k))
            .into_iter()
            .flatten()
            .rev()
            .take(16)
        {
            let n = (0..data.len() - i)
                .take_while(|&n| data[j + n] == data[i + n])
                .count();
            if n > len {
                (len, dist) = (n, i - j);
            }
        }
        let step = if len >= 4 { len } else { 1 };
        for k in i..(i + step).min(data.len().saturating_sub(3)) {
            seen.entry(&data[k..k + 4]).or_default().push(k);
        }
        if len >= 4 {
            literals(&mut out, &mut lits);
            out.push(1);
            varint(&mut out, len);
            varint(&mut out, dist);
        } else {
            lits.push(data[i]);
        }
        i += step;
    }
    literals(&mut out, &mut lits);
    out
}

/// The one place `needle` occurs in `hay`, checking `hint` first.
fn find(hay: &[u8], needle: &[u8], hint: &mut usize) -> Option<usize> {
    if hay.get(*hint..*hint + needle.len()) == Some(needle) {
        return Some(*hint);
    }
    let mut hits = hay
        .windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle);
    let first = hits.next()?.0;
    if hits.next().is_some() {
        return None;
    }
    *hint = first;
    Some(first)
}

fn anchors(gb: &GameBoy, s: &[u8], hints: &mut [usize; 3]) -> Anchors {
    let hram: Vec<u8> = (0xFF80..=0xFFFE).map(|a| gb.debug_read(a)).collect();
    let ic = find(s, &hram, &mut hints[0]).expect("HRAM signature unique") + hram.len();
    let ppu = find(s, gb.oam(), &mut hints[1]).expect("OAM signature unique") + 0xA0;
    // The palette anchor is looked for until it is once not unique (a DMG's
    // all-zero palette RAM), so a scan does not search the stream each step.
    let pal = if hints[2] == usize::MAX {
        None
    } else {
        let (bg, obj) = gb.cgb_palette_ram();
        let pals: Vec<u8> = bg.iter().chain(obj.iter()).copied().collect();
        let p = find(s, &pals, &mut hints[2]);
        if p.is_none() {
            hints[2] = usize::MAX;
        }
        p
    };
    Anchors {
        version: u16::from_le_bytes([s[4], s[5]]),
        ic,
        ppu,
        pal,
    }
}

/// The continuation this build runs from `bytes`, over `steps` steps.
fn reload(sc: &Scenario, bytes: &[u8], steps: u32) -> String {
    let mut gb = GameBoy::new(sc.model, (sc.rom)()).expect("ROM loads");
    match gb.load_state(bytes) {
        Ok(()) => continuation(&mut gb, steps),
        Err(e) => format!("load error {e:?}\n"),
    }
}

/// Steps a field's effect is looked for in: a moved M-cycle shows in the
/// first steps' dot counts.
const QUICK_STEPS: u32 = 2_000;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn base(a: &Anchors, section: &str) -> usize {
    match section {
        "ic" => a.ic,
        "ppu" => a.ppu,
        _ => a.pal.expect("palette anchor"),
    }
}

fn record(
    sc: &Scenario,
    label: &str,
    out: &str,
    steps: u32,
    mut gb: GameBoy,
    s: &[u8],
    a: &Anchors,
    fields: &[(Field, bool)],
) {
    let r = gb.cpu_regs();
    let mut t = format!(
        "scenario={} model={} build={label} version={}\nsteps={steps}\n",
        sc.name, sc.model_name, a.version
    );
    t += &format!(
        "regs=pc {:04x} sp {:04x} a {:02x} f {:02x} b {:02x} c {:02x} d {:02x} e {:02x} h {:02x} l {:02x} ime={} ds={}\n",
        r.pc,
        r.sp,
        r.a,
        r.f(),
        r.b,
        r.c,
        r.d,
        r.e,
        r.h,
        r.l,
        gb.ime(),
        gb.double_speed()
    );
    let io: Vec<u8> = (0xFF00..=0xFF7F).map(|x| gb.debug_read(x)).collect();
    t += &format!("io_ff00={}\nie={:02x}\n", hex(&io), gb.debug_read(0xFFFF));
    t += &format!(
        "ic_at={} ic_bytes={}\n",
        a.ic,
        hex(&s[a.ic..(a.ic + 64).min(s.len())])
    );
    t += &format!(
        "ppu_at={} ppu_bytes={}\n",
        a.ppu,
        hex(&s[a.ppu..a.ppu + 64])
    );
    if let Some(p) = a.pal {
        t += &format!("pal_at={p}\n");
    }
    for (f, sens) in fields {
        let at = base(a, f.section).wrapping_add_signed(f.off);
        t += &format!(
            "field {}: {}{:+} = {} sensitive={}\n",
            f.label,
            f.section,
            f.off,
            hex(&s[at..at + f.len]),
            if *sens { "yes" } else { "no" }
        );
    }
    let cont = reload(sc, s, sc.cont_steps);
    t += &format!("cont_steps={}\n{cont}", sc.cont_steps);
    let live = continuation(&mut gb, sc.cont_steps);
    if live == cont {
        t += "live=same\n";
    } else {
        for l in live.lines() {
            t += &format!("live.{l}\n");
        }
    }
    let name = format!("{out}/{label}-{}", sc.name);
    std::fs::write(format!("{name}.slz"), pack(s)).expect("write state");
    std::fs::write(format!("{name}.txt"), t).expect("write summary");
    println!("{label} {}: saved at step {steps}", sc.name);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (label, out, only) = (&args[1], &args[2], &args[3..]);
    for sc in scenarios() {
        if !sc.labels.contains(&label.as_str())
            || (!only.is_empty() && !only.contains(&sc.name.to_string()))
        {
            continue;
        }
        let rom = (sc.rom)();
        let mut gb = GameBoy::new(sc.model, rom.clone()).expect("ROM loads");
        let mut hints = [0; 3];
        let (mut tries, mut done) = (0, false);
        for step in 1..=sc.max_steps {
            gb.step();
            if step % 200_000 == 0 {
                eprintln!("{label} {}: step {step}, {tries} candidates tried", sc.name);
            }
            if step < sc.warmup_steps || !want(sc.name, &gb, &rom) {
                continue;
            }
            let s = gb.save_state();
            let a = anchors(&gb, &s, &mut hints);
            let Select::Take {
                fields,
                need_sensitive,
            } = select(sc.name, &gb, &rom, &s, &a)
            else {
                continue;
            };
            let quick = sc.cont_steps.min(QUICK_STEPS);
            let cont = reload(&sc, &s, quick);
            let fields: Vec<(Field, bool)> = fields
                .into_iter()
                .map(|f| {
                    let at = base(&a, f.section).wrapping_add_signed(f.off);
                    let mut z = s.clone();
                    z[at..at + f.len].fill(0);
                    let sens = reload(&sc, &z, quick) != cont;
                    (f, sens)
                })
                .collect();
            if need_sensitive && !fields.iter().any(|(_, s)| *s) {
                tries += 1;
                if tries >= MAX_TRIES {
                    break;
                }
                continue;
            }
            record(&sc, label, out, step, gb, &s, &a, &fields);
            done = true;
            break;
        }
        if !done {
            println!(
                "{label} {}: NO FIXTURE ({tries} candidates, none whose fields matter)",
                sc.name
            );
        }
    }
}
