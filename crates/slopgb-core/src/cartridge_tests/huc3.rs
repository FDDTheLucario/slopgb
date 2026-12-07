// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! HuC3: banking, the RAM/register modes, the RTC microcontroller command
//! set, the IR port, battery image and save state (Pan Docs "HuC-3" and the
//! gbdev forum hardware findings it cites).

use super::*;

/// 1 MiB, 32 KiB RAM: Robopon Sun's shape.
fn huc3() -> Cartridge {
    cart(0xFE, 64, 3)
}

fn mode(c: &mut Cartridge, m: u8) {
    c.write_rom(0x0000, m);
}

/// The games' command sequence: mailbox, semaphore clear, response.
fn cmd(c: &mut Cartridge, value: u8) -> u8 {
    mode(c, 0x0B);
    c.write_ram(0xA000, value);
    mode(c, 0x0D);
    c.write_ram(0xA000, 0xFE);
    assert_eq!(c.read_ram_idle(0xA000) & 0x01, 1, "MCU ready again");
    mode(c, 0x0C);
    c.read_ram_idle(0xA000) & 0x0F
}

fn set_addr(c: &mut Cartridge, addr: u8) {
    cmd(c, 0x40 | addr & 0x0F);
    cmd(c, 0x50 | addr >> 4);
}

fn poke(c: &mut Cartridge, addr: u8, nybbles: &[u8]) {
    set_addr(c, addr);
    for &n in nybbles {
        cmd(c, 0x30 | n);
    }
}

fn peek(c: &mut Cartridge, addr: u8, n: usize) -> Vec<u8> {
    set_addr(c, addr);
    (0..n).map(|_| cmd(c, 0x10)).collect()
}

const MINUTE: u32 = 60 * CYCLES_PER_SECOND;

#[test]
fn huc3_banks_rom_like_mbc5_and_ram_in_both_ram_modes() {
    let mut c = cart(0xFE, 128, 3);
    c.write_rom(0x2000, 0);
    assert_eq!(bank_at(&c, 0x4000), 0, "bank 0 maps as itself");
    c.write_rom(0x3000, 0xFF);
    assert_eq!(bank_at(&c, 0x4000), 0x7F, "7-bit bank");
    mode(&mut c, 0x0A);
    c.write_rom(0x4000, 2);
    c.write_ram(0xA123, 0x5A);
    assert_eq!(c.cur_ram_bank(), Some(2));
    mode(&mut c, 0x00);
    c.write_ram(0xA123, 0x11);
    assert_eq!(
        c.read_ram_idle(0xA123),
        0x5A,
        "mode 0 reads RAM, drops writes"
    );
    mode(&mut c, 0xFA);
    assert_eq!(c.read_ram_idle(0xA123), 0x5A, "only the low nibble selects");
}

#[test]
fn huc3_unmapped_modes_leave_the_bus_undriven() {
    let mut c = huc3();
    for m in [0x1, 0x9, 0xF] {
        mode(&mut c, m);
        assert_eq!(c.read_ram(0xA000, 0x3C), (0x3C, false));
        c.write_ram(0xA000, 0x00);
    }
    mode(&mut c, 0x0A);
    assert_eq!(
        c.read_ram_idle(0xA000),
        0xFF,
        "the stray writes hit nothing"
    );
}

#[test]
fn huc3_register_reads_share_the_mailbox_and_float_d7() {
    let mut c = huc3();
    mode(&mut c, 0x0B);
    c.write_ram(0xA000, 0xD7);
    assert_eq!(c.read_ram(0xA000, 0x00), (0x57, true), "D7 not connected");
    mode(&mut c, 0x0C);
    assert_eq!(
        c.read_ram(0xBFFF, 0x80),
        (0xD7, true),
        "same register, A12-A0 ignored"
    );
    mode(&mut c, 0x0D);
    assert_eq!(
        c.read_ram_idle(0xA000),
        0xD7,
        "bits 6-2 + bit 1 high + ready"
    );
    mode(&mut c, 0x0E);
    assert_eq!(
        c.read_ram(0xA000, 0x00),
        (0x54, true),
        "IR: bits 1-0 = no light"
    );
    c.write_ram(0xA000, 0x01);
    assert_eq!(c.read_ram(0xA000, 0x00).0 & 0x01, 0, "own LED not seen");
}

