// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `tests` — timing tests (split for file size).

use super::*;

#[test]
fn fs_edge_is_falling_div_bit_12() {
    let mut h = H::dmg();
    h.ticks(2047);
    assert_eq!(h.apu.div_divider, 0, "no step before DIV bit 4 falls");
    h.tick(); // div: 0x1FFC -> 0x2000
    assert_eq!(h.apu.div_divider, 1);
    h.ticks(2048);
    assert_eq!(h.apu.div_divider, 2);
}

/// A DIV write while the DIV-APU bit is high clocks the frame
/// sequencer in the write's own cycle (Pan Docs "DIV-APU"; see
/// [`Apu::div_write`]), and never when the bit is low.
#[test]
fn div_write_with_div_apu_bit_high_clocks_sequencer_now() {
    let mut h = H::dmg();
    h.ticks(1024); // div 0x1000: bit 12 high
    assert_eq!(h.apu.div_divider, 0);
    h.apu.div_write(false);
    h.div = 0; // the timer-side counter reset the hook accompanies
    assert_eq!(h.apu.div_divider, 1, "reset = falling edge, same cycle");
    h.ticks(512); // counter restarted: bit 12 low through 0x800
    assert_eq!(h.apu.div_divider, 1, "no spurious edge after the reset");
    h.apu.div_write(false); // bit low: no edge
    assert_eq!(h.apu.div_divider, 1);
}

#[test]
fn fs_edge_uses_div_bit_13_in_double_speed() {
    let mut apu = Apu::new(Model::Cgb);
    let mut div = 0u16;
    for _ in 0..4095 {
        div = div.wrapping_add(4);
        apu.tick(div, true);
    }
    assert_eq!(apu.div_divider, 0);
    div = div.wrapping_add(4); // 0x4000: bit 13 falls
    apu.tick(div, true);
    assert_eq!(apu.div_divider, 1);
}

#[test]
fn fs_handles_div_reset_via_stored_previous() {
    // A DIV write resets the counter; if bit 12 was high that is a
    // falling edge, detected by comparing with the stored previous value.
    let mut apu = Apu::new(Model::Dmg);
    apu.tick(0x1000, false); // bit 12 high
    assert_eq!(apu.div_divider, 0);
    apu.tick(0x0004, false); // counter restarted: falling edge
    assert_eq!(apu.div_divider, 1);
}

#[test]
fn power_on_with_div_bit_high_skips_first_event() {
    let mut h = power_cycle_with_div_bit_high();
    // Parity is shifted: the next FS step must NOT be a length step, so
    // NR14 trigger+enable with counter 1 takes the extra-clock (1 -> 0)
    // + reload-63 path and the channel survives.
    arm_ch1_len(&mut h, 1);
    assert_eq!(h.apu.ch1.length.counter, 63, "extra clock + reload to 63");
    assert!(h.ch_on(1));
    // 1st DIV-APU event (div 0x1000 -> 0x2000): consumed entirely.
    h.ticks(1024);
    assert_eq!(h.apu.ch1.length.counter, 63, "first event skipped");
    // 2nd event: clocks lengths WITHOUT advancing the step counter.
    h.fs_edge();
    assert_eq!(h.apu.ch1.length.counter, 62, "second event clocks length");
    // 3rd event: a normal non-length step (parity stays shifted).
    h.fs_edge();
    assert_eq!(h.apu.ch1.length.counter, 62);
    // 4th event: length again.
    h.fs_edge();
    assert_eq!(h.apu.ch1.length.counter, 61);
}

#[test]
fn power_on_with_div_bit_high_counter_c_dies_after_2c_minus_2_events() {
    // Decoded div_write_trigger_10 contract (expected tables at ROM
    // $05AB): after powering on with the DIV-APU bit high and writing
    // NR14=$C1, counter 1 NEVER dies; counter c >= 2 dies after exactly
    // 2(c-1) DIV-APU events.
    for c in 1..=8u8 {
        let mut h = power_cycle_with_div_bit_high();
        arm_ch1_len(&mut h, c);
        if c == 1 {
            h.ticks(1024);
            for _ in 0..32 {
                h.fs_edge();
            }
            assert!(h.ch_on(1), "counter 1 must never die");
            continue;
        }
        let death = 2 * (u32::from(c) - 1);
        h.ticks(1024); // event 1
        for e in 2..death {
            h.fs_edge();
            assert!(
                h.ch_on(1),
                "counter {c}: alive before event {death}, dead at {e}"
            );
        }
        h.fs_edge();
        assert!(!h.ch_on(1), "counter {c}: dead at event {death}");
    }
}

