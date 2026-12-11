// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! One S-DSP voice: its BRR reader, its position on the decoded samples,
//! the four-point Gaussian interpolator, and its envelope
//! (`docs/rederivation/snes-audio.md`, Specification, steps 4 and 5).

use super::brr::decode_block;
use super::tables::{Counter, GAUSS};
use crate::StateError;
use crate::state::{Reader, Writer};

/// The envelope phase. It moves in every mode ([`Voice::envelope`]) and
/// decides the step only when ADSR1 bit 7 is set, and for release.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Phase {
    Attack,
    Decay,
    Sustain,
    #[default]
    Release,
}

impl Phase {
    pub(super) fn to_u8(self) -> u8 {
        self as u8
    }

    pub(super) fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Attack,
            1 => Self::Decay,
            2 => Self::Sustain,
            _ => Self::Release,
        }
    }
}

/// Samples of silence after a key-on before the first source sample
/// (anomie "BRR DECODING": five empty samples; the oracle's `o2-key-on`
/// probe puts the first source sample at k+6 for a KON written before k).
const KEY_ON_WAIT: u8 = 5;

/// One fixed-point source sample: the position's low 12 bits are the
/// fraction (fullsnes "BRR Pitch": pitch `$1000` plays one source sample per
/// output sample).
const ONE: u32 = 1 << 12;

/// The position never rests past this: at 17 samples the next block is
/// read and the position drops by 16.
const POS_LIMIT: u32 = 17 * ONE - 1;

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(super) struct Voice {
    /// Keyed on since power-on: only then does it read blocks. A voice not
    /// playing is in release at level 0 until its first key-on. (A block
    /// never stops a voice; an old save state may still hold one stopped by
    /// an End+Mute block, which stays so until its next key-on.)
    pub(super) playing: bool,
    /// Key-on silence left, in samples.
    pub(super) wait: u8,
    /// The 11-bit envelope level.
    pub(super) level: u16,
    pub(super) phase: Phase,
    /// Position on [`Self::decoded`], in 1/4096 samples: the interpolator's
    /// taps are `decoded[pos >> 12 ..][..4]`, oldest first, so the integer
    /// part counts the block's samples that have entered the taps (0-16
    /// between samples).
    pub(super) pos: u32,
    /// The last four samples of the previous block (zeros after a key-on),
    /// then the sixteen of the block being played.
    pub(super) decoded: [i16; 20],
    /// The end (bit 0) and loop (bit 1) flags of the block being played's
    /// header: they decide what is read after it.
    pub(super) end_loop: u8,
    /// Address the block being played was read from.
    pub(super) addr: u16,
    /// The loop address, read from the directory at key-on (oracle,
    /// `o10-end`: a directory rewrite after the key-on is not seen).
    pub(super) loop_addr: u16,
    /// This sample's post-envelope output, 16 bits (OUTX is its high byte;
    /// the next voice's pitch modulation reads it).
    pub(super) out: i16,
}

fn word(ram: &[u8; 0x1_0000], addr: u16) -> u16 {
    u16::from_le_bytes([
        ram[usize::from(addr)],
        ram[usize::from(addr.wrapping_add(1))],
    ])
}

impl Voice {
    /// A voice at power-on: never keyed on, released at level 0, its empty
    /// block played to the end (position 16, as the save-state layout has it).
    pub(super) fn power_on() -> Self {
        Self {
            pos: 16 * ONE,
            ..Self::default()
        }
    }

    /// Write the voice's 77-byte record of the save-state layout
    /// (`docs/rederivation/snes-audio.md`, "Frozen save-state layout").
    /// Decoded samples go out doubled (the 16-bit scale), the four taps and
    /// the filter history as 32-bit words. A stopped voice is always in
    /// release here, so its phase byte is 3.
    pub(super) fn write_state(&self, w: &mut Writer) {
        let x2 = |d: i16| (i32::from(d) * 2) as u32;
        let b = (self.pos >> 12) as usize;
        w.u16(self.addr);
        w.u16(self.loop_addr);
        for &d in &self.decoded[4..] {
            w.u16(x2(d) as u16);
        }
        w.u8(b as u8);
        w.u8(self.end_loop & 1);
        w.u8(self.end_loop >> 1 & 1);
        // The filter history: the block's last two samples, newest first.
        w.u32(x2(self.decoded[19]));
        w.u32(x2(self.decoded[18]));
        for &d in &self.decoded[b..b + 4] {
            w.u32(x2(d));
        }
        w.u16((self.pos & 0xFFF) as u16);
        w.u32(u32::from(self.level));
        w.u8(self.phase.to_u8());
        w.u8(self.wait);
        w.bool(!self.playing);
        w.u8((self.out >> 8) as u8);
        w.u32(i32::from(self.out) as u32);
    }

