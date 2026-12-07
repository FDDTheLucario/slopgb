// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `mod_tests` — stat tests: mode / interrupt-timing group (split for file size).

use super::*;

#[test]
fn stat_mode_during_vblank() {
    let mut p = dmg();
    p.write(0xFF40, 0x81);
    run_to(&mut p, 144, 3);
    assert_eq!(p.read(0xFF41) & 3, 1, "eager: 144:3 already reads mode 1");
    p.tick();
    assert_eq!(p.read(0xFF41) & 3, 1);
    run_to(&mut p, 150, 100);
    assert_eq!(p.read(0xFF41) & 3, 1);
    // OAM and VRAM accessible during vblank (mem_oam).
    p.write(0xFE05, 0x5A);
    assert_eq!(p.read(0xFE05), 0x5A);
    p.write(0x9000, 0xA5);
    assert_eq!(p.read(0x9000), 0xA5);
}

#[test]
fn mode0_irq_at_254_plus_scx_fine() {
    // The IRQ source rises with the visible flip, 2 dots before the
    // pipe end (see render.rs `m0_flip_events`).
    for scx in [0u8, 1, 4, 5, 7, 8, 13] {
        let mut p = dmg();
        p.write(0xFF41, 0x08);
        p.write(0xFF43, scx);
        p.write(0xFF40, 0x81);
        run_to(&mut p, 1, 4); // line start: hblank source dropped
        let v0 = 254 + u16::from(scx & 7);
        let ifs = run_to(&mut p, 1, v0 - 1);
        assert_eq!(ifs & 2, 0, "scx {scx}: no hblank IRQ before {v0}");
        assert_eq!(p.tick(), 0x02, "scx {scx}: hblank IRQ at {v0}");
    }
}

/// The LCD-enable glitch line raises NO mode-0 (HBlank) STAT IRQ in its
/// line-start prefix (single speed). The glitch prefix shows visible mode 0
/// but it is the LCD-enable glitch, not a real hblank, so only the real
/// post-render glitch mode 0 fires (`enable_display/ly0_m0irq_trigger` wants
/// out0, not E2).
#[test]
fn glitch_line_prefix_suppresses_m0_irq() {
    let mut p = dmg();
    p.write(0xFF41, 0x08); // HBlank (mode-0) source only
    p.write(0xFF40, 0x81); // LCD off→on: line 0 is the glitch line
    assert!(p.glitch_line, "FF40 enable must arm the glitch line");
    let mut fires = 0u32;
    for _ in 0..456 {
        let ifs = p.tick();
        if !p.glitch_line {
            break;
        }
        if ifs & 2 != 0 {
            fires += 1;
        }
    }
    assert_eq!(
        fires, 1,
        "exactly one glitch-line m0 IRQ (the real post-render flip), not a prefix double-fire"
    );
}

/// A mid-mode-3 LCDC write reaches the pixel pipeline's view in one piece,
/// on the dot `line_clock::lcdc_pipe_lag` gives: with `p` the write's
/// sample, dot `p + 2` on a CGB at either speed (four dots after the
/// architectural write in single speed, three in double speed) and `p + 1`
/// on the DMG (three).
#[test]
fn render_lcdc_lands_on_one_dot_of_the_line_clock() {
    let view_after = |model: Model, ds: bool, dots: u16| {
        let mut p = Ppu::new(model);
        p.ds = ds;
        p.write(0xFF40, 0x81); // LCD on, BG on, tile data 8800, maps 9800
        run_to(&mut p, 1, 120); // mid mode 3
        p.write(0xFF40, 0x81 | LCDC_BG_MAP | LCDC_TILE_DATA);
        for _ in 0..dots {
            p.tick();
        }
        p.eff.render_lcdc
    };
    for (model, ds) in [(Model::Cgb, false), (Model::Cgb, true), (Model::Dmg, false)] {
        let delay = u16::from(line_clock::lcdc_pipe_lag(model.is_cgb(), ds));
        assert_eq!(delay, if model.is_cgb() && !ds { 4 } else { 3 });
        let before = view_after(model, ds, delay - 1);
        assert_eq!(
            before & (LCDC_BG_MAP | LCDC_TILE_DATA),
            0,
            "{model:?} ds={ds}: nothing lands before dot {delay}"
        );
        assert_eq!(
            view_after(model, ds, delay) & (LCDC_BG_MAP | LCDC_TILE_DATA),
            LCDC_BG_MAP | LCDC_TILE_DATA,
            "{model:?} ds={ds}: map and data bits land together on dot {delay}"
        );
    }
}

/// Line 0 after line 153 (the setup runs past the LCD-on line first): the
/// mode-1 source is still up on dot 0, so a DMG STAT write whose old value
/// had it enabled meets a line that is already high and raises nothing
/// (`miscmstatirq/lycstatwirq_trigger_ly00_10_50_1` [Dmg], want `E0`: STAT
/// `$50` over `$10` at line 0 dot 0 with LYC = LY = 0). Its `_2` sibling
/// writes four dots later, with no mode source up, and the LYC match the
/// write enables is a rise.
#[test]
fn dmg_stat_write_at_line0_start_is_classified_as_vblank() {
    let write_at = |dot: u16| {
        let mut p = dmg();
        p.write(0xFF40, 0x91);
        p.write(0xFF45, 0); // LYC = 0, matches line 0
        p.write(0xFF41, 0x10); // VBlank source already enabled
        run_to(&mut p, 1, 0); // past the LCD-on line
        run_to(&mut p, 0, dot);
        p.write(0xFF41, 0x50) // + LYC source
    };
    assert_eq!(
        write_at(0) & IF_STAT,
        0,
        "line 0 dot 0: vblank region, no fire"
    );
    assert_eq!(
        write_at(4) & IF_STAT,
        IF_STAT,
        "line 0 dot 4: mode 2, the fresh LYC match fires"
    );
}
