// SPDX-License-Identifier: MIT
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
mod sweep;
mod wave;

use noise::Noise;
use pulse::Pulse;
use sequencer::{Edge, Event, Sequencer};
use sweep::Sweep;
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

/// A speed-switching STOP lasts 65548 real dots entering double speed and
/// 131077 leaving it, from the end of the machine cycle before the `stop`
/// fetch to the end of the `stop` step (docs/rederivation/apu.md K1, K2:
/// gambatte `speedchange{2,3}_ch1_*_timing{,_nop}_2` below,
/// `speedchange{4,5}_ch1_*_timing{,_nop}_1` above, half-dot brackets
/// (65547.5, 65548.5) and (131076.5, 131077.5)). Its machine cycles come to
/// 65546 entering (three single-speed cycles and 0x7FFF double-speed ones)
/// and 131078 leaving (a double-speed fetch, two single-speed cycles and
/// 0x7FFF more): the APU runs the difference in the pause's first
/// double-speed cycle entering and in the first cycle after the leave
/// (`Apu::leave_double_speed`) leaving (oracle only, the dots' place: the
/// in-pause PCM12 of a channel running through a switch would settle it).
const ENTER_EXTRA_DOTS: i8 = 2;
const LEAVE_EXTRA_DOTS: i8 = -1;

/// The first instant at or after `t` on the grid of period `p` (2 or 4
/// dots) through `anchor`.
fn grid_at(t: u32, anchor: u32, p: u32) -> u32 {
    t.wrapping_add(anchor.wrapping_sub(t) & (p - 1))
}

/// The dots of parity `p` between `a` and `b` (exclusive, inclusive).
fn dots_between(a: u32, b: u32, p: u32) -> u32 {
    let d = b.wrapping_sub(a);
    (d >> 1) + (d & (a ^ p) & 1)
}

