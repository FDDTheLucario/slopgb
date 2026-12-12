// SPDX-License-Identifier: MIT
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

/// Palette sets ($0791, three bytes each): the OBJ0, OBJ1 and BG palette as
/// byte offsets into `COLOURS`. The shuffle (`$04E9`) reads 30 sets: the
/// 30th is the first three bytes of `COLOURS`, which follows.
const SETS: [u8; 87] = [
    0x80, 0xB0, 0x40, 0x88, 0x20, 0x68, 0xDE, 0x00, 0x70, 0xDE, 0x20, 0x78, //
    0x20, 0x20, 0x38, 0x20, 0xB0, 0x90, 0x20, 0xB0, 0xA0, 0xE0, 0xB0, 0xC0, //
    0x98, 0xB6, 0x48, 0x80, 0xE0, 0x50, 0x1E, 0x1E, 0x58, 0x20, 0xB8, 0xE0, //
    0x88, 0xB0, 0x10, 0x20, 0x00, 0x10, 0x20, 0xE0, 0x18, 0xE0, 0x18, 0x00, //
    0x18, 0xE0, 0x20, 0xA8, 0xE0, 0x20, 0x18, 0xE0, 0x00, 0x20, 0x18, 0xD8, //
    0xC8, 0x18, 0xE0, 0x00, 0xE0, 0x40, 0x28, 0x28, 0x28, 0x18, 0xE0, 0x60, //
    0x20, 0x18, 0xE0, 0x00, 0x00, 0x08, 0xE0, 0x18, 0x30, 0xD0, 0xD0, 0xD0, //
    0x20, 0xE0, 0xE8,
];

/// The sets the shuffle reads.
const SHUFFLED_SETS: usize = 30;

/// The colour table ($07E8): RGB555 colours, little-endian, four to a
/// palette, addressed by byte offset, so some offsets straddle two palettes
/// and the highest run on into the manual codes at $08E4 (`MANUAL`).
const COLOURS: [u8; 252] = [
    0xFF, 0x7F, 0xBF, 0x32, 0xD0, 0x00, 0x00, 0x00, 0x9F, 0x63, 0x79, 0x42, //
    0xB0, 0x15, 0xCB, 0x04, 0xFF, 0x7F, 0x31, 0x6E, 0x4A, 0x45, 0x00, 0x00, //
    0xFF, 0x7F, 0xEF, 0x1B, 0x00, 0x02, 0x00, 0x00, 0xFF, 0x7F, 0x1F, 0x42, //
    0xF2, 0x1C, 0x00, 0x00, 0xFF, 0x7F, 0x94, 0x52, 0x4A, 0x29, 0x00, 0x00, //
    0xFF, 0x7F, 0xFF, 0x03, 0x2F, 0x01, 0x00, 0x00, 0xFF, 0x7F, 0xEF, 0x03, //
    0xD6, 0x01, 0x00, 0x00, 0xFF, 0x7F, 0xB5, 0x42, 0xC8, 0x3D, 0x00, 0x00, //
    0x74, 0x7E, 0xFF, 0x03, 0x80, 0x01, 0x00, 0x00, 0xFF, 0x67, 0xAC, 0x77, //
    0x13, 0x1A, 0x6B, 0x2D, 0xD6, 0x7E, 0xFF, 0x4B, 0x75, 0x21, 0x00, 0x00, //
    0xFF, 0x53, 0x5F, 0x4A, 0x52, 0x7E, 0x00, 0x00, 0xFF, 0x4F, 0xD2, 0x7E, //
    0x4C, 0x3A, 0xE0, 0x1C, 0xED, 0x03, 0xFF, 0x7F, 0x5F, 0x25, 0x00, 0x00, //
    0x6A, 0x03, 0x1F, 0x02, 0xFF, 0x03, 0xFF, 0x7F, 0xFF, 0x7F, 0xDF, 0x01, //
    0x12, 0x01, 0x00, 0x00, 0x1F, 0x23, 0x5F, 0x03, 0xF2, 0x00, 0x09, 0x00, //
    0xFF, 0x7F, 0xEA, 0x03, 0x1F, 0x01, 0x00, 0x00, 0x9F, 0x29, 0x1A, 0x00, //
    0x0C, 0x00, 0x00, 0x00, 0xFF, 0x7F, 0x7F, 0x02, 0x1F, 0x00, 0x00, 0x00, //
    0xFF, 0x7F, 0xE0, 0x03, 0x06, 0x02, 0x20, 0x01, 0xFF, 0x7F, 0xEB, 0x7E, //
    0x1F, 0x00, 0x00, 0x7C, 0xFF, 0x7F, 0xFF, 0x3F, 0x00, 0x7E, 0x1F, 0x00, //
    0xFF, 0x7F, 0xFF, 0x03, 0x1F, 0x00, 0x00, 0x00, 0xFF, 0x03, 0x1F, 0x00, //
    0x0C, 0x00, 0x00, 0x00, 0xFF, 0x7F, 0x3F, 0x03, 0x93, 0x01, 0x00, 0x00, //
    0x00, 0x00, 0x00, 0x42, 0x7F, 0x03, 0xFF, 0x7F, 0xFF, 0x7F, 0x8C, 0x7E, //
    0x00, 0x7C, 0x00, 0x00, 0xFF, 0x7F, 0xEF, 0x1B, 0x80, 0x61, 0x00, 0x00, //
    0xFF, 0x7F, 0x00, 0x7C, 0xE0, 0x03, 0x1F, 0x7C, 0x1F, 0x00, 0xFF, 0x03, //
];

