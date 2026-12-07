// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! MMM01: detection from the menu header in the last 32 KiB, the unmapped
//! boot mode, game mapping, the write locks, RAM banking and multiplex
//! (Pan Docs "MMM01").

use super::*;

/// An MMM01 image of `banks` 16 KiB banks (indexed like [`make_rom`]): the
/// first game's MBC1 header at $0100 and the menu's, with the logo, at
/// $0100 of the last 32 KiB.
fn mmm01_rom(cart_type: u8, banks: usize, ram_code: u8) -> Vec<u8> {
    let mut rom = make_rom(0x01, banks, 0);
    let base = rom.len() - 0x8000;
    rom[base + 0x104..base + 0x134].copy_from_slice(&NINTENDO_LOGO);
    rom[base + 0x147] = cart_type;
    rom[base + 0x148] = rom[0x148];
    rom[base + 0x149] = ram_code;
    rom
}

fn mmm01(cart_type: u8, banks: usize, ram_code: u8) -> Cartridge {
    Cartridge::from_bytes(mmm01_rom(cart_type, banks, ram_code)).unwrap()
}

/// The menu's write order (Pan Docs "Operation Notes"): ROM bank, mode,
/// RAM bank, then RAM enable with bit 6 set to map the game.
fn map(c: &mut Cartridge, rom: u8, mode: u8, ram: u8, ramg: u8) {
    c.write_rom(0x2000, rom);
    c.write_rom(0x6000, mode);
    c.write_rom(0x4000, ram);
    c.write_rom(0x0000, ramg | 0x40);
}

#[test]
fn mmm01_boots_unmapped_into_the_last_32k() {
    let mut c = mmm01(0x0B, 32, 0);
    assert_eq!(bank_at(&c, 0x0000), 30);
    assert_eq!(bank_at(&c, 0x4000), 31);
    c.write_rom(0x2000, 0x05);
    c.write_rom(0x4000, 0x30);
    c.write_rom(0x6000, 0x01);
    assert_eq!(
        bank_at(&c, 0x0000),
        30,
        "registers do not map while unmapped"
    );
    assert_eq!(bank_at(&c, 0x4000), 31);
}

#[test]
fn mmm01_is_detected_only_by_the_menu_header_logo() {
    // Nine MBC1/MBC5 games in the test library hold $0B-$0D at the last
    // 32 KiB's $0147 by chance; without the logo there they stay MBC1.
    let mut rom = make_rom(0x01, 8, 0);
    let base = rom.len() - 0x8000;
    rom[base + 0x147] = 0x0B;
    let mut c = Cartridge::from_bytes(rom).unwrap();
    c.write_rom(0x2000, 0x02);
    assert_eq!(bank_at(&c, 0x0000), 0);
    assert_eq!(bank_at(&c, 0x4000), 2, "an MBC1");
}

#[test]
fn mmm01_header_flags_come_from_the_menu_header() {
    let mut rom = mmm01_rom(0x0D, 8, 2);
    let base = rom.len() - 0x8000;
    rom[base + 0x143] = 0x80;
    rom[base + 0x146] = 0x03;
    rom[base + 0x14B] = 0x33;
    assert_eq!(boot_header(&rom)[0x147], 0x0D);
    assert_eq!(crate::GameBoy::auto_model(&rom), crate::Model::Cgb);
    assert!(crate::GameBoy::rom_supports_sgb(&rom));
    let c = Cartridge::from_bytes(rom.clone()).unwrap();
    assert!(c.supports_cgb() && c.supports_sgb());
    assert_eq!(c.ram_len(), 0x2000, "RAM size from the menu header");
    // The first game's header alone says neither.
    rom[base + 0x104] ^= 0xFF;
    assert_eq!(crate::GameBoy::auto_model(&rom), crate::Model::Dmg);
    assert!(!crate::GameBoy::rom_supports_sgb(&rom));
}

#[test]
fn mmm01_maps_the_selected_game_as_an_mbc1() {
    let mut c = mmm01(0x0B, 32, 0);
    // A 128 KiB game at banks 8-15: ROM bank mask 11000 (6000 bits 5-4).
    map(&mut c, 0x08, 0x30, 0x00, 0x00);
    assert_eq!(bank_at(&c, 0x0000), 8, "game bank 0");
    assert_eq!(bank_at(&c, 0x4000), 9, "game bank 0 at 4000 maps bank 1");
    c.write_rom(0x2000, 0x03);
    assert_eq!(bank_at(&c, 0x4000), 0x0B);
    c.write_rom(0x2000, 0x1F);
    assert_eq!(bank_at(&c, 0x4000), 0x0F, "masked bits keep the game");
    c.write_rom(0x2000, 0x00);
    assert_eq!(bank_at(&c, 0x4000), 9);
    assert_eq!(bank_at(&c, 0x0000), 8);
}

