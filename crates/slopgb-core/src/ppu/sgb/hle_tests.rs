// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Unit tests for the SGB command state ([`SgbView::sgb_command`] and the
//! entry points beside it). Field layouts cite Pan Docs "SGB Command $xx";
//! rows such as C05 are the oracle probes of
//! docs/rederivation/sgb-hle/oracle-probes.tsv.

use super::*;

/// A command of `body` after the header byte, zero-padded to `packets`
/// whole packets.
fn cmd(header: u8, body: &[u8]) -> Vec<u8> {
    let packets = usize::from(header & 7).max(1);
    let mut c = vec![0u8; 16 * packets];
    c[0] = header;
    c[1..=body.len()].copy_from_slice(body);
    c
}

fn le(c: u16) -> [u8; 2] {
    c.to_le_bytes()
}

/// PAL01 / PAL23 / PAL03 / PAL12 (code `code`) with colour 0 `c0`, the
/// first palette's colours `a` and the second's `b`.
fn pal_cmd(code: u8, c0: u16, a: [u16; 3], b: [u16; 3]) -> Vec<u8> {
    let mut body = le(c0).to_vec();
    for c in a.iter().chain(&b) {
        body.extend_from_slice(&le(*c));
    }
    cmd(code << 3 | 1, &body)
}

fn map(s: &SgbView) -> &[u8; CELLS] {
    &s.hle.attr_map
}

fn cell(x: usize, y: usize) -> usize {
    y * CELLS_W + x
}

// ---- Palettes ----

/// PAL01: colour 0 for every palette, colours 1-3 of palettes 0 and 1;
/// RGB555 expands each 5-bit channel to 8 bits as `c << 3 | c >> 2`.
#[test]
fn pal01_sets_palettes_0_and_1_and_the_shared_colour_0() {
    let mut s = SgbView::new();
    s.sgb_command(&pal_cmd(
        0x00,
        0x001F,
        [0x03E0, 0x7C00, 0x0010],
        [0x0200, 0x4000, 0x8001],
    ));
    let p = &s.hle.palettes;
    assert_eq!(p[0], [0xFF_0000, 0x00_FF00, 0x00_00FF, 0x84_0000]);
    assert_eq!(p[1], [0xFF_0000, 0x00_8400, 0x00_0084, 0x08_0000]);
    assert_eq!(p[2][0], 0xFF_0000, "colour 0 is every palette's");
    assert_eq!(p[3][1..], POWER_ON_PALETTE[1..], "palette 3 untouched");
}

/// The four codes pair palettes (0,1), (2,3), (0,3), (1,2) (C24), and the
/// last colour 0 written wins (C23).
#[test]
fn pal_commands_pair_the_palettes() {
    for (code, a, b) in [(0u8, 0, 1), (1, 2, 3), (2, 0, 3), (3, 1, 2)] {
        let mut s = SgbView::new();
        s.sgb_command(&pal_cmd(code, 0x0020, [0x0001; 3], [0x0002; 3]));
        for p in 0..4 {
            let want = if p == a {
                0x08_0000
            } else if p == b {
                0x10_0000
            } else {
                POWER_ON_PALETTE[1]
            };
            assert_eq!(s.hle.palettes[p][1], want, "code {code} palette {p}");
            assert_eq!(s.hle.palettes[p][0], 0x00_0800, "code {code}");
        }
    }
}

/// A pixel takes its cell's palette: shade 0 colour 0, shades 1-3 the
/// palette's colours (Pan Docs "Translation of Grayshades into Colors").
#[test]
fn shade_color_reads_the_cells_palette() {
    let mut s = SgbView::new();
    s.sgb_command(&pal_cmd(1, 0x0000, [0x0001; 3], [0x001F, 0x03E0, 0x7C00]));
    s.hle.attr_map[cell(3, 2)] = 3;
    assert_eq!(s.shade_color(3 * 8 + 7, 2 * 8 + 5, 2), 0x00_FF00);
    assert_eq!(s.shade_color(3 * 8 + 7, 2 * 8 + 5, 0), 0x00_0000);
    assert_eq!(s.shade_color(4 * 8, 2 * 8, 2), POWER_ON_PALETTE[2]);
}

