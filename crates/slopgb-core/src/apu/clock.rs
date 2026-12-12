// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The APU's time base (docs/rederivation/apu.md §Analysis: task 3): one
//! count of master-clock dots drives the channels, the sequencer's sampler
//! and the sweep's instants; the CPU's machine cycles, and a speed switch's
//! pause, are intervals of it.

use super::sweep::before;
use super::*;

/// Dots after the trigger's capture edge that the restart holds the sweep
/// timer: a sequencer clock in that window is lost (W5: gambatte
/// `ch1_init_reset_sweep_counter_timing_{1..12}`, the trigger write ending 4
/// dots before the clock lost and 8 counted on dmg08, 8 lost and 12 counted
/// on cgb04c; same-suite `channel_1_sweep_restart_2` on CPU CGB E; the AGB's
/// is oracle only).
const SWEEP_HOLD_DMG: u32 = 2;
const SWEEP_HOLD_CGB: u32 = 6;

/// Dots after a pulse tick that a register write still reaches its reload
/// (K11: CPU CGB E and the AGB 1, CPU CGB C 3; oracle only, the captures
/// bracket them to a machine cycle).
fn reload_dots(revision: Revision) -> u32 {
    if revision == Revision::CgbC { 3 } else { 1 }
}

impl Apu {
    /// The divider bit the sequencer samples (Pan Docs §DIV-APU).
    pub(super) fn sequencer_bit(div: u16, double_speed: bool) -> bool {
        div & if double_speed { 0x2000 } else { 0x1000 } != 0
    }

    /// A write to DIV (FF04), or STOP's reset of it, at the end of the
    /// current machine cycle in single or double speed. Called from the I/O
    /// write dispatch inside the write's own M-cycle, before the timer
    /// applies the reset, and by STOP's resets (`stop_div_clear`,
    /// `stop_div_clear_late`).
    ///
    /// The clear is a fall of the sequencer bit like a counted one (Q2,
    /// gambatte `ch{1..4}_late_div_write_nr52_{1,2}{a,b}`): sampled at the
    /// first 2 MHz edge at or after the cycle's end less 3 dots in single
    /// speed, at or after it in double speed. An edge this cycle has
    /// passed samples it now; a later one, at the next machine cycle.
    ///
    /// An envelope step that the clear makes now falls after the cycle's
    /// own clocks, so CPU CGB C's double-speed PCM12 read of the next cycle
    /// is past it and reads the new volume (oracle only: fuzz seeds 7 and 80
    /// in double speed on `cgb`, a DIV write stepping channels 1 and 2).
    pub fn div_write(&mut self, double_speed: bool) {
        let u = &mut self.units;
        if !u.powered {
            return;
        }
        u.seq.input = false;
        let lead = if double_speed { 0 } else { 3 };
        let at = u.edge2(u.clock.wrapping_sub(lead));
        if before(u.clock, at) {
            return;
        }
        if let Edge::Fall(ev) = u.seq.sample(false) {
            self.event(ev, at);
            let u = &mut self.units;
            for env in [&mut u.ch1.env, &mut u.ch2.env, &mut u.ch4.env] {
                env.close_step_window();
            }
        }
    }

    /// STOP's DIV reset after a switch out of double speed (`stop_div_clear`,
    /// `stop_div_clear_late`): the sampler takes the cleared bit without an
    /// event. An event there fails gambatte `speedchange_ch2_nr52_ds_1a`,
    /// `speedchange2_ch2_nr52_1a` and `speedchange4_ch2_nr52_1a` [cgb04c]
    /// where the sampler last saw the bit high, and, where it saw it low,
    /// age `speed-switch/spsw-ch2-lc-delay-cgbBCE` [Cgb, CgbE] and gambatte
    /// `speedchange{2,3,4,5}_ch2_nr52_2a`, `speedchange{3,5}_ch2_nr52_1a`,
    /// `speedchange{,2}_ch2_nr52_ds_2a` and `speedchange2_ch2_nr52_ds_1a`
    /// [cgb04c]. The event `_ds_2{a,b}` need is bit 12's fall in the operand
    /// read, see [`Self::tick`].
    pub fn div_write_switching(&mut self) {
        let u = &mut self.units;
        u.seq.seen_high = false;
        u.seq.input = false;
    }

