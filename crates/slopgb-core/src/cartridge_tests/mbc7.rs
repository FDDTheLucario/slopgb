// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! MBC7: banking, the accelerometer latch, the 93LC56 EEPROM protocol
//! (Pan Docs "MBC7"; Microchip DS21712C), battery image and save state.

use super::*;

/// 1 MiB MBC7 cart (Kirby Tilt 'n' Tumble's size) with both enables set.
fn mbc7() -> Cartridge {
    let mut c = cart(0x22, 64, 0);
    c.write_rom(0x0000, 0x0A);
    c.write_rom(0x4000, 0x40);
    c
}

fn pins(c: &mut Cartridge, value: u8) {
    c.write_ram(0xA080, value);
}

fn data_out(c: &Cartridge) -> bool {
    c.read_ram_idle(0xA080) & 0x01 != 0
}

/// One CLK pulse with CS high: CLK low, then the rising edge.
fn clock(c: &mut Cartridge, di: bool) {
    let di = if di { 0x02 } else { 0x00 };
    pins(c, 0x80 | di);
    pins(c, 0xC0 | di);
}

/// Select the chip and clock in a 10-bit instruction after the start bit,
/// preceded by a 0 bit the way the games do it (Pan Docs).
fn instruction(c: &mut Cartridge, bits: u16) {
    pins(c, 0x00);
    pins(c, 0x80);
    clock(c, false);
    clock(c, true);
    for i in (0..10).rev() {
        clock(c, bits >> i & 1 != 0);
    }
}

fn shift_in_word(c: &mut Cartridge, word: u16) {
    for i in (0..16).rev() {
        clock(c, word >> i & 1 != 0);
    }
}

fn shift_out_word(c: &mut Cartridge) -> u16 {
    (0..16).fold(0, |w, _| {
        clock(c, false);
        w << 1 | u16::from(data_out(c))
    })
}

fn read_word(c: &mut Cartridge, addr: u8) -> u16 {
    instruction(c, 0b10 << 8 | u16::from(addr));
    assert!(!data_out(c), "READ outputs a dummy 0 before the data");
    let w = shift_out_word(c);
    pins(c, 0x00);
    w
}

const EWEN: u16 = 0b00_1100_0000;
const EWDS: u16 = 0b00_0000_0000;
const ERAL: u16 = 0b00_1000_0000;
const WRAL: u16 = 0b00_0100_0000;

/// Run a programming instruction to completion: CS falls to start it, then
/// the self-timed cycle is allowed to finish.
fn finish(c: &mut Cartridge) {
    pins(c, 0x00);
    c.tick_time(CYCLES_PER_SECOND);
}

fn write_word(c: &mut Cartridge, addr: u8, word: u16) {
    instruction(c, 0b01 << 8 | u16::from(addr));
    shift_in_word(c, word);
    finish(c);
}

fn ewen(c: &mut Cartridge) {
    instruction(c, EWEN);
    pins(c, 0x00);
}

fn latch_tilt(c: &mut Cartridge) {
    c.write_ram(0xA000, 0x55);
    c.write_ram(0xA010, 0xAA);
}

fn tilt_xy(c: &Cartridge) -> (u16, u16) {
    let r = |a| u16::from(c.read_ram_idle(a));
    (r(0xA020) | r(0xA030) << 8, r(0xA040) | r(0xA050) << 8)
}

#[test]
fn mbc7_banks_like_mbc5_with_a_7_bit_register() {
    let mut c = cart(0x22, 128, 0);
    assert_eq!(bank_at(&c, 0x4000), 1, "power-on bank 1");
    c.write_rom(0x2000, 0x00);
    assert_eq!(bank_at(&c, 0x4000), 0, "bank 0 maps as itself");
    c.write_rom(0x3FFF, 0x45);
    assert_eq!(bank_at(&c, 0x4000), 0x45);
    c.write_rom(0x2000, 0xC5);
    assert_eq!(bank_at(&c, 0x4000), 0x45, "bit 7 is not wired");
    assert_eq!(bank_at(&c, 0x0000), 0);
}

