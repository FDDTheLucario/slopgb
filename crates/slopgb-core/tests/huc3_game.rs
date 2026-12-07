// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Robopon - Sun Version (HuC3) played through its clock paths: set the
//! date and time, start a new game, save, continue from the battery image,
//! and the low-battery check its driver runs at power-on. The ROM is
//! commercial: point `SLOPGB_HUC3_ROM` at a dump (CRC32 32CAEF11) and run
//! with `--ignored`. `docs/hardware-state/mappers.md` §HuC3.

use slopgb_core::{Button, CYCLES_PER_FRAME, GameBoy, Model};

/// The RTC block ends the battery image: 256 nybbles packed two per byte,
/// then the sub-minute counter.
const RTC_BLOCK: usize = 132;
/// MCU addresses: the clock (minute of day, then day count, 3 nybbles
/// each), the alarm-list terminator nybble the game writes 8 to.
const MINUTES: usize = 0x10;
const DAYS: usize = 0x13;
const LIST_END: usize = 0x72;
/// Game variables the clock routine (00:1B2B) fills from each completed
/// clock read: the MCU day count and the minute of day (LE words).
const GAME_DAYS: u16 = 0xC92C;
const GAME_MINUTES: u16 = 0xC92E;
/// The title menu's first entry: "New Game", or "Continue" with a save.
const MENU_TEXT: u16 = 0xC4B6;
/// SRAM bank 0 $A000: the day base the game adds to the MCU day count.
const DAY_BASE: usize = 0;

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

fn nybble(img: &[u8], at: usize) -> u32 {
    u32::from(img[img.len() - RTC_BLOCK + at / 2] >> (4 * (at % 2)) & 0x0F)
}

fn field(img: &[u8], at: usize) -> u32 {
    (0..3).fold(0, |v, n| v | nybble(img, at + n) << (4 * n))
}

/// The MCU clock as (day count, minute of day).
fn clock(img: &[u8]) -> (u32, u32) {
    (field(img, DAYS), field(img, MINUTES))
}

fn total(img: &[u8]) -> u32 {
    let (days, minutes) = clock(img);
    days * 1440 + minutes
}

fn word(gb: &GameBoy, at: u16) -> u32 {
    u32::from(gb.debug_read(at)) | u32::from(gb.debug_read(at + 1)) << 8
}

fn menu_text(gb: &GameBoy) -> Vec<u8> {
    (0..8).map(|i| gb.debug_read(MENU_TEXT + i)).collect()
}

/// Whole minutes in `frames` frames of the 4 MiHz clock.
fn minutes_of(frames: u32) -> u32 {
    (u64::from(frames) * u64::from(CYCLES_PER_FRAME) / (60 * 4_194_304)) as u32
}

/// Two minute boundaries pass: the clock counts emulated time from `from`
/// and the game's own reading of it matches.
fn assert_game_reads_the_clock(gb: &mut GameBoy, from: u32) {
    run(gb, 7300);
    let img = gb.save_data().unwrap();
    let now = total(&img);
    assert!(
        now.abs_diff(from + minutes_of(7300)) <= 1,
        "the clock counts emulated time: {from} -> {now}"
    );
    assert_eq!(
        (word(gb, GAME_DAYS), word(gb, GAME_MINUTES)),
        clock(&img),
        "the game's own reading of the clock"
    );
}

/// Title, then the menu (about 2300 frames from power-on).
fn to_menu(gb: &mut GameBoy) {
    run(gb, 2000);
    tap(gb, Button::Start, 300);
}

/// Menu > Set Date/Time: A twice steps from the year to the time row, Down
/// on each digit turns 00:00 into 23:59, A twice leaves.
fn set_2359(gb: &mut GameBoy) {
    tap(gb, Button::Down, 30);
    tap(gb, Button::A, 200);
    tap(gb, Button::A, 30);
    tap(gb, Button::A, 30);
    let (d, r) = (Button::Down, Button::Right);
    for b in [d, r, d, r, d, r, d] {
        tap(gb, b, 20);
    }
    tap(gb, Button::A, 30);
    tap(gb, Button::A, 200);
}

