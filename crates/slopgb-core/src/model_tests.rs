// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Unit tests split out of `model.rs` for the file-size rule;
//! compiled as `super::tests` via the `#[path]` attribute.

use super::*;

const ALL: [Model; 8] = [
    Model::Dmg0,
    Model::Dmg,
    Model::Mgb,
    Model::Sgb,
    Model::Sgb2,
    Model::Cgb,
    Model::CgbE,
    Model::Agb,
];

#[test]
fn is_cgb_only_for_color_models() {
    for m in ALL {
        assert_eq!(
            m.is_cgb(),
            matches!(m, Model::Cgb | Model::CgbE | Model::Agb),
            "{m:?}"
        );
    }
}

/// `is_sgb` gates the PPU's SGB view, the coprocessor slot, and the save-state
/// cross-model check — it must name exactly the two Super Game Boy models.
#[test]
fn is_sgb_only_for_super_game_boy_models() {
    for m in ALL {
        assert_eq!(m.is_sgb(), matches!(m, Model::Sgb | Model::Sgb2), "{m:?}");
    }
}

/// Register values straight from the boot_regs-* assertions.
#[test]
fn cpu_registers_match_boot_regs_tests() {
    let cases: [(Model, [u8; 8]); 8] = [
        (
            Model::Dmg0,
            [0x01, 0x00, 0xFF, 0x13, 0x00, 0xC1, 0x84, 0x03],
        ),
        (Model::Dmg, [0x01, 0xB0, 0x00, 0x13, 0x00, 0xD8, 0x01, 0x4D]),
        (Model::Mgb, [0xFF, 0xB0, 0x00, 0x13, 0x00, 0xD8, 0x01, 0x4D]),
        (Model::Sgb, [0x01, 0x00, 0x00, 0x14, 0x00, 0x00, 0xC0, 0x60]),
        (
            Model::Sgb2,
            [0xFF, 0x00, 0x00, 0x14, 0x00, 0x00, 0xC0, 0x60],
        ),
        (Model::Cgb, [0x11, 0x80, 0x00, 0x00, 0x00, 0x08, 0x00, 0x7C]),
        (
            Model::CgbE,
            [0x11, 0x80, 0x00, 0x00, 0x00, 0x08, 0x00, 0x7C],
        ),
        (Model::Agb, [0x11, 0x00, 0x01, 0x00, 0x00, 0x08, 0x00, 0x7C]),
    ];
    for (m, [a, f, b, c, d, e, h, l]) in cases {
        let s = m.post_boot_state();
        assert_eq!(
            [s.a, s.f, s.b, s.c, s.d, s.e, s.h, s.l],
            [a, f, b, c, d, e, h, l],
            "{m:?}"
        );
        assert_eq!(s.sp, 0xFFFE, "{m:?}");
        assert_eq!(s.pc, 0x0100, "{m:?}");
    }
}

/// The DIV counter must sit at an M-cycle boundary (≡ 0 mod 4): CPU and
/// DIV share the crystal from reset and DIV writes land on cycle ends.
#[test]
fn div_counter_is_m_cycle_aligned() {
    for m in ALL {
        assert_eq!(m.post_boot_state().div_counter % 4, 0, "{m:?}");
    }
}

/// Encode the boot_div oracle: read k M-cycles after hand-off (each
/// M-cycle ticks DIV by 4 before the access) must land "immediately
/// after an increment" of the expected DIV value.
#[test]
fn div_counter_satisfies_boot_div_read_windows() {
    // (model, M-cycle of the first DIV read, expected DIV high byte)
    // boot_div read cycle = 5 (header NOP+JP) + nops + 3 (LDH).
    let cases = [
        (Model::Dmg0, 5 + 45 + 3, 0x19u16),
        (Model::Dmg, 5 + 6 + 3, 0xAC),
        (Model::Mgb, 5 + 6 + 3, 0xAC),
        (Model::Cgb, 5 + 27 + 3, 0x27),
        (Model::Agb, 5 + 26 + 3, 0x27),
    ];
    for (m, mcycles, hi) in cases {
        let r1 = m.post_boot_state().div_counter.wrapping_add(4 * mcycles);
        assert_eq!(r1 >> 8, hi, "{m:?}: first read high byte");
        assert!(r1 & 0xFF < 4, "{m:?}: read not right after the increment");
        // The third read (M1 + 127, the 56-nop variant) lands
        // "immediately before" an increment and must still read hi+1.
        assert_eq!((r1 + 508) >> 8, hi + 1, "{m:?}: phase probe value");
        assert!(
            (r1 + 508) & 0xFF >= 0xFC,
            "{m:?}: phase probe not right before the increment"
        );
    }
}

