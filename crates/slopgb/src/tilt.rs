// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! MBC7 tilt input (Options → Joypad → "MBC7 tilt"): turns the chosen host
//! input into the accelerometer offsets [`slopgb_core::GameBoy::set_tilt`]
//! takes. Each source yields a tilt in g per axis — `right` > 0 when the
//! right side of the Game Boy is lowered, `up` > 0 when its top is lowered —
//! clamped to ±1 g, the most gravity alone can give.

use winit::keyboard::KeyCode;

/// Sensor counts per g (Pan Docs "MBC7": gravity moves a reading by about
/// 0x70; Kirby Tilt 'n' Tumble's 45-degree POSITION offset is 0x4F, 0x70 x
/// sin 45°).
const ONE_G: f32 = 112.0;
/// Right-stick radius treated as centred, so a resting stick reads level.
const STICK_DEADZONE: f32 = 0.1;

/// Which host input tilts an MBC7 cart. Persisted as [`Self::name`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TiltSource {
    /// The cursor's position over the game window: the centre is level, an
    /// edge is a full 1 g tilt, and a pointer off the window reads level.
    #[default]
    Mouse,
    /// I / J / K / L tilt up / left / down / right by 1 g while held.
    Keys,
    /// The game controller's right stick (the left stick drives the D-pad).
    Stick,
}

impl TiltSource {
    #[must_use]
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Mouse => "mouse",
            Self::Keys => "keys",
            Self::Stick => "stick",
        }
    }

    /// Parse [`Self::name`]; anything else falls back to the default.
    #[must_use]
    pub(crate) fn from_name(s: &str) -> Self {
        match s {
            "keys" => Self::Keys,
            "stick" => Self::Stick,
            _ => Self::Mouse,
        }
    }

    /// The next source, for the Options dropdown's click-to-cycle.
    #[must_use]
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Mouse => Self::Keys,
            Self::Keys => Self::Stick,
            Self::Stick => Self::Mouse,
        }
    }
}

/// Sensor offsets for a tilt in g. Pan Docs "MBC7": X reads lower towards
/// the right and Y higher towards the top (checked in Kirby Tilt 'n'
/// Tumble: a lowered right side rolls Kirby right).
#[must_use]
pub(crate) fn offsets(right: f32, up: f32) -> (i16, i16) {
    let counts = |g: f32| (g.clamp(-1.0, 1.0) * ONE_G).round() as i16;
    (-counts(right), counts(up))
}

/// Mouse source: the cursor relative to the centre of a `size` window.
#[must_use]
pub(crate) fn from_cursor((x, y): (i32, i32), (w, h): (u32, u32)) -> (f32, f32) {
    let axis = |v: i32, len: u32| {
        let half = (len as f32 / 2.0).max(1.0);
        (v as f32 - half) / half
    };
    // Window y grows downward; the top of the window tilts the top down.
    (axis(x, w), -axis(y, h))
}

/// Keys source: held state per direction, in [`key_slot`] order.
#[must_use]
pub(crate) fn from_keys(held: [bool; 4]) -> (f32, f32) {
    let g = |pos: bool, neg: bool| f32::from(i8::from(pos) - i8::from(neg));
    (g(held[0], held[1]), g(held[2], held[3]))
}

/// The tilt key slot (right, left, up, down) a key drives, if any.
#[must_use]
pub(crate) fn key_slot(code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::KeyL => Some(0),
        KeyCode::KeyJ => Some(1),
        KeyCode::KeyI => Some(2),
        KeyCode::KeyK => Some(3),
        _ => None,
    }
}

/// Stick source: gilrs axis values (Y positive up) with a centre deadzone.
#[must_use]
pub(crate) fn from_stick((x, y): (f32, f32)) -> (f32, f32) {
    let dz = |v: f32| if v.abs() < STICK_DEADZONE { 0.0 } else { v };
    (dz(x), dz(y))
}

#[cfg(test)]
#[path = "tilt_tests.rs"]
mod tests;