#[test]
fn power_on_with_div_bit_low_keeps_plain_event_sequence() {
    // Guard (non-"_10" div_write_trigger table at ROM $05AB): with the
    // DIV-APU bit LOW at power-on there is no skip — NR14=$C1 lands in
    // the length-clocking phase (no extra clock) and counter c dies on
    // event 2c-1.
    for c in 1..=4u8 {
        let mut h = H::dmg();
        h.ticks(2048); // div = 0x2000: bit 12 just fell (low)
        h.w(0xFF26, 0x00);
        h.w(0xFF26, 0x80);
        arm_ch1_len(&mut h, c);
        assert_eq!(h.apu.ch1.length.counter, u16::from(c), "no extra clock");
        let death = 2 * u32::from(c) - 1;
        for e in 1..death {
            h.fs_edge();
            assert!(
                h.ch_on(1),
                "counter {c}: alive before event {death}, dead at {e}"
            );
        }
        h.fs_edge();
        assert!(!h.ch_on(1), "counter {c}: dead at event {death}");
    }
}

#[test]
fn power_on_skip_uses_bit_13_in_double_speed() {
    // Same glitch in double speed: the DIV-APU input is DIV bit 5,
    // internal counter bit 13 (SameBoy apu.c: "or 5 in double speed").
    let mut apu = Apu::new(Model::Cgb);
    let mut div = 0u16;
    let tick = |apu: &mut Apu, div: &mut u16, n: u32| {
        for _ in 0..n {
            *div = div.wrapping_add(4);
            apu.tick(*div, true);
        }
    };
    tick(&mut apu, &mut div, 2048); // div = 0x2000: bit 13 high
    apu.write(0xFF26, 0x00);
    apu.write(0xFF26, 0x80);
    apu.write(0xFF12, 0xF0);
    apu.write(0xFF11, 64 - 2);
    apu.write(0xFF14, 0xC1); // extra clock 2 -> 1 (shifted parity)
    assert_eq!(apu.ch1.length.counter, 1);
    tick(&mut apu, &mut div, 2048); // event 1 (bit 13 falls): skipped
    assert_eq!(apu.ch1.length.counter, 1);
    tick(&mut apu, &mut div, 4096); // event 2: length clocks, channel dies
    assert_eq!(apu.ch1.length.counter, 0);
    assert_eq!(apu.read(0xFF26) & 1, 0);
}

/// The frame sequencer's edge detector leaves reset holding "bit high" and
/// first samples the DIV-APU bit after the counter's next increment, one
/// machine cycle past the NR52 write. gambatte `sound/ch2_late_reset_nr52_1{a,b}`
/// / `_2{a,b}` (dmg08 + cgb04c) and `_ds_` (cgb04c) power on with the counter
/// 8 and 4 cycles short of the bit's rising edge: the `_1` rungs run the plain
/// sequence (a length of 3 dies on the fifth event), the `_2` rungs the
/// skipped one (the fourth).
#[test]
fn power_on_samples_the_div_apu_bit_after_the_counters_next_increment() {
    for (ds, rise) in [(false, 0x1000u16), (true, 0x2000)] {
        for (short, death) in [(8u16, 5u32), (4, 4)] {
            let mut apu = Apu::new(Model::Cgb);
            apu.write(0xFF26, 0x00);
            let mut div = rise - short;
            apu.tick(div, ds);
            apu.write(0xFF26, 0x80);
            apu.write(0xFF17, 0xF0);
            apu.write(0xFF16, 64 - 3);
            apu.write(0xFF19, 0xC7);
            let mut events = 0;
            while apu.read(0xFF26) & 2 != 0 {
                div = div.wrapping_add(4);
                apu.tick(div, ds);
                if div & (rise * 2 - 1) == 0 {
                    events += 1;
                }
            }
            assert_eq!(events, death, "ds {ds}, {short} short of the rising edge");
        }
    }
}

/// The same sample on the falling side: a power-on whose next increment drops
/// the bit starts from "bit low" — nothing to skip — and that drop is no edge
/// to a detector that was still in reset when it happened.
#[test]
fn power_on_a_cycle_before_the_falling_edge_starts_from_bit_low() {
    let mut h = H::dmg();
    h.ticks(2047); // div = 0x1FFC: bit 12 high, low after the next increment
    h.w(0xFF26, 0x00);
    h.w(0xFF26, 0x80);
    arm_ch1_len(&mut h, 2);
    assert_eq!(h.apu.ch1.length.counter, 2, "length phase: no extra clock");
    h.tick(); // div = 0x2000
    assert_eq!(
        h.apu.div_divider, 0,
        "the drop is not a frame-sequencer event"
    );
    h.fs_edge();
    assert_eq!(h.apu.ch1.length.counter, 1, "first event clocks lengths");
}

