// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The mode-3 exit of object and window lines under the derived line clock
//! (docs/hardware-state/line-start-timeline.md, "Mode-3 exit on object and
//! window lines"): FF41 reads the pixel pipe at one instant on every line,
//! and the line lengths that instant exposes.

use super::*;
use crate::debug::LineClock;

const LINE: u8 = 3;

fn on(model: Model, lcdc: u8, clock: LineClock, ds: bool) -> Ppu {
    let mut p = if model == Model::Cgb {
        cgb_on(lcdc)
    } else {
        dmg_on(lcdc)
    };
    p.set_line_clock(clock);
    p.ds = ds;
    p
}

/// Objects on `LINE` at the given OAM X positions.
fn objects(p: &mut Ppu, xs: &[u8]) {
    for (i, &x) in xs.iter().enumerate() {
        sprite(p, i as u8, LINE + 16, x, 0, 0);
    }
}

/// A window from the top of the frame at `wx`.
fn window(p: &mut Ppu, wx: u8) {
    p.write(0xFF4A, 0);
    p.write(0xFF4B, wx);
}

/// Run `LINE`'s mode 3 out: the first dot FF41 reads mode 0 and the dot the
/// last pixel leaves the pipe.
fn exit_and_pipe_end(p: &mut Ppu) -> (u16, u16) {
    let (exit, end) = run_out(p);
    (exit.expect("mode 0 read before the pipe ended"), end)
}

fn run_out(p: &mut Ppu) -> (Option<u16>, u16) {
    if p.line != LINE || p.dot < 84 {
        run_to(p, LINE, 84);
    }
    let mut exit = None;
    loop {
        p.tick();
        if exit.is_none() && p.derived_stat().is_some_and(|s| s & 3 == 0) {
            exit = Some(p.dot);
        }
        if !p.render.active && p.line_render_done {
            return (exit, p.dot);
        }
        assert!(p.line == LINE, "mode 3 never finished");
    }
}

fn pipe_end(p: &mut Ppu) -> u16 {
    run_out(p).1
}

/// One double-speed write M-cycle sampled at `p` of `LINE`.
fn ds_write(ppu: &mut Ppu, p: u16, addr: u16, value: u8) {
    run_to(ppu, LINE, p - 3);
    let dots = ppu.stage_write_dots(addr, true);
    ppu.stage_write(addr, value, dots);
    for _ in 0..4 {
        ppu.tick_half();
    }
    ppu.write(addr, value);
}

/// FF41 reads mode 0 from three dots before the pixel pipe ends, two in
/// double speed, on a bare line and on lines objects, a window or both
/// lengthen (gambatte `sprites/{1,4,8,10}spritesPrLine_m3stat{,_ds}_{1,2}`,
/// `window/m2int_wx{03,07}_scx5_m3stat_{1,2}`,
/// `sprites/space/10spritesPrLine_wx{0..7}_m3stat_ds_{1,2}`).
#[test]
fn mode3_exit_reads_at_one_instant_on_every_line() {
    for (model, ds) in [(Model::Dmg, false), (Model::Cgb, false), (Model::Cgb, true)] {
        let lead = 3 - u16::from(ds);
        let mut bare = on(model, 0x91, LineClock::Derived, ds);
        let (exit, end) = exit_and_pipe_end(&mut bare);
        assert_eq!(exit, end - lead, "{model:?} ds={ds}: bare line");

        let mut objs = on(model, 0x93, LineClock::Derived, ds);
        objects(&mut objs, &[20, 41, 90]);
        let (exit, obj_end) = exit_and_pipe_end(&mut objs);
        assert!(obj_end > end + 18, "three objects lengthen the line");
        assert_eq!(exit, obj_end - lead, "{model:?} ds={ds}: object line");

        let mut win = on(model, 0xB1, LineClock::Derived, ds);
        window(&mut win, 47);
        let (exit, win_end) = exit_and_pipe_end(&mut win);
        assert_eq!(win_end, end + 6, "a window start costs six dots");
        assert_eq!(exit, win_end - lead, "{model:?} ds={ds}: window line");

        let mut both = on(model, 0xB3, LineClock::Derived, ds);
        window(&mut both, 47);
        objects(&mut both, &[20, 90]);
        let (exit, both_end) = exit_and_pipe_end(&mut both);
        assert_eq!(exit, both_end - lead, "{model:?} ds={ds}: both");
    }
}

/// `sprites/space/1pos8_8pos9_wx08_m3stat_ds_{1,2}` against
/// `9pos8_wx08_m3stat_ds_{1,2}` [cgb04c]: with a WX 8 window starting on
/// pixel 1, eight objects moved from pixel 0 to pixel 1 wait out the
/// restarted fetcher's whole tile.
#[test]
fn object_on_a_window_first_pixel_pays_the_window_grid_alignment() {
    let end = |clock, xs: &[u8]| {
        let mut p = on(Model::Cgb, 0xB3, clock, true);
        window(&mut p, 8);
        objects(&mut p, xs);
        pipe_end(&mut p)
    };
    let nine_on_0 = [8u8; 9];
    let one_and_eight = [8u8, 9, 9, 9, 9, 9, 9, 9, 9];
    assert_eq!(
        end(LineClock::Derived, &one_and_eight),
        end(LineClock::Derived, &nine_on_0) + 5
    );
    assert_eq!(
        end(LineClock::Legacy, &one_and_eight),
        end(LineClock::Legacy, &nine_on_0)
    );
}