#[test]
fn huc3_semaphore_write_with_bit0_set_does_not_execute() {
    let mut c = huc3();
    mode(&mut c, 0x0B);
    c.write_ram(0xA000, 0x62);
    mode(&mut c, 0x0D);
    c.write_ram(0xA000, 0x01);
    mode(&mut c, 0x0C);
    assert_eq!(c.read_ram_idle(0xA000) & 0x0F, 0x2, "still the argument");
}

#[test]
fn huc3_status_command_answers_1() {
    let mut c = huc3();
    assert_eq!(cmd(&mut c, 0x62), 0x1);
}

#[test]
fn huc3_read_write_commands_and_address_increment() {
    let mut c = huc3();
    poke(&mut c, 0x30, &[0xA, 0xB, 0xC]);
    assert_eq!(peek(&mut c, 0x30, 3), [0xA, 0xB, 0xC]);
    set_addr(&mut c, 0x40);
    cmd(&mut c, 0x27); // write without increment
    cmd(&mut c, 0x25);
    assert_eq!(cmd(&mut c, 0x00), 0x5, "read without increment");
    assert_eq!(cmd(&mut c, 0x10), 0x5);
    assert_eq!(cmd(&mut c, 0x10), 0x0, "incremented past $40");
    cmd(&mut c, 0x7F);
    mode(&mut c, 0x0C);
    assert_eq!(
        c.read_ram_idle(0xA000),
        0xFF,
        "$7: no effect, response untouched"
    );
}

#[test]
fn huc3_low_memory_write_protection() {
    let mut c = huc3();
    poke(&mut c, 0x07, &[0xF, 0x5]);
    assert_eq!(
        peek(&mut c, 0x07, 2),
        [0x1, 0x0],
        "$07 one bit; $08 read-only"
    );
    poke(&mut c, 0x10, &[0x3]);
    assert_eq!(peek(&mut c, 0x10, 1), [0x0], "the clock is read-only");
    assert_eq!(peek(&mut c, 0x1E, 2), [0xE, 0x1]);
}

#[test]
fn huc3_clock_counts_minutes_into_days() {
    let mut c = huc3();
    c.tick_time(MINUTE - 1);
    cmd(&mut c, 0x60);
    assert_eq!(peek(&mut c, 0x00, 6), [0; 6]);
    c.tick_time(1);
    cmd(&mut c, 0x60);
    assert_eq!(peek(&mut c, 0x00, 6), [1, 0, 0, 0, 0, 0]);
    for _ in 0..1439 {
        c.tick_time(MINUTE);
    }
    cmd(&mut c, 0x60);
    assert_eq!(
        peek(&mut c, 0x00, 6),
        [0, 0, 0, 1, 0, 0],
        "1440 minutes = 1 day"
    );
}

#[test]
fn huc3_latch_leaves_06_and_07_alone() {
    let mut c = huc3();
    poke(&mut c, 0x00, &[9, 9, 9, 9, 9, 9, 0x7]);
    cmd(&mut c, 0x60);
    assert_eq!(peek(&mut c, 0x00, 7), [0, 0, 0, 0, 0, 0, 0x7]);
}