/// PAL_SET: palette p's colours 1-3 from system palette ID p (AND $1FF,
/// C26), colour 0 of all four from ID 0's colour 0 (C27); flags bit 7
/// applies an attribute file, bit 6 cancels the mask (Pan Docs).
#[test]
fn pal_set_copies_system_palettes_and_applies_its_flags() {
    let mut s = SgbView::new();
    for id in 0..512usize {
        for k in 0..4 {
            let c = (id as u16) << 2 | k as u16;
            s.hle.system_palettes[8 * id + 2 * k..][..2].copy_from_slice(&le(c & 0x7FFF));
        }
    }
    s.hle.attr_files[90 * 7] = 0b1110_0100; // ATF 7: cells 0-3 = 3, 2, 1, 0
    s.hle.mask = 2;
    let mut body = Vec::new();
    for id in [5u16, 300, 511, 77 | 0xFE00] {
        body.extend_from_slice(&le(id));
    }
    body.push(0x80 | 0x40 | 7);
    s.sgb_command(&cmd(0x0A << 3 | 1, &body));
    for (p, id) in [5u16, 300, 511, 77].into_iter().enumerate() {
        for k in 1..4 {
            assert_eq!(s.hle.palettes[p][k], xrgb(id << 2 | k as u16), "{p}/{k}");
        }
        assert_eq!(s.hle.palettes[p][0], xrgb(5 << 2), "colour 0 from ID 0");
    }
    assert_eq!(map(&s)[..4], [3, 2, 1, 0], "ATF 7 applied");
    assert_eq!(s.hle.mask, 0, "mask cancelled");
}

/// PAL_SET's ATF is ignored past file 44, and without bit 7 (C29).
#[test]
fn pal_set_applies_only_files_0_to_44() {
    for flags in [0xADu8, 0x07] {
        let mut s = SgbView::new();
        s.hle.attr_files.fill(0xFF);
        s.sgb_command(&cmd(0x0A << 3 | 1, &[0, 0, 0, 0, 0, 0, 0, 0, flags]));
        assert_eq!(map(&s), &[0; CELLS], "flags ${flags:02X}");
    }
}

// ---- Attribute map ----

/// ATTR_BLK with one set: ctrl, palettes (in, line, out) = (1, 2, 3), box
/// (2,1)-(6,4).
fn blk(ctrl: u8) -> SgbView {
    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x04 << 3 | 1, &[1, ctrl, 0b11_10_01, 2, 1, 6, 4]));
    s
}

/// ATTR_BLK: bit 0 the inside, bit 1 the border line, bit 2 the outside;
/// changing only the inside or only the outside changes the border with it
/// (Pan Docs), ctrl 5 leaves it (C01); ctrl AND 7 (C02).
#[test]
fn attr_blk_control_codes() {
    let (inside, border, outside) = (cell(3, 2), cell(2, 1), cell(0, 0));
    for (ctrl, want) in [
        (7u8, [1, 2, 3]),
        (1, [1, 1, 0]),
        (4, [0, 3, 3]),
        (5, [1, 0, 3]),
        (2, [0, 2, 0]),
        (0x09, [1, 1, 0]),
        (0xF4, [0, 3, 3]),
    ] {
        let s = blk(ctrl);
        let got = [map(&s)[inside], map(&s)[border], map(&s)[outside]];
        assert_eq!(got, want, "ctrl ${ctrl:02X}");
        assert_eq!(map(&s)[cell(6, 4)], want[1], "ctrl ${ctrl:02X} far corner");
    }
}

