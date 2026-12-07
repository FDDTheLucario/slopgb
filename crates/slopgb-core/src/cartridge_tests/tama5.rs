// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! TAMA5: the nybble register interface, ROM banking, the 32-byte RAM, the
//! TC8521AM clock through the TAMA6 commands, battery image and save state
//! (gbdev forum topic 469; `docs/hardware-state/mappers.md` §TAMA5).

use super::*;

/// 512 KiB: the Tamagotchi cart's TAMA7 ROM.
fn tama5() -> Cartridge {
    cart(0xFD, 32, 0)
}

fn set(c: &mut Cartridge, reg: u8, value: u8) {
    c.write_ram(0xA001, reg);
    c.write_ram(0xA000, value);
}

fn get(c: &mut Cartridge, reg: u8) -> u8 {
    c.write_ram(0xA001, reg);
    c.read_ram_idle(0xA000) & 0x0F
}

/// Data in ($4 low, $5 high), then the command ($6 high, $7 low: runs it).
fn command(c: &mut Cartridge, cmd: u8, data: u8) {
    set(c, 0x4, data & 0x0F);
    set(c, 0x5, data >> 4);
    set(c, 0x6, cmd >> 4);
    set(c, 0x7, cmd & 0x0F);
}

/// Data out: $D high, $C low.
fn out(c: &mut Cartridge) -> u8 {
    get(c, 0xD) << 4 | get(c, 0xC)
}

fn rtc_write(c: &mut Cartridge, page: u8, reg: u8, value: u8) {
    command(c, 0x80 | page << 1, value << 4 | reg);
}

fn rtc_read(c: &mut Cartridge, page: u8, reg: u8) -> u8 {
    command(c, 0x81 | page << 1, reg);
    get(c, 0xC)
}

/// Page 0 registers 0-C: seconds, minutes, hours (ones, tens), day of week,
/// day, month, year (ones, tens).
fn set_clock(c: &mut Cartridge, digits: [u8; 13]) {
    for (reg, d) in (0..).zip(digits) {
        rtc_write(c, 0, reg, d);
    }
}

fn clock(c: &mut Cartridge) -> [u8; 13] {
    std::array::from_fn(|reg| rtc_read(c, 0, reg as u8))
}

const SECOND: u32 = CYCLES_PER_SECOND;

#[test]
fn tama5_banks_rom_through_registers_0_and_1() {
    let mut c = tama5();
    set(&mut c, 0x0, 0x5);
    assert_eq!(bank_at(&c, 0x4000), 5);
    set(&mut c, 0x1, 0x1);
    assert_eq!(bank_at(&c, 0x4000), 0x15, "register 1 drives RA18");
    set(&mut c, 0x0, 0xF);
    assert_eq!(bank_at(&c, 0x4000), 0x1F);
    c.write_rom(0x2000, 0x03);
    assert_eq!(bank_at(&c, 0x4000), 0x1F, "ROM-area writes do nothing");
    assert_eq!(bank_at(&c, 0x0000), 0);
}

#[test]
fn tama5_drives_only_the_low_nybble_of_its_readable_registers() {
    let mut c = tama5();
    c.write_ram(0xA001, 0x0A);
    assert_eq!(c.read_ram(0xA000, 0x30), (0x31, true), "$A: ready");
    assert_eq!(c.read_ram(0xA001, 0x30), (0x30, false));
    c.write_ram(0xA001, 0x04);
    assert_eq!(c.read_ram(0xA000, 0x30), (0x30, false), "write-only");
    // Only A0 is decoded inside A000-BFFF.
    c.write_ram(0xBFFF, 0x0A);
    assert_eq!(c.read_ram(0xB002, 0xF0), (0xF1, true));
    assert_eq!(c.cur_ram_bank(), None);
}

