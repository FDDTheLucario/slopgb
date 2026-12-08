// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Whole-DSP tests: register access + mirror, KON-driven synthesis
//! end-to-end, the FLG mute, and a save-state round-trip.

use super::*;

/// APU RAM with a directory (entry 0 at `0x0200`) and a looping constant BRR
/// sample at `0x0210` (header `0x43`, every nibble 2).
fn ram_with_sample() -> Box<[u8; 0x1_0000]> {
    let mut ram = Box::new([0u8; 0x1_0000]);
    ram[0x0200] = 0x10;
    ram[0x0201] = 0x02; // start = 0x0210
    ram[0x0202] = 0x10;
    ram[0x0203] = 0x02; // loop  = 0x0210
    ram[0x0210] = 0x43; // shift 4, filter 0, loop+end
    for b in 1..9 {
        ram[0x0210 + b] = 0x22;
    }
    ram
}

#[test]
fn register_write_read_roundtrips_and_mirror_is_readonly() {
    let mut dsp = SDsp::new();
    dsp.write(0x00, 0x5A); // VOLL voice 0
    assert_eq!(dsp.read(0x00), 0x5A);
    // The $80+ mirror reads the same data but ignores writes.
    assert_eq!(dsp.read(0x80), 0x5A);
    dsp.write(0x80, 0x99);
    assert_eq!(dsp.read(0x00), 0x5A); // unchanged
}

#[test]
fn keyon_produces_audio_end_to_end() {
    let mut ram = ram_with_sample();
    let mut dsp = SDsp::new();
    // Leave the power-on FLG state ($E0: reset + mute + echo-write disable)
    // like every real driver does before keying a voice.
    dsp.write(0x6C, 0x00);
    // Voice 0: DIR page 2, SRCN 0, full VOL, GAIN direct max, pitch 0x1000.
    dsp.write(0x5D, 0x02);
    dsp.write(0x04, 0x00); // SRCN 0
    dsp.write(0x00, 0x7F); // VOLL
    dsp.write(0x01, 0x7F); // VOLR
    dsp.write(0x02, 0x00); // PL
    dsp.write(0x03, 0x10); // PH -> pitch 0x1000
    dsp.write(0x05, 0x00); // ADSR1 (ADSR off -> GAIN)
    dsp.write(0x07, 0x7F); // GAIN direct max
    dsp.write(0x0C, 0x7F);
    dsp.write(0x1C, 0x7F);
    dsp.write(0x4C, 0x01); // key on voice 0

    let mut peak = 0i32;
    for _ in 0..64 {
        let (l, r) = dsp.sample(&mut ram);
        peak = peak.max(i32::from(l).abs()).max(i32::from(r).abs());
    }
    assert!(peak > 10, "expected audible output, peak {peak}");
}

/// ADSR-mode key-on produces audio — the register set Space Invaders' ARCADE
/// sound driver programs (ADSR1 $FF = ADSR on, fast attack; ADSR2 $E0;
/// FLG $20; medium volumes), which must synthesize like the GAIN path does.
#[test]
fn keyon_produces_audio_in_adsr_mode() {
    let mut ram = ram_with_sample();
    let mut dsp = SDsp::new();
    dsp.write(0x6C, 0x20);
    dsp.write(0x5D, 0x02);
    dsp.write(0x04, 0x00); // SRCN 0
    dsp.write(0x00, 0x40); // VOLL
    dsp.write(0x01, 0x40); // VOLR
    dsp.write(0x02, 0xCD); // PL
    dsp.write(0x03, 0x0F); // PH -> pitch 0x0FCD
    dsp.write(0x05, 0xFF); // ADSR1: ADSR enabled, attack rate 15
    dsp.write(0x06, 0xE0); // ADSR2: sustain level 7
    dsp.write(0x0C, 0x40);
    dsp.write(0x1C, 0x40);
    dsp.write(0x4C, 0x01);
    let mut peak = 0i16;
    for _ in 0..2000 {
        let (l, r) = dsp.sample(&mut ram);
        peak = peak.max(l.abs()).max(r.abs());
    }
    assert!(peak > 0, "ADSR-mode voice must produce audio, peak={peak}");
}

