// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! DMG palette writes during mode 3
//! (docs/hardware-state/line-start-timeline.md, "Palette writes on the
//! DMG"). A write is named by the sample instant `p` of its M-cycle, which
//! starts on dot `p - 6`; pixel `x` of a bare line pops on dot
//! `97 + x + SCX`. Every background pixel is colour 0, so BGP `$FF` draws
//! black and `$00` white.

use super::*;

const LINE: u8 = 3;

/// One single-speed write M-cycle starting on dot `start` of `LINE`.
fn write_from(ppu: &mut Ppu, start: u16, addr: u16, value: u8) {
    run_to(ppu, LINE, start);
    let dots = ppu.stage_write_dots(addr, false);
    ppu.stage_write(addr, value, dots);
    for _ in 0..8 {
        ppu.tick_half();
    }
    ppu.write(addr, value);
}

/// `LINE`'s first sixteen pixels after it is drawn out half-dot by half-dot,
/// as the machine ticks.
fn drawn(mut ppu: Ppu) -> [u32; 16] {
    while !ppu.line_render_done || ppu.render.active {
        ppu.tick_half();
        assert!(ppu.line == LINE, "mode 3 never finished");
    }
    std::array::from_fn(|x| px(&ppu, usize::from(LINE), x))
}

/// A bare line under `scx`, BGP `from` rewritten to `to` at sample `p`.
fn bgp_line(scx: u8, from: u8, to: u8, p: u16) -> [u32; 16] {
    let mut ppu = dmg_on(0x91);
    ppu.write(0xFF43, scx);
    ppu.write(0xFF47, from);
    write_from(&mut ppu, p - 6, 0xFF47, to);
    drawn(ppu)
}

/// `row` from x 0: `#` for a black pixel, `.` for any other.
fn black(row: [u32; 16]) -> String {
    row.iter()
        .map(|&c| if c == BLACK { '#' } else { '.' })
        .collect()
}

/// The pixel popping on a write's sample dot reads `old | new`, and the
/// written value shows from the next: bits that rise show a pixel before
/// bits that fall.
///
/// Mealybug `m3_bgp_change`, DMG-blob photograph (BGP rewritten at `p` = 98
/// and back at 110, SCX 0): where colour 0 goes 3 → 0 → 3 (lines 48-63) x 1
/// is still dark and x 2-12 light, eleven pixels; where it goes 0 → 1 → 0
/// (lines 0-15) x 1-13 are dark, thirteen. Age `m3-bg-bgp-dmgC.png` line 8
/// (`$FF` → `$E4` at 98): black to x 1.
#[test]
fn dmg_bgp_write_blends_on_its_sample_dot() {
    assert_eq!(
        black(bgp_line(0, 0xFF, 0x00, 98)),
        "##..............",
        "falling: x 1 pops on dot 98 and is the blend"
    );
    assert_eq!(
        black(bgp_line(0, 0x00, 0xFF, 98)),
        ".###############",
        "rising: the blend is the new shade"
    );
    assert_eq!(black(bgp_line(0, 0xFF, 0x00, 110)), "##############..");
    assert_eq!(black(bgp_line(0, 0x00, 0xFF, 110)), ".............###");
}

/// The blend moves a pixel left per fine-scroll step, with the pixels.
///
/// Age `m3-bg-bgp-dmgC.png` lines 16-20 (`$FF` → `$E4` at `p` = 102, SCX
/// 0-4): black to x 5, 4, 3, 2, 1.
#[test]
fn dmg_bgp_blend_follows_the_fine_scroll() {
    for scx in 0..=4u8 {
        let last = 5 - usize::from(scx);
        let want: String = (0..16).map(|x| if x <= last { '#' } else { '.' }).collect();
        assert_eq!(black(bgp_line(scx, 0xFF, 0x00, 102)), want, "scx {scx}");
    }
}

/// The first pixel is latched past the write's strobe: when it pops on the
/// blend dot it shows the written value, and when it pops a dot before it
/// shows the old one.
///
/// Age `m3-bg-bgp-dmgC.png`: line 9 (`$FF` → `$E4` at `p` = 98, SCX 1) and
/// line 21 (at 102, SCX 5) are white from x 0; line 32 (`$E4` → `$FF` at 98,
/// SCX 0) and line 44 (at 102, SCX 4) are white at x 0 and black from x 1.
/// Gambatte `dmgpalette_during_m3_scx1_4` [dmg08] (`$FF` → `$00` at 98, SCX
/// 1): no black column at the left edge.
#[test]
fn dmg_first_pixel_shows_no_bgp_blend() {
    assert_eq!(black(bgp_line(1, 0xFF, 0x00, 98)), "................");
    assert_eq!(black(bgp_line(5, 0xFF, 0x00, 102)), "................");
    assert_eq!(black(bgp_line(0, 0x00, 0xFF, 98)), ".###############");
    assert_eq!(black(bgp_line(4, 0x00, 0xFF, 102)), ".###############");
    assert_eq!(black(bgp_line(1, 0x00, 0xFF, 98)), "################");
}

/// The first pixel is latched past the write of its own dot for every
/// palette it reads: an OBP0 write whose blend falls on pixel 0 shows the
/// written value there, as BGP does (`dmg_first_pixel_shows_no_bgp_blend`).
/// No capture puts an object-palette bit on pixel 0; the latch is the
/// pixel's, not one register's. An X 8 object holds the line eleven dots, so
/// pixel 0 pops on dot 108.
#[test]
fn dmg_first_pixel_takes_obp_past_its_dot_write() {
    let row = |start: u16| {
        let mut ppu = dmg_on(0x93);
        ppu.write(0xFF47, 0x00);
        ppu.write(0xFF48, 0x0C); // colour 1 black
        set_tile_row(&mut ppu, 0, 1, 0, 0xFF, 0x00); // solid colour 1
        sprite(&mut ppu, 0, LINE + 16, 8, 1, 0);
        write_from(&mut ppu, start, 0xFF48, 0x00);
        black(drawn(ppu))
    };
    assert_eq!(
        row(102),
        "................",
        "sampled at 108: pixel 0 shows the written value"
    );
    assert_eq!(
        row(101),
        "................",
        "sampled at 107: written before pixel 0"
    );
    assert_eq!(
        row(103),
        "##..............",
        "sampled at 109: pixel 1 blends"
    );
}

/// The blend dot is a fixed distance from the write M-cycle, whatever dot
/// the M-cycle starts on.
#[test]
fn dmg_palette_write_has_no_dot_parity_term() {
    let row = |start: u16| {
        let mut ppu = dmg_on(0x91);
        ppu.write(0xFF47, 0xFF);
        write_from(&mut ppu, start, 0xFF47, 0x00);
        black(drawn(ppu))
    };
    assert_eq!(row(92), "##..............");
    assert_eq!(row(93), "###.............");
    assert_eq!(row(94), "####............");
}
