// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! SNES S-DSP `ADSR1`/`ADSR2`/`GAIN` <-> SF2 volume-envelope generators.
//!
//! **This mapping is best-effort and lossy** (documented per-field below) —
//! the SNES envelope hardware is a rate-gated multiplicative ramp, not the
//! linear-in-dB attack/decay/sustain/release model SF2 uses, so this is an
//! approximation, not a bit-exact inverse.
//!
//! Each SNES rate becomes the time its phase takes end to end, from the
//! S-DSP's rate periods ([`RATE_PERIOD`], samples per step at 32 kHz): an
//! attack climbs 0 → `$7FF` in 64 steps of +32 (2 steps of +1024 at A = 15);
//! the decay rate and the sustain rate are timed as the whole exponential
//! fall `$7FF` → 0. The sustain rate has no SF2 field of its own and becomes
//! the release time. The inverse picks the nearest rate in timecents, so
//! every ADSR setting round-trips exactly.

use crate::reader::VolEnv;
use slopgb_snes_apu::dsp::RATE_PERIOD;

/// Output samples per second (fullsnes "Low Level Timings").
const SAMPLE_RATE: f64 = 32_000.0;
/// SF2 timecent limits for the envelope times (SF2 2.04 §8.1.3).
const TC_MIN: i16 = -12_000;
const TC_MAX: i16 = 8_000;

/// Steps of the exponential decrease, level - (((level - 1) >> 8) + 1), from
/// `$7FF` to 0.
const EXP_STEPS: u32 = {
    let (mut level, mut steps) = (0x7FFi32, 0);
    while level > 0 {
        level -= ((level - 1) >> 8) + 1;
        steps += 1;
    }
    steps
};

/// `steps` steps of rate `rate` in timecents; rate 0 (never) is the longest.
fn rate_tc(rate: usize, steps: u32) -> i16 {
    let period = RATE_PERIOD[rate];
    if period == 0 {
        return TC_MAX;
    }
    let seconds = f64::from(steps) * f64::from(period) / SAMPLE_RATE;
    (1200.0 * seconds.log2())
        .round()
        .clamp(f64::from(TC_MIN), f64::from(TC_MAX)) as i16
}

fn attack_tc(a: u8) -> i16 {
    rate_tc(usize::from(a) * 2 + 1, if a == 15 { 2 } else { 64 })
}

fn decay_tc(d: u8) -> i16 {
    rate_tc(usize::from(d) * 2 + 16, EXP_STEPS)
}

fn sustain_rate_tc(sr: u8) -> i16 {
    rate_tc(usize::from(sr), EXP_STEPS)
}

/// Decay ends at level >> 8 <= SL, about (SL + 1)/8 of full scale.
fn sustain_cb(sl: u8) -> i16 {
    (-200.0 * ((f64::from(sl) + 1.0) / 8.0).log10()).round() as i16
}

/// The setting in `0..n` whose value under `f` is nearest `want`.
fn nearest(n: u8, want: i16, f: impl Fn(u8) -> i16) -> u8 {
    (0..n)
        .min_by_key(|&v| (i32::from(f(v)) - i32::from(want)).abs())
        .expect("n > 0")
}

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
pub fn adsr_to_vol_env(adsr1: u8, adsr2: u8) -> VolEnv {
    if adsr1 & 0x80 == 0 {
        return VolEnv::default();
    }
    VolEnv {
        attack_tc: attack_tc(adsr1 & 0xF),
        decay_tc: decay_tc(adsr1 >> 4 & 7),
        sustain_cb: sustain_cb(adsr2 >> 5),
        release_tc: sustain_rate_tc(adsr2 & 0x1F),
        ..VolEnv::default()
    }
}

/// The inverse: a [`VolEnv`] -> `(ADSR1, ADSR2)`, always in ADSR mode
/// (`ADSR1` bit 7 set) — GAIN-mode envelopes are not synthesized on import.
/// `delayVolEnv`/`holdVolEnv` have no SNES-hardware equivalent and are
/// dropped (lossy).
///
/// Called by `import_sf2` in `mapping.rs`, once per parsed SF2 instrument; the
/// caller writes the two bytes into that row's `ADSR1`/`ADSR2` slots of the
/// N-SPC instrument table.
pub fn vol_env_to_adsr(vol_env: &VolEnv) -> (u8, u8) {
    let a = nearest(16, vol_env.attack_tc, attack_tc);
    let d = nearest(8, vol_env.decay_tc, decay_tc);
    let sl = nearest(8, vol_env.sustain_cb, sustain_cb);
    let sr = nearest(32, vol_env.release_tc, sustain_rate_tc);
    (0x80 | d << 4 | a, sl << 5 | sr)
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
