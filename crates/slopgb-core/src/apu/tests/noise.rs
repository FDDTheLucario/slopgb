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

/// A running noise channel with NR43 = `reg`, the counter at `counter`
/// and the LFSR at 0, on `model`.
fn noise_at(model: Model, reg: u8, counter: u16) -> H {
    let mut h = H {
        apu: Apu::new(model),
        div: 0,
    };
    let n = &mut h.apu.units.ch4;
    n.reg = reg;
    n.on = true;
    n.counter = counter;
    n.lfsr = 0;
    h
}

/// Whether an NR43 write of `value` over `reg` with the counter at
/// `counter` clocks the LFSR on `model`.
fn nr43_clocks(model: Model, reg: u8, counter: u16, value: u8) -> bool {
    let mut h = noise_at(model, reg, counter);
    h.w(0xFF22, value);
    h.apu.units.ch4.lfsr != 0
}

#[test]
fn an_nr43_write_on_cgb_e_clocks_when_the_select_output_rises() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 3): the
    // output compared is the selected counter bit, or for a select below 8
    // bit 7 (old value in 15-bit mode) or bit 6 (7-bit mode) too.
    let e = Model::CgbE;
    assert!(nr43_clocks(e, 0x00, 0x002, 0x10), "bit 0 low, bit 1 high");
    assert!(!nr43_clocks(e, 0x00, 0x001, 0x10), "bit 0 high: no rise");
    assert!(!nr43_clocks(e, 0x00, 0x082, 0x10), "bit 7 holds both high");
    assert!(nr43_clocks(e, 0x08, 0x082, 0x18), "7-bit mode reads bit 6");
    assert!(!nr43_clocks(e, 0x08, 0x042, 0x18), "bit 6 holds both high");
    assert!(nr43_clocks(e, 0x80, 0x080, 0x00), "select 8 ignores bit 7");
    assert!(!nr43_clocks(e, 0x00, 0x002, 0x00), "same value: no edge");
}

#[test]
fn an_nr43_write_on_the_agb_compares_the_selected_bit_alone() {
    assert!(nr43_clocks(Model::Agb, 0x00, 0x082, 0x10));
    assert!(!nr43_clocks(Model::Agb, 0x00, 0x083, 0x10));
}

#[test]
fn an_nr43_write_on_the_dmg_and_cgb_c_clocks_on_the_new_selects_level() {
    // Oracle only: clocks when counter & mask(new select) != 0, mask = the
    // selected stage, the stage 8 above, stage 7 below select 8, and stage 3
    // for selects 1 and 2.
    for model in [Model::Dmg, Model::Cgb] {
        assert!(nr43_clocks(model, 0x00, 0x001, 0x00), "{model:?}: bit 0");
        assert!(!nr43_clocks(model, 0x00, 0x002, 0x00), "{model:?}: bit 1");
        assert!(nr43_clocks(model, 0x00, 0x080, 0x00), "{model:?}: bit 7");
        assert!(nr43_clocks(model, 0x00, 0x100, 0x00), "{model:?}: bit 8");
        assert!(!nr43_clocks(model, 0x00, 0x200, 0x00), "{model:?}: bit 9");
        assert!(
            nr43_clocks(model, 0x00, 0x008, 0x10),
            "{model:?}: s1, bit 3"
        );
        assert!(
            nr43_clocks(model, 0x00, 0x200, 0x10),
            "{model:?}: s1, bit 9"
        );
        assert!(
            !nr43_clocks(model, 0x00, 0x008, 0x40),
            "{model:?}: s4, bit 3"
        );
        assert!(
            nr43_clocks(model, 0x00, 0x1000, 0x40),
            "{model:?}: s4, bit 12"
        );
        assert!(
            !nr43_clocks(model, 0x00, 0x080, 0x80),
            "{model:?}: s8, bit 7"
        );
    }
}

#[test]
fn a_dmg_nr43_clock_out_of_7_bit_mode_writes_bit_6() {
    // Oracle only: `channel_4_lfsr_7_15` on `cgb` (7-bit to 15-bit), and the
    // same writes on `dmg`.
    let mut h = noise_at(Model::Dmg, 0x08, 0x001);
    h.w(0xFF22, 0x00);
    assert_eq!(h.apu.units.ch4.lfsr, 0x4040);
}

#[test]
fn a_cgb_c_double_speed_shift_above_select_0_lands_a_cycle_late() {
    // Oracle only: CPU CGB C's double-speed first counts for selects 1-3
    // sit one cycle behind select 0's.
    let mut n = crate::apu::noise::Noise::new();
    n.reg = 0x10;
    n.on = true;
    n.counter = 1;
    n.divider = 1;
    n.cycle(false, true);
    assert_eq!((n.counter, n.lfsr), (2, 0), "bit 1 rose, the shift waits");
    n.cycle(false, true);
    assert_eq!(n.lfsr, 0x4000, "the next 2 MHz edge shifts");
    let mut n = crate::apu::noise::Noise::new();
    n.reg = 0x00;
    n.on = true;
    n.divider = 1;
    n.cycle(false, true);
    assert_eq!(n.lfsr, 0x4000, "select 0 shifts at once");
}

#[test]
fn cgb_c_double_speed_r0_first_count_follows_the_inverted_phase() {
    // Oracle only: `channel_4_align` on `cgb` (first `$F0` at `$1E` nops
    // for an even power-on-to-trigger distance, `$1D` for an odd one).
    assert_eq!(
        crate::apu::noise::first_count(Revision::CgbC, 0, 0, false, true),
        (7, 0)
    );
    assert_eq!(
        crate::apu::noise::first_count(Revision::CgbC, 0, 0, true, true),
        (6, 0)
    );
}