/// New Game (the cursor on it), the intro (text, naming, the first
/// Robopon), out of the lab, then Start > Save > Yes.
fn new_game_and_save(gb: &mut GameBoy) {
    tap(gb, Button::A, 600);
    for _ in 0..7 {
        tap(gb, Button::A, 60);
    }
    tap(gb, Button::Start, 60);
    for (b, n, gap) in [
        (Button::A, 40, 40),
        (Button::A, 200, 30),
        (Button::A, 15, 40),
        (Button::B, 20, 30),
    ] {
        for _ in 0..n {
            tap(gb, b, gap);
        }
    }
    for (b, n) in [(Button::Right, 30), (Button::Down, 60)] {
        gb.press(b);
        run(gb, n);
        gb.release(b);
        run(gb, 20);
    }
    tap(gb, Button::Start, 120);
    for _ in 0..5 {
        tap(gb, Button::Down, 20);
    }
    tap(gb, Button::A, 60);
    tap(gb, Button::A, 120);
}

fn robopon() -> Option<Vec<u8>> {
    let Ok(path) = std::env::var("SLOPGB_HUC3_ROM") else {
        eprintln!("SLOPGB_HUC3_ROM unset: skipped");
        return None;
    };
    let rom = std::fs::read(path).expect("read SLOPGB_HUC3_ROM");
    assert_eq!(
        (&rom[0x134..0x137], &rom[0x13F..0x143], rom[0x147]),
        (&b"SUN"[..], &b"HREE"[..], 0xFE)
    );
    Some(rom)
}

#[test]
#[ignore = "needs SLOPGB_HUC3_ROM; about 40k frames"]
fn robopon_sets_keeps_and_advances_its_clock() {
    let Some(rom) = robopon() else { return };
    let mut gb = GameBoy::new(Model::Cgb, rom.clone()).unwrap();
    // Power-on: $62 answered 1, $07 cleared, the alarm list cleared with
    // its terminator, the clock set ($61) to minute 0 of MCU day 0.
    to_menu(&mut gb);
    assert_eq!(menu_text(&gb), b"New Game");
    let img = gb.save_data().unwrap();
    assert_eq!((nybble(&img, 0x07), nybble(&img, LIST_END)), (0, 8));
    assert_eq!(clock(&img).0, 0);
    // 23:59 through the game's own set ($60, $00-$06 with $06 = 1, $61),
    // then the minute rolls into MCU day 1.
    set_2359(&mut gb);
    let set = gb.save_data().unwrap();
    assert_eq!((clock(&set), nybble(&set, 0x06)), ((0, 1439), 0));
    assert_game_reads_the_clock(&mut gb, 1439);
    tap(&mut gb, Button::Up, 30);
    new_game_and_save(&mut gb);
    let saved = gb.save_data().unwrap();
    assert_eq!(&saved[0x4000..0x4007], b"Robopon", "the save signature");
    assert_eq!(nybble(&saved, LIST_END), 8);

    // Power on again with the battery image: the menu offers Continue and
    // the clock runs on from where it stopped.
    let mut gb = GameBoy::new(Model::Cgb, rom.clone()).unwrap();
    assert!(gb.load_save_data(&saved));
    to_menu(&mut gb);
    assert_eq!(menu_text(&gb), b"Continue");
    tap(&mut gb, Button::A, 300);
    tap(&mut gb, Button::A, 400);
    let elapsed = minutes_of(u32::try_from(gb.frame_count()).unwrap());
    assert_game_reads_the_clock(&mut gb, total(&saved) + elapsed);

    // An MCU day count of 512 or more reads as an old cartridge battery
    // (24:7C41): the game warns, and "Changed." moves the days into its
    // SRAM day base and restarts the MCU's count ($92, then $9B with day 0).
    let mut img = saved;
    let at = img.len() - RTC_BLOCK + DAYS / 2;
    img[at] &= 0x0F;
    img[at + 1] = 0x20;
    let base = u16::from_le_bytes([img[DAY_BASE], img[DAY_BASE + 1]]);
    let mut gb = GameBoy::new(Model::Cgb, rom).unwrap();
    assert!(gb.load_save_data(&img));
    assert_eq!(clock(&gb.save_data().unwrap()).0, 512);
    run(&mut gb, 300);
    tap(&mut gb, Button::A, 300);
    let after = gb.save_data().unwrap();
    assert_eq!(clock(&after).0, 0);
    assert!(clock(&after).1.abs_diff(clock(&img).1) <= 1);
    assert_eq!(
        u16::from_le_bytes([after[DAY_BASE], after[DAY_BASE + 1]]),
        base + 512
    );
}
