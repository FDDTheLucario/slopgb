// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — subdot tests (split for file size).

use super::*;

/// OAM accessibility after the mode-3→mode-0 unblock: by the M-cycle where
/// the m0 IRQ is dispatch-visible (`line_render_done` set), the back-dated
/// flip has already opened OAM, so a CPU OAM read at that M-cycle's cc+2 phase
/// returns the unblocked value on both SCX geometries. Accessibility is pinned
/// by gambatte `oam_access/postread_*`.
#[test]
fn oam_read_unblocks_by_the_m0_dispatch_mcycle() {
    for scx in [0u8, 1] {
        let mut b = ic(Model::Dmg);
        b.write(0xFF43, scx);
        b.write(0xFF41, 0x08); // hblank STAT source
        b.write(0xFF40, 0x91);
        let rise = 452 + 254 + u32::from(scx);
        ticks(&mut b, rise.div_ceil(4) - 1);
        b.tick(); // the M-cycle whose flip lands the unblock
        assert_eq!(b.intf & 0x02, 0x02, "scx {scx}: m0 IRQ dispatch-visible");
        assert!(!b.ppu.oam_read_blocked(), "scx {scx}: end view unblocked");
        assert_eq!(
            b.read_no_tick(0xFE00),
            0x00,
            "scx {scx}: OAM read unblocked"
        );
        b.tick();
        assert_eq!(b.read_no_tick(0xFE00), 0x00, "scx {scx}: still unblocked");
    }
}

/// VRAM unblocks on the same mode-3→mode-0 edge as OAM: by the M-cycle where
/// the back-dated flip has opened VRAM, a CPU VRAM read at cc+2 returns the
/// unblocked value on both SCX geometries. Accessibility is pinned by gambatte
/// `vram_m3/postread_*`.
#[test]
fn vram_read_unblocks_by_the_m0_dispatch_mcycle() {
    for scx in [0u8, 1] {
        let mut b = ic(Model::Dmg);
        b.write(0xFF43, scx);
        b.write(0xFF41, 0x08);
        b.write(0xFF40, 0x91);
        let rise = 452 + 254 + u32::from(scx);
        ticks(&mut b, rise.div_ceil(4) - 1);
        b.tick();
        assert!(!b.ppu.vram_read_blocked(), "scx {scx}: end view unblocked");
        let direct = b.ppu.read(0x8000); // bypasses the MID override
        let via = b.read_no_tick(0x8000);
        assert_eq!(via, direct, "scx {scx}: VRAM read unblocked");
    }
}

/// A CPU VRAM write after the mode-3→mode-0 unblock lands: by the M-cycle
/// where the back-dated flip has opened VRAM, the cc+2 write is accepted on
/// both SCX geometries. Pins gambatte `vramw_m3end_*`.
#[test]
fn vram_write_lands_by_the_m0_dispatch_mcycle() {
    for scx in [0u8, 1] {
        let mut b = ic(Model::Dmg);
        b.write(0xFF43, scx);
        b.write(0xFF41, 0x08);
        b.write(0xFF40, 0x91);
        let rise = 452 + 254 + u32::from(scx);
        ticks(&mut b, rise.div_ceil(4) - 1);
        b.tick();
        let before = b.ppu.vram_read_raw(0x8000);
        let probe = before ^ 0xFF; // a value distinct from the current byte
        b.write_no_tick(0x8000, probe);
        let after = b.ppu.vram_read_raw(0x8000);
        assert_eq!(after, probe, "scx {scx}: VRAM write landed");
    }
}

/// The debugger's FF41 view is the CPU's read: both come from
/// `Ppu::derived_stat`, sampled after the M-cycle's ticks, so a debug peek
/// taken right after a CPU read of FF41 shows the byte the CPU got, on every
/// M-cycle of a frame at both speeds (the golden-safe law: the view is
/// `&self` and mirrors the real read).
#[test]
fn debug_ff41_view_equals_the_cpu_read() {
    for (model, ds) in [(Model::Dmg, false), (Model::Cgb, false), (Model::Cgb, true)] {
        let mut b = ic_lcd_on(model);
        b.double_speed = ds;
        b.ppu.set_double_speed(ds);
        for _ in 0..70_224 / 4 {
            let cpu = b.read(0xFF41);
            assert_eq!(b.debug_read(0xFF41), cpu, "{model:?} ds={ds}");
        }
    }
}

/// The debugger's LCD-off exception asks `Ppu::derived_stat` for the mode: it
/// fires on a mid-frame LCD disable (mode 0 to 3) and not in mode 1.
#[test]
fn exc_lcd_off_outside_vblank_uses_the_derived_mode() {
    let mut b = ic_lcd_on(Model::Dmg);
    b.exc_mask = crate::EXC_LCD_OFF_VBLANK;
    for want in [2u8, 3, 0] {
        while b.ppu.derived_stat() & 3 != want {
            b.tick();
        }
        b.exc_hit = None;
        b.check_exc_lcd(0xFF40, 0);
        assert_eq!(b.exc_hit, Some(0xFF40), "mode {want} fires");
    }
    while b.ppu.derived_stat() & 3 != 1 {
        b.tick();
    }
    b.exc_hit = None;
    b.check_exc_lcd(0xFF40, 0);
    assert_eq!(b.exc_hit, None, "mode 1 does not fire");
}
