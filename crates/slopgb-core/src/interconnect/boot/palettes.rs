// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The CGB / AGB boot ROM's choice of compatibility palettes for a DMG cart
//! (Pan Docs "Power Up Sequence", "Compatibility palettes"), and the time
//! that choice takes. Addresses are in the dumped `cgb_boot.bin`
//! (md5 dbfce9db9deaa2567f6a84fde55f9680); `cgbE`, `cgb0`, `cgb_agb` and
//! `cgb_agb0` carry the same tables at the same addresses.

use crate::cartridge::Cartridge;

/// Title checksums the boot ROM recognises ($06C7). The position of a
/// cart's checksum is its palette ID, except that entries 65-78 also need
/// the title's fourth letter.
const CHECKSUMS: [u8; 79] = [
    0x00, 0x88, 0x16, 0x36, 0xD1, 0xDB, 0xF2, 0x3C, 0x8C, 0x92, 0x3D, 0x5C, //
    0x58, 0xC9, 0x3E, 0x70, 0x1D, 0x59, 0x69, 0x19, 0x35, 0xA8, 0x14, 0xAA, //
    0x75, 0x95, 0x99, 0x34, 0x6F, 0x15, 0xFF, 0x97, 0x4B, 0x90, 0x17, 0x10, //
    0x39, 0xF7, 0xF6, 0xA2, 0x49, 0x4E, 0x43, 0x68, 0xE0, 0x8B, 0xF0, 0xCE, //
    0x0C, 0x29, 0xE8, 0xB7, 0x86, 0x9A, 0x52, 0x01, 0x9D, 0x71, 0x9C, 0xBD, //
    0x5D, 0x6D, 0x67, 0x3F, 0x6B, 0xB3, 0x46, 0x28, 0xA5, 0xC6, 0xD3, 0x27, //
    0x61, 0x18, 0x66, 0x6A, 0xBF, 0x0D, 0xF4,
];

/// The first checksum entry that needs the fourth letter.
const FIRST_AMBIGUOUS: usize = 65;

/// Fourth letters for checksum entries 65-78 ($0716), in rows of 14: the
/// letter for entry `e` in row `r` sits at `e - 65 + 14 * r` and turns the
/// palette ID into `e + 14 * r`. Rows are searched while that ID is below 94.
const LETTERS: &[u8; 29] = b"BEFAARBEKEK R-URAR INAILICE R";

/// Per palette ID ($0733): bits 0-4 pick one of `SETS`, bits 5-7 which of
/// its palettes the two OBJ palettes take (`palettes`).
const IDS: [u8; 94] = [
    0x7C, 0x08, 0x12, 0xA3, 0xA2, 0x07, 0x87, 0x4B, 0x20, 0x12, 0x65, 0xA8, //
    0x16, 0xA9, 0x86, 0xB1, 0x68, 0xA0, 0x87, 0x66, 0x12, 0xA1, 0x30, 0x3C, //
    0x12, 0x85, 0x12, 0x64, 0x1B, 0x07, 0x06, 0x6F, 0x6E, 0x6E, 0xAE, 0xAF, //
    0x6F, 0xB2, 0xAF, 0xB2, 0xA8, 0xAB, 0x6F, 0xAF, 0x86, 0xAE, 0xA2, 0xA2, //
    0x12, 0xAF, 0x13, 0x12, 0xA1, 0x6E, 0xAF, 0xAF, 0xAD, 0x06, 0x4C, 0x6E, //
    0xAF, 0xAF, 0x12, 0x7C, 0xAC, 0xA8, 0x6A, 0x6E, 0x13, 0xA0, 0x2D, 0xA8, //
    0x2B, 0xAC, 0x64, 0xAC, 0x6D, 0x87, 0xBC, 0x60, 0xB4, 0x13, 0x72, 0x7C, //
    0xB5, 0xAE, 0xAE, 0x7C, 0x7C, 0x65, 0xA2, 0x6C, 0x64, 0x85,
];

/// Palette sets ($0791, three bytes each): the OBJ0, OBJ1 and BG palette,
/// as indices into `PALETTES`. The ROM stores byte offsets into its colour
/// table at $07E8, some of which straddle two of its palettes.
const SETS: [[u8; 3]; 29] = [
    [0, 1, 2],
    [3, 4, 5],
    [6, 7, 8],
    [6, 4, 9],
    [4, 4, 10],
    [4, 1, 11],
    [4, 1, 12],
    [13, 1, 14],
    [15, 16, 17],
    [0, 13, 18],
    [19, 19, 20],
    [4, 21, 13],
    [3, 1, 22],
    [4, 7, 22],
    [4, 13, 23],
    [13, 23, 7],
    [23, 13, 4],
    [24, 13, 4],
    [23, 13, 7],
    [4, 23, 25],
    [26, 23, 13],
    [7, 13, 2],
    [27, 27, 27],
    [23, 13, 28],
    [4, 23, 13],
    [7, 7, 29],
    [13, 23, 30],
    [31, 31, 31],
    [4, 13, 32],
];

