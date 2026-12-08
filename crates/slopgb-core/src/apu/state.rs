// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU save state (see `crate::state`). The output-stage config
//! (cycles_per_sample / max_samples) is NOT serialized: it is re-derived from
//! the live sample rate, so a state loads at the host's current rate.

use super::envelope::Envelope;
use super::length::LengthCounter;
use super::sequencer::PowerOnPhase;
use super::*;
use crate::state::{Reader, StateError, Writer};

/// The first stream version with this layout of the channel block.
const CHANNELS_V: u16 = 37;

impl Apu {
    /// The channel and sequencer portion of the stream. Written right after
    /// the machine's `cgb` flag and before the output stage's `sample_frac`
    /// (the resampler sums and the high-pass capacitor follow). Carries the
    /// outside fields `ch3` (`Wave::write_state`), `nr50`, `nr51` and
    /// `mute_mask`.
    fn write_channel_state(&self, w: &mut Writer) {
        let u = &self.units;
        w.bool(u.powered);
        w.bool(u.seq.seen_high);
        w.u8(u.seq.events);
        w.u8(u.seq.phase as u8);
        w.u8(u.pending.to_le_bytes()[0]);
        w.bool(u.double_speed);
        w.u8(u.phase);
        w.bool(u.lag);
        w.bool(u.odd);
        u.ch1.write_state(w);
        u.sweep.write_state(w);
        u.ch2.write_state(w);
        u.ch4.write_state(w);
        self.ch3.write_state(w);
        w.u8(self.nr50);
        w.u8(self.nr51);
        w.u8(self.mute_mask);
    }

    /// Reads what [`Self::write_channel_state`] wrote, for every stream
    /// version the loader accepts; fields a version lacks keep a fresh
    /// machine's values.
    fn read_channel_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        match r.version() {
            31..CHANNELS_V => return self.read_v31_channels(r),
            // The earlier layouts are dropped (the fresh machine's channels
            // stay): no stream of theirs is left to check a conversion on.
            22..=30 => return r.skip(162),
            18..=21 => return r.skip(161),
            ..=17 => return r.skip(159),
            _ => {}
        }
        let u = &mut self.units;
        u.powered = r.bool()?;
        u.seq.seen_high = r.bool()?;
        u.seq.events = r.u8()? & 7;
        u.seq.phase = match r.u8()? {
            1 => PowerOnPhase::Released,
            2 => PowerOnPhase::SawHigh,
            3 => PowerOnPhase::Misread,
            _ => PowerOnPhase::Settled,
        };
        u.pending = i8::from_le_bytes([r.u8()?]);
        u.double_speed = r.bool()?;
        u.phase = r.u8()?;
        u.lag = r.bool()?;
        u.odd = r.bool()?;
        u.ch1.read_state(r)?;
        u.sweep.read_state(r)?;
        u.ch2.read_state(r)?;
        u.ch4.read_state(r)?;
        self.ch3.read_state(r)?;
        self.nr50 = r.u8()?;
        self.nr51 = r.u8()?;
        self.mute_mask = r.u8()?;
        Ok(())
    }

    pub(crate) fn write_state(&self, w: &mut Writer) {
        w.bool(self.cgb);
        self.write_channel_state(w);
        w.u64(self.sample_frac.to_bits());
        w.u32(self.sum_l.to_bits());
        w.u32(self.sum_r.to_bits());
        w.u32(self.sum_count);
        w.u32(self.hp_charge.to_bits());
        w.u32(self.hp_cap_l.to_bits());
        w.u32(self.hp_cap_r.to_bits());
        // `samples`/`raw_samples` are the drained-per-frame OUTPUT queues, not
        // emulation state — a save must not carry them (raw_samples alone caps
        // at ~2 frames ≈ 1 MB of transient audio). Reset empty on load; the
        // stream resumes fresh, an imperceptible gap. (cf. `cycles_per_sample`,
        // also re-derived not serialized.)
    }

    pub(crate) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.cgb = r.bool()?;
        self.read_channel_state(r)?;
        self.sample_frac = f64::from_bits(r.u64()?);
        self.sum_l = f32::from_bits(r.u32()?);
        self.sum_r = f32::from_bits(r.u32()?);
        self.sum_count = r.u32()?;
        self.hp_charge = f32::from_bits(r.u32()?);
        self.hp_cap_l = f32::from_bits(r.u32()?);
        self.hp_cap_r = f32::from_bits(r.u32()?);
        if r.version() <= 2 {
            skip_output_queues(r)?;
        }
        // Output queues are not serialized (see `write_state`) — start fresh.
        self.samples.clear();
        self.raw_samples.clear();
        Ok(())
    }
}

