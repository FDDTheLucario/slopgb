// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! BRR block decode against the documented rules (fullsnes "BRR Samples";
//! anomie "BRR DECODING"). Every expected value is worked out from those
//! formulas in the comment beside it.

use super::*;

/// A block whose 16 nibbles are all `n` (two per byte).
fn block(header: u8, n: u8) -> [u8; 9] {
    let mut b = [n << 4 | n; 9];
    b[0] = header;
    b
}

#[test]
fn shift_scales_the_nibble_then_halves() {
    // s = (n << shift) >> 1, arithmetic.
    assert_eq!(decode_block(&block(0x40, 0x7), [0, 0])[0], 56); // (7 << 4) >> 1
    assert_eq!(decode_block(&block(0x40, 0x8), [0, 0])[0], -64); // (-8 << 4) >> 1
    assert_eq!(decode_block(&block(0x00, 0x1), [0, 0])[0], 0); // (1 << 0) >> 1
    assert_eq!(decode_block(&block(0x00, 0xF), [0, 0])[0], -1); // (-1 << 0) >> 1
    assert_eq!(decode_block(&block(0xC0, 0x7), [0, 0])[0], 14336); // (7 << 12) >> 1
    assert_eq!(decode_block(&block(0xC0, 0x8), [0, 0])[0], -16384); // (-8 << 12) >> 1
}

#[test]
fn shifts_13_to_15_give_minus_0x800_or_zero() {
    for shift in 13..16u8 {
        let h = shift << 4;
        assert_eq!(
            decode_block(&block(h, 0x7), [0, 0]),
            [0; 16],
            "shift {shift}, n > 0"
        );
        assert_eq!(
            decode_block(&block(h, 0x0), [0, 0]),
            [0; 16],
            "shift {shift}, n = 0"
        );
        assert_eq!(
            decode_block(&block(h, 0x9), [0, 0]),
            [-0x800; 16],
            "shift {shift}, n < 0"
        );
    }
}

#[test]
fn high_nibble_first() {
    let mut b = [0u8; 9];
    b[0] = 0x40; // shift 4, filter 0
    b[1] = 0x1F; // n = 1, then n = -1
    let d = decode_block(&b, [0, 0]);
    assert_eq!(d[..2], [8, -8]); // (1 << 4) >> 1, (-1 << 4) >> 1
}

#[test]
fn filter_1_adds_p1_minus_a_sixteenth() {
    // s + p1 + ((-p1) >> 4): 0 + 100 + (-100 >> 4 = -7) = 93.
    let d = decode_block(&block(0x04, 0x0), [50, 100]);
    assert_eq!(d[0], 93);
    // The next sample's p1 is 93: 93 + (-93 >> 4 = -6) = 87.
    assert_eq!(d[1], 87);
}

#[test]
fn filter_2_uses_both_history_samples() {
    // s + 2p1 + ((-3p1) >> 5) - p2 + (p2 >> 4), p1 = 100, p2 = 50:
    // 200 + (-300 >> 5 = -10) - 50 + 3 = 143.
    assert_eq!(decode_block(&block(0x08, 0x0), [50, 100])[0], 143);
}

#[test]
fn filter_3_uses_both_history_samples() {
    // s + 2p1 + ((-13p1) >> 6) - p2 + ((3p2) >> 4), p1 = 100, p2 = 50:
    // 200 + (-1300 >> 6 = -21) - 50 + (150 >> 4 = 9) = 138.
    assert_eq!(decode_block(&block(0x0C, 0x0), [50, 100])[0], 138);
}

#[test]
fn result_keeps_the_low_15_bits_signed() {
    // n = 7, shift 12, filter 1, p1 = 16383: 14336 + 16383 + (-16383 >> 4 =
    // -1024) = 29695, inside 16 bits; its low 15 bits as signed 15-bit:
    // 29695 - 32768 = -3073.
    assert_eq!(decode_block(&block(0xC4, 0x7), [0, 16383])[0], -3073);
}

#[test]
fn result_clamps_to_16_bits_before_the_15_bit_wrap() {
    // n = 7, shift 12, filter 2, p1 = 16383, p2 = -16384: 14336 + 32766 +
    // (-49149 >> 5 = -1536) + 16384 + (-16384 >> 4 = -1024) = 60926, clamped
    // to 32767 = $7FFF, whose low 15 bits read as signed 15-bit are -1.
    assert_eq!(decode_block(&block(0xC8, 0x7), [-16384, 16383])[0], -1);
    // The negative side: n = -8, shift 12, filter 2, p1 = -16384, p2 = 16383:
    // -16384 - 32768 + (49152 >> 5 = 1536) - 16383 + (16383 >> 4 = 1023) =
    // -62976, clamped to -32768 = $8000, low 15 bits 0.
    assert_eq!(decode_block(&block(0xC8, 0x8), [16383, -16384])[0], 0);
}
