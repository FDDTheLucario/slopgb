// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Game Boy Camera (type 0xFC) unit tests. Sources: Pan Docs "Game Boy
//! Camera" and AntonioND, "Game Boy Camera Technical Information" v1.1.1
//! (gbcam-rev-engineer, §2 MBC/registers/timing, §3 sensor, §4 emulation).

use super::super::camera::{CAM_REGS, dither, sensor_output};
use super::*;

const PIXELS: usize = CAMERA_SENSOR_W * CAMERA_SENSOR_H;
const OUT_W: usize = 128;
const OUT_H: usize = 112;

/// The real cart: 1 MiB ROM (64 banks), 128 KiB RAM (size code 4).
fn cam() -> Cartridge {
    cart(0xFC, 64, 4)
}

fn map_regs(c: &mut Cartridge) {
    c.write_rom(0x4000, 0x10);
}

/// Exposure 0x1800 makes the documented sensor stage the identity plus the
/// 112 dark level: `128 + (L * 0x1800 / 0x300 - 128) / 8 = 112 + L`.
fn regs_with_exposure_1800() -> [u8; CAM_REGS] {
    let mut r = [0u8; CAM_REGS];
    r[0] = 0x02; // A000 bits 1-2 = 01: positive 1-D kernel (P=1, M=0)
    r[2] = 0x18;
    r
}

fn flat(l: u8) -> Vec<u8> {
    vec![l; PIXELS]
}

/// Sensor-stage output at output pixel (x, y) (sensor row y + 8).
fn at(out: &[u8], x: usize, y: usize) -> u8 {
    out[y * OUT_W + x]
}

/// The 2bpp colour of output pixel (x, y) in a 16×14-tile buffer.
fn colour(tiles: &[u8], x: usize, y: usize) -> u8 {
    let base = ((y / 8) * 16 + x / 8) * 16 + (y % 8) * 2;
    let bit = 7 - (x % 8);
    ((tiles[base] >> bit) & 1) | (((tiles[base + 1] >> bit) & 1) << 1)
}

fn tick_n(c: &mut Cartridge, n: u32) {
    for _ in 0..n {
        c.tick_phi();
    }
}

fn busy(c: &Cartridge) -> bool {
    c.read_ram_idle(0xA000) & 1 != 0
}

// --- header + banking ---

#[test]
fn camera_header_accepted_with_battery_and_128k_ram() {
    let c = cam();
    assert!(c.has_camera());
    assert_eq!(c.ram_len(), 0x20000);
    assert_eq!(c.save_data().map(|s| s.len()), Some(0x20000));
    assert!(!cart(0x19, 2, 0).has_camera());
}

#[test]
fn camera_rom_bank_is_six_bits_and_bank_0_maps() {
    let mut c = cam();
    assert_eq!(bank_at(&c, 0x4000), 1, "initial bank 01");
    c.write_rom(0x2000, 0x00);
    assert_eq!(bank_at(&c, 0x4000), 0, "bank 0 is selectable");
    c.write_rom(0x3FFF, 0x3F);
    assert_eq!(bank_at(&c, 0x4000), 0x3F);
    c.write_rom(0x2000, 0x45);
    assert_eq!(bank_at(&c, 0x4000), 0x05, "bits 6-7 ignored");
    assert_eq!(bank_at(&c, 0x0000), 0);
}

#[test]
fn camera_ram_banks_0_to_15() {
    let mut c = cam();
    c.write_rom(0x0000, 0x0A);
    for bank in 0..16u8 {
        c.write_rom(0x4000, bank);
        c.write_ram(0xA123, bank ^ 0x5A);
    }
    for bank in 0..16u8 {
        c.write_rom(0x4000, bank);
        assert_eq!(c.read_ram_idle(0xA123), bank ^ 0x5A, "bank {bank}");
    }
}

#[test]
fn camera_ram_reads_ignore_ramg_but_writes_need_it() {
    let mut c = cam();
    c.write_ram(0xA000, 0x11);
    assert_eq!(c.read_ram_idle(0xA000), 0xFF, "write dropped with RAM off");
    c.write_rom(0x0000, 0x0A);
    c.write_ram(0xA000, 0x22);
    c.write_rom(0x0000, 0x00);
    assert_eq!(c.read_ram_idle(0xA000), 0x22, "reads are always enabled");
}

