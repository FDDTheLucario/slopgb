// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Voice stages against the specification: the envelope table (fullsnes
//! "ADSR/Gain Envelope", the oracle's `o6-envelope` for the phase moves), the
//! interpolation form (fullsnes; the values worked from gauss-table.tsv) and
//! the block reader (`o3-brr-timing`, `o10-end`).

use super::*;

/// At counter 0 every rate whose offset is 0 fires (periods 1·2ⁿ); at
/// counter 1 rate 29 (period 3, offset 1040) fires and rate 30 does not.
const FIRE_POW2: Counter = Counter(0);
const FIRE_29_NOT_30: Counter = Counter(1);

fn voice(level: u16, phase: Phase) -> Voice {
    Voice {
        playing: true,
        level,
        phase,
        ..Voice::default()
    }
}

fn step(v: &mut Voice, adsr1: u8, adsr2: u8, gain: u8, c: Counter) -> (u16, Phase) {
    v.envelope(adsr1, adsr2, gain, c);
    (v.level, v.phase)
}

#[test]
fn release_takes_8_every_sample_down_to_0() {
    let mut v = voice(100, Phase::Release);
    assert_eq!(
        step(&mut v, 0x8F, 0, 0x7F, FIRE_29_NOT_30),
        (92, Phase::Release)
    );
    let mut v = voice(5, Phase::Release);
    assert_eq!(step(&mut v, 0, 0, 0x7F, FIRE_POW2), (0, Phase::Release));
}

#[test]
fn attack_rate_31_adds_1024_and_passes_to_decay_past_7ff() {
    let mut v = voice(0, Phase::Attack);
    assert_eq!(step(&mut v, 0x8F, 0, 0, FIRE_POW2), (1024, Phase::Attack));
    assert_eq!(step(&mut v, 0x8F, 0, 0, FIRE_POW2), (0x7FF, Phase::Decay));
}

#[test]
fn attack_below_rate_31_adds_32_on_its_rate() {
    // A = 14: rate 29.
    let mut v = voice(0x7C0, Phase::Attack);
    assert_eq!(
        step(&mut v, 0x8E, 0, 0, FIRE_29_NOT_30),
        (0x7E0, Phase::Attack)
    );
    assert_eq!(
        step(&mut v, 0x8E, 0, 0, FIRE_29_NOT_30),
        (0x7FF, Phase::Decay)
    );
    // A = 14 at a counter where rate 29 does not fire: no step.
    let mut v = voice(0x7C0, Phase::Attack);
    assert_eq!(step(&mut v, 0x8E, 0, 0, FIRE_POW2), (0x7C0, Phase::Attack));
}

#[test]
fn decay_is_exponential_and_ends_at_the_sustain_level() {
    // D = 7: rate 30. level - (((level - 1) >> 8) + 1): $7FF - 8 = $7F7.
    let mut v = voice(0x7FF, Phase::Decay);
    assert_eq!(
        step(&mut v, 0xF0, 0xC0, 0, FIRE_POW2),
        (0x7F7, Phase::Decay)
    );
    // SL 7: $7F7 >> 8 = 7 <= 7 ends the decay on this step.
    let mut v = voice(0x7FF, Phase::Decay);
    assert_eq!(
        step(&mut v, 0xF0, 0xE0, 0, FIRE_POW2),
        (0x7F7, Phase::Sustain)
    );
    // SL 0: $100 - 1 = $FF, $FF >> 8 = 0 <= 0.
    let mut v = voice(0x100, Phase::Decay);
    assert_eq!(
        step(&mut v, 0xF0, 0x00, 0, FIRE_POW2),
        (0xFF, Phase::Sustain)
    );
    // Rate 30 not firing: no step and no phase move.
    let mut v = voice(0x7FF, Phase::Decay);
    assert_eq!(
        step(&mut v, 0xF0, 0xE0, 0, FIRE_29_NOT_30),
        (0x7FF, Phase::Decay)
    );
}

#[test]
fn sustain_decays_exponentially_at_sr_and_stays() {
    let mut v = voice(0x200, Phase::Sustain);
    assert_eq!(
        step(&mut v, 0x80, 0x1F, 0, FIRE_POW2),
        (0x1FE, Phase::Sustain)
    );
    let mut v = voice(0, Phase::Sustain);
    assert_eq!(step(&mut v, 0x80, 0x1F, 0, FIRE_POW2), (0, Phase::Sustain));
}

#[test]
fn gain_direct_sets_the_level_every_sample() {
    let mut v = voice(0x123, Phase::Attack);
    assert_eq!(
        step(&mut v, 0x00, 0, 0x45, FIRE_29_NOT_30),
        (0x450, Phase::Attack)
    );
}

#[test]
fn gain_modes_step_on_their_rate_and_never_move_the_phase() {
    let g = |mode: u8| 0x80 | mode << 5 | 31;
    let mut v = voice(0x10, Phase::Attack);
    assert_eq!(step(&mut v, 0, 0, g(0), FIRE_POW2), (0, Phase::Attack));
    let mut v = voice(0x300, Phase::Decay);
    assert_eq!(step(&mut v, 0, 0, g(1), FIRE_POW2), (0x2FD, Phase::Decay));
    let mut v = voice(0x7F0, Phase::Attack);
    assert_eq!(step(&mut v, 0, 0, g(2), FIRE_POW2), (0x7FF, Phase::Attack));
    // Bent: +32 below $600, +8 from it, decided on the level before the step.
    let mut v = voice(0x5FF, Phase::Attack);
    assert_eq!(step(&mut v, 0, 0, g(3), FIRE_POW2), (0x61F, Phase::Attack));
    assert_eq!(step(&mut v, 0, 0, g(3), FIRE_POW2), (0x627, Phase::Attack));
    // Rate 0 never steps.
    let mut v = voice(0x300, Phase::Attack);
    assert_eq!(step(&mut v, 0, 0, 0xC0, FIRE_POW2), (0x300, Phase::Attack));
}

