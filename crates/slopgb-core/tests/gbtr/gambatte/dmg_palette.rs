// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The twelve DMG palette kernels the matrix does not run: their reference
//! picture is not what a DMG shows (docs/hardware-state/line-start-timeline.md,
//! "Palette writes on the DMG").

use super::*;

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
