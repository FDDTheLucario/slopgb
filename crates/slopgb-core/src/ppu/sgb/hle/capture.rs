// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The picture as the ICD2 hands it to the SNES: character rows of 20 tiles
//! in Game Boy 2bpp format, built from the shades on the LCD signal (fullsnes
//! "SGB Port 7800h"). A `*_TRN` transfer is the first 4096 bytes of them
//! (Pan Docs "VRAM Transfers": with tiles $00-$FF shown in order and BGP
//! $E4 they equal VRAM $8000-$8FFF); the shades are taken after BGP / OBP,
//! so BGP $1B complements the data (X01).

use super::*;

/// Bytes in one character row: 20 tiles of 16.
const CHAR_ROW_BYTES: usize = CELLS_W * 16;

impl SgbHle {
    /// Fill `out` with character row `row`'s tiles, as many as it holds:
    /// pixel row r of a tile is byte 2r (shade bit 0) and 2r + 1 (bit 1),
    /// the leftmost pixel in bit 7.
    fn char_row(&self, row: usize, out: &mut [u8]) {
        for (tile, bytes) in out.chunks_exact_mut(16).enumerate() {
            for (r, pair) in bytes.chunks_exact_mut(2).enumerate() {
                let at = (row * 8 + r) * SCREEN_W + tile * 8;
                let (lo, hi) = self.shades[at..at + 8].iter().fold((0, 0), |(lo, hi), &s| {
                    (lo << 1 | s & 1, hi << 1 | s >> 1 & 1)
                });
                pair.copy_from_slice(&[lo, hi]);
            }
        }
    }

    /// One `*_TRN` transfer: rows 0-11 whole and the first 16 tiles of row
    /// 12.
    pub(super) fn capture(&self) -> Box<[u8; TRN_BYTES]> {
        let mut data = zeroed::<TRN_BYTES>();
        for (row, out) in data.chunks_mut(CHAR_ROW_BYTES).enumerate() {
            self.char_row(row, out);
        }
        data
    }
}

impl SgbView {
    /// The `*_TRN` capture window opened by a command has expired
    /// (`trn_countdown` reached 0), or a later command superseded an
    /// unexpired one: capture the screen from the recorded shades and route
    /// it to its destination. Called by `tick_trn`; nothing is pending ->
    /// no-op. Every CHR_TRN or PCT_TRN capture sets `fade_pending`, so the
    /// next frame boundary starts a cross-fade: alone, repeated, or before
    /// the other half has landed, when the built-in border still shows
    /// (probes F01-F18; oracle only, Pan Docs "SGB Command $14" has the SNES
    /// program fading the border's palette while it processes packets). A
    /// DATA_TRN capture bumps `data_trn_seq`.
    pub(in crate::ppu) fn run_pending_transfer(&mut self) {
        let Some(to) = self.hle.transfer.take() else {
            return;
        };
        self.trn_countdown = 0;
        let data = self.hle.capture();
        let h = &mut self.hle;
        match to {
            Transfer::Palettes => h.system_palettes = data,
            Transfer::AttrFiles => h
                .attr_files
                .copy_from_slice(&data[..ATTR_FILES * ATTR_FILE_BYTES]),
            Transfer::TilesLow | Transfer::TilesHigh => {
                let half = if to == Transfer::TilesHigh {
                    TRN_BYTES
                } else {
                    0
                };
                h.border_tiles[half..][..TRN_BYTES].copy_from_slice(&data[..]);
                h.tiles_landed = true;
                self.fade_pending = true;
            }
            Transfer::Map => {
                h.border_map.copy_from_slice(&data[..BORDER_MAP_BYTES]);
                h.map_landed = true;
                self.fade_pending = true;
            }
            Transfer::Objects => self.obj_data = Some(data),
            Transfer::Sound => self.sou_trn = Some(data),
            Transfer::Data => {
                self.data_trn = Some(data);
                self.data_trn_seq += 1;
            }
        }
    }

    /// A line-8k boundary on SGB completed character row `band` (0-17):
    /// append its 20 tiles to `char_rows`. Called by `Ppu::sgb_stream_char_row`.
    pub(in crate::ppu) fn stream_char_row(&mut self, band: u8) {
        let row = usize::from(band);
        if row >= CELLS_H {
            return;
        }
        let mut bytes = Box::new([0; CHAR_ROW_BYTES]);
        self.hle.char_row(row, &mut bytes[..]);
        if self.char_rows.len() == CHAR_ROW_BUFFERS {
            self.char_rows.pop_front();
        }
        self.char_rows.push_back((band, bytes));
    }
}
