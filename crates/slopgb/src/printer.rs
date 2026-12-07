// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The virtual **Game Boy Printer**: a serial slave the Game Boy clocks as
//! master, one byte per transfer, answering on the same transfer. Every
//! completed print lands as a PNG in the output directory.
//!
//! Protocol (Pan Docs "Game Boy Printer"): a packet is `$88 $33`, command,
//! compression flag, little-endian length, data, a little-endian checksum
//! (the 16-bit sum of every byte from the command to the end of the data),
//! then two `$00` bytes during which the printer sends `$81` (alive) and its
//! status. Every other reply byte is `$00`. RLE (gb-printer.txt): a control
//! byte with bit 7 set repeats the next byte `(n & $7F) + 2` times, else
//! `n + 1` literal bytes follow. Status timing is taken from sniffed
//! real-printer captures (mofosyne/GameboyPrinterSniffer); the full source
//! list and what is approximate is in `docs/ui-state/printer.md`.

use std::path::{Path, PathBuf};

use slopgb_core::{CLOCK_HZ, CYCLES_PER_FRAME, GameBoy};

const CMD_INIT: u8 = 0x01;
const CMD_PRINT: u8 = 0x02;
const CMD_DATA: u8 = 0x04;
/// "Forcibly stops printing" (Game Boy Programming Manual, quoted in
/// mofosyne's `gameboy_printer_protocol.h`).
const CMD_BREAK: u8 = 0x08;
const CMD_STATUS: u8 = 0x0F;

/// The alive byte sent during the first trailing `$00` (device id 1, bit 7 set).
const ALIVE: u8 = 0x81;
const STATUS_CHECKSUM: u8 = 0x01;
const STATUS_BUSY: u8 = 0x02;
const STATUS_FULL: u8 = 0x04;
const STATUS_UNPROCESSED: u8 = 0x08;

/// Paper width in dots: 20 tiles.
const WIDTH: usize = 160;
/// One row of 20 tiles at 16 bytes each (8 dot lines).
const TILE_ROW_BYTES: usize = 320;
/// The printer's 8 KiB image RAM (Pan Docs: 160×200 dots between prints).
const IMAGE_CAP: usize = 8 * 1024;
/// Blank dot lines per margin unit. One feed is 2.64 mm (Programming Manual,
/// via mofosyne); a 144-line print is about 23 mm tall (Wikipedia), so a feed
/// is ~16.5 lines.
const FEED_LINES: usize = 16;
/// Pan Docs: a packet times out after 100 ms (`GameBoy::cycles` counts
/// [`CLOCK_HZ`] in either speed mode).
const PACKET_TIMEOUT_CYCLES: u64 = CLOCK_HZ as u64 / 10;
/// Pokémon Crystal sends a STATUS poll every 6 frames while printing
/// (measured running it here; frame-paced game code, so hardware-exact).
const POLL_CYCLES: u64 = 6 * CYCLES_PER_FRAME as u64;
/// Print time per dot line and per feed, from the busy spans of the two
/// sniffed real-printer Crystal prints: 128 lines + 1 feed read busy for 98
/// polls, 64 lines + 3 feeds for 77, so a line is 217/320 polls (~68 ms) and
/// a feed 3584/320 (~1.1 s, the time of ~16.5 lines: one feed's 2.64 mm).
/// The Camera capture (144 lines + 4 feeds, 140 polls) agrees within 2 %.
const LINE_CYCLES: u64 = POLL_CYCLES * 217 / 320;
const FEED_CYCLES: u64 = POLL_CYCLES * 3_584 / 320;

/// Where the parser is inside a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pos {
    Magic1,
    Magic2,
    Command,
    Compression,
    LengthLow,
    LengthHigh,
    Data,
    SumLow,
    SumHigh,
    Alive,
    Status,
}