#[test]
fn tama5_ram_writes_at_00_1f_and_reads_at_20_3f() {
    let mut c = tama5();
    command(&mut c, 0x00, 0xA5);
    command(&mut c, 0x1F, 0x3C);
    command(&mut c, 0x20, 0x00);
    assert_eq!(out(&mut c), 0xA5);
    command(&mut c, 0x3F, 0x00);
    assert_eq!(out(&mut c), 0x3C);
    let img = c.save_data().unwrap();
    assert_eq!(
        (img[0], img[0x1F]),
        (0xA5, 0x3C),
        "the 32 bytes lead the .sav"
    );
}

#[test]
fn tama5_rtc_registers_keep_only_their_wired_bits() {
    let mut c = tama5();
    rtc_write(&mut c, 0, 0x2, 0x7);
    assert_eq!(rtc_read(&mut c, 0, 0x2), 0x7);
    rtc_write(&mut c, 0, 0x1, 0xF);
    assert_eq!(rtc_read(&mut c, 0, 0x1), 0x7, "10-second digit: 3 bits");
    rtc_write(&mut c, 1, 0x0, 0xF);
    assert_eq!(rtc_read(&mut c, 1, 0x0), 0x0, "alarm seconds: none");
    rtc_write(&mut c, 3, 0xC, 0x9);
    assert_eq!(rtc_read(&mut c, 3, 0xC), 0x9, "free page");
    assert_eq!(rtc_read(&mut c, 2, 0xC), 0x0, "pages are separate");
    rtc_write(&mut c, 0, 0xD, 0x8); // filtered: the timer stays off
    rtc_write(&mut c, 0, 0xE, 0xF);
    assert_eq!(rtc_read(&mut c, 0, 0xE), 0, "TEST is not readable");
    assert_eq!(rtc_read(&mut c, 0, 0xF), 0, "RESET is not readable");
    c.tick_time(5 * SECOND);
    assert_eq!(rtc_read(&mut c, 0, 0x0), 0, "no count with the timer off");
}

/// The game's set-time and get-time sequences (00:1CDF: $44, $45, $42;
/// 00:1D51: $43, $46, $47): minutes and hours pass through a TAMA6 buffer.
#[test]
fn tama5_time_passes_through_the_tama6_buffer() {
    let mut c = tama5();
    command(&mut c, 0x44, 0x59);
    command(&mut c, 0x45, 0x23);
    assert_eq!(clock(&mut c)[2..6], [0; 4], "$44/$45 fill the buffer only");
    command(&mut c, 0x42, 0x00);
    assert_eq!(
        clock(&mut c)[2..6],
        [9, 5, 3, 2],
        "$42 writes it to the clock"
    );
    rtc_write(&mut c, 0, 0x2, 0x4);
    rtc_write(&mut c, 0, 0x4, 0x1);
    rtc_write(&mut c, 0, 0x5, 0x1);
    command(&mut c, 0x46, 0x00);
    assert_eq!(out(&mut c), 0x59, "$46 reads the buffer, not the clock");
    command(&mut c, 0x43, 0x00);
    command(&mut c, 0x46, 0x00);
    assert_eq!(out(&mut c), 0x54, "$43 refreshes it: minutes, tens in D");
    command(&mut c, 0x47, 0x00);
    assert_eq!(out(&mut c), 0x11, "hours");
}

#[test]
fn tama5_mcu_commands_switch_the_timer_and_alarm() {
    let mut c = tama5();
    rtc_write(&mut c, 0, 0x0, 0x7);
    command(&mut c, 0x41, 0x00);
    assert_eq!(rtc_read(&mut c, 0, 0xD) & 0x8, 0x8, "timer on");
    assert_eq!(rtc_read(&mut c, 0, 0x0), 0, "seconds reset");
    c.tick_time(2 * SECOND);
    assert_eq!(rtc_read(&mut c, 0, 0x0), 2);
    command(&mut c, 0x40, 0x00);
    c.tick_time(SECOND);
    assert_eq!(rtc_read(&mut c, 0, 0x0), 2, "timer off");
    command(&mut c, 0x51, 0x00);
    assert_eq!(rtc_read(&mut c, 0, 0xD) & 0xC, 0x4, "alarm on");
    command(&mut c, 0x50, 0x00);
    assert_eq!(rtc_read(&mut c, 0, 0xD) & 0xC, 0x0);
}