/// The v31-v36 channel block (165 bytes, `docs/rederivation/apu.md`
/// §Save states): its counters are this tree's units seen from another
/// clocking, so most map one to one; the rest are converted where the old
/// fields say exactly what the new ones hold.
impl Apu {
    fn read_v31_channels(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let mut head = [0u8; 87];
        r.bytes_into(&mut head)?;
        self.ch3.read_state(r)?;
        let mut tail = [0u8; 41];
        r.bytes_into(&mut tail)?;
        let (noise, rest) = tail.split_at(28);
        let u = &mut self.units;
        u.powered = head[0] != 0;
        u.ch1 = old_pulse(&head[1..44], u.powered);
        u.ch2 = old_pulse(&head[44..87], u.powered);
        u.sweep = old_sweep(&head[1..44]);
        u.ch4 = old_noise(noise);
        self.nr50 = rest[1];
        self.nr51 = rest[2];
        self.mute_mask = rest[3];
        // The event counter as the step it last took; the power-on window's
        // two states hold their own counts.
        (u.seq.phase, u.seq.events) = match rest[5] {
            1 => (PowerOnPhase::SawHigh, 0),
            2 => (PowerOnPhase::Misread, 1),
            _ => (PowerOnPhase::Settled, rest[4].wrapping_add(1) & 7),
        };
        u.double_speed = rest[9] != 0;
        // The DIV value the sequencer last sampled.
        let div = u16::from_le_bytes([rest[7], rest[8]]);
        u.seq.seen_high = Self::sequencer_bit(div, u.double_speed);
        // The 1 MHz phase as a dot offset (2: even) and the 2 MHz count. The
        // dot a speed switch leaves owed is not in the block (`rest[10]` is
        // set by the NR52 power-on write): dropped.
        u.odd = rest[6] == 0;
        u.pending = 0;
        u.lag = false;
        u.phase = noise[24];
        Ok(())
    }
}

fn old_u16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

/// An old envelope: NRx2 as its three fields, the volume and period
/// counters, the step flip-flop, a flag the step flip-flop's reload clears
/// (dropped) and the rail latch.
fn old_envelope(b: &[u8]) -> Envelope {
    Envelope {
        reg: b[0] << 4 | b[1] << 3 | b[2],
        volume: b[3] & 15,
        timer: b[4] & 7,
        armed: b[5] != 0,
        railed: b[7] != 0,
        hold: 0,
    }
}

fn old_length(b: &[u8]) -> LengthCounter {
    let mut l = LengthCounter::new(64);
    l.counter = old_u16(b, 2).min(64);
    l.enabled = b[4] != 0;
    l
}

/// An old pulse channel (43 bytes). Its period counter is one count behind
/// this tree's and runs the start delay inside it (byte 25: the delay left
/// plus one); bit 22 forces the output low until the first tick, byte 23
/// says the counter has ticked since the trigger, byte 27 is the restart's
/// hold on the envelope.
fn old_pulse(b: &[u8], powered: bool) -> Pulse {
    let mut p = Pulse::new();
    p.on = b[0] != 0;
    p.duty = b[2] & 3;
    p.period = old_u16(b, 3) & 0x7FF;
    p.length = old_length(&b[5..10]);
    p.env = old_envelope(&b[10..18]);
    p.env.hold = 2 * b[27].min(1);
    let count = old_u16(b, 18);
    // 0xFFFF: cleared by the APU reset and not loaded since.
    p.triggered = powered && count != 0xFFFF;
    p.wait = b[25].saturating_sub(1);
    p.countdown = if p.triggered {
        (count + 1).saturating_sub(u16::from(p.wait))
    } else {
        0
    };
    p.position = b[20] & 7;
    p.high = b[21] != 0 && b[22] == 0;
    p.loaded = p.period;
    let since = p.tick_cycles().wrapping_sub(p.countdown);
    p.since_tick = if b[23] != 0 && p.wait == 0 && since <= 1 {
        since as u8
    } else {
        u8::MAX
    };
    p.rose = p.high && p.since_tick <= 1 && !p.duty_bit(p.position.wrapping_sub(1));
    p
}

/// The old sweep keeps NR10 and the shadow period; its timer is not this
/// tree's, so the step count restarts from the pace.
fn old_sweep(b: &[u8]) -> Sweep {
    let mut s = Sweep {
        reg: b[28] << 4 | b[29] << 3 | b[30],
        shadow: old_u16(b, 34) & 0x7FF,
        ..Sweep::default()
    };
    s.timer = match s.pace() {
        0 => 8,
        p => p,
    };
    s.enabled = b[0] != 0 && (s.pace() != 0 || s.step() != 0);
    s
}

