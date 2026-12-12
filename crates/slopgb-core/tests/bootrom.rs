// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Boot-ROM convergence oracle: running the **real** boot ROMs from power-on
//! must hand off (FF50) in the state the direct post-boot install produces.
//! Each test skips a boot ROM absent from `bootroms/` (gitignored, not
//! vendored into the repo).

use std::path::PathBuf;

use slopgb_core::{Button, GameBoy, Model, RamInit};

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
    fix_header_checksum(&mut rom);
    rom
}

/// `bootroms/<file>`, or `None` when absent. The boot ROMs are copyrighted and
/// un-vendored (`test-roms/download.sh` never fetches them), so their tests
/// skip unconditionally rather than through `skip_or_fail`:
/// `SLOPGB_REQUIRE_ROMS` gates the downloadable mooneye/gbtr bundles, not
/// this developer-supplied oracle.
fn boot_rom(file: &str) -> Option<Vec<u8>> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "bootroms", file]
        .iter()
        .collect();
    let boot = std::fs::read(path).ok();
    if boot.is_none() {
        println!("skip: bootroms/{file} not present (copyrighted, un-vendored)");
    }
    boot
}

/// Run `boot` from power-on over RAM filled with `$FF`, `held` pressed,
/// until it writes FF50. Step (not `run_frame`) so the run stops the instant
/// the boot ROM unmaps, with PC at 0x0100.
fn run_boot(model: Model, rom: &[u8], boot: &[u8], held: &[Button]) -> GameBoy {
    let mut gb = GameBoy::new_with_boot(model, rom.to_vec(), boot.to_vec()).unwrap();
    gb.init_ram(RamInit::Fill(0xFF));
    assert!(gb.boot_active(), "boot ROM mapped at power-on");
    for &b in held {
        gb.press(b);
    }
    while gb.boot_active() {
        gb.step();
        assert!(gb.cycles() < 100_000_000, "no hand-off");
    }
    for &b in held {
        gb.release(b);
    }
    gb
}

/// The post-boot install for `rom`, the memory the boot ROM leaves filled
/// with `$FF` as [`run_boot`] fills it: the two then agree byte for byte
/// only if the install writes exactly what the boot ROM writes.
fn direct_install(model: Model, rom: &[u8], held: &[Button]) -> GameBoy {
    let mut gb = GameBoy::new_holding(model, rom.to_vec(), held).unwrap();
    gb.init_ram(RamInit::Fill(0xFF));
    gb
}

/// HRAM, then every WRAM bank in order.
fn hram_wram(gb: &GameBoy) -> (Vec<u8>, Vec<u8>) {
    let hram = (0xFF80..0xFFFF).map(|a| gb.debug_read(a)).collect();
    let banks = if gb.model().is_cgb() { 8 } else { 2 };
    let wram = (0..banks)
        .flat_map(|bank| (0..0x1000).map(move |i| (bank, i)))
        .map(|(bank, i)| match bank {
            0 => gb.debug_read(0xC000 + i),
            _ => gb.debug_read_banked(bank, 0xD000 + i),
        })
        .collect();
    (hram, wram)
}

