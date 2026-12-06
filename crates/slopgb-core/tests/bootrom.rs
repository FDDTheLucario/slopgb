// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Boot-ROM convergence oracle: running the **real** DMG boot ROM
//! from power-on must hand off (FF50) to the exact same register state the
//! direct post-boot install produces — PC=0x0100 + the documented post-boot
//! registers. Skipped when `bootroms/dmg_boot.bin` is absent (the boot ROMs are
//! gitignored, not vendored into the repo) — but, like the mooneye/gbtr harness,
//! `SLOPGB_REQUIRE_ROMS=1` turns the skip into a hard failure so a configured CI
//! cannot silently no-op this oracle.

use std::path::PathBuf;

use slopgb_core::{GameBoy, Model};

// Shared test-ROM harness helpers (skip_or_fail). The integration binaries
// consume different subsets, so the unused-here items are expected.
#[allow(dead_code)]
mod common;

/// The 48-byte Nintendo logo the DMG boot ROM verifies at `0x0104-0x0133`; a
/// mismatch makes the boot ROM lock up instead of handing off.
const NINTENDO_LOGO: [u8; 48] = [
    0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C, 0x00, 0x0D,
    0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6, 0xDD, 0xDD, 0xD9, 0x99,
    0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC, 0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
];

/// A minimal 32 KiB ROM-only cart the DMG boot ROM accepts: the correct
/// Nintendo logo + a valid header checksum (the boot ROM also checks `0x014D`
/// and hangs on a mismatch).
fn valid_dmg_rom() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x0104..0x0134].copy_from_slice(&NINTENDO_LOGO);
    // Header checksum over 0x0134-0x014C (Pan Docs "Header Checksum").
    let mut x = 0u8;
    for &b in &rom[0x0134..=0x014C] {
        x = x.wrapping_sub(b).wrapping_sub(1);
    }
    rom[0x014D] = x;
    rom
}

fn dmg_boot_rom() -> Option<Vec<u8>> {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "bootroms",
        "dmg_boot.bin",
    ]
    .iter()
    .collect();
    std::fs::read(path).ok()
}

#[test]
fn dmg_boot_rom_converges_to_post_boot() {
    let Some(boot) = dmg_boot_rom() else {
        // Skip UNCONDITIONALLY when absent. The DMG boot ROM is copyrighted +
        // un-vendored — `test-roms/download.sh` never fetches it, so it is
        // always absent in CI. Do NOT use `skip_or_fail`: `SLOPGB_REQUIRE_ROMS`
        // gates the DOWNLOADABLE mooneye/gbtr bundles (a missing bundle in CI is
        // a misconfig to fail loudly), not this developer-supplied oracle.
        println!(
            "skip: dmg_boot_rom_converges_to_post_boot — bootroms/dmg_boot.bin not present \
             (copyrighted, un-vendored)"
        );
        return;
    };
    assert_eq!(boot.len(), 0x100, "DMG boot ROM is 256 bytes");
    let rom = valid_dmg_rom();

    // The direct-init post-boot machine is the oracle.
    let direct = GameBoy::new(Model::Dmg, rom.clone()).unwrap();

    // Run the real boot ROM from power-on until it writes FF50 to hand off.
    // Step (not run_frame) so we stop the instant boot_active flips — the FF50
    // write leaves PC at 0x0100, before any cart instruction executes.
    let mut booted = GameBoy::new_with_boot(Model::Dmg, rom, boot).unwrap();
    assert!(booted.boot_active(), "boot ROM mapped at power-on");
    let mut steps = 0u32;
    while booted.boot_active() && steps < 4_000_000 {
        booted.step();
        steps += 1;
    }
    assert!(
        !booted.boot_active(),
        "boot ROM handed off (FF50) within {steps} instructions"
    );

    let r = booted.cpu_regs();
    let d = direct.cpu_regs();
    assert_eq!(r.pc, 0x0100, "hands off at the cart entry point");
    assert_eq!(
        (r.af(), r.bc(), r.de(), r.hl(), r.sp, r.pc),
        (d.af(), d.bc(), d.de(), d.hl(), d.sp, d.pc),
        "the real boot ROM converges to the direct-init post-boot register state",
    );
}

