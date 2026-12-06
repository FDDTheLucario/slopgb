// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The CPU CGB E / AGB rows of `docs/hardware-state/line-start-timeline.md`
//! ("CGB E and the AGB"): where the later revisions' captures differ from
//! CPU CGB C's. `p` is the document's line clock; a single-speed sample at
//! `p` sees the PPU's dot `p - 2`.

use super::*;

const LATE: [Model; 2] = [Model::CgbE, Model::Agb];

fn derived(model: Model) -> Ppu {
    let mut ppu = Ppu::new(model);
    ppu.set_line_clock(LineClock::Derived);
    ppu.enabled = true;
    ppu.glitch_line = false;
    ppu
}

fn seek(ppu: &mut Ppu, line: u8, p: i16) {
    let d = p - 2;
    (ppu.line, ppu.dot) = if d >= 0 {
        (line, d as u16)
    } else {
        let prev = if line == 0 { 153 } else { line - 1 };
        (prev, (LINE_DOTS as i16 + d) as u16)
    };
}

fn ly_at(ppu: &mut Ppu, line: u8, p: i16) -> u8 {
    seek(ppu, line, p);
    ppu.derived_ly().expect("derived clock")
}

/// The FF41 LYC flag a sample at `p` reads with LYC = `lyc`.
fn flag_at(ppu: &mut Ppu, lyc: u8, line: u8, p: i16) -> bool {
    seek(ppu, line, p);
    ppu.lyc = lyc;
    ppu.derived_stat().expect("line-start dot") & 4 != 0
}

#[test]
fn cgb_e_and_agb_run_the_derived_clock() {
    for model in LATE {
        let ppu = derived(model);
        assert!(ppu.derived() && ppu.derived_cpu(), "{model:?}");
    }
}

#[test]
fn ly_changes_a_dot_later_than_on_cgb_c() {
    for model in LATE {
        let mut ppu = derived(model);
        // age lcd-align-ly-cgbE, two speed-switch round trips (p = 0): the
        // old LY where lcd-align-ly-cgbBC reads `old & new`.
        assert_eq!(ly_at(&mut ppu, 2, 0), 1, "{model:?}");
        // Three round trips (p = 1): `old & new`.
        assert_eq!(ly_at(&mut ppu, 2, 1), 1 & 2, "{model:?}");
        assert_eq!(ly_at(&mut ppu, 144, 1), 143 & 144, "{model:?}");
        // The aligned grid (age ly-cgbE, wilbertpol ly_lyc-C round 2).
        assert_eq!(ly_at(&mut ppu, 2, -2), 1, "{model:?}");
        assert_eq!(ly_at(&mut ppu, 2, 2), 2, "{model:?}");
    }
    // lcd-align-ly-cgbBC reads `old & new` at both.
    let mut c = derived(Model::Cgb);
    assert_eq!(ly_at(&mut c, 2, 0), 1 & 2);
    assert_eq!(ly_at(&mut c, 2, 1), 1 & 2);
}

#[test]
fn ly_reads_153_for_six_dots_from_the_later_change() {
    for model in LATE {
        let mut ppu = derived(model);
        // age ly-cgbE, wilbertpol ly_new_frame-C: 153 at p = 2 and 6, 0 at 10.
        assert_eq!(ly_at(&mut ppu, 153, 2), 153, "{model:?}");
        assert_eq!(ly_at(&mut ppu, 153, 6), 153, "{model:?}");
        assert_eq!(ly_at(&mut ppu, 153, 10), 0, "{model:?}");
        // age lcd-align-ly-cgbE, one round trip (p = 3 mod 4): 0 at p = 7.
        assert_eq!(ly_at(&mut ppu, 153, 7), 0, "{model:?}");
    }
    // age ly-dmgC-cgbBC: 0 at p = 6.
    let mut c = derived(Model::Cgb);
    assert_eq!(ly_at(&mut c, 153, 5), 153);
    assert_eq!(ly_at(&mut c, 153, 6), 0);
}

#[test]
fn the_previous_lines_lyc_flag_still_reads_at_p_2() {
    for model in LATE {
        let mut ppu = derived(model);
        // wilbertpol ly_lyc-C rounds 7, 8 (LYC=2, line 3: `C4` at p = 2,
        // `C2` at 6); ly_lyc_144-C rounds 7, 8; ly_lyc_0-C rounds 11, 12.
        for (lyc, line) in [(2, 3), (144, 145), (0, 1)] {
            assert!(flag_at(&mut ppu, lyc, line, 2), "{model:?} line {line}");
            assert!(!flag_at(&mut ppu, lyc, line, 6), "{model:?} line {line}");
        }
    }
    // lycint_lycflag_4, lcd_offset/offset3_lyc8fint_m1stat_1: clear on C.
    let mut c = derived(Model::Cgb);
    assert!(flag_at(&mut c, 2, 3, 1));
    assert!(!flag_at(&mut c, 2, 3, 2));
}

