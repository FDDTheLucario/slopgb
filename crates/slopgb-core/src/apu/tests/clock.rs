// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The clock tree, the sequencer's sampler and the sweep's instants
//! (docs/rederivation/apu.md §Implementation of tasks 3 and 7).

use super::*;

/// A fresh APU powered on with the divider at `div`, in single or double
/// speed, channel 2 playing with length 2 enabled.
fn length_one(model: Model, double_speed: bool, div: u16) -> Apu {
    let mut apu = Apu::new(model);
    apu.tick(div, double_speed);
    apu.write(0xFF26, 0x00);
    apu.write(0xFF26, 0x80);
    apu.write(0xFF17, 0xF0);
    apu.write(0xFF16, 0x3E);
    apu.write(0xFF19, 0xC0);
    // The power-on sample, at the speed of the write.
    apu.tick(div.wrapping_add(4), double_speed);
    apu
}

/// Machine cycles, counting `div` up by 4 each, until channel 2's length
/// runs out.
fn cycles_to_expiry(apu: &mut Apu, mut div: u16, double_speed: bool) -> u32 {
    for n in 1..100_000 {
        div = div.wrapping_add(4);
        apu.tick(div, double_speed);
        if apu.read(0xFF26) & 2 == 0 {
            return n;
        }
    }
    panic!("channel 2 never stopped");
}

#[test]
fn a_double_speed_fall_is_seen_a_cycle_late_on_a_grid_released_in_single_speed() {
    // K9: the sampler is on the 2 MHz grid the power-on write released.
    // Released in single speed its edges fall mid-cycle in double speed, so
    // a fall the divider shows at a cycle's end is an event in the next
    // cycle (gambatte `speedchange_ch2_nr52_1{a,b}`); released in double
    // speed they fall on cycle ends (`ch2_late_div_write_nr52_ds_1{a,b}`).
    let mut ss = length_one(Model::CgbE, false, 0x0000);
    let mut ds = length_one(Model::CgbE, true, 0x0000);
    // The single-speed machine switches with its grid as it was: the
    // pause's machine cycles are not modelled here, only the speed.
    let late = cycles_to_expiry(&mut ss, 0x0004, true);
    let prompt = cycles_to_expiry(&mut ds, 0x0004, true);
    assert_eq!(late, prompt + 1);
}

#[test]
fn a_leave_adds_no_sequencer_event_for_the_divider_reset() {
    // Oracle only: a switch out of double speed with the sequencer bit set
    // at the reset is no event (the bit select's move is no edge either).
    for div in [0x1FF4u16, 0x2800, 0x3FF4] {
        let mut apu = Apu::new(Model::CgbE);
        apu.tick(div, true);
        let step = apu.div_step();
        apu.leave_double_speed();
        apu.tick(div.wrapping_add(4), false);
        apu.div_write_switching();
        apu.tick(0, false);
        assert_eq!(apu.div_step(), step, "divider {div:04X}");
    }
}

#[test]
fn bit_12_falling_in_a_leaves_operand_read_is_an_event() {
    // `speedchange_ch2_nr52_ds_2{a,b}`: the reset ends at $2000, where the
    // newly selected bit 12 has just fallen.
    let mut apu = Apu::new(Model::CgbE);
    apu.tick(0x1FFC, true);
    let step = apu.div_step();
    apu.leave_double_speed();
    apu.tick(0x2000, false);
    assert_eq!(apu.div_step(), (step + 1) & 7);
}

#[test]
fn a_sweep_overflow_is_seen_four_dots_per_shift_after_the_tick() {
    // W2: the calculation instant is the first edge of the 1 MHz grid's
    // other half after the tick, `step` 1 MHz cycles on: seen 4(step + 1)
    // dots after the event's cycle end (step 0: one machine cycle, gambatte
    // `ch1_init_reset_sweep_counter_timing_nr52_{1,2}`).
    let mut h = H::dmg();
    h.w(0xFF10, 0x11); // pace 1, step 1
    h.w(0xFF12, 0xF0);
    h.w(0xFF13, 0x00);
    h.w(0xFF14, 0x85); // $500: the restart's sum $780 does not overflow
    let mut n = 0;
    while h.ch_on(1) {
        h.tick();
        n += 1;
        assert!(n < 20_000, "channel 1 never overflowed");
    }
    // The tick writes back $780, whose sum overflows: stage 1 falls at the
    // third event (tick 6144), and with step 1 the overflow shows two
    // machine cycles after the event's own.
    assert_eq!(n, 6144 + 2);
}