/// Same ADSR key-on, but on voice 4 with KOF bits held for the OTHER voices
/// — the exact register pattern the ARCADE driver leaves while the march
/// plays (KOF $EF pulses, voice-4 bit clear).
#[test]
fn keyon_produces_audio_on_voice_4_with_others_keyed_off() {
    let mut ram = ram_with_sample();
    let mut dsp = SDsp::new();
    dsp.write(0x6C, 0x20);
    dsp.write(0x5D, 0x02);
    dsp.write(0x44, 0x00); // SRCN 0
    dsp.write(0x40, 0x40); // VOLL
    dsp.write(0x41, 0x40); // VOLR
    dsp.write(0x42, 0xCD); // PL
    dsp.write(0x43, 0x0F); // PH
    dsp.write(0x45, 0xFF); // ADSR1
    dsp.write(0x46, 0xE0); // ADSR2
    dsp.write(0x0C, 0x40);
    dsp.write(0x1C, 0x40);
    dsp.write(0x5C, 0xEF); // every voice but 4 keyed off
    dsp.write(0x4C, 0x10); // key on voice 4
    dsp.write(0x5C, 0x00);
    let mut peak = 0i16;
    for _ in 0..2000 {
        let (l, r) = dsp.sample(&mut ram);
        peak = peak.max(l.abs()).max(r.abs());
    }
    assert!(
        peak > 0,
        "voice-4 ADSR key-on must produce audio, peak={peak}"
    );
}

/// Re-writing KON with the SAME bit set re-triggers the voice: each KON
/// write arms its set bits (fullsnes "KON") — the
/// register holding a bit does not, but a fresh write does, with no 0-write
/// in between. Space Invaders' march re-KONs $10 for every note.
#[test]
fn keyon_rewrite_retriggers_without_a_zero_write() {
    let mut ram = ram_with_sample();
    // Make the sample one-shot (END without LOOP), so the first note ends.
    ram[0x0210] = 0x41;
    let mut dsp = SDsp::new();
    dsp.write(0x6C, 0x20);
    dsp.write(0x5D, 0x02);
    dsp.write(0x04, 0x00);
    dsp.write(0x00, 0x40);
    dsp.write(0x01, 0x40);
    dsp.write(0x02, 0xCD);
    dsp.write(0x03, 0x0F);
    dsp.write(0x05, 0xFF);
    dsp.write(0x06, 0xE0);
    dsp.write(0x0C, 0x40);
    dsp.write(0x1C, 0x40);
    dsp.write(0x4C, 0x01);
    let mut peak1 = 0i16;
    for _ in 0..600 {
        let (l, r) = dsp.sample(&mut ram);
        peak1 = peak1.max(l.abs()).max(r.abs());
    }
    assert!(peak1 > 0, "first note must sound, peak={peak1}");
    // The one-shot has ended; the driver keys the next note with the same
    // KON value.
    dsp.write(0x5C, 0x01);
    for _ in 0..40 {
        dsp.sample(&mut ram);
    }
    dsp.write(0x5C, 0x00);
    dsp.write(0x4C, 0x01); // same value — no 0 write first
    let mut peak2 = 0i16;
    for _ in 0..600 {
        let (l, r) = dsp.sample(&mut ram);
        peak2 = peak2.max(l.abs()).max(r.abs());
    }
    assert!(peak2 > 0, "re-written KON must retrigger, peak={peak2}");
}

#[test]
fn flg_mute_silences_output() {
    let mut ram = ram_with_sample();
    let mut dsp = SDsp::new();
    dsp.write(0x5D, 0x02);
    dsp.write(0x00, 0x7F);
    dsp.write(0x01, 0x7F);
    dsp.write(0x03, 0x10);
    dsp.write(0x07, 0x7F);
    dsp.write(0x0C, 0x7F);
    dsp.write(0x1C, 0x7F);
    dsp.write(0x4C, 0x01);
    dsp.write(0x6C, 0x40); // mute
    for _ in 0..64 {
        assert_eq!(dsp.sample(&mut ram), (0, 0));
    }
}

#[test]
fn save_state_round_trips() {
    let mut ram = ram_with_sample();
    let mut dsp = SDsp::new();
    dsp.write(0x5D, 0x02);
    dsp.write(0x00, 0x7F);
    dsp.write(0x03, 0x10);
    dsp.write(0x07, 0x7F);
    dsp.write(0x0C, 0x7F);
    dsp.write(0x4C, 0x01);
    for _ in 0..20 {
        dsp.sample(&mut ram);
    }

    let mut w = crate::state::Writer::new();
    dsp.write_state(&mut w);
    let bytes = w.into_vec();
    // The frozen block size (`docs/rederivation/snes-audio.md`, "Frozen
    // save-state layout").
    assert_eq!(bytes.len(), 828);

    let mut restored = SDsp::new();
    let mut r = crate::state::Reader::new(&bytes);
    restored.read_state(&mut r).unwrap();

    // Re-serializing the restored DSP yields identical bytes.
    let mut w2 = crate::state::Writer::new();
    restored.write_state(&mut w2);
    assert_eq!(bytes, w2.into_vec());

    // And it keeps synthesizing identically to the original from here.
    let mut ram2 = ram.clone();
    for _ in 0..16 {
        assert_eq!(dsp.sample(&mut ram), restored.sample(&mut ram2));
    }
}