    /// Read what [`Self::write_state`] writes. The filter history and OUTX
    /// are skipped (the block's last two samples, and `out`'s high byte);
    /// of the taps only those before the block's first sample are kept,
    /// the previous block's tail that no other field holds. Out-of-range
    /// values are brought into range: a count past 16 reads as 16, a level
    /// past `$7FF` as `$7FF`, an unknown phase, or any phase of a stopped
    /// voice, as release.
    pub(super) fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let half32 = |v: u32| ((v as i32) >> 1) as i16;
        self.decoded = [0; 20];
        self.addr = r.u16()?;
        self.loop_addr = r.u16()?;
        for d in &mut self.decoded[4..] {
            *d = (r.u16()? as i16) >> 1;
        }
        let b = r.u8()?.min(16);
        let end = u8::from(r.bool()?);
        self.end_loop = end | u8::from(r.bool()?) << 1;
        r.skip(8)?;
        for k in 0..4 {
            let tap = half32(r.u32()?);
            if usize::from(b) + k < 4 {
                self.decoded[usize::from(b) + k] = tap;
            }
        }
        self.pos = u32::from(b) << 12 | u32::from(r.u16()? & 0xFFF);
        self.level = r.u32()?.min(0x7FF) as u16;
        let phase = Phase::from_u8(r.u8()?);
        self.wait = r.u8()?;
        self.playing = !r.bool()?;
        self.phase = if self.playing { phase } else { Phase::Release };
        r.skip(1)?;
        self.out = r.u32()? as i16;
        Ok(())
    }

    /// Key on from directory entry `entry` (DIR·`$100` + SRCN·4): the start
    /// and loop words are read now; level 0, attack, position 0, the decoded
    /// samples and filter history zeros, and the first block is read.
    pub(super) fn key_on(&mut self, ram: &[u8; 0x1_0000], entry: u16) {
        *self = Self {
            playing: true,
            wait: KEY_ON_WAIT,
            phase: Phase::Attack,
            addr: word(ram, entry),
            loop_addr: word(ram, entry.wrapping_add(2)),
            ..Self::default()
        };
        self.read_block(ram);
    }

    /// Read the 9-byte block at [`Self::addr`] (each byte address wrapping)
    /// and decode all sixteen samples at once, with the filter history the
    /// last two decoded samples (oracle, `o3-brr-timing`: the whole block is
    /// read in one sample).
    fn read_block(&mut self, ram: &[u8; 0x1_0000]) {
        let block: [u8; 9] =
            std::array::from_fn(|k| ram[usize::from(self.addr.wrapping_add(k as u16))]);
        self.end_loop = block[0] & 3;
        self.decoded.copy_within(16..20, 0);
        let prev = [self.decoded[18], self.decoded[19]];
        let new = decode_block(&block, prev);
        self.decoded[4..].copy_from_slice(&new);
    }

    /// Advance the position by `step` and, when the newest tap passes the
    /// block being played, read the block after it. Returns the end and loop
    /// bits of the block that just ended (0 if none did). A block with the
    /// end bit is followed by the loop address, loop bit or not (fullsnes
    /// "BRR Samples": codes 1 and 3 "jump to Loop-address"; anomie: "it
    /// always loops after reaching a block with 'e' set"); otherwise the
    /// next block. Only after the key-on wait, and never before the first
    /// key-on.
    pub(super) fn advance(&mut self, step: u32, ram: &[u8; 0x1_0000]) -> u8 {
        if !self.playing || self.wait > 0 {
            return 0;
        }
        self.pos += step;
        // Taps decoded[j..j + 4]: the newest is past the block at j = 17.
        if self.pos <= POS_LIMIT {
            return 0;
        }
        self.pos -= 16 * ONE;
        let ended = self.end_loop;
        self.addr = if ended & 1 != 0 {
            self.loop_addr
        } else {
            self.addr.wrapping_add(9)
        };
        self.read_block(ram);
        ended
    }

    /// The voice's input before the envelope: 0 while not playing or
    /// waiting, the noise value with NON, else the interpolated sample.
    pub(super) fn source(&self, noise: Option<u16>) -> i32 {
        match noise {
            _ if !self.playing || self.wait > 0 => 0,
            // The 15-bit noise value doubled to 16 bits, signed.
            Some(n) => i32::from((n << 1) as i16),
            None => self.interpolate(),
        }
    }

    /// Four-point Gaussian interpolation (fullsnes "4-Point Gaussian
    /// Interpolation"). With i the fraction's top 8 bits and the taps
    /// oldest … newest: the first three weighted terms (each `>> 10`) are
    /// summed and wrapped to 16 bits, the fourth added with a 16-bit clamp,
    /// and bit 0 cleared. anomie's form (`>> 11`, 15-bit) disagrees with the
    /// oracle on 14 of the 126 output-chain probes.
    pub(super) fn interpolate(&self) -> i32 {
        let j = (self.pos >> 12) as usize;
        let i = (self.pos >> 4 & 0xFF) as usize;
        let tap = |k: usize, w: usize| (i32::from(GAUSS[w]) * i32::from(self.decoded[j + k])) >> 10;
        let three = tap(0, 0xFF - i) + tap(1, 0x1FF - i) + tap(2, 0x100 + i);
        let t = i32::from(three as i16) + tap(3, i);
        t.clamp(-0x8000, 0x7FFF) & !1
    }

    /// One envelope step (fullsnes "ADSR/Gain Envelope"; anomie $x5-$x7).
    /// Release takes 8 every sample; GAIN direct sets the level every
    /// sample; every other mode moves only on a sample its rate fires, to its
    /// new value clamped to 0-`$7FF`. The phase then moves, in the GAIN
    /// modes too (fullsnes "Gain Notes"; anomie: "These updates happen even
    /// when ADSR mode is not selected"): decay → sustain when level >> 8 ≤
    /// SL, attack → decay when the unclamped value passed `$7FF` (oracle
    /// `o6-envelope` for both compares, where the documents differ). SL is
    /// ADSR2 bits 7-5 in ADSR mode and GAIN bits 7-5 otherwise (fullsnes
    /// "Gain Notes"; anomie VxADSR2 note).
    pub(super) fn envelope(&mut self, adsr1: u8, adsr2: u8, gain: u8, counter: Counter) {
        let level = i32::from(self.level);
        // The exponential decrease (decay, sustain, GAIN mode 1).
        let exp = level - (((level - 1) >> 8) + 1);
        let adsr = adsr1 & 0x80 != 0;
        let (rate, new) = match self.phase {
            Phase::Release => {
                self.level = self.level.saturating_sub(8);
                return;
            }
            Phase::Attack if adsr => {
                let rate = (adsr1 & 0xF) * 2 + 1;
                (rate, level + if rate == 31 { 1024 } else { 32 })
            }
            Phase::Decay if adsr => ((adsr1 >> 4 & 7) * 2 + 16, exp),
            Phase::Sustain if adsr => (adsr2 & 0x1F, exp),
            // Direct: every sample, which is rate 31's period of 1.
            _ if gain & 0x80 == 0 => (31, i32::from(gain & 0x7F) * 16),
            _ => {
                let new = match gain >> 5 & 3 {
                    0 => level - 32,
                    1 => exp,
                    2 => level + 32,
                    // Bent: the step decided on the level before it.
                    _ => level + if level < 0x600 { 32 } else { 8 },
                };
                (gain & 0x1F, new)
            }
        };
        if !counter.fires(rate) {
            return;
        }
        self.level = new.clamp(0, 0x7FF) as u16;
        let sustain_level = if adsr { adsr2 } else { gain } >> 5;
        if self.phase == Phase::Decay && self.level >> 8 <= u16::from(sustain_level) {
            self.phase = Phase::Sustain;
        }
        if self.phase == Phase::Attack && new > 0x7FF {
            self.phase = Phase::Decay;
        }
    }
}

#[cfg(test)]
#[path = "voice_tests.rs"]
mod tests;
