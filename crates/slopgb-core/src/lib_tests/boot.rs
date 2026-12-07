// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `GameBoy` construction: post-boot register/state, opt-in boot ROM.

use super::*;

/// Pan Docs "CPU registers" (Power-Up Sequence): on CGB/AGB hardware
/// the boot ROM hands a CGB-flagged cart off with DE=$FF56 HL=$000D;
/// a DMG cart gets DE=$0008 HL=$007C (mooneye misc/boot_regs-cgb/-A —
/// every mooneye ROM is DMG-flagged). A/F/B/C are cart-independent:
/// AGB's extra `inc b` gives B=$01/F=$00 for both cart kinds.
#[test]
fn cgb_flagged_cart_boot_regs() {
    for (model, af, bc) in [(Model::Cgb, 0x1180, 0x0000), (Model::Agb, 0x1100, 0x0100)] {
        let gb = GameBoy::new(model, rom_with_cgb_flag(0x80)).unwrap();
        let r = gb.cpu_regs();
        assert_eq!(r.af(), af, "{model:?} CGB cart AF");
        assert_eq!(r.bc(), bc, "{model:?} CGB cart BC");
        assert_eq!(r.de(), 0xFF56, "{model:?} CGB cart DE");
        assert_eq!(r.hl(), 0x000D, "{model:?} CGB cart HL");

        let gb = GameBoy::new(model, rom_with_cgb_flag(0x00)).unwrap();
        let r = gb.cpu_regs();
        assert_eq!(r.af(), af, "{model:?} DMG cart AF");
        assert_eq!(r.bc(), bc, "{model:?} DMG cart BC");
        assert_eq!(r.de(), 0x0008, "{model:?} DMG cart DE");
        assert_eq!(r.hl(), 0x007C, "{model:?} DMG cart HL");
    }
}

/// The boot ROM's HRAM residue as two units read it back right after the
/// hand-off (gambatte hwtests `fexx_ffxx_dumper_dmg08.bin`, a DMG-CPU-08,
/// and `fexx_ffxx_dumper_cgb.bin`, a CGB-flagged cart on a CGB): the DMG
/// stack at FFFA-FFFD; the CGB's copy of the logo at FF80-FFAF and stack at
/// FFF2-FFFD. Each cart without a logo gets the standard one's residue.
#[test]
fn boot_hram_residue_matches_the_hardware_dumps() {
    let gb = GameBoy::new(Model::Dmg, rom_with_cgb_flag(0x00)).unwrap();
    let hram = |gb: &GameBoy, lo: u16, hi: u16| -> Vec<u8> {
        (lo..hi).map(|a| gb.debug_read(a)).collect()
    };
    assert_eq!(hram(&gb, 0xFFFA, 0xFFFE), [0x39, 0x01, 0x2E, 0x00]);
    let gb = GameBoy::new(Model::Cgb, rom_with_cgb_flag(0x80)).unwrap();
    assert_eq!(
        hram(&gb, 0xFF80, 0xFFB0),
        [
            0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C,
            0x00, 0x0D, 0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6,
            0xDD, 0xDD, 0xD9, 0x99, 0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC,
            0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
        ]
    );
    assert_eq!(
        hram(&gb, 0xFFF2, 0xFFFE),
        [
            0x71, 0x02, 0x4D, 0x01, 0xC1, 0xFF, 0x0D, 0x00, 0xD3, 0x05, 0xF9, 0x00
        ]
    );
}

