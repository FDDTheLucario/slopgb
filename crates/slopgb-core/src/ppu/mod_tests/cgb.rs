// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `mod_tests` — cgb tests (split for file size).

use super::*;

/// CGB line 0 dots 0-3 read STAT mode 1 — the vblank persists into
/// line 0; there is no mode-0 gap (wilbertpol ly00_mode1_2-C round 6
/// vs ly00_mode1_0-GS; SameBoy display.c keeps STAT mode for line 0
/// on CGB at the LY write dot; gambatte getStat's mode-1 window ends
/// 3 cycles before line 0's mode 2).
#[test]
fn cgb_line0_reads_mode1_dots_0_3() {
    let mut p = cgb();
    p.write(0xFF40, 0x81);
    run_to(&mut p, 153, 400); // past the glitch frame
    run_to(&mut p, 0, 0);
    assert_eq!(
        p.read(0xFF41) & 3,
        2,
        "eager: CGB line 0 dot 0 reads mode 2"
    );
    tick_n(&mut p, 3);
    assert_eq!(
        p.read(0xFF41) & 3,
        2,
        "eager: CGB line 0 dot 3 reads mode 2"
    );
    p.tick();
    assert_eq!(p.read(0xFF41) & 3, 2, "mode 2 from dot 4");

    let mut d = dmg();
    d.write(0xFF40, 0x81);
    run_to(&mut d, 153, 400);
    run_to(&mut d, 0, 0);
    assert_eq!(
        d.read(0xFF41) & 3,
        2,
        "eager: DMG line 0 dot 0 reads mode 2"
    );
}

/// CGB has no forced-invalid LYC gap at line starts: the comparator
/// holds the previous line's value through dots 0-3 and switches at
/// dot 4 (wilbertpol ly_lyc-C round 7: STAT reads $C4 — mode 0, flag
/// still set for LYC = previous line — at the start of the next
/// line; ly_lyc_144-C round 7 pins the same on the 144→145 edge).
#[test]
fn cgb_lyc_compare_holds_previous_line_through_dot_3() {
    let mut p = cgb();
    p.write(0xFF45, 2);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 3, 0);
    assert_eq!(
        p.read(0xFF41) & 4,
        0,
        "eager: (3,0) already compares line 3 (no match)"
    );
    tick_n(&mut p, 3);
    assert_eq!(
        p.read(0xFF41) & 4,
        0,
        "eager: (3,3) already compares line 3 (no match)"
    );
    p.tick();
    assert_eq!(p.read(0xFF41) & 4, 0, "CGB (3,4): compares line 3");

    let mut d = dmg();
    d.write(0xFF45, 2);
    d.write(0xFF40, 0x81);
    run_to(&mut d, 3, 0);
    assert_eq!(d.read(0xFF41) & 4, 0, "DMG (3,0): invalid window");
}

/// CGB line 153 LYC windows: the comparator sees 152 during dots
/// 0-3, 153 during dots 4-11 (twice as long as DMG — wilbertpol
/// ly_lyc_153-C rounds 7/8 read $C5 one M-cycle later than the -GS
/// build), and 0 from dot 12 (same dot as DMG — ly_lyc_0-C ==
/// ly_lyc_0-GS expectations).
#[test]
fn cgb_ly153_lyc_compare_windows() {
    let mut p = cgb();
    p.write(0xFF45, 153);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 153, 0);
    assert_eq!(p.read(0xFF41) & 4, 4, "eager: dots 0-7 compare 153 (match)");
    tick_n(&mut p, 4);
    assert_eq!(p.read(0xFF41) & 4, 4, "dot 4: still 153");
    tick_n(&mut p, 7);
    assert_eq!(
        p.read(0xFF41) & 4,
        0,
        "eager: dot 11 past the window (dropped at dot 8)"
    );
    p.tick();
    assert_eq!(p.read(0xFF41) & 4, 0, "dot 12: 0 compare");

    // LYC=152 stays matched through 153's dots 0-3.
    let mut p = cgb();
    p.write(0xFF45, 152);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 153, 3);
    assert_eq!(
        p.read(0xFF41) & 4,
        0,
        "eager: dots 0-3 already compare 153 (LYC=152 no match)"
    );
    p.tick();
    assert_eq!(p.read(0xFF41) & 4, 0, "dot 4: 153 compare");
}