/// The specification's common probe setup (`probes/o2-key-on.stream`): FLG
/// `$20`, MVOL `$7F`, DIR page 2 with entry 0 = `$0300`, a one-block
/// End+Loop source at `$0300` (shift 11, every nibble 4: 4096 each), voice 0
/// at pitch `$1000`, VOL `$7F` and direct GAIN `$7F`.
fn probe_setup() -> (SDsp, Box<[u8; 0x1_0000]>) {
    let mut ram = Box::new([0u8; 0x1_0000]);
    ram[0x200..0x204].copy_from_slice(&[0x00, 0x03, 0x00, 0x03]);
    ram[0x300] = 0xB3;
    ram[0x301..0x309].fill(0x44);
    let mut dsp = SDsp::new();
    for (r, v) in [(0x6C, 0x20), (0x0C, 0x7F), (0x1C, 0x7F), (0x5D, 0x02)] {
        dsp.write(r, v);
    }
    for (r, v) in [
        (0, 0x7F),
        (1, 0x7F),
        (2, 0),
        (3, 0x10),
        (4, 0),
        (5, 0),
        (7, 0x7F),
    ] {
        dsp.write(r, v);
    }
    (dsp, ram)
}

#[test]
fn power_on_state() {
    let dsp = SDsp::new();
    assert_eq!(dsp.read(0x6C), 0xE0);
    assert_eq!(dsp.read(0x7C), 0);
    assert!((0..0x80).filter(|&a| a != 0x6C).all(|a| dsp.read(a) == 0));
}

/// O2: a KON written before sample k keys on at k+1 (the envelope steps
/// from there), the source stays 0 to k+5, k+6 is the first source sample
/// (taps 0, 0, 0, d0 at fraction 0: still 0) and k+7 the first sound.
#[test]
fn key_on_timeline() {
    let (mut dsp, mut ram) = probe_setup();
    dsp.write(0x4C, 0x01);
    let mut envx = Vec::new();
    let mut left = Vec::new();
    for _ in 0..8 {
        left.push(dsp.sample(&mut ram).0);
        envx.push(dsp.read(0x08));
    }
    assert_eq!(envx, [0, 0x7F, 0x7F, 0x7F, 0x7F, 0x7F, 0x7F, 0x7F]);
    assert_eq!(left[..7], [0; 7]);
    assert_ne!(left[7], 0);
}

/// O2: KON writes before one sample OR together.
#[test]
fn key_on_writes_accumulate() {
    let (mut dsp, mut ram) = probe_setup();
    dsp.write(0x17, 0x7F); // voice 1: direct GAIN too
    dsp.write(0x4C, 0x01);
    dsp.write(0x4C, 0x02);
    dsp.sample(&mut ram);
    dsp.sample(&mut ram);
    assert_eq!((dsp.read(0x08), dsp.read(0x18)), (0x7F, 0x7F));
}

/// KOFF (as it is now, every sample) releases: level - 8 per sample.
#[test]
fn key_off_releases_by_8_per_sample() {
    let (mut dsp, mut ram) = probe_setup();
    dsp.write(0x4C, 0x01);
    for _ in 0..10 {
        dsp.sample(&mut ram);
    }
    dsp.write(0x5C, 0x01);
    dsp.sample(&mut ram);
    dsp.write(0x5C, 0x00); // released stays released
    let mut envx = vec![dsp.read(0x08)];
    for _ in 0..2 {
        dsp.sample(&mut ram);
        envx.push(dsp.read(0x08));
    }
    // $7F0 - 8, - 16, - 24 (ENVX = level >> 4).
    assert_eq!(envx, [0x7E, 0x7E, 0x7D]);
}