/// An inverted box is empty, so every cell is outside (C04); coordinates
/// are 5 bits (C05) and a 5-bit coordinate past the grid just misses (C06).
#[test]
fn attr_blk_coordinates() {
    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x04 << 3 | 1, &[1, 7, 0b11_10_01, 6, 1, 2, 4]));
    assert!(map(&s).iter().all(|&p| p == 3), "inverted: all outside");

    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x04 << 3 | 1, &[1, 1, 0b01, 36, 40, 40, 25]));
    assert_eq!(map(&s)[cell(4, 8)], 1, "36 -> 4, 40 -> 8");
    assert_eq!(map(&s)[cell(8, 17)], 1, "y2 25 covers the bottom row");
    assert_eq!(map(&s)[cell(9, 8)], 0);
}

/// A set runs only if all six of its bytes were received (C09): a
/// one-packet ATTR_BLK holds two sets and two bytes of a third.
#[test]
fn attr_blk_runs_only_received_sets() {
    let mut s = SgbView::new();
    let set = [4u8, 0b11_0000, 0, 0, 0, 0];
    let mut body = vec![3];
    for _ in 0..2 {
        body.extend_from_slice(&[1, 0b01, 0, 0, 0, 0]);
    }
    body.extend_from_slice(&set[..2]);
    s.sgb_command(&cmd(0x04 << 3 | 1, &body));
    assert_eq!(map(&s)[cell(0, 0)], 1);
    assert_eq!(map(&s)[cell(5, 5)], 0, "the third set did not run");
}

/// ATTR_LIN: bits 0-4 the line, 5-6 the palette, bit 7 a row; later sets
/// win (C12); a row past 17 or a column past 19 does nothing (C13).
#[test]
fn attr_lin_rows_and_columns() {
    let mut s = SgbView::new();
    let row = |y: u8, p: u8| 0x80 | p << 5 | y;
    let col = |x: u8, p: u8| p << 5 | x;
    s.sgb_command(&cmd(
        0x05 << 3 | 1,
        &[
            6,
            row(17, 1),
            col(19, 2),
            row(3, 3),
            col(5, 1),
            row(18, 3),
            col(20, 3),
        ],
    ));
    assert_eq!(map(&s)[cell(0, 17)], 1);
    assert_eq!(map(&s)[cell(19, 17)], 2, "the later column wins");
    assert_eq!(map(&s)[cell(5, 3)], 1);
    assert_eq!(map(&s)[cell(6, 3)], 3);
    assert_eq!(
        map(&s).iter().filter(|&&p| p != 0).count(),
        20 + 18 + 20 + 18 - 4
    );
}

/// ATTR_LIN reads only received bytes: a one-packet command holds 14 sets
/// whatever its count says (C14).
#[test]
fn attr_lin_runs_only_received_sets() {
    let mut s = SgbView::new();
    let mut body = vec![20];
    body.extend((0..14).map(|y| 0x80 | 0x20 | y));
    s.sgb_command(&cmd(0x05 << 3 | 1, &body));
    assert_eq!(map(&s)[cell(0, 13)], 1);
    assert_eq!(map(&s)[cell(0, 14)], 0);
}

/// ATTR_DIV: cells before, on and after the coordinate (AND $1F, C17) take
/// bits 2-3, 4-5 and 0-1; bit 6 divides rows (C16).
#[test]
fn attr_div_splits_the_screen() {
    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x06 << 3 | 1, &[0b0_10_01_11, 37]));
    assert_eq!(
        [
            map(&s)[cell(4, 9)],
            map(&s)[cell(5, 0)],
            map(&s)[cell(6, 17)]
        ],
        [1, 2, 3]
    );

    s.sgb_command(&cmd(0x06 << 3 | 1, &[0b1_01_10_00, 2]));
    assert_eq!(
        [
            map(&s)[cell(19, 1)],
            map(&s)[cell(0, 2)],
            map(&s)[cell(9, 3)]
        ],
        [2, 1, 0]
    );
}