/// The four-colour palettes the sets use (RGB555).
const PALETTES: [[u16; 4]; 33] = [
    [0x7FFF, 0x01DF, 0x0112, 0x0000],
    [0x7FFF, 0x7EEB, 0x001F, 0x7C00],
    [0x7FFF, 0x42B5, 0x3DC8, 0x0000],
    [0x231F, 0x035F, 0x00F2, 0x0009],
    [0x7FFF, 0x421F, 0x1CF2, 0x0000],
    [0x4FFF, 0x7ED2, 0x3A4C, 0x1CE0],
    [0x7FFF, 0x7FFF, 0x7E8C, 0x7C00],
    [0x7FFF, 0x32BF, 0x00D0, 0x0000],
    [0x03ED, 0x7FFF, 0x255F, 0x0000],
    [0x036A, 0x021F, 0x03FF, 0x7FFF],
    [0x7FFF, 0x03EF, 0x01D6, 0x0000],
    [0x7FFF, 0x03EA, 0x011F, 0x0000],
    [0x7FFF, 0x027F, 0x001F, 0x0000],
    [0x7FFF, 0x7E8C, 0x7C00, 0x0000],
    [0x7FFF, 0x03FF, 0x001F, 0x0000],
    [0x299F, 0x001A, 0x000C, 0x0000],
    [0x7C00, 0x7FFF, 0x3FFF, 0x7E00],
    [0x7E74, 0x03FF, 0x0180, 0x0000],
    [0x67FF, 0x77AC, 0x1A13, 0x2D6B],
    [0x0000, 0x7FFF, 0x421F, 0x1CF2],
    [0x7ED6, 0x4BFF, 0x2175, 0x0000],
    [0x7FFF, 0x3FFF, 0x7E00, 0x001F],
    [0x7FFF, 0x6E31, 0x454A, 0x0000],
    [0x7FFF, 0x1BEF, 0x0200, 0x0000],
    [0x7FFF, 0x03E0, 0x0206, 0x0120],
    [0x0000, 0x4200, 0x037F, 0x7FFF],
    [0x03FF, 0x001F, 0x000C, 0x0000],
    [0x7FFF, 0x5294, 0x294A, 0x0000],
    [0x53FF, 0x4A5F, 0x7E52, 0x0000],
    [0x639F, 0x4279, 0x15B0, 0x04CB],
    [0x7FFF, 0x03FF, 0x012F, 0x0000],
    [0x7FFF, 0x033F, 0x0193, 0x0000],
    [0x7FFF, 0x1BEF, 0x6180, 0x0000],
];

/// The manual choices ($08E4 and $08F0): the joypad code a combination held
/// through the logo reads as (d-pad in the high nibble, Right $10 Left $20
/// Up $40 Down $80; A $01, B $02) and the palette byte, `IDS` format, it
/// installs instead of the automatic one.
const MANUAL: [(u8, u8); 12] = [
    (0x40, 0x12), // Up
    (0x41, 0xB0), // Up+A
    (0x42, 0x79), // Up+B
    (0x20, 0xB8), // Left
    (0x21, 0xAD), // Left+A
    (0x22, 0x16), // Left+B
    (0x80, 0x17), // Down
    (0x81, 0x07), // Down+A
    (0x82, 0xBA), // Down+B
    (0x10, 0x05), // Right
    (0x11, 0x7C), // Right+A
    (0x12, 0x13), // Right+B
];

/// What the boot ROM's palette choice leaves for one cart.
pub(super) struct Choice {
    /// The palette byte installed for a DMG cart (`IDS` format).
    pub palette: u8,
    /// The title checksum, for a Nintendo licensee only: the boot ROM keeps
    /// it at $D000 and hands a DMG cart off with it in B.
    pub checksum: Option<u8>,
    /// T-cycles the choice takes beyond the mooneye header's, before the
    /// LCD is switched on: they move DIV and not the LCD.
    pub select_cycles: u16,
}

impl Choice {
    /// The boot ROM's choice for `cart`, with `keys` held through the logo
    /// (the joypad code of `MANUAL`, 0 for none).
    pub(super) fn new(cart: &Cartridge, keys: u8) -> Self {
        let rom = |addr| cart.read_rom(addr);
        let (nintendo, licensee) = licensee(cart);
        let checksum = nintendo.then(|| (0x0134..0x0144).fold(0u8, |s, a| s.wrapping_add(rom(a))));
        let (id, m_cycles) = match checksum {
            // `$04CE`: ID 0.
            None => (0, licensee + 2),
            // `$0490-$04A2`: sum the title, store it, start the search.
            Some(sum) => {
                let (id, search) = search(sum, rom(0x0137));
                (id, licensee + 141 + search)
            }
        };
        let palette = MANUAL
            .iter()
            .find(|&&(code, _)| code == keys)
            .map_or(IDS[id], |&(_, byte)| byte);
        // The mooneye header ($33, a new code not starting "0") exits the
        // licensee check after 12 M-cycles and takes ID 0, whose shuffle
        // costs nothing extra.
        let m_cycles = m_cycles + shuffle_cycles(IDS[id]) - 14;
        Self {
            palette,
            checksum,
            select_cycles: 4 * m_cycles as u16,
        }
    }