/// CGB-C: LY reads 153 from dot 454 of line 152 — two dots before
/// the line starts — through dot 3, wrapping to 0 at dot 4 like DMG
/// (wilbertpol ly_new_frame-C reads 153 on two consecutive
/// frame-anchored M-cycles — the CGB boot grid sits 2 dots off the
/// M lattice — while age ly-dmgC-cgbBC's enable-anchored ladder
/// sees it exactly once, and three times at 2-dot spacing in double
/// speed; only the early load satisfies all three).
#[test]
fn cgb_ly153_loads_two_dots_early() {
    let mut p = legacy(Model::Cgb);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 152, 453);
    assert_eq!(p.read(0xFF44), 152);
    p.tick();
    assert_eq!(p.read(0xFF44), 153, "LY=153 from (152,454)");
    run_to(&mut p, 153, 3);
    assert_eq!(p.read(0xFF44), 153);
    p.tick();
    assert_eq!(p.read(0xFF44), 0, "LY=0 from (153,4)");

    let mut d = legacy(Model::Dmg);
    d.write(0xFF40, 0x81);
    run_to(&mut d, 152, 454);
    assert_eq!(d.read(0xFF44), 152, "DMG keeps LY=152 to the line end");
}

/// CPU CGB E and the AGB hold LY=153 two dots longer in single speed:
/// SameBoy display.c line 153 sleeps 2 then 4 dots before `LY = 0` on `model
/// > CGB_C` (4 then the C-only early `LY = 0`, 2 dots in, on CGB-C) — the
/// double-speed timing. `GB_MODEL_AGB` is above CGB C, so it takes E's.
#[test]
fn cgb_e_ly153_wraps_at_dot_6() {
    for model in [Model::CgbE, Model::Agb] {
        let mut p = legacy(model);
        p.write(0xFF40, 0x81);
        run_to(&mut p, 152, 454);
        assert_eq!(p.read(0xFF44), 153, "{model:?}: LY=153 from (152,454)");
        run_to(&mut p, 153, 5);
        assert_eq!(p.read(0xFF44), 153, "{model:?}");
        p.tick();
        assert_eq!(p.read(0xFF44), 0, "{model:?}: LY=0 from (153,6)");
    }
}

/// The emergent-flip accessibility release (`Ppu::eager_access_released`)
/// unblocks OAM/VRAM reads + writes at the render's OWN projected flip — where
/// the `vis_early` boolean (`early_lead = 3`, 2 dots early) over-releases
/// the `_1` sibling. On an SCX=3 bare line the flip projects to dot 257,
/// so the `_2` read (dot 256, `read_pos_hd` 520 ≥ 2·257+6 = 520) releases
/// while the `_1` read (dot 252, `read_pos_hd` 512 < 520) stays blocked —
/// the gambatte `postread_scx3_1`/`_2` + `postwrite_2_scx3` split.
#[test]
fn eager_emergent_flip_releases_accessibility_at_the_projected_exit() {
    let mut p = cgb();
    p.write(0xFF43, 3); // SCX 3 → bare-line mode-3→0 flip projects to dot 257
    p.write(0xFF40, 0x81); // LCD + BG on
    run_to(&mut p, 1, 252); // the `_1` access position (read_pos_hd 512)
    assert_eq!(
        p.projected_flip_dot(),
        257,
        "SCX=3 bare flip projects dot 257"
    );
    assert!(!p.line_render_done, "dispatch has not fired at dot 252");
    assert!(
        p.oam_read_blocked(),
        "eager `_1` OAM read stays blocked pre-flip"
    );
    assert!(
        p.vram_read_blocked(),
        "eager `_1` VRAM read stays blocked pre-flip"
    );
    p.write(0xFE00, 0x11);
    assert_eq!(p.oam[0], 0, "eager `_1` OAM write dropped pre-flip");

    run_to(&mut p, 1, 256); // the `_2` access position (read_pos_hd 520)
    assert!(!p.line_render_done, "dispatch still pending at dot 256");
    assert!(
        !p.oam_read_blocked(),
        "eager `_2` OAM read releases at the emergent flip"
    );
    assert!(
        !p.vram_read_blocked(),
        "eager `_2` VRAM read releases at the emergent flip"
    );
    p.write(0xFE00, 0x22);
    assert_eq!(
        p.oam[0], 0x22,
        "eager `_2` OAM write lands at the emergent flip"
    );
}