/// 00:1E51 writes event n as $60+2n / $61+2n and 00:1EAF reads it back
/// through $70+2n / $71+2n (low nybble in C, high in D); 04:7419 sends $52
/// and reads the count of fired events from C.
#[test]
fn tama5_event_table_reads_back_and_reports_no_fired_events() {
    let mut c = tama5();
    command(&mut c, 0x60, 0x15);
    command(&mut c, 0x6F, 0xFE);
    command(&mut c, 0x7F, 0x00);
    assert_eq!(out(&mut c), 0xFE);
    command(&mut c, 0x70, 0x00);
    assert_eq!(out(&mut c), 0x15);
    command(&mut c, 0x6A, 0x77);
    command(&mut c, 0x7A, 0x00);
    assert_eq!(out(&mut c), 0x77);
    command(&mut c, 0x52, 0x00);
    assert_eq!(get(&mut c, 0xC), 0, "no alarm comparator: none fired");
}

#[test]
fn tama5_clock_rolls_the_calendar_in_24_hour_mode() {
    let mut c = tama5();
    rtc_write(&mut c, 1, 0xA, 1); // 24-hour mode
    // 23:59:59, weekday 6, Feb 28, year 00 with leap counter 0 (a leap year).
    set_clock(&mut c, [9, 5, 9, 5, 3, 2, 6, 8, 2, 2, 0, 0, 0]);
    command(&mut c, 0x41, 0x00);
    set_clock(&mut c, [9, 5, 9, 5, 3, 2, 6, 8, 2, 2, 0, 0, 0]);
    c.tick_time(SECOND - 1);
    assert_eq!(rtc_read(&mut c, 0, 0x0), 9);
    c.tick_time(1);
    assert_eq!(
        clock(&mut c),
        [0, 0, 0, 0, 0, 0, 0, 9, 2, 2, 0, 0, 0],
        "Feb 29"
    );
    // Year 01 (leap counter 1): Feb 28 rolls to Mar 1.
    rtc_write(&mut c, 1, 0xB, 1);
    set_clock(&mut c, [9, 5, 9, 5, 3, 2, 2, 8, 2, 2, 0, 1, 0]);
    c.tick_time(SECOND);
    assert_eq!(
        clock(&mut c),
        [0, 0, 0, 0, 0, 0, 3, 1, 0, 3, 0, 1, 0],
        "Mar 1"
    );
    // Dec 31 99 rolls to Jan 1 00 and steps the leap counter.
    set_clock(&mut c, [9, 5, 9, 5, 3, 2, 0, 1, 3, 2, 1, 9, 9]);
    c.tick_time(SECOND);
    assert_eq!(
        clock(&mut c),
        [0, 0, 0, 0, 0, 0, 1, 1, 0, 1, 0, 0, 0],
        "Jan 1"
    );
    assert_eq!(rtc_read(&mut c, 1, 0xB), 2);
    // April has 30 days.
    set_clock(&mut c, [9, 5, 9, 5, 3, 2, 0, 0, 3, 4, 0, 0, 0]);
    c.tick_time(SECOND);
    assert_eq!(clock(&mut c)[7..11], [1, 0, 5, 0], "May 1");
}

#[test]
fn tama5_clock_in_12_hour_mode_flags_pm_in_the_hour_tens() {
    let mut c = tama5();
    command(&mut c, 0x41, 0x00);
    // 11:59:59 AM, day 1.
    set_clock(&mut c, [9, 5, 9, 5, 1, 1, 0, 1, 0, 1, 0, 0, 0]);
    c.tick_time(SECOND);
    assert_eq!(clock(&mut c)[4..8], [2, 3, 0, 1], "12 PM, same day");
    set_clock(&mut c, [9, 5, 9, 5, 2, 3, 0, 1, 0, 1, 0, 0, 0]);
    c.tick_time(SECOND);
    assert_eq!(clock(&mut c)[4..8], [1, 2, 0, 1], "1 PM");
    set_clock(&mut c, [9, 5, 9, 5, 1, 3, 0, 1, 0, 1, 0, 0, 0]);
    c.tick_time(SECOND);
    assert_eq!(clock(&mut c)[4..8], [2, 1, 1, 2], "12 AM, next day");
}