/// The old noise channel (28 bytes): NR43 as its three fields, then the
/// counter, divider, the trigger's realignment, the counted flag, the
/// DMG's start wait and the LFSR.
fn old_noise(b: &[u8]) -> Noise {
    let mut n = Noise::new();
    n.on = b[0] != 0;
    n.length = old_length(&b[2..7]);
    n.env = old_envelope(&b[7..15]);
    n.reg = b[15] << 4 | b[16] << 3 | b[17];
    n.counter = old_u16(b, 18) & 0x3FFF;
    n.divider = old_u16(b, 20);
    n.realign = b[22];
    n.counted = b[23] != 0;
    n.start_wait = b[25];
    n.lfsr = old_u16(b, 26) & 0x7FFF;
    n
}

impl Envelope {
    fn write_state(&self, w: &mut Writer) {
        w.u8(self.reg);
        w.u8(self.volume);
        w.u8(self.timer);
        w.bool(self.railed);
        w.bool(self.armed);
        w.u8(self.hold);
    }

    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.reg = r.u8()?;
        self.volume = r.u8()? & 15;
        self.timer = r.u8()? & 7;
        self.railed = r.bool()?;
        self.armed = r.bool()?;
        self.hold = r.u8()?;
        Ok(())
    }
}

impl Pulse {
    fn write_state(&self, w: &mut Writer) {
        w.u8(self.duty);
        self.length.write_state(w);
        self.env.write_state(w);
        w.u16(self.period);
        w.bool(self.on);
        w.u8(self.wait);
        w.u16(self.countdown);
        w.bool(self.triggered);
        w.u8(self.position);
        w.bool(self.high);
        w.u8(self.since_tick);
        w.bool(self.rose);
        w.u16(self.loaded);
    }

    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.duty = r.u8()? & 3;
        read_length(&mut self.length, r)?;
        self.env.read_state(r)?;
        self.period = r.u16()? & 0x7FF;
        self.on = r.bool()?;
        self.wait = r.u8()?;
        self.countdown = r.u16()?;
        self.triggered = r.bool()?;
        self.position = r.u8()? & 7;
        self.high = r.bool()?;
        self.since_tick = r.u8()?;
        self.rose = r.bool()?;
        self.loaded = r.u16()? & 0x7FF;
        Ok(())
    }
}

impl Sweep {
    fn write_state(&self, w: &mut Writer) {
        w.u8(self.reg);
        w.u16(self.shadow);
        w.u8(self.timer);
        w.bool(self.enabled);
        w.bool(self.negated);
    }

    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.reg = r.u8()?;
        self.shadow = r.u16()?;
        self.timer = r.u8()?;
        self.enabled = r.bool()?;
        self.negated = r.bool()?;
        Ok(())
    }
}

impl Noise {
    fn write_state(&self, w: &mut Writer) {
        self.length.write_state(w);
        self.env.write_state(w);
        w.u8(self.reg);
        w.bool(self.on);
        w.u16(self.lfsr);
        w.u16(self.counter);
        w.u16(self.divider);
        w.u8(self.realign);
        w.bool(self.counted);
        w.u8(self.start_wait);
    }

    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        read_length(&mut self.length, r)?;
        self.env.read_state(r)?;
        self.reg = r.u8()?;
        self.on = r.bool()?;
        self.lfsr = r.u16()? & 0x7FFF;
        self.counter = r.u16()? & 0x3FFF;
        self.divider = r.u16()?;
        self.realign = r.u8()?;
        self.counted = r.bool()?;
        self.start_wait = r.u8()?;
        Ok(())
    }
}

/// A length counter, its maximum kept from the fresh machine (64 for the
/// pulse and noise channels).
fn read_length(l: &mut LengthCounter, r: &mut Reader<'_>) -> Result<(), StateError> {
    let max = l.max;
    l.read_state(r)?;
    l.max = max;
    l.counter = l.counter.min(max);
    Ok(())
}

/// v1 and v2 ended the APU with its two output queues: each a `u32` count,
/// then that many stereo `f32` pairs.
pub(super) fn skip_output_queues(r: &mut Reader<'_>) -> Result<(), StateError> {
    for _ in 0..2 {
        let pairs = r.u32()? as usize;
        r.skip(pairs.saturating_mul(8))?;
    }
    Ok(())
}