#[test]
fn camera_bank_bit_4_maps_registers_mirrored_every_0x80() {
    let mut c = cam();
    c.write_rom(0x4000, 0x1F);
    c.write_ram(0xA000, 0x06);
    for addr in [0xA000, 0xA080, 0xB000, 0xBF80] {
        assert_eq!(c.read_ram_idle(addr), 0x06, "{addr:#06X}");
    }
    c.write_ram(0xA100, 0x04);
    assert_eq!(c.read_ram_idle(0xA000), 0x04, "A100 mirrors A000");
}

#[test]
fn camera_registers_are_write_only_except_a000_low_bits() {
    let mut c = cam();
    map_regs(&mut c);
    c.write_ram(0xA000, 0xFE);
    assert_eq!(c.read_ram_idle(0xA000), 0x06, "bits 3-7 read 0");
    for addr in [0xA001, 0xA005, 0xA006, 0xA035, 0xA036, 0xA07F] {
        c.write_ram(addr, 0xFF);
        assert_eq!(c.read_ram_idle(addr), 0x00, "{addr:#06X}");
    }
}

#[test]
fn camera_register_writes_ignore_ramg() {
    let mut c = cam();
    map_regs(&mut c);
    c.write_ram(0xA000, 0x04);
    assert_eq!(c.read_ram_idle(0xA000), 0x04);
}

// --- capture timing ---

/// AntonioND §2.3: `CYCLES = 32446 + (N ? 0 : 512) + 16 * exposure` PHI
/// (CPU M-cycle) clocks, bit 0 of A000 reading 1 throughout.
fn assert_busy_for(a001: u8, exposure: u16, cycles: u32) {
    let mut c = cam();
    map_regs(&mut c);
    c.write_ram(0xA001, a001);
    c.write_ram(0xA002, (exposure >> 8) as u8);
    c.write_ram(0xA003, exposure as u8);
    c.write_ram(0xA000, 0x03);
    assert!(busy(&c));
    tick_n(&mut c, cycles - 1);
    assert!(busy(&c), "still busy one cycle before the end");
    c.tick_phi();
    assert!(!busy(&c), "done after {cycles} cycles");
    assert_eq!(c.read_ram_idle(0xA000), 0x02, "bits 1-2 stay as written");
}

#[test]
fn camera_capture_time_with_n_clear() {
    assert_busy_for(0x00, 0x0010, 32446 + 512 + 16 * 0x10);
}

#[test]
fn camera_capture_time_with_n_set() {
    assert_busy_for(0x80, 0x0030, 32446 + 16 * 0x30);
}

#[test]
fn camera_ram_reads_zero_and_ignores_writes_while_busy() {
    let mut c = cam();
    c.write_rom(0x0000, 0x0A);
    c.write_rom(0x4000, 0x03);
    c.write_ram(0xA000, 0x77);
    map_regs(&mut c);
    c.write_ram(0xA000, 0x01);
    c.write_rom(0x4000, 0x03);
    assert_eq!(
        c.read_ram_idle(0xA000),
        0x00,
        "RAM reads 00 while capturing"
    );
    c.write_ram(0xA000, 0x55);
    map_regs(&mut c);
    tick_n(&mut c, 40_000);
    assert!(!busy(&c));
    c.write_rom(0x4000, 0x03);
    assert_eq!(
        c.read_ram_idle(0xA000),
        0x77,
        "write during capture ignored"
    );
}

#[test]
fn camera_stop_pauses_and_restart_resumes_with_old_parameters() {
    let mut c = cam();
    map_regs(&mut c);
    c.write_ram(0xA001, 0x80);
    let total = 32446;
    c.write_ram(0xA000, 0x01);
    tick_n(&mut c, 1000);
    c.write_ram(0xA000, 0x00);
    assert!(!busy(&c), "a 0 write stops the capture");
    c.write_rom(0x4000, 0x00);
    assert_ne!(c.read_ram_idle(0xA000), 0x00, "RAM readable once stopped");
    map_regs(&mut c);
    tick_n(&mut c, 5000);
    // A longer exposure written now must not lengthen the resumed capture.
    c.write_ram(0xA002, 0xFF);
    c.write_ram(0xA000, 0x01);
    tick_n(&mut c, total - 1000 - 1);
    assert!(busy(&c));
    c.tick_phi();
    assert!(!busy(&c), "resumed capture ends on the old schedule");
}