/// The mode-3→0 OAM/VRAM read release runs on every rendered line, line 0
/// and the LCD-enable line included: SameBoy's line loop clears
/// `oam_read_blocked`/`vram_read_blocked` at the render end for lines
/// 0..=143 alike, and the LCD-enable line jumps into the same render
/// (`display.c` `mode_3_start`, the `!cgb_double_speed` unblock). Pinned by
/// age `vram-read-dmgC` / `oam-read-dmgC-cgbBC`: the line-0 read at the
/// line-1 open position (SCX 3, dot 256) is open, and the LCD-enable line's
/// SCX 1 read at dot 252 is open while SCX 2 still blocks.
#[test]
fn access_release_covers_line_0_and_the_lcd_enable_line() {
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = Ppu::new(model);
        p.write(0xFF43, 3);
        p.write(0xFF40, 0x81);
        run_to(&mut p, 1, 256);
        assert!(!p.vram_read_blocked(), "{model:?}: line 1 dot 256 open");
        run_to(&mut p, 0, 256);
        assert!(!p.vram_read_blocked(), "{model:?}: line 0 dot 256 open");
        assert!(!p.oam_read_blocked(), "{model:?}: line 0 OAM open");

        for (scx, open) in [(1, true), (2, false)] {
            let mut p = Ppu::new(model);
            p.write(0xFF43, scx);
            p.write(0xFF40, 0x81);
            run_to(&mut p, 0, 252);
            assert!(p.glitch_line, "LCD-enable line");
            assert_eq!(!p.vram_read_blocked(), open, "{model:?} SCX {scx}: VRAM");
            assert_eq!(!p.oam_read_blocked(), open, "{model:?} SCX {scx}: OAM");
            assert_eq!(
                !p.oam_write_blocked(),
                open,
                "{model:?} SCX {scx}: OAM write"
            );
        }
    }
}

/// Line 0 is not special for CGB OAM writes: SameBoy's line loop raises
/// `oam_write_blocked` at every line start, line 0 of a frame included, so a
/// write in its first dots is dropped (age oam-write-ncmBCE).
#[test]
fn cgb_line_0_start_blocks_oam_writes() {
    let mut p = cgb();
    p.write(0xFF40, 0x81);
    run_to(&mut p, 1, 0);
    run_to(&mut p, 0, 0);
    assert!(!p.glitch_line, "a normal frame's line 0");
    assert!(p.oam_write_blocked(), "line 0 dot 0 write dropped");
}

/// The double-speed render-end release is anchored to the render's own flip,
/// one dot before it, on every rendered line: line 0 and the LCD-enable line
/// release like line 1 (age vram-read-cgbBCE / oam-write-cgbBCE, SCX 0: the
/// LCD-enable line opens at dot 252, a normal line at 254).
#[test]
fn ds_access_release_covers_line_0_and_the_lcd_enable_line() {
    let mut p = cgb();
    p.set_double_speed(true);
    p.write(0xFF40, 0x81);
    for (line, open) in [(0u8, 252u16), (1, 254)] {
        run_to(&mut p, line, open - 2);
        assert!(
            p.vram_read_blocked(),
            "line {line} dot {}: blocked",
            open - 2
        );
        run_to(&mut p, line, open);
        assert!(!p.vram_read_blocked(), "line {line} dot {open}: VRAM open");
        assert!(!p.oam_read_blocked(), "line {line} dot {open}: OAM open");
        assert!(
            !p.oam_write_blocked(),
            "line {line} dot {open}: OAM write open"
        );
    }
    run_to(&mut p, 0, 252);
    assert!(p.vram_read_blocked(), "next frame's line 0 dot 252 blocked");
    run_to(&mut p, 0, 254);
    assert!(!p.vram_read_blocked(), "next frame's line 0 dot 254 open");
}