/// A trigger's restart holds the sweep unit's 128 Hz counter at its load, so a
/// sweep clock landing inside the hold is lost. gambatte
/// `sound/ch1_init_reset_sweep_counter_timing_{1..6}` (dmg08) trigger 8 and 4
/// cycles ahead of the clock and `_{7..12}` (cgb04c) 12 and 8 ahead: the
/// earlier rung of each model has the period-2 sweep overflow on the second
/// clock after it, the later one on the third.
#[test]
fn a_sweep_clock_inside_the_trigger_restart_hold_is_lost() {
    for (cgb, ahead, counted) in [
        (false, 1, false),
        (false, 2, true),
        (true, 2, false),
        (true, 3, true),
    ] {
        let mut h = if cgb { H::cgb_c() } else { H::dmg() };
        h.ticks(3 * 2048 - ahead);
        h.w(0xFF10, 0x20); // period 2, shift 0
        h.w(0xFF12, 0xF0);
        h.w(0xFF14, 0x87);
        h.ticks(ahead);
        assert_eq!(h.apu.div_divider, 3, "the 128 Hz clock ran");
        assert_eq!(
            h.apu.ch1.sweep_countdown,
            (2 ^ 7) + u8::from(counted),
            "cgb {cgb}, trigger {ahead} cycles ahead of the clock"
        );
    }
}

/// The same restart holds the envelope's period counter: its 64 Hz clock in
/// the machine cycle after the trigger write is lost, the one after that
/// counts. gambatte `sound/ch2_init_reset_env_counter_timing_{9..12}` (dmg08)
/// and `_{13..16}` (cgb04c) trigger 8 and 4 cycles ahead of the clock with a
/// period of 1: the volume steps on the next DIV-APU event from 8 cycles
/// ahead, eight events later from 4.
#[test]
fn an_envelope_clock_inside_the_trigger_restart_hold_is_lost() {
    for cgb in [false, true] {
        for (ahead, counted) in [(1, false), (2, true)] {
            let mut h = if cgb { H::cgb_c() } else { H::dmg() };
            h.ticks(7 * 2048 - ahead);
            h.w(0xFF17, 0x09); // volume 0, increasing, period 1
            h.w(0xFF19, 0x87);
            h.ticks(ahead);
            assert_eq!(h.apu.div_divider, 7, "the 64 Hz clock ran");
            assert_eq!(
                h.apu.ch2.envelope.countdown,
                u8::from(!counted),
                "cgb {cgb}, trigger {ahead} cycles ahead of the clock"
            );
        }
    }
}

/// Double-speed machine cycles from a pulse trigger to its first duty step,
/// with the APU powered off `off_to_on` cycles before the power-on write and
/// triggered `on_to_trigger` cycles after it at frequency `$7E0`.
fn ds_first_step(model: Model, off_to_on: u32, on_to_trigger: u32) -> u32 {
    ds_first_step_of(Apu::new(model), off_to_on, on_to_trigger)
}

fn ds_first_step_of(mut apu: Apu, off_to_on: u32, on_to_trigger: u32) -> u32 {
    apu.tick(0, true);
    apu.write(0xFF26, 0x00);
    for _ in 0..off_to_on {
        apu.tick(0, true);
    }
    apu.write(0xFF26, 0x80);
    for _ in 0..on_to_trigger {
        apu.tick(0, true);
    }
    apu.write(0xFF12, 0x80);
    apu.write(0xFF13, 0xE0);
    apu.write(0xFF14, 0x87);
    let mut cycles = 0;
    while apu.ch1.duty_pos == 0 {
        apu.tick(0, true);
        cycles += 1;
    }
    cycles
}

/// A trigger's first step waits for the 1 MHz grid. CPU CGB C starts one
/// 2 MHz cycle ahead of CPU CGB E, on a grid that restarts at the NR52
/// power-off write and runs on while the APU is off; CPU CGB E's restarts at
/// the power-on write.
///
/// CPU CGB C, gambatte `sound/ch1_duty0_pos6_to_pos7_timing_ds_{1,2}`
/// (cgb04c): powered on 5 cycles after the power-off and triggered 30 after
/// that, the seventh step lies between the retriggers 451 and 452 cycles
/// after the trigger, so the first is 68 after it; `_ds_{5,6}`, triggered 31
/// after the power-on, between 450 and 451: the same grid point, 67 after.
/// CPU CGB E, same-suite `channel_1_align`: powered on 4 cycles after the
/// power-off and triggered 19, 20 and 22 after that at frequency `$7FF`, the
/// fifth step shows in the PCM12 read 15, 14 and 14 cycles after the
/// trigger: first steps 7, 6 and 6 cycles after it, 69, 68 and 68 at this
/// frequency. `channel_1_align_cpu` powers on 5 and 7 cycles after the
/// power-off and reads the same.
///
/// On CPU CGB C the power-on write does not restart the divider: same-suite
/// `channel_1_freq_change_timing-cgb0BC` (CPU CGB 0/B/C), powered on 4 cycles
/// after the power-off and triggered 25 after that, steps on the grid the
/// gambatte rows give a trigger 29 cycles after a power-off, not 25 after a
/// power-on (`cgb_c_frequency_change_rows_match_the_capture`).
#[test]
fn the_power_off_write_anchors_the_pulse_step_grid() {
    for (model, off_to_on, on_to_trigger, first_step) in [
        (Model::Cgb, 5, 30, 68),
        (Model::Cgb, 5, 31, 67),
        (Model::Cgb, 4, 31, 68),
        (Model::Cgb, 4, 32, 67),
        (Model::CgbE, 4, 19, 69),
        (Model::CgbE, 4, 20, 68),
        (Model::CgbE, 4, 22, 68),
        (Model::CgbE, 5, 19, 69),
        (Model::CgbE, 7, 19, 69),
    ] {
        assert_eq!(
            ds_first_step(model, off_to_on, on_to_trigger),
            first_step,
            "{model:?}: on {off_to_on} after off, trigger {on_to_trigger} after on"
        );
    }
}

