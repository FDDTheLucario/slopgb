// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The STAT engine's sources and in-dot order, one test per constant of
//! `docs/rederivation/stat-irq.md` (Specification) that the other PPU tests
//! do not already pin. A CGB FF41 write is staged on the dot before the one
//! it lands on, as the interconnect does.

use super::*;
use crate::state::{Reader, Writer};

fn on(model: Model, ds: bool) -> Ppu {
    let mut p = Ppu::new(model);
    p.ds = ds;
    p.write(0xFF45, 0xFF);
    p.write(0xFF40, 0x91);
    p
}

fn run_to(p: &mut Ppu, line: u8, dot: u16) -> u8 {
    let mut ifs = 0;
    while !(p.line == line && p.dot == dot) {
        ifs |= p.tick();
    }
    ifs
}

/// The IF bits of the dot a CGB STAT write of `stat` lands on, `(line,
/// dot)`, starting from `old` and the PPU's position past line 1.
fn cgb_landing(ds: bool, old: u8, line: u8, dot: u16, stat: u8) -> u8 {
    let mut p = on(Model::Cgb, ds);
    p.write(0xFF41, old);
    run_to(&mut p, 1, 8);
    let (before_line, before_dot) = if dot == 0 {
        (if line == 0 { 153 } else { line - 1 }, LINE_DOTS - 1)
    } else {
        (line, dot - 1)
    };
    run_to(&mut p, before_line, before_dot);
    p.write(0xFF41, stat);
    p.tick() & IF_STAT
}

#[test]
fn the_oam_pulse_lasts_four_dots_on_a_visible_line() {
    // Constant 2: an OAM enable landing on dot 3 fires
    // (`m2enable/late_enable_lcdoffset3_1`), one landing on dot 4 does not
    // (`late_enable_lcdoffset2_2`).
    assert_eq!(cgb_landing(false, 0x00, 5, 3, 0x20), IF_STAT);
    assert_eq!(cgb_landing(false, 0x00, 5, 4, 0x20), 0);
}

#[test]
fn line_144s_pulse_ends_on_the_vblank_edge() {
    // Constant 3: landing on dot 1 still meets the pulse
    // (`m1/ly143_late_m2enable_ds_1`), on dot 2 not (`ly143_late_m2enable_2`
    // [cgb04c], `ly143_late_m2enable_ds_lcdoffset1_2`).
    for ds in [false, true] {
        assert_eq!(cgb_landing(ds, 0x00, 144, 1, 0x20), IF_STAT, "ds={ds}");
        assert_eq!(cgb_landing(ds, 0x00, 144, 2, 0x20), 0, "ds={ds}");
    }
}

#[test]
fn line_0s_pulse_rises_on_the_vblank_edge() {
    // Constant 3: the OAM source alone raises the flag on line 0's dot 2,
    // not before (`lcd_offset/offset3_lyc99int_m2irq_count_1`: clear at dot
    // 1; `offset2_lyc99int_m2irq_count_2`: set at dot 2).
    let mut p = on(Model::Dmg, false);
    p.write(0xFF41, 0x20);
    run_to(&mut p, 153, 400);
    assert_eq!(run_to(&mut p, 0, 1) & IF_STAT, 0);
    assert_eq!(p.tick() & IF_STAT, IF_STAT);
    assert!(p.stat_line_high());
    run_to(&mut p, 0, 4);
    assert!(!p.stat_line_high(), "the pulse ends on dot 4");
}

#[test]
fn a_single_speed_cgb_write_is_one_step_with_the_vblank_edge() {
    // Constant 5, `m2enable/disable_ly0_1` [cgb04c] (`out0`): STAT 20 to 00
    // landing on line 0's dot 2 takes the OAM rise away in the same step.
    // Landing a dot later the rise has already raised the flag.
    assert_eq!(cgb_landing(false, 0x20, 0, 2, 0x00), 0);
    let mut p = on(Model::Cgb, false);
    p.write(0xFF41, 0x20);
    run_to(&mut p, 1, 8);
    assert_eq!(
        run_to(&mut p, 0, 3) & IF_STAT,
        IF_STAT,
        "no write: the rise"
    );
}

