// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The access locks of `access_lock.rs`, one test per lock: both sides of
//! each bracket, on the PPU dot the cited rung's access sees after its
//! M-cycle's ticks (`p - 2`, `p - 1` in double speed; on the LCD-on line
//! the dots since the enabling M-cycle started).

use super::*;

fn ppu(model: Model, ds: bool) -> Ppu {
    let mut ppu = Ppu::new(model);
    ppu.set_line_clock(LineClock::Derived);
    ppu.enabled = true;
    ppu.glitch_line = false;
    ppu.ds = ds;
    (ppu.line_render_done, ppu.render_finished) = (false, false);
    ppu
}

/// Put the PPU at `p` of line 2 (`p < 0`: the end of line 1, past its
/// mode 3).
fn at(ppu: &mut Ppu, p: i16) {
    let d = p - 2 + i16::from(ppu.ds);
    if d >= 0 {
        (ppu.line, ppu.dot, ppu.line_render_done) = (2, d as u16, false);
    } else {
        (ppu.line, ppu.dot, ppu.line_render_done) = (1, (LINE_DOTS as i16 + d) as u16, true);
    }
}

/// Mode 3 with the pixel pipe `left` dots from its end.
fn in_mode3(ppu: &mut Ppu, left: u8) {
    (ppu.line, ppu.dot, ppu.line_render_done) = (2, 250, false);
    ppu.set_pipe_left(left);
}

#[test]
fn oam_locks_in_p_1_2_and_double_speed_writes_a_dot_earlier() {
    // oam_access/preread_{1,2}, preread_lcdoffset1_{1,2}; prewrite_{1,2}
    // [cgb04c], prewrite_lcdoffset1_{1,2}.
    let mut c = ppu(Model::Cgb, false);
    for (p, locked) in [(-2, false), (1, false), (2, true), (5, true)] {
        at(&mut c, p);
        assert_eq!(c.oam_read_blocked(), locked, "read p = {p}");
        assert_eq!(c.oam_write_blocked(), locked, "write p = {p}");
    }
    // preread_ds_{1,2} (1, 3), preread_ds_lcdoffset1_{1,2} (0, 2);
    // prewrite_ds_{1,2} (-1, 1), prewrite_ds_lcdoffset1_{1,2} (0, 2).
    let mut c = ppu(Model::Cgb, true);
    for (p, read, write) in [
        (-1, false, false),
        (0, false, false),
        (1, false, true),
        (2, true, true),
        (3, true, true),
    ] {
        at(&mut c, p);
        assert_eq!(c.oam_read_blocked(), read, "read p = {p}");
        assert_eq!(c.oam_write_blocked(), write, "write p = {p}");
    }
    // age oam-read-cgbE: the double-speed read at p = 1 is locked.
    let mut e = ppu(Model::CgbE, true);
    at(&mut e, 1);
    assert!(e.oam_read_blocked());
    at(&mut e, 0);
    assert!(!e.oam_read_blocked());
}

#[test]
fn dmg_oam_writes_land_in_the_first_and_the_scan_end_cycle() {
    // oam_access/prewrite_{1,2,3}, midwrite_{1,2,3} [dmg08].
    let mut d = ppu(Model::Dmg, false);
    for (dot, locked) in [(0, false), (4, true), (76, true), (80, false), (84, true)] {
        (d.line, d.dot) = (2, dot);
        assert_eq!(d.oam_write_blocked(), locked, "dot {dot}");
    }
    let mut c = ppu(Model::Cgb, false);
    (c.line, c.dot) = (2, 80);
    assert!(c.oam_write_blocked());
}

#[test]
fn vram_locks_at_the_mode_3_start() {
    // vram_m3/preread_lcdoffset2_{1,2} (84, 88), preread_lcdoffset1_{1,2}
    // (81, 85); the prewrite twins.
    let mut c = ppu(Model::Cgb, false);
    for (p, locked) in [(81, false), (84, false), (85, true), (88, true)] {
        at(&mut c, p);
        assert_eq!(c.vram_read_blocked(), locked, "read p = {p}");
        assert_eq!(c.vram_write_blocked(), locked, "write p = {p}");
    }
    // preread_ds_{1,2} (81, 83), preread_ds_lcdoffset1_{1,2} (82, 84).
    let mut c = ppu(Model::Cgb, true);
    for (p, locked) in [(81, false), (82, false), (83, true), (84, true)] {
        at(&mut c, p);
        assert_eq!(c.vram_read_blocked(), locked, "read p = {p}");
        assert_eq!(c.vram_write_blocked(), locked, "write p = {p}");
    }
    // preread_{1,2} [dmg08] (78, 82); vramw_m3start_{1,2} (82, 86).
    let mut d = ppu(Model::Dmg, false);
    for (p, read, write) in [(78, false, false), (82, true, false), (86, true, true)] {
        at(&mut d, p);
        assert_eq!(d.vram_read_blocked(), read, "read p = {p}");
        assert_eq!(d.vram_write_blocked(), write, "write p = {p}");
    }
}