/// Legacy clock. The LCD-enable line locks OAM reads at one PPU instant at both speeds; a
/// double-speed cc+0 read samples it 2 dots later than a single-speed one, so
/// the lock reaches the double-speed read at dot 80, not 78
/// (`enable_display_ly0_oambusy_read_ds_1` reads open at 78, `_ds_2` blocked
/// at 80; SameBoy raises `oam_read_blocked` after `GB_SLEEP(34, 2)`).
#[test]
fn lcd_enable_line_oam_lock_in_the_read_frame() {
    for (ds, open, locked) in [(false, 76u16, 78u16), (true, 78, 80)] {
        let mut p = cgb();
        p.set_line_clock(LineClock::Legacy);
        p.set_double_speed(ds);
        p.write(0xFF40, 0x81);
        run_to(&mut p, 0, open);
        assert!(!p.oam_read_blocked(), "ds {ds}: dot {open} open");
        run_to(&mut p, 0, locked);
        assert!(p.oam_read_blocked(), "ds {ds}: dot {locked} locked");
    }
}

/// Line 0 of a frame opens the CGB line-start OAM read window like every
/// other visible line: SameBoy's line loop raises `oam_read_blocked` only
/// after `GB_SLEEP(35, 2)` + `(6, 1)` on line 0 too (age oam-read-dmgC-cgbBC
/// [Cgb] reads OAM at the double-speed line-0 dot 0).
#[test]
fn cgb_line_0_start_keeps_oam_readable() {
    let mut p = cgb();
    p.set_double_speed(true);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 1, 0);
    run_to(&mut p, 0, 0);
    assert!(!p.glitch_line, "a normal frame's line 0");
    assert!(!p.oam_read_blocked(), "double-speed line 0 dot 0 open");
}

/// CGB VRAM read blocking starts 3 dots later than DMG — a read at
/// state(80) still returns data (gambatte vramReadable `lineCycles <
/// 76 + 3*cgb`; SameBoy oam_search_index-37 `vram_read_blocked =
/// !GB_is_cgb`; age vram-read-cgbBCE).
#[test]
fn cgb_vram_read_open_through_dot_82() {
    let mut p = cgb();
    p.write(0xFF40, 0x81);
    p.write(0x9000, 0x5A);
    run_to(&mut p, 1, 80);
    assert_eq!(p.read(0x9000), 0x5A, "CGB state(80) readable");
    tick_n(&mut p, 3);
    assert_eq!(p.read(0x9000), 0xFF, "CGB state(83) blocked");

    let mut d = dmg();
    d.write(0xFF40, 0x81);
    d.write(0x9000, 0x5A);
    run_to(&mut d, 1, 80);
    assert_eq!(d.read(0x9000), 0xFF, "DMG state(80) blocked");
}

/// CGB OAM write blocking: line-start dots 0-3 block writes, and the DMG
/// dots-80-83 writable gap does not exist (gambatte oamWritable's
/// `lineCycles == 76` escape is DMG-only; SameBoy sets oam_write_blocked =
/// GB_is_cgb at line start; age oam-write-cgbBCE).
#[test]
fn cgb_oam_write_blocked_at_line_start_and_scan_end() {
    let mut p = cgb();
    p.write(0xFF40, 0x81);
    run_to(&mut p, 2, 0);
    p.write(0xFE00, 0x12);
    assert_eq!(p.oam[0], 0, "CGB (2,0) write blocked");
    run_to(&mut p, 2, 80);
    p.write(0xFE00, 0x34);
    assert_eq!(p.oam[0], 0, "CGB (2,80) write blocked");

    let mut d = dmg();
    d.write(0xFF40, 0x81);
    run_to(&mut d, 2, 0);
    d.write(0xFE00, 0x12);
    assert_eq!(d.oam[0], 0x12, "DMG (2,0) write lands");
    run_to(&mut d, 2, 80);
    d.write(0xFE00, 0x34);
    assert_eq!(d.oam[0], 0x34, "DMG (2,80) write lands");
}