#[test]
fn a_double_speed_cgb_write_lands_after_the_vblank_edge() {
    // Constant 6, `miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_
    // lcdoffset1_2`: in double speed the OAM rise of line 0's dot 2 comes
    // first, so STAT 20 to 00 landing there leaves its flag.
    let mut p = on(Model::Cgb, true);
    p.write(0xFF41, 0x20);
    run_to(&mut p, 1, 8);
    run_to(&mut p, 0, 1);
    p.write(0xFF41, 0x00);
    assert_eq!(p.tick() & IF_STAT, IF_STAT);
}

#[test]
fn the_mode_0_source_holds_into_the_next_line() {
    // Constant 8: single speed, an HBlank enable landing on dot 1 fires
    // (`m0enable/late_enable_lcdoffset1_1`), on dot 2 not (`late_enable_2`
    // [cgb04c]); double speed, dot 0 fires
    // (`late_enable_ds_lcdoffset1_1`), dot 1 not (`late_enable_ds_2`).
    assert_eq!(cgb_landing(false, 0x00, 7, 1, 0x08), IF_STAT);
    assert_eq!(cgb_landing(false, 0x00, 7, 2, 0x08), 0);
    assert_eq!(cgb_landing(true, 0x00, 7, 0, 0x08), IF_STAT);
    assert_eq!(cgb_landing(true, 0x00, 7, 1, 0x08), 0);
}

#[test]
fn the_dmg_register_takes_lyc_before_the_mode_0_rise_the_cgb_after() {
    // Constant 11: LYC=FF taken on the SCX-0 rise's dot 254 under a held
    // match with STAT=48 leaves a gap on DMG (`m0enable/lycdisable_ff45_3`
    // [dmg08], `out2`) and none on CGB (`lycdisable_ff45_2` [cgb04c],
    // `out0`).
    for (model, write_dot, want) in [(Model::Dmg, 252, IF_STAT), (Model::Cgb, 251, 0)] {
        let mut p = on(model, false);
        p.write(0xFF45, 9);
        p.write(0xFF41, 0x48);
        run_to(&mut p, 9, write_dot);
        p.write(0xFF45, 0xFF);
        assert_eq!(run_to(&mut p, 9, 253) & IF_STAT, 0, "{model:?}");
        assert!(p.lyc_latch(), "{model:?}: not taken before 254");
        assert_eq!(p.tick() & IF_STAT, want, "{model:?}");
        assert!(!p.lyc_latch(), "{model:?}: taken on 254");
    }
}

#[test]
fn the_double_speed_register_keeps_the_line_clocks_cadence() {
    // The register is clocked by the line clock (DMG-CPU B page 21, `ROPO`
    // on `TALU`), a PPU signal CPU double speed does not change: a matching
    // LYC seen on dot 103 is taken on 106, as in single speed.
    let mut p = on(Model::Cgb, true);
    p.write(0xFF41, 0x40);
    run_to(&mut p, 9, 101);
    p.write(0xFF45, 9); // seen from dot 103
    assert_eq!(run_to(&mut p, 9, 105) & IF_STAT, 0, "not before 106");
    assert_eq!(p.tick() & IF_STAT, IF_STAT, "taken on 106");
    // `m0enable/lycdisable_ff45_ds_1_cgb04c_out2`: LYC = `FF` seen on 250
    // under a held match with STAT = `48` leaves a gap before the SCX-0
    // rise on 254. `lycdisable_ff45_ds_2_xout0` (seen on 252; the author's
    // expectation, no capture) leaves none: the register takes it on 254,
    // after the CGB's mode-0 rise (constant 11).
    for (write_dot, want) in [(248, IF_STAT), (250, 0)] {
        let mut p = on(Model::Cgb, true);
        p.write(0xFF45, 9);
        p.write(0xFF41, 0x48);
        run_to(&mut p, 9, write_dot);
        p.write(0xFF45, 0xFF); // seen two dots on
        assert_eq!(
            run_to(&mut p, 9, 254) & IF_STAT,
            want,
            "written on {write_dot}"
        );
    }
}

