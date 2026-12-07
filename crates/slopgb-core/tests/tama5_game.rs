// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Game de Hakken!! Tamagotchi - Osutchi to Mesutchi (TAMA5) played through
//! a new game: it sets its clock, hatches a pet, saves, and continues from
//! the battery image with the clock still running. The ROM is commercial:
//! point `SLOPGB_TAMA5_ROM` at a dump ("GB TAMAGOTCHI 3", CRC32 9694D69D)
//! and run with `--ignored`. `docs/hardware-state/mappers.md` §TAMA5.

use slopgb_core::{Button, CYCLES_PER_FRAME, GameBoy, Model};

/// The TAMA6 RAM leads the battery image; the TC8521AM's page 0 follows
/// (seconds, minutes, hours as ones/tens digits), then pages 1-3, then the
/// PAGE enable bits.
const RAM: usize = 32;
const PAGE_BITS: usize = RAM + 52;
const TIMER_ENABLE: u8 = 0x8;
/// Game variables: the minutes and hours it last read through $43/$46/$47
/// (stored at 00:2A9A / 00:2AAD), the title menu's save-found flag and
/// its cursor (0 = continue).
const GAME_MINUTES: u16 = 0xC5BA;
const GAME_HOURS: u16 = 0xC5BB;
const SAVE_FOUND: u16 = 0xC517;
const MENU_CURSOR: u16 = 0xC51F;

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

/// The clock's time of day in seconds, from a battery image.
fn clock_secs(img: &[u8]) -> u32 {
    let d = |i: usize| u32::from(img[RAM + i]);
    (d(5) * 10 + d(4)) * 3600 + (d(3) * 10 + d(2)) * 60 + d(1) * 10 + d(0)
}

/// Whole seconds in `frames` frames of the 4 MiHz clock.
fn secs_of(frames: u32) -> u32 {
    frames * CYCLES_PER_FRAME / 4_194_304
}

/// Two minute boundaries pass, so the game's per-minute clock read lands.
fn assert_game_reads_the_clock(gb: &mut GameBoy, from: u32) -> Vec<u8> {
    run(gb, 7300);
    let img = gb.save_data().unwrap();
    let now = clock_secs(&img);
    assert!(
        now.abs_diff(from + secs_of(7300)) <= 1,
        "the clock counts emulated time: {from} -> {now}"
    );
    assert_eq!(
        (gb.debug_read(GAME_HOURS), gb.debug_read(GAME_MINUTES)),
        ((now / 3600) as u8, (now / 60 % 60) as u8),
        "the game's own reading of the time"
    );
    img
}

#[test]
#[ignore = "needs SLOPGB_TAMA5_ROM; about 20k frames"]
fn tamagotchi_sets_keeps_and_advances_its_clock() {
    let Ok(path) = std::env::var("SLOPGB_TAMA5_ROM") else {
        eprintln!("SLOPGB_TAMA5_ROM unset: skipped");
        return;
    };
    let rom = std::fs::read(path).expect("read SLOPGB_TAMA5_ROM");
    assert_eq!(
        (&rom[0x134..0x143], rom[0x147]),
        (&b"GB TAMAGOTCHI 3"[..], 0xFD)
    );
    let mut gb = GameBoy::new(Model::Dmg, rom.clone()).unwrap();
    // Intro, title, menu: a fresh cart has no save.
    run(&mut gb, 1500);
    tap(&mut gb, Button::Start, 120);
    assert_eq!(
        (gb.debug_read(SAVE_FOUND), gb.debug_read(MENU_CURSOR)),
        (0, 1)
    );
    // Start over, real time, accept 1997-01-01 0:00.
    tap(&mut gb, Button::A, 120);
    tap(&mut gb, Button::Down, 30);
    for _ in 0..3 {
        tap(&mut gb, Button::A, 120);
    }
    let set = gb.save_data().unwrap();
    assert_eq!(
        set[PAGE_BITS] & TIMER_ENABLE,
        TIMER_ENABLE,
        "$41 started it"
    );
    assert!(clock_secs(&set) <= 2, "set to 0:00 ($44/$45/$42)");
    // An egg, a two-letter name, then the pet's room.
    tap(&mut gb, Button::A, 120);
    tap(&mut gb, Button::A, 900);
    tap(&mut gb, Button::A, 300);
    tap(&mut gb, Button::A, 30);
    tap(&mut gb, Button::A, 30);
    tap(&mut gb, Button::Start, 30);
    tap(&mut gb, Button::A, 720);
    let from = clock_secs(&gb.save_data().unwrap());
    let saved = assert_game_reads_the_clock(&mut gb, from);

    // Power on again with the battery image: the game finds its save and
    // the clock runs on from where it stopped.
    let mut gb = GameBoy::new(Model::Dmg, rom).unwrap();
    assert!(gb.load_save_data(&saved));
    run(&mut gb, 1500);
    tap(&mut gb, Button::Start, 120);
    assert_eq!(
        (gb.debug_read(SAVE_FOUND), gb.debug_read(MENU_CURSOR)),
        (1, 0)
    );
    tap(&mut gb, Button::A, 300);
    let elapsed = secs_of(1500 + 16 + 120 + 16 + 300);
    assert_game_reads_the_clock(&mut gb, clock_secs(&saved) + elapsed);
}
