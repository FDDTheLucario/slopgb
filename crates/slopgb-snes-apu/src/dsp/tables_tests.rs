// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

/// The table equals the 512 documented values
/// (`docs/rederivation/snes-audio/gauss-table.tsv`: fullsnes "BRR Pitch" =
/// anomie "PITCH ADJUSTMENTS").
#[test]
fn gauss_table_equals_the_documented_values() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/rederivation/snes-audio/gauss-table.tsv"
    );
    let text = std::fs::read_to_string(path).expect("gauss-table.tsv");
    let doc: Vec<u16> = text
        .lines()
        .skip(1)
        .map(|l| u16::from_str_radix(l.split('\t').nth(1).unwrap(), 16).unwrap())
        .collect();
    assert_eq!(doc, GAUSS);
}

/// The documented shape: non-decreasing from `$000` to `$519`, and the four
/// weights one fraction uses sum to `$7FF`..`$801`.
#[test]
fn gauss_table_shape() {
    assert_eq!((GAUSS[0], GAUSS[511]), (0x000, 0x519));
    assert!(GAUSS.windows(2).all(|w| w[0] <= w[1]));
    for i in 0..256 {
        let sum = GAUSS[0xFF - i] + GAUSS[0x1FF - i] + GAUSS[0x100 + i] + GAUSS[i];
        assert!((0x7FF..=0x801).contains(&sum), "fraction {i}: {sum:#x}");
    }
}

/// Periods 1, 3 or 5 times a power of two, from 2048 down to 1; rate 0 never
/// fires. Offsets 0 / 1040 / 536 by the period's odd factor, 0 for rates 30
/// and 31 (envelope-rates.tsv).
#[test]
fn rate_periods_and_offsets() {
    assert_eq!(RATE_PERIOD[0], 0);
    assert_eq!((RATE_PERIOD[1], RATE_PERIOD[31]), (2048, 1));
    assert!(RATE_PERIOD[1..].windows(2).all(|w| w[0] > w[1]));
    for r in 1..32 {
        let p = u32::from(RATE_PERIOD[r]);
        assert_eq!(0x7800 % p, 0, "rate {r} divides the counter period");
        let odd = p >> p.trailing_zeros();
        let want = match (r, odd) {
            (30 | 31, _) => 0,
            (_, 1) => 0,
            (_, 3) => 1040,
            (_, 5) => 536,
            _ => panic!("rate {r}: period {p}"),
        };
        assert_eq!(RATE_OFFSET[r], want, "rate {r}");
    }
}

/// envelope-rates.tsv `fires_on_sample_n`: rate r fires on the samples n
/// (from power-on) with (n + 1 - offset) mod period = 0. Its
/// `first_steps_measured` column (a GAIN key-on written before sample 0, so
/// stepping from sample 1) agrees: rate 27 there starts at 5, rate 31 at 1.
#[test]
fn rate_fires_on_the_measured_samples() {
    let first_fires = |rate: usize, n: usize| -> Vec<u32> {
        let mut counter = Counter::default();
        (0..30720u32)
            .filter(|_| {
                counter.step();
                counter.fires(rate as u8)
            })
            .take(n)
            .collect()
    };
    assert_eq!(first_fires(1, 1), [2047]);
    assert_eq!(first_fires(2, 1), [1039]);
    assert_eq!(first_fires(3, 2), [535, 1815]);
    assert_eq!(first_fires(5, 3), [271, 1039, 1807]);
    assert_eq!(first_fires(26, 3), [1, 7, 13]);
    assert_eq!(first_fires(27, 3), [0, 5, 10]);
    assert_eq!(first_fires(29, 3), [1, 4, 7]);
    assert_eq!(first_fires(30, 3), [1, 3, 5]);
    assert_eq!(first_fires(31, 3), [0, 1, 2]);
    assert!(first_fires(0, 1).is_empty());
}
