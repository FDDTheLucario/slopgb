// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

/// How a CPU access with a $FE00-$FEFF value on the address bus collides
/// with the OAM scan on DMG-family models (Pan Docs "OAM Corruption Bug").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OamBugKind {
    /// A memory write, or the internal M-cycle of a 16-bit
    /// increment/decrement-unit operation (INC rr/DEC rr, the PUSH/CALL/
    /// RST pre-push cycle via SP, LD SP,HL via HL) — no memory access
    /// needed, the value on the address bus suffices.
    Write,
    /// A plain memory read.
    Read,
    /// A memory read performed in the same M-cycle as a 16-bit
    /// increment/decrement of the address register: POP/RET via SP,
    /// LD A,(HL+)/(HL-) via HL.
    ReadIncrease,
}

// The two corruption patterns (docs/rederivation/carryover.md, S6). Called
// by `Ppu::oam_bug` for an `OamBugKind::Write` / `OamBugKind::Read` access,
// and by the read-during-increase path after its own step, while the scan is
// on the row at byte base `row` (8..=0x98: the callers guarantee the
// preceding row exists). Each applies that access's corruption to `oam`.

pub(super) fn oam_bug_write_pattern(_oam: &mut [u8; 0xA0], _row: usize) {
    todo!("rederive: carryover-mem")
}

pub(super) fn oam_bug_read_pattern(_oam: &mut [u8; 0xA0], _row: usize) {
    todo!("rederive: carryover-mem")
}
