// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The CGB the suite's CGB references were captured on, as far as those
//! references show it.
//!
//! Power-on OBJ palette RAM differs unit to unit
//! (`docs/hardware-state/power-on-ram.md`). A reference that displays an OBJ
//! colour its ROM never writes shows that unit's power-on value, so the
//! machine judged against it must start with the same value. Measured over
//! the v7.0 corpus (2026-12-07): complementing all 64 OBJ palette bytes
//! changes the judged frame of three cases and the verdict of no other, and
//! complementing one entry at a time moves those three only through OBJ
//! palette 0 colour 2. That entry is installed; the others keep the pinned
//! power-on model.

use super::*;
use crate::common::framecmp;
use slopgb_core::SCREEN_W;

/// An OBJ palette entry a reference picture displays though its ROM never
/// writes it.
struct ShownColour {
    palette: usize,
    colour: usize,
    /// BGR555, as OCPD takes it (low byte first).
    value: u16,
    picture: &'static str,
    /// `(x, y)` of a pixel showing it.
    pixel: (usize, usize),
}

/// `scx_during_m3_spx2`, `scx_during_m3_spx2_ds` and
/// `scx_attrib_during_m3_spx2_ds` [Cgb] show colour 2 of OBJ palette 0 at
/// x = 0 on lines 0-7 and never write that palette.
const SHOWN_OBJ_COLOURS: [ShownColour; 1] = [ShownColour {
    palette: 0,
    colour: 2,
    value: 0x4261,
    picture: "gambatte/scx_during_m3/scx_during_m3_spx2_cgb04c.png",
    pixel: (0, 0),
}];

/// A machine for one case: [`harness::boot`], then on a CGB running a
/// CGB-flagged cart (header `$143` bit 7, Pan Docs "CGB Flag") the colours
/// of [`SHOWN_OBJ_COLOURS`], written through OCPS/OCPD with OCPS restored.
/// Bit 15 of each entry is never displayed and keeps the power-on model's
/// value. In DMG compatibility mode the cart cannot reach OBJ palette RAM and
/// neither does this.
pub(super) fn boot_on_reference_unit(rom: &[u8], model: Model) -> GameBoy {
    let mut gb = harness::boot(rom, model);
    if model.is_cgb() && rom.get(0x143).is_some_and(|flag| flag & 0x80 != 0) {
        let ocps = gb.debug_read(0xFF6A);
        for shown in &SHOWN_OBJ_COLOURS {
            let index = 8 * shown.palette + 2 * shown.colour;
            let [lo, hi] = shown.value.to_le_bytes();
            let hi = hi | (gb.cgb_palette_ram().1[index + 1] & 0x80);
            gb.debug_write(0xFF6A, 0x80 | index as u8);
            gb.debug_write(0xFF6B, lo);
            gb.debug_write(0xFF6B, hi);
            let ram = gb.cgb_palette_ram().1;
            assert_eq!(ram[index..index + 2], [lo, hi], "OBJ palette write dropped");
        }
        gb.debug_write(0xFF6A, ocps);
    }
    gb
}

/// Each installed entry is the one 15-bit colour the howto's conversion
/// ("Screenshot Colors") maps to its cited reference pixel.
#[test]
fn reference_obj_palette_entries_match_their_pngs() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "reference_obj_palette_entries_match_their_pngs",
            "game-boy-test-roms collection not present",
        );
        return;
    };
    for shown in &SHOWN_OBJ_COLOURS {
        let (png, (x, y)) = (shown.picture, shown.pixel);
        let img = common::png::load_png(&root.join(png)).unwrap_or_else(|e| panic!("{png}: {e}"));
        let [r, g, b] = img.rgb[y * SCREEN_W + x];
        let want = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
        let colours: Vec<u16> = (0..0x8000u16)
            .filter(|&c| {
                let [r5, g5, b5] = [c & 0x1F, (c >> 5) & 0x1F, (c >> 10) & 0x1F].map(u32::from);
                framecmp::gambatte_rgb((r5 << 19) | (g5 << 11) | (b5 << 3)) == want
            })
            .collect();
        assert_eq!(
            colours,
            [shown.value],
            "{png} ({x}, {y}) #{want:06X}: OBJ palette {} colour {}",
            shown.palette,
            shown.colour
        );
    }
}