    /// Advance one machine M-cycle (4 dots in single speed, 2 in double).
    /// Called by `tick_machine` after the timer step with the timer's
    /// internal DIV counter and the current speed, and by the post-boot
    /// install (`Interconnect::apply_post_boot_state`) to run the APU
    /// through synthetic DIV time. The APU emits one raw and one resampler
    /// input per dot through `output_cycle`.
    pub fn tick(&mut self, div: u16, double_speed: bool) {
        let u = &mut self.units;
        if u.double_speed != double_speed && u.seq.phase != sequencer::PowerOnPhase::Released {
            // The sequencer bit's select follows the speed: the sampler's
            // last view is re-read as the newly selected bit of the divider
            // it saw, so the switch itself is no edge: gambatte
            // `speedchange/speedchange_ch2_nr52_ds_2b`,
            // `speedchange2_ch2_nr52_2b` and `speedchange4_ch2_nr52_2b`
            // [cgb04c] (NR52 = `F0`) fail when the select's move counts as
            // one. A sampler released by a power-on and not yet sampled
            // keeps its reset view.
            let seen = Self::sequencer_bit(u.seq.div, double_speed);
            u.seq.seen_high = seen;
            u.seq.input = seen;
        }
        u.double_speed = double_speed;
        let base: i8 = if double_speed { 2 } else { 4 };
        let dots = (base + std::mem::take(&mut u.adjust)) as u32;
        let start = u.clock;
        let end = start.wrapping_add(dots);
        if u.powered {
            self.sample_sequencer(div, double_speed, start, end);
        }
        let u = &mut self.units;
        u.clock = end;
        u.seq.div = div;
        let mut d = u.reached(start);
        let to = u.reached(end);
        while before(d, to) {
            d = d.wrapping_add(1);
            self.dot(d);
        }
    }

    /// The sequencer's sampler on the 2 MHz edges of this machine cycle,
    /// `(start, end]`: a fall that the divider shows at the cycle's end is
    /// seen from 3 dots before it in single speed, at it in double speed
    /// (K9: gambatte `speedchange_ch2_nr52_1{a,b}` after an enter,
    /// `ch2_late_div_write_nr52_ds_1{a,b}` powered on in double speed; the
    /// single-speed lead of 3 is the sweep's ordering, W1, oracle only). An
    /// event acts from the start of the machine cycle its edge falls in.
    fn sample_sequencer(&mut self, div: u16, double_speed: bool, start: u32, end: u32) {
        let lead = if double_speed { 0 } else { 3 };
        let change = end.wrapping_sub(lead);
        let new = Self::sequencer_bit(div, double_speed);
        let mut x = self.units.edge2(start.wrapping_add(1));
        while !before(end, x) {
            let u = &mut self.units;
            let bit = if before(x, change) { u.seq.input } else { new };
            match u.seq.sample(bit) {
                Edge::Fall(ev) => self.event(ev, x),
                // Oracle only: the envelopes arm on the bit's rise and step
                // at the next event (the die reading, Q4, has both on falls
                // of the synchronised bit; gambatte
                // `ch2_init_reset_env_counter_timing_*` fit either).
                Edge::Rise => {
                    u.ch1.env.arm();
                    u.ch2.env.arm();
                    u.ch4.env.arm();
                }
                Edge::None => {}
            }
            x = x.wrapping_add(2);
        }
        self.units.seq.input = new;
    }

    /// One dot: on a 2 MHz edge the channels' clocks and the sweep's
    /// calculation instant, then the wave channel's counter and the
    /// mixer's sample.
    fn dot(&mut self, d: u32) {
        let u = &mut self.units;
        if u.powered {
            if (d ^ u.grid2) & 1 == 0 {
                u.cycle();
            }
            if let Some(c) = u.sweep.calc_at
                && !before(d, c)
                && u.sweep.calculate(u.ch1.period)
            {
                u.ch1.on = false;
            }
            self.ch3.step();
        }
        self.output_cycle();
    }

    /// A sequencer event at instant `at`: length counters on stage 0's
    /// fall, the sweep timer on stage 1's, the envelopes' period counters
    /// on stage 2's and their step flip-flops on every event.
    pub(super) fn event(&mut self, ev: Event, at: u32) {
        let u = &mut self.units;
        if ev.length {
            if u.ch1.length.clock() {
                u.ch1.on = false;
            }
            if u.ch2.length.clock() {
                u.ch2.on = false;
            }
            if self.ch3.length.clock() {
                self.ch3.enabled = false;
            }
            if u.ch4.length.clock() {
                u.ch4.on = false;
            }
        }
        if ev.sweep && u.sweep.clock(at) {
            u.sweep_tick(at);
        }
        u.ch1.env.event(ev.envelope);
        u.ch2.env.event(ev.envelope);
        u.ch4.env.event(ev.envelope);
    }