#[test]
fn lcd_off_keeps_the_lyc_registers_own_value() {
    // DMG-CPU B page 21: FF41 bit 2 is read from the LYC register (`ROPO`,
    // through `RUPO` and the tribuffer `SEGO`), and the line clock that steps
    // it stops with the LCD, so the register keeps what it last took. On dot
    // 1 of line 6 under LYC = 5 FF41's flag has left line 5 while the
    // register, last taken on line 5's dot 454, still holds the match.
    for model in [Model::Dmg, Model::Cgb] {
        let mut p = on(model, false);
        p.write(0xFF45, 5);
        run_to(&mut p, 6, 1);
        assert_eq!(
            p.read(0xFF41) & 0x04,
            0,
            "{model:?}: the flag has left line 5"
        );
        assert!(p.lyc_latch(), "{model:?}");
        p.write(0xFF40, 0x11);
        assert_eq!(
            p.read(0xFF41) & 0x04,
            0x04,
            "{model:?}: the register is kept"
        );
        assert!(p.lyc_latch(), "{model:?}");
    }
}

/// The dot of line 5 on which the mode-0 source raises the flag under
/// STAT = `08`, with LCDC `lcdc`, SCX `scx` and the window at WY 0, WX `wx`.
fn mode0_rise_dot(model: Model, ds: bool, lcdc: u8, scx: u8, wx: u8) -> u16 {
    let mut p = Ppu::new(model);
    p.ds = ds;
    p.write(0xFF45, 0xFF);
    p.write(0xFF43, scx);
    p.write(0xFF4A, 0);
    p.write(0xFF4B, wx);
    p.write(0xFF41, 0x08);
    p.write(0xFF40, lcdc);
    run_to(&mut p, 5, 100);
    while p.tick() & IF_STAT == 0 {}
    p.dot
}

#[test]
fn a_window_start_delays_the_mode_0_rise_by_its_six_dot_stall() {
    // Analysis of task 3, "The rise by line class": the source is the pixel
    // counter at its end value, and a window started on the line stalls the
    // counter for its first tile fetch, so the rise is `260 + SCX mod 8`
    // where a bare line's is `254 + SCX mod 8` (constant 7). FF0F reads
    // bracket it: clear on dot 256 (`window/m2int_wxA5_m0irq_1`, `out0`),
    // set on dot 260 (`m2int_wxA5_m0irq_2`, `out2`), both captures.
    for model in [Model::Dmg, Model::Cgb] {
        for ds in [false, true] {
            for scx in 0..8u8 {
                let s = u16::from(scx);
                let at = format!("{model:?} ds={ds} SCX {scx}");
                assert_eq!(
                    mode0_rise_dot(model, ds, 0x91, scx, 0xA5),
                    254 + s,
                    "bare, {at}"
                );
                for wx in [7, 0x50, 0xA5] {
                    let rise = mode0_rise_dot(model, ds, 0xB1, scx, wx);
                    assert_eq!(rise, 260 + s, "WX {wx}, {at}");
                }
            }
        }
    }
}

#[test]
fn a_window_on_the_last_position_leaves_the_rise_on_the_bare_dot() {
    // WX = 166: the window's stall starts on the edge after the WX match,
    // the edge that took the pixel counter to its end value, so the rise
    // stays on the bare line's dot. FF0F reads bracket it to dots 253-256
    // (`window/m2int_wxA6_m0irq_{1,2}` [dmg08, cgb04c]: clear at `p = 254`,
    // set at 258) while the CGB's FF41 leaves mode 3 six dots late
    // (`m2int_wxA6_m3stat_{2,3}` [cgb04c]).
    for model in [Model::Dmg, Model::Cgb] {
        for ds in [false, true] {
            for scx in 0..8u8 {
                assert_eq!(
                    mode0_rise_dot(model, ds, 0xB1, scx, 0xA6),
                    254 + u16::from(scx),
                    "{model:?} ds={ds} SCX {scx}"
                );
            }
        }
    }
}

