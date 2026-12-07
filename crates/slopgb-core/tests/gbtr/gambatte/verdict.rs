// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The gambatte suite's verdicts on a judged frame or audio stream: a
//! printed hex value, a blank print area, sound or silence.
//!
//! Every `_out<hex>` ROM ends in a print routine (the `lprint*` labels of its
//! hwtests `.asm`) that copies the digit tiles it carries at `$7A00` to VRAM
//! `$8000` (tile n draws digit n), writes digit i of the value to tile-map
//! entry `$9800 + i`, sets SCX to 0 and turns the LCD on with BGP `$C0` and,
//! on a CGB, BG palette 0 = `$7FFF` ×3, `$0000`: colour 3 is black ink,
//! colours 0-2 white paper. Digit i therefore covers x = 8i..8i+7 on lines
//! 0-7. Self-contained: `examples/run_gambatte.rs` includes it by path.

use slopgb_core::SCREEN_W;

/// ROM offset of the digit tiles: CPU address `$7A00` with ROM bank 1 mapped.
const FONT: usize = 0x7A00;

/// A pixel at the CGB's 5-bit channel precision: `Some(true)` for ink (every
/// channel 0), `Some(false)` for paper (every channel 31), `None` otherwise.
/// A DMG frame's `$00` / `$FF` greys and a CGB frame's `$0000` / `$7FFF`
/// colours both reduce exactly (`framecmp`'s `five_bit_recovery_is_lossless`).
fn ink(px: u32) -> Option<bool> {
    match [16, 8, 0].map(|shift| (px >> shift) & 0xFF) {
        [0..=7, 0..=7, 0..=7] => Some(true),
        [0xF8..=0xFF, 0xF8..=0xFF, 0xF8..=0xFF] => Some(false),
        _ => None,
    }
}

/// Whether pixel (`x`, `y`) of digit `digit`'s tile in `rom` is colour 3:
/// set in both bit planes.
fn glyph_ink(rom: &[u8], digit: usize, x: usize, y: usize) -> bool {
    let row = FONT + 16 * digit + 2 * y;
    rom[row] & rom[row + 1] & (0x80 >> x) != 0
}

/// Whether every pixel of top-row tile `i` satisfies `want(x, y, ink)`.
fn tile_is(frame: &[u32], i: usize, want: impl Fn(usize, usize, Option<bool>) -> bool) -> bool {
    (0..64).all(|p| {
        let (x, y) = (p % 8, p / 8);
        want(x, y, ink(frame[y * SCREEN_W + 8 * i + x]))
    })
}

/// Whether top-row tile `i` shows `digit` as `rom`'s font draws it.
fn shows_digit(rom: &[u8], frame: &[u32], i: usize, digit: usize) -> bool {
    tile_is(frame, i, |x, y, px| px == Some(glyph_ink(rom, digit, x, y)))
}

/// `hex` (either case) printed from the left of the top tile row in `rom`'s
/// own digit tiles.
pub fn check_hex_screen(rom: &[u8], frame: &[u32], hex: &str) -> Result<(), String> {
    if hex.len() > SCREEN_W / 8 {
        return Err(format!("{hex} does not fit one tile row"));
    }
    let printed = hex.chars().enumerate().all(|(i, c)| {
        let digit = c
            .to_digit(16)
            .unwrap_or_else(|| panic!("{hex:?} is not hex"));
        shows_digit(rom, frame, i, digit as usize)
    });
    if printed {
        Ok(())
    } else {
        Err(format!(
            "want {hex}, the top tile row reads {:?}",
            read_hex_screen(rom, frame)
        ))
    }
}

/// The top tile row read in `rom`'s font: a digit per tile, ` ` for a paper
/// tile, `?` for anything else; trailing blanks dropped.
pub fn read_hex_screen(rom: &[u8], frame: &[u32]) -> String {
    let row: String = (0..SCREEN_W / 8)
        .map(|i| {
            if tile_is(frame, i, |_, _, px| px == Some(false)) {
                return ' ';
            }
            (0..16)
                .find(|&d| shows_digit(rom, frame, i, d))
                .map_or('?', |d| {
                    char::from_digit(d as u32, 16)
                        .expect("digit < 16")
                        .to_ascii_uppercase()
                })
        })
        .collect();
    row.trim_end().to_owned()
}

/// The `blank` verdict: the ROM prints nothing. The top tile row (lines 0-7,
/// all 160 columns), where a print routine puts its digits, must be paper in
/// every pixel; any other colour fails, named by line and column. Lines 8 and
/// below hold no part of a result and are not judged: they show whatever the
/// hand-off left, and a boot ROM can leave tiles there (the DMG one unpacks
/// its logo into VRAM, Pan Docs "Power Up Sequence").
///
/// Both `blank` ROMs, `halt/noime_noie_nolcdirq_readstat_dmg08_cgb_blank`
/// and its `ime_` twin (an `ei` before the `halt`), write 0 to IE and IF and
/// then `halt`. A halted CPU wakes only once `IE & IF` is non-zero (Pan Docs
/// "`halt`"), which IE = 0 never allows, so the STAT read and `lprint_a`
/// after the `halt` never run. A digit in the top row would mean the CPU
/// left the halt.
pub fn check_blank(frame: &[u32]) -> Result<(), String> {
    let row = &frame[..8 * SCREEN_W];
    match row.iter().position(|&px| ink(px) != Some(false)) {
        None => Ok(()),
        Some(at) => Err(format!(
            "want a blank top tile row, line {}, column {} is #{:06X}",
            at / SCREEN_W,
            at % SCREEN_W,
            row[at]
        )),
    }
}

