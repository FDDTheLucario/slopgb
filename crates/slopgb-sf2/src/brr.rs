// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! BRR (Bit Rate Reduction) codec — the SNES ADPCM sample format.
//!
//! A BRR sample is a chain of 9-byte blocks. Byte 0 is the header:
//! `SSSS FF LE` — shift `S` (bits 4-7), filter `F` (bits 2-3), loop `L` (bit
//! 1), end `E` (bit 0). Bytes 1-8 hold 16 signed 4-bit nibbles (high nibble
//! first); each block yields 16 PCM16 samples.
//!
//! Decoding is the S-DSP's own decoder ([`decode_block`]), so a sample
//! exported here is the sample the DSP plays; its 15-bit output is doubled
//! to the 16-bit PCM scale. The encoder searches each block's filter and
//! shift against that same decoder.

use slopgb_snes_apu::dsp::{decode_block, decode_sample};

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
pub fn decode(buf: &[u8], start: usize) -> Result<Decoded, String> {
    let mut pcm = Vec::new();
    let mut prev = [0i16; 2];
    let mut at = start;
    loop {
        let block: &[u8; 9] = buf
            .get(at..at.saturating_add(9))
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| {
                format!(
                    "BRR sample at {start:#06X} runs off the data at {at:#06X} with no end block"
                )
            })?;
        let decoded = decode_block(block, prev);
        prev = [decoded[14], decoded[15]];
        pcm.extend(decoded.map(|s| s << 1));
        if block[0] & 1 != 0 {
            return Ok(Decoded {
                pcm,
                loops: block[0] & 2 != 0,
            });
        }
        at += 9;
    }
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
///
/// Each block takes the filter and shift (0-12) whose nibbles, chosen one by
/// one as the nearest the decoder can reach from the samples already
/// encoded, give the least squared error; ties go to the lower filter and
/// shift, so silence encodes as shift 0, filter 0. The first block and the
/// loop block use filter 0 only: playback reaches them with a history the
/// encoder cannot know (zeros after a key-on, the sample's tail after a
/// loop). The last block carries the end flag, plus the loop flag when
/// looping; a short last block is padded with silence, an empty `pcm` gives
/// one silent block.
pub fn encode(pcm: &[i16], loop_sample: Option<usize>) -> Encoded {
    let blocks = pcm.len().div_ceil(16).max(1);
    let loop_block = loop_sample.map(|s| (s.saturating_add(8) / 16).min(blocks - 1));
    let mut bytes = Vec::with_capacity(blocks * 9);
    let mut prev = [0i16; 2];
    for b in 0..blocks {
        // The decoder's 15-bit scale.
        let target: [i16; 16] = std::array::from_fn(|k| pcm.get(b * 16 + k).map_or(0, |&s| s >> 1));
        let filters = if b == 0 || loop_block == Some(b) {
            0
        } else {
            3
        };
        let (mut block, decoded) = (0..=filters)
            .flat_map(|f| (0..=12).map(move |shift| shift << 4 | f << 2))
            .map(|header| encode_block(header, &target, prev))
            .min_by_key(|(_, _, err)| *err)
            .map(|(block, decoded, _)| (block, decoded))
            .expect("at least one header");
        if b == blocks - 1 {
            block[0] |= 1 | u8::from(loop_block.is_some()) << 1;
        }
        prev = [decoded[14], decoded[15]];
        bytes.extend_from_slice(&block);
    }
    Encoded { bytes, loop_block }
}

/// One block under `header`: each nibble the one whose decoded sample is
/// nearest the target. Returns the block, its decoded samples and the
/// squared error.
fn encode_block(header: u8, target: &[i16; 16], prev: [i16; 2]) -> ([u8; 9], [i16; 16], i64) {
    let mut block = [0u8; 9];
    block[0] = header;
    let mut hist = prev;
    let mut decoded = [0i16; 16];
    let mut err = 0i64;
    for (k, &t) in target.iter().enumerate() {
        let dist = |s: i16| (i64::from(s) - i64::from(t)).abs();
        let (nibble, s) = (0..16u8)
            .map(|n| (n, decode_sample(header, n, hist)))
            .min_by_key(|&(_, s)| dist(s))
            .expect("16 nibbles");
        block[1 + k / 2] |= if k % 2 == 0 { nibble << 4 } else { nibble };
        decoded[k] = s;
        err += dist(s) * dist(s);
        hist = [hist[1], s];
    }
    (block, decoded, err)
}

#[cfg(test)]
#[path = "brr_tests.rs"]
mod tests;