#[test]
fn objects_on_the_last_position_hold_the_dmg_mode_0_source_down() {
    // DMG-CPU B page 21: the HBlank source is the pixel counter at its end
    // AND NOT an object matched there (`WODU`, `TARU`), so it is down while
    // the objects on X = 167 wait for their fetch and comes up when they are
    // done. The flag still sets on the counter's arrival, before the match
    // settles (`sprites/10spritesPrLine_10xposA7_m0irq_{1,2}` [dmg08]: FF0F
    // clear at `p = 254`, set at 258, with FF41 in mode 3 to 306). The CGB
    // keeps the source up through the fetches
    // (`m0enable/enable_wxA6_2x_spxA7_{1,2}`, `_ds_{2,3,4}` [cgb04c] read the
    // flag set while FF41 still reads mode 3; the die does not show why: not
    // derived).
    for model in [Model::Dmg, Model::Cgb] {
        let dmg = !model.is_cgb();
        let mut p = Ppu::new(model);
        p.write(0xFF45, 0xFF);
        // Two objects on line 5 at X = 167.
        for (i, v) in [21u8, 167, 0, 0, 21, 167, 1, 0].into_iter().enumerate() {
            p.write(0xFE00 + i as u16, v);
        }
        p.write(0xFF41, 0x08);
        p.write(0xFF40, 0x93);
        run_to(&mut p, 5, 253);
        assert_eq!(
            p.tick() & IF_STAT,
            IF_STAT,
            "{model:?}: the counter's arrival"
        );
        assert_eq!(p.stat_line_high(), !dmg, "{model:?}: on the rise's dot");
        let mut ifs = 0;
        while !p.m0_src {
            ifs |= p.tick();
            assert_eq!(
                p.stat_line_high(),
                !dmg || p.m0_src,
                "{model:?} dot {}",
                p.dot
            );
        }
        let again = if dmg { IF_STAT } else { 0 };
        assert_eq!(
            ifs & IF_STAT,
            again,
            "{model:?}: up again when the fetches end"
        );
    }
}

/// A CPU write as `Bus::write` makes it: staged with the PPU, one M-cycle
/// of half-dots (8, double speed 4), then the architectural write. Returns
/// the IF bits the M-cycle raised.
fn bus_write(p: &mut Ppu, addr: u16, value: u8) -> u8 {
    let dots = p.stage_write_dots(addr, p.ds);
    p.stage_write(addr, value, dots);
    let mut ifs = 0;
    for _ in 0..if p.ds { 4 } else { 8 } {
        ifs |= p.tick_half();
    }
    p.write(addr, value);
    ifs
}

/// Line 5's mode-0 events up to dot 300.
struct Mode0Line {
    /// The dots the flag sets on under STAT = `08`.
    rises: Vec<u16>,
    /// The visible flip: the dot the render marked mode 3 over.
    flip: u16,
    /// The first dot after whose tick FF41 reads mode 0.
    read: u16,
    /// The fetcher still reads the window map at the end.
    window: bool,
}

/// [`Mode0Line`] with LCDC `lcdc`, SCX `scx` and the window at WY 0, WX
/// `wx`; with LCDC.1 on, two objects on line 5 at X = 167. `clear_at`: the
/// dot after which a write clearing LCDC.5 starts its M-cycle.
fn mode0_line(
    model: Model,
    ds: bool,
    lcdc: u8,
    scx: u8,
    wx: u8,
    clear_at: Option<u16>,
) -> Mode0Line {
    let mut p = Ppu::new(model);
    p.ds = ds;
    p.write(0xFF45, 0xFF);
    p.write(0xFF43, scx);
    p.write(0xFF4A, 0);
    p.write(0xFF4B, wx);
    if lcdc & LCDC_OBJ_ENABLE != 0 {
        for (i, v) in [21u8, 167, 0, 0, 21, 167, 1, 0].into_iter().enumerate() {
            p.write(0xFE00 + i as u16, v);
        }
    }
    p.write(0xFF41, 0x08);
    p.write(0xFF40, lcdc);
    run_to(&mut p, 5, 90);
    let mut rises = Vec::new();
    if let Some(dot) = clear_at {
        run_to(&mut p, 5, dot);
        let ifs = bus_write(&mut p, 0xFF40, lcdc & !LCDC_WIN_ENABLE);
        assert_eq!(ifs & IF_STAT, 0, "nothing rises during the clear");
    }
    let mut read = None;
    while p.dot < 300 {
        if p.tick() & IF_STAT != 0 {
            rises.push(p.dot);
        }
        if read.is_none() && p.read(0xFF41) & 3 == 0 {
            read = Some(p.dot);
        }
    }
    Mode0Line {
        rises,
        flip: p.flip_dot,
        read: read.expect("FF41 reads mode 0 by dot 300"),
        window: p.window_fetch_active(),
    }
}