/// The legacy line clock keeps the APU rules it was measured with
/// ([`Apu::set_line_clock`]): CPU CGB C's pulse grid restarts at the power-on
/// write there and its trigger takes CPU CGB E's start delay.
#[test]
fn the_legacy_line_clock_keeps_the_measured_pulse_start() {
    for (on_to_trigger, first_step) in [(30, 68), (31, 69)] {
        let mut apu = Apu::new(Model::Cgb);
        apu.set_line_clock(crate::debug::LineClock::Legacy);
        assert_eq!(ds_first_step_of(apu, 5, on_to_trigger), first_step);
    }
}

/// One row of same-suite `channel_1_freq_change_timing`: per delay, the PCM12
/// read right after an NR14 write that clears the frequency's high bits (high
/// nibble) and the one 21 machine cycles later (low nibble), with the
/// kernel's own cycle counts between the accesses.
fn freq_change_row(model: Model, ds: bool, delays: std::ops::Range<u32>) -> Vec<u8> {
    let mut apu = Apu::new(model);
    let run = |apu: &mut Apu, cycles: u32| {
        for _ in 0..cycles {
            apu.tick(0, ds);
        }
    };
    delays
        .map(|delay| {
            run(&mut apu, 4);
            apu.write(0xFF26, 0x00);
            run(&mut apu, 4);
            apu.write(0xFF26, 0xFF);
            run(&mut apu, 4);
            apu.write(0xFF11, 0x00); // duty 0: high on position 7 only
            run(&mut apu, 5);
            apu.write(0xFF12, 0xF8);
            run(&mut apu, 5);
            apu.write(0xFF13, 0xFC);
            run(&mut apu, 11);
            apu.write(0xFF14, 0x87);
            run(&mut apu, delay + 2);
            apu.write(0xFF14, 0x00);
            run(&mut apu, 2);
            let after = apu.pcm12() & 0x0F;
            run(&mut apu, 21);
            (after << 4) | (apu.pcm12() & 0x0F)
        })
        .collect()
}

/// Same-suite `channel_1_freq_change_timing-cgb0BC` (captured on CPU CGB
/// 0/B/C), `-cgbDE` and `-A`, both speeds. The step the write races is one
/// 2 MHz cycle earlier on CPU CGB C than on CPU CGB E; a write in either of
/// the two cycles after a step undoes it on both (the AGB: in the first
/// only); and CPU CGB C's PCM12 hides a rising step for two cycles, which is
/// the read's own machine cycle in single speed.
#[test]
fn cgb_c_frequency_change_rows_match_the_capture() {
    for (model, single, double) in [
        (
            Model::Cgb,
            [0x00, 0x00, 0x00, 0x0F, 0x0F, 0xFF, 0xFF, 0xF0],
            [0x00, 0x00, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F],
        ),
        (
            Model::CgbE,
            [0x00, 0x00, 0x00, 0x0F, 0xFF, 0xFF, 0xFF, 0xF0],
            [0x00, 0x00, 0x00, 0x0F, 0x0F, 0x0F, 0x0F, 0xFF],
        ),
        (
            Model::Agb,
            [0x00, 0x00, 0x00, 0x0F, 0xFF, 0xFF, 0xFF, 0xF0],
            [0x00, 0x00, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0xFF],
        ),
    ] {
        assert_eq!(freq_change_row(model, false, 22..30), single, "{model:?}");
        assert_eq!(freq_change_row(model, true, 50..58), double, "{model:?}");
    }
}

#[test]
fn power_cycle_clears_a_pending_skip() {
    // Power on with the bit high (arming the skip), straight off, then
    // on again with the bit low: the stale skip must not survive — the
    // first event after the second power-on clocks lengths normally.
    let mut h = H::dmg();
    h.ticks(1024); // bit 12 high
    h.w(0xFF26, 0x00);
    h.w(0xFF26, 0x80); // skip armed
    h.w(0xFF26, 0x00);
    h.ticks(1024); // div = 0x2000: bit 12 low (this edge is unpowered)
    h.w(0xFF26, 0x80); // no skip this time
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 63); // counter 1
    h.w(0xFF14, 0xC1); // length phase: no extra clock
    assert_eq!(h.apu.ch1.length.counter, 1);
    h.fs_edge(); // event 1 must clock length immediately
    assert_eq!(h.apu.ch1.length.counter, 0);
    assert!(!h.ch_on(1));
}