/// ATTR_CHR: four cells a byte, bits 7-6 first; style 0 runs along rows,
/// style 1 down columns (style AND 1, C21), each wrapping to the next.
#[test]
fn attr_chr_writes_along_rows_or_columns() {
    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x07 << 3 | 1, &[18, 2, 4, 0, 0, 0b01_10_11_01]));
    assert_eq!(
        [
            map(&s)[cell(18, 2)],
            map(&s)[cell(19, 2)],
            map(&s)[cell(0, 3)],
            map(&s)[cell(1, 3)]
        ],
        [1, 2, 3, 1]
    );

    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x07 << 3 | 1, &[4, 16, 3, 0, 3, 0b11_10_01_00]));
    assert_eq!(
        [
            map(&s)[cell(4, 16)],
            map(&s)[cell(4, 17)],
            map(&s)[cell(5, 0)],
            map(&s)[cell(5, 1)]
        ],
        [3, 2, 1, 0]
    );
}

/// ATTR_CHR stops at the grid's end, at an off-grid start, after its count
/// and at the end of the received bytes (C19, C20, C22).
#[test]
fn attr_chr_stops() {
    let ones = [0x55u8; 10];
    let run = |x: u8, y: u8, n: u16, style: u8| {
        let mut s = SgbView::new();
        let mut body = vec![x, y, n as u8, (n >> 8) as u8, style];
        body.extend_from_slice(&ones);
        s.sgb_command(&cmd(0x07 << 3 | 1, &body));
        map(&s).iter().filter(|&&p| p != 0).count()
    };
    assert_eq!(run(15, 17, 12, 0), 5, "the last row ends the grid");
    assert_eq!(run(19, 14, 12, 1), 4, "the last column ends the grid");
    assert_eq!(run(25, 0, 12, 0), 0, "off-grid start");
    assert_eq!(run(0, 18, 12, 1), 0, "off-grid start");
    assert_eq!(run(0, 0, 7, 0), 7, "count");
    assert_eq!(run(0, 0, 360, 0), 40, "ten received bytes");
}

/// ATTR_SET: file n (AND $3F) row r = bytes 90n + 5r ..; files past 44 are
/// ignored (C31) but bit 6 still cancels the mask (C37); bit 7 is ignored
/// (C32).
#[test]
fn attr_set_applies_a_file() {
    let mut s = SgbView::new();
    s.hle.attr_files[90 * 5 + 5 * 17 + 4] = 0b00_00_10_11; // file 5, row 17, cells 18-19
    s.sgb_command(&cmd(0x16 << 3 | 1, &[0x85]));
    assert_eq!([map(&s)[cell(18, 17)], map(&s)[cell(19, 17)]], [2, 3]);

    s.hle.mask = 3;
    s.sgb_command(&cmd(0x16 << 3 | 1, &[0x6D]));
    assert_eq!(map(&s)[cell(19, 17)], 3, "file 45 ignored");
    assert_eq!(s.hle.mask, 0, "mask cancelled anyway");
}

// ---- Mask ----

/// MASK_EN (AND 3, C36): 1 holds the frame, 2 fills black, 3 fills the
/// shared colour 0 as it is at the fill (C35).
#[test]
fn mask_en_holds_or_fills() {
    let mut s = SgbView::new();
    for (v, hold, fill) in [
        (0u8, false, None),
        (5, true, None),
        (6, false, Some(0)),
        (4, false, None),
    ] {
        s.sgb_command(&cmd(0x17 << 3 | 1, &[v]));
        assert_eq!(
            (s.holds_frame(), s.mask_fill()),
            (hold, fill),
            "MASK_EN {v}"
        );
    }
    s.sgb_command(&cmd(0x17 << 3 | 1, &[3]));
    s.sgb_command(&pal_cmd(0, 0x001F, [0; 3], [0; 3]));
    assert_eq!(s.mask_fill(), Some(0xFF_0000));
}

// ---- Capture ----