/// Byte `i` of the colour table and what follows it.
fn colour_byte(i: usize) -> u8 {
    COLOURS
        .get(i)
        .copied()
        .unwrap_or_else(|| MANUAL[i - COLOURS.len()].0)
}

/// The palette at byte offset `offset` of the colour table.
fn palette_at(offset: u8) -> [u16; 4] {
    let i = usize::from(offset);
    std::array::from_fn(|c| {
        u16::from_le_bytes([colour_byte(i + 2 * c), colour_byte(i + 2 * c + 1)])
    })
}

/// Set `set`'s offsets as `$04E9` lays them out for palette byte `palette`:
/// OBJ0, OBJ1, BG. OBJ0 takes the BG palette unless bit 5 is set, OBJ1 takes
/// it unless bit 6 (OBJ0's palette) or bit 7 (its own) is.
fn shuffled(set: usize, palette: u8) -> [u8; 3] {
    let byte = |k: usize| {
        let i = 3 * set + k;
        SETS.get(i)
            .copied()
            .unwrap_or_else(|| colour_byte(i - SETS.len()))
    };
    let (x0, x1, bg) = (byte(0), byte(1), byte(2));
    let bit = |n: u8| palette & (1 << n) != 0;
    let obj0 = if bit(5) { x0 } else { bg };
    let obj1 = if bit(7) {
        x1
    } else if bit(6) {
        x0
    } else {
        bg
    };
    [obj0, obj1, bg]
}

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
    /// The automatic choice's palette byte, which a held combination
    /// replaces.
    auto: u8,
    /// The `MANUAL` entry a held combination picked.
    pub manual: Option<usize>,
    /// The joypad code held through the logo.
    keys: u8,
    /// The title checksum, for a Nintendo licensee only: the boot ROM keeps
    /// it at $D000 and hands a DMG cart off with it in B.
    pub checksum: Option<u8>,
    /// T-cycles the choice takes beyond the mooneye header's, before the
    /// LCD is switched on: they move DIV and not the LCD.
    pub select_cycles: u16,
}

impl Choice {
    /// The boot ROM's choice for `cart`, with `keys` held through the logo
    /// (the joypad code of `MANUAL`, 0 for none; a CGB-flagged cart never
    /// reads the joypad, so pass 0 for one).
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
        let manual = MANUAL.iter().position(|&(code, _)| code == keys);
        // The mooneye header ($33, a new code not starting "0") exits the
        // licensee check after 12 M-cycles and takes ID 0, whose shuffle
        // costs nothing extra.
        let m_cycles = m_cycles + shuffle_cycles(IDS[id]) - 14;
        Self {
            palette: manual.map_or(IDS[id], |i| MANUAL[i].1),
            auto: IDS[id],
            manual,
            keys,
            checksum,
            select_cycles: 4 * m_cycles as u16,
        }
    }

    /// The BG, OBJ0 and OBJ1 palettes `palette` installs: the chosen set as
    /// `$04E9` shuffles it, which `$05E6` loads.
    pub(super) fn palettes(&self) -> [[u16; 4]; 3] {
        let [obj0, obj1, bg] = shuffled(usize::from(self.palette & 0x1F), self.palette);
        [bg, obj0, obj1].map(palette_at)
    }

    /// WRAM bank 2 as the boot ROM leaves it, cleared at `$0088` and then
    /// written: the title checksum ($D000), the joypad code (`$021D`,
    /// $D003), a held combination's `MANUAL` index ($D005), the palette's
    /// set and bits 5-7 (`$04D9`, $D008 / $D00B; a held combination moves
    /// the automatic ones to $D007 / $D00A, `$05B4`), the fade buffer ended
    /// on white ($D840), the shuffled sets' offsets (`$04E9`, $D900: 30 sets,
    /// then six bytes still clear) and the 96 palettes those 96 offsets
    /// address (`$0564`, $DA00).
    pub(super) fn bank2(&self) -> Vec<u8> {
        let mut bank = vec![0; 0x1000];
        bank[0x000] = self.checksum.unwrap_or(0);
        bank[0x003] = self.keys;
        bank[0x008] = self.palette & 0x1F;
        bank[0x00B] = self.palette >> 5;
        if let Some(i) = self.manual {
            bank[0x005] = i as u8;
            bank[0x007] = self.auto & 0x1F;
            bank[0x00A] = self.auto >> 5;
        }
        for colour in bank[0x840..0x880].chunks_mut(2) {
            colour.copy_from_slice(&0x7FFF_u16.to_le_bytes());
        }
        let offsets: Vec<u8> = (0..SHUFFLED_SETS)
            .flat_map(|set| shuffled(set, self.palette))
            .chain([0; 6])
            .collect();
        bank[0x900..0x960].copy_from_slice(&offsets);
        for (palette, &offset) in bank[0xA00..0xD00].chunks_mut(8).zip(&offsets) {
            let i = usize::from(offset);
            for (j, b) in palette.iter_mut().enumerate() {
                *b = colour_byte(i + j);
            }
        }
        bank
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
    ///
    /// The three dumped colour boot ROMs, run from power-on over every
    /// palette path, hand off at the DIV and LCD position this gives
    /// (`cgb_boot_rom_hands_off_like_the_direct_install` in
    /// `tests/bootrom.rs`; the logo map one M-cycle off fails it).
    pub(super) fn tail_cycles(&self) -> i32 {
        let set = i32::from(self.palette & 0x1F);
        let logo = match self.checksum {
            Some(0x58) => 350,
            Some(0x43) => 360,
            _ => 0,
        };
        let held = match (self.keys, self.manual) {
            (0, _) => 0,
            (_, Some(_)) => 1,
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
