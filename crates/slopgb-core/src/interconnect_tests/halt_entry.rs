// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — HALT entry, the first gated M-cycle, the HBlank-DMA
//! gate and the IF / STAT write commit (docs/rederivation/
//! interrupts-halt-stop.md "HALT", "Write commit `W`").

use super::*;

/// The M-cycle index, counted from the LCD enable, whose tick first leaves
/// `bit` set in IF (`setup` arms the source on a machine built by `build`).
fn first_rise(build: fn() -> Interconnect, setup: fn(&mut Interconnect), bit: u8) -> u32 {
    let mut b = build();
    setup(&mut b);
    b.write(0xFF40, 0x91);
    // Skip the LCD-on line's own events.
    ticks(&mut b, 120);
    b.intf = 0;
    for n in 121..20_000 {
        b.tick();
        if b.intf & bit != 0 {
            return n;
        }
    }
    panic!("no rise of {bit:#04x}");
}

/// A machine with `setup` applied and the LCD enabled, `n` M-cycles on, IF
/// clear: its next tick is M-cycle `n + 1` of [`first_rise`]'s count.
fn at(build: fn() -> Interconnect, setup: fn(&mut Interconnect), n: u32) -> Interconnect {
    let mut b = build();
    setup(&mut b);
    b.write(0xFF40, 0x91);
    ticks(&mut b, 120);
    b.intf = 0;
    ticks(&mut b, n - 120);
    b
}

fn dmg() -> Interconnect {
    ic(Model::Dmg)
}

fn cgb_ds() -> Interconnect {
    let mut b = ic_cgb_mode();
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, true));
    b
}

fn mode0_source(b: &mut Interconnect) {
    b.ie = 0x02;
    b.write(0xFF41, 0x08);
}

fn lyc_source(b: &mut Interconnect) {
    b.ie = 0x02;
    b.write(0xFF45, 2);
    b.write(0xFF41, 0x40);
}

/// HALT's entry decision is taken at the sample of the M-cycle after its
/// fetch: in single speed it already sees the mode-0 STAT rise that cycle
/// brings, one M-cycle ahead of IF (`halt/late_m0irq_halt_dec_scx2_2` halts
/// not, `late_m0irq_halt_m0stat_scx3_{2a,2b}` halt).
#[test]
fn halt_entry_sees_the_next_m_cycles_mode0_rise() {
    for model_build in [dmg as fn() -> Interconnect, ic_cgb_mode] {
        let rise = first_rise(model_build, mode0_source, 0x02);
        let mut b = at(model_build, mode0_source, rise - 1);
        assert_eq!(b.pending(), 0);
        assert_eq!(b.pending_halt_entry(), 0x02, "the rise one M-cycle ahead");
        let mut b = at(model_build, mode0_source, rise - 2);
        assert_eq!(b.pending_halt_entry(), 0, "two M-cycles ahead: halts");
    }
}

/// The entry decision does not look ahead for other sources, nor for the
/// mode-0 rise in double speed: those are left to the wake check (oracle
/// only, docs/rederivation/interrupts-halt-stop.md "Implementation status").
#[test]
fn halt_entry_leaves_other_rises_to_the_wake_check() {
    let rise = first_rise(dmg, lyc_source, 0x02);
    let mut b = at(dmg, lyc_source, rise - 1);
    assert_eq!(b.pending_halt_entry(), 0, "LYC");
    let rise = first_rise(cgb_ds, mode0_source, 0x02);
    let mut b = at(cgb_ds, mode0_source, rise - 1);
    assert_eq!(b.pending_halt_entry(), 0, "double-speed mode 0");
}

/// The first wake check after the core clock gates sees only the bits that
/// stood before its M-cycle, on the DMG family too: a first-half rise in that
/// M-cycle wakes one M-cycle later, while the same rise wakes in its own
/// M-cycle once the gate has held a while (oracle only).
#[test]
fn the_first_gated_m_cycle_sees_only_older_bits() {
    let rise = first_rise(dmg, mode0_source, 0x02);
    let mut b = at(dmg, mode0_source, rise - 1);
    b.set_cpu_halted(true);
    b.tick();
    assert_eq!(b.pending(), 0x02);
    assert_eq!(b.pending_halt_wake_mid(), 0, "first gated M-cycle");
    b.tick();
    assert_eq!(b.pending_halt_wake_mid(), 0x02);

    let mut b = at(dmg, mode0_source, rise - 2);
    b.set_cpu_halted(true);
    b.tick();
    assert_eq!(b.pending_halt_wake_mid(), 0);
    b.tick();
    assert_eq!(b.pending_halt_wake_mid(), 0x02, "a later gated M-cycle");
}