/// Shades `f(x, y)` recorded over the whole picture.
fn screen(s: &mut SgbView, f: impl Fn(usize, usize) -> u8) {
    for y in 0..SCREEN_H {
        for x in 0..SCREEN_W {
            s.record_shade(y * SCREEN_W + x, f(x, y));
        }
    }
}

/// A capture reads the picture as 2bpp tiles: 20 to a character row, pixel
/// row r in bytes 2r (shade bit 0) and 2r + 1 (bit 1), leftmost pixel in
/// bit 7 (Pan Docs "VRAM Transfers"); 4096 bytes end 16 tiles into row 12.
#[test]
fn a_capture_reads_the_picture_as_tiles() {
    let mut s = SgbView::new();
    screen(&mut s, |x, y| ((x + y) % 4) as u8);
    let data = s.hle.capture();
    // Tile 0, pixel row 0: shades 0,1,2,3,0,1,2,3.
    assert_eq!(data[..2], [0b0101_0101, 0b0011_0011]);
    // Tile 21 (row 1, column 1), pixel row 1: x 8.., y 9 -> shades 1,2,3,0...
    assert_eq!(data[21 * 16 + 2..][..2], [0b1010_1010, 0b0110_0110]);
    // Tile 255 is row 12, column 15.
    let (x, y) = (15 * 8, 12 * 8 + 7);
    let lo = (0..8).fold(0u8, |b, k| b << 1 | ((x + k + y) % 4) as u8 & 1);
    assert_eq!(data[255 * 16 + 14], lo);
}

/// A `_TRN` command captures one window later; another `_TRN` command first
/// captures the one still pending (X03, X04); any other command does not
/// (a PAL_SET straight after a PAL_TRN reads the old system palettes).
#[test]
fn only_a_trn_command_runs_a_pending_capture() {
    let mut s = SgbView::new();
    screen(&mut s, |_, _| 3);
    s.sgb_command(&cmd(0x0B << 3 | 1, &[]));
    assert_eq!(s.trn_countdown, TRN_CAPTURE_DELAY);
    s.sgb_command(&cmd(0x0A << 3 | 1, &[]));
    assert_eq!(s.hle.palettes[0][0], 0, "PAL_SET read the zero palettes");
    assert_eq!(s.hle.system_palettes[0], 0, "no capture yet");
    s.sgb_command(&cmd(0x15 << 3 | 1, &[]));
    assert_eq!(s.hle.system_palettes[0], 0xFF, "PAL_TRN captured");
    assert_eq!(s.hle.attr_files[0], 0, "ATTR_TRN pending");
    s.tick_trn(TRN_CAPTURE_DELAY);
    assert_eq!(s.hle.attr_files[4049], 0xFF, "ATTR_TRN captured");
    assert_eq!(s.trn_countdown, 0);
}

/// Each `_TRN` lands where its command says: CHR_TRN byte 1 bit 0 picks the
/// tile half (bit 1 has no effect, Pan Docs), OBJ_TRN / SOU_TRN / DATA_TRN
/// fill the SNES-side seams, and DATA_TRN counts its captures.
#[test]
fn transfers_land_by_command() {
    let mut s = SgbView::new();
    screen(&mut s, |_, _| 1);
    for (code, arg) in [(0x13u8, 3u8), (0x18, 0), (0x09, 0), (0x10, 0), (0x10, 0)] {
        s.sgb_command(&cmd(code << 3 | 1, &[arg]));
        s.run_pending_transfer();
    }
    assert_eq!(s.hle.border_tiles[4095], 0, "low half untouched");
    assert_eq!(s.hle.border_tiles[4096], 0xFF);
    assert!(s.hle.tiles_landed && !s.hle.map_landed);
    assert!(s.obj_data.is_some() && s.sou_trn.is_some() && s.data_trn.is_some());
    assert_eq!(s.data_trn_seq, 2);
}