#[test]
fn huc3_set_clock_needs_06_set_and_moves_the_event() {
    let mut c = huc3();
    // Event at day 2, minute 100; clock at 0.
    poke(&mut c, 0x58, &[4, 6, 0, 2, 0, 0]);
    poke(&mut c, 0x00, &[0xA, 0, 0, 1, 0, 0, 0]); // 1 day 10 min, $06 = 0
    cmd(&mut c, 0x61);
    cmd(&mut c, 0x60);
    assert_eq!(peek(&mut c, 0x00, 6), [0; 6], "refused without $06 = 1");
    poke(&mut c, 0x00, &[0xA, 0, 0, 1, 0, 0, 1]);
    c.tick_time(MINUTE / 2);
    cmd(&mut c, 0x61);
    assert_eq!(peek(&mut c, 0x06, 1), [0], "$06 cleared");
    c.tick_time(MINUTE / 2);
    cmd(&mut c, 0x60);
    assert_eq!(
        peek(&mut c, 0x00, 6),
        [0xA, 0, 0, 1, 0, 0],
        "minute restarted"
    );
    // 100 min + 2 days moved by +1 day 10 min.
    assert_eq!(peek(&mut c, 0x58, 6), [0xE, 6, 0, 3, 0, 0]);
}

#[test]
fn huc3_battery_image_carries_the_mcu_memory() {
    let mut c = huc3();
    mode(&mut c, 0x0A);
    c.write_ram(0xA000, 0x42);
    poke(&mut c, 0x20, &[0x1, 0x2]);
    c.tick_time(MINUTE * 3 + 7);
    let img = c.save_data().unwrap();
    assert_eq!(img.len(), 0x8000 + 132);
    assert_eq!(img[0x8000 + 0x10], 0x21, "even nybble low");
    let mut d = huc3();
    assert!(d.load_save_data(&img));
    assert_eq!(peek(&mut d, 0x20, 2), [0x1, 0x2]);
    d.tick_time(MINUTE - 7);
    cmd(&mut d, 0x60);
    assert_eq!(peek(&mut d, 0x00, 1), [4], "sub-minute count restored");
    mode(&mut d, 0x0A);
    assert_eq!(d.read_ram_idle(0xA000), 0x42);
}

#[test]
fn huc3_loads_the_mgba_footer() {
    let mut img = vec![0u8; 0x8000 + 136];
    img[0x8000 + 0x10] = 0x43; // nybbles $20 = 3, $21 = 4
    let mut c = huc3();
    assert!(c.load_save_data(&img));
    assert_eq!(peek(&mut c, 0x20, 2), [0x3, 0x4]);
}

#[test]
fn huc3_save_state_round_trip() {
    let mut c = huc3();
    poke(&mut c, 0x33, &[0x9]);
    set_addr(&mut c, 0x33);
    mode(&mut c, 0x0B);
    c.write_ram(0xA000, 0x10);
    c.tick_time(MINUTE - 1);
    let mut w = crate::state::Writer::new();
    c.write_state(&mut w);
    let bytes = w.into_vec();
    let mut d = huc3();
    d.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    mode(&mut d, 0x0D);
    d.write_ram(0xA000, 0x00);
    mode(&mut d, 0x0C);
    assert_eq!(
        d.read_ram_idle(0xA000) & 0x0F,
        0x9,
        "address + mailbox kept"
    );
    d.tick_time(1);
    cmd(&mut d, 0x60);
    assert_eq!(peek(&mut d, 0x00, 1), [1], "sub-minute kept");
}

#[test]
fn huc3_set_clock_handles_out_of_range_fields() {
    let mut c = huc3();
    // Minute field $FFF (> 1439) and day $FFF, then back to 0 with the
    // event at 0: the delta wraps instead of underflowing.
    poke(&mut c, 0x00, &[0xF, 0xF, 0xF, 0xF, 0xF, 0xF, 1]);
    cmd(&mut c, 0x61);
    poke(&mut c, 0x58, &[0; 6]);
    poke(&mut c, 0x00, &[0, 0, 0, 0, 0, 0, 1]);
    cmd(&mut c, 0x61);
    let event = peek(&mut c, 0x58, 6);
    let minutes = |n: &[u8]| n.iter().rev().fold(0u32, |v, &d| v << 4 | u32::from(d));
    let total = minutes(&event[3..]) * 1440 + minutes(&event[..3]);
    assert_eq!(
        total,
        1440 * 0x1000 - (0xFFF * 1440 + 0xFFF - 1440 * 0x1000)
    );
}