#[test]
fn length_expiry_disables_channel_at_256hz() {
    let mut h = H::dmg();
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 64 - 8); // counter 8
    h.w(0xFF14, 0xC0 | 0x80); // trigger + enable; next step (0) clocks
    assert!(h.ch_on(1));
    // Length clocks on edges 1,3,5,7,9,11,13,15 (steps 0,2,4,6,...).
    for _ in 0..14 {
        h.fs_edge();
    }
    assert!(h.ch_on(1), "still alive after 7 length clocks");
    h.fs_edge();
    assert!(!h.ch_on(1), "dead on the 8th length clock");
}

#[test]
fn length_freezes_when_disabled_and_resumes() {
    let mut h = H::dmg();
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 64 - 4); // counter 4
    h.w(0xFF14, 0xC0 | 0x80); // trigger + enable
    h.fs_edge(); // step 0: counter 3
    assert_eq!(h.apu.ch1.length.counter, 3);
    h.w(0xFF14, 0x00); // disable length
    for _ in 0..16 {
        h.fs_edge();
    }
    assert_eq!(h.apu.ch1.length.counter, 3, "frozen while disabled");
    assert!(h.ch_on(1));
    // Re-enable in a phase where the next FS step clocks length so the
    // NRx4 write itself causes no extra clock, then resume counting.
    h.fs_edge(); // step 1 ran: div_divider is now 2 (next step clocks length)
    assert_eq!(h.apu.div_divider, 2);
    h.w(0xFF14, 0x40); // re-enable length, no trigger
    assert_eq!(h.apu.ch1.length.counter, 3, "no extra clock on re-enable");
    h.fs_edge(); // step 2 clocks length
    assert_eq!(h.apu.ch1.length.counter, 2, "resumes once re-enabled");
    assert!(h.ch_on(1));
}

#[test]
fn sweep_clocks_on_steps_2_and_6() {
    let mut h = H::dmg();
    h.w(0xFF10, 0x11); // period 1, shift 1
    h.w(0xFF12, 0xF0);
    h.w(0xFF13, 0x00);
    h.w(0xFF14, 0x81); // trigger, freq 0x100
    h.fs_edge(); // step 0
    h.fs_edge(); // step 1
    assert_eq!(h.apu.ch1.freq, 0x100, "no sweep before step 2");
    h.fs_edge(); // step 2: sweep
    assert_eq!(h.apu.ch1.freq, 0x180);
    h.ticks(2048 * 3); // steps 3,4,5
    assert_eq!(h.apu.ch1.freq, 0x180);
    h.fs_edge(); // step 6: sweep
    assert_eq!(h.apu.ch1.freq, 0x240);
}

#[test]
fn envelope_clocks_on_step_7() {
    let mut h = H::dmg();
    h.w(0xFF12, 0x19); // volume 1, increase, period 1
    h.w(0xFF14, 0x80);
    for _ in 0..7 {
        h.fs_edge();
    }
    assert_eq!(h.apu.ch1.envelope.volume, 1, "no envelope before step 7");
    h.fs_edge(); // step 7
    assert_eq!(h.apu.ch1.envelope.volume, 2);
    for _ in 0..8 {
        h.fs_edge();
    }
    assert_eq!(h.apu.ch1.envelope.volume, 3, "64 Hz: once per 8 steps");
}

#[test]
fn envelope_first_tick_depends_on_trigger_phase() {
    // Trigger right AFTER the divider-7 event: the countdown (period 1)
    // survives until the NEXT divider-7 event — first tick a full
    // envelope period later, NOT at the next "step 7".
    let mut h = H::dmg();
    for _ in 0..7 {
        h.fs_edge(); // divider = 7
    }
    h.w(0xFF12, 0x19); // volume 1, increase, period 1
    h.w(0xFF14, 0x80); // trigger: countdown = 1
    h.fs_edge(); // event 8 (divider 0)
    assert_eq!(
        h.apu.ch1.envelope.volume, 1,
        "countdown only decrements at divider&7==7"
    );
    for _ in 0..7 {
        h.fs_edge(); // events 9..15; event 15 takes the countdown to 0
    }
    assert_eq!(h.apu.ch1.envelope.volume, 1, "armed but not yet ticked");
    h.fs_edge(); // armed at the rising edge before event 16; tick fires
    assert_eq!(h.apu.ch1.envelope.volume, 2);
}