#[test]
fn adsr_continues_the_phase_kept_through_gain() {
    // Keyed in GAIN (phase attack), switched to ADSR: attack carries on.
    let mut v = voice(0x7F0, Phase::Attack);
    assert_eq!(
        step(&mut v, 0x00, 0, 0xDF, FIRE_POW2),
        (0x7FF, Phase::Attack)
    );
    assert_eq!(step(&mut v, 0x8F, 0, 0, FIRE_POW2), (0x7FF, Phase::Decay));
}

fn at(pos: u32, taps: [i16; 4]) -> i32 {
    let mut v = voice(0, Phase::Attack);
    v.pos = pos;
    v.decoded[..4].copy_from_slice(&taps);
    v.interpolate()
}

#[test]
fn interpolation_weights_and_overflow() {
    // Fraction 0: g[$1FF] = $519 on the second-oldest tap: $519 * 1001 >> 10
    // = 1275, bit 0 cleared.
    assert_eq!(at(0, [0, 1001, 0, 0]), 1274);
    // Fraction 128: g[127] $38, g[383] $3C5, g[384] $3C9, g[128] $3A:
    // 54 + 1884 + 2838 + 226.
    assert_eq!(at(128 << 4, [1000, 2000, 3000, 4000]), 5002);
    // The first three terms wrap at 16 bits: 32780 reads as -32756.
    assert_eq!(at(0, [16383; 4]), -32756);
    // The fourth term clamps: -31840 - 928 -> -32768.
    assert_eq!(at(128 << 4, [-16384; 4]), -32768);
    // Taps start at the position's integer part.
    let mut v = voice(0, Phase::Attack);
    v.decoded[5] = 1001;
    v.pos = 4 << 12;
    assert_eq!(v.interpolate(), 1274);
}

/// RAM with a directory entry at `$0200` (start `$0300`, loop `$0312`) and
/// three blocks at `$0300`; the first one's header is `first`.
fn ram(first: u8) -> Box<[u8; 0x1_0000]> {
    let mut ram = Box::new([0u8; 0x1_0000]);
    ram[0x200..0x204].copy_from_slice(&[0x00, 0x03, 0x12, 0x03]);
    for (b, h) in [first, 0x10, 0x20].into_iter().enumerate() {
        ram[0x300 + 9 * b] = h;
        ram[0x301 + 9 * b..0x309 + 9 * b].fill(0x11 * (b as u8 + 1));
    }
    ram
}

#[test]
fn key_on_reads_the_directory_and_the_first_block() {
    let ram = ram(0x00);
    let mut v = voice(0x500, Phase::Release);
    v.key_on(&ram, 0x200);
    assert_eq!(
        (v.playing, v.wait, v.level, v.phase),
        (true, 5, 0, Phase::Attack)
    );
    assert_eq!(
        (v.next, v.loop_addr, v.pos, v.header),
        (0x309, 0x312, 0, 0x00)
    );
    // Four zeros, then block 0 (shift 0, nibble 1: (1 << 0) >> 1 = 0).
    assert_eq!(v.decoded, [0; 20]);
    // The key-on wait holds the position and the source.
    assert_eq!(v.advance(0x1000, &ram), 0);
    assert_eq!((v.pos, v.source(None)), (0, 0));
}

/// Steps of `$1000` from position 0: the 17th puts the newest tap past the
/// block, which reads the next one (and returns the ended block's end bits).
fn play_one_block(first: u8) -> Voice {
    let ram = ram(first);
    let mut v = voice(0, Phase::Release);
    v.key_on(&ram, 0x200);
    v.wait = 0;
    for _ in 0..16 {
        assert_eq!(v.advance(0x1000, &ram), 0);
    }
    assert_eq!(v.advance(0x1000, &ram), first & 3);
    assert_eq!(v.pos, 1 << 12);
    v
}

#[test]
fn block_end_bits_choose_the_next_block() {
    // Neither: the next block ($0309, header $10).
    assert_eq!(
        (play_one_block(0x00).header, play_one_block(0x00).next),
        (0x10, 0x312)
    );
    // Loop without end: also the next block.
    assert_eq!(play_one_block(0x02).header, 0x10);
    // End + loop: the loop address ($0312, header $20).
    assert_eq!(
        (play_one_block(0x03).header, play_one_block(0x03).next),
        (0x20, 0x31B)
    );
    // End alone: the ended block again.
    assert_eq!(
        (play_one_block(0x01).header, play_one_block(0x01).next),
        (0x01, 0x309)
    );
}

#[test]
fn a_block_read_keeps_the_last_four_samples_as_the_oldest_taps() {
    let v = play_one_block(0x80); // shift 8, nibble 1: 128 each
    assert_eq!(v.decoded[..4], [128; 4]);
    // Block 1: shift 1, nibble 2: (2 << 1) >> 1 = 2.
    assert_eq!(v.decoded[4..], [2; 16]);
}

#[test]
fn noise_source_is_the_15_bit_value_doubled() {
    let mut v = voice(0, Phase::Attack);
    assert_eq!(v.source(Some(0x4000)), -0x8000);
    assert_eq!(v.source(Some(0x3FFF)), 0x7FFE);
    v.wait = 1;
    assert_eq!(v.source(Some(0x3FFF)), 0);
}
