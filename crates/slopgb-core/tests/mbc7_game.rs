// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Kirby Tilt 'n' Tumble (MBC7) through its own driver: the first boot
//! formats the EEPROM, the "hold flat" screen calibrates, the ball rolls
//! with tilt and a flick jumps; the POSITION option survives a power cycle.
//! The ROM is commercial: point `SLOPGB_MBC7_ROM` at a dump ("KIRBY TNT",
//! CRC32 E541ACF1) and run with `--ignored`. `docs/hardware-state/mappers.md`
//! §MBC7 maps the driver.

use slopgb_core::{Button, GameBoy, Model};

/// The game's tilt variables (03:4E03 / 03:4E57): X and Y as latched
/// (12 bits, shifted left 4) and then mirrored around the reference, the
/// references themselves, and the jump flag (00:3125).
const X_TILT: u16 = 0xFFF3;
const Y_TILT: u16 = 0xFFF5;
const REF_X: u16 = 0xFFF7;
const REF_Y: u16 = 0xFFF9;
const JUMP: u16 = 0xFFF2;
/// POSITION option: 0 FLAT, 1 GB (held at 45°).
const POSITION: u16 = 0xC211;
/// Kirby's position on the course (low bytes; up is smaller Y).
const KIRBY_X: u16 = 0xC11E;
const KIRBY_Y: u16 = 0xC120;
/// What 10:578E moves the Y reference by for POSITION GB: $4F counts,
/// $70 x sin 45°.
const GB_POSITION_OFFSET: u16 = 0x04F0;

fn run(gb: &mut GameBoy, frames: u32) {
    for _ in 0..frames {
        gb.run_frame();
    }
}

fn tap(gb: &mut GameBoy, b: Button, then: u32) {
    gb.press(b);
    run(gb, 6);
    gb.release(b);
    run(gb, 10 + then);
}

fn hram_word(gb: &GameBoy, addr: u16) -> u16 {
    u16::from_be_bytes([gb.debug_read(addr), gb.debug_read(addr + 1)])
}

/// EEPROM word `n` of a battery image (high byte first).
fn eeprom_word(img: &[u8], n: usize) -> u16 {
    u16::from_be_bytes([img[2 * n], img[2 * n + 1]])
}

/// How the game scales a latched reading: the low 12 bits, shifted left 4.
fn scaled(offset: i16) -> u16 {
    (0x81D0_u16.wrapping_add_signed(offset) & 0x0FFF) << 4
}

/// Fresh cart: format, calibrate off-level, then roll and jump in level 1.
fn first_boot(rom: Vec<u8>) -> Vec<u8> {
    let mut gb = GameBoy::new(Model::Cgb, rom).unwrap();
    // A few counts off level, as a hand holds it.
    let (cx, cy) = (6, -4);
    gb.set_tilt(cx, cy);
    run(&mut gb, 300);
    let img = gb.save_data().unwrap();
    assert_eq!(&img[..4], b"TAMA", "05:6315 signs a blank EEPROM");
    assert!(img[4..].iter().all(|&b| b == 0), "after WRAL $0000");
    // "Hold your Game Boy flat, then press A".
    tap(&mut gb, Button::A, 100);
    let img = gb.save_data().unwrap();
    let refs = (scaled(cx), scaled(cy));
    assert_eq!((eeprom_word(&img, 2), eeprom_word(&img, 3)), refs);
    assert_eq!((hram_word(&gb, REF_X), hram_word(&gb, REF_Y)), refs);
    // Title, file 1, level 1.
    tap(&mut gb, Button::Start, 200);
    tap(&mut gb, Button::A, 200);
    tap(&mut gb, Button::A, 200);
    tap(&mut gb, Button::A, 300);
    tap(&mut gb, Button::A, 400);
    // X reads lower towards the right: Kirby rolls right.
    let x0 = gb.debug_read(KIRBY_X);
    gb.set_tilt(cx - 48, cy);
    run(&mut gb, 20);
    assert!(gb.debug_read(KIRBY_X) > x0, "rolls right");
    assert_eq!(hram_word(&gb, X_TILT), refs.0 + 48 * 16);
    // Y reads higher towards the top: Kirby rolls up.
    let y0 = gb.debug_read(KIRBY_Y);
    gb.set_tilt(cx, cy + 48);
    run(&mut gb, 30);
    assert!(gb.debug_read(KIRBY_Y) < y0, "rolls up");
    assert_eq!(hram_word(&gb, Y_TILT), refs.1 - 48 * 16);
    // A jump is Y falling $30 counts or more between two frames' latches.
    for (drop, jumps) in [(40, false), (64, true)] {
        gb.set_tilt(cx, cy);
        run(&mut gb, 30);
        gb.set_tilt(cx, cy - drop);
        let mut flagged = false;
        for _ in 0..3 {
            run(&mut gb, 1);
            flagged |= gb.debug_read(JUMP) != 0;
        }
        assert_eq!(flagged, jumps, "a {drop}-count flick");
    }
    gb.save_data().unwrap()
}

#[test]
#[ignore = "needs SLOPGB_MBC7_ROM; about 4k frames"]
fn kirby_calibrates_rolls_jumps_and_keeps_its_eeprom() {
    let Ok(path) = std::env::var("SLOPGB_MBC7_ROM") else {
        eprintln!("SLOPGB_MBC7_ROM unset: skipped");
        return;
    };
    let rom = std::fs::read(path).expect("read SLOPGB_MBC7_ROM");
    assert_eq!((&rom[0x134..0x13D], rom[0x147]), (&b"KIRBY TNT"[..], 0x22));
    let saved = first_boot(rom.clone());

    // Second power-on: the signature holds, so nothing is reformatted.
    // Calibrate level, then Options, POSITION: FLAT -> GB.
    let mut gb = GameBoy::new(Model::Cgb, rom.clone()).unwrap();
    assert!(gb.load_save_data(&saved));
    run(&mut gb, 300);
    assert_eq!(gb.save_data().unwrap(), saved);
    tap(&mut gb, Button::A, 60);
    tap(&mut gb, Button::Start, 200);
    tap(&mut gb, Button::A, 300);
    tap(&mut gb, Button::Down, 30);
    tap(&mut gb, Button::A, 200);
    tap(&mut gb, Button::Right, 60);
    assert_eq!(gb.debug_read(POSITION), 1);
    assert_eq!(hram_word(&gb, REF_Y), scaled(0) - GB_POSITION_OFFSET);
    tap(&mut gb, Button::B, 100);
    let saved = gb.save_data().unwrap();
    assert_eq!(eeprom_word(&saved, 4), 0x0100, "05:658F stores it");

    // Third power-on: the game reads POSITION back (05:6574) and shifts the
    // reference it reloads once past the calibration (05:65DA).
    let mut gb = GameBoy::new(Model::Cgb, rom).unwrap();
    assert!(gb.load_save_data(&saved));
    run(&mut gb, 300);
    assert_eq!(gb.debug_read(POSITION), 1);
    tap(&mut gb, Button::A, 60);
    tap(&mut gb, Button::Start, 200);
    assert_eq!(hram_word(&gb, REF_Y), scaled(0) - GB_POSITION_OFFSET);
}
