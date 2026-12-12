// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — boot tests (split for file size).

use super::*;

/// The boot ROM leaves its logo graphics in VRAM at hand-off: the
/// header logo decompressed into tiles $01-$18 (even bytes — one
/// bitplane) and the (R) trademark tile at $19 (the expected bytes below
/// are a hardware VRAM dump's prefix for the standard Nintendo logo); the
/// DMG family's two logo tile-map rows are left clear (see
/// `install_boot_logo_vram`). mealybug m3_scx_low_3_bits renders the
/// leftover (R) tile.
#[test]
fn post_boot_vram_boot_logo_leftovers() {
    // The fixed logo applies regardless of the cart header (the boot
    // ROM locks up on a mismatch, so hardware VRAM only ever holds
    // the canonical image; gambatte's test carts have no header logo
    // and their references still show it).
    for model in [Model::Dmg, Model::Cgb] {
        let mut b = ic(model);
        b.apply_post_boot_state();
        // $CE -> F0 F0 FC FC, $ED -> FC FC F3 F3 (even bytes).
        for (off, want) in [
            (0x00u16, 0xF0u8),
            (0x02, 0xF0),
            (0x04, 0xFC),
            (0x06, 0xFC),
            (0x08, 0xFC),
            (0x0A, 0xFC),
            (0x0C, 0xF3),
            (0x0E, 0xF3),
            // $66 -> 3C 3C 3C 3C twice.
            (0x10, 0x3C),
            (0x16, 0x3C),
            (0x18, 0x3C),
            (0x1E, 0x3C),
        ] {
            assert_eq!(
                b.ppu().vram_read_raw(0x8010 + off),
                want,
                "{model:?} +{off:#x}"
            );
        }
        assert_eq!(b.ppu().vram_read_raw(0x8011), 0, "high bitplane untouched");
        // (R) trademark tile $19.
        assert_eq!(b.ppu().vram_read_raw(0x8190), 0x3C, "{model:?}");
        assert_eq!(b.ppu().vram_read_raw(0x8192), 0x42, "{model:?}");
        assert_eq!(b.ppu().vram_read_raw(0x8194), 0xB9, "{model:?}");
        assert_eq!(b.ppu().vram_read_raw(0x819E), 0x3C, "{model:?}");
        // The logo tile-map rows are deliberately not installed
        // (see install_boot_logo_vram): the pinned gambatte
        // reference PNGs encode a cleared map.
        assert_eq!(b.ppu().vram_read_raw(0x9904), 0x00, "{model:?}");
        assert_eq!(b.ppu().vram_read_raw(0x9910), 0x00, "{model:?}");
    }
}

/// The DMG0 boot ROM has no ® (Pan Docs, Power Up Sequence: "The DMG0 boot
/// ROM also lacks the ® symbol next to the Nintendo logo"), so tile $19 keeps
/// the cleared VRAM while the logo tiles are there as on the other models.
/// No test ROM reads tile $19 on a DMG0.
#[test]
fn dmg0_boot_rom_leaves_no_trademark_tile() {
    let mut b = ic(Model::Dmg0);
    b.apply_post_boot_state();
    assert_eq!(b.ppu().vram_read_raw(0x8010), 0xF0, "logo tile $01");
    for addr in 0x8190..0x81A0 {
        assert_eq!(b.ppu().vram_read_raw(addr), 0, "{addr:#06X}");
    }
}