    /// The APU side of a switching STOP that leaves double speed through the
    /// pause. Called by `switch_with_pause` before the pause: the next
    /// machine cycle is a dot short of real time (`LEAVE_EXTRA_DOTS`). A
    /// switch taken with an interrupt pending has no pause and holds the PPU
    /// no dot, so it does not call this (Pan Docs KEY1: the LCD and the sound
    /// keep one clock through a speed switch).
    pub fn leave_double_speed(&mut self) {
        self.units.adjust = LEAVE_EXTRA_DOTS;
    }

    /// The pause of a switching STOP that enters double speed: called by
    /// `run_pause` with `true` before its first double-speed machine cycle,
    /// which runs two dots beyond its own (`ENTER_EXTRA_DOTS`), and with
    /// `false` after each cycle.
    pub fn set_double_speed_lag(&mut self, lag: bool) {
        if lag {
            self.units.adjust = ENTER_EXTRA_DOTS;
        }
    }
}

impl ChannelUnits {
    /// A sweep tick at instant `t`: the write-back acts as a register write
    /// at `t`, so a pulse tick no more than [`reload_dots`] before it
    /// reloads the new period (W6); the next calculation starts on the
    /// first edge of the 1 MHz grid's other half after `t`, `step` 1 MHz
    /// cycles on (W2).
    pub(super) fn sweep_tick(&mut self, t: u32) {
        let calc = self
            .opposite(t.wrapping_add(1))
            .wrapping_add(4 * u32::from(self.sweep.step()));
        let Some(period) = self.sweep.tick(self.ch1.period, calc) else {
            return;
        };
        self.ch1.period = period;
        if let Some(last) = self.last_pulse_tick(&self.ch1)
            && !before(last.wrapping_add(reload_dots(self.revision)), t)
        {
            self.ch1.retarget();
        }
    }

    /// The instant of a pulse channel's last tick, if it has ticked since
    /// its trigger.
    fn last_pulse_tick(&self, ch: &Pulse) -> Option<u32> {
        (ch.since_tick != u8::MAX)
            .then(|| self.last_edge().wrapping_sub(2 * u32::from(ch.since_tick)))
    }

    /// Channel 1's restart of the sweep at an NR14 trigger written at the
    /// end of the current machine cycle: the capture edge is the first
    /// 1 MHz edge 3 dots on, the pulse starts there (4 dots later from
    /// off), and the restart's calculation follows the start as a tick's
    /// does (W4).
    ///
    /// CPU CGB C in double speed takes the trigger at the first edge 5 dots
    /// on (oracle only: an overflowing restart's kill at 8 consecutive
    /// trigger cycles, steps 1 and 2, from off and running, 2 cycles later
    /// than CPU CGB E's at every other one; 4 dots fits none of them; a
    /// `channel_1_sweep_restart_2`-style kernel in double speed on a CPU CGB
    /// C would settle it).
    pub(super) fn restart_sweep(&mut self, was_on: bool) {
        let lead = if self.revision == Revision::CgbC && self.double_speed {
            5
        } else {
            3
        };
        let capture = self.edge1(self.clock.wrapping_add(lead));
        let start = capture.wrapping_add(if was_on { 0 } else { 4 });
        let calc = self
            .opposite(start.wrapping_add(1))
            .wrapping_add(4 * u32::from(self.sweep.step()));
        let hold = if self.revision == Revision::Dmg {
            SWEEP_HOLD_DMG
        } else {
            SWEEP_HOLD_CGB
        };
        self.sweep
            .restart(self.ch1.period, capture.wrapping_add(hold), calc);
    }

    /// An NR10 write at the end of the current machine cycle.
    pub(super) fn write_nr10(&mut self, value: u8) {
        let next = self.edge2(self.clock.wrapping_add(1));
        let latch = (self.revision == Revision::CgbC).then_some(self.ch1.period);
        let (off, tick) = self.sweep.write(value, self.clock, next, latch);
        if off {
            self.ch1.on = false;
        }
        if tick {
            self.sweep_tick(next);
        }
    }
}