// --- sensor stage (AntonioND §3.2 + §4) ---

#[test]
fn sensor_dark_level_is_112_and_exposure_scales_linearly() {
    let mut r = regs_with_exposure_1800();
    let out = sensor_output(&r, &flat(0));
    assert_eq!(at(&out, 0, 0), 112, "no light = dark level");
    let out = sensor_output(&r, &flat(40));
    assert_eq!(at(&out, 10, 10), 152);
    let out = sensor_output(&r, &flat(200));
    assert_eq!(at(&out, 10, 10), 255, "saturates");
    r[2] = 0x00;
    let out = sensor_output(&r, &flat(255));
    assert_eq!(at(&out, 10, 10), 112, "zero exposure reads optical black");
}

#[test]
fn sensor_invert_bit_flips_the_signal() {
    let mut r = regs_with_exposure_1800();
    r[4] = 0x08;
    let out = sensor_output(&r, &flat(40));
    assert_eq!(at(&out, 3, 3), 255 - 152);
}

#[test]
fn sensor_output_crops_the_middle_112_rows() {
    let r = regs_with_exposure_1800();
    let mut img = flat(16);
    img[8 * CAMERA_SENSOR_W + 5] = 30; // sensor row 8
    img[119 * CAMERA_SENSOR_W + 6] = 31; // sensor row 119
    let out = sensor_output(&r, &img);
    assert_eq!(out.len(), OUT_W * OUT_H);
    assert_eq!(at(&out, 5, 0), 142);
    assert_eq!(at(&out, 6, 111), 143);
}

/// Sensor rows carry L = row, so the signed signal at row y is y - 16.
fn vertical_ramp() -> Vec<u8> {
    (0..PIXELS).map(|i| (i / CAMERA_SENSOR_W) as u8).collect()
}

#[test]
fn one_d_kernel_follows_a000_bits_1_and_2() {
    let mut r = regs_with_exposure_1800();
    let img = vertical_ramp();
    // 011: P=1 M=0, positive.
    assert_eq!(at(&sensor_output(&r, &img), 0, 10), 128 + 18 - 16);
    // 001: P=0 M=1, negative.
    r[0] = 0x00;
    assert_eq!(at(&sensor_output(&r, &img), 0, 10), 128 - (18 - 16));
    // 101 / 111: P=1 M=2, the row minus the row below.
    for a000 in [0x04, 0x06] {
        r[0] = a000;
        assert_eq!(at(&sensor_output(&r, &img), 0, 10), 127, "{a000:#x}");
    }
}

#[test]
fn n_bit_disables_the_one_d_kernel() {
    let mut r = regs_with_exposure_1800();
    r[0] = 0x00; // negative 1-D kernel, ignored with N=1
    r[1] = 0x80;
    assert_eq!(at(&sensor_output(&r, &vertical_ramp()), 0, 10), 130);
}

/// A flat field at signal 0 with one pixel at +10 (sensor (64, 64), output
/// (64, 56)).
fn spike() -> Vec<u8> {
    let mut img = flat(16);
    img[64 * CAMERA_SENSOR_W + 64] = 26;
    img
}

fn edge_regs(a001: u8, a004: u8) -> [u8; CAM_REGS] {
    let mut r = regs_with_exposure_1800();
    r[1] = a001;
    r[4] = a004;
    r
}

#[test]
fn two_d_enhancement_and_extraction() {
    // N=1 VH=11, alpha = 100% (E=010).
    let out = sensor_output(&edge_regs(0xE0, 0x20), &spike());
    assert_eq!(at(&out, 64, 56), 128 + 10 + 40, "P + (4P - sum) * a");
    assert_eq!(at(&out, 64, 55), 128 - 10);
    assert_eq!(at(&out, 63, 56), 128 - 10);
    assert_eq!(at(&out, 63, 55), 128, "diagonals untouched");
    let out = sensor_output(&edge_regs(0xE0, 0xA0), &spike());
    assert_eq!(at(&out, 64, 56), 128 + 40, "extraction drops P");
    assert_eq!(at(&out, 64, 57), 128 - 10);
}

