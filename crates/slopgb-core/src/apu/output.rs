// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU output stage: the per-dot mix, the box-average resampler with its
//! high-pass, and the drained sample/raw/per-channel taps.

use super::*;

/// Blargg-style single-pole high-pass ("the output capacitor").
pub(super) fn high_pass(cap: &mut f32, input: f32, charge: f32) -> f32 {
    let out = input - *cap;
    *cap = input - out * charge;
    out
}

impl Apu {
    /// Output sample rate for [`Self::drain_samples`]. Default
    /// [`DEFAULT_SAMPLE_RATE`].
    pub fn set_sample_rate(&mut self, hz: u32) {
        let hz = hz.max(1);
        self.cycles_per_sample = f64::from(crate::CLOCK_HZ) / f64::from(hz);
        self.max_samples = hz as usize;
        // Blargg measured the DMG output capacitor as a charge factor of
        // ~0.999958 per T-cycle; scale it to one factor per output sample.
        self.hp_charge = 0.999_958_f64.powf(self.cycles_per_sample) as f32;
        self.sample_frac = 0.0;
        self.sum_l = 0.0;
        self.sum_r = 0.0;
        self.sum_count = 0;
        // Restart the output stage cleanly: samples already queued at the
        // old rate and the capacitor charge (scaled per-sample, so wrong
        // for the new rate) must not leak into the new stream.
        self.hp_cap_l = 0.0;
        self.hp_cap_r = 0.0;
        self.samples.clear();
    }

    /// Move all accumulated stereo samples into `out`.
    pub fn drain_samples(&mut self, out: &mut Vec<(f32, f32)>) {
        out.append(&mut self.samples);
    }

    /// Move the raw audio tap into `out`: one stereo sample per dot,
    /// captured in [`Self::output_cycle`] straight off the channel mixer
    /// *before* the box-average resampler and the high-pass "output
    /// capacitor". This is the stream gambatte's testrunner inspects for
    /// its `_outaudio` sample-equality verdicts — equality there must not
    /// be broken by a decaying high-pass tail (false "sound") or created
    /// by the filter flattening distinct inputs (false "silence"). Capped
    /// at [`RAW_SAMPLE_CAP`]; drain right before the frame under test.
    pub fn drain_raw_samples(&mut self, out: &mut Vec<(f32, f32)>) {
        out.append(&mut self.raw_samples);
    }

    /// Arm/disarm the per-channel recording tap (Joypad → "Audio channels").
    /// Off (the default) leaves [`Self::output_cycle`] byte-identical to golden;
    /// disarming also drops any buffered per-channel samples.
    pub fn set_record_channels(&mut self, on: bool) {
        self.record_channels = on;
        if !on {
            for b in &mut self.channel_samples {
                b.clear();
            }
        }
        self.ch_sum = [0.0; 4];
        self.ch_count = 0;
    }

    /// Move each channel's accumulated mono samples into `out[i]`. Same rate
    /// and length as the mixed [`Self::drain_samples`] stream (shared window).
    pub fn drain_audio_channels(&mut self, out: &mut [Vec<f32>; 4]) {
        for (o, b) in out.iter_mut().zip(self.channel_samples.iter_mut()) {
            o.append(b);
        }
    }

    /// Accumulate one T-cycle of output; emit an averaged sample whenever
    /// `CLOCK_HZ / sample_rate` cycles have been gathered.
    pub(super) fn output_cycle(&mut self) {
        let (l, r) = self.mix();
        if self.raw_samples.len() < RAW_SAMPLE_CAP {
            self.raw_samples.push((l, r));
        }
        // Per-channel recording tap: accumulate each channel's isolated analog
        // into the same resampling window the mix uses. Gated off by default,
        // so the golden path skips this entirely (byte-identical).
        if self.record_channels {
            for ch in 0..4 {
                self.ch_sum[ch] += self.channel_analog(ch);
            }
            self.ch_count += 1;
        }
        if let Some(sample) = self.accumulate_output(l, r) {
            // Drop new samples once one second of audio has piled up: a
            // consumer that far behind has lost real-time anyway, and
            // headless runs (e.g. the mooneye harness) never drain at all.
            if self.samples.len() < self.max_samples {
                self.samples.push(sample);
            }
            // The mix window just closed; emit each channel's mean over the
            // same dot count, then reset. `ch_count` matches the mix's
            // `sum_count` since both advance once per `output_cycle` dot.
            if self.record_channels && self.ch_count > 0 {
                let n = self.ch_count as f32;
                for ch in 0..4 {
                    if self.channel_samples[ch].len() < self.max_samples {
                        self.channel_samples[ch].push(self.ch_sum[ch] / n);
                    }
                    self.ch_sum[ch] = 0.0;
                }
                self.ch_count = 0;
            }
        }
    }