/// The DMG, MGB and SGB boot ROMs, run from power-on, hand off in the state
/// the direct post-boot install leaves: registers, LCD position, DIV, I/O
/// registers, VRAM, OAM, HRAM and WRAM, as the colour test does. Two parts
/// are left out: OBP0 / OBP1, which no boot ROM writes and Pan Docs calls
/// uninitialised (Power Up Sequence, hardware registers), and the DMG logo's
/// tile-map entries, which the install leaves out on purpose
/// (`docs/rederivation/boot-and-power-on-data.md`, de-bias item 17). The
/// stack bytes at FFFA-FFFD and, on the SGB, the header packets at
/// C000-C05F are the boot ROMs'. The SGB boot ROM does not check the logo,
/// so a cart with a foreign one hands off too. The SGB hand-off moves with
/// the header (`sgb_send_phase` in `interconnect.rs`): seeded headers cover
/// all eight phases. A checksum ending in 0 sets C and not H on the DMG.
#[test]
fn dmg_boot_rom_converges_to_post_boot() {
    let sgb_cart = |cgb_flag, letter| {
        let mut rom = cgb_boot_cart(cgb_flag, 0x33, *b"01", 0x58, letter);
        rom[0x0146] = 0x03;
        fix_header_checksum(&mut rom);
        rom
    };
    let mut foreign_logo = sgb_cart(0x00, b'Q');
    foreign_logo[0x0104..0x0134].fill(0x5A);
    fix_header_checksum(&mut foreign_logo);
    // Title byte $D7: header checksum $10.
    let mut low_nibble_0 = valid_dmg_rom();
    low_nibble_0[0x0134] = 0xD7;
    fix_header_checksum(&mut low_nibble_0);
    assert_eq!(low_nibble_0[0x014D], 0x10);
    for (model, file) in [
        (Model::Dmg0, "dmg0_boot.bin"),
        (Model::Dmg, "dmg_boot.bin"),
        (Model::Mgb, "mgb_boot.bin"),
        (Model::Sgb, "sgb_boot.bin"),
        (Model::Sgb2, "sgb2_boot.bin"),
    ] {
        let Some(boot) = boot_rom(file) else {
            continue;
        };
        assert_eq!(boot.len(), 0x100, "{file} is 256 bytes");
        let mut carts = vec![
            ("$00".to_owned(), valid_dmg_rom()),
            ("$33 SGB".to_owned(), sgb_cart(0x00, b'Q')),
            (
                "CGB $80".to_owned(),
                cgb_boot_cart(0x80, 0x01, [0, 0], 0xDB, 0),
            ),
            ("checksum $10".to_owned(), low_nibble_0.clone()),
        ];
        if model.is_sgb() {
            carts.push(("foreign logo".to_owned(), foreign_logo.clone()));
            carts.extend((0..16u8).map(|n| (format!("title {n}"), sgb_cart(0x00, b'A' + n))));
        }
        for (tag, rom) in carts {
            let booted = run_boot(model, &rom, &boot, &[]);
            let direct = direct_install(model, &rom, &[]);
            let (mut b, mut d) = (hand_off(&booted), hand_off(&direct));
            // This core starts the boot ROM with DIV at 0, one M-cycle behind
            // the hardware's power-on phase, so the booted counter trails by 4.
            b.div = b.div.wrapping_add(4);
            for h in [&mut b, &mut d] {
                h.io.retain(|&(a, _)| !matches!(a, 0xFF48 | 0xFF49));
                h.vram.truncate(0x2000); // one VRAM bank
                h.vram[0x1904..0x1930].fill(0);
            }
            let diffs = hand_off_diff(&b, &d);
            assert!(diffs.is_empty(), "{file} {tag}: {}", diffs.join(", "));
        }
    }
}

