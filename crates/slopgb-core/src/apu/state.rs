// SPDX-License-Identifier: MIT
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
const CHANNELS_V: u16 = 43;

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
        w.bool(u.seq.input);
        w.u16(u.seq.div);
        w.u8(u.seq.events);
        w.u8(u.seq.phase as u8);
        w.u32(u.clock);
        w.u32(u.released);
        w.u32(u.grid2);
        w.u32(u.grid1);
        w.u8(u.adjust.to_le_bytes()[0]);
        w.bool(u.double_speed);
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
        #[cfg(test)]
        let start = r.remaining();
        if r.version() < CHANNELS_V {
            self.read_old_channels(r)?;
            #[cfg(test)]
            tests::CHANNEL_BLOCK.set((start, r.remaining()));
            return Ok(());
        }
        let u = &mut self.units;
        u.powered = r.bool()?;
        u.seq.seen_high = r.bool()?;
        u.seq.input = r.bool()?;
        u.seq.div = r.u16()?;
        u.seq.events = r.u8()? & 7;
        u.seq.phase = match r.u8()? {
            1 => PowerOnPhase::Released,
            2 => PowerOnPhase::SawHigh,
            3 => PowerOnPhase::Misread,
            _ => PowerOnPhase::Settled,
        };
        u.clock = r.u32()?;
        u.released = r.u32()?;
        u.grid2 = r.u32()?;
        u.grid1 = r.u32()?;
        u.adjust = i8::from_le_bytes([r.u8()?]);
        u.double_speed = r.bool()?;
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

/// The v1-v42 channel block (`docs/rederivation/apu.md` §Frozen save-state
/// layout and §Save states): power, the two pulse channels, the wave
/// channel, the noise channel and a trailer, 159 bytes to v17, 161 to v21,
/// 162 to v30 and 165 to v42, one more from v18 when the trailer's
/// sequencer edge tag is not 0. Each is first rewritten into the v31-v42
/// form, then converted: its counters are this tree's units seen from
/// another clocking, so most map one to one.
impl Apu {
    fn read_old_channels(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let v = r.version();
        let pulse = match v {
            ..=21 => 40,
            22..=30 => 42,
            _ => 43,
        };
        let mut head = vec![0u8; 1 + 2 * pulse];
        r.bytes_into(&mut head)?;
        self.ch3.read_state(r)?;
        let noise = if v <= 21 { 32 } else { 29 };
        let trailer = match v {
            ..=17 => 9,
            18..=30 => 11,
            _ => 12,
        };
        let mut tail = vec![0u8; noise + trailer];
        r.bytes_into(&mut tail)?;
        let (noise, trailer) = tail.split_at(noise);
        // From v18 a non-zero edge tag is followed by its offset.
        let tag = if v >= 18 {
            trailer[trailer.len() - 1]
        } else {
            0
        };
        if tag != 0 {
            r.u8()?;
        }
        let p1 = v31_pulse(&head[1..=pulse], v);
        let p2 = v31_pulse(&head[1 + pulse..], v);
        let noise = v31_noise(noise, v);
        let trailer = v31_trailer(trailer, v);
        self.read_v31_channels(head[0] != 0, &p1, &p2, &noise, &trailer);
        Ok(())
    }

