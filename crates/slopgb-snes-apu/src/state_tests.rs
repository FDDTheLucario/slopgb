// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

#[test]
fn scalars_round_trip_in_order() {
    let mut w = Writer::new();
    w.u8(0x12);
    w.u16(0x3456);
    w.u32(0x789A_BCDE);
    w.u64(0x0102_0304_0506_0708);
    w.bool(true);
    w.bool(false);
    w.bytes(&[0xAA, 0xBB, 0xCC]);
    let bytes = w.into_vec();

    let mut r = Reader::new(&bytes);
    assert_eq!(r.u8().unwrap(), 0x12);
    assert_eq!(r.u16().unwrap(), 0x3456);
    assert_eq!(r.u32().unwrap(), 0x789A_BCDE);
    assert_eq!(r.u64().unwrap(), 0x0102_0304_0506_0708);
    assert!(r.bool().unwrap());
    assert!(!r.bool().unwrap());
    let mut buf = [0u8; 3];
    r.bytes_into(&mut buf).unwrap();
    assert_eq!(buf, [0xAA, 0xBB, 0xCC]);
}

#[test]
fn little_endian_layout() {
    let mut w = Writer::new();
    w.u16(0x1234);
    assert_eq!(w.into_vec(), vec![0x34, 0x12], "u16 is little-endian");
}

#[test]
fn reading_past_the_end_is_truncated_not_a_panic() {
    let bytes = [0x01u8];
    let mut r = Reader::new(&bytes);
    assert_eq!(r.u8().unwrap(), 0x01);
    assert_eq!(r.u8(), Err(StateError::Truncated));
    // A wider read on an empty remainder is also Truncated, never a slice panic.
    let mut r = Reader::new(&bytes);
    assert_eq!(r.u32(), Err(StateError::Truncated));
    let mut dst = [0u8; 4];
    let mut r = Reader::new(&bytes);
    assert_eq!(r.bytes_into(&mut dst), Err(StateError::Truncated));
}

#[test]
fn version_skip_and_remaining() {
    let bytes = [1u8, 2, 3, 4];
    let mut r = Reader::new(&bytes);
    assert_eq!(
        r.version(),
        u16::MAX,
        "an untold reader reads the newest layout"
    );
    r.set_version(7);
    assert_eq!(r.version(), 7);
    r.skip(3).unwrap();
    assert_eq!(r.remaining(), 1);
    assert_eq!(r.skip(2), Err(StateError::Truncated));
    assert_eq!(r.u8().unwrap(), 4);
    assert_eq!(r.remaining(), 0);
}

#[test]
fn state_error_displays() {
    // Pin the exact human message per variant (shown by the UI on a failed
    // load) so a swapped or garbled string is caught, not just an empty one.
    assert_eq!(
        StateError::Truncated.to_string(),
        "save state is truncated or corrupt"
    );
    assert_eq!(StateError::BadMagic.to_string(), "not a slopgb save state");
    assert_eq!(
        StateError::BadVersion.to_string(),
        "unsupported save-state version"
    );
    assert_eq!(
        StateError::RomMismatch.to_string(),
        "save state is for a different ROM"
    );
    assert_eq!(
        StateError::ModelMismatch.to_string(),
        "save state is for a different system (model or SNES coprocessor mismatch)"
    );
}
