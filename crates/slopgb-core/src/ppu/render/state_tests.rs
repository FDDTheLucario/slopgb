// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The fields v31 re-meant on the derived clock. `Render`'s layout has not
//! changed since v25, so today's bytes read as a v30 stream are a v30 stream.

use super::*;

/// `src` written today and read back as format `version`.
fn read_as(src: &Render, version: u16, derived: bool, cgb: bool) -> Render {
    let mut w = Writer::new();
    src.write_state(&mut w);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    r.set_version(version);
    let mut dst = Render::new();
    dst.read_state(&mut r, derived, cgb).unwrap();
    assert_eq!(r.remaining(), 0, "v{version} reads the whole render block");
    dst
}

fn saved() -> Render {
    let mut src = Render::new();
    src.obj_lo_at[3] = 100;
    src.obj_hi_at[3] = 102;
    src.sel_glitch_data = 0xAB;
    src
}

#[test]
fn a_v30_cgb_object_plane_dot_moves_to_its_address_dot() {
    let old = read_as(&saved(), 30, true, true);
    assert_eq!((old.obj_lo_at[3], old.obj_hi_at[3]), (99, 101));
}

#[test]
fn a_v30_tile_data_latch_takes_the_fresh_value_on_the_derived_clock() {
    let fresh = Render::new().sel_glitch_data;
    assert_ne!(fresh, 0xAB);
    assert_eq!(read_as(&saved(), 30, true, false).sel_glitch_data, fresh);
}

#[test]
fn v31_dmg_and_the_legacy_clock_keep_the_stored_values() {
    for (version, derived, cgb) in [(31, true, true), (30, true, false), (30, false, true)] {
        let r = read_as(&saved(), version, derived, cgb);
        assert_eq!(
            (r.obj_lo_at[3], r.obj_hi_at[3]),
            (100, 102),
            "v{version} derived={derived} cgb={cgb}"
        );
        if version >= 31 || !derived {
            assert_eq!(r.sel_glitch_data, 0xAB, "v{version} derived={derived}");
        }
    }
}
