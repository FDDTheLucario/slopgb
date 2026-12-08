// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Pulse-channel unit behaviours (docs/rederivation/apu.md §Pulse channels).

use super::*;

/// Channel 2 at period $700, triggered, run to the M-cycle of its first tick;
/// then NR24 = `nr24` (period high bits 1).
fn write_nr24_in_the_first_ticks_cycle(mut h: H, nr24: u8) -> u8 {
    h.w(0xFF16, 0x80);
    h.w(0xFF17, 0xF0);
    h.w(0xFF18, 0x00);
    h.w(0xFF19, 0x87);
    while h.apu.units.ch2.position == 0 {
        h.tick();
    }
    assert!(h.apu.units.ch2.since_tick <= 1);
    h.w(0xFF19, nr24);
    h.apu.units.ch2.position
}

#[test]
fn an_nrx4_write_in_a_ticks_reload_window_steps_back_unless_it_triggers() {
    // Oracle only: a trigger written in the tick's 2 MHz cycle keeps the
    // tick's step (the `ch1_init_pos_*` rows retrigger there), a plain NRx4
    // write taking the period's high bits off 7 steps the position back.
    for h in [H::dmg, H::cgb] {
        assert_eq!(write_nr24_in_the_first_ticks_cycle(h(), 0x01), 0);
        assert_eq!(write_nr24_in_the_first_ticks_cycle(h(), 0x81), 1);
    }
}