pub struct Printer {
    out_dir: PathBuf,
    // --- packet parser ---
    pos: Pos,
    cmd: u8,
    compressed: bool,
    len: u16,
    data: Vec<u8>,
    sum: u16,
    received_sum: u16,
    /// The machine cycle of the previous byte (timeout + reset detection).
    last_byte: u64,
    // --- printer state ---
    /// Tile data received since INIT (decompressed), at most [`IMAGE_CAP`].
    image: Vec<u8>,
    /// A DATA band arrived and has not been processed yet (status bit 3).
    unprocessed: bool,
    /// The empty DATA packet that ends an image arrived (status bit 2 once
    /// the data is processed); PRINT is ignored without it.
    ended: bool,
    checksum_error: bool,
    /// The machine cycle printing ends (status bit 1 before it).
    busy_until: u64,
    // --- output ---
    /// The open printout: every line since the last after-margin, XRGB.
    strip: Vec<u32>,
    /// Whether the open printout has any printed (not just fed) lines.
    strip_inked: bool,
    /// The file the open printout is written to, once it has one.
    strip_path: Option<PathBuf>,
    /// The last thing worth telling the user (title-bar status).
    last_event: Option<String>,
}

impl Printer {
    /// A powered-on printer with an empty buffer, printing into `out_dir`
    /// (created on the first print).
    #[must_use]
    pub fn new(out_dir: PathBuf) -> Self {
        Self {
            out_dir,
            pos: Pos::Magic1,
            cmd: 0,
            compressed: false,
            len: 0,
            data: Vec::new(),
            sum: 0,
            received_sum: 0,
            last_byte: 0,
            image: Vec::new(),
            unprocessed: false,
            ended: false,
            checksum_error: false,
            busy_until: 0,
            strip: Vec::new(),
            strip_inked: false,
            strip_path: None,
            last_event: None,
        }
    }

    /// Answer every byte the master shifted out since the last pump. The
    /// core stalls a connected master at the end of each transfer until its
    /// peer byte arrives, so the reply lands in SB on that same transfer.
    pub fn pump(&mut self, gb: &mut GameBoy) {
        // A reset or ROM load builds a fresh machine with the port unplugged.
        if !gb.link_connected() {
            gb.link_connect(true);
        }
        while let Some(byte) = gb.link_take_send() {
            let reply = self.exchange(byte, gb.cycles());
            gb.link_push_recv(reply);
        }
    }

    /// The title-bar label: `printer`, plus the last printout or error.
    #[must_use]
    pub fn status_label(&self) -> String {
        match &self.last_event {
            Some(e) => format!("printer: {e}"),
            None => "printer".to_owned(),
        }
    }

    /// Receive one byte at machine cycle `now`; return the byte the printer
    /// shifted out during that transfer.
    pub fn exchange(&mut self, byte: u8, now: u64) -> u8 {
        if now < self.last_byte {
            // The machine was replaced or rewound: drop the job in flight.
            self.pos = Pos::Magic1;
            self.busy_until = 0;
        } else if now - self.last_byte > PACKET_TIMEOUT_CYCLES {
            self.pos = Pos::Magic1;
        }
        self.last_byte = now;
        let mut reply = 0;
        self.pos = match self.pos {
            Pos::Magic1 => Self::pos_if(byte == 0x88, Pos::Magic2, Pos::Magic1),
            Pos::Magic2 if byte == 0x33 => {
                self.data.clear();
                self.sum = 0;
                Pos::Command
            }
            Pos::Magic2 => Self::pos_if(byte == 0x88, Pos::Magic2, Pos::Magic1),
            Pos::Command => {
                self.cmd = self.add(byte);
                Pos::Compression
            }
            Pos::Compression => {
                self.compressed = self.add(byte) & 1 != 0;
                Pos::LengthLow
            }
            Pos::LengthLow => {
                self.len = u16::from(self.add(byte));
                Pos::LengthHigh
            }
            Pos::LengthHigh => {
                self.len |= u16::from(self.add(byte)) << 8;
                Self::pos_if(self.len == 0, Pos::SumLow, Pos::Data)
            }
            Pos::Data => {
                let b = self.add(byte);
                self.data.push(b);
                Self::pos_if(
                    self.data.len() == usize::from(self.len),
                    Pos::SumLow,
                    Pos::Data,
                )
            }
            Pos::SumLow => {
                self.received_sum = u16::from(byte);
                Pos::SumHigh
            }
            Pos::SumHigh => {
                self.received_sum |= u16::from(byte) << 8;
                self.checksum_error = self.received_sum != self.sum;
                if !self.checksum_error {
                    self.on_checksum();
                }
                Pos::Alive
            }
            Pos::Alive => {
                reply = ALIVE;
                Pos::Status
            }
            Pos::Status => {
                reply = self.status(now);
                if !self.checksum_error {
                    self.on_status_sent(now);
                }
                Pos::Magic1
            }
        };
        reply
    }