/// `window/m2int_wxA6_scx{2,3}_m3stat_{1,2}` [dmg08]: a DMG WX 166 line
/// ends where a bare line does; `m2int_wxA6_spxA7_m3stat_{1,2}` [dmg08]: an
/// object on pixel 159 adds its six dots and no alignment.
#[test]
fn dmg_wx166_line_is_a_bare_line() {
    for scx in [0u8, 2, 3, 5] {
        let mut bare = on(Model::Dmg, 0x91, LineClock::Derived, false);
        bare.write(0xFF43, scx);
        let mut win = on(Model::Dmg, 0xB1, LineClock::Derived, false);
        win.write(0xFF43, scx);
        window(&mut win, 166);
        assert_eq!(pipe_end(&mut win), pipe_end(&mut bare), "SCX {scx}");
    }
    let mut bare = on(Model::Dmg, 0x91, LineClock::Derived, false);
    let mut obj = on(Model::Dmg, 0xB3, LineClock::Derived, false);
    window(&mut obj, 166);
    objects(&mut obj, &[167]);
    assert_eq!(pipe_end(&mut obj), pipe_end(&mut bare) + 6);
}

/// `sprites/space/10spritesPrLine_late_scx4_ds_{1,2}` [cgb04c]: SCX 4
/// written ahead of the fine-scroll latch is the line's fine scroll and its
/// object alignment; written past it, it changes neither.
#[test]
fn object_alignment_follows_the_latched_fine_scroll() {
    let xs: Vec<u8> = (0..10).map(|i| 8 + 8 * i).collect();
    let line = |scx: u8, write: Option<u16>| {
        let mut p = on(Model::Cgb, 0x93, LineClock::Derived, true);
        p.write(0xFF43, scx);
        objects(&mut p, &xs);
        if let Some(at) = write {
            ds_write(&mut p, at, 0xFF43, 4);
        }
        pipe_end(&mut p)
    };
    let (scx0, scx4) = (line(0, None), line(4, None));
    assert_eq!(scx0, scx4 + 36, "alignment 5 against 1, less the scroll");
    let ends: Vec<u16> = (79..=95).step_by(2).map(|at| line(0, Some(at))).collect();
    let late = ends
        .iter()
        .position(|&e| e == scx0)
        .expect("a write past the latch");
    assert!(
        late > 0 && ends[..late].iter().all(|&e| e == scx4),
        "{ends:?}"
    );
    assert!(ends[late..].iter().all(|&e| e == scx0), "{ends:?}");
}

/// `window/late_reenable_ds_{1,2}` and `late_reenable_scx5_ds_{1,2}`
/// [cgb04c]: LCDC.5 set again by `p = 94 + SCX` starts the WX 7 window.
#[test]
fn ds_window_reenable_deadline_moves_with_the_fine_scroll() {
    for (scx, p_w, starts) in [
        (0u8, 93u16, true),
        (0, 95, false),
        (5, 99, true),
        (5, 101, false),
    ] {
        let mut bare = on(Model::Cgb, 0x91, LineClock::Derived, true);
        bare.write(0xFF43, scx);
        let bare_end = pipe_end(&mut bare);
        let mut p = on(Model::Cgb, 0xB1, LineClock::Derived, true);
        p.write(0xFF43, scx);
        window(&mut p, 7);
        ds_write(&mut p, 61, 0xFF40, 0x91);
        ds_write(&mut p, p_w, 0xFF40, 0xB1);
        let want = bare_end + if starts { 6 } else { 0 };
        assert_eq!(pipe_end(&mut p), want, "SCX {scx}, re-enable at p={p_w}");
    }
}

/// `window/late_disable_early_scx03_wx{0f,10,11,12}_{1,2}` [cgb04c]: an
/// LCDC.5 clear stops the window if it lands four dots ahead of the WX
/// match; over the next three dots the start is already decided and the
/// line runs longer than a bare one; from the match on the window draws.
#[test]
fn cgb_window_disable_inside_the_decided_start_lengthens_the_line() {
    let mut bare = on(Model::Cgb, 0x91, LineClock::Derived, false);
    bare.write(0xFF43, 3);
    let bare_end = pipe_end(&mut bare);
    let ends: Vec<u16> = (92..112)
        .map(|start| {
            let mut p = on(Model::Cgb, 0xB1, LineClock::Derived, false);
            p.write(0xFF43, 3);
            window(&mut p, 16);
            run_to(&mut p, LINE, start);
            mcycle_write(&mut p, 0xFF40, 0x91);
            pipe_end(&mut p)
        })
        .collect();
    let decided = ends.iter().filter(|&&e| e == bare_end + 2).count();
    let first_long = ends
        .iter()
        .position(|&e| e != bare_end)
        .expect("a late clear");
    assert!(first_long > 0, "an early clear leaves the bare line");
    assert_eq!(decided, 3, "{ends:?} against bare {bare_end}");
    assert!(
        ends[first_long..first_long + 3]
            .iter()
            .all(|&e| e == bare_end + 2)
    );
}