#[test]
fn a_window_moves_the_rise_and_the_flip_only_through_the_pipe_end() {
    // docs/rederivation/ppu-window.md, "Reconciliation with the STAT pass
    // (attack-window)", item 1. DMG-CPU B sheet 21: the mode-0 source
    // (`TARU` from `WODU`: the pixel counter at 167, `XUGU` / `XANO`, and no
    // object matched there, `XENA`) and FF41's mode (`XYMU`, reset through
    // `VOGA`, which takes `WODU`) have no window input. A window moves them
    // only through the pixel counter: its first tile fetch stalls the counter
    // 6 dots (Pan Docs `Rendering.md`, "Mode 3 length"), and an LCDC.5 clear
    // after that tile loaded gives none back. So every line class keeps the
    // bare line's relation: single speed, FF41 reads mode 0 a dot before the
    // rise and the visible flip; CPU CGB double speed, FF41 with the rise and
    // the flip a dot later (the tree's values, kept). The window line's rise:
    // `window/m2int_wxA5_m0irq_{1,2}` [dmg08, cgb04c] (FF0F clear at dot 256,
    // set at 260); its FF41 flip: `m2int_wxA5_m3stat_{1,2}` (mode 3, then mode
    // 0, at the same two instants).
    //
    // The clears start their M-cycle after the window's first tile loaded,
    // at every SCX: WX 07 (pixel 0) on 124, WX 50 / 57 (pixels 73 / 80) on
    // 200. WX A5 (pixel 158) leaves no room for one before the line ends.
    let lines = [
        ("bare", 0x91, 0xA5, None, 254),
        ("window", 0xB1, 0x07, None, 260),
        ("window", 0xB1, 0x50, None, 260),
        ("window", 0xB1, 0x57, None, 260),
        ("window", 0xB1, 0xA5, None, 260),
        ("cut window", 0xB1, 0x07, Some(124), 260),
        ("cut window", 0xB1, 0x50, Some(200), 260),
        ("cut window", 0xB1, 0x57, Some(200), 260),
    ];
    for (model, ds) in [(Model::Dmg, false), (Model::Cgb, false), (Model::Cgb, true)] {
        // (read before the rise, flip after it)
        let (read_lead, flip_lag) = if ds { (0, 1) } else { (1, 0) };
        for scx in 0..8u8 {
            for (class, lcdc, wx, clear_at, end) in lines {
                let at = format!("{class} WX {wx:02X}, {model:?} ds={ds} SCX {scx}");
                let rise = end + u16::from(scx);
                let line = mode0_line(model, ds, lcdc, scx, wx, clear_at);
                assert_eq!(line.rises, [rise], "rise, {at}");
                assert_eq!(line.flip, rise + flip_lag, "visible flip, {at}");
                assert_eq!(line.read, rise - read_lead, "FF41 mode 0, {at}");
                let window = lcdc & LCDC_WIN_ENABLE != 0 && clear_at.is_none();
                assert_eq!(line.window, window, "the clear ended the window, {at}");
            }
        }
    }
}

#[test]
fn the_dmg_object_hold_ends_on_the_mode_0_read_on_a_window_line() {
    // docs/rederivation/ppu-window.md, "Reconciliation with the STAT pass
    // (attack-window)", item 2. DMG-CPU B sheet 21: objects matched on the
    // last position (`FEPO`, through `XENA`) hold `WODU` and the mode-0
    // source down until their fetches end, and `WODU` also ends FF41's mode 3
    // (`VOGA`, `XYMU`), so the source comes back up with the bare line's
    // relation to FF41: a dot after FF41 first reads mode 0
    // (`a_window_moves_the_rise_and_the_flip_only_through_the_pipe_end`).
    // No window signal enters `FEPO`, `XENA` or `WODU`: on a window line, and
    // on one whose window an LCDC.5 clear ended, the second edge keeps that
    // dot, six later than the bare line's with the rise
    // (`objects_on_the_last_position_hold_the_dmg_mode_0_source_down` pins
    // the bare hold). The 11 dots of the two objects' fetches are the tree's
    // (oracle only: no row reads a two-object line; ten objects,
    // `sprites/10spritesPrLine_10xposA7_m3stat_{1,2}` [dmg08], bracket FF41's
    // flip to one M-cycle: mode 3 read at `.text@1041`, mode 0 at `@1042`).
    for (class, lcdc, wx, clear_at, rise) in [
        ("bare", 0x93, 0xA5, None, 254),
        ("window from pixel 80", 0xB3, 0x57, None, 260),
        (
            "window from pixel 80, cut on 200",
            0xB3,
            0x57,
            Some(200),
            260,
        ),
        (
            "window from pixel 8, cut on 124",
            0xB3,
            0x0F,
            Some(124),
            260,
        ),
    ] {
        let line = mode0_line(Model::Dmg, false, lcdc, 0, wx, clear_at);
        assert_eq!(line.rises, [rise, rise + 12], "{class}");
        assert_eq!(
            line.read,
            rise + 11,
            "{class}: the hold ends a dot after FF41's flip"
        );
    }
}