/// SGB DIV base: boot_div-S (zeros=443, send phase 7, first DIV read at
/// M-cycle 41 must observe $D9 right after an increment → hand-off counter
/// $D85C) and boot_div2-S (zeros=439, phase 3, read at M-cycle 45 → $D84C)
/// both put the phase-0 hand-off at $D840, the value the dumped boot ROMs
/// give (`interconnect::sgb_send_phase`).
#[test]
fn sgb_div_base_matches_both_checksum_roms() {
    for m in [Model::Sgb, Model::Sgb2] {
        let base = m.post_boot_state().div_counter;
        assert_eq!(base, 0xD840, "{m:?}");
        let phase = |zeros: u16| (zeros + 4) % 8;
        assert_eq!(base.wrapping_add(4 * phase(443)), 0xD85C);
        assert_eq!(base.wrapping_add(4 * phase(439)), 0xD84C);
    }
}

/// hwio invariants the interconnect relies on.
#[test]
fn hwio_tables_are_well_formed() {
    for m in ALL {
        let s = m.post_boot_state();
        let addr_of = |a: u16| s.hwio.iter().position(|&(x, _)| x == a);
        let value_of = |a: u16| s.hwio.iter().find(|&&(x, _)| x == a).map(|&(_, v)| v);
        // NR52 power-on must precede every other APU write.
        let nr52 = addr_of(0xFF26).expect("NR52 in table");
        for (i, &(a, _)) in s.hwio.iter().enumerate() {
            if (0xFF10..=0xFF25).contains(&a) || (0xFF30..=0xFF3F).contains(&a) {
                assert!(i > nr52, "{m:?}: APU write {a:04X} before NR52");
            }
        }
        // LCDC must NOT be in the table (the interconnect performs the
        // LCD warmup itself), DMA reg must be.
        assert!(addr_of(0xFF40).is_none(), "{m:?}: LCDC in hwio table");
        assert!(addr_of(0xFF46).is_some(), "{m:?}: FF46 missing");
        assert_eq!(value_of(0xFF0F), Some(0xE1), "{m:?}: IF");
        assert_eq!(value_of(0xFF47), Some(0xFC), "{m:?}: BGP");
        // P1 select bits: DMG-family selects both columns (reads $CF),
        // SGB/CGB deselect both (reads $FF).
        let p1 = value_of(0xFF00).unwrap();
        match m {
            Model::Dmg0 | Model::Dmg | Model::Mgb => assert_eq!(p1, 0x00, "{m:?}"),
            _ => assert_eq!(p1, 0x30, "{m:?}"),
        }
    }
}

