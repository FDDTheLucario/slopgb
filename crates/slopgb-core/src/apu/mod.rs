// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU: 2 pulse channels, wave, noise (FF10-FF3F). Channels 1, 2 and 4, the
//! frame sequencer and the channels' clocking follow the behavioural
//! specification in docs/rederivation/apu.md; the wave channel, the length
//! counter and the output stage (mixer, resampler, taps) are their own
//! modules.
//!
//! Every APU clock divides the 4 MHz master clock and is held clear while
//! NR52 bit 7 is 0 (die sheets 1, 9, 15, 20; Pan Docs `Audio.md` §APU: the
//! APU's timing does not change in CGB double speed). The channels advance
//! one 2 MHz cycle per two dots, whichever speed the CPU runs at.
//!
//! References: Pan Docs ("Audio Registers", "Audio Details") and the gbdev
//! wiki "Game Boy Sound Operation" page (Blargg's dmg_sound research).

mod envelope;
mod io;
mod length;
mod noise;
mod output;
mod pulse;
mod sequencer;
mod wave;

use noise::Noise;
use pulse::{Pulse, Sweep};
use sequencer::{Edge, Event, Sequencer};
use wave::Wave;

use crate::Model;

/// Default output sample rate in Hz for [`GameBoy::drain_audio`], in effect
/// until a frontend overrides it via [`GameBoy::set_sample_rate`]. Exported
/// so frontends can size resamplers against it instead of copying the
/// literal.
///
/// [`GameBoy::drain_audio`]: crate::GameBoy::drain_audio
/// [`GameBoy::set_sample_rate`]: crate::GameBoy::set_sample_rate
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

/// The silicon revision, where the APU's behaviour differs between them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Revision {
    /// DMG, MGB, SGB, SGB2.
    Dmg,
    /// CPU CGB C (`Model::Cgb`).
    CgbC,
    /// CPU CGB E.
    CgbE,
    /// The AGB in CGB mode.
    Agb,
}

impl Revision {
    fn of(model: Model) -> Self {
        match model {
            Model::Cgb => Revision::CgbC,
            Model::CgbE => Revision::CgbE,
            Model::Agb => Revision::Agb,
            _ => Revision::Dmg,
        }
    }
}

/// Channels 1, 2 and 4, the NR52 power flag, the frame sequencer and the
/// clock phases the channels run on.
#[derive(Clone)]
pub(super) struct ChannelUnits {
    revision: Revision,
    /// NR52 bit 7.
    powered: bool,
    seq: Sequencer,
    /// Dots of APU time the machine has run that the APU has not: the APU
    /// advances in whole 2 MHz cycles, two dots and two output samples
    /// each, and a speed switch can leave one dot over (or owed).
    pending: i8,
    /// The CPU runs in double speed (as of the last [`Apu::tick`]).
    double_speed: bool,
    /// 2 MHz cycles since the power-on write, modulo 256: the 512 kHz
    /// phase the noise channel's trigger aligns to.
    phase: u8,
    /// A switching STOP entering double speed is pausing and the APU has
    /// yet to run the pause's two extra dots.
    lag: bool,
    /// The 1 MHz clock's phase: set when an odd number of 2 MHz cycles has
    /// passed since its anchor, the power-on write (CPU CGB C: the
    /// power-off write, the clock running on while the APU is off).
    odd: bool,
    ch1: Pulse,
    sweep: Sweep,
    ch2: Pulse,
    ch4: Noise,
}

impl ChannelUnits {
    fn new(revision: Revision) -> Self {
        let mut units = Self {
            revision,
            powered: true,
            // The next event clocks the length counters (a fresh APU, as
            // the unit tests drive it; the post-boot install sets its own).
            seq: Sequencer {
                seen_high: false,
                events: 1,
                phase: sequencer::PowerOnPhase::Settled,
            },
            pending: 0,
            double_speed: false,
            phase: 0,
            lag: false,
            odd: false,
            ch1: Pulse::new(),
            sweep: Sweep::default(),
            ch2: Pulse::new(),
            ch4: Noise::new(),
        };
        // Powered from the start, the DMG's noise divider runs from the
        // start too (die sheet 20: only the APU reset stops it).
        units.ch4.power_on(revision == Revision::Dmg);
        units
    }

