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

/// The CGB FF69/FF6B palette read is held at the cc+2 MID phase: the
/// pipe-end palette unblock commits at the M-cycle END (`PalAccess` =
/// phase 8, the whole-M-cycle block), so the CPU read still returns $FF for
/// the entire straddle M-cycle even though the PPU's own (end-view) palette
/// RAM has unlocked. Pins gambatte `cgbpal_m3` (the pipe-end-anchored read).
/// Anchored at `render_finished`, one dot after the m0 flip — see
/// `Ppu::pal_access_flip`.
#[test]
fn cgb_palette_read_mid_override_returns_ff() {
    let mut b = ic(Model::Cgb);
    // The palette unblock commits at the M-cycle end (`END_PHASE` =
    // `event_phase(PalAccess, ..)`), so a MID (cc+2) observer is blocked.
    b.pal_access_edge = Some(END_PHASE);
    assert_eq!(
        b.read_no_tick(0xFF69),
        0xFF,
        "BG palette read locked at cc+2 MID"
    );
    assert_eq!(
        b.read_no_tick(0xFF6B),
        0xFF,
        "OBJ palette read locked at cc+2 MID"
    );
    // The stamp is reset every machine tick (only the straddle M-cycle
    // carries it); a normal read goes to the PPU.
    b.tick();
    assert_eq!(b.pal_access_edge, None, "stamp cleared by the next tick");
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

/// `dot_phase` starts at 0 — the fixed even-cc {2,4} double-speed alignment —
/// so a fresh interconnect (no speed switch yet) matches the plain dot loop. A
/// speed switch is what would set it to the half-dot offset.
#[test]
fn dot_phase_defaults_zero() {
    for model in [Model::Dmg, Model::Cgb] {
        assert_eq!(ic(model).dot_phase, 0, "{model:?}: dot_phase starts at 0");
    }
}

/// The eighth-grid sub-cc phase comparator (`obs_pre_edge` / `edge_eighth`)
/// expresses each per-M-cycle event/observer timing in eighths of an M-cycle
/// (8 eighths = 4 cc; MID = cc+2, END = cc+4), bit-exact equivalent to the
/// plain `2 * (i + 1) > dots` half-split. Expressing it this way lets a later
/// change give an edge its own sub-dot commit offset and a read chain its own
/// sampling phase. This test pins that equivalence: every value agrees with
/// the boolean half-split.
#[test]
fn eighth_grid_predicate_matches_half_split() {
    assert_eq!(MID_PHASE, 4, "cc+2 observer = M-cycle midpoint (eighths)");
    // The dot-END commit eighth of an edge firing on dot `i`; the last
    // dot commits at 8 eighths = cc+4, the full M-cycle (tick-then-access).
    let ss: Vec<u8> = (0..4u64).map(|i| edge_eighth(i, 4)).collect();
    assert_eq!(ss, [2, 4, 6, 8], "single speed: dot-end eighths");
    let ds: Vec<u8> = (0..2u64).map(|i| edge_eighth(i, 2)).collect();
    assert_eq!(ds, [4, 8], "double speed: dot-end eighths");
    // Bit-identical to the legacy half-split for every dot of both speeds:
    // an observer sampling at MID precedes (is blocked by) an edge whose
    // dot-end commit eighth exceeds MID.
    for dots in [2u64, 4] {
        for i in 0..dots {
            assert_eq!(
                obs_pre_edge(MID_PHASE, edge_eighth(i, dots)),
                2 * (i + 1) > dots,
                "dots={dots} i={i}"
            );
        }
    }
}

/// `event_phase` generalizes `edge_eighth` over an [`EdgeKind`] so one
/// boundary event can take its own sub-dot offset. The halt-exit mode-0 rise
/// (`M0Rise`) and the HBlank-DMA trigger (`HdmaTrigger`) ride the dot-END
/// commit eighth, for both speeds and every dot. The calibrated `PalAccess`
/// commits at the whole-M-cycle END phase instead.
#[test]
fn event_phase_net_zero_except_pal() {
    // The dot-clocked kinds commit at their cc's `cc_eighth` for every cc on
    // the 1..=4 grid (the cc already carries the `dot_phase` sub-dot offset, so
    // there is no `i`/`dots` parameter).
    for kind in [EdgeKind::M0Rise, EdgeKind::HdmaTrigger] {
        for cc in 1..=4u8 {
            assert_eq!(
                event_phase(kind, cc, 0),
                cc_eighth(cc),
                "kind={kind:?} cc={cc}"
            );
        }
    }
    // The calibrated whole-M-cycle block commits at END regardless of cc.
    for cc in 1..=4u8 {
        assert_eq!(
            event_phase(EdgeKind::PalAccess, cc, 0),
            END_PHASE,
            "cc={cc}"
        );
    }
}

/// A non-zero `lead_eighths` shifts an event's commit phase by that many
/// eighths (signed — negative pulls it earlier toward unblock, positive
/// later), clamped to `0..=END_PHASE`. This is the per-event sub-dot offset
/// used (e.g. the per-SCX CGB palette unblock) WITHOUT moving the whole-dot
/// pixel pipe; `lead_eighths == 0` is the identity already pinned by
/// `event_phase_net_zero_except_pal`. The clamp keeps the result a valid
/// phase: `0` never blocks a [`MID_PHASE`] observer, `END_PHASE` blocks the
/// whole straddle M-cycle (the stamp resets each tick, so a larger lead is
/// indistinguishable from `END_PHASE`).
#[test]
fn event_phase_lead_shifts_and_clamps() {
    // cc_eighth(4) == 8: a negative lead pulls a dot-END kind earlier.
    assert_eq!(event_phase(EdgeKind::M0Rise, 4, 0), 8);
    assert_eq!(event_phase(EdgeKind::M0Rise, 4, -2), 6);
    assert_eq!(event_phase(EdgeKind::M0Rise, 4, -4), 4);
    // Clamp below 0 (cc_eighth(1) == 2; 2 - 8 -> 0) and above END (8 + 4 -> 8).
    assert_eq!(event_phase(EdgeKind::M0Rise, 1, -8), 0);
    assert_eq!(event_phase(EdgeKind::PalAccess, 1, 4), END_PHASE);
    // A negative lead pulls the whole-M-cycle PalAccess off END.
    assert_eq!(event_phase(EdgeKind::PalAccess, 1, -1), 7);
}

// ---- deferred-commit CPU clock wiring ----------------------------------
//
// Every CPU-driven M-cycle (the five `Bus` access methods) drives the
// `CycleClock`; the instruction boundary `flush_pending` drains it. Nothing
// samples the clock's committed position, so its only observable property is
// conservation: after a boundary flush that position equals 4 T-cycles × the
// M-cycle count, in either speed. This pins the wiring; the clock's own
// arithmetic is unit-tested in `cycle_clock`.

#[test]
fn cpu_clock_deferred_commit_conserves_t_count() {
    let mut b = ic(Model::Dmg);
    // A read latches at the M-cycle leading edge (cc+0) and parks its own 4.
    assert_eq!(b.read(0xFF80), 0, "fresh HRAM");
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (0, 4));
    // An internal cycle parks +4 without committing.
    b.tick();
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (0, 8));
    // The next access commits the 8 parked T-cycles, then parks 4.
    b.read(0xFF80);
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (8, 4));
    // A plain write (Conflict::ReadOld) commits at the leading edge, reparks 4.
    b.write(0xFF80, 0);
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (12, 4));
    b.tick();
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (12, 8));
    // The instruction boundary drains the debt.
    b.flush_pending();
    // 5 M-cycles executed → 20 CPU T-cycles, debt fully drained.
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (20, 0));
    assert_eq!(b.cpu_clock_t(), 4 * 5);
}