/// CGB single speed: an FF45 write whose comparison raises the STAT
/// line produces its IF bit one M-cycle after the write instead of
/// inside the write cycle (gambatte lycRegChange schedules a oneshot
/// at cc+5 for cgb && !ds; lyc_ff45_trigger_delay_2 carries the
/// dmg08_out0/cgb04c_out2 split).
#[test]
fn cgb_lyc_write_irq_is_one_mcycle_late() {
    let mut p = cgb();
    p.write(0xFF41, 0x40);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 5, 200);
    assert_eq!(p.write(0xFF45, 5), 0, "CGB: no IF in the write cycle");
    // Seen from dot 203, taken on the comparator's next dot, 206: past the
    // dispatch check four dots after the write.
    assert_eq!(
        tick_n(&mut p, 4) & IF_STAT,
        0,
        "not by the next M-cycle's end"
    );
    assert_eq!(tick_n(&mut p, 2) & IF_STAT, IF_STAT, "IF on dot 206");

    let mut d = dmg();
    d.write(0xFF41, 0x40);
    d.write(0xFF40, 0x81);
    run_to(&mut d, 5, 200);
    // DMG: the next dot's compare sees the value, in time for the dispatch
    // check that follows the write (lyc_ff45_trigger_delay_{1,2,3} [dmg08]).
    assert_eq!(d.write(0xFF45, 5), 0);
    assert_eq!(d.tick() & IF_STAT, IF_STAT, "DMG: IF on the next dot");
}

/// CGB FF45 writes near a line boundary follow gambatte's
/// lycRegChangeTriggersStatIrq: a write committing at the line-start
/// M-cycle cannot stop that line's event (the delayed `lyc_event`
/// copy), a now-matching value written there raises nothing, and a
/// write in the previous line's last M-cycle compares against the
/// upcoming line (wilbertpol ly_lyc_write-C rounds 1-4).
#[test]
fn cgb_lyc_write_line_boundary_windows() {
    // Round-2 shape: killing the match at (N,0) is too late — the
    // dot-4 event still fires from the old LYC.
    let mut p = cgb();
    p.write(0xFF41, 0x40);
    p.write(0xFF45, 2);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 2, 0);
    assert_eq!(p.write(0xFF45, 0xF0), 0);
    assert_eq!(tick_n(&mut p, 4) & IF_STAT, IF_STAT, "event from old LYC");

    // Round-4 shape: making a match at (N,0) raises nothing — the
    // event sampled the old value and the write-trigger compares
    // the upcoming line.
    let mut p = cgb();
    p.write(0xFF41, 0x40);
    p.write(0xFF45, 0xF0);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 3, 0);
    assert_eq!(p.write(0xFF45, 2), 0);
    assert_eq!(tick_n(&mut p, 12) & IF_STAT, 0, "no IRQ this line");

    // Round-1 shape: a kill one M-cycle earlier does reach the event.
    let mut p = cgb();
    p.write(0xFF41, 0x40);
    p.write(0xFF45, 2);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 1, 452);
    assert_eq!(p.write(0xFF45, 0xF0), 0);
    assert_eq!(tick_n(&mut p, 12) & IF_STAT, 0, "event disarmed");
}

/// The CGB vblank STAT-source level extends through line 0 dots 0-3
/// together with the visible mode 1 (gambatte getStat + the
/// lycEnable lyc0_m1disable cgb04c_outE0 rows: an LYC edge under it
/// stays blocked).
#[test]
fn cgb_vblank_level_holds_through_line0_dots_0_3() {
    let mut p = legacy(Model::Cgb);
    p.write(0xFF41, 0x10);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 153, 400);
    run_to(&mut p, 0, 3);
    assert!(p.stat_line, "level still high at (0,3)");
    p.tick();
    assert!(!p.stat_line, "level drops at (0,4)");

    let mut d = legacy(Model::Dmg);
    d.write(0xFF41, 0x10);
    d.write(0xFF40, 0x81);
    run_to(&mut d, 153, 400);
    run_to(&mut d, 0, 0);
    assert!(!d.stat_line, "DMG level low from (0,0)");
}

