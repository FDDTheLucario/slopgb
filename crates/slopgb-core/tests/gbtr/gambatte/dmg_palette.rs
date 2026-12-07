// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The twelve DMG palette kernels the matrix does not judge: their reference
//! picture is not what a DMG shows. Each is run here against what it does
//! show (docs/hardware-state/line-start-timeline.md, "Palette writes on the
//! DMG").

use super::*;
use crate::common::png;
use slopgb_core::SCREEN_PIXELS;

/// `_dmg08.png` lacks the blend pixel. Every line writes BGP `$00`, then
/// `$FF`, over an all-colour-0 background. The picture turns white on the
/// pixel popping on the `$00` write's sample dot; a DMG still reads
/// `old | new` = `$FF` there and turns white a pixel later.
///
/// * Mealybug `m3_bgp_change`, DMG-blob photograph, lines 48-63: the same
///   `ld (c),a` on the same dot (100 dots after the mode-2 dispatch starts,
///   SCX 0, colour 0 going 3 → 0) leaves x 1 dark, where
///   `dmgpalette_during_m3_4_dmg08.png` has it white.
/// * Age `m3-bg-bgp-dmgC.png` line 8, verified on a DMG-CPU-08 board (CPU C,
///   blob): that write again, black through x 1.
///
/// The picture is no capture. All 133 `_dmg08.png` and all 198 `_cgb04c.png`
/// are written alike (RGBA, a 3780 px/m `pHYs`, no other chunk), and each of
/// the seven here with a 2006 `_gba.png` beside it is that file's exact
/// negative, the ROM's two palette values having been swapped since.
pub(super) const NO_BLEND_PIXEL: [&str; 8] = [
    "gambatte/dmgpalette_during_m3/dmgpalette_during_m3_3.gb",
    "gambatte/dmgpalette_during_m3/dmgpalette_during_m3_4.gb",
    "gambatte/dmgpalette_during_m3/dmgpalette_during_m3_5.gb",
    "gambatte/dmgpalette_during_m3/dmgpalette_during_m3_scx1_4.gb",
    "gambatte/dmgpalette_during_m3/lycint_dmgpalette_during_m3_3.gb",
    "gambatte/dmgpalette_during_m3/lycint_dmgpalette_during_m3_4.gb",
    "gambatte/dmgpalette_during_m3/scx3/dmgpalette_during_m3_4.gb",
    "gambatte/dmgpalette_during_m3/scx3/dmgpalette_during_m3_5.gb",
];

/// No DMG reference exists. Beside these ROMs are a `_gba.png` and an
/// untagged `.png`, both from 2006 and neither opened by upstream's runner;
/// the `.png` is the kernel on a CGB: a CGB wakes from HALT on the LYC rise
/// one M-cycle after a DMG (`halt/lycirq_m2stat_2_dmg08_out2_cgb04c_out3`)
/// and CPU CGB C draws no blend.
pub(super) const CGB_PICTURE: [&str; 4] = [
    "gambatte/halt/lycint_dmgpalette_during_m3_1.gb",
    "gambatte/halt/lycint_dmgpalette_during_m3_2.gb",
    "gambatte/halt/lycint_dmgpalette_during_m3_3.gb",
    "gambatte/halt/lycint_dmgpalette_during_m3_4.gb",
];

/// True for the twelve ROMs of this module, which plan no matrix case.
pub(super) fn judged_apart(rom_path: &Path) -> bool {
    NO_BLEND_PIXEL
        .iter()
        .chain(&CGB_PICTURE)
        .any(|rel| rom_path.ends_with(rel))
}

const BLACK: [u8; 3] = [0x00; 3];
const WHITE: [u8; 3] = [0xFF; 3];

/// The suite's evaluated frame of `rel` on `model`.
fn evaluated(root: &Path, rel: &str, model: Model) -> GameBoy {
    let rom = std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
    let mut gb = harness::boot(&rom, model);
    run_to_dot(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
    gb
}

/// Each [`NO_BLEND_PIXEL`] frame is its `_dmg08.png` with the pixel a white
/// run starts on still black. A run from x 0 stands: the first pixel is
/// latched past the write and shows the written value (age
/// `m3-bg-bgp-dmgC.png` lines 9 and 21).
#[test]
fn dmg_palette_frames_are_the_dmg08_picture_plus_the_blend_pixel() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "dmg_palette blend pixel",
            "game-boy-test-roms collection not present",
        );
        return;
    };
    for rel in NO_BLEND_PIXEL {
        let gb = evaluated(&root, rel, Model::Dmg);
        let stem = rel.strip_suffix(".gb").unwrap();
        let mut img = png::load_png(&root.join(format!("{stem}_dmg08.png"))).unwrap();
        let compare = |img: &png::Image| {
            framecmp::compare_frame_image(gb.frame(), img, CgbColorMap::Identity)
        };
        assert!(compare(&img).is_err(), "{rel}: no blend pixel drawn");
        for row in img.rgb.chunks_mut(SCREEN_W) {
            // Right to left, so a pixel blackened here starts no new edge.
            for x in (1..SCREEN_W).rev() {
                if row[x] == WHITE && row[x - 1] == BLACK {
                    row[x] = BLACK;
                }
            }
        }
        compare(&img).unwrap_or_else(|e| panic!("{rel}: {e}"));
    }
}

/// Each [`CGB_PICTURE`] ROM draws its `.png` on a CGB, and on a DMG the
/// stripe its own writes give. Kernel `n` (0-based) wakes on LYC = LY and
/// writes `$FF` at sample 86 + 4n and `$00` at 250 - 4n, over BGP `$00`; a
/// pixel pops on dot 97 + x, and both writes' sample dots read `$FF`. LYC 0
/// matches in line 153, so line 0 stays white.
#[test]
fn halt_palette_kernels_draw_the_cgb_picture_on_cgb_and_the_dmg_wake_on_dmg() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "halt palette kernels",
            "game-boy-test-roms collection not present",
        );
        return;
    };
    for (n, rel) in CGB_PICTURE.into_iter().enumerate() {
        let cgb = evaluated(&root, rel, Model::Cgb);
        let picture = root.join(rel).with_extension("png");
        harness::expect_frame_png(&cgb, &picture, CgbColorMap::Identity)
            .unwrap_or_else(|e| panic!("{rel} [Cgb]: {e}"));

        let black = 86 + 4 * n..=250 - 4 * n;
        let want: Vec<[u8; 3]> = (0..SCREEN_PIXELS)
            .map(|i| {
                let (line, x) = (i / SCREEN_W, i % SCREEN_W);
                if line > 0 && black.contains(&(97 + x)) {
                    BLACK
                } else {
                    WHITE
                }
            })
            .collect();
        let dmg = evaluated(&root, rel, Model::Dmg);
        framecmp::compare_frame_rgb(dmg.frame(), &want, CgbColorMap::Identity)
            .unwrap_or_else(|e| panic!("{rel} [Dmg]: {e}"));
    }
}