#[test]
fn cpu_clock_read_inc_and_tick_addr_drive_the_clock() {
    // Both read_inc and tick_addr are leading-edge cycles (cycle_read /
    // cycle_oam_bug): each commits the prior debt and reparks 4.
    let mut b = ic(Model::Dmg);
    b.read_inc(0xFF80); // leading-edge read: commit 0, park 4
    b.tick_addr(0x0000); // cycle_oam_bug: commit 4, park 4
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (4, 4));
    b.flush_pending();
    assert_eq!(b.cpu_clock_t(), 8, "2 M-cycles = 8 T");
    assert_eq!(b.cpu_clock_pending(), 0);
}

#[test]
fn cpu_clock_write_first_conserves_with_no_parked_debt() {
    // A standalone first write (no preceding fetch → pending==0) is the case
    // `write` handles with a saturating commit rather than a panic: ReadOld
    // commits at the current clock (no advance) and reparks 4, still conserving
    // the per-M-cycle 4 T. Pins "no panic + conserves".
    let mut b = ic(Model::Dmg);
    b.write(0xFF80, 0); // pending was 0
    assert_eq!((b.cpu_clock_t(), b.cpu_clock_pending()), (0, 4));
    b.flush_pending();
    assert_eq!(
        b.cpu_clock_t(),
        4,
        "one M-cycle = 4 T even when the write is first"
    );
}