    /// 2 MHz cycles from an NRx4 trigger to the first 1 MHz grid point the
    /// pulse channel can tick on, past its period: 4 from a stopped
    /// channel, 2 when the channel is on (same-suite `channel_{1,2}_delay`,
    /// `_restart`, `_align`), one less on CPU CGB C, whose grid runs a
    /// 2 MHz cycle ahead (Derived instants, "The step grid").
    fn start_delay(&self, ch: &Pulse) -> u16 {
        let base = if ch.on { 2 } else { 4 };
        base - u16::from(self.revision == Revision::CgbC)
    }

    /// 2 MHz cycles past a pulse tick's own that its reload still takes a
    /// period write: one, the AGB none (same-suite
    /// `channel_1_freq_change_timing-*`, Derived instants "The
    /// frequency-high write race").
    /// CPU CGB C's tick falls in the first half of a single-speed machine
    /// cycle, past which the reload has closed (oracle only).
    fn reload_open(&self) -> u8 {
        match self.revision {
            Revision::Agb => 0,
            Revision::CgbC => u8::from(self.double_speed),
            Revision::CgbE | Revision::Dmg => 1,
        }
    }

    /// 2 MHz cycles past a pulse tick's own that an NRx4 write still steps
    /// its position back: the reload's window, and one cycle on CPU CGB C
    /// at either speed (oracle only).
    fn step_back_open(&self) -> u8 {
        if self.revision == Revision::CgbC {
            1
        } else {
            self.reload_open()
        }
    }

    /// One 2 MHz cycle of the channel clocks.
    fn cycle(&mut self) {
        self.phase = self.phase.wrapping_add(1);
        self.ch1.env.cycle();
        self.ch2.env.cycle();
        self.ch4.env.cycle();
        self.ch1.cycle();
        self.ch2.cycle();
        self.ch4.cycle(self.revision == Revision::Dmg);
    }
}

#[derive(Clone)]
pub struct Apu {
    cgb: bool,
    units: ChannelUnits,
    ch3: Wave,
    nr50: u8,
    nr51: u8,
    /// Per-channel mute mask: bit `(channel-1)` set => channel silenced in
    /// [`Self::mix`]. A frontend/debugger control (bgb's "Sound channel"
    /// submenu), NOT hardware — it survives NR52 power cycles and defaults
    /// to 0 (all audible) so it never perturbs golden output.
    mute_mask: u8,
    // Output stage.
    cycles_per_sample: f64,
    sample_frac: f64,
    sum_l: f32,
    sum_r: f32,
    sum_count: u32,
    hp_charge: f32,
    hp_cap_l: f32,
    hp_cap_r: f32,
    samples: Vec<(f32, f32)>,
    /// Cap on `samples` (one second of audio) so headless runs that never
    /// call [`Self::drain_samples`] stay flat in memory.
    max_samples: usize,
    /// Raw audio tap: one stereo sample per dot, taken straight off
    /// [`Self::mix`] *before* the box-average resampler and the high-pass
    /// stage of [`Self::output_cycle`] (see [`Self::drain_raw_samples`]).
    raw_samples: Vec<(f32, f32)>,
    /// Joypad → "Audio channels" recording tap (a frontend control, NOT
    /// hardware). When set, [`Self::output_cycle`] also emits each channel's
    /// isolated mono analog output into `channel_samples`, box-averaged over
    /// the *same* window as the mixed `samples` (so the four tracks line up
    /// with the mix). Default off — the tap is fully gated, so the golden
    /// path is byte-identical and it never feeds emulated state.
    record_channels: bool,
    channel_samples: [Vec<f32>; 4],
    ch_sum: [f32; 4],
    ch_count: u32,
}

/// Cap on [`Apu::raw_samples`] (two frames of dots): the tap exists for
/// single-frame test assertions — a consumer further behind has lost the
/// window it cares about — and headless runs never drain at all.
const RAW_SAMPLE_CAP: usize = 2 * crate::CYCLES_PER_FRAME as usize;

impl Apu {
    pub fn new(model: Model) -> Self {
        let cgb = model.is_cgb();
        let mut apu = Self {
            cgb,
            units: ChannelUnits::new(Revision::of(model)),
            ch3: Wave::new(cgb),
            nr50: 0,
            nr51: 0,
            mute_mask: 0,
            cycles_per_sample: 0.0,
            sample_frac: 0.0,
            sum_l: 0.0,
            sum_r: 0.0,
            sum_count: 0,
            hp_charge: 0.0,
            hp_cap_l: 0.0,
            hp_cap_r: 0.0,
            samples: Vec::new(),
            max_samples: 0,
            raw_samples: Vec::new(),
            record_channels: false,
            channel_samples: Default::default(),
            ch_sum: [0.0; 4],
            ch_count: 0,
        };
        apu.set_sample_rate(DEFAULT_SAMPLE_RATE);
        apu
    }