    fn pos_if(cond: bool, yes: Pos, no: Pos) -> Pos {
        if cond { yes } else { no }
    }

    /// Fold `byte` into the running checksum and pass it through.
    fn add(&mut self, byte: u8) -> u8 {
        self.sum = self.sum.wrapping_add(u16::from(byte));
        byte
    }

    /// The status byte as of `now`. A band waiting to be processed hides the
    /// image-full bit: the Camera capture shows `$08`, not `$0C`, on the
    /// PRINT that follows its last band.
    fn status(&self, now: u64) -> u8 {
        let mut s = 0;
        if self.checksum_error {
            s |= STATUS_CHECKSUM;
        }
        if now < self.busy_until {
            s |= STATUS_BUSY;
        }
        if self.unprocessed {
            s |= STATUS_UNPROCESSED;
        } else if self.ended {
            s |= STATUS_FULL;
        }
        s
    }

    /// Effects that land before the status byte goes out. The sniffed
    /// captures show INIT already answering `$00` (even after a `$04`), and
    /// a STATUS poll never seeing the unprocessed bit.
    fn on_checksum(&mut self) {
        match self.cmd {
            CMD_INIT => {
                self.image.clear();
                self.unprocessed = false;
                self.ended = false;
                self.busy_until = 0;
            }
            CMD_STATUS => self.unprocessed = false,
            _ => {}
        }
    }

    /// Effects that land after the status byte: the captures show DATA and
    /// PRINT reporting the state from before them.
    fn on_status_sent(&mut self, now: u64) {
        match self.cmd {
            CMD_DATA if self.data.is_empty() => self.ended = true,
            CMD_DATA => {
                let band = if self.compressed {
                    decompress(&self.data)
                } else {
                    std::mem::take(&mut self.data)
                };
                let room = IMAGE_CAP - self.image.len();
                self.image.extend_from_slice(&band[..band.len().min(room)]);
                self.unprocessed = true;
            }
            CMD_PRINT if self.data.len() >= 4 && self.ended => {
                let args = [self.data[0], self.data[1], self.data[2], self.data[3]];
                self.print(args, now);
            }
            CMD_BREAK => {
                self.image.clear();
                self.unprocessed = false;
                self.ended = false;
                self.busy_until = now;
            }
            _ => {}
        }
    }

    /// Run the PRINT command: feed, print the buffer, feed, and save. Its
    /// four bytes are sheets (0 = feed only), margins (high nibble before,
    /// low nibble after, in feeds), palette and exposure (Pan Docs).
    fn print(&mut self, [sheets, margins, palette, exposure]: [u8; 4], now: u64) {
        let (before, after) = (usize::from(margins >> 4), usize::from(margins & 0x0F));
        // ponytail: one copy whatever the sheet count; every sniffed game sends 1.
        let inked = if sheets == 0 {
            Vec::new()
        } else {
            render(&self.image, palette, exposure)
        };
        let lines = inked.len() / WIDTH;
        self.image.clear();
        self.busy_until = now + busy_cycles(lines, before + after);
        self.feed(before);
        self.strip.extend_from_slice(&inked);
        self.strip_inked |= lines > 0;
        self.feed(after);
        if self.strip_inked {
            self.save_strip();
        }
        // An after-margin pushes the paper out: the next print starts a new
        // sheet. Without one the next print continues this strip.
        if after > 0 {
            self.strip.clear();
            self.strip_inked = false;
            self.strip_path = None;
        }
    }

