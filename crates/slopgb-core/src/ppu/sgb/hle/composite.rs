// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The 256×224 SNES screen: the game's border once its tiles (CHR_TRN) and
//! map (PCT_TRN) have both landed, over the picture at (48, 40), over the
//! backdrop (Pan Docs "SGB Command $13", "SGB Command $14").

use super::*;

/// Map entries across and down the SNES screen.
const MAP_W: usize = BORDER_W / 8;
const MAP_H: usize = BORDER_H / 8;

/// Where PCT_TRN's palettes start (palette 4, Pan Docs "SGB Command $14").
const MAP_PALETTES: usize = 0x800;

impl SgbHle {
    /// Whether the game's border is complete.
    fn has_border(&self) -> bool {
        self.tiles_landed && self.map_landed
    }

    /// The 4-bit colour of pixel (`x`, `y`) of border tile `tile`: planes
    /// 0-1 interleaved by row in bytes 0-15, planes 2-3 in bytes 16-31.
    fn tile_pixel(&self, tile: usize, x: usize, y: usize) -> usize {
        let t = &self.border_tiles[tile * 32..][..32];
        let bit = 7 - x;
        [t[2 * y], t[2 * y + 1], t[16 + 2 * y], t[17 + 2 * y]]
            .iter()
            .enumerate()
            .fold(0, |c, (plane, &b)| c | usize::from(b >> bit & 1) << plane)
    }

    /// Draw the border layer over `fb`. A map entry (Pan Docs "SGB Command
    /// $14") holds the tile in bits 0-9, the palette in 10-12, the X flip in
    /// 14 and the Y flip in 15. The four uploaded palettes are 4-7; a number
    /// 0-3 takes the same four (bits 10-11). Only tiles $00-$FF exist, so a
    /// tile past them draws nothing, and colour 0 is transparent; any other
    /// colour covers the picture ("Non-transparent border data will cover
    /// the Game Boy window"), so the priority bit changes nothing.
    fn draw_border(&self, fb: &mut [u32; BORDER_PIXELS]) {
        for my in 0..MAP_H {
            for mx in 0..MAP_W {
                let entry = usize::from(le16(&self.border_map[..], (my * MAP_W + mx) * 2));
                let tile = entry & 0x3FF;
                if tile >= BORDER_TILE_BYTES / 32 {
                    continue;
                }
                let palette = MAP_PALETTES + (entry >> 10 & 3) * 32;
                for y in 0..8 {
                    let ty = if entry & 0x8000 != 0 { 7 - y } else { y };
                    for x in 0..8 {
                        let tx = if entry & 0x4000 != 0 { 7 - x } else { x };
                        let c = self.tile_pixel(tile, tx, ty);
                        if c != 0 {
                            let color = le16(&self.border_map[..], palette + 2 * c);
                            fb[(my * 8 + y) * BORDER_W + mx * 8 + x] = xrgb(color);
                        }
                    }
                }
            }
        }
    }
}

impl SgbView {
    /// Recompose `border_fb` from the presented frame `front`: the game's
    /// border once it has uploaded one, else the built-in default
    /// ([`Self::default_composite`] with `Some(front)`). Called by
    /// `Ppu::sgb_composite_border` at each frame boundary and after a state
    /// load.
    ///
    /// Under the border, the backdrop (the shared colour 0, Pan Docs "Color
    /// 0 Restriction") with the picture over it.
    pub(in crate::ppu) fn compose_border(&mut self, front: &[u32; SCREEN_PIXELS]) {
        if !self.hle.has_border() {
            self.default_composite(Some(front));
            return;
        }
        self.border_fb.fill(self.hle.palettes[0][0]);
        for (y, line) in front.chunks_exact(SCREEN_W).enumerate() {
            let at = (INSET_Y + y) * BORDER_W + INSET_X;
            self.border_fb[at..at + SCREEN_W].copy_from_slice(line);
        }
        self.hle.draw_border(&mut self.border_fb);
    }

    /// The game-uploaded border data, or `None` if none has landed. Called
    /// by `Ppu::sgb_border_snapshot` ("GBC + initial SGB border" mode).
    pub(in crate::ppu) fn border_snapshot(&self) -> Option<BorderSnapshot> {
        let h = &self.hle;
        h.has_border()
            .then(|| (h.border_tiles.clone(), h.border_map.clone()))
    }

    /// Install a previously snapshotted border as the game's border. Called
    /// by `Ppu::sgb_restore_border`.
    pub(in crate::ppu) fn restore_border(&mut self, tiles: Box<[u8; 8192]>, raw: Box<[u8; 2176]>) {
        let h = &mut self.hle;
        (h.border_tiles, h.border_map) = (tiles, raw);
        (h.tiles_landed, h.map_landed) = (true, true);
    }

    /// Install a border taken from a user-supplied BIOS: two 4096-byte tile
    /// banks (the second may be empty) and a 2176-byte map-and-palette
    /// payload, in the formats of [`BorderSnapshot`]. Returns whether it was
    /// accepted (a mis-sized payload is not); an accepted one replaces the
    /// shown border, so it starts a cross-fade as a border transfer does.
    /// Called by `Ppu::sgb_install_border`.
    pub(in crate::ppu) fn install_border(&mut self, chr0: &[u8], chr1: &[u8], pct: &[u8]) -> bool {
        if chr0.len() != TRN_BYTES
            || !(chr1.is_empty() || chr1.len() == TRN_BYTES)
            || pct.len() != BORDER_MAP_BYTES
        {
            return false;
        }
        let h = &mut self.hle;
        h.border_tiles[..TRN_BYTES].copy_from_slice(chr0);
        h.border_tiles[TRN_BYTES..].fill(0);
        h.border_tiles[TRN_BYTES..][..chr1.len()].copy_from_slice(chr1);
        h.border_map.copy_from_slice(pct);
        (h.tiles_landed, h.map_landed) = (true, true);
        self.fade_pending = true;
        true
    }
}
