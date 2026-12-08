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

/// Where the current block of [`double_speed_cgb`] first changes once `edit`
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

/// The stream versions whose window bytes these tests place: v36 (the
/// pipeline's fields still inside the render block) and v40 (the pipeline's
/// portion closing it).
const EARLIER: [u16; 2] = [36, 40];

/// `ppu`'s render block as `version` wrote it, the earlier window bytes
/// `render` at their three places (after `fetch_x`, after `sp_fifo` and
/// after the prefill position) and `scx_write_dot` left to them. Up to v37
/// the pipeline's fields sit inside the block (zeroed, the fine scroll's
/// lock flag kept) with the prefill position between the last two places;
/// from v38 its portion closes the block.
fn earlier_render(ppu: &Ppu, version: u16, render: [&[u8]; 3]) -> Vec<u8> {
    let mut w = Writer::new();
    ppu.render.write_state(&mut w);
    let now = w.into_vec();
    let mut w = Writer::new();
    ppu.render.write_pipeline_state(&mut w);
    let portion = w.into_vec();
    // Without the portion and the two `scx_write_dot` bytes before it.
    let fields = &now[..now.len() - portion.len() - 2];
    let interleaved = version <= 37;
    let mut out = fields[..7].to_vec(); // `active` to `pos_dot`
    if interleaved {
        out.extend([0, u8::from(ppu.fine_scroll_locked()), 0, 0]);
    }
    out.extend(&fields[7..17]); // `stall` to `fetch_x`
    out.extend(render[0]);
    out.extend(&fields[17..22]); // `first_discard` to `t_hi`
    if interleaved {
        out.extend([0; 3]);
    }
    out.extend(&fields[22..76]); // `sel_glitch_data` to `fetched`
    if interleaved {
        out.extend([0; 52]);
    }
    out.extend(&fields[76..]); // `penalty_tiles`, `sp_fifo`
    out.extend(render[1]);
    if interleaved {
        out.push(0);
    }
    out.extend(render[2]);
    if !interleaved {
        out.extend(portion);
    }
    out
}

/// `ppu`'s block as `version` wrote it: the current block with the window
/// block taken out and the earlier bytes put in at their five places, below
/// v40 the retired bytes after `pending_if`, the STAT line and (below v39)
/// `render_finished` put back, and below v42 the earlier STAT engine's mode
/// byte after the enables and their write slot.
fn earlier_block(
    ppu: &Ppu,
    version: u16,
    head: [u8; 4],
    tail: [u8; 2],
    render: [&[u8]; 3],
) -> Vec<u8> {
    let now = block(ppu);
    let window = offset_of(|p| p.pal_open_dot = 0xA5A5) + 2;
    let mut w = Writer::new();
    ppu.window.write_state(&mut w);
    let ds = window + w.into_vec().len();
    let start = offset_of(|p| p.render.active = true);
    let mut w = Writer::new();
    ppu.render.write_state(&mut w);
    let end = start + w.into_vec().len();
    let mut out = now[..window].to_vec();
    out.extend(head);
    out.push(now[ds]);
    out.extend(tail);
    out.extend(&now[ds + 1..start]);
    out.extend(earlier_render(ppu, version, render));
    out.extend(&now[end..]);
    if version < 39 {
        out.insert(offset_of(|p| p.render_finished = false) + 1, 0);
    }
    if version < 40 {
        // The STAT line's three bytes end two past the LYC register's.
        out.insert(offset_of(|p| p.set_lyc_latch(true)) + 2, 0);
        out.insert(offset_of(|p| p.pending_if = 0xA5) + 1, 0);
    }
    if version < 42 {
        out.insert(offset_of(|p| p.set_stat_enables(0xA5)) + 2, 0);
    }
    out
}

fn load_earlier(model: Model, block: &[u8], version: u16) -> Ppu {
    let mut p = Ppu::new(model);
    let mut r = Reader::new(block);
    r.set_version(version);
    p.read_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "v{version}: the whole block is read");
    p
}

/// A v36 state saved in mode 3 inside a window: the render block's window
/// bytes (fetch on, started on this line at line dot 190) and the output
/// position give window mode, the start and the pixel counter. Oracle v36
/// states of a WX 100 line (`fix_probes.py`, save sweep) load into the run
/// this machine takes to the same instant. v40 holds the same bytes.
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
    p.lock_fine_scroll();
    for version in EARLIER {
        let block = earlier_block(
            &p,
            version,
            [1, 0, 0, 0],
            [108, 0],
            [
                &[1, 0],
                &[1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                &[190, 0, 0, 0],
            ],
        );
        let q = load_earlier(Model::Cgb, &block, version);
        let w = &q.window;
        assert!(w.active && w.fetching && w.started && !w.restarting);
        assert_eq!((w.start_m3, w.start_lx, w.grid), (106, 93, -93));
        assert_eq!((w.h, w.row), (118, 108));
        assert!(w.sample.is_some_and(|s| s.h == 117 && s.wx == 100));
    }
}

/// A v36 DMG state on a line whose WX = 166 request the previous line held
/// (tail byte 1), saved before mode 3: this machine has already set window
/// mode at the line start and stepped the row; the earlier stream steps it
/// when the pixel transfer begins. v40 holds the same bytes.
#[test]
fn a_v36_held_wx166_request_sets_window_mode_from_the_line_start() {
    let mut p = Ppu::new(Model::Dmg);
    p.line = 118;
    p.dot = 32;
    p.render_finished = false; // cleared by the line start
    p.eff.render_lcdc = 0xF1;
    for version in EARLIER {
        let block = earlier_block(
            &p,
            version,
            [1, 0, 0, 0],
            [117, 1],
            [&[0, 0], &[0; 12], &[0; 4]],
        );
        let q = load_earlier(Model::Dmg, &block, version);
        let w = &q.window;
        assert!(w.request && w.request_before && w.active);
        assert_eq!(w.row, 118);
    }
}

/// A v36 block: four head bytes after `pal_open_dot` (latch, dot), `ds`,
/// then the two tail bytes (row); in the render block, two bytes after
/// `fetch_x`, twelve before `prefill_pos` and four after it (v38-v40: the
/// same bytes, no prefill position between the last two places). Its `ds`
/// loads, and the latch, its dot and the row carry over.
#[test]
fn a_v36_block_keeps_ds_between_the_window_head_and_tail() {
    let p = double_speed_cgb();
    let now = block(&p);
    let window = offset_of(|p| p.pal_open_dot = 0xA5A5) + 2;
    let mut w = Writer::new();
    p.window.write_state(&mut w);
    assert_eq!(
        now[window + w.into_vec().len()],
        1,
        "the current `ds` follows the window block"
    );
    for version in EARLIER {
        let block = earlier_block(
            &p,
            version,
            [1, 0x34, 0x12, 0],
            [0x5A, 0],
            [&[0; 2], &[0; 12], &[0; 4]],
        );
        let q = load_earlier(Model::Cgb, &block, version);
        assert!(q.ds, "v{version}: `ds` sits between the head and the tail");
        assert!(q.window.y_latch);
        assert_eq!(q.window.y_latch_dot, 0x1234);
        assert_eq!(q.window.row, 0x5A);
    }
}
