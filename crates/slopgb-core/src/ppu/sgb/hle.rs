// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The SGB command handling, `*_TRN` capture routing and border composite:
//! the part of the SNES program (the SGB "BIOS") that turns completed
//! command packets into the colours, attribute map, mask and border the SNES
//! shows (Pan Docs "SGB Functions"; docs/rederivation/sgb-hle.md,
//! Specification). The packets themselves are assembled on the joypad side
//! (`joypad.rs`, the ICD2's receiver).
//!
//! Commands by area: palettes (`palettes.rs`), the attribute map
//! (`attributes.rs`), the screen capture (`capture.rs`), the border
//! (`composite.rs`); the dispatch, mask, per-pixel colour and save state are
//! here.

use super::*;

mod attributes;
mod capture;
mod composite;
mod palettes;

/// The picture's 8×8 cells, 20 across and 18 down (Pan Docs "SGB Command
/// $04" coordinates).
const CELLS_W: usize = SCREEN_W / 8;
const CELLS_H: usize = SCREEN_H / 8;
const CELLS: usize = CELLS_W * CELLS_H;

/// Bytes in one `*_TRN` transfer (Pan Docs "VRAM Transfers": 4 KiB).
const TRN_BYTES: usize = 4096;

/// Attribute files: 45 of 90 bytes, 5 per cell row (Pan Docs "SGB Command
/// $15": `000-FD1`).
const ATTR_FILES: usize = 45;
const ATTR_FILE_BYTES: usize = 90;

/// Border tiles: 256 of 32 bytes, two CHR_TRN halves (Pan Docs "SGB Command
/// $13").
const BORDER_TILE_BYTES: usize = 256 * 32;

/// The PCT_TRN bytes kept: the 32×28 map, its 29th row and the unused rest
/// to `$7FF`, then palettes 4-7 (Pan Docs "SGB Command $14": `000-85F`, and
/// palette 7's slot to `$87F`).
const BORDER_MAP_BYTES: usize = 0x880;

/// Entries kept in each SNES-side queue (SOUND, DATA_SND) with no reader:
/// oracle only (100 commands leave the newest 64); nothing on hardware
/// queues them, the SNES program consumes each command as it arrives.
const SNES_QUEUE: usize = 64;

/// Character rows kept with no reader: the ICD2's four row buffers, which
/// it reuses in turn (fullsnes "SGB Port 6000h/6001h", a 2-bit buffer row).
const CHAR_ROW_BUFFERS: usize = 4;

/// The screen palettes at power-on: a grey ramp, the four shades as the
/// DMG palette shows them. Oracle only; on hardware the SNES program picks a
/// built-in palette, which only a BIOS table (`apply_title_palette`) adds.
const POWER_ON_PALETTE: [u32; 4] = [0xFF_FFFF, 0xAA_AAAA, 0x55_5555, 0x00_0000];

/// MASK_EN values (Pan Docs "SGB Command $17").
const MASK_FREEZE: u8 = 1;
const MASK_BLACK: u8 = 2;
const MASK_COLOR_0: u8 = 3;

/// An RGB555 colour (Pan Docs "SGB Color Palettes": bit 15 ignored) as
/// XRGB8888, each 5-bit channel widened as `c << 3 | c >> 2`.
fn xrgb(c: u16) -> u32 {
    let widen = |shift: u16| {
        let v = u32::from(c >> shift & 0x1F);
        v << 3 | v >> 2
    };
    widen(0) << 16 | widen(5) << 8 | widen(10)
}

/// The little-endian `u16` at `at`, 0 past the end.
fn le16(bytes: &[u8], at: usize) -> u16 {
    let b = |i: usize| bytes.get(i).copied().unwrap_or(0);
    u16::from_le_bytes([b(at), b(at + 1)])
}

/// A zeroed boxed byte array.
fn zeroed<const N: usize>() -> Box<[u8; N]> {
    vec![0; N]
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!())
}

