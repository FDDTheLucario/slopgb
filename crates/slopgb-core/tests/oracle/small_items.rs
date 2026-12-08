// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The small-items plan's differentials (`docs/rederivation/small-items.md`,
//! Acceptance): its ROM families, a serial fuzzer and an OAM-bug fuzzer.

use super::*;

/// The ROM families the plan names: the serial port, the OAM bug, and the
/// mapper detections (relative to the game-boy-test-roms collection).
fn corpus(root: &Path) -> Vec<PathBuf> {
    let mut roms = Vec::new();
    for dir in [
        "gambatte/serial",
        "blargg/oam_bug/rom_singles",
        "age-test-roms/oam",
    ] {
        let mut found: Vec<PathBuf> = std::fs::read_dir(root.join(dir))
            .unwrap_or_else(|e| panic!("{dir}: {e}"))
            .map(|e| e.expect("a directory entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "gb" || x == "gbc"))
            .collect();
        found.sort();
        roms.extend(found);
    }
    for rom in [
        "mooneye-test-suite/acceptance/serial/boot_sclk_align-dmgABCmgb.gb",
        "mooneye-test-suite/emulator-only/mbc1/multicart_rom_8Mb.gb",
        "mooneye-test-suite/emulator-only/mbc1/rom_8Mb.gb",
        "mbc3-tester/mbc3-tester.gb",
    ] {
        roms.push(root.join(rom));
    }
    roms
}

#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_small_items_corpus() {
    let Some(root) = corpus_root() else { return };
    // The models these ROMs are verified on (dmg08, cgb04c); the fuzzers
    // below run on all eight. All eight here take about 30 minutes.
    check_models(corpus(&root).iter(), &["dmg", "cgb"], compare);
}

/// SB, SC and DIV writes at random M-cycles; SC's random bit 1 gives both
/// clock rates in CGB mode.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_serial_fuzz() {
    let roms = write_roms("serial", |seed| {
        fuzz_rom(seed, &[0x01, 0x02, 0x02, 0x04], 200)
    });
    check_all(roms.iter(), compare);
    let _ = std::fs::remove_dir_all(roms[0].parent().expect("the fuzz dir"));
}

/// Every instruction kind that puts BC, DE, HL or SP on the address bus
/// (Pan Docs "OAM Corruption Bug", Affected Operations) with a random
/// $FExx value, at random M-cycles of the frame, over a patterned OAM.
#[test]
#[ignore = "needs SLOPGB_ORACLE=<obs_trace binary>"]
fn oracle_oam_bug_fuzz() {
    let roms = write_roms("oam-bug", |seed| oam_bug_rom(seed, 300));
    check_all(roms.iter(), compare);
    let _ = std::fs::remove_dir_all(roms[0].parent().expect("the fuzz dir"));
}

fn write_roms(name: &str, rom: impl Fn(u64) -> Vec<u8>) -> Vec<PathBuf> {
    let dir = std::env::temp_dir().join(format!("slopgb-oracle-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the fuzz ROM dir");
    (0..8)
        .map(|seed| {
            let path = dir.join(format!("{name}_seed{seed}.gbc"));
            std::fs::write(&path, rom(seed)).expect("write a fuzz ROM");
            path
        })
        .collect()
}

/// `ld sp,$DFF0 ; jp hl`: where the CALL and RST cases land, back to the
/// address the case left in HL with a sane stack.
const RESTORE: [u8; 4] = [0x31, 0xF0, 0xDF, 0xE9];

/// The OAM-bug fuzz ROM: LCD off at VBlank, OAM filled with a pattern, LCD
/// on, then `cases` random accesses after random delays.
fn oam_bug_rom(seed: u64, cases: usize) -> Vec<u8> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 3);
    let mut p = vec![
        0xF3, 0x31, 0xF0, 0xDF, // di ; ld sp,$DFF0
        0xF0, 0x44, 0xFE, 0x90, 0x20, 0xFA, // wait for LY 144
        0xAF, 0xE0, 0x40, // LCD off
        0x21, 0x00, 0xFE, 0x0E, 0x00, // ld hl,$FE00 ; ld c,0
        // fill: OAM[c] = (swap(c) ^ $5B) + c
        0x79, 0xCB, 0x37, 0xEE, 0x5B, 0x81, 0x22, 0x0C, 0x79, 0xFE, 0xA0, 0x20, 0xF4, 0x3E, 0x91,
        0xE0, 0x40, // LCD on
    ];
    for _ in 0..cases {
        let delay = rng_below(&mut rng, 256) as u8;
        p.extend([0x06, delay, 0x05, 0x20, 0xFD]); // ld b,n ; dec b ; jr nz,-3
        p.extend(std::iter::repeat_n(0x00, rng_below(&mut rng, 4) as usize));
        let lo = rng_below(&mut rng, 256) as u8;
        let ret = |p: &Vec<u8>, len: usize| (0x150 + p.len() + len) as u16;
        match rng_below(&mut rng, 14) {
            0 => p.extend([0x01, lo, 0xFE, 0x03]), // ld bc ; inc bc
            1 => p.extend([0x11, lo, 0xFE, 0x1B]), // ld de ; dec de
            2 => p.extend([0x21, lo, 0xFE, 0x23]), // ld hl ; inc hl
            3 => p.extend([0x21, lo, 0xFE, 0x2A]), // ld a,(hl+)
            4 => p.extend([0x21, lo, 0xFE, 0x3A]), // ld a,(hl-)
            5 => p.extend([0x21, lo, 0xFE, 0x22]), // ld (hl+),a
            6 => p.extend([0x21, lo, 0xFE, 0x32]), // ld (hl-),a
            7 => p.extend([0x31, lo, 0xFE, 0xC5, 0x31, 0xF0, 0xDF]), // push bc
            8 => p.extend([0x31, lo, 0xFE, 0xC1, 0x31, 0xF0, 0xDF]), // pop bc
            9 => {
                // ld hl,ret ; ld sp,$FExx ; call $0010
                let [rl, rh] = ret(&p, 9).to_le_bytes();
                p.extend([0x21, rl, rh, 0x31, lo, 0xFE, 0xCD, 0x10, 0x00]);
            }
            10 => {
                // ld hl,ret ; ld sp,$FExx ; rst $08
                let [rl, rh] = ret(&p, 7).to_le_bytes();
                p.extend([0x21, rl, rh, 0x31, lo, 0xFE, 0xCF]);
            }
            11 => p.extend([0x21, lo, 0xFE, 0xF9, 0x31, 0xF0, 0xDF]), // ld sp,hl
            12 => p.extend([0x21, lo, 0xFE, 0x7E]),                   // ld a,(hl)
            _ => p.extend([0x21, lo, 0xFE, 0x77]),                    // ld (hl),a
        }
    }
    p.extend([0x18, 0xFE]); // jr -2
    let mut rom = vec![0; 0x8000];
    rom[0x08..0x0C].copy_from_slice(&RESTORE);
    rom[0x10..0x14].copy_from_slice(&RESTORE);
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // nop ; jp $0150
    rom[0x150..0x150 + p.len()].copy_from_slice(&p);
    rom
}
