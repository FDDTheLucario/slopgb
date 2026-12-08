// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The tile-data latch v31 re-meant, and the layouts up to v40: up to v37 the
//! pipeline's fields at three places inside the block and one byte between
//! the earlier window machine's last two places (from v38 they follow the
//! block as one portion), and up to v40 those window bytes, `scx_write_dot`
//! among them (from v41 it alone follows `sp_fifo`).

use super::*;

/// Today's bytes rebuilt as the layout of `version` (25..=40):
/// `scx_write_dot` moved into the earlier window bytes (zeroed otherwise: two
/// after `fetch_x`, sixteen after `sp_fifo` up to v35 and twelve from v36,
/// then five or four) and, up to v37, the trailing pipeline portion moved
/// back inside the block (zeroed: four bytes after `pos_dot`, three after
/// `t_hi`, 52 after `fetched`, one before the last window bytes).
fn earlier_layout(src: &Render, version: u16) -> Vec<u8> {
    let mut w = Writer::new();
    src.write_state(&mut w);
    let now = w.into_vec();
    let mut w = Writer::new();
    src.write_pipeline_state(&mut w);
    let portion = w.into_vec();
    // Without the portion and the two `scx_write_dot` bytes before it.
    let fields = &now[..now.len() - portion.len() - 2];
    let interleaved = version <= 37;
    let (before, at, after) = if version >= 36 {
        (12, 9, 4)
    } else {
        (16, 13, 5)
    };
    let mut window = vec![0; before];
    window[at..at + 2].copy_from_slice(&src.scx_write_dot.to_le_bytes());
    let mut out = fields[..7].to_vec(); // `active` to `pos_dot`
    if interleaved {
        out.extend([0; 4]);
    }
    out.extend(&fields[7..17]); // `stall` to `fetch_x`
    out.extend([0; 2]);
    out.extend(&fields[17..22]); // `first_discard` to `t_hi`
    if interleaved {
        out.extend([0; 3]);
    }
    out.extend(&fields[22..76]); // `sel_glitch_data` to `fetched`
    if interleaved {
        out.extend([0; 52]);
    }
    out.extend(&fields[76..]); // `penalty_tiles`, `sp_fifo`
    out.extend(window);
    if interleaved {
        out.push(0);
    }
    out.extend(vec![0; after]);
    if !interleaved {
        out.extend(portion);
    }
    out
}

/// `src` written today and read back as format `version`.
fn read_as(src: &Render, version: u16, cgb: bool) -> Render {
    let bytes = if version <= 40 {
        earlier_layout(src, version)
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
    src.scx_write_dot = 0x2345;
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

/// Every layout from v25 to today reads the whole block and keeps the SCX
/// write dot, inside the earlier window bytes up to v40.
#[test]
fn the_interleaved_layouts_read_whole() {
    for version in [25, 30, 35, 36, 37, 38, 40, 41] {
        let got = read_as(&saved(), version, true);
        assert_eq!(got.scx_write_dot, 0x2345, "v{version}");
    }
}