/// Where a pending `*_TRN` capture goes. The discriminant is its tag in the
/// save-state stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transfer {
    /// PAL_TRN ($0B): the 512 system palettes.
    Palettes = 0,
    /// ATTR_TRN ($15): the 45 attribute files.
    AttrFiles = 1,
    /// CHR_TRN ($13) with byte 1 bit 0 clear: border tiles $00-$7F.
    TilesLow = 2,
    /// CHR_TRN with bit 0 set: tiles $80-$FF.
    TilesHigh = 3,
    /// PCT_TRN ($14): the border map and palettes.
    Map = 4,
    /// OBJ_TRN ($18): the SNES-side object data.
    Objects = 5,
    /// SOU_TRN ($09): the SNES sound program.
    Sound = 6,
    /// DATA_TRN ($10): data for SNES RAM.
    Data = 7,
}

impl Transfer {
    const ALL: [Transfer; 8] = [
        Transfer::Palettes,
        Transfer::AttrFiles,
        Transfer::TilesLow,
        Transfer::TilesHigh,
        Transfer::Map,
        Transfer::Objects,
        Transfer::Sound,
        Transfer::Data,
    ];
}

/// The state the SGB commands drive: what the SNES program keeps for the
/// Game Boy picture and the border.
#[derive(Clone)]
pub(super) struct SgbHle {
    /// The four screen palettes (SNES palettes 0-3, Pan Docs "SGB Color
    /// Palettes"), four colours each as XRGB8888. Colour 0 is shared: every
    /// command that sets one sets all four.
    palettes: [[u32; 4]; 4],
    /// The palette (0-3) of each 8×8 cell, row by row.
    attr_map: [u8; CELLS],
    /// MASK_EN's value, 0-3.
    mask: u8,
    /// The 2-bit shade of every pixel as last rendered: what a capture and
    /// the character-row stream read (the LCD signal the ICD2 samples).
    shades: Box<[u8; SCREEN_PIXELS]>,
    /// The capture a `*_TRN` command is waiting on.
    transfer: Option<Transfer>,
    /// PAL_TRN's 512 palettes of four RGB555 colours, as transferred.
    system_palettes: Box<[u8; TRN_BYTES]>,
    /// ATTR_TRN's 45 attribute files, as transferred.
    attr_files: Box<[u8; ATTR_FILES * ATTR_FILE_BYTES]>,
    /// CHR_TRN's border tiles, SNES 4bpp.
    border_tiles: Box<[u8; BORDER_TILE_BYTES]>,
    /// PCT_TRN's map and palettes.
    border_map: Box<[u8; BORDER_MAP_BYTES]>,
    /// A CHR_TRN / PCT_TRN capture has landed.
    tiles_landed: bool,
    map_landed: bool,
}

impl Default for SgbHle {
    fn default() -> Self {
        Self {
            palettes: [POWER_ON_PALETTE; 4],
            attr_map: [0; CELLS],
            mask: 0,
            shades: zeroed(),
            transfer: None,
            system_palettes: zeroed(),
            attr_files: zeroed(),
            border_tiles: zeroed(),
            border_map: zeroed(),
            tiles_landed: false,
            map_landed: false,
        }
    }
}