#[test]
fn a_v36_write_on_its_way_lands_on_the_next_dot() {
    // v36-v41: enables 00, the write `Some(08, 00)`, a mode byte; then a
    // mode byte, the level and the LYC register.
    let mut p = on(Model::Cgb, false);
    run_to(&mut p, 5, 100);
    let bytes = [0x00, 0x01, 0x08, 0x00, 0xFF, 0x03, 0x00, 0x01];
    let mut r = Reader::new(&bytes);
    r.set_version(36);
    p.read_stat_enables_state(&mut r).unwrap();
    p.read_stat_line_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    assert_eq!(p.stat_enables(), 0x00);
    assert!(p.lyc_latch());
    assert!(!p.stat_line_high());
    p.tick();
    assert_eq!(p.stat_enables(), 0x08, "landed on the next dot");
}

/// Read the two STAT holes of an older stream at `version` from `bytes`,
/// then derive what it lacks, as `Ppu::read_state` does.
fn load_old(p: &mut Ppu, version: u16, bytes: &[u8]) {
    let mut r = Reader::new(bytes);
    r.set_version(version);
    p.read_stat_enables_state(&mut r).unwrap();
    p.read_stat_line_state(&mut r).unwrap();
    assert_eq!(
        r.remaining(),
        0,
        "v{version}: the holes end where the layout does"
    );
    p.stat_state_from_older(version);
}

#[test]
fn a_v2_to_v35_write_on_its_way_is_read() {
    // v2-v35: the enable view; the write (tag, value, four retired bytes);
    // from v5 an optional slot; a mode byte; an optional slot; seven bytes.
    // Then the line hole: two bytes, the level, the LYC register (v2-v5:
    // two more).
    let write = [0x00, 0x01, 0x08, 0x08, 0x00, 0x03, 0x00];
    for (version, v5_slot, line_hole) in [(35, &[0][..], 4), (5, &[0], 6), (4, &[], 6)] {
        let mut p = on(Model::Cgb, false);
        run_to(&mut p, 5, 100);
        let mut bytes = write.to_vec();
        bytes.extend_from_slice(v5_slot);
        bytes.extend_from_slice(&[0x03, 0x00]);
        bytes.extend_from_slice(&[0; 7]);
        bytes.extend(std::iter::repeat_n(0, line_hole));
        load_old(&mut p, version, &bytes);
        assert_eq!(p.stat_enables(), 0x00, "v{version}");
        p.tick();
        assert_eq!(p.stat_enables(), 0x08, "v{version}: landed on the next dot");
    }
}

#[test]
fn a_v2_to_v25_write_on_its_way_lands_its_final_value() {
    // Frozen layout, span A: v2-v25's earlier clock landed a write first
    // with its old LYC enable, then whole; one landing takes the final
    // value. From v26 both bytes hold the written value: the first is read.
    for (version, first, last, want) in [(18, 0x08, 0x48, 0x48), (30, 0x48, 0x08, 0x48)] {
        let mut p = on(Model::Cgb, false);
        run_to(&mut p, 5, 100);
        let mut bytes = vec![0x00, 0x01, first, last, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00];
        bytes.extend_from_slice(&[0; 7 + 4]);
        load_old(&mut p, version, &bytes);
        p.tick();
        assert_eq!(p.stat_enables(), want, "v{version}");
    }
}

