// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! HuC1: banking, RAM with no enable, the IR register (Pan Docs "HuC1").

use super::*;

/// 1 MiB, 32 KiB RAM: Pokémon Card GB's shape.
fn huc1() -> Cartridge {
    cart(0xFF, 64, 3)
}

#[test]
fn huc1_banks_rom_and_ram() {
    let mut c = huc1();
    assert_eq!(bank_at(&c, 0x4000), 1, "power-on bank 1");
    c.write_rom(0x2000, 0x00);
    assert_eq!(bank_at(&c, 0x4000), 0, "bank 0 maps as itself");
    c.write_rom(0x3FFF, 0xFF);
    assert_eq!(bank_at(&c, 0x4000), 0x3F, "6-bit bank");
    c.write_rom(0x4000, 0x02);
    c.write_ram(0xA000, 0x22);
    c.write_rom(0x5FFF, 0x07);
    assert_eq!(c.cur_ram_bank(), Some(3), "2-bit RAM bank");
    c.write_ram(0xA000, 0x33);
    c.write_rom(0x4000, 0x02);
    assert_eq!(c.read_ram_idle(0xA000), 0x22);
    c.write_rom(0x6000, 0x01);
    assert_eq!(c.read_ram_idle(0xA000), 0x22, "6000-7FFF does nothing");
}

#[test]
fn huc1_ram_needs_no_enable() {
    let mut c = huc1();
    for select in [0x00, 0x0A, 0x05, 0x1E] {
        c.write_rom(0x0000, select);
        c.write_ram(0xBFFF, select);
        assert_eq!(
            c.read_ram(0xBFFF, 0x00),
            (select, true),
            "RAM mode {select:#04x}"
        );
    }
}

#[test]
fn huc1_ir_mode_reads_no_light_and_shields_ram() {
    let mut c = huc1();
    c.write_ram(0xA010, 0x5A);
    c.write_rom(0x0000, 0x0E);
    assert_eq!(c.read_ram(0xA010, 0x00), (0xC0, true), "$C0: no light seen");
    c.write_ram(0xA010, 0x01); // transmitter on: no partner sees it
    assert_eq!(c.read_ram(0xB000, 0x00), (0xC0, true));
    assert_eq!(c.cur_ram_bank(), None);
    c.write_rom(0x0000, 0x00);
    assert_eq!(c.read_ram_idle(0xA010), 0x5A, "IR writes never reach RAM");
}

#[test]
fn huc1_battery_and_save_state_round_trip() {
    let mut c = huc1();
    c.write_ram(0xA000, 0x77);
    c.write_rom(0x2000, 0x21);
    c.write_rom(0x0000, 0x0E);
    let img = c.save_data().unwrap();
    assert_eq!(img.len(), 0x8000);
    let mut w = crate::state::Writer::new();
    c.write_state(&mut w);
    let bytes = w.into_vec();
    let mut d = huc1();
    d.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    assert_eq!(bank_at(&d, 0x4000), 0x21);
    assert_eq!(d.read_ram_idle(0xA000), 0xC0, "IR mode kept");
    let mut e = huc1();
    assert!(e.load_save_data(&img));
    assert_eq!(e.read_ram_idle(0xA000), 0x77);
}