    /// The BG, OBJ0 and OBJ1 palettes `palette` installs: `$04E9` copies
    /// each set's OBJ0/OBJ1/BG bytes, OBJ0 taking the BG palette unless bit
    /// 5 is set and OBJ1 taking it unless bit 6 (OBJ0's) or bit 7 (its own)
    /// is; `$05E6` loads the chosen set.
    pub(super) fn palettes(&self) -> [[u16; 4]; 3] {
        let [x0, x1, bg] = SETS[usize::from(self.palette & 0x1F)];
        let bit = |n: u8| self.palette & (1 << n) != 0;
        let obj0 = if bit(5) { x0 } else { bg };
        let obj1 = if bit(7) {
            x1
        } else if bit(6) {
            x0
        } else {
            bg
        };
        [bg, obj0, obj1].map(|p| PALETTES[usize::from(p)])
    }

    /// Whether the boot ROM also writes the logo's tile map: `$05F5`
    /// compares $D000 with $58 and $43 (`$007A`) and calls `$03DA` on a
    /// match.
    pub(super) fn logo_map(&self) -> bool {
        matches!(self.checksum, Some(0x43 | 0x58))
    }

    /// T-cycles the hand-off of a DMG cart moves by against the mooneye
    /// header's, after the last frame wait (so DIV and the LCD move
    /// together):
    /// - `$057B` adds the palette set's offset 8 M-cycles at a time, and
    ///   ID 0's set is 28;
    /// - the logo map: 350 M-cycles at $58, 360 at $43, compared second;
    /// - held keys, read once per frame of the logo (`$0589`), lengthen
    ///   that frame's work. The frame waits poll IF in a 6-M-cycle loop
    ///   (`$0217`) and a frame is a whole 2926 polls, so the work moves the
    ///   hand-off by its length modulo 6 M-cycles: 1 for one of the twelve
    ///   combinations (the search, `$04E9` and the 30-frame lock-in on
    ///   `$D002`), 3 for any other held keys (the failed search).
    pub(super) fn tail_cycles(&self, keys: u8) -> i32 {
        let set = i32::from(self.palette & 0x1F);
        let logo = match self.checksum {
            Some(0x58) => 350,
            Some(0x43) => 360,
            _ => 0,
        };
        let held = match keys {
            0 => 0,
            k if MANUAL.iter().any(|&(code, _)| code == k) => 1,
            _ => 3,
        };
        4 * (8 * (set - 28) + logo + held)
    }
}

/// The licensee check (`$0475`): whether the cart is Nintendo's (old
/// licensee `$01`, or `$33` with the new licensee "01"), and its M-cycles
/// from the first `JR` (`$047B`) to its exit. Gambatte `div/start_inc_{1,2}`
/// (licensee `$00`) against mooneye `misc/boot_div-cgbABCDE` (`$33` "ZZ"),
/// and on an AGS the TIMA sum of gbmicrotest `tests/004-tima_boot_phase.s`
/// against `misc/boot_div-A`, measure the 13 against the 12.
fn licensee(cart: &Cartridge) -> (bool, u32) {
    match (
        cart.read_rom(0x014B),
        cart.read_rom(0x0144),
        cart.read_rom(0x0145),
    ) {
        (0x33, b'0', b'1') => (true, 20),
        (0x33, b'0', _) => (false, 21),
        (0x33, ..) => (false, 12),
        (0x01, ..) => (true, 12),
        _ => (false, 13),
    }
}

/// The palette ID for checksum `sum` and fourth letter `letter`, and the
/// M-cycles from the checksum search (`$04A3`) to `$04D0`, where every path
/// meets: 12 per entry passed, 6 to leave on a match and 6 more to take the
/// entry as the ID, 952 for a checksum not listed. From entry 65 the letter
/// search (`$04B4`) costs 13 to set up, 23 per row passed and 11 to leave on
/// a match, or 22 and `$04CE`'s 2 when no row holds the letter (ID 0).
fn search(sum: u8, letter: u8) -> (usize, u32) {
    let Some(entry) = CHECKSUMS.iter().position(|&c| c == sum) else {
        return (0, 952);
    };
    let found = 12 * entry as u32 + 6;
    if entry < FIRST_AMBIGUOUS {
        return (entry, found + 6);
    }
    let rows = (entry..IDS.len()).step_by(14);
    let n = rows.len() as u32;
    for (r, id) in rows.enumerate() {
        if LETTERS[id - FIRST_AMBIGUOUS] == letter {
            return (id, found + 13 + 23 * r as u32 + 11);
        }
    }
    (0, found + 13 + 23 * (n - 1) + 22 + 2)
}

/// M-cycles `$04E9` spends on the shuffle of palette byte `byte` beyond
/// bits 5 and 6 set and bit 7 clear, over its 30 sets: 6 for each of bits 5
/// and 6 clear, 9 for bit 7 set.
fn shuffle_cycles(byte: u8) -> u32 {
    let bit = |n: u8| u32::from(byte >> n & 1);
    30 * (6 * (1 - bit(5)) + 6 * (1 - bit(6)) + 9 * bit(7))
}
