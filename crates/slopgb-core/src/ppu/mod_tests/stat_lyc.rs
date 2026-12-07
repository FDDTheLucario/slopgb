// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `mod_tests` — stat tests: LYC / LY comparison group (split for file size).

use super::*;

/// The STAT engine drives SameBoy's `GB_STAT_update` rising-edge
/// model (`stat_update_tick`). With only the LYC
/// source enabled (LYC=2), the engine raises exactly one STAT IF per frame — on
/// the rising edge when the comparator reaches line 2 — and the held match
/// across the line-2→3 carryover does not re-fire (STAT blocking).
#[test]
fn stat_update_engine_fires_lyc_once_per_frame() {
    let count_lyc_if = || -> u32 {
        let mut p = dmg();
        p.write(0xFF45, 2); // LYC = 2
        p.write(0xFF41, 0x40); // LYC interrupt enable only (no mode sources)
        p.write(0xFF40, 0x91); // LCD on
        run_to(&mut p, 1, 0); // past the LCD-on glitch line
        let mut fired = 0;
        // One full frame (line 1 → line 1 next frame is ~154 lines of dots).
        for _ in 0..(154 * 456) {
            if p.tick() & 0x02 != 0 {
                fired += 1;
            }
        }
        fired
    };
    assert_eq!(count_lyc_if(), 1, "one LYC=2 STAT IF per frame");
}

#[test]
fn lyc_event_fires_despite_hblank_enable() {
    // gambatte lcdirq_precedence/lycirq_ly44_lcdstat48: with the
    // mode-0 source enabled alongside LYC, the LYC event of its line
    // still raises IF — the sources are independent events, not a
    // wired-OR level (LycIrq::doEvent is blocked by the m2 enable
    // only on visible lines, never by m0).
    let mut p = dmg();
    p.write(0xFF45, 68);
    p.write(0xFF41, 0x48); // LYC + mode-0 sources
    p.write(0xFF40, 0x81);
    run_to(&mut p, 67, 400); // past line 67's m0 event
    let ifs = run_to(&mut p, 68, 8);
    assert_eq!(ifs & IF_STAT, IF_STAT, "LYC event fires under m0 enable");
}

#[test]
fn cgb_stat_disable_in_event_leadin_still_fires() {
    // gambatte lycEnable/ff41_disable_2 (dmg08_out0_cgb04c_out2): a
    // STAT write committing in the last M-cycle before the LYC event
    // does not reach the event's delayed enable copy on CGB
    // (LycIrq::regChange `time_ - cc > 2`); on DMG it does.
    for (model, expect) in [(Model::Dmg, 0), (Model::Cgb, 0)] {
        let mut p = Ppu::new(model);
        p.write(0xFF45, 68);
        p.write(0xFF41, 0x48);
        p.write(0xFF40, 0x81);
        run_to(&mut p, 67, 400);
        run_to(&mut p, 68, 0);
        p.write(0xFF41, 0x00); // disable committing at (68,0)
        let ifs = run_to(&mut p, 68, 8);
        assert_eq!(ifs & IF_STAT, expect, "{model:?}");
    }
}

#[test]
fn dmg_ff45_write_in_event_leadin_misses_event() {
    // gambatte lycEnable/lyc153_late_ff45_enable_3 (dmg08_outE0): an
    // FF45 write committing at the line-start M-cycle cannot reach
    // that line's LYC event on DMG either (LycIrq::regChange
    // `time_ - cc > 4 || timeSrc != time_`), and the write trigger
    // sees the old value still matching the held compare ("lyc flag
    // never goes low -> no trigger").
    let mut p = dmg();
    p.write(0xFF45, 152);
    p.write(0xFF41, 0x40);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 152, 300); // past the (152,4) event
    run_to(&mut p, 153, 0);
    p.write(0xFF45, 153); // commits at (153,0)
    let ifs = run_to(&mut p, 153, 8);
    assert_eq!(ifs & IF_STAT, 0, "protected write misses the 153 event");
}

#[test]
fn ly153_reads_zero_from_dot_4() {
    let mut p = dmg();
    p.write(0xFF40, 0x81);
    run_to(&mut p, 153, 3);
    assert_eq!(p.read(0xFF44), 153);
    p.tick();
    assert_eq!(p.read(0xFF44), 0);
    run_to(&mut p, 0, 0);
    assert_eq!(p.read(0xFF44), 0);
}

