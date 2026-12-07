// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `tests` — timing tests (split for file size).

use super::*;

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
fn sweep_overflow_on_trigger_clears_status_bit_after_the_delay() {
    let mut h = H::dmg();
    h.w(0xFF10, 0x11);
    h.w(0xFF12, 0xF0);
    h.w(0xFF13, 0x80);
    h.w(0xFF14, 0x87); // freq 0x780 = 1920: overflow check armed
    // The kill is a delayed calculation, not an instant one.
    assert!(h.ch_on(1), "no instant kill at trigger");
    h.ticks(3);
    assert!(h.ch_on(1));
    h.tick();
    assert!(!h.ch_on(1), "kill lands 4 M-cycles after the trigger");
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
    // CGB 0-C PCM read glitch: a channel whose duty step lands on the last
    // 2 MHz cycle before a PCM12 read, from a 0 sample, reads 0 for that
    // nibble; the next machine cycle reads the new sample. The first expiry
    // (0 -> 15) is the third tick's last 2 MHz cycle.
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
