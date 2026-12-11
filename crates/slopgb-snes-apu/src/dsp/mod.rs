// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The SNES **S-DSP** — the 8-voice sample/echo synthesizer that turns the
//! SPC700's register writes + APU RAM into a 32 kHz stereo stream.
//!
//! The DSP produces one stereo sample every 32 SPC700 cycles (1.024 MHz ÷ 32 =
//! 32 kHz). Its 128-byte register file (`$00-$7F`) is written through the
//! SPC700's `$F2`/`$F3` port (wired by the SGB APU seam in `slopgb-core`);
//! the DSP shares the SPC700's 64 KB APU RAM for BRR sample data and the echo
//! buffer.
//!
//! Written from the specification in `docs/rederivation/snes-audio.md`
//! (fullsnes and anomie's S-DSP document, and the `dsp_trace` oracle where
//! those are silent or disagree, marked "oracle"). The documents describe a
//! 32-step frame; through [`SDsp::write`] / [`SDsp::sample`] only whole
//! samples are observable, so each sample runs the stages in one fixed order
//! (see [`SDsp::sample`]).

mod brr;
mod tables;
mod voice;

pub use brr::{decode_block, decode_sample};
pub use tables::{RATE_OFFSET, RATE_PERIOD};

use crate::StateError;
use crate::state::{Reader, Writer};
use tables::Counter;
use voice::{Phase, Voice};

/// Global registers (fullsnes "DSP Control/Volume/Echo Registers").
const MVOLL: usize = 0x0C;
const MVOLR: usize = 0x1C;
const EVOLL: usize = 0x2C;
const EVOLR: usize = 0x3C;
const KON: u8 = 0x4C;
const KOFF: usize = 0x5C;
const FLG: u8 = 0x6C;
const ENDX: u8 = 0x7C;
const EFB: usize = 0x0D;
const PMON: usize = 0x2D;
const NON: usize = 0x3D;
const EON: usize = 0x4D;
const DIR: usize = 0x5D;
const ESA: usize = 0x6D;
const EDL: usize = 0x7D;

/// FLG at power-on: soft reset, mute and echo-write disable set (fullsnes,
/// anomie; the oracle's `o9-power-on` probe shows every other register 0).
const FLG_POWER_ON: u8 = 0xE0;
/// The noise generator at power-on (fullsnes, anomie; `o9-power-on`).
const NOISE_POWER_ON: u16 = 0x4000;

/// The complete S-DSP: register file, 8 voices, echo unit, and the shared
/// rate counter and noise generator.
#[derive(Clone)]
pub struct SDsp {
    /// The register file as written.
    regs: [u8; 128],
    voices: [Voice; 8],
    counter: Counter,
    /// The 15-bit noise generator.
    noise: u16,
    /// Voices that passed an end block since ENDX was last written.
    endx: u8,
    /// KON bits written since the last sample (writes OR together).
    kon_written: u8,
    /// KON bits written before the last sample: keyed on at the next one
    /// (oracle, `o2-key-on`: one sample late, every sample).
    kon_due: u8,
    echo: Echo,
}

/// The echo unit's own state: where it is in the buffer and the eight words
/// per side the FIR filter reads.
#[derive(Clone, Default)]
struct Echo {
    /// Byte offset of this sample's entry from ESA·`$100`.
    offset: u16,
    /// Buffer length in bytes, latched from EDL when the offset is 0 (0
    /// until the first sample).
    length: u16,
    /// The last eight words read per side (left, right), oldest first.
    history: [[i16; 8]; 2],
}

impl Default for SDsp {
    fn default() -> Self {
        Self::new()
    }
}

fn clamp16(v: i32) -> i32 {
    v.clamp(-0x8000, 0x7FFF)
}

/// One step of the 15-bit noise generator: shift right, bit 14 ← bit 0 ⊕
/// bit 1 (fullsnes "Control Registers" NON; anomie $3D).
fn next_noise(n: u16) -> u16 {
    n >> 1 | ((n ^ n >> 1) & 1) << 14
}

/// `(x · vol) >> 7` with a signed register volume.
fn scale(x: i32, vol: u8) -> i32 {
    (x * i32::from(vol as i8)) >> 7
}