#[test]
fn mbc7_register_window_needs_both_enables() {
    let mut c = cart(0x22, 64, 0);
    assert_eq!(
        c.read_ram(0xA060, 0x5A),
        (0x5A, false),
        "disabled: undriven"
    );
    c.write_rom(0x0000, 0x0A);
    assert_eq!(
        c.read_ram(0xA060, 0x5A),
        (0x5A, false),
        "second enable missing"
    );
    c.write_rom(0x4000, 0x40);
    assert_eq!(c.read_ram(0xA060, 0x5A), (0x00, true));
    c.write_rom(0x4000, 0x41);
    assert_eq!(c.read_ram(0xA060, 0x5A), (0x5A, false), "only $40 enables");
    c.write_rom(0x4000, 0x40);
    c.write_rom(0x1000, 0x00);
    assert_eq!(c.read_ram(0xA060, 0x5A), (0x5A, false), "$00 disables");
}

#[test]
fn mbc7_fixed_registers_and_address_decode() {
    let c = mbc7();
    assert_eq!(c.read_ram_idle(0xA000), 0xFF, "Ax0x is write-only");
    assert_eq!(c.read_ram_idle(0xA010), 0xFF, "Ax1x is write-only");
    assert_eq!(c.read_ram_idle(0xA060), 0x00);
    assert_eq!(c.read_ram_idle(0xA070), 0xFF);
    assert_eq!(c.read_ram_idle(0xA090), 0xFF);
    assert_eq!(c.read_ram_idle(0xB000), 0xFF);
    assert_eq!(
        c.read_ram_idle(0xBF80),
        0xFF,
        "B000-BFFF is not the register file"
    );
    assert_eq!(c.read_ram_idle(0xAF6F), 0x00, "bits 0-3 and 8-11 ignored");
}

#[test]
fn mbc7_accelerometer_latch_and_erase() {
    let mut c = mbc7();
    c.set_tilt(0x70, -0x70);
    assert_eq!(tilt_xy(&c), (0x8000, 0x8000), "8000 before the first latch");
    latch_tilt(&mut c);
    assert_eq!(tilt_xy(&c), (0x81D0 + 0x70, 0x81D0 - 0x70));
    c.set_tilt(0, 0);
    c.write_ram(0xA010, 0xAA);
    assert_eq!(
        tilt_xy(&c),
        (0x8240, 0x8160),
        "no re-latch without an erase"
    );
    c.write_ram(0xA000, 0x55);
    assert_eq!(tilt_xy(&c), (0x8000, 0x8000), "erase resets to 8000");
    c.write_ram(0xA010, 0xAB);
    assert_eq!(tilt_xy(&c), (0x8000, 0x8000), "only $AA latches");
    c.write_ram(0xAF1F, 0xAA);
    assert_eq!(tilt_xy(&c), (0x81D0, 0x81D0), "latch with mirrored address");
}

#[test]
fn mbc7_eeprom_pins_read_back() {
    let mut c = mbc7();
    pins(&mut c, 0xC2);
    assert_eq!(c.read_ram_idle(0xA080), 0xC3, "CS, CLK, DI and the idle DO");
    pins(&mut c, 0x3D);
    assert_eq!(c.read_ram_idle(0xA080), 0x01, "unwired bits read 0");
}

#[test]
fn mbc7_eeprom_read_shifts_out_words_sequentially() {
    let mut c = mbc7();
    c.load_save_data(&(0..=255).collect::<Vec<u8>>());
    assert_eq!(read_word(&mut c, 0x05), 0x0A0B, "high byte first");
    instruction(&mut c, 0b10 << 8 | 0x7F);
    assert!(!data_out(&c));
    assert_eq!(shift_out_word(&mut c), 0xFEFF);
    assert_eq!(shift_out_word(&mut c), 0x0001, "wraps to word 0, no dummy");
    assert_eq!(
        read_word(&mut c, 0x85),
        0x0A0B,
        "address bit 7 is don't-care"
    );
}

#[test]
fn mbc7_eeprom_write_needs_ewen_and_ewds_locks_again() {
    let mut c = mbc7();
    write_word(&mut c, 3, 0x1234);
    assert_eq!(read_word(&mut c, 3), 0xFFFF, "powers up in EWDS");
    ewen(&mut c);
    write_word(&mut c, 3, 0x1234);
    assert_eq!(read_word(&mut c, 3), 0x1234);
    instruction(&mut c, EWDS);
    pins(&mut c, 0x00);
    write_word(&mut c, 3, 0x5678);
    assert_eq!(read_word(&mut c, 3), 0x1234);
}

