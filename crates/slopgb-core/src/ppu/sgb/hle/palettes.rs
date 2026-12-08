// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The palette commands (Pan Docs "SGB Palette Commands") and the BIOS
//! title-palette seam.

use super::*;

impl SgbHle {
    /// Colour 0 of every screen palette: the SNES backdrop, which every
    /// palette's colour 0 shows (Pan Docs "Color 0 Restriction").
    fn set_color_0(&mut self, c: u32) {
        for p in &mut self.palettes {
            p[0] = c;
        }
    }

    /// PAL01, PAL23, PAL03, PAL12: bytes 1-2 colour 0 (all four palettes,
    /// the last written winning, C23), bytes 3-8 colours 1-3 of palette `a`,
    /// bytes 9-14 colours 1-3 of palette `b`.
    pub(super) fn set_palette_pair(&mut self, cmd: &[u8], a: usize, b: usize) {
        self.set_color_0(xrgb(le16(cmd, 1)));
        for k in 1..4 {
            self.palettes[a][k] = xrgb(le16(cmd, 1 + 2 * k));
            self.palettes[b][k] = xrgb(le16(cmd, 7 + 2 * k));
        }
    }

    /// System palette `id`'s colour `k` (Pan Docs "SGB Command $0B": palette
    /// n colour k at byte 8n + 2k).
    fn system_color(&self, id: usize, k: usize) -> u32 {
        xrgb(le16(&self.system_palettes[..], 8 * id + 2 * k))
    }

    /// PAL_SET: palette p's colours 1-3 from the system palette whose ID is
    /// bytes 1 + 2p, 2 + 2p (AND $1FF, oracle only, C26), colour 0 of all
    /// four from palette 0's ID (oracle only, C27; Pan Docs is silent).
    /// Byte 9: bit 7 applies attribute file bits 0-5, bit 6 cancels the mask
    /// (Pan Docs "SGB Command $0A").
    pub(super) fn pal_set(&mut self, cmd: &[u8]) {
        let ids = [0, 1, 2, 3].map(|p| usize::from(le16(cmd, 1 + 2 * p) & 0x1FF));
        self.set_color_0(self.system_color(ids[0], 0));
        for (p, &id) in ids.iter().enumerate() {
            for k in 1..4 {
                self.palettes[p][k] = self.system_color(id, k);
            }
        }
        let flags = cmd.get(9).copied().unwrap_or(0);
        if flags & 0x80 != 0 {
            self.apply_attr_file(flags & 0x3F);
        }
        if flags & 0x40 != 0 {
            self.mask = 0;
        }
    }
}

impl SgbView {
    /// Install a BIOS-supplied title-to-palette table entry for the cart
    /// `title` (the header bytes `0x134..0x143`). Called by
    /// `Ppu::sgb_apply_bios_palette`; an empty table changes nothing.
    ///
    /// The entry is the one at the title's byte sum modulo the table's
    /// length; its four colours become every screen palette.
    pub(in crate::ppu) fn apply_title_palette(&mut self, title: &[u8], table: &[[u16; 4]]) {
        if table.is_empty() {
            return;
        }
        let sum: usize = title.iter().map(|&b| usize::from(b)).sum();
        let colors = table[sum % table.len()].map(xrgb);
        self.hle.palettes = [colors; 4];
    }
}