    fn feed(&mut self, feeds: usize) {
        let white = shade_table(0)[0];
        self.strip
            .resize(self.strip.len() + feeds * FEED_LINES * WIDTH, white);
    }

    /// Write the open strip to its PNG (picking a fresh timestamped name on
    /// its first write) and report it.
    fn save_strip(&mut self) {
        let path = match &self.strip_path {
            Some(p) => p.clone(),
            None => new_print_path(&self.out_dir),
        };
        let png = crate::mcp::png::encode(&self.strip, WIDTH, self.strip.len() / WIDTH);
        let written =
            std::fs::create_dir_all(&self.out_dir).and_then(|()| std::fs::write(&path, png));
        match written {
            Ok(()) => {
                println!("slopgb: printed {}", path.display());
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.last_event = Some(format!("saved {name}"));
                self.strip_path = Some(path);
            }
            Err(e) => {
                eprintln!("slopgb: printer could not write {}: {e}", path.display());
                self.last_event = Some("save failed".to_owned());
            }
        }
    }
}

/// `print-<unix-millis>.png` in `dir`, with a `-N` suffix if that name is
/// taken (two prints in the same millisecond).
fn new_print_path(dir: &Path) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut path = dir.join(format!("print-{stamp}.png"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("print-{stamp}-{n}.png"));
        n += 1;
    }
    path
}

/// How long printing `lines` dot lines plus `feeds` margin feeds keeps the
/// printer busy, in machine cycles.
fn busy_cycles(lines: usize, feeds: usize) -> u64 {
    lines as u64 * LINE_CYCLES + feeds as u64 * FEED_CYCLES
}

/// Expand an RLE-compressed DATA payload. A run or literal cut short by the
/// end of the input stops there.
fn decompress(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&ctl) = src.get(i) {
        i += 1;
        if ctl & 0x80 != 0 {
            if let Some(&b) = src.get(i) {
                out.resize(out.len() + usize::from(ctl & 0x7F) + 2, b);
            }
            i += 1;
        } else {
            let end = (i + usize::from(ctl) + 1).min(src.len());
            out.extend_from_slice(&src[i..end]);
            i = end;
        }
    }
    out
}

/// Render whole tile rows of `image` (2bpp tiles, 20 per row, rows top to
/// bottom) to XRGB dot lines. `palette` maps each 2-bit value like BGP
/// (bits 1-0 for value 0); `$00` selects the default `$E4`.
fn render(image: &[u8], palette: u8, exposure: u8) -> Vec<u32> {
    let palette = if palette == 0 { 0xE4 } else { palette };
    let shades = shade_table(exposure);
    let rows = image.len() / TILE_ROW_BYTES;
    let mut px = Vec::with_capacity(rows * 8 * WIDTH);
    for row in image.chunks_exact(TILE_ROW_BYTES) {
        for y in 0..8 {
            for tile in row.chunks_exact(16) {
                let (lo, hi) = (tile[y * 2], tile[y * 2 + 1]);
                for bit in (0..8).rev() {
                    let value = ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1);
                    px.push(shades[usize::from((palette >> (value * 2)) & 3)]);
                }
            }
        }
    }
    px
}

/// The four printed shades (white, light, dark, black) as XRGB for an
/// exposure byte. Pan Docs: `$00` prints 25% lighter and `$7F` 25% darker
/// than the default `$40`; values `$80` and up select the default
/// (Programming Manual, via mofosyne). Modeled as ink coverage scaled
/// linearly by 0.75..1.25: an approximation of a thermal burn time.
fn shade_table(exposure: u8) -> [u32; 4] {
    let e = if exposure >= 0x80 { 0x40 } else { exposure };
    let gain = 0.75 + 0.5 * f64::from(e) / 127.0;
    std::array::from_fn(|shade| {
        let ink = (shade as f64 / 3.0 * gain).min(1.0);
        let grey = (255.0 * (1.0 - ink)).round() as u32;
        grey * 0x01_0101
    })
}

#[cfg(test)]
#[path = "printer_tests.rs"]
mod tests;