#[test]
fn mbc7_eeprom_erase_eral_wral() {
    let mut c = mbc7();
    ewen(&mut c);
    write_word(&mut c, 1, 0x0000);
    write_word(&mut c, 2, 0x0000);
    instruction(&mut c, 0b11 << 8 | 1);
    finish(&mut c);
    assert_eq!((read_word(&mut c, 1), read_word(&mut c, 2)), (0xFFFF, 0));
    instruction(&mut c, WRAL);
    shift_in_word(&mut c, 0xBEEF);
    finish(&mut c);
    assert!((0..0x80).all(|a| read_word(&mut c, a) == 0xBEEF));
    instruction(&mut c, ERAL);
    finish(&mut c);
    assert!((0..0x80).all(|a| read_word(&mut c, a) == 0xFFFF));
}

#[test]
fn mbc7_eeprom_ready_busy_follows_the_programming_cycle() {
    let mut c = mbc7();
    ewen(&mut c);
    instruction(&mut c, 0b01 << 8 | 9);
    shift_in_word(&mut c, 0x4242);
    pins(&mut c, 0x00);
    pins(&mut c, 0x80);
    assert!(!data_out(&c), "busy: DO low");
    clock(&mut c, true);
    clock(&mut c, false);
    assert!(!data_out(&c), "a busy chip takes no new instruction");
    c.tick_time(crate::cartridge::mbc7::EEPROM_TWC - 1);
    assert!(!data_out(&c));
    c.tick_time(1);
    assert!(data_out(&c), "ready after TWC");
    pins(&mut c, 0x00);
    assert_eq!(read_word(&mut c, 9), 0x4242);
}

#[test]
fn mbc7_eeprom_runs_only_fully_clocked_instructions() {
    let mut c = mbc7();
    ewen(&mut c);
    instruction(&mut c, 0b01 << 8 | 4);
    for _ in 0..8 {
        clock(&mut c, false);
    }
    finish(&mut c); // 8 of 16 data bits
    assert_eq!(read_word(&mut c, 4), 0xFFFF, "partial WRITE never runs");
    instruction(&mut c, 0b01 << 8 | 4);
    shift_in_word(&mut c, 0x00FF);
    clock(&mut c, true); // CLK after the last data bit is don't-care
    finish(&mut c);
    assert_eq!(read_word(&mut c, 4), 0x00FF);
}

#[test]
fn mbc7_battery_image_is_the_eeprom() {
    let mut c = mbc7();
    ewen(&mut c);
    write_word(&mut c, 0, 0xA1B2);
    let img = c.save_data().unwrap();
    assert_eq!(img.len(), 256);
    assert_eq!(&img[..3], &[0xA1, 0xB2, 0xFF]);
    let mut fresh = mbc7();
    assert!(fresh.load_save_data(&img));
    assert_eq!(read_word(&mut fresh, 0), 0xA1B2);
    assert!(!fresh.load_save_data(&img[..255]), "wrong size rejected");
}

#[test]
fn mbc7_save_state_round_trips_mid_instruction() {
    let mut c = mbc7();
    c.set_tilt(-3, 7);
    latch_tilt(&mut c);
    ewen(&mut c);
    write_word(&mut c, 0x10, 0x0102);
    instruction(&mut c, 0b10 << 8 | 0x10);
    clock(&mut c, false);
    let mut w = crate::state::Writer::new();
    c.write_state(&mut w);
    let bytes = w.into_vec();
    let mut d = cart(0x22, 64, 0);
    d.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    assert_eq!(tilt_xy(&d), (0x81CD, 0x81D7));
    let rest = shift_out_word(&mut d);
    assert_eq!(
        rest,
        0x0102 << 1 | 1,
        "15 data bits left, then word 0x11's MSB"
    );
}

#[test]
fn mbc7_corrupt_bit_count_in_a_state_cannot_overflow() {
    let c = mbc7();
    let mut w = crate::state::Writer::new();
    c.write_state(&mut w);
    let mut bytes = w.into_vec();
    // Tail: phase (5) shift (2) bits (1) EWEN (1) busy (4) status (1).
    let n = bytes.len();
    bytes[n - 14] = 1; // Phase::Command
    bytes[n - 7] = 0xFF; // clamped to 16, past the 10 a command needs
    let mut d = cart(0x22, 64, 0);
    d.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    pins(&mut d, 0x80);
    for _ in 0..300 {
        clock(&mut d, false);
    }
    pins(&mut d, 0x00);
    assert_eq!(read_word(&mut d, 0), 0xFFFF, "chip still answers");
}