/// Legacy clock. Off-screen-window (WX=166) exit-arm cluster: the WX=166
/// window activates during HBlank, so slopgb sets `win_active` one M-cycle
/// AFTER the cc+0 FF41 read — the window-length arm (arm 1 / D1) misses
/// and the bare arm-8 over-holds mode 3 against the window-elevated projection.
/// `Ppu::eager_offscreen_win_arming` fires the window-length exit for the
/// pre-activation read; `Ppu::eager_offscreen_win_access` releases the
/// stalled-window OAM/VRAM readback. On a CGB SCX=5 WX=166 line the render
/// flips at dot 266, so the carried mode-2-ISR read's exit is `2*266 - 4` =
/// rphd 528: the dot-260 read (rphd 528 = exit) reads mode 0 where the
/// neutered bare arm-8 over-holds mode 3 (`m2int_wxA6_scx5_m3stat` [Cgb] want
/// 0), while dot 259 (rphd 526 < 528) still holds 3 — a real exit, not a
/// blanket force. The stalled-window OAM
/// read releases at the emergent flip (dot 265, rphd 538 ≥ 2·266+6 = 538) —
/// the `m2int_wxA6_{oam,vram}busyread` [Dmg] accessibility class.
#[test]
fn eager_offscreen_wx166_window_exit_and_stalled_access() {
    let mut p = cgb();
    p.set_line_clock(LineClock::Legacy);
    p.write(0xFF43, 5); // SCX 5 (as the m2int_wxA6_scx5_m3stat ROM)
    p.write(0xFF4A, 0); // WY 0 → window triggered
    p.write(0xFF4B, 0xA6); // WX 166 (off-screen glitch value)
    p.write(0xFF40, 0xA1); // LCD + BG + window enable

    // Pre-activation (win_active not yet set): the window-length exit (dot 264,
    // rphd 528) drives the read, not the window-elevated bare projection.
    run_to(&mut p, 1, 259);
    assert!(
        !p.render.win_active,
        "wx166 window not yet HBlank-activated at dot 259"
    );
    p.set_read_carried(true); // the m2int ROM reads from its mode-2 ISR
    assert_eq!(
        p.vis_mode_read(),
        3,
        "dot 259 (rphd 526 < exit 528) still holds mode 3"
    );
    run_to(&mut p, 1, 260);
    assert!(!p.render.win_active, "still pre-activation at dot 260");
    p.set_read_carried(true);
    assert_eq!(
        p.vis_mode_read(),
        0,
        "dot 260 (rphd 528 = window exit) reads mode 0 via the arming arm"
    );

    // Stalled-window (win_active + win_stalled, renders nothing): the OAM/VRAM
    // readback releases past the emergent flip.
    run_to(&mut p, 1, 264);
    assert!(
        p.render.win_active && p.render.win_stalled,
        "wx166 window active + stalled"
    );
    assert!(
        p.oam_read_blocked(),
        "dot 264 (rphd 536 < 538) OAM still blocked"
    );
    run_to(&mut p, 1, 265);
    assert!(
        !p.oam_read_blocked(),
        "dot 265 (rphd 538 ≥ 2·266+6) OAM readback releases"
    );
    assert!(!p.vram_read_blocked(), "dot 265 VRAM readback releases too");
}

/// The LCD-enable (glitch) line locks palette RAM later than its dot-78
/// mode-3 anchor: `enable_display/ly0_late_cgbp{r,w}{,_ds}_1` access at dot 80
/// and want the palettes open (read `$55` / write landed), their `_2` siblings
/// at 82 (double speed) and 84 want them locked.
#[test]
fn cgb_glitch_line_palette_lock_trails_the_anchor() {
    let mut p = cgb();
    p.write(0xFF40, 0x81); // enable the LCD: line 0 is the glitch line
    run_to(&mut p, 0, 80);
    assert!(p.glitch_line, "line 0 after enable is the glitch line");
    assert!(
        !p.pal_ram_blocked(),
        "the `_1` rungs' dot-80 palette access is open"
    );
    run_to(&mut p, 0, 82);
    assert!(
        p.pal_ram_blocked(),
        "the `_ds_2` rung's dot-82 palette access is locked"
    );
}

