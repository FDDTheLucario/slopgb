// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Game Boy Camera on the whole machine: the bus routes A000-BFFF to the
//! camera and the M-cycle clock drives its capture timer.

use super::*;

/// `ld a,10 ; ld (4000),a` (map the registers), `ld a,FF ; ld (A006),a`
/// (matrix cell (0,0) low threshold), `ld a,03 ; ld (A000),a` (trigger),
/// `poll: ld a,(A000) ; and 01 ; jr nz,poll ; ld b,b ; jr -2`.
fn camera_rom() -> Vec<u8> {
    let mut rom = exc_rom(&[
        0x3E, 0x10, 0xEA, 0x00, 0x40, //
        0x3E, 0xFF, 0xEA, 0x06, 0xA0, //
        0x3E, 0x03, 0xEA, 0x00, 0xA0, //
        0xFA, 0x00, 0xA0, 0xE6, 0x01, 0x20, 0xF9, //
        0x40, 0x18, 0xFE,
    ]);
    rom[0x147] = 0xFC;
    rom[0x149] = 0x04;
    rom
}

const POLL: u16 = 0x010F;
const DONE: u16 = 0x0116;

#[test]
fn camera_capture_runs_on_the_machine_clock() {
    let mut gb = GameBoy::new(Model::Dmg, camera_rom()).unwrap();
    assert!(gb.has_camera());
    assert_eq!(gb.run_until_breakpoint(&[POLL], 100), Some(POLL));
    let t0 = gb.cycles();
    assert_eq!(gb.run_until_breakpoint(&[DONE], 100_000), Some(DONE));
    // Exposure 0 with N clear: 32446 + 512 PHI = M-cycles; the 9-cycle
    // poll loop adds at most one lap.
    let m_cycles = (gb.cycles() - t0) / 4;
    assert!((32958..32958 + 12).contains(&m_cycles), "{m_cycles}");
    // The default flat field reads the 112 dark level at exposure 0: below
    // cell (0,0)'s FF threshold (black at x = 0 and 4), above the zeros
    // elsewhere (white).
    assert_eq!(gb.debug_read_banked(0, 0xA100), 0x88);
    assert_eq!(gb.debug_read_banked(0, 0xA101), 0x88);
}

#[test]
fn camera_image_setter_is_inert_on_other_carts() {
    let mut gb = GameBoy::new(Model::Dmg, write_c000_rom()).unwrap();
    assert!(!gb.has_camera());
    gb.set_camera_image(&[0; CAMERA_SENSOR_W * CAMERA_SENSOR_H]);
    gb.run_frame();
    assert_eq!(gb.debug_read(0xC000), 0x42);
}