impl SgbView {
    /// One completed command other than MLT_REQ, `cmd[0]` its header byte
    /// and `cmd` every byte of all its packets. Called by `Ppu::sgb_command`
    /// from the P1 write that completed it; a command that latches a `*_TRN`
    /// capture opens the window by setting `trn_countdown` to
    /// [`TRN_CAPTURE_DELAY`].
    pub(in crate::ppu) fn sgb_command(&mut self, cmd: &[u8]) {
        let Some(&header) = cmd.first() else {
            return;
        };
        let arg = |i: usize| cmd.get(i).copied().unwrap_or(0);
        let h = &mut self.hle;
        match header >> 3 {
            0x00 => h.set_palette_pair(cmd, 0, 1),
            0x01 => h.set_palette_pair(cmd, 2, 3),
            0x02 => h.set_palette_pair(cmd, 0, 3),
            0x03 => h.set_palette_pair(cmd, 1, 2),
            0x04 => h.attr_blk(cmd),
            0x05 => h.attr_lin(cmd),
            0x06 => h.attr_div(cmd),
            0x07 => h.attr_chr(cmd),
            0x08 => {
                push_capped(
                    &mut self.sound_events,
                    SgbSound {
                        effect_a: arg(1),
                        effect_b: arg(2),
                        attenuation: arg(3),
                        effect_bank: arg(4),
                    },
                );
            }
            0x09 => self.open_transfer(Transfer::Sound),
            0x0A => h.pal_set(cmd),
            0x0B => self.open_transfer(Transfer::Palettes),
            0x0C => self.atrc_en = arg(1) & 1 != 0,
            0x0D => self.test_en = arg(1) & 1 != 0,
            0x0E => self.icon_en = arg(1) & 1 != 0,
            // Pan Docs "SGB Command $0F": one packet, bytes 1-15.
            0x0F => push_capped(&mut self.data_snd, (1..16).map(arg).collect()),
            0x10 => self.open_transfer(Transfer::Data),
            // Pan Docs "SGB Command $12": bytes 1-3 the SNES program counter.
            0x12 => {
                self.jump =
                    Some(u32::from(arg(1)) | u32::from(arg(2)) << 8 | u32::from(arg(3)) << 16);
            }
            0x13 if arg(1) & 1 == 0 => self.open_transfer(Transfer::TilesLow),
            0x13 => self.open_transfer(Transfer::TilesHigh),
            0x14 => self.open_transfer(Transfer::Map),
            0x15 => self.open_transfer(Transfer::AttrFiles),
            0x16 => h.attr_set(arg(1)),
            0x17 => h.mask = arg(1) & 3, // AND 3: oracle only (C36)
            0x18 => self.open_transfer(Transfer::Objects),
            0x19 => self.pal_pri = arg(1) & 1 != 0,
            // $11 MLT_REQ is the joypad port's; $1A-$1F do nothing (Pan
            // Docs "Undocumented SGB commands").
            _ => {}
        }
    }

    /// A `*_TRN` command: a capture still pending from an earlier one runs
    /// first (each command gets its own transfer, X03, X04), then this one
    /// waits a window. Only a `*_TRN` command does this: a PAL_SET sent
    /// straight after a PAL_TRN reads the system palettes from before it
    /// (oracle probe).
    fn open_transfer(&mut self, to: Transfer) {
        self.run_pending_transfer();
        self.hle.transfer = Some(to);
        self.trn_countdown = TRN_CAPTURE_DELAY;
    }

    /// Whether the presented frame is held: the caller (`Ppu::start_line`
    /// at line 144) skips swapping the rendered frame in.
    pub(in crate::ppu) fn holds_frame(&self) -> bool {
        self.hle.mask == MASK_FREEZE
    }

    /// The XRGB8888 fill the caller paints over the presented frame at line
    /// 144, or `None` for no fill.
    pub(in crate::ppu) fn mask_fill(&self) -> Option<u32> {
        match self.hle.mask {
            MASK_BLACK => Some(0),
            MASK_COLOR_0 => Some(self.hle.palettes[0][0]),
            _ => None,
        }
    }

    /// The 2-bit shade of the pixel just rendered at framebuffer index `idx`
    /// (`ly*160 + lx`). Called per pixel from the DMG render path on SGB.
    pub(in crate::ppu) fn record_shade(&mut self, idx: usize, shade: u8) {
        if let Some(s) = self.hle.shades.get_mut(idx) {
            *s = shade & 3;
        }
    }

    /// The XRGB8888 colour of a 2-bit DMG `shade` at screen position
    /// (`lx`, `ly`). Called per pixel from `Ppu::dmg_shade` unless "disable
    /// SGB colors" is set.
    pub(in crate::ppu) fn shade_color(&self, lx: u8, ly: u8, shade: usize) -> u32 {
        let cell = usize::from(ly / 8) * CELLS_W + usize::from(lx / 8);
        let palette = self.hle.attr_map.get(cell).copied().unwrap_or(0);
        self.hle.palettes[usize::from(palette & 3)][shade & 3]
    }

