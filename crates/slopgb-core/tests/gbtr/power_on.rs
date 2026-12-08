// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Collection checks of the power-on RAM model
//! (docs/hardware-state/power-on-ram.md).

use slopgb_core::{CYCLES_PER_FRAME, GameBoy, Model, RamInit};

use crate::common;

/// OAM ($FE00-$FE9F) of a DMG-CPU-08 unit right after the boot ROM, measured
/// by copying $FE00-$FFFF to cart SRAM and reading the SRAM back.
const DMG08_OAM: [u8; 0xA0] = [
    0xBB, 0xD8, 0xC4, 0x04, 0xCD, 0xAC, 0xA1, 0xC7, 0x7D, 0x85, 0x15, 0xF0, 0xAD, 0x19, 0x11, 0x6A,
    0xBA, 0xC7, 0x76, 0xF8, 0x5C, 0xA0, 0x67, 0x0A, 0x7B, 0x75, 0x56, 0x3B, 0x65, 0x5C, 0x4D, 0xA3,
    0x00, 0x05, 0xD7, 0xC9, 0x1B, 0xCA, 0x11, 0x6D, 0x38, 0xE7, 0x13, 0x2A, 0xB1, 0x10, 0x72, 0x4D,
    0xA7, 0x47, 0x13, 0x89, 0x7C, 0x62, 0x5F, 0x90, 0x64, 0x2E, 0xD3, 0xEF, 0xAB, 0x01, 0x15, 0x85,
    0xE8, 0x2A, 0x6E, 0x4A, 0x1F, 0xBE, 0x49, 0xB1, 0xE6, 0x0F, 0x93, 0xE2, 0xB6, 0x87, 0x5D, 0x35,
    0xD8, 0xD4, 0x4A, 0x45, 0xCA, 0xB3, 0x33, 0x74, 0x18, 0xC1, 0x16, 0xFB, 0x8F, 0xA4, 0x8E, 0x70,
    0xCD, 0xB4, 0x4A, 0xDC, 0xE6, 0x34, 0x32, 0x41, 0xF9, 0x84, 0x6A, 0x99, 0xEC, 0x92, 0xF1, 0x8B,
    0x5D, 0xA5, 0x09, 0xCF, 0x3A, 0x93, 0xBC, 0xE0, 0x15, 0x19, 0xE4, 0xB6, 0x9A, 0x04, 0x3B, 0xC1,
    0x96, 0xB7, 0x56, 0x85, 0x6A, 0xAA, 0x1E, 0x2A, 0x80, 0xEE, 0xE7, 0x46, 0x76, 0x8B, 0x0D, 0xBA,
    0x24, 0x40, 0x42, 0x05, 0x0E, 0x04, 0x20, 0xA6, 0x5E, 0xC1, 0x97, 0x7E, 0x44, 0x05, 0x01, 0xA9,
];

/// Frame 16's XRGB bytes on DMG after `prepare`.
fn frame16(rom: &[u8], prepare: impl FnOnce(&mut GameBoy)) -> Vec<u32> {
    let mut gb = GameBoy::new(Model::Dmg, rom.to_vec()).expect("cart");
    prepare(&mut gb);
    while gb.cycles() < 16 * u64::from(CYCLES_PER_FRAME) {
        gb.step();
    }
    gb.frame().to_vec()
}

fn set_oam(gb: &mut GameBoy, oam: &[u8; 0xA0]) {
    for (i, &b) in oam.iter().enumerate() {
        gb.debug_write_banked(0, 0xFE00 + i as u16, b);
    }
    let landed: Vec<u8> = (0xFE00u16..0xFEA0).map(|a| gb.debug_read(a)).collect();
    assert_eq!(landed, oam.to_vec(), "OAM poke landed");
}

/// With LCDC.1 clear a DMG never fetches the objects its OAM scan selects, so
/// power-on OAM cannot change the frame: these `scx_during_m3` and
/// `late_wx` ROMs keep OBJ off, and their [dmg08] references were captured
/// over the OAM above, which puts entry 37 (Y=14) on lines 0-5.
#[test]
fn dmg_obj_off_frame_ignores_power_on_oam() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr("dmg_obj_off_oam", "collection not present");
        return;
    };
    for rel in [
        "gambatte/scx_during_m3/old/scx_during_m3_3.gb",
        "gambatte/scx_during_m3/old/offset_3/scx_during_m3_5.gb",
        "gambatte/scx_during_m3/scx_0060c0/scx_during_m3_3.gbc",
        "gambatte/scx_during_m3/scx_0363c0/scx_during_m3_5.gbc",
        "gambatte/window/late_wx_scx3_2_dmg08_out0_cgb04c_out3.gbc",
        "gambatte/window/late_wx_scx5_1_dmg08_cgb04c_out0.gbc",
    ] {
        let rom = std::fs::read(root.join(rel)).expect("read rom");
        let pinned = RamInit::PowerOn(common::PINNED_RAM_SEED);
        let want = frame16(&rom, |gb| {
            gb.init_ram(pinned);
            set_oam(gb, &[0; 0xA0]);
        });
        let dmg08 = frame16(&rom, |gb| {
            gb.init_ram(pinned);
            set_oam(gb, &DMG08_OAM);
        });
        assert!(dmg08 == want, "{rel}: the dmg08 OAM changed the frame");
        for seed in [1, 42, 0xDEAD_BEEF, 0x1234_5678_9ABC_DEF0] {
            let got = frame16(&rom, |gb| gb.init_ram(RamInit::PowerOn(seed)));
            assert!(got == want, "{rel}: seed {seed} changed the frame");
        }
    }
}