impl SDsp {
    /// Power-on state. Called once when the SPC700 plugin builds its chip, and
    /// by `Default`; the caller owns the returned DSP for the plugin's life.
    /// Registers 0 but FLG `$E0`; ENDX 0; every voice released at level 0 and
    /// never keyed on; the counter 0, the noise `$4000`, the echo offset,
    /// length and history 0 (the oracle's `o9-power-on`; on hardware the
    /// registers power up as garbage, fullsnes and anomie).
    pub fn new() -> Self {
        let mut regs = [0; 128];
        regs[usize::from(FLG)] = FLG_POWER_ON;
        Self {
            regs,
            voices: std::array::from_fn(|_| Voice::power_on()),
            counter: Counter::default(),
            noise: NOISE_POWER_ON,
            endx: 0,
            kon_written: 0,
            kon_due: 0,
            echo: Echo::default(),
        }
    }

    /// The raw 128-byte register file `$00-$7F` as last written. Called by
    /// `build_spc_file` for the `.spc` dump (not [`Self::read`]: the dump wants
    /// the stored bytes, not the live-computed ones). Read-only.
    pub fn regs(&self) -> &[u8; 128] {
        &self.regs
    }

    /// Read a DSP register. `addr` is the raw `$F2` value (bit 7 selects the
    /// read-only mirror, same data). Called by the SPC700 on a `$F3` read; the
    /// SPC700 returns the byte to the program. The live-computed registers
    /// return the voice state: ENVX the level >> 4, OUTX the high byte of
    /// the last output, ENDX the end flags; every other register reads back
    /// as written.
    pub fn read(&self, addr: u8) -> u8 {
        let a = addr & 0x7F;
        let v = &self.voices[usize::from(a >> 4)];
        match a {
            ENDX => self.endx,
            _ if a & 0xF == 8 => (v.level >> 4) as u8,
            _ if a & 0xF == 9 => (v.out >> 8) as u8,
            _ => self.regs[usize::from(a)],
        }
    }

    /// Write a DSP register. `addr` is the raw `$F2` value; writes with bit 7
    /// set (the read-only mirror) are ignored. Called by the SPC700 on a `$F3`
    /// write, and by tests; register writes with side effects take effect
    /// through this call: KON bits collect for the sample after next; FLG
    /// bit 7 releases every voice at level 0, once per write (oracle,
    /// `o11-flg7`: a voice keyed on afterwards plays while the bit stays
    /// set); any ENDX write clears all eight end flags and leaves 0 in the
    /// register file (where the save-state layout keeps 0; reads of ENDX
    /// return the flags). The soft reset acts before the next sample's key-ons
    /// and nothing before that sample touches the voices, so acting at the
    /// write gives the same samples as acting at the sample, and a save
    /// state taken between them needs no pending flag.
    pub fn write(&mut self, addr: u8, val: u8) {
        if addr & 0x80 != 0 {
            return;
        }
        self.regs[usize::from(addr)] = val;
        match addr {
            KON => self.kon_written |= val,
            FLG if val & 0x80 != 0 => {
                for v in &mut self.voices {
                    v.phase = Phase::Release;
                    v.level = 0;
                }
            }
            ENDX => {
                self.endx = 0;
                self.regs[usize::from(ENDX)] = 0;
            }
            _ => {}
        }
    }

    /// Produce one 32 kHz stereo sample `(left, right)`. Called by the
    /// `slopgb-spc700-plugin` every 32 SPC700 cycles; the caller queues the
    /// pair as audio. Reads BRR data and the sample directory from `ram`, and
    /// reads and writes the echo buffer there.
    ///
    /// The stages, in order: the shared counter steps; the noise generator
    /// steps on its rate; the KON bits written before the last sample key
    /// their voices on, voice 0 first; the voices run in index order; then
    /// the echo and the main output. (A soft reset written since the last
    /// sample has already acted, at the write.)
    pub fn sample(&mut self, ram: &mut [u8; 0x1_0000]) -> (i16, i16) {
        self.counter.step();
        if self.counter.fires(self.regs[usize::from(FLG)] & 0x1F) {
            self.noise = next_noise(self.noise);
        }
        let kon = std::mem::replace(&mut self.kon_due, std::mem::take(&mut self.kon_written));
        let dir = u16::from(self.regs[DIR]) << 8;
        for (x, v) in self.voices.iter_mut().enumerate() {
            if kon >> x & 1 != 0 {
                let srcn = u16::from(self.regs[x << 4 | 4]);
                v.key_on(ram, dir.wrapping_add(srcn * 4));
                self.endx &= !(1 << x);
            }
        }
        let (main, echo_in) = self.run_voices(ram);
        self.echo_and_output(main, echo_in, ram)
    }

