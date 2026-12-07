// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The eighth-grid sub-cc phase model: the free helpers + `EdgeKind` that the
//! `tick`/`memory` submodules use to place PPU boundary events and CPU-access
//! observers at sub-M-cycle phases. No `impl` block — pure functions/consts.
//! Re-exported into the parent via `use phase::*;` (see `interconnect.rs`), so
//! sibling submodules keep resolving these through their `use super::*`.

/// Eighth-grid sub-cc phase model. An M-cycle spans 4 cc = 8 *eighths*; PPU
/// events commit and CPU observers sample at sub-cc phases within it.
/// `MID_PHASE` is the cc+2 observer phase (the M-cycle midpoint a
/// tick-then-access read effectively samples at — gambatte's access offset
/// two dots before our cc+4 end-sampled view, which is the full M-cycle = 8
/// eighths). See [`edge_eighth`] / [`obs_pre_edge`] and the dot-loop in
/// [`Interconnect::tick_machine`].
pub(super) const MID_PHASE: u8 = 4;

/// The M-cycle END phase (cc+4 = 8 eighths) — [`edge_eighth`]'s last-dot value
/// for both speeds. An event committing here is past every observer (it blocks
/// the whole M-cycle and is visible only next M-cycle); the CGB palette unblock
/// commits here (`event_phase(EdgeKind::PalAccess, ..)`).
pub(super) const END_PHASE: u8 = 8;

/// The dot-END commit phase (in eighths of an M-cycle) of an event that
/// fired on dot `i` of a `dots`-dot M-cycle (`dots` = 4 single speed / 2
/// double speed). Single speed → {2,4,6,8}; double speed → {4,8}. The
/// edge commits at the end of its dot.
#[inline]
pub(super) fn edge_eighth(i: u64, dots: u64) -> u8 {
    // `dots` is the PPU-dots-per-M-cycle, structurally 4 (single speed) or 2
    // (double speed); the eighth table {2,4,6,8}/{4,8} relies on it.
    debug_assert!(dots == 2 || dots == 4, "dots must be 2 or 4, got {dots}");
    ((i + 1) * 8 / dots) as u8
}

/// The commit eighth (of 8 per M-cycle) of an event on the dot that ticks at
/// cc `cc` (1..=4). The cc grid IS the single-speed dot grid — cc is the
/// single-speed dot index + 1 — so the eighth is the single-speed dot-END
/// [`edge_eighth`]: `cc*2` → {2,4,6,8}.
#[inline]
pub(super) fn cc_eighth(cc: u8) -> u8 {
    debug_assert!((1..=4).contains(&cc), "cc must be 1..=4, got {cc}");
    edge_eighth(u64::from(cc) - 1, 4)
}

/// Whether an observer sampling at phase `obs` (eighths) precedes the event
/// committing at phase `edge` — i.e. the observer sees the pre-commit state.
/// For accessibility/STAT reads that means "still blocked / pre-flip"; for
/// the mode-0 IRQ rise it means "the halt-exit sampler misses the rise this
/// M-cycle". Bit-identical to the legacy `2 * (i + 1) > dots` half-split when
/// `obs == MID_PHASE` (see `eighth_grid_predicate_matches_half_split`).
#[inline]
pub(super) fn obs_pre_edge(obs: u8, edge: u8) -> bool {
    obs < edge
}

/// The boundary events that commit a per-M-cycle sub-cc edge. The enum lets one
/// event carry its own sub-dot lead/lag via [`event_phase`]'s `lead_eighths`
/// without moving the dot-clocked pixel pipe — the cc-exact boundary positions
/// from the gambatte xpos formulas (e.g. the CGB palette unblock trails the
/// mode-0 IRQ rise by a half-dot, m0Time=xpos+7 vs IRQ+6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeKind {
    /// The mode-0 STAT IRQ rise (consumed by the halt-exit sampler, not stamped).
    M0Rise,
    /// The CGB palette-RAM pipe-end unblock (`pal_access_edge`).
    PalAccess,
    /// The HBlank-DMA block request's trigger (`hdma_trigger_edge`), at its
    /// dot-END eighth.
    HdmaTrigger,
}

/// The commit phase (eighths of an M-cycle) of boundary event `kind` on the
/// dot that ticks at cc `cc` (1..=4), shifted by a per-event `lead_eighths`
/// sub-dot offset (signed; positive = commit later, negative = earlier). Most
/// kinds commit at their dot-END eighth ([`cc_eighth`]); `PalAccess` at the
/// M-cycle END. A non-zero `lead_eighths` lets one event carry its own
/// sub-dot commit position (e.g. the per-SCX CGB palette unblock) without moving
/// the whole-dot pixel pipe. The result is clamped to `0..=END_PHASE`:
/// `0` never blocks a [`MID_PHASE`] observer, `END_PHASE` blocks the whole
/// straddle M-cycle (the stamp resets each tick, so a cross-M-cycle lead is
/// indistinguishable from `END_PHASE`).
#[inline]
pub(super) fn event_phase(kind: EdgeKind, cc: u8, lead_eighths: i8) -> u8 {
    let base = match kind {
        // The CGB palette-RAM unblock commits at the M-cycle END (phase 8 =
        // cc+4), one observer grid later than OAM/VRAM's dot-split: a cc+2 MID
        // FF69/FF6B read stays blocked for the ENTIRE straddle M-cycle and reads
        // $FF until the next M-cycle, regardless of which dot lx==160 lands on.
        // The dot-split half-classification under-blocked the geometries where
        // lx==160 falls in the M-cycle's first half — gambatte cgbpal_m3end
        // scx2_1/scx5_1/scx5_ds_1 (out7) pin the late effect across SCX. The
        // palette unblock physically lags the pixel-pipe end (gambatte
        // cgbpAccessible vs m0Time), so it gets the whole-M-cycle block where
        // OAM/VRAM only get the second half.
        EdgeKind::PalAccess => END_PHASE,
        // Every other event commits at its dot-END eighth.
        _ => cc_eighth(cc),
    };
    (i16::from(base) + i16::from(lead_eighths)).clamp(0, i16::from(END_PHASE)) as u8
}
