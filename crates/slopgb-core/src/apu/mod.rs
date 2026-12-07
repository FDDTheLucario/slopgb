// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU: 2 pulse channels, wave, noise (FF10-FF3F), being re-derived
//! (docs/rederivation/apu.md). The wave channel, the length counter and the
//! output stage (mixer, resampler, taps) remain; channels 1, 2 and 4, the
//! frame sequencer and the clocking of the channels are reduced to the entry
//! points the rest of the emulator calls, each saying when it is called and
//! what the caller does with the answer.
//!
//! References: Pan Docs ("Audio Registers", "Audio Details") and the gbdev
//! wiki "Game Boy Sound Operation" page (Blargg's dmg_sound research).

#[allow(
    dead_code,
    reason = "rederive: apu, called once the entry points are implemented"
)]
mod length;
#[allow(
    dead_code,
    reason = "rederive: apu, called once the entry points are implemented"
)]
mod output;
#[allow(
    dead_code,
    reason = "rederive: apu, called once the entry points are implemented"
)]
mod wave;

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

/// Channels 1, 2 and 4, the NR52 power flag, the frame sequencer and the
/// clocking of the channels, and everything else the APU keeps for them.
/// Defined by the rederivation.
#[derive(Clone, Default)]
pub(super) struct ChannelUnits {}

#[derive(Clone)]
#[expect(
    dead_code,
    reason = "rederive: apu, read once the entry points are implemented"
)]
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
    /// The model is available to the rederivation (`docs/rederivation/apu.md`).
    pub fn new(model: Model) -> Self {
        let cgb = model.is_cgb();
        let mut apu = Self {
            cgb,
            units: ChannelUnits::default(),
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

    /// A write to DIV (FF04) in single or double speed (`double_speed`).
    /// Called from the I/O write dispatch inside the write's own M-cycle,
    /// before the timer applies the reset; the APU's own copy of the
    /// counter restarts, and the APU sees the reset in this cycle rather
    /// than at the next [`Self::tick`]. Also called by
    /// the speed-switch STOP's DIV reset (`stop_div_reset`,
    /// `stop_div_reset_step`) when the reset is applied in the direction
    /// that keeps the speed, and with `false` when the machine has just
    /// left double speed through the interrupt-pending path.
    pub fn div_write(&mut self, _double_speed: bool) {
        todo!("rederive: apu")
    }

    /// The DIV reset of a speed-switching STOP, called from
    /// `stop_div_reset` when the switch leaves double speed and from
    /// `stop_div_reset_step` when the interrupt-pending switch enters it.
    /// The APU's counter restarts; what the frame sequencer does with
    /// the reset is the rederivation's to decide (gambatte `speedchange*_ch2_nr52`
    /// rows).
    pub fn div_write_switching(&mut self) {
        todo!("rederive: apu")
    }

    /// Advance one machine M-cycle (4 dots in single speed, 2 in double).
    /// Called by `tick_machine` after the timer step with the timer's
    /// internal DIV counter and the current speed, and by the post-boot
    /// install (`Interconnect::apply_post_boot_state`) to run the APU
    /// through synthetic DIV time. The APU emits one raw and one resampler
    /// input per dot through `output_cycle`.
    pub fn tick(&mut self, _div: u16, _double_speed: bool) {
        todo!("rederive: apu")
    }

    /// The APU side of a switching STOP that leaves double speed. Called
    /// by `stop_impl` right after it switches the PPU to single speed,
    /// before the STOP's skipped-byte read cycle. The APU keeps real time
    /// through the switch; the caller expects its clock to move relative to
    /// the CPU's cycle count as the gambatte
    /// `*ch1_duty0_pos6_to_pos7_timing*` rows require.
    pub fn leave_double_speed(&mut self) {
        todo!("rederive: apu")
    }

    /// The pause of a switching STOP that enters double speed is two dots
    /// longer for the APU than its machine cycles. Called by `stop_impl`
    /// with `true` when the machine enters double speed and with `false`
    /// when the pause ends; a pause that exits before ticking leaves
    /// nothing behind for the next instruction, so no save state can
    /// observe the flag set.
    pub fn set_double_speed_lag(&mut self, _lag: bool) {
        todo!("rederive: apu")
    }

    /// Read FF10-FF3F (unused bits read 1, wave RAM access rules apply).
    /// Called by the I/O read dispatch in the CPU's read M-cycle, after
    /// that cycle's [`Self::tick`]; the byte is the CPU's read value.
    pub fn read(&self, _addr: u16) -> u8 {
        todo!("rederive: apu")
    }

    /// Write FF10-FF3F. Called by the I/O write dispatch in the CPU's
    /// write M-cycle, after that cycle's [`Self::tick`]. NR52 and wave RAM
    /// accept writes while the APU is powered off; the other registers
    /// ignore them (the length counters stay writable on DMG).
    pub fn write(&mut self, _addr: u16, _value: u8) {
        todo!("rederive: apu")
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
    /// ([`crate::PostBootState::apu_div_step`], 0-7). Called once by the
    /// post-boot install after its APU warm-up ticks.
    pub(crate) fn set_post_boot_div_step(&mut self, _step: u8) {
        todo!("rederive: apu")
    }

    /// The frame-sequencer step (0-7), for the post-boot install's tests.
    #[cfg(test)]
    pub(crate) fn div_step(&self) -> u8 {
        todo!("rederive: apu")
    }

    /// Advance channel 1's frequency unit by `cycles` 2 MHz cycles without
    /// running the rest of the APU: the post-boot install's beep tail
    /// ([`crate::PostBootState::beep_duty_advance`]), called once after the
    /// warm-up ticks. A channel that was never triggered steps nothing,
    /// which is what makes this inert on SGB: that boot writes the
    /// frequency but never triggers.
    pub(crate) fn advance_beep_duty(&mut self, _cycles: u16) {
        todo!("rederive: apu")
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
    /// A channel with its DAC off reads 0. Called by the CGB I/O read
    /// dispatch in the CPU's read M-cycle, after that cycle's
    /// [`Self::tick`].
    pub fn pcm12(&self) -> u8 {
        todo!("rederive: apu")
    }

    /// CGB PCM34 (FF77): channel 3 low nibble, channel 4 high nibble.
    /// Called like [`Self::pcm12`].
    pub fn pcm34(&self) -> u8 {
        todo!("rederive: apu")
    }

    /// Whether channel `ch` (0-3, channels 1-4) has its DAC on, and its
    /// digital output (0-15) at this dot. Called by the output stage once
    /// per channel per dot ([`Self::mix`]) and by the per-channel recording
    /// tap ([`Self::channel_analog`]); the stage maps the pair to an analog
    /// level and routes it by NR51.
    #[allow(
        dead_code,
        reason = "rederive: apu, called once the entry points are implemented"
    )]
    pub(super) fn channel_output(&self, _ch: usize) -> (bool, u8) {
        todo!("rederive: apu")
    }
}

#[path = "state.rs"]
mod state;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