    /// Step every voice; returns the main and echo-input sums (left, right).
    /// The main sum clamps to 16 bits after each voice (fullsnes Output
    /// Mixer: "with 16bit overflow handling (after each addition)"; anomie:
    /// "clamping to 16 bits after each addition"). The echo sum does not
    /// (oracle, `o8-mix`: fullsnes gives no overflow handling for it).
    fn run_voices(&mut self, ram: &[u8; 0x1_0000]) -> ([i32; 2], [i32; 2]) {
        let (mut main, mut echo) = ([0i32; 2], [0i32; 2]);
        let mut prev_out = 0i32;
        for (x, v) in self.voices.iter_mut().enumerate() {
            let r = &self.regs[x << 4..][..16];
            let on = |reg: usize| self.regs[reg] >> x & 1 != 0;
            // Pitch (fullsnes "BRR Pitch"), scaled by the previous voice's
            // output of this sample under PMON and capped at $3FFF (oracle,
            // `o7-pmon`; fullsnes: "cropped").
            let mut step = i32::from(u16::from_le_bytes([r[2], r[3]]) & 0x3FFF);
            if x > 0 && on(PMON) {
                step = (step + (((prev_out >> 5) * step) >> 10)).min(0x3FFF);
            }
            let ended = v.advance(step as u32, ram);
            if on(KOFF) {
                v.phase = Phase::Release;
            }
            let src = v.source(on(NON).then_some(self.noise));
            // No envelope step in the first four empty key-on samples (wait
            // 5 to 2); it begins at the fifth (anomie "BRR DECODING" #1-#5;
            // fullsnes and anomie KON: "5 'empty' samples before envelope
            // updates ... begin").
            if v.wait <= 1 {
                v.envelope(r[5], r[6], r[7], self.counter);
            }
            let out = (src * i32::from(v.level)) >> 11;
            v.out = out as i16;
            prev_out = out;
            for (side, vol) in [r[0], r[1]].into_iter().enumerate() {
                let s = scale(out, vol);
                main[side] = clamp16(main[side] + s);
                if on(EON) {
                    echo[side] += s;
                }
            }
            // The end flag lands after this sample's output (oracle,
            // `o10-end`); without the loop bit the voice is released at
            // level 0 and decodes on (fullsnes "Code 1 = End+Mute ...
            // Release, Env=000h"; anomie: "'l' clear again just sets the
            // envelope").
            if ended & 1 != 0 {
                self.endx |= 1 << x;
                if ended & 2 == 0 {
                    v.phase = Phase::Release;
                    v.level = 0;
                }
            }
            v.wait = v.wait.saturating_sub(1);
        }
        (main, echo)
    }

