// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

// The save points of this directory's scenarios, for `mkstate.rs` only: where
// the window bytes sit in each version's PPU block (the layouts of
// docs/rederivation/ppu-window.md "Frozen save-state layouts") and when a
// scenario takes a candidate. The PPU block is entered at its render-register
// copy (`SCY SCX BGP OBP0 OBP1 WY WX`, which the ROMs sign), the head and
// tail lie before it, the render block after it; a walk that does not end
// where the frame buffer starts is refused.

/// Stream positions of the window bytes in one state.
struct Win {
    /// Window-Y head: byte 0 the latch; v16 on, bytes 1-2 its dot; v14 on,
    /// the last byte the WY / LCDC.5 lag.
    head: usize,
    lag: Option<usize>,
    /// Tail: the row counter, then the carried request.
    row: usize,
    pending: usize,
    /// Render block: the window fetch flag, the line's activation flag.
    win_mode: usize,
    win_active: usize,
}

fn head_len(v: u16) -> usize {
    match v {
        1 => 3,
        2..=13 => 7,
        14..=15 => 2,
        _ => 4,
    }
}

/// The start of the render-register copy: `SCY SCX BGP OBP0 OBP1 * WX`
/// (WY may be on its way) found after the PPU anchor, minus LCDC (and from
/// v2 the render LCDC) before it.
fn eff_start(gb: &GameBoy, s: &[u8], a: &Anchors) -> Option<usize> {
    let r = |x: u16| gb.debug_read(x);
    let pat = [r(0xFF42), r(0xFF43), r(0xFF47), r(0xFF48), r(0xFF49), 0, r(0xFF4B)];
    let mut hits = s[a.ppu..].windows(7).enumerate().filter(|(_, w)| {
        w.iter().zip(&pat).enumerate().all(|(i, (x, p))| i == 5 || x == p)
    });
    let p = a.ppu + hits.next()?.0;
    if hits.next().is_some() {
        return None;
    }
    Some(p - if a.version >= 2 { 2 } else { 1 })
}

fn win(gb: &GameBoy, s: &[u8], a: &Anchors) -> Option<Win> {
    let v = a.version;
    let e = eff_start(gb, s, a)?;
    let mut before = 3 + usize::from(v < 36);
    if (2..=35).contains(&v) {
        before += 8;
    }
    if (2..=13).contains(&v) {
        before += 2;
    }
    let head = e - before - head_len(v);
    let lag = match v {
        14..=15 => Some(head + 1),
        16.. => Some(head + 3),
        _ => None,
    };
    // Render block start: past the copy, the staged write, the render-LCDC
    // write, the tile-select glitch, the object-enable lag, the scan size.
    let mut p = e + if v >= 2 { 9 } else { 8 };
    p += if s[p] != 0 { 5 } else { 1 };
    if v >= 2 {
        p += if s[p] != 0 { 3 } else { 1 };
    }
    p += usize::from(v >= 20) + usize::from((12..=35).contains(&v)) + usize::from(v >= 13);
    let fetch_x = p + if v >= 2 { 20 } else { 18 };
    let mut w = fetch_x + 1 + if v >= 25 { 2 } else { 1 };
    w += 5 + if v >= 23 { 3 } else { 0 } + usize::from(v >= 24);
    w += 50 + 1 + 2 + if v >= 12 { 2 } else { 0 } + if v >= 21 { 50 } else { 0 } + 8 + 32;
    let (before_prefill, after_prefill) = match v {
        1 => (4, 0),
        2..=13 => (15, 3),
        14 => (15, 5),
        15..=35 => (16, 5),
        _ => (12, 4),
    };
    let end = w + before_prefill + 1 + after_prefill;
    let first = gb.frame()[0].to_le_bytes();
    if s.get(end..end + 4) != Some(&first[..]) {
        eprintln!("v{v}: the render walk ends at {end}, not at the frame buffer");
        return None;
    }
    Some(Win {
        head,
        lag,
        row: e - 2,
        pending: e - 1,
        win_mode: fetch_x + 1,
        win_active: w,
    })
}

fn ppu_field(label: &'static str, a: &Anchors, at: usize) -> Field {
    Field { label, section: "ppu", off: at - a.ppu, len: 1 }
}

/// The address just past the `ldh (WY),a` of the lag ROM's STAT handler.
fn wy_write_end(rom: &[u8]) -> u16 {
    let p = rom[0x400..0x600].windows(5).position(|w| w == [0xE0, 0x4A, 0xE1, 0xF1, 0xD9]);
    p.map_or(0, |p| (0x400 + p + 2) as u16)
}

/// Whether a step boundary may be a save point, before its stream is built.
fn want(name: &str, gb: &GameBoy, rom: &[u8]) -> bool {
    if name == "wy_lag_cgb" {
        return gb.cpu_regs().pc == wy_write_end(rom);
    }
    (130..=143).contains(&gb.debug_read(0xFF44))
}

fn select(name: &str, gb: &GameBoy, _rom: &[u8], s: &[u8], a: &Anchors) -> Select {
    let Some(w) = win(gb, s, a) else {
        return Select::Skip;
    };
    let mode = gb.debug_read(0xFF41) & 3;
    let take = |fields, need_sensitive| Select::Take { fields, need_sensitive };
    let latch = ppu_field("window-Y latch", a, w.head);
    let row = ppu_field("row counter", a, w.row);
    match name {
        "wy_latched" | "wy_latched_cgb" if mode != 3 && s[w.head] == 1 && s[w.row] > 0 && s[w.row] != 0xFF => {
            take(vec![latch, row], true)
        }
        "win_mode3" | "win_mode3_cgb" if mode == 3 && s[w.win_mode] == 1 && s[w.win_active] == 1 => take(
            vec![
                ppu_field("window fetch flag", a, w.win_mode),
                ppu_field("line activation flag", a, w.win_active),
                latch,
                row,
            ],
            true,
        ),
        "wx166_hblank" if mode == 0 && s[w.pending] == 1 && s[w.win_active] == 1 => take(
            vec![
                ppu_field("carried request", a, w.pending),
                ppu_field("line activation flag", a, w.win_active),
            ],
            true,
        ),
        "wx166_mode2" if mode == 2 && s[w.pending] == 1 => {
            take(vec![ppu_field("carried request", a, w.pending)], true)
        }
        "wy_lag_cgb" if w.lag.is_some_and(|l| s[l] & 0x80 != 0) => {
            take(vec![ppu_field("WY / LCDC.5 lag", a, w.lag.expect("lag"))], true)
        }
        _ => Select::Skip,
    }
}