    /// The divider bit the sequencer samples (Pan Docs §DIV-APU).
    fn sequencer_bit(div: u16, double_speed: bool) -> bool {
        div & if double_speed { 0x2000 } else { 0x1000 } != 0
    }

    /// A write to DIV (FF04) in single or double speed (`double_speed`).
    /// Called from the I/O write dispatch inside the write's own M-cycle,
    /// before the timer applies the reset; the APU sees the reset in this
    /// cycle rather than at the next [`Self::tick`]. Also called by
    /// the speed-switch STOP's DIV reset (`stop_div_reset`,
    /// `stop_div_reset_step`) when the reset is applied in the direction
    /// that keeps the speed, and with `false` when the machine has just
    /// left double speed through the interrupt-pending path.
    ///
    /// The cleared bit is an event when the sampler last saw it set
    /// (gambatte `ch{1..4}_late_div_write_nr52_{1,2}{a,b}`).
    pub fn div_write(&mut self, _double_speed: bool) {
        if self.units.powered
            && let Edge::Fall(ev) = self.units.seq.sample(false)
        {
            self.event(ev);
        }
    }

    /// The DIV reset of a speed-switching STOP, called from
    /// `stop_div_reset` when the switch leaves double speed and from
    /// `stop_div_reset_step` when the interrupt-pending switch enters it.
    pub fn div_write_switching(&mut self) {
        self.div_write(true);
    }

    /// Advance one machine M-cycle (4 dots in single speed, 2 in double).
    /// Called by `tick_machine` after the timer step with the timer's
    /// internal DIV counter and the current speed, and by the post-boot
    /// install (`Interconnect::apply_post_boot_state`) to run the APU
    /// through synthetic DIV time. The APU emits one raw and one resampler
    /// input per dot through `output_cycle`.
    pub fn tick(&mut self, div: u16, double_speed: bool) {
        self.units.double_speed = double_speed;
        if self.units.powered {
            match self
                .units
                .seq
                .sample(Self::sequencer_bit(div, double_speed))
            {
                Edge::Fall(ev) => self.event(ev),
                Edge::Rise => {
                    let u = &mut self.units;
                    u.ch1.env.arm();
                    u.ch2.env.arm();
                    u.ch4.env.arm();
                }
                Edge::None => {}
            }
        }
        let dots: i8 = if double_speed { 2 } else { 4 };
        if self.units.lag {
            // The pause's first cycle: the two dots the PPU's realignment
            // advances without the APU.
            self.units.lag = false;
            self.units.pending += 2;
        }
        self.units.pending += dots;
        while self.units.pending >= 2 {
            self.units.pending -= 2;
            self.cycle_and_output();
        }
    }

    /// One 2 MHz cycle of APU time, two dots: the wave channel's counter
    /// runs per dot, the other channels on the cycle's second dot, and the
    /// mixer takes one sample per dot.
    fn cycle_and_output(&mut self) {
        if self.units.powered {
            self.ch3.step();
        }
        self.output_cycle();
        let u = &mut self.units;
        if u.powered || u.revision == Revision::CgbC {
            u.odd = !u.odd;
            if u.powered {
                u.cycle();
            }
        }
        if self.units.powered {
            self.ch3.step();
        }
        self.output_cycle();
    }

    /// A sequencer event: length counters on stage 0's fall, the sweep
    /// timer on stage 1's, the envelopes' period counters on stage 2's and
    /// their step flip-flops on every event.
    fn event(&mut self, ev: Event) {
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
        if ev.sweep && u.ch1.on {
            match u.sweep.clock() {
                Ok(Some(p)) => u.ch1.period = p,
                Ok(None) => {}
                Err(()) => u.ch1.on = false,
            }
        }
        u.ch1.env.event(ev.envelope);
        u.ch2.env.event(ev.envelope);
        u.ch4.env.event(ev.envelope);
    }

    /// The APU side of a switching STOP that leaves double speed. Called
    /// by `stop_impl` right after it switches the PPU to single speed,
    /// before the STOP's skipped-byte read cycle.
    pub fn leave_double_speed(&mut self) {
        self.units.pending -= 1;
    }

