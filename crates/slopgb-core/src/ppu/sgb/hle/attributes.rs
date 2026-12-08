// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The attribute commands (Pan Docs "SGB Color Attribute Commands"): which
//! of the four palettes each 8×8 cell takes. A data set runs only if all of
//! its bytes were received, so a count larger than the packets hold never
//! reads past the command (oracle only, C09-C11, C14, C22).

use super::*;

impl SgbHle {
    fn set_cell(&mut self, x: usize, y: usize, palette: u8) {
        self.attr_map[y * CELLS_W + x] = palette & 3;
    }

    /// ATTR_BLK: byte 1 the set count, six-byte sets from byte 2: control
    /// (AND 7, C02), palettes (inside bits 0-1, line 2-3, outside 4-5), then
    /// X1, Y1, X2, Y2 (AND $1F, C05). The box is X1-X2 × Y1-Y2, empty when
    /// inverted (C04); its edge cells are the surrounding line. Control bit
    /// 0 colours the inside, bit 1 the line, bit 2 the outside; changing
    /// only the inside or only the outside colours the line with it (Pan
    /// Docs' exception: controls 1 and 4; control 5 leaves the line, C01).
    pub(super) fn attr_blk(&mut self, cmd: &[u8]) {
        let sets = usize::from(cmd.get(1).copied().unwrap_or(0));
        for set in cmd.get(2..).unwrap_or_default().chunks_exact(6).take(sets) {
            let ctrl = set[0] & 7;
            let (inside, line, outside) = (set[1] & 3, set[1] >> 2 & 3, set[1] >> 4 & 3);
            let [x1, y1, x2, y2] = [set[2], set[3], set[4], set[5]].map(|v| usize::from(v & 0x1F));
            let line = match ctrl {
                1 => Some(inside),
                4 => Some(outside),
                _ => (ctrl & 2 != 0).then_some(line),
            };
            let inside = (ctrl & 1 != 0).then_some(inside);
            let outside = (ctrl & 4 != 0).then_some(outside);
            for y in 0..CELLS_H {
                for x in 0..CELLS_W {
                    let in_box = (x1..=x2).contains(&x) && (y1..=y2).contains(&y);
                    let on_line = in_box && (x == x1 || x == x2 || y == y1 || y == y2);
                    let palette = if on_line {
                        line
                    } else if in_box {
                        inside
                    } else {
                        outside
                    };
                    if let Some(p) = palette {
                        self.set_cell(x, y, p);
                    }
                }
            }
        }
    }

    /// ATTR_LIN: byte 1 the set count, one byte a set from byte 2: bits 0-4
    /// the line, 5-6 the palette, bit 7 a row (else a column). Later sets
    /// win (C12); a row past 17 or a column past 19 does nothing (C13).
    pub(super) fn attr_lin(&mut self, cmd: &[u8]) {
        let sets = usize::from(cmd.get(1).copied().unwrap_or(0));
        for &set in cmd.get(2..).unwrap_or_default().iter().take(sets) {
            let (line, palette) = (usize::from(set & 0x1F), set >> 5 & 3);
            if set & 0x80 != 0 && line < CELLS_H {
                (0..CELLS_W).for_each(|x| self.set_cell(x, line, palette));
            } else if set & 0x80 == 0 && line < CELLS_W {
                (0..CELLS_H).for_each(|y| self.set_cell(line, y, palette));
            }
        }
    }

    /// ATTR_DIV: byte 1 bits 0-1 the palette after the division, 2-3
    /// before it, 4-5 on it, bit 6 a division of rows (else columns); byte 2
    /// the coordinate (AND $1F, C17).
    pub(super) fn attr_div(&mut self, cmd: &[u8]) {
        let b = cmd.get(1).copied().unwrap_or(0);
        let at = usize::from(cmd.get(2).copied().unwrap_or(0) & 0x1F);
        let rows = b & 0x40 != 0;
        for y in 0..CELLS_H {
            for x in 0..CELLS_W {
                let palette = match (if rows { y } else { x }).cmp(&at) {
                    std::cmp::Ordering::Less => b >> 2,
                    std::cmp::Ordering::Equal => b >> 4,
                    std::cmp::Ordering::Greater => b,
                };
                self.set_cell(x, y, palette);
            }
        }
    }

    /// ATTR_CHR: start at (byte 1, byte 2), bytes 3-4 the cell count, byte
    /// 5 bit 0 the direction (0 along rows, 1 down columns; AND 1 oracle
    /// only, C21), cells from byte 6, four a byte, bits 7-6 first. Each
    /// steps to the next row or column at the grid's edge; writing stops at
    /// the count, the end of the received bytes, or the first position off
    /// the grid, the start included (oracle only, C19, C20: Pan Docs says
    /// it wraps and is silent about the end).
    pub(super) fn attr_chr(&mut self, cmd: &[u8]) {
        let arg = |i: usize| usize::from(cmd.get(i).copied().unwrap_or(0));
        let (mut x, mut y) = (arg(1), arg(2));
        let count = arg(3) | arg(4) << 8;
        let down = arg(5) & 1 != 0;
        let cells = cmd
            .get(6..)
            .unwrap_or_default()
            .iter()
            .flat_map(|&b| [6, 4, 2, 0].map(|s| b >> s));
        for palette in cells.take(count) {
            if x >= CELLS_W || y >= CELLS_H {
                break;
            }
            self.set_cell(x, y, palette);
            if down {
                y += 1;
                if y == CELLS_H {
                    (x, y) = (x + 1, 0);
                }
            } else {
                x += 1;
                if x == CELLS_W {
                    (x, y) = (0, y + 1);
                }
            }
        }
    }

    /// ATTR_SET: attribute file `n` AND $3F, if one of the 45 (C31; bit 7
    /// ignored, C32); bit 6 cancels the mask, also for a file past 44 (C37).
    pub(super) fn attr_set(&mut self, n: u8) {
        self.apply_attr_file(n & 0x3F);
        if n & 0x40 != 0 {
            self.mask = 0;
        }
    }

    /// Attribute file `n` becomes the map: row r is bytes 90n + 5r ..
    /// 90n + 5r + 4, the first cell in bits 7-6 (Pan Docs "SGB Command
    /// $15"). Files past 44 do nothing.
    pub(super) fn apply_attr_file(&mut self, n: u8) {
        let n = usize::from(n);
        if n >= ATTR_FILES {
            return;
        }
        let file = &self.attr_files[n * ATTR_FILE_BYTES..][..ATTR_FILE_BYTES];
        for (cell, palette) in self.attr_map.iter_mut().enumerate() {
            *palette = file[cell / 4] >> (6 - 2 * (cell % 4)) & 3;
        }
    }
}
