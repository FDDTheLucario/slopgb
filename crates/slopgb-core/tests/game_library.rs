// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The commercial games of `tests/game_quirks.rs`, played to the scene that
//! depends on each quirk. The ROMs are not in the repository: point
//! `SLOPGB_GAME_LIBRARY` at a directory holding the No-Intro dumps under
//! their No-Intro file names (CRC32s in `docs/game-accuracy-targets.md`) and
//! run with `--ignored`. A missing variable or file skips the game.

use slopgb_core::{Button, CYCLES_PER_FRAME, GameBoy, Model, SCREEN_W};

/// The dump `name` from the library, checked against its No-Intro CRC32.
fn load(name: &str, crc: u32) -> Option<Vec<u8>> {
    let Ok(dir) = std::env::var("SLOPGB_GAME_LIBRARY") else {
        eprintln!("SLOPGB_GAME_LIBRARY unset: skipped");
        return None;
    };
    let Ok(rom) = std::fs::read(std::path::Path::new(&dir).join(name)) else {
        eprintln!("{name} not in the library: skipped");
        return None;
    };
    assert_eq!(crc32(&rom), crc, "{name}: not the No-Intro dump");
    Some(rom)
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut c, &b| {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
        }
        c
    })
}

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

/// Step until PC is `pc`; false if `frames` frames' worth of cycles (double,
/// to cover double speed) pass first. Counted in cycles, not frames, so a
/// game hung with the LCD off still times out.
fn run_until_pc(gb: &mut GameBoy, pc: u16, frames: u64) -> bool {
    let end = gb.cycles() + 2 * frames * u64::from(CYCLES_PER_FRAME);
    while gb.cycles() < end {
        gb.step();
        if gb.cpu_regs().pc == pc {
            return true;
        }
    }
    false
}

/// Mr. Do! starts a game with the LCD off and waits for LY=LYC at 00:2E06
/// (called from 00:2FAD); it gets past only if the flag held its value.
#[test]
#[ignore = "needs SLOPGB_GAME_LIBRARY"]
fn mr_do_starts_a_game_with_the_lcd_off() {
    let Some(rom) = load("Mr. Do! (USA).gb", 0xA112_2FC0) else {
        return;
    };
    let mut gb = GameBoy::new(Model::Dmg, rom).unwrap();
    run(&mut gb, 470);
    tap(&mut gb, Button::Start, 0);
    assert!(
        run_until_pc(&mut gb, 0x2FB0, 600),
        "hung in the LY=LYC wait"
    );
    assert_eq!(
        gb.debug_read(0xFF40) & 0x80,
        0,
        "the wait ran with the LCD off"
    );
    run(&mut gb, 60);
    assert_ne!(gb.debug_read(0xFF40) & 0x80, 0, "the map is on screen");
}

/// Road Rash reaches its first race on a monochrome model, where the STAT
/// handler chain started by the VBlank STAT write (00:0BF9) runs through to
/// its per-line HBlank stage at 00:0A77.
#[test]
#[ignore = "needs SLOPGB_GAME_LIBRARY"]
fn road_rash_race_runs_its_raster_chain() {
    let Some(rom) = load("Road Rash (USA, Europe).gb", 0x88ED_C83D) else {
        return;
    };
    let mut gb = GameBoy::new(Model::Dmg, rom).unwrap();
    run(&mut gb, 600);
    tap(&mut gb, Button::Start, 200);
    tap(&mut gb, Button::Start, 300);
    tap(&mut gb, Button::Start, 300);
    let end = gb.frame_count() + 1;
    let mut hblank_stages = 0;
    while gb.frame_count() < end {
        gb.step();
        hblank_stages += u32::from(gb.cpu_regs().pc == 0x0A77);
    }
    assert!(
        hblank_stages >= 50,
        "{hblank_stages} HBlank stages in a frame"
    );
}

/// The Smurfs (SGB) leaves its boot-time VBlank wait at 00:0E3A only through
/// the halt bug's `adc h` at 00:0E3C, then shows its credits.
#[test]
#[ignore = "needs SLOPGB_GAME_LIBRARY"]
fn smurfs_boot_wait_exits_through_the_halt_bug() {
    let name = "Smurfs, The (USA, Europe) (En,Fr,De) (Rev 1) (SGB Enhanced).gb";
    let Some(rom) = load(name, 0x8B5B_CDE7) else {
        return;
    };
    let mut gb = GameBoy::new(Model::Sgb, rom).unwrap();
    assert!(
        run_until_pc(&mut gb, 0x0E3C, 60),
        "no halt-bug pass at 00:0E3B"
    );
    assert!(!gb.ime());
    run(&mut gb, 200);
    let mut shades = gb.frame().to_vec();
    shades.sort_unstable();
    shades.dedup();
    assert!(shades.len() > 1, "a blank screen at frame 200");
}