#[test]
fn ly153_lyc153_compare_window() {
    let mut p = dmg();
    p.write(0xFF45, 153);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 153, 3);
    assert_eq!(p.read(0xFF41) & 4, 4); // 153 compare set dots 0-3
    p.tick();
    assert_eq!(p.read(0xFF41) & 4, 0); // drops to no-match from dot 4
    tick_n(&mut p, 3);
    assert_eq!(p.read(0xFF41) & 4, 0);
    p.tick();
    assert_eq!(p.read(0xFF41) & 4, 0); // dots 8-11 no match
    tick_n(&mut p, 4);
    assert_eq!(p.read(0xFF41) & 4, 0); // dot 12+: compare vs 0
}

#[test]
fn lyc_compare_invalid_first_4_dots_of_line() {
    let mut p = dmg();
    p.write(0xFF45, 2);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 2, 0);
    assert_eq!(p.read(0xFF41) & 4, 4); // compares line 2 from dot 0
    tick_n(&mut p, 3);
    assert_eq!(p.read(0xFF41) & 4, 4); // state(2,3) still matching
    p.tick();
    assert_eq!(p.read(0xFF41) & 4, 4); // state(2,4)
}

/// An FF41 write that enables a source whose condition is already met fires the
/// STAT IF exactly ONCE. SameBoy computes the write-fire through
/// `GB_STAT_update` (the rising-edge engine) after `write_stat` (`display.c`);
/// the write is placed on the one STAT line (`Ppu::stat_write_lands`), so the
/// next dot-clocked `stat_update_tick` finds it already high.
#[test]
fn ff41_enable_lyc_fires_once() {
    let count = || -> u32 {
        let mut p = dmg();
        p.write(0xFF45, 2); // LYC = 2
        p.write(0xFF40, 0x91);
        run_to(&mut p, 2, 100); // line 2 (LYC matches), mode-3 region
        let w = p.write(0xFF41, 0x40); // enable the LYC source
        let mut fires = u32::from(w & 2 != 0);
        for _ in 0..12 {
            if p.tick() & 2 != 0 {
                fires += 1;
            }
        }
        fires
    };
    assert_eq!(
        count(),
        1,
        "one IF (the rising-edge engine, no write-trigger double-fire)"
    );
}

/// An FF45 (LYC) write that creates a match fires the STAT IF exactly ONCE:
/// the DMG write is seen by the next dot's compare
/// (`Ppu::derived_lyc_write`), whose rising edge is the one IF.
#[test]
fn ff45_match_fires_once() {
    let count = || -> u32 {
        let mut p = dmg();
        p.write(0xFF40, 0x91);
        p.write(0xFF41, 0x40); // enable the LYC source
        run_to(&mut p, 5, 100); // line 5, mode-3 region, no match yet
        let w = p.write(0xFF45, 5); // create the LYC=5 match
        let mut fires = u32::from(w & 2 != 0);
        for _ in 0..12 {
            if p.tick() & 2 != 0 {
                fires += 1;
            }
        }
        fires
    };
    assert_eq!(count(), 1, "one IF, from the compare's rising edge");
}

/// `stat_update_tick` HOLDS `lyc_interrupt_line` from the dot after the LY
/// change to the line's own compare at `p (3, 4]`
/// (`line_clock::lyc_compare_held`). So a late FF45 write whose new LYC equals
/// the previous line's number raises NO fresh LYC edge there
/// (`lyc0_late_ff45_enable_3`, `lycwirq_trigger_ly00_stat50_2`). This pins the
/// hold: a freshly-set LYC matching the previous line with the latch low must
/// stay low across the line start and raise no IF (a legitimate LYC=N-1
/// *tail* is already latched true at line N-1, so the hold preserves it —
/// tested by the steady-state family rows).
#[test]
fn lyc_latch_holds_across_line_start_carryover() {
    let mut p = dmg();
    p.write(0xFF40, 0x91); // LCD on
    p.write(0xFF41, 0x40); // LYC source enabled (OAM/mode sources off)
    // Line 5 dot 0: the previous line is 4. LYC is still 0 (default), so the
    // latch is low (line 4 never matched).
    run_to(&mut p, 5, 0);
    assert!(
        !p.lyc_interrupt_line,
        "latch low entering line 5 (LYC=0, no match)"
    );
    // Simulate the late write landing at the line-5 start: LYC := 4, the
    // previous line's number. With the hold the engine must NOT re-latch it
    // across the line start — no spurious edge.
    p.lyc = 4;
    let mut fires = 0u32;
    for _ in 0..6 {
        // dots 1..6 — covers the hold and the line's compare (5 ≠ LYC 4 →
        // stays low).
        if p.tick() & 2 != 0 {
            fires += 1;
        }
        assert!(
            !p.lyc_interrupt_line,
            "latch held low across line-start carryover at line {} dot {}",
            p.line, p.dot
        );
    }
    assert_eq!(
        fires, 0,
        "no spurious LYC STAT edge during the line-start carryover"
    );
}