/// The CGB boot ROM hands a CGB-flagged cart off 0x7DC T-cycles
/// earlier than a DMG cart (the DMG-compat palette tail), shifting
/// DIV and the LCD phase together: DIV $1E9C pinned by gambatte
/// div/start_inc_1/2 (FF04 reads $1E at +96 T immediately before
/// the increment to $1F00) and tima/tc00_start_1/2 (first TIMA
/// increment, DIV bit-9 edge, exactly between rounds at +356), LY
/// $90 by display_startstate ly/stat. A DMG cart is 0x7DC dots
/// further on (line 148 dot 352, still in the pandocs#426 LY
/// window); with the mooneye header's licensee `$33`, whose check
/// is 4 T-cycles shorter than licensee `$00`'s, its DIV is mooneye
/// misc/boot_div-cgbABCDE's $2674. The frame sequencer has counted DIV
/// bit 12's falls since the boot ROM's NR52 write at DIV < $2000, so it
/// stands at DIV's top three bits: step 0 for a CGB cart (gambatte
/// `sound/ch2_init_env_counter_timing_1..4`), 1 for a DMG cart.
#[test]
fn post_boot_cgb_cart_hands_off_earlier_than_dmg_cart() {
    let header = |cgb: u8, old_licensee: u8| {
        let mut rom = vec![0u8; 0x8000];
        (rom[0x143], rom[0x14B]) = (cgb, old_licensee);
        let mut ic = Interconnect::new(Model::Cgb, Cartridge::from_bytes(rom).unwrap());
        ic.apply_post_boot_state();
        (ic.timer.div_counter(), ic.ppu.scan_pos(), ic.apu.div_step())
    };
    assert_eq!(header(0x00, 0x33), (0x2674, (148, 352), 1));
    assert_eq!(header(0x00, 0x00), (0x2678, (148, 352), 1));
    assert_eq!(header(0xC0, 0x33), (0x1E98, (144, 164), 0));
    assert_eq!(header(0xC0, 0x00), (0x1E9C, (144, 164), 0));

    let mut cgb_cart = ic_cgb_mode();
    cgb_cart.apply_post_boot_state();
    let div = cgb_cart.timer.div_counter();
    assert_eq!(div, 0x1E9C);
    // div/start_inc oracle: the read 24 M-cycles in.
    assert_eq!((div + 96) >> 8, 0x1E, "round 1 high byte");
    assert!(
        (div + 96) & 0xFF >= 0xFC,
        "immediately before the increment"
    );
    assert_eq!((div + 100) >> 8, 0x1F, "round 2 high byte");
    // tc00_start oracle: bit-9 falling edge between the rounds.
    assert_eq!((div + 356) % 0x400, 0);
    assert_eq!(cgb_cart.read(0xFF44), 144);
}

#[test]
fn post_boot_io_dmg() {
    let mut b = booted(Model::Dmg);
    assert_eq!(b.read(0xFF00), 0xCF);
    assert_eq!(b.read(0xFF02), 0x7E);
    assert_eq!(b.read(0xFF0F), 0xE1);
    assert_eq!(b.read(0xFF26), 0xF1, "channel 1 beep still on");
    assert_eq!(b.read(0xFF11), 0xBF);
    assert_eq!(b.read(0xFF12), 0xF3);
    assert_eq!(b.read(0xFF24), 0x77);
    assert_eq!(b.read(0xFF25), 0xF3);
    assert_eq!(b.read(0xFF40), 0x91);
    assert_eq!(b.read(0xFF47), 0xFC);
    assert_eq!(b.read(0xFF46), 0xFF);
    assert_eq!(b.read(0xFFFF), 0x00);
}

#[test]
fn post_boot_io_sgb() {
    let mut b = booted(Model::Sgb);
    assert_eq!(b.read(0xFF00), 0xFF, "P1 columns deselected on SGB");
    assert_eq!(b.read(0xFF26), 0xF0, "no boot beep on SGB");
}

#[test]
fn post_boot_io_cgb_dmg_cart() {
    let mut b = booted(Model::Cgb);
    assert_eq!(b.read(0xFF00), 0xFF);
    assert_eq!(b.read(0xFF02), 0x7E, "fast-clock bit absent in DMG mode");
    assert_eq!(b.read(0xFF26), 0xF1);
    assert_eq!(b.read(0xFF46), 0x00);
    assert_eq!(b.read(0xFF4D), 0xFF);
    assert_eq!(b.read(0xFF4F), 0xFE);
    assert_eq!(b.read(0xFF55), 0xFF);
    assert_eq!(b.read(0xFF68), 0xC8, "BCPS boot leftover");
    assert_eq!(b.read(0xFF69), 0xFF, "BCPD unreadable in DMG mode");
    assert_eq!(b.read(0xFF6A), 0xD0, "OCPS boot leftover");
    assert_eq!(b.read(0xFF6C), 0xFF, "OPRI = DMG-style priority");
    assert_eq!(b.read(0xFF70), 0xFF);
    assert_eq!(b.read(0xFF74), 0xFF);
    assert_eq!(b.read(0xFF75), 0x8F);
}