    /// The view's portion of the PPU save-state stream: it follows the
    /// `bool` that says an SGB view exists and ends the PPU's portion, after
    /// the DMG palette. It carries the command-driven state and the
    /// SNES-side queues and seams; the border surface and the fade are not
    /// saved (a loaded state has a settled border, `fade == 0`, and
    /// `Ppu::sgb_composite_border` rebuilds the surface).
    pub(in crate::ppu) fn write_view_state(&self, w: &mut crate::state::Writer) {
        let h = &self.hle;
        for c in h.palettes.as_flattened() {
            w.u32(*c);
        }
        w.bytes(&h.attr_map);
        w.u8(h.mask);
        w.bytes(&h.shades[..]);
        w.write_opt(&h.transfer, |w, &t| w.u8(t as u8));
        w.u32(self.trn_countdown);
        w.bytes(&h.system_palettes[..]);
        w.bytes(&h.attr_files[..]);
        w.bytes(&h.border_tiles[..]);
        w.bytes(&h.border_map[..]);
        w.bool(h.tiles_landed);
        w.bool(h.map_landed);
        for seam in [&self.obj_data, &self.sou_trn, &self.data_trn] {
            w.write_opt(seam, |w, data| w.bytes(&data[..]));
        }
        w.u32(self.data_snd.len() as u32);
        for packet in &self.data_snd {
            w.u32(packet.len() as u32);
            w.bytes(packet);
        }
        w.u32(self.sound_events.len() as u32);
        for s in &self.sound_events {
            w.bytes(&[s.effect_a, s.effect_b, s.attenuation, s.effect_bank]);
        }
        for flag in [self.atrc_en, self.test_en, self.icon_en, self.pal_pri] {
            w.bool(flag);
        }
        w.write_opt(&self.jump, |w, &j| w.u32(j));
    }

    /// Reads what [`Self::write_view_state`] writes, for every stream
    /// version that loads (the view exists from version 4; the capture
    /// window from version 9).
    pub(in crate::ppu) fn read_view_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        use crate::state::StateError::Truncated;
        let h = &mut self.hle;
        for c in h.palettes.as_flattened_mut() {
            *c = r.u32()?;
        }
        r.bytes_into(&mut h.attr_map)?;
        h.mask = r.u8()?;
        r.bytes_into(&mut h.shades[..])?;
        h.transfer = r.read_opt(|r| {
            Transfer::ALL
                .get(usize::from(r.u8()?))
                .copied()
                .ok_or(Truncated)
        })?;
        if r.version() >= 9 {
            self.trn_countdown = r.u32()?;
        }
        r.bytes_into(&mut h.system_palettes[..])?;
        r.bytes_into(&mut h.attr_files[..])?;
        r.bytes_into(&mut h.border_tiles[..])?;
        r.bytes_into(&mut h.border_map[..])?;
        h.tiles_landed = r.bool()?;
        h.map_landed = r.bool()?;
        for seam in [&mut self.obj_data, &mut self.sou_trn, &mut self.data_trn] {
            *seam = r.read_opt(|r| {
                let mut data = zeroed::<TRN_BYTES>();
                r.bytes_into(&mut data[..])?;
                Ok(data)
            })?;
        }
        self.data_snd.clear();
        for _ in 0..queue_len(r)? {
            let n = r.u32()? as usize;
            self.data_snd.push(r.bytes_vec(n)?);
        }
        self.sound_events.clear();
        for _ in 0..queue_len(r)? {
            let mut e = [0; 4];
            r.bytes_into(&mut e)?;
            self.sound_events.push(SgbSound {
                effect_a: e[0],
                effect_b: e[1],
                attenuation: e[2],
                effect_bank: e[3],
            });
        }
        for flag in [
            &mut self.atrc_en,
            &mut self.test_en,
            &mut self.icon_en,
            &mut self.pal_pri,
        ] {
            *flag = r.bool()?;
        }
        self.jump = r.read_opt(|r| r.u32())?;
        Ok(())
    }
}

/// A queue length from the stream; more than a queue keeps is corrupt.
fn queue_len(r: &mut crate::state::Reader<'_>) -> Result<usize, crate::state::StateError> {
    let n = r.u32()? as usize;
    if n > SNES_QUEUE {
        return Err(crate::state::StateError::Truncated);
    }
    Ok(n)
}

/// Queue `item`, dropping the oldest past [`SNES_QUEUE`].
fn push_capped<T>(queue: &mut Vec<T>, item: T) {
    if queue.len() == SNES_QUEUE {
        queue.remove(0);
    }
    queue.push(item);
}

#[cfg(test)]
#[path = "hle_tests.rs"]
mod tests;
