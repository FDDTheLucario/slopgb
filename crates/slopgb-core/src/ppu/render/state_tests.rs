// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The fields v31 re-meant. Up to v35 the layout also carried three retired
//! window slots, which `v35_layout` puts back into today's bytes.

use super::*;

/// Today's bytes with the three slots v36 stopped writing put back (zeroed):
/// two u16s ahead of `win_reenable_dot` and `wx_write_dot`, and a byte after
/// `wx_match_dot`. Each is found by a sentinel value in the field it precedes.
fn v35_layout(src: &Render) -> Vec<u8> {
    let mut src = src.clone();
    (src.win_reenable_dot, src.wx_write_dot, src.wx_match_dot) = (0x1234, 0x2345, 0x3456);
    let mut w = Writer::new();
    src.write_state(&mut w);
    let mut b = w.into_vec();
    let at = |b: &[u8], v: u16| {
        let pat = v.to_le_bytes();
        b.windows(2).position(|x| x == pat).unwrap()
    };
    let m = at(&b, 0x3456) + 2;
    b.insert(m, 0);
    let x = at(&b, 0x2345);
    b.splice(x..x, [0, 0]);
    let e = at(&b, 0x1234);
    b.splice(e..e, [0, 0]);
    b
}

/// `src` written today and read back as format `version`.
fn read_as(src: &Render, version: u16, cgb: bool) -> Render {
    let bytes = if version < 36 {
        v35_layout(src)
    } else {
        let mut w = Writer::new();
        src.write_state(&mut w);
        w.into_vec()
    };
    let mut r = Reader::new(&bytes);
    r.set_version(version);
    let mut dst = Render::new();
    dst.read_state(&mut r, cgb).unwrap();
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
    let old = read_as(&saved(), 30, true);
    assert_eq!((old.obj_lo_at[3], old.obj_hi_at[3]), (99, 101));
}

#[test]
fn a_v30_tile_data_latch_takes_the_fresh_value() {
    let fresh = Render::new().sel_glitch_data;
    assert_ne!(fresh, 0xAB);
    assert_eq!(read_as(&saved(), 30, false).sel_glitch_data, fresh);
}

#[test]
fn v31_and_dmg_keep_the_stored_values() {
    for (version, cgb) in [(31, true), (30, false)] {
        let r = read_as(&saved(), version, cgb);
        assert_eq!(
            (r.obj_lo_at[3], r.obj_hi_at[3]),
            (100, 102),
            "v{version} cgb={cgb}"
        );
        if version >= 31 {
            assert_eq!(r.sel_glitch_data, 0xAB, "v{version}");
        }
    }
}
