// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch
// Portions from snes_spc 0.9.0 SPC_DSP.cpp, Copyright (C) 2007 Shay Green,
// LGPL-2.1-or-later, used under GPL-2.0 by LGPL-2.1 section 3; translated
// to Rust and modified. See THIRD_PARTY_LICENSES.md.

//! BRR (Bit Rate Reduction) codec — the SNES ADPCM sample format.
//!
//! A BRR sample is a chain of 9-byte blocks. Byte 0 is the header:
//! `SSSS FF LE` — shift `S` (bits 4-7), filter `F` (bits 2-3), loop `L` (bit
//! 1), end `E` (bit 0). Bytes 1-8 hold 16 signed 4-bit nibbles (high nibble
//! first); each block yields 16 PCM16 samples.
//!
//! The decode math and the block search are defined by the rederivation
//! (`docs/rederivation/snes-audio.md`); [`decode`] and [`encode`] are
//! `todo!("rederive: snes-audio")` until it lands.

/// A decoded BRR sample: the full PCM16 chain plus whether the block that set
/// the end flag also set the loop flag (the hardware only consults the loop
/// bit on the end block; the actual loop *address* lives in the sample
/// directory, not in the BRR data itself, so the caller supplies/derives it).
pub struct Decoded {
    pub pcm: Vec<i16>,
    pub loops: bool,
}

/// Decode a whole BRR sample (a chain of 9-byte blocks) starting at byte
/// offset `start` in `buf`, threading predictor history across blocks, and
/// stopping at (and including) the block that sets the end flag.
///
/// Errors if the chain runs off the end of `buf` before an end-flag block is
/// found (a malformed/truncated sample), rather than wrapping addresses the
/// way real 16-bit APU memory would — callers here always pass a bounded
/// region they control, so wraparound is not a real scenario.
///
/// Called by `export_sf2` in `mapping.rs`, once per distinct (start, loop)
/// directory entry, on the APU RAM image; the caller stores `pcm` as an SF2
/// sample (using `loops` and the directory's loop address for the loop points)
/// and propagates the `Err` as an export failure.
pub fn decode(_buf: &[u8], _start: usize) -> Result<Decoded, String> {
    todo!("rederive: snes-audio")
}

/// Result of [`encode`]: the BRR byte chain plus, if the sample loops, the
/// block index (0-based) the loop point was rounded to. The caller (mapping)
/// turns that into an absolute APU address (`start_addr + loop_block * 9`).
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub loop_block: Option<usize>,
}

/// Encode PCM16 to BRR. `loop_sample`, if given, is the sample index (into
/// `pcm`) playback should resume at on loop; it is rounded to the nearest
/// 16-sample block boundary (BRR can only loop at block starts).
///
/// Called by `import_sf2` in `mapping.rs`, once per resampled SF2 sample.
/// The caller writes `bytes` into the APU sample region and turns `loop_block`
/// into the directory's absolute loop address. The stream is a chain of
/// 9-byte blocks whose last block carries the end flag, and that [`decode`]
/// reads back.
pub fn encode(_pcm: &[i16], _loop_sample: Option<usize>) -> Encoded {
    todo!("rederive: snes-audio")
}

#[cfg(test)]
#[path = "brr_tests.rs"]
mod tests;