#[test]
fn line_153s_lyc_flag_reads_153_to_p_10() {
    for model in LATE {
        let mut ppu = derived(model);
        // wilbertpol ly_lyc_153-C rounds 4, 7, 8: `C5` at p = 6 and 10,
        // `C1` at 14.
        assert!(flag_at(&mut ppu, 153, 153, 6), "{model:?}");
        assert!(flag_at(&mut ppu, 153, 153, 10), "{model:?}");
        assert!(!flag_at(&mut ppu, 153, 153, 14), "{model:?}");
        // ly_lyc_0-C rounds 3, 4: LYC=0 clear at p = 10, set at 14.
        assert!(!flag_at(&mut ppu, 0, 153, 10), "{model:?}");
        assert!(flag_at(&mut ppu, 0, 153, 14), "{model:?}");
    }
    // ly0/lycint152_lyc153flag_3: clear at p = 10 on C.
    let mut c = derived(Model::Cgb);
    assert!(!flag_at(&mut c, 153, 153, 10));
}

#[test]
fn line_0_reads_mode_0_before_mode_2_on_single_speed_cgb_c_only() {
    let mode_at = |ppu: &mut Ppu, p| {
        seek(ppu, 0, p);
        ppu.derived_stat().expect("line-start dot") & 3
    };
    // age stat-mode-dmgC-cgbBC, stat-mode-ncmBC (`80` at p = 2, `82` at 6);
    // ly0/lycint152_ly0stat_{1,2,3} (-2: mode 1, 2: mode 0, 6: mode 2);
    // offset1_lyc99int_m2stat_count_1 (1: mode 1), offset3_..._2 (3: mode 2).
    for model in [Model::Dmg, Model::Cgb] {
        let mut ppu = derived(model);
        let read: Vec<u8> = [-2, 1, 2, 3, 6]
            .into_iter()
            .map(|p| mode_at(&mut ppu, p))
            .collect();
        assert_eq!(read, [1, 1, 0, 2, 2], "{model:?}");
    }
    // age stat-mode-cgbE, stat-mode-ncmE (`81` at p = 2); wilbertpol
    // ly00_mode1_2-C.
    for model in LATE {
        let mut ppu = derived(model);
        assert_eq!(mode_at(&mut ppu, 2), 1, "{model:?}");
        assert_eq!(mode_at(&mut ppu, 3), 2, "{model:?}");
    }
    // Double speed (dot `p - 1`): lycint152_ly0stat_ds_{2,3} read mode 1 at
    // p = 1 and mode 2 at 3; offset1_lyc99int_m2stat_count_ds_{1,2} mode 1
    // at 0 and mode 2 at 2.
    let mut ds = derived(Model::Cgb);
    ds.ds = true;
    for (line, dot, mode) in [(153, 455, 1), (0, 0, 1), (0, 1, 2), (0, 2, 2)] {
        (ds.line, ds.dot) = (line, dot);
        assert_eq!(ds.derived_stat().unwrap() & 3, mode, "{line}:{dot}");
    }
}

#[test]
fn double_speed_reads_are_the_same_on_every_cgb() {
    // age ly-cgbE and lcd-align-ly-cgbE share their double-speed rows with
    // the `-cgbBC` builds.
    let mut c = derived(Model::Cgb);
    c.ds = true;
    for model in LATE {
        let mut ppu = derived(model);
        ppu.ds = true;
        for line in [0, 1, 143, 144, 153] {
            for dot in (0..16).chain(450..LINE_DOTS) {
                (ppu.line, ppu.dot, ppu.lyc) = (line, dot, line);
                (c.line, c.dot, c.lyc) = (line, dot, line);
                assert_eq!(ppu.derived_ly(), c.derived_ly(), "{line}:{dot}");
                assert_eq!(ppu.derived_stat(), c.derived_stat(), "{line}:{dot}");
            }
        }
    }
}

fn run_to(ppu: &mut Ppu, line: u8, dot: u16) {
    while (ppu.line, ppu.dot) != (line, dot) {
        ppu.tick();
    }
}

#[test]
fn single_speed_oam_reads_unlock_a_dot_after_cgb_c() {
    // The aligned read at the mode-0 edge of age oam-read (third rung,
    // lines 1 and 143): open up to SCX 3 in oam-read-dmgC-cgbBC, up to
    // SCX 2 in oam-read-cgbE. VRAM opens alike on all three
    // (vram-read-cgbBCE).
    for (model, last_open) in [(Model::Cgb, 3), (Model::CgbE, 2), (Model::Agb, 2)] {
        for scx in 0..8 {
            let mut ppu = Ppu::new(model);
            ppu.write(0xFF43, scx);
            ppu.write(0xFF40, 0x81);
            run_to(&mut ppu, 1, 256);
            assert_eq!(ppu.oam_read_blocked(), scx > last_open, "{model:?} {scx}");
            assert_eq!(ppu.vram_read_blocked(), scx > 3, "{model:?} {scx}");
        }
    }
}

#[test]
fn double_speed_oam_reads_lock_on_the_lines_first_dot() {
    // age oam-read double-speed rungs at the mode-2 edge (lines 1, 143 and
    // the next frame's 0 and 1): the read at p = 1 is open in
    // oam-read-dmgC-cgbBC and locked in oam-read-cgbE; both are open at
    // p = -1 and locked at 3. A double-speed sample at `p` sees dot `p - 1`.
    for (model, locked_at_1) in [(Model::Cgb, false), (Model::CgbE, true), (Model::Agb, true)] {
        let mut ppu = derived(model);
        ppu.ds = true;
        for (line, dot, locked) in [(1, 454, false), (2, 0, locked_at_1), (2, 2, true)] {
            (ppu.line, ppu.dot) = (line, dot);
            ppu.line_render_done = line == 1;
            assert_eq!(ppu.oam_read_blocked(), locked, "{model:?} {line}:{dot}");
        }
    }
}