#[test]
fn envelope_ticks_quickly_when_triggered_just_before_divider_7() {
    // Trigger between events 6 and 7: event 7 decrements the fresh
    // countdown to 0, the secondary event arms, event 8 ticks — first
    // tick only 2 events after the trigger.
    let mut h = H::dmg();
    h.ticks(2048 * 6 + 1024); // divider = 6, past the rising edge
    h.w(0xFF12, 0x19); // volume 1, increase, period 1
    h.w(0xFF14, 0x80); // trigger: countdown = 1
    h.ticks(1024); // event 7: countdown 1 -> 0
    assert_eq!(h.apu.ch1.envelope.volume, 1);
    h.fs_edge(); // event 8: armed at the rising edge in between
    assert_eq!(h.apu.ch1.envelope.volume, 2);
}

#[test]
fn envelope_lock_stops_at_15_until_retrigger() {
    // SameBoy set_envelope_clock: arming with the volume already at the
    // add-mode rail (15) locks the envelope — no wrap-around — until a
    // trigger clears the lock.
    let mut h = H::dmg();
    h.w(0xFF12, 0xE9); // volume 14, increase, period 1
    h.w(0xFF14, 0x80);
    for _ in 0..64 {
        h.fs_edge();
    }
    assert_eq!(h.apu.ch1.envelope.volume, 15, "clamped at 15, no wrap");
}

#[test]
fn enabling_length_in_no_length_phase_extra_clocks() {
    let mut h = h_in_no_length_phase();
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 63); // counter 1
    h.w(0xFF14, 0x80); // trigger, length disabled
    assert!(h.ch_on(1));
    h.w(0xFF14, 0x40); // enable: extra clock 1 -> 0 kills the channel
    assert!(!h.ch_on(1));
    assert_eq!(h.apu.ch1.length.counter, 0);
}

#[test]
fn enabling_length_in_length_phase_does_not_extra_clock() {
    let mut h = H::dmg(); // fresh: next step is 0 (clocks length)
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 63); // counter 1
    h.w(0xFF14, 0x80);
    h.w(0xFF14, 0x40);
    assert!(h.ch_on(1));
    assert_eq!(h.apu.ch1.length.counter, 1);
}

#[test]
fn trigger_with_zero_length_reloads_64_or_63() {
    // Phase: next step clocks length -> plain reload of 64.
    let mut h = H::dmg();
    h.w(0xFF12, 0xF0);
    h.w(0xFF14, 0xC0); // enable length with counter 0
    h.w(0xFF14, 0xC0 | 0x80); // trigger
    assert_eq!(h.apu.ch1.length.counter, 64);

    // Phase: next step does not clock length and enable set -> 63.
    let mut h = h_in_no_length_phase();
    h.w(0xFF12, 0xF0);
    h.w(0xFF14, 0xC0 | 0x80);
    assert_eq!(h.apu.ch1.length.counter, 63);

    // Same but enable clear -> 64.
    let mut h = h_in_no_length_phase();
    h.w(0xFF12, 0xF0);
    h.w(0xFF14, 0x80);
    assert_eq!(h.apu.ch1.length.counter, 64);
}

#[test]
fn trigger_plus_enable_with_counter_1_gives_63() {
    // The enable edge clocks 1 -> 0, then the trigger reload gives
    // 64 - 1 = 63 and the channel stays alive.
    let mut h = h_in_no_length_phase();
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 63); // counter 1
    h.w(0xFF14, 0xC0 | 0x80);
    assert_eq!(h.apu.ch1.length.counter, 63);
    assert!(h.ch_on(1));
}

#[test]
fn wave_length_reloads_256_or_255() {
    let mut h = h_in_no_length_phase();
    h.w(0xFF1A, 0x80);
    h.w(0xFF1E, 0xC0 | 0x80);
    assert_eq!(h.apu.ch3.length.counter, 255);
    let mut h = H::dmg();
    h.w(0xFF1A, 0x80);
    h.w(0xFF1E, 0xC0 | 0x80);
    assert_eq!(h.apu.ch3.length.counter, 256);
}

#[test]
fn double_speed_ticks_advance_two_dots() {
    // 4096 ticks at double speed = 8192 dots = 8192/87.38 samples.
    let mut apu = Apu::new(Model::Cgb);
    let mut div = 0u16;
    for _ in 0..524_288 {
        div = div.wrapping_add(4);
        apu.tick(div, true);
    }
    let mut out = Vec::new();
    apu.drain_samples(&mut out);
    // 524288 M-cycles * 2 dots = 1048576 dots = 0.25 s = 12000 samples.
    assert!((11999..=12001).contains(&out.len()), "got {}", out.len());
}