/// For DMG carts whose licensee is not Nintendo (no title-hash lookup),
/// the CGB boot ROM installs the *default* compatibility palette
/// combination — BG palette 0 = $7FFF/$1BEF/$6180/$0000, OBJ palettes 0
/// and 1 = $7FFF/$421F/$1CF2/$0000 (Pan Docs "Compatibility palettes";
/// the boot ROM's default combination OBJ0=4, OBJ1=4, BG=29). Pins that the BG table differs from the OBJ table and that
/// *both* OBJ slots receive it.
#[test]
fn post_boot_cgb_compat_palettes_are_boot_defaults() {
    fn le_bytes(table: [u16; 4]) -> [u8; 8] {
        let mut out = [0u8; 8];
        for (i, c) in table.into_iter().enumerate() {
            [out[2 * i], out[2 * i + 1]] = c.to_le_bytes();
        }
        out
    }
    for model in [Model::Cgb, Model::Agb] {
        let b = booted(model);
        let (bg, obj) = b.ppu.palette_ram();
        assert_eq!(
            bg[..8],
            le_bytes([0x7FFF, 0x1BEF, 0x6180, 0x0000]),
            "{model:?} BG palette 0"
        );
        let obj_table = le_bytes([0x7FFF, 0x421F, 0x1CF2, 0x0000]);
        assert_eq!(obj[..8], obj_table, "{model:?} OBJ palette 0");
        assert_eq!(obj[8..16], obj_table, "{model:?} OBJ palette 1");
    }
}

#[test]
fn post_boot_io_cgb_mode_cart() {
    let mut rom = test_rom();
    rom[0x143] = 0x80;
    let mut b = Interconnect::new(Model::Cgb, Cartridge::from_bytes(rom).unwrap());
    b.apply_post_boot_state();
    assert_eq!(b.read(0xFF4D), 0x7E);
    assert_eq!(b.read(0xFF02), 0x7C, "CGB-mode SC has the fast-clock bit");
    assert_eq!(b.read(0xFF6C), 0xFE, "OPRI = OAM index priority");
    assert_eq!(b.read(0xFF70), 0xF8);
    assert_eq!(b.read(0xFF56), 0x3E, "RP idle, not receiving");
}

/// RP reads $3E on every CGB-mode model, CPU CGB E and the AGB included
/// (Pan Docs "Power Up Sequence" names no revision split).
#[test]
fn rp_reads_3e_on_every_cgb_revision() {
    for model in [Model::Cgb, Model::CgbE, Model::Agb] {
        let mut rom = test_rom();
        rom[0x143] = 0x80;
        let mut b = Interconnect::new(model, Cartridge::from_bytes(rom).unwrap());
        b.apply_post_boot_state();
        assert_eq!(b.read(0xFF56), 0x3E, "{model:?}: RP idle, not receiving");
    }
}

/// Replicate acceptance/boot_div-dmgABCmgb: DIV reads at M-cycles 14,
/// 78, 141, 205, 269 and 334 after hand-off observe AC AD AD AE AF B1.
#[test]
fn post_boot_div_phase_dmg() {
    let mut b = booted(Model::Dmg);
    let mut cycle = 0u32;
    let mut read_at = |b: &mut Interconnect, m: u32| {
        while cycle + 1 < m {
            b.tick();
            cycle += 1;
        }
        cycle += 1;
        b.read(0xFF04)
    };
    let got = [14, 78, 141, 205, 269, 334].map(|m| read_at(&mut b, m));
    assert_eq!(got, [0xAC, 0xAD, 0xAD, 0xAE, 0xAF, 0xB1]);
}