/// The LCD-enable (glitch) line's VRAM locks carry the same CGB grace the
/// normal line's read lock does — and the DS grid drops one dot of it, as the
/// non-glitch DS lock (82) sits one below its SS twin (83). Pinned by
/// `enable_display/ly0_late_vram{r,w}_*`: on CGB a read/write at dot 80 lands
/// and one at 84 does not, while the DS read blocks from 80.
#[test]
fn cgb_glitch_line_vram_locks_carry_the_grace() {
    let mut p = cgb();
    p.write(0xFF40, 0x81);
    run_to(&mut p, 0, 80);
    assert!(p.glitch_line, "line 0 after enable is the glitch line");
    assert!(!p.vram_read_blocked(), "dot 80 VRAM read is open");
    assert!(!p.vram_write_blocked(), "dot 80 VRAM write lands");
    run_to(&mut p, 0, 84);
    assert!(p.vram_read_blocked(), "dot 84 VRAM read is locked");
    assert!(p.vram_write_blocked(), "dot 84 VRAM write is dropped");

    // Double speed drops one dot of the grace: the DS read blocks from 80.
    let mut q = cgb();
    q.set_double_speed(true);
    q.write(0xFF40, 0x81);
    run_to(&mut q, 0, 78);
    assert!(!q.vram_read_blocked(), "DS dot 78 VRAM read is open");
    run_to(&mut q, 0, 80);
    assert!(q.vram_read_blocked(), "DS dot 80 VRAM read is locked");

    // DMG keeps the bare anchor: its dot-80 read and write are already locked.
    let mut d = dmg();
    d.write(0xFF40, 0x81);
    run_to(&mut d, 0, 80);
    assert!(d.vram_read_blocked(), "DMG dot 80 VRAM read is locked");
    assert!(d.vram_write_blocked(), "DMG dot 80 VRAM write is dropped");
}

/// The line-144 mode-0 hold is raw FSM state no read observes: a cc+0 FF41
/// read inside it back-dates to the VBlank mode 1 at BOTH speeds, because the
/// hold is 4 dots at single speed and 2 in double while the read debt is the
/// matching +4 / +2 (`enable_display/frame{0,1}_m1stat{,_ds}_2` all read line
/// 144 dot 0 and want the VBlank bit).
#[test]
fn cgb_line144_hold_reads_vblank_at_both_speeds() {
    for ds in [false, true] {
        let mut p = cgb();
        if ds {
            p.set_double_speed(true);
        }
        p.write(0xFF40, 0x81);
        run_to(&mut p, 144, 0);
        assert_eq!(p.vis_mode(), 0, "ds {ds}: the raw hold is still mode 0");
        assert_eq!(
            p.read(0xFF41) & 3,
            1,
            "ds {ds}: the cc+0 read back-dates to VBlank"
        );
    }
}

/// A window at WX >= 167 never starts (SameBoy activates it on
/// `WX < 166 + GB_is_cgb`, and only the DMG's WX 166 carries into the next
/// line), so its WY-triggered lines read STAT exactly like a window-off line
/// (age stat-mode-window WX 167 rows).
#[test]
fn wx167_window_lines_read_stat_as_bare_lines() {
    for model in [Model::Dmg, Model::Cgb] {
        let modes = |lcdc: u8| {
            let mut p = Ppu::new(model);
            p.write(0xFF4A, 0);
            p.write(0xFF4B, 167);
            p.write(0xFF43, 2);
            p.write(0xFF40, lcdc);
            run_to(&mut p, 5, 240);
            (240..270)
                .map(|_| {
                    let m = p.read(0xFF41) & 3;
                    p.tick();
                    m
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(modes(0xA1), modes(0x81), "{model:?}");
    }
}