#[test]
fn cpu_clock_write_routes_through_the_per_model_conflict_class() {
    // `Bus::write` selects the SameBoy conflict class via `write_conflict`
    // (byte-identical because the commit position is still discarded). The
    // class's re-park is observable on the deferred-commit clock: a fetch
    // parks 4, then the write re-parks per class. (Same pattern as
    // `cpu_clock_deferred_commit_conserves_t_count`; here we vary the address
    // so the class — not just `ReadOld` — drives the re-park.)
    let repark = |model: Model, addr: u16| {
        let mut b = ic(model);
        b.read(0xFF80); // fetch: parks 4
        b.write(addr, 0);
        b.cpu_clock_pending()
    };
    // (model, addr, repark, class). DMG map (sm83_cpu.c:56) vs CGB
    // (sm83_cpu.c:31) differ on LYC (ReadOld vs WriteCpu) and SCX (SCX vs
    // ReadOld) — pinning that the lookup keys on the model, not the address.
    for (model, addr, want, class) in [
        (Model::Dmg, 0xFF80u16, 4u32, "HRAM ReadOld"),
        (Model::Dmg, 0xFF0F, 3, "DMG IF WriteCpu"),
        (Model::Dmg, 0xFF43, 6, "DMG SCX EarlyTwo"),
        (Model::Dmg, 0xFF40, 5, "DMG LCDC ReadNew"),
        (Model::Dmg, 0xFF4B, 3, "DMG WX WxHold"),
        (Model::Dmg, 0xFF45, 4, "DMG LYC ReadOld"),
        (Model::Cgb, 0xFF45, 3, "CGB LYC WriteCpu"),
        (Model::Cgb, 0xFF43, 4, "CGB SCX ReadOld"),
        // CGB LCDC's value-dependent tile-sel glitch is not decidable from the
        // address, so it stays ReadOld(4) here — pins the documented default,
        // not WxHold(3).
        (Model::Cgb, 0xFF40, 4, "CGB LCDC ReadOld S6"),
    ] {
        assert_eq!(repark(model, addr), want, "{class}");
    }
}

// ---- the FF41 read's sample instant ---------------------------------------
//
// FF41 is sampled after the M-cycle's ticks, like every other register
// (`Ppu::derived_stat`). On a bare line it reads mode 0 from `p (254, 255]`,
// so a read whose M-cycle starts on dot 248 (sampling 252) reads mode 3 and
// one starting on 252 (sampling 256) reads mode 0: the `m2int_m3stat` /
// `m0int_m3stat` kernel pair.

#[test]
fn ff41_reads_the_post_tick_mode_at_the_mode0_boundary() {
    let read_from = |start_dot: u32| -> u8 {
        let pos = (452 + start_dot) / 4;
        let mut b = ic(Model::Dmg);
        b.write(0xFF40, 0x91); // LCD + BG on
        ticks(&mut b, pos);
        b.read(0xFF41) & 3
    };
    assert_eq!(
        read_from(248),
        3,
        "m2int read (M-cycle from dot 248): mode 3"
    );
    assert_eq!(
        read_from(252),
        0,
        "m0int read (M-cycle from dot 252): mode 0"
    );
}

#[test]
fn read_inc_samples_ff41_like_read() {
    // `read_inc` (POP/RET-via-SP, LD A,(HL±)) samples FF41 at the same
    // instant as `read`.
    let read_inc_from = |start_dot: u32| -> u8 {
        let pos = (452 + start_dot) / 4;
        let mut b = ic(Model::Dmg);
        b.write(0xFF40, 0x91);
        ticks(&mut b, pos);
        b.read_inc(0xFF41) & 3
    };
    assert_eq!(read_inc_from(248), 3, "read_inc from dot 248: mode 3");
    assert_eq!(read_inc_from(252), 0, "read_inc from dot 252: mode 0");
}