#[test]
fn mmm01_rom_bank_mid_and_high_reach_8_mib() {
    let mut c = mmm01(0x0B, 512, 0);
    // Mid 2 (2000 bits 5-6), high 3 (4000 bits 4-5), a 32 KiB game.
    map(&mut c, 0x40, 0x3C, 0x30, 0x00);
    assert_eq!(bank_at(&c, 0x0000), 3 << 7 | 2 << 5);
    assert_eq!(bank_at(&c, 0x4000), 3 << 7 | 2 << 5 | 1);
}

#[test]
fn mmm01_mapped_mode_locks_the_game_select_bits() {
    let mut c = mmm01(0x0D, 512, 4);
    map(&mut c, 0x20, 0x00, 0x14, 0x00);
    let rom = (bank_at(&c, 0x0000), bank_at(&c, 0x4000));
    assert_eq!(rom, (1 << 7 | 1 << 5, 1 << 7 | 1 << 5 | 1));
    c.write_rom(0x2000, 0x43); // mid 2: locked
    c.write_rom(0x4000, 0x3C); // ROM/RAM high: locked
    c.write_rom(0x6000, 0x7E); // mask, multiplex: locked
    c.write_rom(0x0000, 0x3A); // RAM mask, unmapping: locked
    assert_eq!(bank_at(&c, 0x0000), rom.0);
    assert_eq!(bank_at(&c, 0x4000), rom.0 | 3, "only ROM bank low moved");
    assert_eq!(c.cur_ram_bank(), Some(1 << 2), "RAM high kept, RAM on");
}

#[test]
fn mmm01_rom_bank_mask_locks_bits_even_unmapped() {
    let mut c = mmm01(0x0B, 32, 0);
    c.write_rom(0x2000, 0x10);
    // Mask 11111: the lowest bit is forced to 0, so bit 0 stays writable.
    c.write_rom(0x6000, 0x3E);
    c.write_rom(0x2000, 0x0F);
    c.write_rom(0x0000, 0x40);
    assert_eq!(bank_at(&c, 0x0000), 0x10);
    assert_eq!(bank_at(&c, 0x4000), 0x11, "only bit 0 took the write");
}

#[test]
fn mmm01_banks_ram_by_mode_and_mask() {
    let mut c = mmm01(0x0D, 32, 4);
    // RAM high 2, RAM low 0; RAM bank mask 10 locks RAM low bit 1.
    map(&mut c, 0x00, 0x00, 0x08, 0x20);
    assert_eq!(c.cur_ram_bank(), None, "RAM off");
    c.write_rom(0x0000, 0x0A);
    assert_eq!(c.cur_ram_bank(), Some(8));
    c.write_rom(0x4000, 0x03);
    assert_eq!(
        c.cur_ram_bank(),
        Some(8),
        "mode 0: unmasked RAM low reads 0"
    );
    c.write_rom(0x6000, 0x01);
    assert_eq!(c.cur_ram_bank(), Some(9), "mode 1: bit 1 stayed locked");
    c.write_ram(0xA000, 0x5A);
    assert_eq!(c.read_ram_idle(0xA000), 0x5A);
    assert_eq!(c.ram_read_banked(9, 0xA000), 0x5A);
    c.write_rom(0x0000, 0x00);
    assert_eq!(
        c.read_ram(0xA000, 0x3C),
        (0x3C, false),
        "disabled: open bus"
    );
}

#[test]
fn mmm01_mode_write_lock_freezes_the_mode() {
    let mut c = mmm01(0x0D, 32, 3);
    map(&mut c, 0x00, 0x00, 0x41, 0x0A);
    assert_eq!(c.cur_ram_bank(), Some(0), "mode 0");
    c.write_rom(0x6000, 0x01);
    assert_eq!(c.cur_ram_bank(), Some(0), "mode stays 0");
}