#[test]
fn cgb_c_nr10_write_during_a_calculation_latches_the_adder() {
    // Oracle only: same-suite `channel_1_sweep_restart.gb` round 3 on CPU
    // CGB C: NR10 = $00 a cycle after a sweep tick whose step-7 calculation
    // would overflow turns the channel off at the write; CPU CGB E's step-0
    // write stops the calculation and the channel stays on.
    for (model, on) in [(Model::Cgb, false), (Model::CgbE, true)] {
        let mut apu = Apu::new(model);
        apu.write(0xFF10, 0x17);
        apu.write(0xFF12, 0xF0);
        apu.write(0xFF13, 0xF0);
        apu.write(0xFF14, 0x87);
        let mut div = 0u16;
        // Run to the sweep tick (the first stage-1 fall).
        while apu.units.ch1.period == 0x7F0 {
            div = div.wrapping_add(4);
            apu.tick(div, false);
        }
        apu.write(0xFF10, 0x00);
        assert_eq!(apu.read(0xFF26) & 1 != 0, on, "{model:?}");
    }
}

#[test]
fn cgb_c_pcm34_hides_a_rising_noise_output_for_the_reads_cycle() {
    // Oracle only (the same-suite channel 4 tables read on `cgb`): the read
    // in the machine cycle of the LFSR output's rise sees 0.
    let run = |model| {
        let mut apu = Apu::new(model);
        apu.write(0xFF21, 0xF0);
        apu.write(0xFF22, 0x08);
        apu.write(0xFF23, 0x80);
        (0..40)
            .map(|_| {
                apu.tick(0, false);
                u8::from(apu.pcm34() != 0)
            })
            .collect::<Vec<_>>()
    };
    let c = run(Model::Cgb);
    let first_c = c.iter().position(|&b| b == 1).unwrap();
    // CPU CGB C's LFSR rises a cycle before CPU CGB E's (its first-count
    // table) and its read hides that cycle: the first high read matches.
    let e = run(Model::CgbE);
    assert_eq!(first_c, e.iter().position(|&b| b == 1).unwrap());
}

#[test]
fn the_sweep_writes_back_to_a_channel_its_dac_turned_off() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 3): the
    // restart arms the write-back; only an overflow at a calculation
    // disarms it.
    let mut s = crate::apu::sweep::Sweep {
        reg: 0x11,
        ..Default::default()
    };
    s.restart(0x100, 0, 0);
    assert!(!s.calculate(0x100), "0x100 + 0x80 does not overflow");
    assert_eq!(
        s.tick(0x100, 0),
        Some(0x180),
        "written back, channel on or off"
    );
    s.reg = 0x17;
    assert!(s.calculate(0x7FF), "an overflow disarms it");
    s.reg = 0x11;
    assert!(!s.calculate(0x100));
    assert_eq!(s.tick(0x100, 0), None, "disarmed until the next restart");
}

#[test]
fn the_sweep_write_back_after_leaving_subtract_mode_wraps() {
    // Oracle only: the overflow gating the write-back is the one latched at
    // the calculation, under the direction then; clearing the direction bit
    // turns the channel off but the wrapped sum is still written back.
    let mut s = crate::apu::sweep::Sweep {
        reg: 0x1D,
        ..Default::default()
    };
    s.restart(0x400, 0, 0);
    assert!(!s.calculate(0x400));
    let (off, _) = s.write(0x15, 0, 0, None);
    assert!(off, "leaving subtract mode after a subtraction");
    assert_eq!(s.tick(0x400, 0), Some(0x3DF), "0x400 + !0x20, carry-in 0");
}