/// Each completed character row streams as 320 bytes of tiles; with no
/// reader the four newest are kept, as the ICD2's four row buffers
/// (fullsnes "SGB Port 6001h").
#[test]
fn character_rows_stream_with_four_kept() {
    let mut s = SgbView::new();
    screen(&mut s, |x, y| ((x / 8 + y / 8) % 4) as u8);
    for band in 0..18 {
        s.stream_char_row(band);
    }
    let (band, row) = s.take_char_row().expect("a row");
    assert_eq!(band, 14);
    assert_eq!(row[..2], [0x00, 0xFF], "band 14, tile 0: shade 2");
    assert_eq!(s.char_rows.len(), 3);
}

// ---- SNES-side queues ----

/// SOUND and DATA_SND queue at most 64 entries, dropping the oldest; a
/// DATA_SND entry is its bytes 1-15 (Pan Docs "SGB Command $0F").
#[test]
fn snes_side_queues_keep_64() {
    let mut s = SgbView::new();
    for i in 0..100u8 {
        s.sgb_command(&cmd(0x08 << 3 | 1, &[i, 1, 2, 3]));
        s.sgb_command(&cmd(0x0F << 3 | 1, &[i, 0xAA]));
    }
    assert_eq!(s.sound_events.len(), 64);
    assert_eq!(s.take_sound_event().map(|e| e.effect_a), Some(36));
    let first = s.take_data_snd().expect("an entry");
    assert_eq!((first.len(), first[0], first[1]), (15, 36, 0xAA));
}

/// The flag commands take byte 1 bit 0; JUMP latches bytes 1-3.
#[test]
fn flags_take_bit_0() {
    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x0C << 3 | 1, &[0xFE]));
    s.sgb_command(&cmd(0x0D << 3 | 1, &[3]));
    s.sgb_command(&cmd(0x12 << 3 | 1, &[0x12, 0x34, 0x56, 0x78]));
    assert!(!s.atrc_en && s.test_en);
    assert_eq!(s.jump, Some(0x56_3412));
}

// ---- Border ----

/// Install a border whose map is all tile 1 on palette 5 except `entries`.
fn bordered(entries: &[(usize, usize, u16)]) -> SgbView {
    let mut s = SgbView::new();
    let mut tiles = vec![0u8; 8192];
    // Tile 1: pixel (0, 0) colour 1, (7, 0) colour 2, (0, 7) colour 15.
    tiles[32] = 0x80;
    tiles[33] = 0x01;
    for plane_byte in [14, 15, 30, 31] {
        tiles[32 + plane_byte] = 0x80;
    }
    let mut pct = vec![0u8; 2176];
    for k in 0..16 {
        pct[0x820 + 2 * k..][..2].copy_from_slice(&le(k as u16)); // palette 5
    }
    for ty in 0..28 {
        for tx in 0..32 {
            let e = entries
                .iter()
                .find(|&&(x, y, _)| (x, y) == (tx, ty))
                .map_or(0x1401, |&(_, _, e)| e);
            pct[(ty * 32 + tx) * 2..][..2].copy_from_slice(&le(e));
        }
    }
    assert!(s.install_border(&tiles[..4096], &tiles[4096..], &pct));
    s
}

/// SNES 4bpp tiles (planes 0-1 then 2-3 by row), palettes from the map
/// entry, X and Y flips (Pan Docs "SGB Command $14").
#[test]
fn border_tiles_flip_and_take_their_palette() {
    let mut s = bordered(&[(1, 0, 0x5401), (2, 0, 0x9401), (6, 5, 0x0002)]);
    s.compose_border(&[0x12_3456; SCREEN_PIXELS]);
    let at = |x: usize, y: usize| s.border_fb[y * BORDER_W + x];
    assert_eq!([at(0, 0), at(7, 0), at(0, 7)], [xrgb(1), xrgb(2), xrgb(15)]);
    assert_eq!([at(15, 0), at(8, 0)], [xrgb(1), xrgb(2)], "X flip");
    assert_eq!([at(16, 7), at(16, 0)], [xrgb(1), xrgb(15)], "Y flip");
    assert_eq!(at(48, 40), 0x12_3456, "colour 0 shows the picture");
    assert_eq!(at(56, 40), xrgb(1), "border tiles cover the picture");
}