/// LCD phase windows derived from the boot_hwio LY/STAT reads.
#[test]
fn lcd_phase_is_inside_the_boot_hwio_window() {
    for m in ALL {
        let p0 = m.post_boot_state().lcd_phase_dots;
        assert!(p0 < 70224, "{m:?}: not a frame position");
        assert_eq!(p0 % 4, 0, "{m:?}: not M-cycle aligned");
    }
    // DMG ABC/MGB/SGB: STAT=$80 at +4556 dots, LY=$0A at +4760.
    for m in [Model::Dmg, Model::Mgb] {
        let p0 = m.post_boot_state().lcd_phase_dots;
        assert!((70028..70224).contains(&p0) || p0 < 8, "{m:?}: {p0}");
    }
    // Inside that window the gbmicrotest poweron_stat/ly/oam/vram
    // comment tables (captured on DMG-CPU-08) pin the hand-off to
    // exactly 60 dots before the start of line 0: 70224 - 60 = 70164.
    for m in [Model::Dmg, Model::Mgb] {
        assert_eq!(m.post_boot_state().lcd_phase_dots, 70164, "{m:?}");
    }
    // SGB/SGB2: no LCD row (boot_hwio-S masks LY/STAT); the dumped boot ROMs
    // hand off at line 153 dot 136 plus the send phase.
    for m in [Model::Sgb, Model::Sgb2] {
        assert_eq!(m.post_boot_state().lcd_phase_dots, 153 * 456 + 136, "{m:?}");
    }
    // DMG0: STAT=$83 (mode 3, line 1) at +4556, LY=$01 at +4760.
    let p0 = Model::Dmg0.post_boot_state().lcd_phase_dots;
    let pos = (p0 + 4556) % 70224;
    assert!((456 + 84..456 + 256).contains(&pos), "DMG0: {p0}");
}

/// The colour boot ROM's hand-off, from the rows that bound it. A position
/// is `(line, p)`: `p` is the read sample of the hand-off M-cycle on that
/// line's clock, the PPU dot at the M-cycle's start plus 6
/// (`docs/hardware-state/line-start-timeline.md`; gauge in
/// `docs/rederivation/boot-and-power-on-data.md` §S1). Each row is a
/// one-M-cycle rung of a read ladder and bounds `p` on the hand-off line,
/// both ends inclusive (bounds worked in
/// `docs/rederivation/boot-and-power-on-data/handoff-rows.tsv`).
/// `lcd_phase_dots` holds the DMG-cart hand-off; the caller hands a
/// CGB-flagged cart off `0x7DC` dots earlier.
#[test]
fn cgb_cart_handoff_is_line_144_dot_164() {
    let at = |frame_dot: u32| (frame_dot / 456, frame_dot % 456 + 6);
    // CPU CGB C, CGB-flagged cart: gambatte display_startstate, the STAT
    // read in mode 3 (87) or mode 0 (84) of line 0.
    let cgb_cart_rows = [
        ("stat_1_cgb04c_out87", 0, 170),
        ("stat_2_cgb04c_out84", 167, 461),
        ("stat_scx2_1_cgb04c_out87", 0, 172),
        ("stat_scx2_2_cgb04c_out84", 169, 461),
        ("stat_scx3_1_cgb04c_out87", 0, 173),
        ("stat_scx3_2_cgb04c_out84", 170, 461),
        ("stat_scx5_1_cgb04c_out87", 0, 171),
        ("stat_scx5_2_cgb04c_out84", 168, 461),
    ];
    // AGS, DMG cart with a non-Nintendo licensee: the readings in the AGS
    // notes of gbmicrotest `002-vram_locked.s` (LY, STAT) and
    // `000-oam_lock.s` (OAM locked or open), by the note's delay.
    let ags_dmg_cart_rows = [
        ("vram_locked 474 LY", 356, 362),
        ("vram_locked 475 LY", 359, 461),
        ("vram_locked 475 STAT", 0, 365),
        ("vram_locked 476 STAT", 359, 461),
        ("vram_locked 587 STAT", 0, 365),
        ("vram_locked 588 STAT", 359, 461),
        ("oam_lock 585", 0, 365),
        ("oam_lock 586", 362, 461),
        ("oam_lock 649", 0, 363),
        ("oam_lock 650", 360, 461),
    ];
    let inside = |(line, p): (u32, u32), want_line: u32, rows: &[(&str, u32, u32)]| {
        assert_eq!(line, want_line, "hand-off line");
        for &(row, lo, hi) in rows {
            assert!((lo..=hi).contains(&p), "{row}: p {p} outside {lo}..={hi}");
        }
    };

    for m in [Model::Cgb, Model::CgbE] {
        let cgb_cart = at(m.post_boot_state().lcd_phase_dots - 0x7DC);
        assert_eq!(cgb_cart, (144, 170), "{m:?}: line 144, dot 164");
        inside(cgb_cart, 144, &cgb_cart_rows);
    }

    // The AGB's boot ROM adds one `inc b` (Pan Docs, Power Up Sequence)
    // after the last LCD wait: one M-cycle later on either cart.
    let agb = Model::Agb.post_boot_state().lcd_phase_dots;
    assert_eq!(at(agb - 0x7DC), (144, 174), "AGB, CGB cart");
    inside(at(agb), 148, &ags_dmg_cart_rows);

    // CPU CGB C, DMG cart: the AGS reading less the `inc b`. Two builds of
    // `stat_irq_blocking` [Cgb] poll FF41 on a 32-dot grid and each fails on
    // one grid phase of the hand-off: mooneye `acceptance/ppu` at `p` ≡ 354,
    // wilbertpol `acceptance/gpu`, which starts two M-cycles sooner (`di`
    // where the other has `ld sp`), at ≡ 362 (mod 32). 358 passes both; 362,
    // where the CGB would sit if the AGB's `inc b` moved only the divider,
    // fails the second.
    let cgb_dmg_cart = at(Model::Cgb.post_boot_state().lcd_phase_dots);
    assert_eq!(cgb_dmg_cart, (148, 358));
    for failing in [354, 362] {
        assert_ne!(cgb_dmg_cart.1 % 32, failing % 32);
    }
    assert_ne!(cgb_dmg_cart, at(agb), "the `inc b` moves the AGB's PPU");
}

