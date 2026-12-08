// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Envelope unit behaviours (docs/rederivation/apu.md §Envelope).

use crate::apu::envelope::Envelope;

fn stopped_at(volume: u8, reg: u8, railed: bool) -> Envelope {
    Envelope {
        reg,
        volume,
        railed,
        ..Envelope::default()
    }
}

#[test]
fn an_nrx2_write_keeps_the_rail_and_a_railed_zero_period_steps_like_a_running_one() {
    // Oracle only (CPU CGB E, AGB, DMG): decrease with period 0, stopped at
    // 0, then increase with period 0: the inversion gives 15 and the railed
    // envelope also takes the old direction's step, 14; unrailed it does not.
    let mut railed = stopped_at(0, 0xF0, true);
    railed.write(0xA8, false);
    assert_eq!(railed.volume, 14);
    assert!(railed.railed, "the write leaves the rail latch set");
    let mut free = stopped_at(0, 0xF0, false);
    free.write(0xA8, false);
    assert_eq!(free.volume, 15);
}

#[test]
fn the_rail_latch_is_set_by_an_arming_that_finds_the_volume_at_its_rail() {
    // Oracle only (CPU CGB E): an increasing period-1 envelope steps to 15;
    // NRx2 = $08 twice before the next arming takes one step from 15 in the
    // old direction (an unlatched period 0), to 0. Written after that
    // arming, the same two writes leave 15: the arming latched the rail.
    let mut e = stopped_at(14, 0x09, false);
    e.arm();
    e.event(false);
    assert_eq!(e.volume, 15);
    assert!(!e.railed, "reaching the rail does not latch it");
    e.write(0x08, false);
    e.write(0x08, false);
    assert_eq!(e.volume, 0);

    let mut e = stopped_at(15, 0x09, false);
    e.arm();
    assert!(e.railed, "an arming at the rail latches it");
    e.write(0x08, false);
    e.write(0x08, false);
    assert_eq!(e.volume, 15);
}

#[test]
fn an_unlatched_volume_counter_steps_across_its_rail() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 4): NRx2
    // = $4D then $12 with the step pending leaves volume 0 in decrease mode,
    // not latched; the step wraps the 4-bit counter to 15 (fuzz seed 233 on
    // `dmg`). Up from 15 it wraps to 0.
    let mut e = stopped_at(0, 0x12, false);
    e.armed = true;
    e.event(false);
    assert_eq!(e.volume, 15);
    let mut e = stopped_at(15, 0x1A, false);
    e.armed = true;
    e.event(false);
    assert_eq!(e.volume, 0);
}

#[test]
fn a_cgb_c_double_speed_pcm12_read_masks_an_envelope_steps_new_volume() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 3): in the
    // machine cycle of a step, channel 1 keeps the new volume's bits set in
    // the old one and bit 0, channel 2 bit 0 and, from an old volume of 8 or
    // more, bit 1; neither keeps anything after a step from 0.
    let mut apu = crate::apu::Apu::new(crate::Model::Cgb);
    let u = &mut apu.units;
    u.double_speed = true;
    for ch in [&mut u.ch1, &mut u.ch2] {
        ch.on = true;
        ch.high = true;
        ch.env.volume = 0xB;
        ch.env.step_from = 0xC;
        ch.env.since_step = 1;
    }
    assert_eq!(
        apu.pcm12(),
        0x39,
        "channel 1: B & (C | 1); channel 2: B & 3"
    );
    apu.units.ch1.env.step_from = 0;
    apu.units.ch2.env.step_from = 0x6;
    assert_eq!(
        apu.pcm12(),
        0x10,
        "channel 1 from 0: none; channel 2: B & 1"
    );
    apu.units.ch1.env.since_step = 2;
    apu.units.ch2.env.since_step = 2;
    assert_eq!(apu.pcm12(), 0xBB, "a cycle on: the new volume");
    apu.units.ch1.env.since_step = 1;
    apu.units.double_speed = false;
    assert_eq!(apu.pcm12(), 0xBB, "single speed: the new volume");
}

#[test]
fn a_cgb_c_double_speed_noise_step_masks_channel_2s_pcm12_read() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 4): a
    // channel 4 step masks channel 2's read with channel 4's old volume,
    // whether or not channel 2 steps too; channel 1's read is not touched.
    let mut apu = crate::apu::Apu::new(crate::Model::Cgb);
    let u = &mut apu.units;
    u.double_speed = true;
    for ch in [&mut u.ch1, &mut u.ch2] {
        ch.on = true;
        ch.high = true;
        ch.env.volume = 0xE;
    }
    u.ch4.env.step_from = 0x1;
    u.ch4.env.since_step = 1;
    assert_eq!(apu.pcm12(), 0xEE, "channel 4 off: no mask");
    apu.units.ch4.on = true;
    assert_eq!(apu.pcm12(), 0x0E, "E & (1 >> 2 | 1)");
    apu.units.ch4.env.step_from = 0x8;
    apu.units.ch2.env.step_from = 0x1;
    apu.units.ch2.env.since_step = 1;
    assert_eq!(apu.pcm12(), 0x2E, "channel 4's old volume wins: E & 3");
    apu.units.ch4.env.step_from = 0;
    assert_eq!(apu.pcm12(), 0x0E, "from 0, channel 4 keeps bit 0: E & 1");
}

#[test]
fn a_cgb_c_double_speed_step_made_by_a_div_write_reads_unmasked() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 4): the
    // DIV write's event steps the envelope after the write cycle's clocks,
    // so the next cycle's read sees the whole new volume (fuzz seeds 7 and
    // 80 in double speed on `cgb`).
    let mut apu = crate::apu::Apu::new(crate::Model::Cgb);
    let div = 0x2000; // the double-speed sequencer bit set
    apu.tick(div, true);
    apu.write(0xFF26, 0x00);
    apu.tick(div, true);
    apu.write(0xFF26, 0x80);
    apu.tick(div, true);
    apu.tick(div, true);
    let ch = &mut apu.units.ch1;
    ch.on = true;
    ch.high = true;
    ch.env.reg = 0x19;
    ch.env.volume = 7;
    ch.env.armed = true;
    apu.div_write(true);
    assert_eq!(apu.units.ch1.env.volume, 8, "the clear is an event now");
    apu.tick(0, true);
    assert_eq!(apu.pcm12() & 0xF, 8, "7 | 1 would keep none of 8");
}

#[test]
fn a_railed_envelope_step_is_no_step_for_the_pcm12_mask() {
    let mut e = Envelope {
        reg: 0xF9,
        volume: 15,
        railed: true,
        ..Envelope::default()
    };
    e.armed = true;
    e.event(false);
    assert_eq!(e.since_step, u8::MAX);
}