#[test]
fn horizontal_and_vertical_kernels() {
    // N=0 VH=01: horizontal enhancement, then the positive 1-D kernel.
    let out = sensor_output(&edge_regs(0x20, 0x20), &spike());
    assert_eq!(at(&out, 64, 56), 128 + 10 + 20);
    assert_eq!(at(&out, 65, 56), 128 - 10);
    assert_eq!(at(&out, 64, 57), 128, "vertical neighbours untouched");
    // N=1 VH=10: vertical enhancement.
    let out = sensor_output(&edge_regs(0xC0, 0x20), &spike());
    assert_eq!(at(&out, 64, 57), 128 - 10);
    assert_eq!(at(&out, 65, 56), 128, "horizontal neighbours untouched");
}

#[test]
fn edge_ratio_table_and_clamp() {
    // E=000: alpha 50%.
    let out = sensor_output(&edge_regs(0xE0, 0x00), &spike());
    assert_eq!(at(&out, 64, 56), 128 + 10 + 20);
    // E=111: alpha 500% saturates.
    let out = sensor_output(&edge_regs(0xE0, 0x70), &spike());
    assert_eq!(at(&out, 64, 56), 255);
    assert_eq!(at(&out, 64, 55), 128 - 50);
}

#[test]
fn extraction_without_a_kernel_outputs_a_constant() {
    // N=0 VH=00 E3=1: AntonioND's cart outputs one colour (§4).
    let out = sensor_output(&edge_regs(0x00, 0x80), &vertical_ramp());
    assert!(out.iter().all(|&v| v == 128));
}

// --- controller matrix + tiles ---

fn uniform_matrix(lo: u8, mid: u8, hi: u8) -> [u8; CAM_REGS] {
    let mut r = [0u8; CAM_REGS];
    for cell in r[6..].chunks_exact_mut(3) {
        cell.copy_from_slice(&[lo, mid, hi]);
    }
    r
}

#[test]
fn matrix_maps_levels_to_shades() {
    let r = uniform_matrix(0x40, 0x80, 0xC0);
    let mut levels = vec![0u8; OUT_W * OUT_H];
    for (x, v) in [
        (0, 0x3F),
        (1, 0x40),
        (2, 0x7F),
        (3, 0x80),
        (4, 0xBF),
        (5, 0xC0),
    ] {
        levels[x] = v;
    }
    let tiles = dither(&r, &levels);
    let got: Vec<u8> = (0..6).map(|x| colour(&tiles, x, 0)).collect();
    assert_eq!(got, [3, 2, 2, 1, 1, 0]);
}

#[test]
fn matrix_all_zero_is_white_and_equal_thresholds_are_two_tone() {
    let tiles = dither(&[0; CAM_REGS], &vec![0; OUT_W * OUT_H]);
    assert!(tiles.iter().all(|&b| b == 0), "00 thresholds: all white");
    let r = uniform_matrix(0x92, 0x92, 0x92);
    let levels: Vec<u8> = (0..OUT_W * OUT_H).map(|i| (i % 256) as u8).collect();
    let tiles = dither(&r, &levels);
    for x in 0..OUT_W {
        assert!(matches!(colour(&tiles, x, 0), 0 | 3));
    }
}

#[test]
fn matrix_cell_follows_x_and_y_mod_4() {
    let mut r = [0u8; CAM_REGS];
    // Cell (x=1, y=2) = A021-A023 (6 + (2 * 4 + 1) * 3 = 0x21).
    r[0x21..0x24].copy_from_slice(&[0xFF, 0xFF, 0xFF]);
    let tiles = dither(&r, &vec![0x80; OUT_W * OUT_H]);
    for (x, y) in [(1, 2), (5, 2), (1, 6), (125, 110)] {
        assert_eq!(colour(&tiles, x, y), 3, "({x},{y})");
    }
    for (x, y) in [(0, 2), (1, 1), (2, 2), (1, 3)] {
        assert_eq!(colour(&tiles, x, y), 0, "({x},{y})");
    }
}