/// WRAM bank 2 as the CGB and AGB boot ROMs leave it for a cart with palette
/// ID 0, which the CGB (gambatte hwtests `wram_dumper_cgb.bin`) and AGB
/// (gambatte-core `mem_dumps.h` `setInitialAgbWram`, a Game Boy Player)
/// WRAM dumps both hold byte for byte: the set and bits at D008 / D00B, the
/// faded-white buffer at D840, the shuffled offsets at D900 and their
/// palettes from DA00, the last of them read past the colour table into the
/// manual codes.
#[test]
fn boot_bank2_residue_matches_the_hardware_dumps() {
    for model in [Model::Cgb, Model::Agb] {
        let gb = GameBoy::new(model, rom_with_cgb_flag(0x00)).unwrap();
        let bank2 = |lo: u16, hi: u16| -> Vec<u8> {
            (lo..hi).map(|a| gb.debug_read_banked(2, a)).collect()
        };
        assert_eq!(
            bank2(0xD000, 0xD00C),
            [0, 0, 0, 0, 0, 0, 0, 0, 0x1C, 0, 0, 3]
        );
        assert!(bank2(0xD840, 0xD880).chunks(2).all(|c| c == [0xFF, 0x7F]));
        assert_eq!(bank2(0xD900, 0xD903), [0x80, 0x80, 0x40]);
        assert_eq!(bank2(0xD957, 0xD960), [0xFF, 0xFF, 0xBF, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            bank2(0xDA00, 0xDA08),
            [0xFF, 0x7F, 0xDF, 0x01, 0x12, 0x01, 0x00, 0x00]
        );
        assert_eq!(
            bank2(0xDCB8, 0xDCC0),
            [0x20, 0x21, 0x22, 0x80, 0x81, 0x82, 0x10, 0x11]
        );
    }
}

/// The SGB boot ROM checks no logo bytes, so FFFA follows the cart's last one
/// (its logo routine's last `push bc`): `$23` for `$64`, `$DC` for `$9B`, as
/// `sgb_boot.bin` leaves them.
#[test]
fn sgb_boot_stack_follows_the_carts_last_logo_byte() {
    for (last, push) in [(0x3E, 0x39), (0x64, 0x23), (0x9B, 0xDC)] {
        let mut rom = rom_with_cgb_flag(0x00);
        rom[0x0133] = last;
        let gb = GameBoy::new(Model::Sgb, rom).unwrap();
        assert_eq!(gb.debug_read(0xFFFA), push, "logo byte {last:02X}");
        assert_eq!(gb.debug_read(0xFFFC), 0xB2);
    }
}

/// Boot-ROM task 5: `new_with_boot` runs from the boot ROM in power-on state.
#[test]
fn new_with_boot_starts_at_power_on() {
    let boot: Vec<u8> = (0..0x100u16).map(|i| (i as u8) ^ 0xC3).collect();
    let gb = GameBoy::new_with_boot(Model::Dmg, write_c000_rom(), boot.clone()).unwrap();
    assert_eq!(gb.cpu_regs().pc, 0x0000, "boots from the reset vector");
    assert_eq!(gb.cpu_regs().sp, 0, "power-on SP");
    assert!(gb.boot_active(), "boot ROM mapped");
    assert_eq!(
        gb.debug_read(0x0000),
        boot[0],
        "first instruction is from the boot ROM"
    );
    assert_eq!(
        gb.debug_read(0xFF40),
        0x00,
        "LCD off at power-on (the boot ROM turns it on)"
    );
}

/// A wrong-size boot ROM cannot be mapped: `new_with_boot` ignores it and falls
/// back to the post-boot install (a valid machine, `boot_active` false), rather
/// than running from a half-mapped, broken power-on state.
#[test]
fn new_with_boot_wrong_size_falls_back_to_post_boot() {
    let direct = GameBoy::new(Model::Dmg, write_c000_rom()).unwrap();
    for bad in [0usize, 0x80, 0x200, 0x900] {
        let gb = GameBoy::new_with_boot(Model::Dmg, write_c000_rom(), vec![0u8; bad]).unwrap();
        assert!(!gb.boot_active(), "wrong-size ({bad}) boot ROM not mapped");
        let (r, d) = (gb.cpu_regs(), direct.cpu_regs());
        assert_eq!(
            (r.af(), r.bc(), r.de(), r.hl(), r.sp, r.pc),
            (d.af(), d.bc(), d.de(), d.hl(), d.sp, d.pc),
            "falls back to the exact post-boot register state ({bad})"
        );
    }
    // CGB class wants 2304 B: a 256 B (DMG-size) image is wrong here too.
    let gb = GameBoy::new_with_boot(Model::Cgb, write_c000_rom(), vec![0u8; 0x100]).unwrap();
    assert!(!gb.boot_active(), "256 B boot ROM is wrong for a CGB model");
}

/// Boot-ROM task 6 (golden guard): `new` (no boot ROM) is unchanged — no boot
/// ROM mapped, post-boot entry + registers, exactly as before this feature.
#[test]
fn new_without_boot_is_unchanged() {
    let gb = GameBoy::new(Model::Dmg, write_c000_rom()).unwrap();
    assert!(!gb.boot_active(), "no boot ROM mapped on the default path");
    let r = gb.cpu_regs();
    let pb = Registers::post_boot(Model::Dmg);
    assert_eq!(r.pc, 0x0100, "starts post-boot at the cart entry");
    assert_eq!(
        (r.af(), r.bc(), r.de(), r.hl(), r.sp, r.pc),
        (pb.af(), pb.bc(), pb.de(), pb.hl(), pb.sp, pb.pc),
        "post-boot register state unchanged"
    );
}

/// The CGB boot ROM writes KEY0 = $04 (DMG compatibility) before OPRI and
/// the compatibility palettes (`cgb_boot.bin` $05DE-$05F2), and mooneye
/// `misc/boot_hwio-C` reads them installed: the CGB ports stay open until the
/// FF50 write, from which a DMG cart's own palette writes are dropped.
#[test]
fn cgb_boot_rom_key0_takes_hold_at_hand_off() {
    let mut boot = vec![0u8; 0x900];
    boot[..20].copy_from_slice(&[
        0x3E, 0x04, 0xE0, 0x4C, // KEY0 = $04
        0x3E, 0x01, 0xE0, 0x6C, // OPRI = $01
        0x3E, 0x80, 0xE0, 0x68, // BCPS = $80
        0x3E, 0x12, 0xE0, 0x69, // BCPD = $12
        0x3E, 0x11, 0xE0, 0x50, // hand off
    ]);
    let mut rom = rom_with_cgb_flag(0x00);
    // The cart: BCPS = $80, BCPD = $34, spin.
    rom[0x0100..0x010A]
        .copy_from_slice(&[0x3E, 0x80, 0xE0, 0x68, 0x3E, 0x34, 0xE0, 0x69, 0x18, 0xFE]);
    let mut gb = GameBoy::new_with_boot(Model::Cgb, rom, boot).unwrap();
    while gb.boot_active() {
        gb.step();
    }
    assert_eq!(
        gb.cgb_palette_ram().0[0],
        0x12,
        "the boot ROM's palette write lands"
    );
    assert_eq!(gb.debug_read(0xFF6C), 0xFF, "and its OPRI write");
    for _ in 0..4 {
        gb.step();
    }
    assert_eq!(
        gb.cgb_palette_ram().0[0],
        0x12,
        "the cart's palette write is dropped"
    );
}

/// Hand-off palette RAM splits on the cart's CGB flag, not on the hardware.
/// A DMG-flagged cart takes the compatibility palettes (BCPS $C8 / OCPS $D0,
/// mooneye `misc/boot_hwio-C`, itself a DMG-flagged cart); a CGB-flagged cart
/// skips that code entirely and inherits the boot logo's last frame: every
/// BG palette faded to white (BCPS wrapped to $C0) and one OBJ byte cleared
/// (OCPS $C1), what `bootroms/cgb_boot.bin` leaves. The rest of OBJ palette
/// RAM is power-on contents (`lib_tests/ram.rs`).
#[test]
fn cgb_flagged_cart_keeps_the_boot_logo_palettes() {
    let words = |ram: &[u8; 64], i: usize| u16::from(ram[i * 2]) | (u16::from(ram[i * 2 + 1]) << 8);

    let gb = GameBoy::new(Model::Cgb, rom_with_cgb_flag(0x80)).unwrap();
    let (bg, obj) = gb.cgb_palette_ram();
    assert!(
        (0..32).all(|i| words(bg, i) == 0x7FFF),
        "CGB cart BG palettes are white"
    );
    assert_eq!(obj[0], 0x00, "CGB cart OBJ byte 0 is cleared");
    assert_eq!((gb.debug_read(0xFF68), gb.debug_read(0xFF6A)), (0xC0, 0xC1));

    let gb = GameBoy::new(Model::Cgb, rom_with_cgb_flag(0x00)).unwrap();
    let (bg, obj) = gb.cgb_palette_ram();
    assert_eq!(
        [0, 1, 2, 3].map(|i| words(bg, i)),
        [0x7FFF, 0x1BEF, 0x6180, 0x0000],
        "DMG cart BG compat palette"
    );
    assert_eq!(
        [0, 1, 2, 3].map(|i| words(obj, i)),
        [0x7FFF, 0x421F, 0x1CF2, 0x0000],
        "DMG cart OBJ compat palette"
    );
    assert_eq!((gb.debug_read(0xFF68), gb.debug_read(0xFF6A)), (0xC8, 0xD0));
}

/// The CGB boot ROM colours a DMG cart by its title only when the licensee
/// is Nintendo (old code `$01`, or `$33` with "01"). "TETRIS" sums to $DB,
/// checksum entry 5: white, yellow, red and black on every layer, where any
/// other licensee gets the default (BG `7FFF 1BEF 6180 0000`). Held Up+A
/// overrides either with its manual palette. The choice also moves the
/// hand-off: its search runs before the LCD is on (DIV only, +2284 T-cycles
/// here) and its palette set 7 is 21 below the default's, 8 M-cycles each
/// (DIV and the LCD, -672). `tests/bootrom.rs` checks every palette ID and
/// path against the dumped boot ROMs.
#[test]
fn cgb_compat_palettes_follow_a_nintendo_title_and_held_keys() {
    let words = |ram: &[u8; 64], i: usize| u16::from_le_bytes([ram[2 * i], ram[2 * i + 1]]);
    let layers = |gb: &GameBoy| {
        let (bg, obj) = gb.cgb_palette_ram();
        let pal = |ram, p: usize| [0, 1, 2, 3].map(|i| words(ram, 4 * p + i));
        [pal(bg, 0), pal(obj, 0), pal(obj, 1)]
    };
    let tetris = |old: u8, new: &[u8; 2]| {
        let mut rom = vec![0u8; 0x8000];
        rom[0x0134..0x013A].copy_from_slice(b"TETRIS");
        rom[0x0144..0x0146].copy_from_slice(new);
        rom[0x014B] = old;
        rom
    };
    const DEFAULT_BG: [u16; 4] = [0x7FFF, 0x1BEF, 0x6180, 0x0000];
    const DEFAULT_OBJ: [u16; 4] = [0x7FFF, 0x421F, 0x1CF2, 0x0000];
    const TETRIS: [u16; 4] = [0x7FFF, 0x03FF, 0x001F, 0x0000];

    let other = GameBoy::new(Model::Cgb, tetris(0x00, b"01")).unwrap();
    assert_eq!(layers(&other), [DEFAULT_BG, DEFAULT_OBJ, DEFAULT_OBJ]);
    for (old, new) in [(0x01, b"00"), (0x33, b"01")] {
        let gb = GameBoy::new(Model::Cgb, tetris(old, new)).unwrap();
        assert_eq!(layers(&gb), [TETRIS; 3], "licensee {old:02X}");
        assert_eq!(gb.cpu_regs().b, 0xDB, "the checksum is left in B");
    }

    let gb = GameBoy::new(Model::Cgb, tetris(0x01, b"00")).unwrap();
    let ((line, dot), (l0, d0)) = (gb.ppu_scan_pos(), other.ppu_scan_pos());
    assert_eq!(
        i32::from(line) * 456 + i32::from(dot) - (i32::from(l0) * 456 + i32::from(d0)),
        -672,
        "LCD"
    );
    // DIV from the mooneye header's $2674: +4 for licensee $00, +2284 - 672 here.
    assert_eq!(
        (other.debug_read(0xFF04), gb.debug_read(0xFF04)),
        (0x26, 0x2C)
    );

    let held = GameBoy::new_holding(Model::Cgb, tetris(0x01, b"00"), &[Button::Up, Button::A]);
    assert_eq!(
        layers(&held.unwrap()),
        [
            DEFAULT_OBJ,
            [0x7FFF, 0x1BEF, 0x0200, 0x0000],
            [0x7FFF, 0x7E8C, 0x7C00, 0x0000]
        ],
        "Up+A"
    );
}
