// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The DMG0 boot tile the oracle leaves (`docs/rederivation/boot-and-power-on-data.md`).

/// VRAM tile $19 as the oracle's DMG0 boot leaves it: the ® tile, low
/// bitplane only. This tree's DMG0 leaves it clear, the one difference the
/// 2026-12-08 decision exempts (docs/rederivation/boot-and-power-on-data.md,
/// de-bias item 16): [`local_machine`] gives a DMG0 these bytes at power-on.
pub(super) const ORACLE_DMG0_TILE_19: [u8; 16] = [
    0x3C, 0, 0x42, 0, 0xB9, 0, 0xA5, 0, 0xB9, 0, 0xA5, 0, 0x42, 0, 0x3C, 0,
];