#[test]
fn pulse_trigger_delay_lands_on_the_machine_grid() {
    // Single-speed register writes always land at the same 2 MHz phase
    // (lf_div = 1: the phase counter starts at 2 and advances 4 dots
    // per tick). Inactive trigger: countdown = (freq^0x7FF)*2 + 6 -
    // lf_div = 5 at freq 2047, and the expiry consumes countdown + 1 =
    // 6 2 MHz cycles = 3 M-cycles (SameBoy apu.c square trigger).
    let mut h = H::cgb();
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 0xC0); // duty 3: position 1 is the first high cell
    h.w(0xFF13, 0xFF);
    h.w(0xFF14, 0x87); // trigger, freq 2047
    h.tick();
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 0, "suppressed until first expiry");
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 15, "position 1 after 3 M-cycles");
    // Steady state: period (2048-2047)*2 = 2 cycles = 1 M-cycle. Duty 3
    // is high through position 6, low at 7 and 0.
    for pos in 2..=6 {
        h.tick();
        assert_eq!(h.apu.pcm12() & 0x0F, 15, "position {pos}");
    }
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 0, "position 7");
    // Retrigger while active: countdown = (freq^0x7FF)*2 + 4 - lf_div =
    // 3, expiry after 4 cycles = 2 M-cycles, position preserved.
    h.w(0xFF14, 0x87);
    assert_eq!(h.apu.ch1.sample_countdown, 3);
    assert_eq!(h.apu.ch1.duty_pos, 7, "retrigger preserves position");
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 0, "position 7 still playing");
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 0, "position 0");
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 15, "position 1");
}

#[test]
fn nrx3_writes_change_frequency_low_bits() {
    let mut h = H::dmg();
    h.w(0xFF13, 0xAB);
    h.w(0xFF14, 0x05);
    assert_eq!(h.apu.ch1.freq, 0x5AB);
    h.w(0xFF18, 0x34);
    h.w(0xFF19, 0x02);
    assert_eq!(h.apu.ch2.freq, 0x234);
    h.w(0xFF1D, 0xCD);
    h.w(0xFF1E, 0x07);
    assert_eq!(h.apu.ch3.freq, 0x7CD);
}

#[test]
fn sweep_overflow_on_trigger_clears_status_bit_after_the_delay() {
    let mut h = H::dmg();
    h.w(0xFF10, 0x11);
    h.w(0xFF12, 0xF0);
    h.w(0xFF13, 0x80);
    h.w(0xFF14, 0x87); // freq 0x780 = 1920: overflow check armed
    // The kill is a delayed calculation: reload 3 (2 + 1 inactive)
    // plus shift 1 on the 1 MHz grid (SameBoy apu.c NR14 trigger).
    assert!(h.ch_on(1), "no instant kill at trigger");
    h.ticks(3);
    assert!(h.ch_on(1));
    h.tick();
    assert!(!h.ch_on(1), "kill lands 4 M-cycles after the trigger");
}

#[test]
fn sweep_fire_overflow_kill_lands_8_mcycles_after_the_div_apu_event() {
    // SameSuite channel_1_sweep round 3 shape ($27/$7f0): the second
    // 128 Hz fire writes frequency $7ff immediately; the overflow
    // re-check ($7ff + $f) kills 8 M-cycles later — reload 2 + shift
    // 7 on the 1 MHz grid, the first cycle landing inside the event's
    // own M-cycle ("8 cycles after trigger, the APU checks if the
    // NEXT trigger overflows", channel_1_sweep.asm).
    let mut h = H::cgb();
    h.w(0xFF10, 0x27); // period 2, shift 7
    h.w(0xFF12, 0x80);
    h.w(0xFF13, 0xF0);
    h.w(0xFF14, 0x87); // trigger: freq $7f0; $7f0 + $f survives
    h.ticks(2048 * 7); // divider 7: the second sweep tick fires
    assert_eq!(h.apu.ch1.freq, 0x7FF, "fire writes the frequency");
    assert!(h.ch_on(1));
    h.ticks(7);
    assert!(h.ch_on(1), "re-check still counting");
    h.tick();
    assert!(!h.ch_on(1), "overflow kill 8 M-cycles after the fire");
}

#[test]
fn retrigger_after_a_fire_keeps_the_swept_frequency() {
    // SameSuite channel_1_sweep_restart round 1 ($1f/$7ff): the fire
    // subtracts to $7f0; a restart right after must retain it (NR14
    // $87 re-writes frequency bits 10-8 = 7, already their value),
    // and negate-mode sweeps never overflow-kill.
    let mut h = H::cgb();
    h.w(0xFF10, 0x1F); // period 1, negate, shift 7
    h.w(0xFF12, 0x80);
    h.w(0xFF13, 0xFF);
    h.w(0xFF14, 0x87); // freq $7ff
    h.ticks(2048 * 3); // divider 3: fire
    assert_eq!(h.apu.ch1.freq, 0x7F0, "negate fire: $7ff - $f");
    h.w(0xFF14, 0x87); // restart
    assert_eq!(h.apu.ch1.freq, 0x7F0, "restart keeps the frequency");
    h.ticks(50_000);
    assert!(h.ch_on(1), "negate-mode sweep never overflows");
}

