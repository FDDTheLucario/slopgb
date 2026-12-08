// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// The save points of this directory's scenarios, for `mkstate.rs` only: where
// the STAT engine's fields sit in each version's stream (the layouts of
// docs/rederivation/stat-irq.md "Frozen save-state layouts") and when a
// scenario takes a candidate.

/// The address just past the first occurrence of `code` in the program.
fn after(rom: &[u8], code: &[u8]) -> u16 {
    let p = rom[0x150..0x400]
        .windows(code.len())
        .position(|w| w == code)
        .expect("code in program");
    (0x150 + p + code.len()) as u16
}

/// The address of the `nop` after the `ei ; halt` loop.
fn halt_nop(rom: &[u8]) -> u16 {
    after(rom, &[0xFB, 0x76, 0x00, 0x18, 0xFC]) - 3
}

/// The FF41 write engine's bytes, between `stat_en` and SCY: where they start
/// and where the pending write's option tag sits. Found by walking every
/// length the span can have back from the palette anchor (SCY..OCPS are 14
/// bytes before it) until one parses to that length and is preceded by
/// LCDC and the enables.
fn engine_span(gb: &GameBoy, a: &Anchors, s: &[u8]) -> Option<(usize, usize)> {
    let v = a.version;
    let end = a.pal? - 14;
    let opt = |p: usize, payload: usize| if s[p] != 0 { 1 + payload } else { 1 };
    let parse = |start: usize| -> (usize, usize) {
        let tag = start + 1;
        if v >= 36 {
            let p = tag + opt(tag, 2);
            return (p + 1 - start, tag);
        }
        let mut p = tag + opt(tag, 5);
        if v >= 5 {
            p += opt(p, 2);
        }
        p += 1;
        p += opt(p, 3);
        (p + 7 - start, tag)
    };
    (3..=30).find_map(|len| {
        let start = end.checked_sub(len)?;
        let (got, tag) = parse(start);
        (got == len
            && s[start - 1] & 0x78 == gb.debug_read(0xFF41) & 0x78
            && s[start - 2] == gb.debug_read(0xFF40))
        .then_some((start, tag))
    })
}

/// Offsets from the PPU anchor (past OAM) of the LCD-enabled byte, the line,
/// the dot (`u16`), the stopped comparator of v2-v28, and the line level and
/// the LYC latch after the mode-0 source flag (v19 on).
struct PpuAt {
    enabled: usize,
    line: usize,
    dot: usize,
    cmp: Option<usize>,
    level: Option<usize>,
    lyc: Option<usize>,
}

fn ppu_at(a: &Anchors, s: &[u8]) -> PpuAt {
    let f = if s[a.ppu] != 0 { 3 } else { 1 };
    let (cmp, level) = match a.version {
        36.. => (None, Some(f + 17)),
        19..=35 => (Some(f + 13), Some(f + 32)),
        _ => (Some(f + 13), None),
    };
    PpuAt {
        enabled: f + 1,
        line: f + 2,
        dot: f + 3,
        cmp,
        level,
        lyc: level.map(|l| l + 1),
    }
}

fn ppu_field(label: &'static str, off: usize) -> Field {
    Field {
        label,
        section: "ppu",
        off: off as isize,
        len: 1,
    }
}

fn want(name: &str, gb: &GameBoy, rom: &[u8]) -> bool {
    let pc = gb.cpu_regs().pc;
    match name {
        "ff41_pending" => pc == after(rom, &[0x3E, 0x08, 0xE0, 0x41]),
        n if n.starts_with("lcdoff") => {
            gb.debug_read(0xFF40) & 0x80 == 0
                && pc >= after(rom, &[0x3E, 0x40, 0xE0, 0x41]) - 4
                && pc < 0x400
        }
        n if n.starts_with("hblank") => {
            pc == halt_nop(rom)
                && gb.debug_read(0xFF0F) & 0x02 == 0
                && gb.debug_read(0xFF40) & 0x80 != 0
        }
        _ => false,
    }
}

fn select(name: &str, gb: &GameBoy, _rom: &[u8], s: &[u8], a: &Anchors) -> Select {
    let v = a.version;
    let p = ppu_at(a, s);
    let byte = |off: usize| s[a.ppu + off];
    let take = |fields, need_sensitive| Select::Take {
        fields,
        need_sensitive,
    };
    match name {
        "ff41_pending" => {
            let Some((_, tag)) = engine_span(gb, a, s) else {
                return Select::Skip;
            };
            if s[tag] != 0 {
                // The value the write lands: the payload's first byte; in
                // v2-v35 also the second, the final value (equal to the first
                // from v26; the earlier clock landed the first, then the
                // final).
                let pal = a.pal.expect("palette anchor");
                let f = Field {
                    label: "pending FF41 write, value(s) to land",
                    section: "pal",
                    off: (tag + 1) as isize - pal as isize,
                    len: if v >= 36 { 1 } else { 2 },
                };
                return take(vec![f], true);
            }
        }
        n if n.starts_with("lcdoff") => {
            if byte(p.enabled) != 0 {
                return Select::Skip;
            }
            let mut fields = Vec::new();
            match (p.level, p.lyc) {
                (Some(l), Some(c)) if v >= 29 => {
                    fields.push(ppu_field("line level", l));
                    fields.push(ppu_field("LYC latch (stopped comparator)", c));
                }
                _ => fields.push(ppu_field("stopped comparator", p.cmp.expect("cmp"))),
            }
            return take(fields, !n.contains("nomatch"));
        }
        n if n.starts_with("hblank") => {
            let line = byte(p.line);
            let dot = u16::from_le_bytes([byte(p.dot), byte(p.dot + 1)]);
            if (1..=143).contains(&line) && dot <= 1 {
                let fields = p
                    .level
                    .map(|l| vec![ppu_field("line level", l)])
                    .unwrap_or_default();
                return take(fields, false);
            }
        }
        _ => {}
    }
    Select::Skip
}