    /// The echo unit and the main output (fullsnes "Echo Registers"; anomie
    /// $6D-$7D, $xF). Reads this entry's two words (left at ESA·`$100` +
    /// offset, right 2 bytes on) into the FIR history, filters them (C0 on
    /// the oldest), mixes, writes the entry back unless FLG bit 5 (bit 0
    /// cleared; the echo input clamped once before the feedback is added:
    /// oracle, `o8-mix`), and steps the offset. FLG bit 6 mutes the output.
    fn echo_and_output(
        &mut self,
        main: [i32; 2],
        echo_in: [i32; 2],
        ram: &mut [u8; 0x1_0000],
    ) -> (i16, i16) {
        let base = (u16::from(self.regs[ESA]) << 8).wrapping_add(self.echo.offset);
        let addr = [base, base.wrapping_add(2)];
        let flg = self.regs[usize::from(FLG)];
        let mut out = [0i16; 2];
        for side in 0..2 {
            let a = addr[side];
            let h = &mut self.echo.history[side];
            h.rotate_left(1);
            h[7] = i16::from_le_bytes([ram[usize::from(a)], ram[usize::from(a.wrapping_add(1))]]);
            // Each word as 15 bits, each term >> 6; the oldest seven summed
            // with a 16-bit wrap, the newest added with saturation (fullsnes
            // FIR formula; anomie FFCx). The output keeps bit 0: anomie's
            // final `& ~1` is not in fullsnes (oracle).
            let term =
                |k: usize| (i32::from(h[k] >> 1) * i32::from(self.regs[k << 4 | 0xF] as i8)) >> 6;
            let seven = (0..7).map(term).sum::<i32>() as i16;
            let fir = clamp16(i32::from(seven) + term(7));
            let mvol = self.regs[[MVOLL, MVOLR][side]];
            let evol = self.regs[[EVOLL, EVOLR][side]];
            out[side] = clamp16(scale(main[side], mvol) + scale(fir, evol)) as i16;
            if flg & 0x20 == 0 {
                // The store drops bit 0 (fullsnes: "echo_input AND FFFEh";
                // anomie: 15 bits "left-aligned in 16 bits").
                let v = clamp16(clamp16(echo_in[side]) + scale(fir, self.regs[EFB])) as i16 & !1;
                let [lo, hi] = v.to_le_bytes();
                ram[usize::from(a)] = lo;
                ram[usize::from(a.wrapping_add(1))] = hi;
            }
        }
        // The length is taken from EDL when an entry at offset 0 is done:
        // EDL·$800 bytes, EDL 0 one 4-byte entry.
        if self.echo.offset == 0 {
            self.echo.length = (u16::from(self.regs[EDL] & 0xF) * 0x800).max(4);
        }
        self.echo.offset += 4;
        if self.echo.offset >= self.echo.length {
            self.echo.offset = 0;
        }
        // Bit 6 alone mutes (fullsnes FLG: "Mute affects only the external
        // amplifier"; anomie FLG: 'r' leaves echo "to echo and generate
        // samples", 'm' outputs no sound).
        if flg & 0x40 != 0 {
            return (0, 0);
        }
        (out[0], out[1])
    }

    /// Write the DSP's portion of the plugin's save-state stream: the
    /// 828-byte block every earlier slopgb version wrote, a file format with
    /// no version or length of its own (`docs/rederivation/snes-audio.md`,
    /// "Frozen save-state layout"). Called by `Spc700Cop::save_state` after
    /// the SPC700's own state and before the host-side cycle counter, the
    /// DSP divider and the sample counter (all held outside the DSP).
    /// Little-endian, 32-bit fields sign-extended: the register file, the
    /// counter, the noise, the KON bits written since and before the last
    /// sample, KON as last written, ENDX, the eight voice records, then the
    /// echo history (entry 0 to 7, left then right), offset and length.
    pub fn write_state(&self, w: &mut Writer) {
        w.bytes(&self.regs);
        w.u32(u32::from(self.counter.0));
        w.u32(u32::from(self.noise));
        w.u8(self.kon_written);
        w.u8(self.kon_due);
        w.u8(self.regs[usize::from(KON)]);
        w.u8(self.endx);
        for v in &self.voices {
            v.write_state(w);
        }
        for n in 0..8 {
            for side in &self.echo.history {
                w.u32(i32::from(side[n]) as u32);
            }
        }
        w.u32(u32::from(self.echo.offset));
        w.u32(u32::from(self.echo.length));
    }

    /// Read the block [`Self::write_state`] writes, from the same stream
    /// position (after the SPC700 state, before the host-side counters).
    /// Called by `Spc700Cop::load_state`; a truncated buffer is an `Err`.
    /// Out-of-range values from a corrupt stream are brought into range, so
    /// the DSP never panics on them.
    pub fn read_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        r.bytes_into(&mut self.regs)?;
        self.counter = Counter((r.u32()? % u32::from(Counter::PERIOD)) as u16);
        self.noise = (r.u32()? & 0x7FFF) as u16;
        self.kon_written = r.u8()?;
        self.kon_due = r.u8()?;
        r.skip(1)?; // KON as last written: register $4C
        self.endx = r.u8()?;
        for v in &mut self.voices {
            v.read_state(r)?;
        }
        for n in 0..8 {
            for side in &mut self.echo.history {
                side[n] = r.u32()? as i16;
            }
        }
        self.echo.offset = (r.u32()? & 0x7FFC) as u16;
        self.echo.length = r.u32()?.min(0x7800) as u16;
        Ok(())
    }
}

#[cfg(test)]
#[path = "dsp_tests.rs"]
mod tests;
