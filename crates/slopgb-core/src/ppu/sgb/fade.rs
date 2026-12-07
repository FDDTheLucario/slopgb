// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The border's boot-intro / cross-fade blend (presentational).

use super::*;

impl SgbView {
    /// Advance the boot-intro / cross-fade blend by one frame: mix `fade_from`
    /// toward the freshly composited `border_fb`. Linear, settles exactly (the
    /// last frame is 100% target); a no-op once `fade` reaches 0. Blends the
    /// whole surface, inset included.
    // ponytail: whole-surface blend (the live inset briefly cross-fades too);
    // separate the artwork from the inset only if that ghosting is ever noticed.
    pub(super) fn apply_fade(&mut self) {
        if self.fade == 0 {
            return;
        }
        self.fade -= 1;
        let num = u32::from(FADE_LEN - self.fade); // 1..=FADE_LEN (0%->100% target)
        let den = u32::from(FADE_LEN);
        for i in 0..BORDER_PIXELS {
            self.border_fb[i] = lerp(self.fade_from[i], self.border_fb[i], num, den);
        }
    }
}

/// Per-channel linear blend `a -> b` at `num/den` (XRGB8888, ignores the top
/// byte). `num == den` yields `b` exactly.
fn lerp(a: u32, b: u32, num: u32, den: u32) -> u32 {
    let mix = |sh: u32| {
        let (ca, cb) = ((a >> sh) & 0xFF, (b >> sh) & 0xFF);
        ((ca * (den - num) + cb * num) / den) & 0xFF
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
}