/// Write-coherence guard — an FF40 LCD-enable that raises the STAT line (LYC
/// source pre-enabled, LY=0=LYC matches on the glitch line) fires the STAT IF
/// exactly ONCE: the enabling write raises it (`Ppu::derived_lcd_on`) and the
/// dot-clocked `stat_update_tick` finds the line already high on the glitch
/// line, where the comparator keeps comparing LY 0. A future change that made
/// the engine re-edge the match there would double-fire and trip here.
#[test]
fn ff40_enable_lyc_match_fires_once() {
    let count = || -> u32 {
        let mut p = dmg();
        p.write(0xFF45, 0); // LYC = 0 (matches LY=0 on the enable glitch line)
        p.write(0xFF41, 0x40); // enable the LYC source (LCD still off)
        let w = p.write(0xFF40, 0x91); // enable the LCD → STAT line rises
        let mut fires = u32::from(w & 2 != 0);
        for _ in 0..12 {
            if p.tick() & 2 != 0 {
                fires += 1;
            }
        }
        fires
    };
    assert_eq!(count(), 1, "one IF (no StatUpdate double-fire)");
}

#[test]
fn lyc_flag_frozen_while_lcd_off() {
    let mut p = dmg();
    p.write(0xFF41, 0x40);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 144, 10);
    p.write(0xFF45, 0x90); // LY = LYC = 144
    p.tick();
    assert_eq!(p.read(0xFF41), 0xC5); // cmp set, mode 1 (vblank)
    p.write(0xFF40, 0x01); // LCD off
    assert_eq!(p.read(0xFF41), 0xC4, "flag retained");
    assert_eq!(p.write(0xFF45, 0x01), 0, "comparison clock stopped: no IRQ");
    assert_eq!(p.read(0xFF41), 0xC4, "comparison clock stopped");
    assert_eq!(p.write(0xFF40, 0x81), 0); // LCD on: LY=0 vs LYC=1
    assert_eq!(p.read(0xFF41), 0xC0);
}

#[test]
fn lyc_no_edge_when_comparison_unchanged_across_off_on() {
    let mut p = dmg();
    p.write(0xFF41, 0x40);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 144, 10);
    p.write(0xFF45, 0x90);
    p.tick();
    p.write(0xFF40, 0x01);
    p.write(0xFF45, 0x00); // will match LY=0 on enable
    assert_eq!(p.read(0xFF41), 0xC4);
    assert_eq!(p.write(0xFF40, 0x81), 0, "no edge: flag stayed set");
    assert_eq!(p.read(0xFF41), 0xC4);
}

#[test]
fn lyc_irq_on_lcd_enable() {
    let mut p = dmg();
    p.write(0xFF41, 0x40);
    p.write(0xFF45, 0x00);
    p.write(0xFF40, 0x81);
    run_to(&mut p, 144, 10);
    p.write(0xFF40, 0x01); // off with cmp clear (LY=144 vs 0)
    assert_eq!(p.read(0xFF41), 0xC0);
    // On: LY=0 vs LYC=0 -> rising edge.
    assert_eq!(
        p.write(0xFF40, 0x81),
        0x02,
        "stat_lyc_onoff round 4: IRQ in the enabling write's cycle"
    );
    assert_eq!(p.read(0xFF41), 0xC4);
}
