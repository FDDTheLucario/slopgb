// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Sweep unit behaviours (docs/rederivation/apu.md §Analysis: task 7,
//! §Implementation round 4).

use super::*;

/// Tick to the end of the next sequencer event that clocks the sweep timer.
fn to_sweep_clock(h: &mut H) {
    loop {
        let before = h.apu.units.seq.events;
        h.tick();
        let now = h.apu.units.seq.events;
        if now != before && now & 3 == 0 {
            return;
        }
    }
}

#[test]
fn an_overflow_kill_leaves_the_write_back_armed_with_the_wrapped_sum() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 4): the
    // restart's calculation at $600, step 1, increasing, overflows ($900)
    // and turns the channel off; the next sweep tick still writes $100.
    // Subtracting by then, the carry-in makes it $101.
    for (nr10, written) in [(0x11, 0x100), (0x19, 0x101)] {
        let mut h = H::cgb();
        h.w(0xFF12, 0xF0);
        h.w(0xFF10, 0x11);
        h.w(0xFF14, 0x86);
        h.ticks(16);
        assert!(!h.ch_on(1), "the restart's calculation overflows");
        h.w(0xFF10, nr10);
        to_sweep_clock(&mut h);
        assert_eq!(h.apu.units.ch1.period, written, "NR10 = {nr10:02X}");
    }
}

/// Double speed: an overflowing channel 1 triggered `delay` machine cycles
/// after a power cycle; the machine cycle, counted from the power cycle, in
/// which the restart's calculation turns it off.
fn double_speed_kill(model: Model, delay: u32) -> u32 {
    let mut apu = Apu::new(model);
    let mut div = 0u16;
    let mut tick = |apu: &mut Apu| {
        div = div.wrapping_add(4);
        apu.tick(div, true);
    };
    tick(&mut apu);
    apu.write(0xFF26, 0x00);
    // Two cycles: CPU CGB C's grid, anchored at the power-off, and CPU CGB
    // E's, at the power-on, coincide.
    tick(&mut apu);
    tick(&mut apu);
    apu.write(0xFF26, 0x80);
    apu.write(0xFF12, 0xF0);
    apu.write(0xFF10, 0x11);
    for _ in 0..delay {
        tick(&mut apu);
    }
    apu.write(0xFF14, 0x87);
    let mut n = delay;
    while apu.read(0xFF26) & 1 != 0 {
        tick(&mut apu);
        n += 1;
        assert!(n < 1000, "the restart's calculation never overflowed");
    }
    n
}

#[test]
fn a_cgb_c_double_speed_trigger_reaches_the_sweep_5_dots_on() {
    // Oracle only (docs/rederivation/apu.md §Implementation round 4): CPU
    // CGB C's sweep takes a double-speed trigger at the first 1 MHz edge 5
    // dots after its machine cycle, CPU CGB E's 3: a trigger whose cycle
    // ends 3 or 4 dots before an edge reaches CPU CGB E's sweep at that edge
    // and CPU CGB C's at the next, 2 cycles later (fuzz seed 49 in double
    // speed on `cgb`; probes at 8 trigger phases, steps 1 and 2, from off
    // and running).
    let c: Vec<u32> = (10..14).map(|d| double_speed_kill(Model::Cgb, d)).collect();
    let e: Vec<u32> = (10..14)
        .map(|d| double_speed_kill(Model::CgbE, d))
        .collect();
    assert_eq!(e, [e[0], e[0] + 2, e[0] + 2, e[0] + 4]);
    assert_eq!(c, [e[0] + 2, e[0] + 2, e[0] + 4, e[0] + 4]);
}

#[test]
fn the_apu_reset_arms_the_write_back_seven_timer_clocks_from_its_end() {
    // Oracle only (fuzz seed 168 on every revision): after a power cycle,
    // with channel 1 never triggered since, the 7th sweep clock is a tick
    // and writes back the cleared latches' sum, the carry-in alone.
    for (make, nr10, written) in [
        (H::dmg as fn() -> H, 0xCC, 1),
        (H::cgb, 0xCC, 1),
        (H::cgb_c, 0xCC, 1),
        (H::cgb, 0xC4, 0),
    ] {
        let mut h = make();
        h.ticks(1024); // the sequencer bit high: the power-on is no event
        h.w(0xFF26, 0x00);
        h.w(0xFF26, 0x80);
        h.w(0xFF10, nr10);
        h.w(0xFF13, 0x10);
        for _ in 0..6 {
            to_sweep_clock(&mut h);
        }
        assert_eq!(h.apu.units.ch1.period, 0x10, "no tick in six clocks");
        to_sweep_clock(&mut h);
        assert_eq!(h.apu.units.ch1.period, written, "NR10 = {nr10:02X}");
        h.w(0xFF14, 0x34);
        assert_eq!(h.apu.units.ch1.period, 0x400 | written);
    }
}

#[test]
fn a_tick_inside_the_restarts_calculation_writes_the_cleared_latches_sum() {
    // DMG-CPU B sheets 12 and 13: the restart clears both adder latches
    // (`KYLY`), only the shift counter's end strobes them (`BYTE`, `ADAD`),
    // and the sweep tick (`BEXA`) clocks the adder's sum into the frequency
    // register. A tick before the strobe writes the carry-in alone.
    for (nr10, written) in [(0x17, 0), (0x1F, 1)] {
        let mut s = Sweep::reset();
        s.reg = nr10;
        s.restart(0x400, 0, 100);
        assert!(s.calc_at.is_some(), "the restart's calculation is shifting");
        assert_eq!(s.tick(0x400, 200), Some(written), "NR10 = {nr10:02X}");
    }
}