/// Pinball Fantasies, played: the stack stays in place (no runaway STAT
/// handler at 00:1359), and at least once a pending timer request lost the
/// vector to a STAT request that rose during the dispatch.
#[test]
#[ignore = "needs SLOPGB_GAME_LIBRARY; about 6000 frames"]
fn pinball_fantasies_survives_play() {
    let Some(rom) = load("Pinball Fantasies (USA, Europe).gb", 0xF056_A911) else {
        return;
    };
    let mut gb = GameBoy::new(Model::Dmg, rom).unwrap();
    run(&mut gb, 1100);
    for (b, then) in [
        (Button::Start, 200),
        (Button::Start, 200),
        (Button::A, 200),
        (Button::Start, 200),
        (Button::A, 300),
        (Button::A, 200),
        (Button::A, 200),
        (Button::Start, 300),
    ] {
        tap(&mut gb, b, then);
    }
    gb.press(Button::Down); // the plunger
    run(&mut gb, 60);
    gb.release(Button::Down);
    let flippers = [
        Button::A,
        Button::Left,
        Button::Down,
        Button::B,
        Button::Right,
    ];
    let mut late_stat = 0;
    for i in 0..3000u32 {
        let b = flippers[(i / 12) as usize % flippers.len()];
        match i % 12 {
            0 => gb.press(b),
            6 => gb.release(b),
            _ => {}
        }
        let end = gb.frame_count() + 1;
        while gb.frame_count() < end {
            let pending = gb.debug_read(0xFF0F) & gb.debug_read(0xFFFF) & 0x1F;
            let ime = gb.ime();
            gb.step();
            late_stat += u32::from(ime && pending == 0x04 && gb.cpu_regs().pc == 0x132C);
        }
        let sp = gb.cpu_regs().sp;
        assert!((0xDF00..=0xE000).contains(&sp), "frame {i}: SP {sp:04X}");
    }
    assert!(late_stat > 0, "the timer/STAT dispatch race never came up");
}

/// Alone in the Dark: every palette burst the timer handler (00:1C85) runs
/// from WRAM during the opening still lands whole in BG palette RAM.
#[test]
#[ignore = "needs SLOPGB_GAME_LIBRARY; about 2500 frames"]
fn alone_in_the_dark_hicolour_bursts_land() {
    let name = "Alone in the Dark - The New Nightmare (USA) (En,Fr,Es).gbc";
    let Some(rom) = load(name, 0xC145_C036) else {
        return;
    };
    let mut gb = GameBoy::new(Model::Cgb, rom).unwrap();
    run(&mut gb, 900);
    for (b, then) in [
        (Button::Start, 200),
        (Button::A, 300),
        (Button::A, 300),
        (Button::A, 300),
        (Button::Start, 300),
    ] {
        tap(&mut gb, b, then);
    }
    // At `jp hl` (00:1C97) HL is the generated block: `ld hl,BCPD`, then
    // (but for the first) `ldh a,(STAT) ; and 3 ; jr nz`, then `ld (hl),n`s.
    let mut burst: Option<(u16, Vec<u8>)> = None;
    let mut bursts = 0;
    let end = gb.frame_count() + 60;
    while gb.frame_count() < end {
        let r = gb.cpu_regs();
        if r.pc == 0x1C97 {
            let mut at = (u16::from(r.h) << 8 | u16::from(r.l)) + 3;
            if gb.debug_read(at) == 0xF0 {
                at += 6;
            }
            let mut bytes = Vec::new();
            while gb.debug_read(at) == 0x36 {
                bytes.push(gb.debug_read(at + 1));
                at += 2;
            }
            burst = Some((at, bytes));
        }
        if let Some((stop, bytes)) = burst.take_if(|(stop, _)| *stop == r.pc) {
            let ram = &gb.cgb_palette_ram().0[..bytes.len()];
            assert_eq!(ram, &bytes[..], "burst ending at {stop:04X}");
            bursts += 1;
        }
        gb.step();
    }
    assert!(bursts >= 1000, "{bursts} bursts");
}

/// Warriors of Might and Magic in play: the status bar split (00:3202) runs
/// with the window enabled at WX=0, WY=0, and the window stays hidden: the
/// frame is the same as with the window moved off screen.
#[test]
#[ignore = "needs SLOPGB_GAME_LIBRARY; about 2700 frames"]
fn warriors_status_bar_hides_the_window() {
    let name = "Warriors of Might and Magic (USA) (En,Fr,De).gbc";
    let Some(rom) = load(name, 0xEF9F_5BEA) else {
        return;
    };
    let mut gb = GameBoy::new(Model::Cgb, rom).unwrap();
    run(&mut gb, 600);
    for (b, then) in [
        (Button::Start, 200),
        (Button::Start, 300),
        (Button::A, 300),
        (Button::Start, 300),
        (Button::A, 300),
        (Button::A, 300),
        (Button::A, 300),
    ] {
        tap(&mut gb, b, then);
    }
    assert!(run_until_pc(&mut gb, 0x3206, 2), "no status bar split");
    let regs = [0xFF40, 0xFF4A, 0xFF4B].map(|a| gb.debug_read(a));
    assert_eq!(regs, [0xED, 0x00, 0x00], "LCDC, WY, WX at the split");
    let state = gb.save_state();
    run(&mut gb, 3);
    let shown = gb.frame().to_vec();
    gb.load_state(&state).unwrap();
    // The VBlank code (00:086A) reloads WX from $C7E8.
    gb.debug_write(0xC7E8, 167);
    gb.debug_write(0xFF4B, 167);
    run(&mut gb, 3);
    let bar = 121 * SCREEN_W..;
    assert_eq!(&gb.frame()[bar.clone()], &shown[bar]);
}