/// A HALT that does not hold gates the HBlank-DMA trigger off for the
/// M-cycle after its prefetch (`dma/hdma_late_if_and_ie_halt_{1,2}`): the
/// entry decision hands the VRAM DMA engine its unheld-HALT countdown, whose
/// tick at the end of that M-cycle requests nothing.
#[test]
fn a_halt_that_does_not_hold_gates_the_hblank_trigger() {
    let mut b = ic_cgb_mode();
    b.ie = 0x01;
    b.intf = 0x01;
    assert_ne!(b.pending_halt_entry(), 0);
    assert_eq!(b.vram_dma.unheld_halt, 2, "before HALT's prefetch M-cycle");
    b.tick();
    assert_eq!(b.vram_dma.unheld_halt, 1, "before the M-cycle after it");
    b.tick();
    assert_eq!(b.vram_dma.unheld_halt, 0);
}

/// An IF write takes effect one dot into the next M-cycle on every model, a
/// STAT write on the CGB in single speed only: that dot's PPU work runs with
/// the write and the next M-cycle skips it (`m2int_m0irq_scx{3,4}_ifw_*`,
/// `m0enable/disable_scx{0,1}` [cgb04c]).
#[test]
fn if_and_stat_writes_run_one_dot_ahead() {
    let dot = |b: &Interconnect| {
        let (line, dot) = b.ppu.scan_pos();
        u32::from(line) * 456 + u32::from(dot)
    };
    for (model, addr, ds, lead) in [
        (Model::Dmg, 0xFF0F, false, 1),
        (Model::Dmg, 0xFF41, false, 0),
        (Model::Cgb, 0xFF0F, false, 1),
        (Model::Cgb, 0xFF41, false, 1),
        (Model::Cgb, 0xFF0F, true, 1),
        (Model::Cgb, 0xFF41, true, 0),
    ] {
        let mut b = if model == Model::Cgb {
            ic_cgb_mode()
        } else {
            ic(model)
        };
        if ds {
            b.write(0xFF4D, 0x01);
            assert!(b.stop(0x0000, true));
        }
        b.write(0xFF40, 0x91);
        ticks(&mut b, 200);
        let per_m = if ds { 2 } else { 4 };
        let d0 = dot(&b);
        b.write(addr, 0x00);
        assert_eq!(dot(&b) - d0, per_m + lead, "{model:?} {addr:04X} ds {ds}");
        b.tick();
        assert_eq!(
            dot(&b) - d0,
            2 * per_m,
            "{model:?} {addr:04X} ds {ds}: repaid"
        );
    }
}

/// The run-ahead dot is part of the state at the instruction boundary that
/// follows the write.
#[test]
fn a_write_commit_lead_survives_a_save_state() {
    let mut b = ic_cgb_mode();
    b.write(0xFF40, 0x91);
    ticks(&mut b, 200);
    b.write(0xFF0F, 0x00);
    let mut w = crate::state::Writer::new();
    b.write_state(&mut w);
    let bytes = w.into_vec();
    let mut c = ic_cgb_mode();
    c.read_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    b.tick();
    c.tick();
    assert_eq!(b.ppu.scan_pos(), c.ppu.scan_pos());
}

/// A run-ahead count out of range in a loaded state ends with its M-cycle
/// instead of holding the PPU back for good.
#[test]
fn an_out_of_range_lead_count_ends_with_its_m_cycle() {
    let mut b = ic_cgb_mode();
    b.write(0xFF40, 0x91);
    ticks(&mut b, 200);
    let mut w = crate::state::Writer::new();
    b.write_irq_halt_stop_state(&mut w);
    let mut bytes = w.into_vec();
    bytes[0] = 9;
    b.read_irq_halt_stop_state(&mut crate::state::Reader::new(&bytes))
        .unwrap();
    b.tick();
    let after_one = b.ppu.scan_pos();
    b.tick();
    assert_ne!(b.ppu.scan_pos(), after_one, "the PPU runs again");
}