    /// The audible output stage: box-average resampler + high-pass "output
    /// capacitor". Split out of [`Self::output_cycle`] so a test can push a
    /// known per-dot `(l, r)` sequence and read back the exact averaged,
    /// filtered sample. Accumulates one dot and, on the T-cycle a resampling
    /// window closes (`cycles_per_sample` dots gathered), divides the sum by
    /// the dot count (arithmetic mean) and runs it through the capacitor,
    /// returning the emitted stereo sample; otherwise `None`.
    pub(super) fn accumulate_output(&mut self, l: f32, r: f32) -> Option<(f32, f32)> {
        self.sum_l += l;
        self.sum_r += r;
        self.sum_count += 1;
        self.sample_frac += 1.0;
        if self.sample_frac < self.cycles_per_sample {
            return None;
        }
        self.sample_frac -= self.cycles_per_sample;
        let n = self.sum_count as f32;
        let l = self.sum_l / n;
        let r = self.sum_r / n;
        self.sum_l = 0.0;
        self.sum_r = 0.0;
        self.sum_count = 0;
        let l = high_pass(&mut self.hp_cap_l, l, self.hp_charge);
        let r = high_pass(&mut self.hp_cap_r, r, self.hp_charge);
        Some((l, r))
    }

    /// Sum one channel into the stereo accumulators per NR51 routing.
    /// `ch` is the channel index 0-3 selecting the NR51 bits.
    pub(super) fn mix_channel(
        &self,
        dac: bool,
        digital: u8,
        ch: u8,
        left: &mut f32,
        right: &mut f32,
    ) {
        if !dac || self.mute_mask & (1 << ch) != 0 {
            // DAC off, or muted by the frontend ([`Self::mute_mask`]): the
            // channel contributes nothing at all.
            return;
        }
        // DAC: digital 0-15 to analog with a *negative* slope — Pan
        // Docs "Audio Details" (DACs): digital 0 maps to analog +1,
        // digital 15 to analog -1. (A disabled channel with a live DAC
        // outputs digital 0, i.e. a DC offset — that is hardware.)
        let analog = 1.0 - f32::from(digital) / 7.5;
        if self.nr51 & (0x10 << ch) != 0 {
            *left += analog;
        }
        if self.nr51 & (0x01 << ch) != 0 {
            *right += analog;
        }
    }

    /// Isolated mono analog output of channel `ch` (0-3) for the recording
    /// tap: the DAC contribution alone, with no NR51 routing or NR50 master
    /// volume, so each recorded track is that one channel by itself. A DAC-off
    /// or frontend-muted channel reads 0, matching [`Self::mix_channel`].
    pub(super) fn channel_analog(&self, ch: usize) -> f32 {
        let (dac, digital) = match ch {
            0 => (self.ch1.dac, self.ch1.digital()),
            1 => (self.ch2.dac, self.ch2.digital()),
            2 => (self.ch3.dac, self.ch3.digital()),
            _ => (self.ch4.dac, self.ch4.digital()),
        };
        if !dac || self.mute_mask & (1 << ch) != 0 {
            return 0.0;
        }
        1.0 - f32::from(digital) / 7.5
    }

    /// Instantaneous analog output of both terminals, each in [-1, 1].
    /// Runs every T-cycle, hence the straight per-channel calls instead of
    /// building per-call channel arrays.
    pub(super) fn mix(&self) -> (f32, f32) {
        let mut left = 0.0f32;
        let mut right = 0.0f32;
        self.mix_channel(self.ch1.dac, self.ch1.digital(), 0, &mut left, &mut right);
        self.mix_channel(self.ch2.dac, self.ch2.digital(), 1, &mut left, &mut right);
        self.mix_channel(self.ch3.dac, self.ch3.digital(), 2, &mut left, &mut right);
        self.mix_channel(self.ch4.dac, self.ch4.digital(), 3, &mut left, &mut right);
        // NR50 master volume scales by (vol+1)/8 — it never mutes. The
        // extra /4 normalises the 4-channel sum into [-1, 1].
        let lvol = f32::from((self.nr50 >> 4) & 7) + 1.0;
        let rvol = f32::from(self.nr50 & 7) + 1.0;
        (left * lvol / 32.0, right * rvol / 32.0)
    }
}
