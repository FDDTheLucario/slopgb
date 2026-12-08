// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Noise-channel unit behaviours (docs/rederivation/apu.md §Noise channel).

use super::*;

#[test]
fn the_dmg_noise_counter_counts_from_power_up() {
    // Die sheet 20: only the APU reset stops the DMG's divider, so a machine
    // that starts powered counts at once (r = 0: one count per two 2 MHz
    // cycles). The CGB's waits for a trigger.
    let mut dmg = H::dmg();
    let mut cgb = H::cgb();
    dmg.ticks(8);
    cgb.ticks(8);
    assert_eq!(dmg.apu.units.ch4.counter, 8);
    assert_eq!(cgb.apu.units.ch4.counter, 0);
}

#[test]
fn a_noise_trigger_does_not_hold_the_envelope_counter() {
    // Oracle only: the pulse channels' restart holds the period counter for
    // two 2 MHz cycles; channel 4's restart takes the next stage-2 fall.
    let mut h = H::cgb();
    h.w(0xFF21, 0xF1);
    h.w(0xFF23, 0x80);
    assert_eq!(h.apu.units.ch4.env.hold, 0);
    h.w(0xFF12, 0xF1);
    h.w(0xFF14, 0x80);
    assert_ne!(h.apu.units.ch1.env.hold, 0);
}