    /// The v31-v42 block's fields: power, the pulse channels (43 bytes
    /// each), the noise channel (29) and the trailer (12).
    fn read_v31_channels(
        &mut self,
        powered: bool,
        p1: &[u8],
        p2: &[u8],
        noise: &[u8],
        rest: &[u8],
    ) {
        let u = &mut self.units;
        u.powered = powered;
        u.ch1 = old_pulse(p1, u.powered);
        u.ch2 = old_pulse(p2, u.powered);
        u.sweep = old_sweep(p1);
        // The write-back's arming is not in the old block: a channel loaded
        // by a trigger since the APU reset is taken as armed.
        u.sweep.live = u.ch1.triggered;
        u.ch4 = old_noise(noise);
        self.nr50 = rest[0];
        self.nr51 = rest[1];
        self.mute_mask = rest[2];
        // The event counter as the step it last took; the power-on window's
        // two states hold their own counts.
        (u.seq.phase, u.seq.events) = match rest[4] {
            1 => (PowerOnPhase::SawHigh, 0),
            2 => (PowerOnPhase::Misread, 1),
            _ => (PowerOnPhase::Settled, rest[3].wrapping_add(1) & 7),
        };
        u.double_speed = rest[8] != 0;
        // The DIV value the sequencer last sampled.
        let div = u16::from_le_bytes([rest[6], rest[7]]);
        u.seq.seen_high = Self::sequencer_bit(div, u.double_speed);
        u.seq.input = u.seq.seen_high;
        u.seq.div = div;
        // The clock stands at a machine-cycle end. The carried dot (byte 9)
        // is whether that end lies between two 2 MHz edges; the 1 MHz phase
        // (byte 5, a dot offset: 0 odd) and the 2 MHz count since power-on
        // (noise byte 24) are counted back from the last edge run.
        u.clock = 0;
        u.adjust = 0;
        u.grid2 = u32::from(rest[9] & 1);
        let last = u.last_edge();
        u.grid1 = last.wrapping_sub(if rest[5] == 0 { 2 } else { 0 });
        u.released = last.wrapping_sub(2 * u32::from(noise[24]));
        // A pending sequencer edge acts at once, before the next 2 MHz
        // edge's channel clocks.
        match rest[11] {
            1 if u.powered => {
                u.seq.seen_high = true;
                if let Edge::Fall(ev) = u.seq.sample(false) {
                    self.event(ev, last);
                }
            }
            2 if u.powered => {
                u.seq.seen_high = false;
                u.seq.input = true;
                if u.seq.sample(true) == Edge::Rise {
                    u.ch1.env.arm();
                    u.ch2.env.arm();
                    u.ch4.env.arm();
                }
            }
            _ => {}
        }
    }
}

/// An old pulse channel in the v31 form: v1-v21 lack the start delay (u16
/// at byte 25) and the restart hold (byte 27), v22-v30 the hold.
fn v31_pulse(b: &[u8], version: u16) -> Vec<u8> {
    match version {
        ..=21 => [&b[..25], &[0, 0, 0], &b[25..]].concat(),
        22..=30 => [&b[..27], &[0], &b[27..]].concat(),
        _ => b.to_vec(),
    }
}

/// An old noise channel in the v31 form: v1-v21 hold four flags at bytes
/// 22-25 where v22 on holds the one-shot realignment.
fn v31_noise(b: &[u8], version: u16) -> Vec<u8> {
    if version <= 21 {
        [&b[..22], &[0], &b[26..]].concat()
    } else {
        b.to_vec()
    }
}

/// An old trailer in the v31 form: v1-v17 lack the carried dot (a fresh
/// machine's, 0) and the edge tag (none), v18-v30 the PCM12 rise history
/// before the tag.
fn v31_trailer(b: &[u8], version: u16) -> Vec<u8> {
    match version {
        ..=17 => [b, &[0, 0, 0]].concat(),
        18..=30 => [&b[..10], &[0], &b[10..]].concat(),
        _ => b.to_vec(),
    }
}

fn old_u16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