#[test]
fn the_locks_release_with_the_mode_0_reading() {
    // oam_access/postread_{1,2}, vram_m3/postread_{1,2}: three dots before
    // the pipe ends; postread_ds_{1,2}: two.
    for (ds, open_at) in [(false, 3), (true, 2)] {
        let mut c = ppu(Model::Cgb, ds);
        in_mode3(&mut c, open_at + 1);
        assert!(c.oam_read_blocked() && c.oam_write_blocked());
        assert!(c.vram_read_blocked() && c.vram_write_blocked());
        in_mode3(&mut c, open_at);
        assert!(!c.oam_read_blocked() && !c.oam_write_blocked());
        assert!(!c.vram_read_blocked() && !c.vram_write_blocked());
        assert_eq!(c.derived_stat().map(|s| s & 3), Some(0));
    }
    // age oam-read-cgbE: single-speed reads a dot later, nothing else.
    let mut e = ppu(Model::CgbE, false);
    in_mode3(&mut e, 3);
    assert!(e.oam_read_blocked());
    assert!(!e.oam_write_blocked() && !e.vram_read_blocked());
    in_mode3(&mut e, 2);
    assert!(!e.oam_read_blocked());
    let mut e = ppu(Model::CgbE, true);
    in_mode3(&mut e, 2);
    assert!(!e.oam_read_blocked());
}

#[test]
fn lcd_on_line_locks() {
    let on = |model, ds, dot| {
        let mut p = ppu(model, ds);
        (p.glitch_line, p.line, p.dot) = (true, 0, dot);
        p
    };
    // enable_display_ly0_oambusy_read{,_ds}_{1,2}; ly0_late_oamw{,_ds}_{1,2}.
    for ds in [false, true] {
        assert!(!on(Model::Cgb, ds, 76).oam_write_blocked());
        assert!(on(Model::Cgb, ds, 78).oam_write_blocked());
        assert!(!on(Model::Cgb, ds, 78).oam_read_blocked());
        assert!(on(Model::Cgb, ds, 80).oam_read_blocked());
    }
    // ly0_late_vram{r,w}_{1,2,3}: 76 open, 80 open on CGB only, 84 locked;
    // ly0_late_vramr_ds_{1,2}: 78 open, 80 locked.
    for (model, dot, locked) in [
        (Model::Dmg, 76, false),
        (Model::Dmg, 80, true),
        (Model::Cgb, 80, false),
        (Model::Cgb, 84, true),
    ] {
        assert_eq!(on(model, false, dot).vram_read_blocked(), locked);
        assert_eq!(on(model, false, dot).vram_write_blocked(), locked);
    }
    assert!(!on(Model::Cgb, true, 78).vram_read_blocked());
    assert!(on(Model::Cgb, true, 80).vram_read_blocked());
    // ly0_late_cgbp{r,w}_{1,2}: 80 open, 84 locked; ..._ds_{1,2}: 80, 82.
    assert!(!on(Model::Cgb, false, 80).pal_ram_blocked());
    assert!(on(Model::Cgb, false, 84).pal_ram_blocked());
    assert!(!on(Model::Cgb, true, 80).pal_ram_blocked());
    assert!(on(Model::Cgb, true, 82).pal_ram_blocked());
}

#[test]
fn palettes_lock_a_dot_after_vram_and_open_past_the_pipe() {
    // cgbpal_m3/cgbpal_read_m3start_{1,2} (82, 86), ..._lcdoffset1_{1,2}
    // (85, 89).
    let mut c = ppu(Model::Cgb, false);
    for (p, locked) in [(82, false), (85, false), (86, true), (89, true)] {
        at(&mut c, p);
        assert_eq!(c.pal_ram_blocked(), locked, "p = {p}");
    }
    // cgbpal_m3end*: the dot after the pipe's last; in double speed
    // (cgbpal_m3end*_ds_*) the last itself.
    for (ds, after) in [(false, 1), (true, 0)] {
        let mut c = ppu(Model::Cgb, ds);
        (c.line, c.dot, c.render_finished, c.pal_open_dot) = (2, 256, true, 256);
        assert_eq!(c.pal_ram_blocked(), after == 1);
        c.dot = 256 + after;
        assert!(!c.pal_ram_blocked());
    }
}

#[test]
fn the_legacy_clock_keeps_its_own_locks() {
    let mut c = ppu(Model::Cgb, false);
    c.set_line_clock(LineClock::Legacy);
    // The legacy single-speed write lock starts at dot 84.
    (c.line, c.dot) = (2, 83);
    assert!(!c.vram_write_blocked());
    c.set_line_clock(LineClock::Derived);
    assert!(c.vram_write_blocked());
}