/// Channels 1, 2 and 4, the NR52 power flag, the frame sequencer and the
/// clock the channels run on.
#[derive(Clone)]
pub(super) struct ChannelUnits {
    revision: Revision,
    /// NR52 bit 7.
    powered: bool,
    seq: Sequencer,
    /// Real time: the master clock's dots, wrapping. Every APU clock is a
    /// divider of it (die sheets 1, 9, 15, 20), and a speed switch moves
    /// the CPU against it, never it (docs/rederivation/apu.md §Analysis:
    /// task 3). The channels and the mixer have run the dots up to the
    /// last 2 MHz edge it has reached ([`Self::reached`]): a machine cycle
    /// that ends between two edges leaves its last dot to the next (task
    /// 3's granule lag, `o mod 2`).
    clock: u32,
    /// `clock` at the power-on write: the noise channel's 512 kHz phase
    /// counts the 2 MHz edges since.
    released: u32,
    /// An instant on the 2 MHz grid the channels, the sequencer's sampler
    /// and the sweep run on: the first edge 3 dots after the end of a
    /// single-speed power-on write's machine cycle, 4 after a double-speed
    /// one's (task 3 item 2). The channels' edge at an instant acts before
    /// the mixer's sample of that dot. A power-on write that moves the grid
    /// moves the dots run with it: the mixer's sample of the write's own
    /// dot is taken again, or the dot is not sampled (oracle only: the raw
    /// audio of a channel triggered after a power-on in single speed that
    /// follows a switch out of double speed).
    grid2: u32,
    /// An instant on the pulse channels' 1 MHz grid, placed alike from the
    /// power-on write (CPU CGB C: from the power-off write, task 3 item 3).
    grid1: u32,
    /// Dots the next machine cycle runs beyond its own: a switch's pause
    /// lasts its real length (`ENTER_EXTRA_DOTS`, `LEAVE_EXTRA_DOTS`), not its
    /// machine cycles'.
    adjust: i8,
    /// The CPU runs in double speed (as of the last [`Apu::tick`]).
    double_speed: bool,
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
                input: false,
                div: 0,
                events: 1,
                phase: sequencer::PowerOnPhase::Settled,
            },
            clock: 0,
            released: 0,
            grid2: 0,
            grid1: 0,
            adjust: 0,
            double_speed: false,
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

    /// Dots from the end of an NR52 write's machine cycle to the first
    /// 1 MHz edge of the clocks it releases: 3 in single speed, 4 in double
    /// (K6: `channel_{1,2}_align` bracket the double-speed value to (2, 4]
    /// and `channel_{1,2}_delay` the single-speed one to (0, 4]; 3 and 4
    /// exactly are oracle only).
    fn first_edge(&self) -> u32 {
        if self.double_speed { 4 } else { 3 }
    }

    /// The last 2 MHz edge at or before `t`.
    fn reached(&self, t: u32) -> u32 {
        t.wrapping_sub((t ^ self.grid2) & 1)
    }

    /// The last 2 MHz edge the channels have run.
    fn last_edge(&self) -> u32 {
        self.reached(self.clock)
    }

    /// The pulse channels' 1 MHz phase: the last 2 MHz edge was on the 1 MHz
    /// grid's other half.
    fn odd(&self) -> bool {
        self.last_edge().wrapping_sub(self.grid1) & 3 == 2
    }

    /// 2 MHz edges since the power-on write, modulo 256: the 512 kHz phase
    /// the noise channel's trigger aligns to.
    fn phase(&self) -> u8 {
        dots_between(self.released, self.last_edge(), self.grid2) as u8
    }

    /// The first instant on the 1 MHz grid at or after `t`.
    fn edge1(&self, t: u32) -> u32 {
        grid_at(t, self.grid1, 4)
    }

    /// The first instant at or after `t` on the 1 MHz grid's other half,
    /// the sweep's shift clock.
    fn opposite(&self, t: u32) -> u32 {
        grid_at(t, self.grid1.wrapping_add(2), 4)
    }

    /// The first 2 MHz edge at or after `t`.
    fn edge2(&self, t: u32) -> u32 {
        grid_at(t, self.grid2, 2)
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
    /// cycle, past which the reload has closed (oracle only). In double
    /// speed every revision takes a write in the tick's own machine cycle
    /// and not one in the next (oracle only: NR13 and NR14 written at each
    /// cycle around a tick, after a switch and with the APU powered on in
    /// double speed, `cgbe`, `agb`, `cgb`; fuzz seed 157 in double speed on
    /// `cgbe`, docs/rederivation/apu.md §Implementation round 4).
    fn reload_open(&self) -> u8 {
        match self.revision {
            Revision::Agb | Revision::CgbC => 0,
            Revision::CgbE | Revision::Dmg => u8::from(!self.double_speed),
        }
    }

    /// 2 MHz cycles past a pulse tick's own that an NRx4 write still steps
    /// its position back: one, the AGB none, at either speed (same-suite
    /// `channel_1_freq_change_timing-*` in double speed: wider than the
    /// period reload's there; oracle only in single speed).
    fn step_back_open(&self) -> u8 {
        u8::from(self.revision != Revision::Agb)
    }

    /// One 2 MHz edge of the channel clocks.
    fn cycle(&mut self) {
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

    /// The master-clock dots the APU has run (wrapping), for the speed
    /// switch's tests.
    #[cfg(test)]
    pub(crate) fn dots(&self) -> u32 {
        self.units.clock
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
    /// that cycle's [`Self::tick`]. On CPU CGB C a pulse channel's rising
    /// output reads 0 for 4 dots of real time from its edge, a retrigger
    /// inside them included (`Pulse::pcm_hiding_rise`; oracle only through a
    /// retrigger).
    pub fn pcm12(&self) -> u8 {
        let u = &self.units;
        if u.revision != Revision::CgbC {
            return u.ch1.digital() | u.ch2.digital() << 4;
        }
        let (mut lo, mut hi) = (u.ch1.pcm_hiding_rise(), u.ch2.pcm_hiding_rise());
        if u.double_speed {
            // A read in the machine cycle of an envelope step keeps only
            // some bits of the new volume, chosen by the volume before it
            // (none when that was 0): channel 1 the bits set in it and bit
            // 0, channel 2 bit 0, and bit 1 when the old volume was 8 or
            // more (oracle only: decreasing and increasing period-1
            // envelopes through every volume on `cgb` in double speed;
            // single speed and CPU CGB E read the new volume; a
            // `channel_1_volume`-style kernel reading PCM12 at each step in
            // double speed on a CPU CGB C would settle it). Channel 2's read
            // takes channel 4's step and old volume in place of its own when
            // channel 4 steps in that cycle (oracle only: a steady channel 2
            // reads `E & (old >> 2 | 1)` at each step of a channel 4 envelope,
            // channel 1 reads its volume; with both stepping, channel 4's
            // old volume decides, and a channel 4 step from 0 keeps bit 0;
            // fuzz seeds 92, 99 and 233 in double speed).
            lo = u.ch1.env.pcm_step_mask(lo, |old| old | u8::from(old != 0));
            hi = if u.ch4.on && u.ch4.env.stepped() {
                u.ch4.env.pcm_step_mask(hi, |old| old >> 2 | 1)
            } else {
                u.ch2
                    .env
                    .pcm_step_mask(hi, |old| old >> 2 | u8::from(old != 0))
            };
        }
        lo | hi << 4
    }

    /// CGB PCM34 (FF77): channel 3 low nibble, channel 4 high nibble.
    /// Called like [`Self::pcm12`].
    pub fn pcm34(&self) -> u8 {
        let ch4 = &self.units.ch4;
        let noise = if self.units.revision == Revision::CgbC {
            ch4.pcm_hiding_rise(self.units.double_speed)
        } else {
            ch4.digital()
        };
        self.ch3.digital() | noise << 4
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

#[path = "clock.rs"]
mod clock;

#[path = "state.rs"]
mod state;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