/// Colour 0 outside the picture shows the backdrop, the shared colour 0
/// (Pan Docs "Color 0 Restriction"); tiles past $FF have no data and draw
/// nothing (Pan Docs: only $00-$FF exist).
#[test]
fn border_colour_0_shows_the_backdrop() {
    let mut s = bordered(&[(0, 0, 0x0002), (1, 0, 0x1501)]);
    s.sgb_command(&pal_cmd(0, 0x03E0, [0; 3], [0; 3]));
    s.compose_border(&[0; SCREEN_PIXELS]);
    assert_eq!(s.border_fb[0], 0x00_FF00);
    assert_eq!(s.border_fb[8], 0x00_FF00, "tile $101");
}

/// The game's border is used, and snapshotted, once both its tiles and its
/// map have landed; until then the built-in one shows.
#[test]
fn the_games_border_needs_tiles_and_map() {
    let mut s = SgbView::new();
    assert!(s.border_snapshot().is_none());
    s.sgb_command(&cmd(0x14 << 3 | 1, &[]));
    s.run_pending_transfer();
    assert!(s.border_snapshot().is_none(), "map only");
    s.sgb_command(&cmd(0x13 << 3 | 1, &[0]));
    s.run_pending_transfer();
    let (tiles, raw) = s.border_snapshot().expect("both landed");
    let mut t = SgbView::new();
    t.restore_border(tiles, raw);
    assert!(t.border_snapshot().is_some());
    assert!(!t.install_border(&[0; 4096], &[0; 100], &[0; 2176]));
    assert!(!t.install_border(&[0; 4096], &[], &[0; 2175]));
    assert!(t.install_border(&[0; 4096], &[], &[0; 2176]));
}

/// Every CHR_TRN or PCT_TRN capture that lands asks for a cross-fade, on
/// its own, a repeat, or run early by the next `*_TRN` command (probes
/// F01-F03, F07, F15, F17, F18); no other capture does (F09-F13). Oracle
/// only: Pan Docs "SGB Command $14" has the SNES program fading the
/// border's palette while it processes packets, not which ones.
#[test]
fn every_border_capture_lands_with_a_fade() {
    let landed = |headers: &[(u8, u8)]| {
        let mut s = SgbView::new();
        for &(code, arg) in headers {
            s.sgb_command(&cmd(code << 3 | 1, &[arg]));
        }
        s.run_pending_transfer();
        s.fade_pending
    };
    assert!(landed(&[(0x13, 0)]), "CHR_TRN low half alone");
    assert!(landed(&[(0x13, 1)]), "CHR_TRN high half alone");
    assert!(landed(&[(0x14, 0)]), "PCT_TRN alone");
    assert!(landed(&[(0x13, 0), (0x0B, 0)]), "CHR_TRN run by PAL_TRN");
    for code in [0x09, 0x0B, 0x10, 0x15, 0x18] {
        assert!(
            !landed(&[(code, 0)]),
            "*_TRN {code:02X} is not the border's"
        );
    }
    let mut s = SgbView::new();
    for half in [0, 0, 1] {
        s.fade_pending = false; // a frame boundary took the last one
        s.sgb_command(&cmd(0x13 << 3 | 1, &[half]));
        s.run_pending_transfer();
        assert!(s.fade_pending, "a repeated CHR_TRN fades again");
    }
}

/// A border installed from a user BIOS replaces the shown one, so it
/// cross-fades as a border transfer does; a rejected payload changes
/// nothing (docs/hardware-state/sgb.md, Boot intro & cross-fade).
#[test]
fn a_bios_border_install_cross_fades() {
    let mut s = SgbView::new();
    assert!(!s.install_border(&[0; 4096], &[], &[0; 2175]));
    assert!(!s.fade_pending, "rejected");
    assert!(s.install_border(&[0; 4096], &[], &[0; 2176]));
    assert!(s.fade_pending, "installed");
}

