// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

#[test]
fn offsets_follow_pan_docs_axis_signs_and_clamp_at_1g() {
    assert_eq!(offsets(0.0, 0.0), (0, 0));
    assert_eq!(offsets(1.0, 0.0), (-0x70, 0), "right side down: X lower");
    assert_eq!(offsets(0.0, 1.0), (0, 0x70), "top down: Y higher");
    assert_eq!(offsets(-3.0, -3.0), (0x70, -0x70), "clamped to 1 g");
}

#[test]
fn cursor_centre_is_level_and_edges_are_full_tilt() {
    assert_eq!(from_cursor((80, 72), (160, 144)), (0.0, 0.0));
    assert_eq!(from_cursor((160, 0), (160, 144)), (1.0, 1.0));
    assert_eq!(from_cursor((0, 144), (160, 144)), (-1.0, -1.0));
    let (x, y) = from_cursor((5, 5), (0, 0));
    assert!(
        x.is_finite() && y.is_finite(),
        "a zero-size window stays finite"
    );
}

#[test]
fn keys_ijkl_tilt_and_opposites_cancel() {
    let slot = |k| key_slot(k).unwrap();
    let mut held = [false; 4];
    held[slot(KeyCode::KeyL)] = true;
    held[slot(KeyCode::KeyI)] = true;
    assert_eq!(from_keys(held), (1.0, 1.0));
    held[slot(KeyCode::KeyJ)] = true;
    assert_eq!(from_keys(held), (0.0, 1.0));
    assert_eq!(key_slot(KeyCode::KeyA), None);
}

#[test]
fn stick_deadzone_rests_level() {
    assert_eq!(from_stick((0.05, -0.08)), (0.0, 0.0));
    assert_eq!(from_stick((0.5, -1.0)), (0.5, -1.0));
}

#[test]
fn source_names_round_trip_and_cycle() {
    for s in [TiltSource::Mouse, TiltSource::Keys, TiltSource::Stick] {
        assert_eq!(TiltSource::from_name(s.name()), s);
        assert_ne!(s.next(), s);
    }
    assert_eq!(TiltSource::from_name("bogus"), TiltSource::Mouse);
    assert_eq!(TiltSource::Stick.next(), TiltSource::Mouse);
}