/// The `outaudio` verdict on the judged frame's raw stream (one stereo
/// sample per dot, before resampling and the high-pass): the howto's
/// "remain completely silent" (`outaudio0`) read as "the stream holds one
/// value, bit for bit", and "produce audio output" (`outaudio1`) as "it
/// changes". An empty stream is neither.
pub fn check_audio(samples: &[(f32, f32)], expect_sound: bool) -> Result<(), String> {
    let bits = |&(l, r): &(f32, f32)| (l.to_bits(), r.to_bits());
    let first = samples
        .first()
        .ok_or("no audio samples in the judged frame")?;
    let silent = samples.iter().all(|s| bits(s) == bits(first));
    match (silent, expect_sound) {
        (true, true) => Err(format!("{} samples all silent, want sound", samples.len())),
        (false, false) => Err("the stream changes, want silence".to_owned()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: u32 = 0x00FF_FFFF;
    const INK: u32 = 0;

    /// A ROM whose digit `d` tile row `y` is `pattern(d, y)` in both planes.
    fn rom_with(pattern: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        let mut rom = vec![0; 0x8000];
        for d in 0..16 {
            for y in 0..8 {
                let row = FONT + 16 * d + 2 * y;
                rom[row] = pattern(d, y);
                rom[row + 1] = pattern(d, y);
            }
        }
        rom
    }

    /// A paper frame with `digits` drawn from the left of the top row in
    /// `rom`'s font.
    fn draw(rom: &[u8], digits: &[usize]) -> Vec<u32> {
        let mut frame = vec![PAPER; SCREEN_W * 144];
        for (i, &d) in digits.iter().enumerate() {
            for p in 0..64 {
                let (x, y) = (p % 8, p / 8);
                if glyph_ink(rom, d, x, y) {
                    frame[y * SCREEN_W + 8 * i + x] = INK;
                }
            }
        }
        frame
    }

    #[test]
    fn hex_glyphs_come_from_the_rom_font() {
        let font = rom_with(|d, y| (d as u8 + 1).rotate_left(y as u32));
        let mut altered = font.clone();
        altered[FONT + 16 * 3 + 6] ^= 0x18; // digit 3, row 3, both planes
        altered[FONT + 16 * 3 + 7] ^= 0x18;
        let frame = draw(&altered, &[3]);
        check_hex_screen(&altered, &frame, "3").unwrap();
        check_hex_screen(&font, &frame, "3").unwrap_err();
        check_hex_screen(&altered, &draw(&font, &[3]), "3").unwrap_err();
    }

    #[test]
    fn hex_value_reads_left_to_right_in_either_case() {
        let rom = rom_with(|d, y| (d * 8 + y) as u8 | 1);
        let frame = draw(&rom, &[0xE, 0x0, 0xA]);
        check_hex_screen(&rom, &frame, "E0A").unwrap();
        check_hex_screen(&rom, &frame, "e0a").unwrap();
        check_hex_screen(&rom, &frame, "E0").unwrap();
        check_hex_screen(&rom, &frame, "0E").unwrap_err();
        assert_eq!(read_hex_screen(&rom, &frame), "E0A");
        check_hex_screen(&rom, &frame, &"0".repeat(SCREEN_W / 8 + 1)).unwrap_err();
    }

    #[test]
    fn a_colour_bit_in_either_direction_fails_the_digit() {
        let rom = rom_with(|_, y| 0xF0 >> y);
        let frame = draw(&rom, &[1]);
        let (ink_px, paper_px) = (0, 7); // row 0 is $F0
        for (at, px) in [
            (paper_px, 0x00AA_AAAA), // DMG light grey
            (paper_px, 0x00FF_FFF7), // CGB $7BFF
            (ink_px, 0x0055_5555),   // DMG dark grey
            (ink_px, 0x0008_0000),   // CGB $0001
        ] {
            let mut bad = frame.clone();
            bad[at] = px;
            check_hex_screen(&rom, &bad, "1").unwrap_err();
        }
        check_hex_screen(&rom, &frame, "1").unwrap();
    }

    #[test]
    fn audio_silence_is_one_value_bit_for_bit() {
        let silent = [(0.25, -0.5); 4];
        check_audio(&silent, false).unwrap();
        check_audio(&silent, true).unwrap_err();
        let signed_zero = [(0.0, 0.0), (-0.0, 0.0)];
        check_audio(&signed_zero, true).unwrap();
        check_audio(&signed_zero, false).unwrap_err();
        let right_moves = [(0.5, 0.5), (0.5, 0.25)];
        check_audio(&right_moves, true).unwrap();
        check_audio(&[], false).unwrap_err();
        check_audio(&[], true).unwrap_err();
    }

    #[test]
    fn blank_error_names_the_first_non_paper_pixel() {
        let mut frame = vec![PAPER; SCREEN_W * 144];
        frame[5 * SCREEN_W + 3] = INK;
        frame[2 * SCREEN_W + 159] = 0x00FF_FFF7; // CGB $7BFF: not paper
        let err = check_blank(&frame).unwrap_err();
        assert!(err.contains("line 2, column 159"), "{err}");
    }

    #[test]
    fn blank_judges_every_top_row_pixel_and_nothing_below() {
        let mut frame = vec![INK; SCREEN_W * 144];
        frame[..8 * SCREEN_W].fill(PAPER);
        check_blank(&frame).unwrap();
        for at in 0..8 * SCREEN_W {
            frame[at] = INK;
            check_blank(&frame).unwrap_err();
            frame[at] = PAPER;
        }
    }
}
