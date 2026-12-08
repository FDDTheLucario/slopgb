// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The earlier streams' window bytes.

use super::*;

/// A CGB PPU at double speed, as the speed switch leaves it.
fn double_speed_cgb() -> Ppu {
    let mut p = Ppu::new(Model::Cgb);
    p.ds = true;
    p
}

fn block(p: &Ppu) -> Vec<u8> {
    let mut w = Writer::new();
    p.write_state(&mut w);
    w.into_vec()
}

/// Where the v38 block of [`double_speed_cgb`] first changes once `edit`
/// runs: the offset of the field `edit` sets.
fn offset_of(edit: impl Fn(&mut Ppu)) -> usize {
    let base = block(&double_speed_cgb());
    let mut p = double_speed_cgb();
    edit(&mut p);
    let edited = block(&p);
    (0..base.len())
        .find(|&i| base[i] != edited[i])
        .expect("the field is written")
}

/// A v36 block: four head bytes after `pal_open_dot` (latch, dot), `ds`,
/// then the two tail bytes (row); in the render block, two bytes after
/// `fetch_x`, twelve before `prefill_pos` and four after it. Its `ds` loads,
/// and the latch, its dot and the row carry over.
#[test]
fn a_v36_block_keeps_ds_between_the_window_head_and_tail() {
    let v38 = block(&double_speed_cgb());
    let window = offset_of(|p| p.pal_open_dot = 0xA5A5) + 2;
    let mut w = Writer::new();
    double_speed_cgb().window.write_state(&mut w);
    let ds = window + w.into_vec().len();
    assert_eq!(v38[ds], 1, "the v38 `ds` follows the window block");
    let fetch_x = offset_of(|p| p.render.fetch_x = 0xA5);
    let prefill = offset_of(|p| p.render.prefill_pos = 0xA5);

    let mut v36 = v38[..window].to_vec();
    v36.extend([1, 0x34, 0x12, 0]);
    v36.push(1);
    v36.extend([0x5A, 0]);
    v36.extend(&v38[ds + 1..=fetch_x]);
    v36.extend([0; 2]);
    v36.extend(&v38[fetch_x + 1..prefill]);
    v36.extend([0; 12]);
    v36.push(v38[prefill]);
    v36.extend([0; 4]);
    v36.extend(&v38[prefill + 1..]);

    let mut p = Ppu::new(Model::Cgb);
    let mut r = Reader::new(&v36);
    r.set_version(36);
    p.read_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "the whole block is read");
    assert!(p.ds, "`ds` sits between the head and the tail");
    assert!(p.window.y_latch);
    assert_eq!(p.window.y_latch_dot, 0x1234);
    assert_eq!(p.window.row, 0x5A);
}