    /// The pause of a switching STOP that enters double speed is two dots
    /// longer for the APU than its machine cycles. Called by `stop_impl`
    /// with `true` when the machine enters double speed and with `false`
    /// when the pause ends.
    pub fn set_double_speed_lag(&mut self, lag: bool) {
        self.units.lag = lag;
    }

    /// Mute or un-mute one APU channel (1-4) in the mixer. A frontend/
    /// debugger control, not hardware: see [`Self::mute_mask`]. Channels
    /// outside 1..=4 are ignored.
    pub fn set_channel_mute(&mut self, channel: u8, muted: bool) {
        if let 1..=4 = channel {
            let bit = 1u8 << (channel - 1);
            if muted {
                self.mute_mask |= bit;
            } else {
                self.mute_mask &= !bit;
            }
        }
    }

    /// Whether channel `channel` (1-4) is currently muted by
    /// [`Self::set_channel_mute`]. Out-of-range channels read `false`.
    #[must_use]
    pub fn channel_muted(&self, channel: u8) -> bool {
        matches!(channel, 1..=4) && self.mute_mask & (1 << (channel - 1)) != 0
    }

    /// Install the frame-sequencer step the boot ROM left behind
    /// ([`crate::PostBootState::apu_div_step`], 0-7): the events the
    /// sequencer has counted, less the one its power-on made. Called once
    /// by the post-boot install after its APU warm-up ticks.
    pub(crate) fn set_post_boot_div_step(&mut self, step: u8) {
        self.units.seq.events = (step + 1) & 7;
    }

    /// The frame-sequencer step (0-7), for the post-boot install's tests.
    #[cfg(test)]
    pub(crate) fn div_step(&self) -> u8 {
        self.units.seq.events.wrapping_sub(1) & 7
    }

    /// Advance channel 1's frequency unit by `cycles` 2 MHz cycles without
    /// running the rest of the APU: the post-boot install's beep tail
    /// ([`crate::PostBootState::beep_duty_advance`]), called once after the
    /// warm-up ticks. A channel that was never triggered steps nothing,
    /// which is what makes this inert on SGB: that boot writes the
    /// frequency but never triggers.
    pub(crate) fn advance_beep_duty(&mut self, cycles: u16) {
        for _ in 0..cycles {
            self.units.ch1.cycle();
        }
    }

    /// The raw 16 stored wave-RAM bytes (FF30-FF3F), for the debug I/O viewer.
    /// Bypasses the CPU read gating of [`Self::read`] (which returns 0xFF or the
    /// volatile current sample byte while the channel plays). Side-effect-free.
    #[must_use]
    pub fn wave_ram(&self) -> [u8; 16] {
        self.ch3.ram()
    }

    /// The stored wave-RAM bytes, for the power-on fill and the post-boot
    /// install.
    pub(crate) fn wave_ram_mut(&mut self) -> &mut [u8; 16] {
        self.ch3.ram_mut()
    }

    /// CGB PCM12 (FF76): channel 1 digital output in the low nibble,
    /// channel 2 in the high nibble (Pan Docs "PCM amplitude readouts").
    /// Called by the CGB I/O read dispatch in the CPU's read M-cycle, after
    /// that cycle's [`Self::tick`].
    pub fn pcm12(&self) -> u8 {
        let u = &self.units;
        if u.revision == Revision::CgbC {
            u.ch1.pcm_hiding_rise() | u.ch2.pcm_hiding_rise() << 4
        } else {
            u.ch1.digital() | u.ch2.digital() << 4
        }
    }

    /// CGB PCM34 (FF77): channel 3 low nibble, channel 4 high nibble.
    /// Called like [`Self::pcm12`].
    pub fn pcm34(&self) -> u8 {
        self.ch3.digital() | self.units.ch4.digital() << 4
    }

    /// Whether channel `ch` (0-3, channels 1-4) has its DAC on, and its
    /// digital output (0-15) at this dot. Called by the output stage once
    /// per channel per dot ([`Self::mix`]) and by the per-channel recording
    /// tap ([`Self::channel_analog`]); the stage maps the pair to an analog
    /// level and routes it by NR51.
    pub(super) fn channel_output(&self, ch: usize) -> (bool, u8) {
        let u = &self.units;
        match ch {
            0 => (u.ch1.env.dac_on(), u.ch1.digital()),
            1 => (u.ch2.env.dac_on(), u.ch2.digital()),
            2 => (self.ch3.dac, self.ch3.digital()),
            _ => (u.ch4.env.dac_on(), u.ch4.digital()),
        }
    }
}

#[path = "state.rs"]
mod state;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