#[test]
fn retrigger_replaces_a_pending_overflow_kill() {
    // SameSuite channel_1_sweep_restart round 2 ($17/$7f0): the fire
    // arms a kill 8 M-cycles out; a retrigger before it lands
    // replaces the calculation — the channel survives the original
    // deadline and dies on the NEW one (retrigger reload 2 + shift 7,
    // first machine cycle in the next M-cycle: 9 cycles).
    let mut h = H::cgb();
    h.w(0xFF10, 0x17); // period 1, shift 7
    h.w(0xFF12, 0x80);
    h.w(0xFF13, 0xF0);
    h.w(0xFF14, 0x87); // freq $7f0
    h.ticks(2048 * 3); // divider 3: fire -> freq $7ff, kill armed
    assert_eq!(h.apu.ch1.freq, 0x7FF);
    h.w(0xFF14, 0x87); // restart before the kill lands
    h.ticks(8);
    assert!(h.ch_on(1), "original deadline replaced");
    h.tick();
    assert!(!h.ch_on(1), "new calculation kills 9 cycles after");
}

#[test]
fn clearing_shift_after_a_fire_averts_the_pending_kill() {
    // SameSuite channel_1_sweep_restart round 3 ($17/$7f0 -> NR10=0):
    // clearing the shift bits pauses the armed calculation — the kill
    // never lands — and the negate-clear check sums exactly $7f0 +
    // $f + 0 = $7ff (CPU CGB E: the written old-negate bit; CPU CGB C
    // forces it to 1 and kills here — SameBoy apu.c NR10).
    let mut h = H::cgb();
    h.w(0xFF10, 0x17); // period 1, shift 7
    h.w(0xFF12, 0x80);
    h.w(0xFF13, 0xF0);
    h.w(0xFF14, 0x87); // freq $7f0
    h.ticks(2048 * 3); // divider 3: fire -> freq $7ff, kill armed
    h.w(0xFF10, 0x00); // disable sweep before the re-check lands
    h.ticks(50_000);
    assert!(h.ch_on(1), "paused calculation must never kill");
    assert_eq!(h.apu.ch1.freq, 0x7FF, "swept frequency survives");
}

#[test]
fn div_write_sweep_fire_uses_lead_1() {
    // A 128 Hz fire raised by a DIV write (the reset is the falling
    // edge) arms the calculation with a 1-cycle lead instead of
    // 1 + lf_div: the write lands later in its M-cycle than a natural
    // edge (SameBoy trigger_sweep_calculation, during_div_write).
    let mut h = H::dmg();
    h.w(0xFF10, 0x17); // period 1, shift 7
    h.w(0xFF12, 0x80);
    h.w(0xFF13, 0xF0);
    h.w(0xFF14, 0x87); // freq $7f0
    h.ticks(2048 * 2); // divider 2
    h.ticks(1024); // DIV-APU bit high
    h.apu.div_write(false); // divider 3: the sweep fire
    h.div = 0;
    assert_eq!(h.apu.ch1.freq, 0x7FF);
    assert_eq!(h.apu.ch1.sweep_reload_timer, 1);
}

#[test]
fn noise_length_works_via_nr44() {
    let mut h = H::dmg();
    h.w(0xFF21, 0xF0);
    h.w(0xFF20, 63); // counter 1
    h.w(0xFF23, 0xC0 | 0x80); // trigger + enable (phase: step 0 next)
    assert!(h.ch_on(4));
    h.fs_edge();
    assert!(!h.ch_on(4));
}

#[test]
fn cgb_c_pcm_read_misses_a_rising_step_in_its_own_cycle() {
    // CGB 0-C PCM read glitch (SameBoy apu.c/memory.c `pcm_mask`): a channel
    // whose duty step lands on the last 2 MHz cycle before a PCM12 read, from a
    // 0 sample, reads 0 for that nibble; the next machine cycle reads the new
    // sample. Same timeline as `pulse_trigger_delay_lands_on_the_machine_grid`:
    // the first expiry (0 -> 15) is the third tick's last 2 MHz cycle.
    let mut h = H::cgb_c();
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 0xC0);
    h.w(0xFF13, 0xFF);
    h.w(0xFF14, 0x87);
    h.ticks(3);
    assert_eq!(h.apu.pcm12() & 0x0F, 0, "rising step on the read's cycle");
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 15, "high from the next cycle on");
    // A falling step is not masked: it reads the new 0 either way.
    h.ticks(4);
    assert_eq!(h.apu.pcm12() & 0x0F, 15, "position 6");
    h.tick();
    assert_eq!(h.apu.pcm12() & 0x0F, 0, "position 7");
    // CGB D/E and the AGB read the new sample at once.
    let mut h = H::cgb();
    h.w(0xFF12, 0xF0);
    h.w(0xFF11, 0xC0);
    h.w(0xFF13, 0xFF);
    h.w(0xFF14, 0x87);
    h.ticks(3);
    assert_eq!(h.apu.pcm12() & 0x0F, 15, "no glitch past CGB C");
}