#[test]
fn tama5_battery_image_and_save_state_round_trip() {
    let mut c = tama5();
    command(&mut c, 0x05, 0x77);
    command(&mut c, 0x45, 0x12);
    command(&mut c, 0x42, 0x00);
    command(&mut c, 0x44, 0x34); // left in the buffer
    command(&mut c, 0x63, 0x9C);
    command(&mut c, 0x41, 0x00);
    c.tick_time(SECOND / 2);
    let img = c.save_data().unwrap();
    let mut d = tama5();
    assert!(d.load_save_data(&img));
    command(&mut d, 0x25, 0x00);
    assert_eq!(out(&mut d), 0x77, "RAM restored");
    d.tick_time(SECOND / 2);
    assert_eq!(rtc_read(&mut d, 0, 0x0), 1, "clock and sub-second restored");
    command(&mut d, 0x46, 0x00);
    assert_eq!(out(&mut d), 0x34, "time buffer restored");
    command(&mut d, 0x73, 0x00);
    assert_eq!(out(&mut d), 0x9C, "event table restored");
    command(&mut d, 0x43, 0x00);
    command(&mut d, 0x47, 0x00);
    assert_eq!(out(&mut d), 0x12);
    // An SRAM-only .sav restores the 32 bytes and leaves the clock alone.
    let mut e = tama5();
    assert!(e.load_save_data(&img[..32]));
    command(&mut e, 0x25, 0x00);
    assert_eq!(out(&mut e), 0x77);
    // The first TAMA5 images end after the clock block, without the TAMA6's.
    let mut old = tama5();
    assert!(old.load_save_data(&img[..32 + 57]));
    command(&mut old, 0x43, 0x00);
    command(&mut old, 0x47, 0x00);
    assert_eq!(out(&mut old), 0x12, "clock restored");
    command(&mut old, 0x73, 0x00);
    assert_eq!(out(&mut old), 0x00, "event table left fresh");
    // A state taken between the data and the command writes.
    set(&mut c, 0x0, 0x9);
    set(&mut c, 0x4, 0x6);
    set(&mut c, 0x5, 0x4);
    set(&mut c, 0x6, 0x0);
    let mut w = crate::state::Writer::new();
    c.write_state(&mut w);
    let bytes = w.into_vec();
    let mut f = tama5();
    f.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    assert_eq!(bank_at(&f, 0x4000), 9);
    f.write_ram(0xA000, 0x1); // register 6, still selected
    set(&mut f, 0x7, 0x3); // runs $13: a RAM write of the kept data in
    command(&mut f, 0x33, 0x00);
    assert_eq!(out(&mut f), 0x46, "selection and data in kept");
    f.tick_time(SECOND / 2);
    assert_eq!(rtc_read(&mut f, 0, 0x0), 1, "sub-second kept");
    command(&mut f, 0x73, 0x00);
    assert_eq!(out(&mut f), 0x9C, "event table kept");
    // A version 34 stream ends the mapper state after the clock block.
    let mut v34 = bytes[..bytes.len() - 18].to_vec();
    v34.push(0xEE);
    let mut r = crate::state::Reader::new(&v34);
    r.set_version(34);
    let mut g = tama5();
    g.read_state(&mut r).unwrap();
    assert_eq!(r.u8().unwrap(), 0xEE, "the next field starts after it");
    command(&mut g, 0x43, 0x00);
    command(&mut g, 0x47, 0x00);
    assert_eq!(out(&mut g), 0x12);
}