/// An old envelope: NRx2 as its three fields, the volume and period
/// counters, the step flip-flop, a rail raised at an arming that found the
/// volume at its rail (this tree latches it there, `Envelope::arm`) and the
/// rail latch.
fn old_envelope(b: &[u8]) -> Envelope {
    Envelope {
        reg: b[0] << 4 | b[1] << 3 | b[2],
        volume: b[3] & 15,
        timer: b[4] & 7,
        armed: b[5] != 0,
        railed: b[6] != 0 || b[7] != 0,
        hold: 0,
        since_step: u8::MAX,
        step_from: 0,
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
    if p.high && !p.duty_bit(p.position.wrapping_sub(1)) {
        p.since_rise = p.since_tick;
    }
    p
}

/// The old sweep keeps NR10 and the shadow period as the shift register's
/// copy; its timer and calculation bytes are not converted: the timer
/// restarts from the pace and a calculation in flight is dropped (a state
/// saved inside one may overflow at another instant).
fn old_sweep(b: &[u8]) -> Sweep {
    let mut s = Sweep {
        reg: b[28] << 4 | b[29] << 3 | b[30],
        copy: old_u16(b, 34) & 0x7FF,
        ..Sweep::default()
    };
    s.timer = s.pace();
    s.shifts = s.step();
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
        w.u8(self.since_step);
        w.u8(self.step_from);
    }

    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.reg = r.u8()?;
        self.volume = r.u8()? & 15;
        self.timer = r.u8()? & 7;
        self.railed = r.bool()?;
        self.armed = r.bool()?;
        self.hold = r.u8()?;
        self.since_step = r.u8()?;
        self.step_from = r.u8()? & 15;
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
        w.u16(self.loaded);
        w.u8(self.since_rise);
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
        if r.version() < 44 {
            // v43 kept a rise as "the last tick raised the latch", aged by
            // `since_tick`, which a trigger ends: exact but for a trigger
            // inside the lag, which v43 cannot hold.
            let rose = r.bool()?;
            self.since_rise = if rose { self.since_tick } else { u8::MAX };
        }
        self.loaded = r.u16()? & 0x7FF;
        if r.version() >= 44 {
            self.since_rise = r.u8()?;
        }
        Ok(())
    }
}

impl Sweep {
    fn write_state(&self, w: &mut Writer) {
        w.u8(self.reg);
        w.u8(self.timer);
        w.u16(self.copy);
        w.u8(self.shifts);
        w.u16(self.a);
        w.u16(self.b);
        w.bool(self.subtracted);
        w.bool(self.calc_at.is_some());
        w.u32(self.calc_at.unwrap_or(0));
        w.bool(self.from_restart);
        w.bool(self.stalled);
        w.bool(self.hold_until.is_some());
        w.u32(self.hold_until.unwrap_or(0));
        w.bool(self.live);
        // The v43 block's latched-overflow byte: the write-back no longer
        // reads one.
        w.bool(false);
    }

    fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.reg = r.u8()?;
        self.timer = r.u8()? & 7;
        self.copy = r.u16()? & 0x7FF;
        self.shifts = r.u8()? & 7;
        self.a = r.u16()? & 0x7FF;
        self.b = r.u16()? & 0x7FF;
        self.subtracted = r.bool()?;
        let calc = r.bool()?;
        let calc_at = r.u32()?;
        self.calc_at = calc.then_some(calc_at);
        self.from_restart = r.bool()?;
        self.stalled = r.bool()?;
        let held = r.bool()?;
        let hold_until = r.u32()?;
        self.hold_until = held.then_some(hold_until);
        self.live = r.bool()?;
        // The latched-overflow byte, always 0 (`write_state`).
        r.bool()?;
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
        w.u8(self.since_rise);
        // The v43 block's byte for a shift pending at the next 2 MHz edge:
        // none is ever pending now.
        w.bool(false);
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
        self.since_rise = r.u8()?;
        // The pending-shift byte, always 0 (`write_state`).
        r.bool()?;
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

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;

/// v1 and v2 ended the APU with its two output queues: each a `u32` count,
/// then that many stereo `f32` pairs.
pub(super) fn skip_output_queues(r: &mut Reader<'_>) -> Result<(), StateError> {
    for _ in 0..2 {
        let pairs = r.u32()? as usize;
        r.skip(pairs.saturating_mul(8))?;
    }
    Ok(())
}
