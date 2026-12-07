// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch
// Portions from snes_spc 0.9.0 SPC_DSP.cpp, Copyright (C) 2007 Shay Green,
// LGPL-2.1-or-later, used under GPL-2.0 by LGPL-2.1 section 3; translated
// to Rust and modified. See THIRD_PARTY_LICENSES.md.

//! SNES S-DSP `ADSR1`/`ADSR2`/`GAIN` <-> SF2 volume-envelope generators.
//!
//! **This mapping is best-effort and lossy** (documented per-field below) —
//! the SNES envelope hardware is a rate-gated multiplicative ramp, not the
//! linear-in-dB attack/decay/sustain/release model SF2 uses, so this is an
//! approximation, not a bit-exact inverse.
//!
//! The two envelope conversions are defined by the rederivation
//! (`docs/rederivation/snes-audio.md`).

use crate::reader::VolEnv;

/// `ADSR1`/`ADSR2`/`GAIN` -> a best-effort SF2 [`VolEnv`] (no `delayVolEnv`
/// / `holdVolEnv` concept in the SNES envelope: both left at the SF2
/// "instant" default). If `ADSR1` bit 7 is clear (a GAIN-mode envelope, not
/// ADSR), this falls back to a flat instant-attack / full-sustain envelope —
/// the GAIN ramp modes (linear/exponential increase or decrease) are not
/// modeled at all.
///
/// Called by `export_sf2` in `mapping.rs`, once per instrument-table entry,
/// with that entry's `ADSR1`/`ADSR2` bytes; the caller stores the returned
/// envelope in the exported SF2 instrument's `vol_env`.
pub fn adsr_to_vol_env(_adsr1: u8, _adsr2: u8) -> VolEnv {
    todo!("rederive: snes-audio")
}

/// The inverse: a [`VolEnv`] -> `(ADSR1, ADSR2)`, always in ADSR mode
/// (`ADSR1` bit 7 set) — GAIN-mode envelopes are not synthesized on import.
/// `delayVolEnv`/`holdVolEnv` have no SNES-hardware equivalent and are
/// dropped (lossy).
///
/// Called by `import_sf2` in `mapping.rs`, once per parsed SF2 instrument; the
/// caller writes the two bytes into that row's `ADSR1`/`ADSR2` slots of the
/// N-SPC instrument table.
pub fn vol_env_to_adsr(_vol_env: &VolEnv) -> (u8, u8) {
    todo!("rederive: snes-audio")
}

/// `GAIN` -> `initialAttenuation` centibels: only meaningful for a direct
/// (bit 7 clear) gain value, linearly mapped `0..=127 -> 200..=0` cB. A
/// rate-based GAIN mode (bit 7 set) has no constant-attenuation
/// interpretation, so it maps to 0 cB (no extra attenuation) — lossy.
pub fn gain_to_attenuation_cb(gain: u8) -> i16 {
    if gain & 0x80 != 0 {
        return 0;
    }
    let level = f64::from(gain & 0x7F) / 127.0;
    ((1.0 - level) * 200.0).round() as i16
}

/// The inverse: `initialAttenuation` centibels -> a direct-mode `GAIN` byte
/// (bit 7 clear).
pub fn attenuation_cb_to_gain(cb: i16) -> u8 {
    let level = (1.0 - f64::from(cb.clamp(0, 200)) / 200.0).clamp(0.0, 1.0);
    (level * 127.0).round() as u8
}

#[cfg(test)]
#[path = "adsr_tests.rs"]
mod tests;