#[test]
fn mmm01_multiplex_swaps_ram_bank_low_and_rom_bank_mid() {
    let mut c = mmm01(0x0D, 128, 3);
    // Multiplex on, no masks: ROM low 5, ROM mid 1, RAM low 2.
    map(&mut c, 0x25, 0x40, 0x02, 0x0A);
    assert_eq!(bank_at(&c, 0x4000), 2 << 5 | 5);
    assert_eq!(bank_at(&c, 0x0000), 0, "mode 0 locks 0000 to game bank 0");
    assert_eq!(c.cur_ram_bank(), Some(1), "ROM mid banks the RAM");
    c.write_rom(0x6000, 0x01);
    assert_eq!(bank_at(&c, 0x0000), 2 << 5, "mode 1 reaches bank $40");
    c.write_rom(0x4000, 0x01);
    assert_eq!(bank_at(&c, 0x4000), 1 << 5 | 5);
    assert_eq!(c.cur_ram_bank(), Some(1));
}

#[test]
fn mmm01_battery_power_on_and_save_state() {
    assert!(mmm01(0x0B, 32, 0).save_data().is_none());
    assert!(mmm01(0x0C, 32, 2).save_data().is_none());
    let mut c = mmm01(0x0D, 32, 2);
    map(&mut c, 0x08, 0x30, 0x00, 0x0A);
    c.write_rom(0x2000, 0x02);
    c.write_ram(0xA010, 0x77);
    let img = c.save_data().unwrap();
    assert_eq!(img.len(), 0x2000, "plain SRAM image");
    let mut w = crate::state::Writer::new();
    c.write_state(&mut w);
    let bytes = w.into_vec();
    // Power-on (a fresh cartridge) boots the menu again.
    let mut d = mmm01(0x0D, 32, 2);
    assert_eq!(bank_at(&d, 0x0000), 30);
    d.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    assert_eq!(bank_at(&d, 0x0000), 8, "mapped mode restored");
    assert_eq!(bank_at(&d, 0x4000), 0x0A);
    assert_eq!(d.read_ram_idle(0xA010), 0x77);
    d.write_rom(0x2000, 0x1F);
    assert_eq!(bank_at(&d, 0x4000), 0x0F, "the ROM bank mask came back too");
    let mut e = mmm01(0x0D, 32, 2);
    assert!(e.load_save_data(&img));
    assert_eq!(e.ram_read_banked(0, 0xA010), 0x77);
}

/// A 128 KiB multicart: game A in banks 0-1, game B in banks 2-3, a menu in
/// banks 6-7 that maps game B from HRAM. Each game stores its tag at $C000
/// and stops on `LD B,B`.
#[test]
fn mmm01_menu_boots_and_starts_the_second_game() {
    let mut rom = mmm01_rom(0x0B, 8, 0);
    let game = |tag: u8| [0x3E, tag, 0xEA, 0x00, 0xC0, 0x40, 0x18, 0xFE];
    rom[0x100..0x108].copy_from_slice(&game(0xA1));
    rom[0x8100..0x8108].copy_from_slice(&game(0xB2));
    let menu = 0x18000;
    rom[menu + 0x100..menu + 0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    #[rustfmt::skip]
    let code = [
        0x3E, 0x02, 0xEA, 0x00, 0x20, // ld a,2 ; ld ($2000),a  game B
        0x3E, 0x3C, 0xEA, 0x00, 0x60, // ld a,$3C ; ld ($6000),a  32 KiB
        0x21, 0x70, 0x01, 0x0E, 0x80, // ld hl,stub ; ld c,$80
        0x2A, 0xE2, 0x0C, 0x79,       // ld a,(hl+) ; ldh (c),a ; inc c ; ld a,c
        0xFE, 0x88, 0x20, 0xF8,       // cp $88 ; jr nz,copy
        0xC3, 0x80, 0xFF,             // jp $FF80
    ];
    rom[menu + 0x150..menu + 0x150 + code.len()].copy_from_slice(&code);
    // ld a,$40 ; ld ($0000),a (map) ; jp $0100
    let stub = [0x3E, 0x40, 0xEA, 0x00, 0x00, 0xC3, 0x00, 0x01];
    rom[menu + 0x170..menu + 0x178].copy_from_slice(&stub);
    let mut gb = crate::GameBoy::new(crate::Model::Dmg, rom).unwrap();
    for _ in 0..10_000 {
        if gb.debug_breakpoint_hit() {
            break;
        }
        gb.step();
    }
    assert!(gb.debug_breakpoint_hit());
    assert_eq!(gb.debug_read(0xC000), 0xB2, "game B ran");
}