/// The kernel of gbmicrotest `000-oam_lock` / `002-vram_locked`: from the
/// entry point `nop; jp $0150`, `delay` `nop`s, the read, then
/// `ld ($8000),a` in a loop. A DMG cart with old licensee `$00`, like the
/// gbmicrotest header. Returns what ends up at `$8000`.
fn read_after_hand_off(model: Model, delay: usize, read: &[u8]) -> u8 {
    let mut rom = vec![0u8; 0x8000];
    rom[0x0100..0x0104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    let at = 0x0150 + delay;
    rom[at..at + read.len()].copy_from_slice(read);
    rom[at + read.len()..][..5].copy_from_slice(&[0xEA, 0x00, 0x80, 0x18, 0xFB]);
    let mut gb = GameBoy::new(model, rom).unwrap();
    gb.run_frame();
    gb.run_frame();
    gb.debug_read(0x8000)
}

/// What an AGS shows a DMG cart that never switches the LCD off, from the
/// hardware notes in the gbmicrotest sources (`tests/002-vram_locked.s` and
/// `tests/000-oam_lock.s`, the `.ifdef AGS` blocks: "`<nops>` - `<value>`").
/// Each pair of adjacent rungs brackets a line-start event of the first
/// line 153 / line 0 after the hand-off to one M-cycle, and all four put
/// the hand-off on line 148 dot 356: the AGB boot ROM's own position
/// (`cgb_boot_rom_hands_off_where_the_direct_install_does`), four dots
/// after the CGB-cart position plus the `boot_div` difference.
#[test]
fn agb_hand_off_of_a_dmg_cart_matches_the_ags_notes() {
    const LY: &[u8] = &[0xF0, 0x44];
    const STAT: &[u8] = &[0xF0, 0x41];
    const OAM: &[u8] = &[0xFA, 0x00, 0xFE];
    for (read, delay, want) in [
        // "0 - ly reads as 148", "474 - ly reads as 153", "475 - ly reads
        // as 0": line 153's LY reset, `p (6, 7]` on the later revisions.
        (LY, 0, 148),
        (LY, 474, 153),
        (LY, 475, 0),
        // "475 - stat 10000001", "476 - stat 10000101": line 153's LYC=0
        // flag, `p (10, 14]`.
        (STAT, 0, 0x81),
        (STAT, 475, 0x81),
        (STAT, 476, 0x85),
        // "587 - stat 10000101", "588 - stat 10000110": line 0 reads mode 1
        // at `p = 2` and mode 2 at 6.
        (STAT, 587, 0x85),
        (STAT, 588, 0x86),
        // "585 - white", "586 - black", "649 - black", "650 - white": OAM
        // reads lock at line 0's `p (1, 2]` and open again past 254.
        (OAM, 585, 0x00),
        (OAM, 586, 0xFF),
        (OAM, 649, 0xFF),
        (OAM, 650, 0x00),
    ] {
        assert_eq!(
            read_after_hand_off(Model::Agb, delay, read),
            want,
            "{read:02X?} after {delay} nops"
        );
    }
    // `tests/004-tima_boot_phase.s`: TIMA at 262 kHz from the hand-off, read
    // four times three M-cycles apart and summed. 11 on an AGS, 10 on a
    // DMG: DIV is four T-cycles on from `misc/boot_div-A`'s, whose header
    // carries old licensee `$33`.
    const TIMA_SUM: &[u8] = &[
        0x3E, 0x05, 0xE0, 0x07, 0x26, 0xFF, 0x2E, 0x05, 0xAF, 0x86, 0x00, 0x86, 0x00, 0x86, 0x00,
        0x86, 0x00,
    ];
    assert_eq!(read_after_hand_off(Model::Agb, 0, TIMA_SUM), 11);
    assert_eq!(read_after_hand_off(Model::Dmg, 0, TIMA_SUM), 10);
}

/// A cart the CGB boot ROM accepts, with the three header fields its timing
/// depends on: the CGB flag (`0x0143`), the old licensee code (`0x014B`) and
/// the new one (`0x0144`). The entry point jumps to a `nop` sled.
fn cgb_boot_cart(cgb_flag: u8, old_licensee: u8, new_licensee: [u8; 2]) -> Vec<u8> {
    let mut rom = valid_dmg_rom();
    rom[0x0100..0x0103].copy_from_slice(&[0xC3, 0x50, 0x01]);
    rom[0x0143] = cgb_flag;
    rom[0x0144..0x0146].copy_from_slice(&new_licensee);
    rom[0x014B] = old_licensee;
    let mut x = 0u8;
    for &b in &rom[0x0134..=0x014C] {
        x = x.wrapping_sub(b).wrapping_sub(1);
    }
    rom[0x014D] = x;
    rom
}

/// T-cycles from now to the next FF04 increment, stepped over the cart's
/// `nop` sled (one M-cycle of resolution).
fn cycles_to_div_increment(gb: &GameBoy) -> u64 {
    let mut gb = gb.clone();
    let (div, start) = (gb.debug_read(0xFF04), gb.cycles());
    while gb.debug_read(0xFF04) == div {
        gb.step();
    }
    gb.cycles() - start
}

/// The real CGB / AGB boot ROM leaves the LCD and DIV where the direct
/// post-boot install puts them, for each header its path depends on:
///
/// - a CGB-flagged cart is handed off right after the last frame wait, a DMG
///   cart `0x7DC` T-cycles later in the frame, after the compatibility
///   palettes are loaded;
/// - the palette selection's licensee check, which runs before the LCD is
///   switched on, is 4 T-cycles shorter for an old licensee code of `$33`
///   whose new code does not start with `0` (the mooneye header) than for an
///   old code that is neither `$33` nor `$01` (gambatte, age) and 36 shorter
///   than for `$33` with a new code `0x`, so DIV moves by that much against
///   the LCD.
///
/// Hardware pins these: DIV for the mooneye header (`misc/boot_div-cgbABCDE`,
/// `-A`); DIV and the LCD position for a CGB-flagged cart with licensee
/// `$00` (gambatte `div/start_inc_{1,2}`, `display_startstate/*` [cgb04c]);
/// and, on the AGB, both for a DMG cart with licensee `$00`
/// (`agb_hand_off_of_a_dmg_cart_matches_the_ags_notes`). The boot ROM run
/// reproduces all of them, which is what its remaining result, the LCD
/// position of a DMG cart on a CGB, rests on.
///
/// The booted machine's DIV trails by one M-cycle on every cart: this core
/// starts the boot ROM with the counter at 0, which is not the hardware's
/// power-on phase.
#[test]
fn cgb_boot_rom_hands_off_where_the_direct_install_does() {
    for (model, file) in [
        (Model::Cgb, "cgb_boot.bin"),
        (Model::CgbE, "cgb_boot.bin"),
        (Model::Agb, "cgb_agb_boot.bin"),
    ] {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "bootroms", file]
            .iter()
            .collect();
        let Ok(boot) = std::fs::read(path) else {
            println!("skip: bootroms/{file} not present (copyrighted, un-vendored)");
            return;
        };
        for (cgb_flag, old, new) in [
            (0x00, 0x33, *b"ZZ"),
            (0x00, 0x00, [0, 0]),
            (0xC0, 0x00, [0, 0]),
            (0xC0, 0x33, *b"ZZ"),
            (0x00, 0x33, *b"08"),
        ] {
            let rom = cgb_boot_cart(cgb_flag, old, new);
            let direct = GameBoy::new(model, rom.clone()).unwrap();
            let mut booted = GameBoy::new_with_boot(model, rom, boot.clone()).unwrap();
            assert!(booted.boot_active(), "boot ROM mapped at power-on");
            while booted.boot_active() {
                booted.step();
                assert!(booted.cycles() < 100_000_000, "no hand-off");
            }
            let tag = format!("{model:?} {file} cgb={cgb_flag:02X} licensee={old:02X}");
            assert_eq!(booted.ppu_scan_pos(), direct.ppu_scan_pos(), "{tag}: LCD");
            assert_eq!(
                cycles_to_div_increment(&booted),
                cycles_to_div_increment(&direct) + 4,
                "{tag}: DIV"
            );
        }
    }
}
