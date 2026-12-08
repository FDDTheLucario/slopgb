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

/// `ppu`'s block as v36 wrote it: the v38 block with the window block taken
/// out and the earlier bytes put in at their five places.
fn v36_block(ppu: &Ppu, head: [u8; 4], tail: [u8; 2], render: [&[u8]; 3]) -> Vec<u8> {
    let v38 = block(ppu);
    let window = offset_of(|p| p.pal_open_dot = 0xA5A5) + 2;
    let mut w = Writer::new();
    ppu.window.write_state(&mut w);
    let ds = window + w.into_vec().len();
    let fetch_x = offset_of(|p| p.render.fetch_x = 0xA5);
    let prefill = offset_of(|p| p.render.prefill_pos = 0xA5);
    let mut v36 = v38[..window].to_vec();
    v36.extend(head);
    v36.push(v38[ds]);
    v36.extend(tail);
    v36.extend(&v38[ds + 1..=fetch_x]);
    v36.extend(render[0]);
    v36.extend(&v38[fetch_x + 1..prefill]);
    v36.extend(render[1]);
    v36.push(v38[prefill]);
    v36.extend(render[2]);
    v36.extend(&v38[prefill + 1..]);
    v36
}

fn load_v36(model: Model, block: &[u8]) -> Ppu {
    let mut p = Ppu::new(model);
    let mut r = Reader::new(block);
    r.set_version(36);
    p.read_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "the whole block is read");
    p
}

/// A v36 state saved in mode 3 inside a window: the render block's window
/// bytes (fetch on, started on this line at line dot 190) and the output
/// position give window mode, the start and the pixel counter. Oracle v36
/// states of a WX 100 line (`fix_probes.py`, save sweep) load into the run
/// this machine takes to the same instant.
#[test]
fn a_v36_mode3_window_state_keeps_the_window_drawing() {
    let mut p = double_speed_cgb();
    p.ds = false;
    p.line = 108;
    p.dot = 212;
    p.eff.wx = 100;
    p.eff.render_lcdc = 0xF1;
    p.render.active = true;
    p.render.lx = 110;
    p.render.mode3_dot = 128;
    p.render.pos_dot = 128;
    p.render.hunt_done = true;
    let v36 = v36_block(
        &p,
        [1, 0, 0, 0],
        [108, 0],
        [
            &[1, 0],
            &[1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            &[190, 0, 0, 0],
        ],
    );
    let q = load_v36(Model::Cgb, &v36);
    let w = &q.window;
    assert!(w.active && w.fetching && w.started && !w.restarting);
    assert_eq!((w.start_m3, w.start_lx, w.grid), (106, 93, -93));
    assert_eq!((w.h, w.row), (118, 108));
    assert!(w.sample.is_some_and(|s| s.h == 117 && s.wx == 100));
}

/// A v36 DMG state on a line whose WX = 166 request the previous line held
/// (tail byte 1), saved before mode 3: this machine has already set window
/// mode at the line start and stepped the row; the earlier stream steps it
/// when the pixel transfer begins.
#[test]
fn a_v36_held_wx166_request_sets_window_mode_from_the_line_start() {
    let mut p = Ppu::new(Model::Dmg);
    p.line = 118;
    p.dot = 32;
    p.render_finished = false; // cleared by the line start
    p.eff.render_lcdc = 0xF1;
    let v36 = v36_block(&p, [1, 0, 0, 0], [117, 1], [&[0, 0], &[0; 12], &[0; 4]]);
    let q = load_v36(Model::Dmg, &v36);
    let w = &q.window;
    assert!(w.request && w.request_before && w.active);
    assert_eq!(w.row, 118);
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
