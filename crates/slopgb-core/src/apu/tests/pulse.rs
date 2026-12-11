// SPDX-License-Identifier: MIT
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

/// Channel 2 running at period $700 in double speed, `since` 2 MHz cycles
/// past a tick; whether an NR23 write reaches that tick's reload.
fn double_speed_reload_takes(model: Model, since: u8) -> bool {
    let mut apu = Apu::new(model);
    let u = &mut apu.units;
    u.double_speed = true;
    let ch = &mut u.ch2;
    ch.env.reg = 0xF0;
    ch.on = true;
    ch.period = 0x700;
    ch.loaded = 0x700;
    ch.since_tick = since;
    ch.countdown = ch.tick_cycles() - u16::from(since);
    apu.write(0xFF18, 0x80);
    apu.units.ch2.loaded == 0x780
}

#[test]
fn a_double_speed_reload_takes_a_write_in_the_ticks_own_cycle_only() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 4).
    for model in [Model::CgbE, Model::Agb, Model::Cgb] {
        assert!(double_speed_reload_takes(model, 0), "{model:?}");
        assert!(!double_speed_reload_takes(model, 1), "{model:?}");
    }
}

/// CPU CGB C's PCM12 nibble for pulse channel `ch` (1 or 2).
fn pcm(apu: &Apu, ch: u16) -> u8 {
    apu.pcm12() >> (4 * (ch - 1)) & 0x0F
}

/// CPU CGB C at the given speed: pulse channel `ch` at period $780 and duty
/// 0 (high at position 7 only), run to the machine cycle of the step that
/// raises its output (which reads 0 there) and retriggered in that cycle
/// (NRx4 = `$87`, the channel running).
fn retrigger_at_the_rise(ch: u16, double_speed: bool) -> Apu {
    let nrx1 = 0xFF11 + 5 * (ch - 1);
    let mut apu = Apu::new(Model::Cgb);
    for (reg, v) in (nrx1..).zip([0x00, 0xF0, 0x80, 0x87]) {
        apu.write(reg, v);
    }
    let high = |apu: &Apu| [apu.units.ch1.high, apu.units.ch2.high][usize::from(ch == 2)];
    while !high(&apu) {
        apu.tick(0, double_speed);
    }
    assert_eq!(pcm(&apu, ch), 0, "the rise's own machine cycle");
    apu.write(nrx1 + 3, 0x87);
    apu
}

/// Channel `ch`'s PCM12 nibble in each of the next two machine cycles.
fn next_two_reads(apu: &mut Apu, ch: u16, double_speed: bool) -> [u8; 2] {
    [(); 2].map(|()| {
        apu.tick(0, double_speed);
        pcm(apu, ch)
    })
}

#[test]
fn cgb_c_double_speed_retrigger_in_the_rise_keeps_channel_1_hidden() {
    // Oracle only (docs/rederivation/apu.md §Round 5): the lag runs 4 dots
    // from the rise's 2 MHz edge whatever the trigger does.
    let mut apu = retrigger_at_the_rise(1, true);
    assert_eq!(next_two_reads(&mut apu, 1, true), [0, 15]);
}

#[test]
fn cgb_c_double_speed_retrigger_in_the_rise_keeps_channel_2_hidden() {
    let mut apu = retrigger_at_the_rise(2, true);
    assert_eq!(next_two_reads(&mut apu, 2, true), [0, 15]);
}

#[test]
fn cgb_c_single_speed_retrigger_in_the_rise_shows_it_on_the_next_read() {
    // The next single-speed machine cycle ends at least 4 dots past the edge.
    let mut apu = retrigger_at_the_rise(1, false);
    assert_eq!(next_two_reads(&mut apu, 1, false), [15, 15]);
}

#[test]
fn a_state_saved_after_a_retrigger_in_the_rise_keeps_it_hidden() {
    let apu = retrigger_at_the_rise(1, true);
    let mut w = crate::state::Writer::new();
    apu.write_state(&mut w);
    let bytes = w.into_vec();
    let mut loaded = Apu::new(Model::Cgb);
    loaded
        .read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    assert_eq!(next_two_reads(&mut loaded, 1, true), [0, 15]);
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