/// SGB DIV depends on the header through the send phase: an all-zero
/// header yields 731 zero bits in the transferred packets, phase
/// (731 + 4) mod 8 = 7 (`sgb_send_phase`) -> DIV base + 4*7.
#[test]
fn post_boot_div_sgb_header_dependence() {
    let mut b = booted(Model::Sgb);
    // test_rom() header region 0x104-0x14F is all zeros: payload zeros =
    // 6 * 15 * 8 = 720, command bytes F1/F3/F5/F7/F9/FB add 11.
    assert_eq!(sgb_header_zero_bits(b.cartridge()), 731);
    assert_eq!(sgb_send_phase(b.cartridge()), 7);
    // div = 0xD840 + 4 * 7 = 0xD85C; the first read observes +4.
    assert_eq!(b.read(0xFF04), 0xD8);
}

/// Replicate the LY/STAT bytes of boot_hwio-dmgABCmgb: STAT read at
/// M-cycle 1139 is $80 (mode 0, line 9), LY read at 1190 is $0A.
#[test]
fn post_boot_lcd_phase_dmg() {
    let mut b = booted(Model::Dmg);
    ticks(&mut b, 1138);
    assert_eq!(b.read(0xFF41), 0x80);
    let mut b = booted(Model::Dmg);
    ticks(&mut b, 1189);
    assert_eq!(b.read(0xFF44), 0x0A);
}

/// boot_hwio-dmg0: STAT $83 (mode 3, line 1), LY $01.
#[test]
fn post_boot_lcd_phase_dmg0() {
    let mut b = booted(Model::Dmg0);
    ticks(&mut b, 1138);
    assert_eq!(b.read(0xFF41), 0x83);
    let mut b = booted(Model::Dmg0);
    ticks(&mut b, 1189);
    assert_eq!(b.read(0xFF44), 0x01);
}

/// The IF value survives until boot_hwio's read at M-cycle 285 (no
/// stray STAT/vblank bits from the warmed-up PPU).
#[test]
fn post_boot_if_stable() {
    for model in [Model::Dmg0, Model::Dmg, Model::Sgb, Model::Cgb] {
        let mut b = booted(model);
        ticks(&mut b, 284);
        assert_eq!(b.read(0xFF0F), 0xE1, "{model:?}");
    }
}

/// The DMG / MGB boot ROMs hand off F from their last `add (hl)` on the
/// header checksum byte (`dmg_boot_flags`): H only when its low nibble is
/// not 0, C when it is not 0; a header they reject keeps the table's `$B0`.
#[test]
fn dmg_boot_flags_follow_the_checksum_add() {
    use crate::interconnect::boot::dmg_boot_flags;
    assert_eq!(dmg_boot_flags(0x00), 0x80);
    assert_eq!(dmg_boot_flags(0x10), 0x90);
    assert_eq!(dmg_boot_flags(0xE7), 0xB0);
    assert_eq!(dmg_boot_flags(0x01), 0xB0);
    let flags = |model, title: u8, fix: bool| {
        let mut rom = vec![0u8; 0x8000];
        rom[0x0134] = title;
        if fix {
            let sum = (0x0134..=0x014C).fold(0u8, |x, a| x.wrapping_sub(rom[a]).wrapping_sub(1));
            rom[0x014D] = sum;
        }
        let cart = Cartridge::from_bytes(rom).unwrap();
        let mut b = Interconnect::new(model, cart);
        let mut regs = crate::cpu::Registers::post_boot(model);
        b.apply_post_boot_state_holding(0, &mut regs);
        regs.f()
    };
    // Title byte $D7: checksum $00 - $19 - $D7 = $10, low nibble 0.
    assert_eq!(flags(Model::Dmg, 0xD7, true), 0x90);
    assert_eq!(flags(Model::Mgb, 0xD7, true), 0x90);
    assert_eq!(flags(Model::Dmg, 0xD7, false), 0xB0, "rejected header");
    assert_eq!(flags(Model::Dmg0, 0xD7, true), 0x00, "DMG0 ends otherwise");
}