/// O10: an end block without loop sets ENDX in the sample whose newest tap
/// crosses it (that sample is still heard), then the voice is silent until
/// the next key-on; an ENDX write clears every flag.
#[test]
fn end_without_loop_sets_endx_and_stops_the_voice() {
    let (mut dsp, mut ram) = probe_setup();
    ram[0x300] = 0xB1;
    dsp.write(0x4C, 0x01);
    // Key-on at 1, wait to 5, position $1000 at 6: the newest tap leaves the
    // block at position 17, sample 22.
    let mut rows = Vec::new();
    for _ in 0..40 {
        let (l, _) = dsp.sample(&mut ram);
        rows.push((l, dsp.read(0x7C), dsp.read(0x08)));
    }
    assert_eq!(rows[21].1, 0);
    assert_ne!(rows[22].0, 0);
    assert_eq!((rows[22].1, rows[22].2), (1, 0));
    assert!(rows[23..].iter().all(|&r| r == (0, 1, 0)));
    dsp.write(0x7C, 0x55);
    assert_eq!((dsp.read(0x7C), dsp.regs()[0x7C]), (0, 0));
}

/// O11: FLG bit 7 releases every voice once per write (before that
/// sample's key-ons) and mutes the output while it is set.
#[test]
fn soft_reset_acts_per_write_and_mutes_while_set() {
    let (mut dsp, mut ram) = probe_setup();
    dsp.write(0x6C, 0xA0);
    dsp.write(0x4C, 0x01);
    let mut heard = false;
    for _ in 0..20 {
        assert_eq!(dsp.sample(&mut ram), (0, 0));
        heard |= dsp.read(0x09) != 0;
    }
    assert!(heard, "the voice keyed after the reset plays, muted");
    assert_eq!(dsp.read(0x08), 0x7F);
    dsp.write(0x6C, 0x20);
    assert_ne!(dsp.sample(&mut ram), (0, 0));
    // The release happens at the write: ENVX reads 0 before the next sample,
    // as the save-state layout records it (a block written then holds every
    // voice in release at level 0).
    dsp.write(0x6C, 0x80);
    assert_eq!(dsp.read(0x08), 0);
    let mut w = crate::state::Writer::new();
    dsp.write_state(&mut w);
    let v0 = &w.into_vec()[140..217];
    assert_eq!((&v0[65..69], v0[69]), (&[0u8; 4][..], 3));
}

/// O8: the voices' main sum is not clamped before MVOL: two voices near
/// +28 000 halved by MVOL `$40` stay near 28 000 (a clamp first would give
/// at most 16 383).
#[test]
fn main_sum_is_not_clamped_before_main_volume() {
    let (mut dsp, mut ram) = probe_setup();
    ram[0x300] = 0xC3; // shift 12, nibble 7: 14336
    ram[0x301..0x309].fill(0x77);
    for (r, v) in [(0x10, 0x7F), (0x11, 0x7F), (0x13, 0x10), (0x17, 0x7F)] {
        dsp.write(r, v);
    }
    dsp.write(0x0C, 0x40);
    dsp.write(0x4C, 0x03);
    let mut l = 0;
    for _ in 0..30 {
        l = dsp.sample(&mut ram).0;
    }
    assert!(l > 20_000, "left {l}");
}

/// O8: the echo store keeps bit 0. VOL `$80` and MVOL `$80` make the left
/// output equal the voice's output and the echo input its negation, so with
/// no FIR or feedback the stored word is exactly -L (FLG 0: echo writes on).
#[test]
fn echo_store_keeps_bit_0() {
    let (mut dsp, mut ram) = probe_setup();
    for (r, v) in [
        (0x00, 0x80),
        (0x0C, 0x80),
        (0x07, 0x75),
        (0x4D, 0x01),
        (0x6D, 0x40),
        (0x6C, 0),
    ] {
        dsp.write(r, v);
    }
    dsp.write(0x4C, 0x01);
    let mut odd = false;
    for _ in 0..40 {
        let (l, _) = dsp.sample(&mut ram);
        let stored = i16::from_le_bytes([ram[0x4000], ram[0x4001]]);
        assert_eq!(stored, l.wrapping_neg());
        odd |= l & 1 != 0;
    }
    assert!(odd, "some output had bit 0 set");
}

#[test]
fn noise_generator_step() {
    assert_eq!(next_noise(0x4000), 0x2000);
    assert_eq!(next_noise(0x0001), 0x4000);
    assert_eq!(next_noise(0x0002), 0x4001);
    assert_eq!(next_noise(0x0003), 0x0001);
}