#[test]
fn tiles_are_16_wide_rows_of_2bpp() {
    let r = uniform_matrix(0x40, 0x80, 0xC0);
    let mut levels = vec![0xFF; OUT_W * OUT_H];
    levels[9 * OUT_W + 17] = 0x00; // black, tile (2, 1), row 1, bit 6
    levels[9 * OUT_W + 18] = 0x50; // colour 2, bit 5: high plane only
    let tiles = dither(&r, &levels);
    let base = (16 + 2) * 16 + 2;
    assert_eq!(tiles[base], 0b0100_0000);
    assert_eq!(tiles[base + 1], 0b0110_0000);
    assert_eq!(tiles.len(), 16 * 14 * 16);
}

// --- end to end ---

/// Program the registers through the bus: exposure 0x1800, positive, a
/// uniform matrix, then trigger and wait.
fn capture_via_bus(c: &mut Cartridge) {
    map_regs(c);
    c.write_ram(0xA002, 0x18);
    for i in 0..16 {
        let base = 0xA006 + i * 3;
        c.write_ram(base, 0x80);
        c.write_ram(base + 1, 0x90);
        c.write_ram(base + 2, 0xA0);
    }
    c.write_ram(0xA000, 0x03);
    tick_n(c, 32446 + 512 + 16 * 0x1800);
    assert!(!busy(c));
    c.write_rom(0x4000, 0x00);
}

#[test]
fn capture_writes_the_photo_to_bank_0_at_a100() {
    let mut c = cam();
    let mut img = [0u8; PIXELS];
    // Left half L=8 (level 120: black), right half L=60 (172: white).
    for (i, p) in img.iter_mut().enumerate() {
        *p = if i % CAMERA_SENSOR_W < 64 { 8 } else { 60 };
    }
    c.set_camera_image(&img);
    capture_via_bus(&mut c);
    assert_eq!(c.read_ram_idle(0xA0FF), 0xFF, "below A100 untouched");
    assert_eq!(
        c.read_ram_idle(0xA100),
        0xFF,
        "tile 0 row 0 low plane: black"
    );
    assert_eq!(c.read_ram_idle(0xA101), 0xFF);
    assert_eq!(c.read_ram_idle(0xA100 + 8 * 16), 0x00, "tile 8: white");
    assert_eq!(c.read_ram_idle(0xAEFF), 0x00, "last byte of the photo");
}

#[test]
fn default_image_is_a_flat_mid_grey_field() {
    let mut c = cam();
    capture_via_bus(&mut c);
    // L = 0x80 at exposure 0x1800 -> 240, above every threshold: white.
    assert!((0xA100..0xAF00).all(|a| c.read_ram_idle(a) == 0x00));
}

#[test]
fn camera_battery_save_round_trips_a_photo() {
    let mut c = cam();
    c.set_camera_image(&[8; PIXELS]);
    capture_via_bus(&mut c);
    let save = c.save_data().unwrap();
    assert_eq!(save.len(), 0x20000);
    let mut c2 = cam();
    assert!(c2.load_save_data(&save));
    assert_eq!(c2.read_ram_idle(0xA100), 0xFF);
    assert_eq!(c2.save_data().unwrap(), save);
}

#[test]
fn camera_state_round_trips_a_capture_in_progress() {
    let mut c = cam();
    c.set_camera_image(&[8; PIXELS]);
    map_regs(&mut c);
    c.write_ram(0xA001, 0x80);
    c.write_ram(0xA002, 0x18);
    c.write_ram(0xA006, 0x90);
    c.write_ram(0xA000, 0x03);
    tick_n(&mut c, 100);
    let mut w = crate::state::Writer::new();
    c.write_state(&mut w);
    let bytes = w.into_vec();

    let mut c2 = cam();
    let mut r = crate::state::Reader::new(&bytes);
    c2.read_state(&mut r).unwrap();
    assert!(busy(&c2), "capture still running after the load");
    // The photo was taken at the trigger: a later image change (L=200 would
    // read 255, white) is ignored; L=8 reads 120 < 0x90, black.
    c2.set_camera_image(&[200; PIXELS]);
    tick_n(&mut c2, 32446 + 16 * 0x1800 - 100);
    assert!(!busy(&c2));
    c2.write_rom(0x4000, 0x00);
    assert_eq!(c2.read_ram_idle(0xA100) & 0x80, 0x80, "cell (0,0) black");
}
