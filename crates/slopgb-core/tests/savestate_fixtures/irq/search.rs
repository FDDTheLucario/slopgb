// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// The save points of this directory's scenarios, for `mkstate.rs` only: where
// the interrupt / HALT / STOP fields sit in each version's stream (the
// layouts of docs/rederivation/interrupts-halt-stop.md "Frozen save-state
// layouts") and when a scenario takes a candidate.

/// Offsets, from the interconnect anchor, of the interrupt span's fields.
struct IcSpan {
    /// The HALT-entry IF snapshot (v26 on; before, another byte).
    entry: usize,
    /// The HBlank-DMA gate countdown (v26 on; before, another byte).
    gate: Option<usize>,
    /// The pending divider clear (v28 on).
    div: Option<usize>,
    /// The tag byte of the palette-unblock instant, the second of the three
    /// option fields (v1-v35).
    pal_tag: Option<usize>,
}

fn ic_span(a: &Anchors, s: &[u8]) -> IcSpan {
    let v = a.version;
    let start = if v >= 30 { 9 } else { 0 } + 2;
    let (entry, gate, div, opts) = match v {
        1 => (1, None, None, Some(2)),
        2..=18 => (1, Some(31), None, Some(33)),
        19..=27 => (1, Some(31), None, Some(32)),
        28..=35 => (1, Some(31), Some(32), Some(33)),
        _ => (1, Some(2), Some(3), None),
    };
    let pal_tag = opts.map(|o| {
        let first = start + o;
        first + if s[a.ic + first] != 0 { 2 } else { 1 }
    });
    IcSpan {
        entry: start + entry,
        gate: gate.map(|g| start + g),
        div: div.map(|d| start + d),
        pal_tag,
    }
}

/// Offsets, from the PPU anchor, of the LCD-enabled byte and (v2 on) the
/// LCD half-dot count.
fn ppu_span(a: &Anchors, s: &[u8]) -> (usize, Option<usize>) {
    let f = if s[a.ppu] != 0 { 3 } else { 1 };
    let count = match a.version {
        1 => None,
        2..=35 => Some(f + 8),
        _ => Some(f + 6),
    };
    (f + 1, count)
}

/// The address of the `nop` after the `ei ; halt` loop.
fn halt_nop(rom: &[u8]) -> u16 {
    let p = rom
        .windows(5)
        .position(|w| w == [0xFB, 0x76, 0x00, 0x18, 0xFC])
        .expect("halt loop");
    p as u16 + 2
}

fn ic_field(label: &'static str, off: usize) -> Field {
    Field {
        label,
        section: "ic",
        off,
        len: 1,
    }
}

/// Whether a step boundary may be a save point, before its stream is built.
fn want(name: &str, gb: &GameBoy, rom: &[u8]) -> bool {
    let pc = gb.cpu_regs().pc;
    match name {
        "halt_gate" => pc == halt_nop(rom),
        "hdma_gate" => pc == after(rom, &[0x76, 0x00]) || pc == after(rom, &[0x76, 0x00]) - 1,
        "pause_gate" | "stop_div" => {
            pc >= after(rom, &[0x10, 0x00]) - 1 && pc <= after(rom, &[0x10, 0x00]) + 1
        }
        "lcdoff_realign" => gb.double_speed() && gb.debug_read(0xFF40) & 0x80 == 0,
        "ff0f_write" | "ff0f_write_cgb" => pc == FF0F_WRITE_END,
        _ => true,
    }
}

/// The address just past the first occurrence of `code` in the program.
fn after(rom: &[u8], code: &[u8]) -> u16 {
    let p = rom[0x150..0x400]
        .windows(code.len())
        .position(|w| w == code)
        .expect("code in program");
    (0x150 + p + code.len()) as u16
}

fn select(name: &str, gb: &GameBoy, rom: &[u8], s: &[u8], a: &Anchors) -> Select {
    let v = a.version;
    let ic = ic_span(a, s);
    let byte = |off: usize| s[a.ic + off];
    let take = |fields, need_sensitive| Select::Take {
        fields,
        need_sensitive,
    };
    match name {
        "halt_gate" if v >= 26 => {
            if byte(ic.entry) != 0 {
                return take(vec![ic_field("halt-entry IF snapshot", ic.entry)], true);
            }
        }
        // Before v26 a layout state, taken on line 0 with the PPU's LY = LYC
        // byte set (v2-v35: 12 bytes after the LCD-enabled byte), so a reader
        // off by a byte there reads it as another flag.
        "halt_gate" => {
            let f = if s[a.ppu] != 0 { 3 } else { 1 };
            let line0 = s[a.ppu + f + 2] == 0;
            let cmp = v == 1 || s[a.ppu + f + 13] != 0;
            if gb.cpu_regs().pc == halt_nop(rom) && line0 && cmp {
                return take(vec![], false);
            }
        }
        "hdma_gate" | "pause_gate" if v >= 26 => {
            let g = ic.gate.expect("gate");
            if byte(g) == 1 {
                return take(vec![ic_field("HBlank-DMA gate countdown", g)], true);
            }
        }
        "stop_div" if v >= 28 => {
            let d = ic.div.expect("divider clear");
            if byte(d) != 0 {
                return take(vec![ic_field("pending divider clear", d)], true);
            }
        }
        "lcdoff_realign" if v >= 2 => {
            let (enabled, count) = ppu_span(a, s);
            let count = count.expect("count");
            if gb.double_speed() && s[a.ppu + enabled] == 0 && s[a.ppu + count] & 7 == 4 {
                let f = Field {
                    label: "LCD half-dot count",
                    section: "ppu",
                    off: count,
                    len: 1,
                };
                return take(vec![f], true);
            }
        }
        "edges" if v <= 35 => {
            if byte(ic.pal_tag.expect("v1-v35")) != 0 {
                return take(vec![], false);
            }
        }
        "ff0f_write" | "ff0f_write_cgb" => {
            if gb.cpu_regs().pc == FF0F_WRITE_END {
                return take(vec![], false);
            }
        }
        _ => {}
    }
    Select::Skip
}
