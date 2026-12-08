// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The tile-data latch v31 re-meant, and the layouts up to v37: the
//! pipeline's fields at three places inside the block and one byte before
//! `wx_match_dot` (from v38 they follow the block as one portion), and up to
//! v35 three retired window slots.

use super::*;

/// Today's bytes rebuilt as the layout of `version` (25..=37): the trailing
/// pipeline portion moved back inside the block (zeroed: four bytes after
/// `pos_dot`, three after `t_hi`, 52 after `fetched`, one before
/// `wx_match_dot`) and, before v36, the three retired slots put back (two
/// u16s ahead of `win_reenable_dot` and `wx_write_dot`, a byte after
/// `wx_match_dot`). The window fields are found by the sentinel values
/// [`saved`] puts in them.
fn interleaved_layout(src: &Render, version: u16) -> Vec<u8> {
    let mut w = Writer::new();
    src.write_state(&mut w);
    let mut b = w.into_vec();
    let mut portion = Writer::new();
    src.write_pipeline_state(&mut portion);
    b.truncate(b.len() - portion.into_vec().len());
    let at = |b: &[u8], v: u16| {
        let pat = v.to_le_bytes();
        b.windows(2).position(|x| x == pat).unwrap()
    };
    let m = at(&b, 0x3456);
    if version < 36 {
        b.insert(m + 2, 0);
    }
    b.insert(m, 0);
    if version < 36 {
        let x = at(&b, 0x2345);
        b.splice(x..x, [0, 0]);
        let e = at(&b, 0x1234);
        b.splice(e..e, [0, 0]);
    }
    // `fetched` ends at 78: seven bytes to `pos_dot`'s end, seventeen more to
    // `t_hi`'s, then the tile-data latch, ten sprites, `n_sprites` and
    // `fetched`.
    b.splice(78..78, [0; 52]);
    b.splice(24..24, [0; 3]);
    b.splice(7..7, [0; 4]);
    b
}

/// `src` written today and read back as format `version`.
fn read_as(src: &Render, version: u16, cgb: bool) -> Render {
    let bytes = if version <= 37 {
        interleaved_layout(src, version)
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
    src.sel_glitch_data = 0xAB;
    (src.win_reenable_dot, src.wx_write_dot, src.wx_match_dot) = (0x1234, 0x2345, 0x3456);
    src
}

#[test]
fn a_v30_tile_data_latch_takes_the_fresh_value() {
    let fresh = Render::new().sel_glitch_data;
    assert_ne!(fresh, 0xAB);
    assert_eq!(read_as(&saved(), 30, false).sel_glitch_data, fresh);
}

#[test]
fn v31_keeps_the_stored_tile_data_latch() {
    assert_eq!(read_as(&saved(), 31, true).sel_glitch_data, 0xAB);
}

/// Every layout from v25 to today reads the whole block and keeps the
/// fields outside the pipeline's.
#[test]
fn the_interleaved_layouts_read_whole() {
    for version in [25, 30, 35, 36, 37, 38] {
        let got = read_as(&saved(), version, true);
        assert_eq!(got.win_reenable_dot, 0x1234, "v{version}");
        assert_eq!(got.wx_write_dot, 0x2345, "v{version}");
        assert_eq!(got.wx_match_dot, 0x3456, "v{version}");
    }
}