/// A BIOS title table entry, picked by the title's byte sum, colours every
/// palette; an empty table changes nothing.
#[test]
fn a_title_palette_colours_every_palette() {
    let mut s = SgbView::new();
    s.apply_title_palette(b"AB", &[]);
    assert_eq!(s.hle.palettes, [POWER_ON_PALETTE; 4]);
    let table = [[0u16; 4], [0x001F, 0x03E0, 0x7C00, 0]];
    s.apply_title_palette(b"AB", &table); // 65 + 66 = 131, odd
    assert_eq!(s.hle.palettes, [[0xFF_0000, 0x00_FF00, 0x00_00FF, 0]; 4]);
}

// ---- Save state ----

fn saved(s: &SgbView) -> Vec<u8> {
    let mut w = crate::state::Writer::new();
    s.write_view_state(&mut w);
    w.into_vec()
}

/// Everything the commands set survives a save state, a pending capture and
/// its window included.
#[test]
fn view_state_round_trips() {
    let mut s = bordered(&[]);
    screen(&mut s, |x, y| ((x * 3 + y) % 4) as u8);
    s.sgb_command(&pal_cmd(2, 0x1234, [1, 2, 3], [4, 5, 6]));
    s.sgb_command(&cmd(0x06 << 3 | 1, &[0b0_10_01_11, 7]));
    s.sgb_command(&cmd(0x17 << 3 | 1, &[2]));
    s.sgb_command(&cmd(0x09 << 3 | 1, &[]));
    s.run_pending_transfer();
    s.sgb_command(&cmd(0x08 << 3 | 1, &[1, 2, 3, 4]));
    s.sgb_command(&cmd(0x0F << 3 | 1, &[9]));
    s.sgb_command(&cmd(0x12 << 3 | 1, &[1, 2, 3]));
    s.sgb_command(&cmd(0x19 << 3 | 1, &[1]));
    s.sgb_command(&cmd(0x0B << 3 | 1, &[]));
    s.tick_trn(1000);
    let bytes = saved(&s);
    let mut t = SgbView::new();
    let mut r = crate::state::Reader::new(&bytes);
    t.read_view_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    assert_eq!(saved(&t), bytes);
    assert_eq!(t.trn_countdown, TRN_CAPTURE_DELAY - 1000);
}

/// The stream before v9 has no capture window: the reader leaves it as a
/// fresh view's.
#[test]
fn view_state_before_v9_has_no_window() {
    let mut s = SgbView::new();
    s.sgb_command(&cmd(0x0B << 3 | 1, &[]));
    let mut bytes = saved(&s);
    let at = 64 + CELLS + 1 + SCREEN_PIXELS + 2;
    bytes.drain(at..at + 4);
    let mut t = SgbView::new();
    let mut r = crate::state::Reader::new(&bytes);
    r.set_version(8);
    t.read_view_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    assert_eq!(t.hle.transfer, Some(Transfer::Palettes));
    assert_eq!(t.trn_countdown, 0);
}

/// A transfer kind or a queue length no writer produces is an error.
#[test]
fn view_state_rejects_corrupt_streams() {
    let s = SgbView::new();
    let mut bytes = saved(&s);
    let at = 64 + CELLS + 1 + SCREEN_PIXELS;
    bytes[at] = 1;
    bytes.insert(at + 1, 8);
    let mut t = SgbView::new();
    assert!(
        t.read_view_state(&mut crate::state::Reader::new(&bytes))
            .is_err()
    );
    let mut bytes = saved(&s);
    let n = bytes.len();
    bytes[n - 1 - 4 - 4..n - 1 - 4].copy_from_slice(&65u32.to_le_bytes());
    assert!(
        t.read_view_state(&mut crate::state::Reader::new(&bytes))
            .is_err()
    );
}