#[test]
fn a_line_153_dmg_write_lands_and_the_drop_marker_is_dropped() {
    // Frozen layout, span A: from v5, after the write on its way, `opt<2>` a
    // DMG write on line 153 the earlier clock landed two half-dots late
    // (value, half-dots left); after the mode byte, `opt<3>` the line and
    // dot of the last double-speed write that dropped the LYC enable (v2-v35).
    for (version, line_153, line_hole) in
        [(35, true, 4), (18, true, 4), (5, true, 6), (4, false, 6)]
    {
        let mut p = on(Model::Dmg, false);
        p.write(0xFF41, 0x08);
        run_to(&mut p, 153, 100);
        let mut bytes = vec![0x08, 0x00];
        if line_153 {
            bytes.extend_from_slice(&[0x01, 0x48, 0x02]);
        }
        bytes.extend_from_slice(&[0x03, 0x01, 0x99, 0x23, 0x01]);
        bytes.extend_from_slice(&[0; 7]);
        bytes.extend(std::iter::repeat_n(0, line_hole));
        load_old(&mut p, version, &bytes);
        let want = if line_153 { 0x48 } else { 0x08 };
        assert_eq!(p.stat_enables(), want, "v{version}: the line's enables");
        assert_eq!(p.read(0xFF41) & 0x78, want, "v{version}: FF41");
    }
}

#[test]
fn a_v29_to_v35_lcd_off_state_keeps_its_lyc_register() {
    // v29-v35 with the LCD off: the line hole's third and fourth bytes hold
    // the level and the stopped register, which FF41 bit 2 reads. With no
    // write on its way the line sees `stat_en`, not the stored view (00).
    let mut p = on(Model::Dmg, false);
    p.write(0xFF41, 0x40);
    p.write(0xFF40, 0x11);
    assert!(!p.lyc_latch());
    let mut bytes = vec![0x00, 0x00, 0x00, 0xFF, 0x00];
    bytes.extend_from_slice(&[0; 7]);
    bytes.extend_from_slice(&[0xFF, 0x00, 0x01, 0x01]);
    load_old(&mut p, 35, &bytes);
    assert!(p.lyc_latch());
    assert!(p.stat_line_high());
    assert_eq!(p.read(0xFF41) & 0x04, 0x04);
}

#[test]
fn a_v36_level_is_derived_so_loading_raises_nothing() {
    // v36-v41 kept a level the earlier engine computed: low on dots 0-1 of a
    // visible line with HBlank alone enabled (the mode-0 source held into
    // the line) and on line 144's dots 0-1 with OAM alone (the 2-dot pulse).
    for version in 36..=41 {
        for (stat, line, dot) in [(0x08, 5, 0), (0x08, 5, 1), (0x20, 144, 0)] {
            let mut p = on(Model::Cgb, false);
            p.write(0xFF41, stat);
            run_to(&mut p, line, dot);
            let bytes = [stat, 0x00, 0x00, 0x00, 0x00, 0x00];
            load_old(&mut p, version, &bytes);
            assert!(p.stat_line_high(), "v{version} {stat:02x} {line}:{dot}");
            assert_eq!(p.tick() & IF_STAT, 0, "v{version} {stat:02x} {line}:{dot}");
        }
    }
}

#[test]
fn the_engine_round_trips() {
    let mut p = on(Model::Cgb, false);
    p.write(0xFF45, 5);
    p.write(0xFF41, 0x48);
    run_to(&mut p, 5, 100);
    p.write(0xFF41, 0x60); // on its way
    let mut w = Writer::new();
    p.write_stat_enables_state(&mut w);
    p.write_stat_line_state(&mut w);
    let bytes = w.into_vec();
    let mut q = Ppu::new(Model::Cgb);
    let mut r = Reader::new(&bytes);
    q.read_stat_enables_state(&mut r).unwrap();
    q.read_stat_line_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    let (a, b) = (&p.stat_engine, &q.stat_engine);
    assert_eq!(
        (a.enables, a.landing, a.lyc, a.mode0, a.high),
        (b.enables, b.landing, b.lyc, b.mode0, b.high)
    );
}