/// The first byte at which `a` and `b` differ, as `name[i] a / b`.
fn first_diff(name: &str, a: &[u8], b: &[u8]) -> Option<String> {
    let i = a.iter().zip(b).position(|(x, y)| x != y)?;
    Some(format!("{name}[{i:#X}] {:02X} / {:02X}", a[i], b[i]))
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
/// (`cgb_boot_rom_hands_off_like_the_direct_install`), four dots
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

/// Recompute the header checksum `0x014D` over `0x0134-0x014C` (Pan Docs
/// "Header Checksum"); the boot ROMs hang on a mismatch.
fn fix_header_checksum(rom: &mut [u8]) {
    let mut x = 0u8;
    for &b in &rom[0x0134..=0x014C] {
        x = x.wrapping_sub(b).wrapping_sub(1);
    }
    rom[0x014D] = x;
}

/// A cart the CGB boot ROM accepts, with the header fields its palette
/// choice reads: the CGB flag (`0x0143`), the old and new licensee codes
/// (`0x014B`, `0x0144`) and a title whose 16 bytes (`0x0134-0x0143`, the
/// CGB flag included) sum to `checksum` with `letter` fourth. The entry
/// point jumps to a `nop` sled.
fn cgb_boot_cart(cgb_flag: u8, old: u8, new: [u8; 2], checksum: u8, letter: u8) -> Vec<u8> {
    let mut rom = valid_dmg_rom();
    rom[0x0100..0x0103].copy_from_slice(&[0xC3, 0x50, 0x01]);
    rom[0x0137] = letter;
    rom[0x0143] = cgb_flag;
    rom[0x0134] = checksum.wrapping_sub(letter).wrapping_sub(cgb_flag);
    rom[0x0144..0x0146].copy_from_slice(&new);
    rom[0x014B] = old;
    fix_header_checksum(&mut rom);
    rom
}

/// The internal DIV counter to one M-cycle: FF04 and the T-cycles to its
/// next increment, stepped over a `nop` sled written to WRAM.
fn div_counter(gb: &GameBoy) -> u16 {
    let mut gb = gb.clone();
    for addr in 0xC000..0xC100 {
        gb.debug_write(addr, 0x00);
    }
    gb.debug_set_pc(0xC000);
    let (div, start) = (gb.debug_read(0xFF04), gb.cycles());
    while gb.debug_read(0xFF04) == div {
        gb.step();
    }
    (u16::from(div) << 8) | (256 - (gb.cycles() - start)) as u16
}

/// What the boot ROM leaves that the post-boot install models.
#[derive(Debug, PartialEq)]
struct HandOff {
    regs: [u16; 6],
    lcd: (u8, u16),
    div: u16,
    io: Vec<(u16, u8)>,
    vram: Vec<u8>,
    oam: Vec<u8>,
    palettes: Vec<u8>,
    hram: Vec<u8>,
    wram: Vec<u8>,
}

fn hand_off(gb: &GameBoy) -> HandOff {
    let r = gb.cpu_regs();
    let (bg, obj) = gb.cgb_palette_ram();
    let (hram, wram) = hram_wram(gb);
    HandOff {
        hram,
        wram,
        regs: [r.af(), r.bc(), r.de(), r.hl(), r.sp, r.pc],
        lcd: gb.ppu_scan_pos(),
        div: div_counter(gb),
        io: (0xFF00..0xFF80)
            .filter(|&a| a != 0xFF04)
            .map(|a| (a, gb.debug_read(a)))
            .collect(),
        vram: gb.vram().to_vec(),
        oam: gb.oam().to_vec(),
        palettes: [&bg[..], &obj[..]].concat(),
    }
}

/// The fields of two hand-offs that differ, each with its first mismatch.
fn hand_off_diff(booted: &HandOff, direct: &HandOff) -> Vec<String> {
    let mut out = Vec::new();
    if booted.regs != direct.regs {
        out.push(format!("regs {:04X?} / {:04X?}", booted.regs, direct.regs));
    }
    if booted.lcd != direct.lcd {
        out.push(format!("LCD {:?} / {:?}", booted.lcd, direct.lcd));
    }
    if booted.div != direct.div {
        out.push(format!("DIV {:04X} / {:04X}", booted.div, direct.div));
    }
    for (b, d) in booted.io.iter().zip(&direct.io) {
        if b != d {
            out.push(format!("{:04X}: {:02X} / {:02X}", b.0, b.1, d.1));
        }
    }
    for (name, b, d) in [
        ("VRAM", &booted.vram, &direct.vram),
        ("OAM", &booted.oam, &direct.oam),
        ("palette RAM", &booted.palettes, &direct.palettes),
        ("HRAM", &booted.hram, &direct.hram),
        ("WRAM", &booted.wram, &direct.wram),
    ] {
        out.extend(first_diff(name, b, d));
    }
    out
}

/// One cart for the side-by-side run, and the buttons held through boot.
struct Case {
    tag: String,
    rom: Vec<u8>,
    held: Vec<Button>,
}

fn case(
    tag: &str,
    cgb_flag: u8,
    old: u8,
    new: [u8; 2],
    sum: u8,
    letter: u8,
    held: &[Button],
) -> Case {
    Case {
        tag: tag.to_owned(),
        rom: cgb_boot_cart(cgb_flag, old, new, sum, letter),
        held: held.to_vec(),
    }
}

/// A cart down each path of the boot ROM's palette choice and of its
/// hand-off: the licensee check's four exits, the checksum search (a hit,
/// the last direct entry, a miss), the fourth-letter search (rows 0 and 2,
/// a miss after two and after three rows), the two checksums that also get
/// the logo tile map ($58 first in the compare, $43 second), checksums whose
/// AGB `inc b` sets Z and H, a matched and an unmatched held combination, and
/// CGB-flagged carts, which run the choice but install nothing.
fn branch_cases() -> Vec<Case> {
    use Button::{A, B, Down, Start, Up};
    const NO: [u8; 2] = [0, 0];
    vec![
        case("$33 ZZ (mooneye)", 0x00, 0x33, *b"ZZ", 0x10, 0, &[]),
        case("$00", 0x00, 0x00, NO, 0x10, 0, &[]),
        case("$33 08", 0x00, 0x33, *b"08", 0x10, 0, &[]),
        case("$01, $02 not listed", 0x00, 0x01, NO, 0x02, 0, &[]),
        case("$33 01, $02 not listed", 0x00, 0x33, *b"01", 0x02, 0, &[]),
        case("$01, $58 (entry 12)", 0x00, 0x01, NO, 0x58, 0, &[]),
        case("$01, $43 (entry 42)", 0x00, 0x01, NO, 0x43, 0, &[]),
        case("$01, $FF (entry 30)", 0x00, 0x01, NO, 0xFF, 0, &[]),
        case("$01, $3F (entry 63)", 0x00, 0x01, NO, 0x3F, 0, &[]),
        case("$01, $6B (entry 64)", 0x00, 0x01, NO, 0x6B, 0, &[]),
        case(
            "$01, $B3 B (entry 65 row 0)",
            0x00,
            0x01,
            NO,
            0xB3,
            b'B',
            &[],
        ),
        case(
            "$01, $B3 R (entry 65 row 2)",
            0x00,
            0x01,
            NO,
            0xB3,
            b'R',
            &[],
        ),
        case(
            "$01, $B3 ! (entry 65, none)",
            0x00,
            0x01,
            NO,
            0xB3,
            b'!',
            &[],
        ),
        case(
            "$01, $F4 space (entry 78 row 1)",
            0x00,
            0x01,
            NO,
            0xF4,
            b' ',
            &[],
        ),
        case(
            "$01, $F4 ! (entry 78, none)",
            0x00,
            0x01,
            NO,
            0xF4,
            b'!',
            &[],
        ),
        case("$00, Up+A held", 0x00, 0x00, NO, 0x10, 0, &[Up, A]),
        case("$01 $58, Down+B held", 0x00, 0x01, NO, 0x58, 0, &[Down, B]),
        case("$00, Up+Start held", 0x00, 0x00, NO, 0x10, 0, &[Up, Start]),
        case("CGB $80, $01 $DB (entry 5)", 0x80, 0x01, NO, 0xDB, 0, &[]),
        case("CGB $C0, $01 $02 not listed", 0xC0, 0x01, NO, 0x02, 0, &[]),
        case("CGB $C0, $00", 0xC0, 0x00, NO, 0x10, 0, &[]),
        case("CGB $C0, $33 ZZ", 0xC0, 0x33, *b"ZZ", 0x10, 0, &[]),
        case("CGB $C0, Up held", 0xC0, 0x00, NO, 0x10, 0, &[Up]),
        foreign_logo_half(case("$00, foreign logo half", 0x00, 0x00, NO, 0x10, 0, &[])),
        foreign_logo_half(case(
            "CGB $C0, foreign logo half",
            0xC0,
            0x00,
            NO,
            0x10,
            0,
            &[],
        )),
    ]
}

/// `case` with the lower half of its logo (`0x011C-0x0133`) replaced: the
/// CGB / AGB boot ROM checks only the upper half and copies all 48 bytes to
/// HRAM.
fn foreign_logo_half(mut case: Case) -> Case {
    case.rom[0x011C..0x0134].fill(0xA5);
    fix_header_checksum(&mut case.rom);
    case
}

/// Every palette ID the boot ROM can pick, read off its own tables: each
/// checksum entry ($06C7), each fourth letter of the ambiguous entries 65-78
/// ($0716, rows of 14), and each of the twelve held combinations.
fn every_palette_case(boot: &[u8]) -> Vec<Case> {
    use Button::{A, B, Down, Left, Right, Up};
    let (sums, letters) = (&boot[0x06C7..0x0716], &boot[0x0716..0x0733]);
    let mut cases = Vec::new();
    for (entry, &sum) in sums.iter().enumerate() {
        let rows: Vec<u8> = if entry < 65 {
            vec![0]
        } else {
            letters
                .iter()
                .skip(entry - 65)
                .step_by(14)
                .copied()
                .collect()
        };
        for letter in rows {
            let tag = format!("$01, entry {entry} letter {letter:02X}");
            cases.push(case(&tag, 0x00, 0x01, [0, 0], sum, letter, &[]));
        }
    }
    for dir in [Up, Left, Down, Right] {
        for held in [vec![dir], vec![dir, A], vec![dir, B]] {
            let tag = format!("$00, {held:?} held");
            cases.push(case(&tag, 0x00, 0x00, [0, 0], 0x10, 0, &held));
        }
    }
    cases
}

/// Run `case` through `boot` from power-on and through the post-boot
/// install; the differences between the two hand-offs.
fn compare_hand_off(model: Model, boot: &[u8], case: &Case) -> Vec<String> {
    let booted = run_boot(model, &case.rom, boot, &case.held);
    let direct = direct_install(model, &case.rom, &case.held);
    let mut b = hand_off(&booted);
    // This core starts the boot ROM with DIV at 0, one M-cycle behind the
    // hardware's power-on phase, so the booted counter trails by 4.
    b.div = b.div.wrapping_add(4);
    hand_off_diff(&b, &hand_off(&direct))
}

/// The real CGB / AGB boot ROM, run from power-on, hands each cart off in
/// the state the post-boot install leaves: registers, LCD position, DIV,
/// I/O registers, VRAM, OAM, palette RAM, HRAM (the logo copy and the
/// stack) and WRAM (bank 2, its scratch). Every path of its palette choice
/// is covered on each model, and every palette ID on the CGB.
///
/// Hardware pins part of what the boot ROM run reproduces: DIV for the
/// mooneye header (`misc/boot_div-cgbABCDE`, `-A`), DIV and the LCD position
/// for a CGB-flagged cart with licensee `$00` (gambatte
/// `div/start_inc_{1,2}`, `display_startstate/*` [cgb04c]), on the AGB both
/// for a DMG cart with licensee `$00`
/// (`agb_hand_off_of_a_dmg_cart_matches_the_ags_notes`), and the
/// compatibility palettes' BCPS/OCPS/OPRI (`misc/boot_hwio-C`). The rest
/// rests on the boot ROM's own code and this core's CPU timing.
#[test]
fn cgb_boot_rom_hands_off_like_the_direct_install() {
    let mut jobs = Vec::new();
    for (model, file) in [
        (Model::Cgb, "cgb_boot.bin"),
        (Model::CgbE, "cgbE_boot.bin"),
        (Model::Agb, "cgb_agb_boot.bin"),
    ] {
        let Some(boot) = boot_rom(file) else {
            return;
        };
        let mut cases = branch_cases();
        if model == Model::Cgb {
            cases.extend(every_palette_case(&boot));
        }
        jobs.extend(cases.into_iter().map(|c| (model, boot.clone(), c)));
    }
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    let failures: Vec<String> = std::thread::scope(|s| {
        let chunks: Vec<_> = jobs
            .chunks(jobs.len().div_ceil(workers))
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .iter()
                        .flat_map(|(model, boot, case)| {
                            compare_hand_off(*model, boot, case)
                                .into_iter()
                                .map(move |d| format!("{model:?} {}: {d}", case.tag))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        chunks.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