/// The post-boot beep is the boot ROM's *second* chime note, so the frequency
/// unit runs at `$7C1` — 63 M-cycles per duty step — and the duty position it
/// has reached at hand-off is the model's `beep_duty_advance`. Both are pinned
/// by gambatte `sound/ch1_init_pos_1..8`; see docs/hardware-state/apu.md.
#[test]
fn post_boot_beep_frequency_and_duty_phase() {
    for m in ALL {
        let s = m.post_boot_state();
        let val = |addr| {
            s.hwio
                .iter()
                .rev()
                .find(|(a, _)| *a == addr)
                .map(|(_, v)| *v)
        };
        assert_eq!(val(0xFF13), Some(0xC1), "{m:?}: NR13 is the second chime");
        let freq = (u16::from(val(0xFF14).unwrap() & 7) << 8) | u16::from(val(0xFF13).unwrap());
        assert_eq!(freq, 0x7C1, "{m:?}");
        // (2048 - freq) * 4 T per duty step, 8 steps per cycle.
        assert_eq!((2048 - freq) * 4, 252, "{m:?}: duty step in T-cycles");
    }
    // The SGB boot writes the frequency but never triggers (NR52 reads $F0),
    // so its channel steps nothing and the advance is inert there.
    for m in [Model::Sgb, Model::Sgb2] {
        let s = m.post_boot_state();
        let nr14 = s.hwio.iter().rev().find(|(a, _)| *a == 0xFF14).unwrap().1;
        assert_eq!(nr14 & 0x80, 0, "{m:?}: no trigger");
    }
    assert_eq!(Model::Dmg.post_boot_state().beep_duty_advance, 860);
    assert_eq!(Model::Cgb.post_boot_state().beep_duty_advance, 1300);
}

/// The DIV-APU divider has been running since the boot ROM's NR52 write, so
/// hand-off lands mid-round. Pinned two-sided by gambatte
/// `sound/ch2_init_env_counter_timing_1..4`; see docs/hardware-state/apu.md.
#[test]
fn post_boot_frame_sequencer_step() {
    for m in ALL {
        assert!(m.post_boot_state().apu_div_step < 8, "{m:?}: a 3-bit step");
    }
    assert_eq!(Model::Dmg.post_boot_state().apu_div_step, 1);
}

/// Every CGB revision runs the same boot ROM hand-off (mooneye
/// `misc/boot_regs-cgb`, `misc/boot_div-cgbABCDE`), so CPU CGB E starts from
/// the CPU CGB C state field for field.
#[test]
fn cgb_e_hands_off_like_cgb_c() {
    assert_eq!(
        format!("{:?}", Model::CgbE.post_boot_state()),
        format!("{:?}", Model::Cgb.post_boot_state())
    );
}
