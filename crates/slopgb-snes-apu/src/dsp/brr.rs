// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! BRR block decode (fullsnes "SNES APU DSP BRR Samples"; anomie "BRR
//! DECODING" agrees). A block is a header byte `SSSS FF L E` (shift, filter,
//! loop, end) and eight data bytes holding sixteen signed nibbles, high
//! nibble first.

/// Decode one 9-byte block into its 16 samples. `prev` is the filter
/// history, the two samples decoded just before this block, older first
/// (zeros at a key-on); the last two outputs are the next block's history.
/// Pinned on the oracle by the `brr-filter0`-`3` traces and the fuzz
/// streams.
pub fn decode_block(block: &[u8; 9], prev: [i16; 2]) -> [i16; 16] {
    let mut hist = prev;
    std::array::from_fn(|k| {
        let byte = block[1 + k / 2];
        let s = decode_sample(
            block[0],
            if k % 2 == 0 { byte >> 4 } else { byte & 0xF },
            hist,
        );
        hist = [hist[1], s];
        s
    })
}

/// Decode one nibble (its low 4 bits, signed) under block header `header`,
/// with `prev` the two samples before it, older first.
///
/// s = (n << shift) >> 1 for shift 0-12; for shift 13-15, s = -`$800` when
/// n < 0 and 0 otherwise. With p1, p2 the previous two samples:
///
/// | filter | adds |
/// |---|---|
/// | 0 | nothing |
/// | 1 | p1 + ((-p1) >> 4) |
/// | 2 | 2p1 + ((-3p1) >> 5) - p2 + (p2 >> 4) |
/// | 3 | 2p1 + ((-13p1) >> 6) - p2 + ((3p2) >> 4) |
///
/// The sum is clamped to 16 bits signed and its low 15 bits kept as a signed
/// 15-bit value: that is the sample. Every shift is arithmetic.
pub fn decode_sample(header: u8, nibble: u8, prev: [i16; 2]) -> i16 {
    let shift = header >> 4;
    let [p2, p1] = prev.map(i32::from);
    let n = i32::from((nibble << 4) as i8 >> 4);
    let s = match shift {
        0..=12 => (n << shift) >> 1,
        _ if n < 0 => -0x800,
        _ => 0,
    } + match header >> 2 & 3 {
        0 => 0,
        1 => p1 + ((-p1) >> 4),
        2 => 2 * p1 + ((-3 * p1) >> 5) - p2 + (p2 >> 4),
        _ => 2 * p1 + ((-13 * p1) >> 6) - p2 + ((3 * p2) >> 4),
    };
    // Clamp to 16 bits, then drop bit 15: bit 14 becomes the sign.
    ((s.clamp(-0x8000, 0x7FFF) << 17) >> 17) as i16
}

#[cfg(test)]
#[path = "brr_tests.rs"]
mod tests;
