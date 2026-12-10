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

// The two corruption patterns, Pan Docs "OAM Corruption Bug", "Corruption
// Patterns". OAM is 20 rows of 8 bytes on a 16-bit data bus. An access while
// the scan is on the row at byte base `row` (8..=0x98: the callers guarantee
// the preceding row exists) rewrites that row only: its first word from
// a = that word, b = the preceding row's first word, c = the preceding row's
// third word; its last three words copied from the preceding row's. The
// expressions are bitwise, so they run byte by byte over the words. The
// preceding row stays intact, so a read on row 1 leaves objects 0 and 1
// alone: age `oam/oam-read-dmgC-cgbBC` (passes on DMG-CPU C) zeroes only
// $FE00, reads it at mode edges of lines 0, 1, 143 and 144, mode-2 reads
// included, and expects $00 whenever OAM is not locked.

/// "Write Corruption": the first word becomes `((a ^ c) & (b ^ c)) ^ c`.
/// The formula is pinned by blargg `oam_bug` and `oam_bug/8-instr_effect`
/// on DMG, the copy also by `2-causes`, `4-scanline_timing`, `5-timing_bug`
/// and age `oam/oam-write-dmgC`.
pub(super) fn oam_bug_write_pattern(oam: &mut [u8; 0xA0], row: usize) {
    corrupt_row(oam, row, |a, b, c| ((a ^ c) & (b ^ c)) ^ c);
}

/// "Read Corruption": the first word becomes `b | (a & c)`, the identity on
/// uniform OAM.
pub(super) fn oam_bug_read_pattern(oam: &mut [u8; 0xA0], row: usize) {
    corrupt_row(oam, row, |a, b, c| b | (a & c));
}

fn corrupt_row(oam: &mut [u8; 0xA0], row: usize, first_word: impl Fn(u8, u8, u8) -> u8) {
    let prev = row - 8;
    for i in 0..2 {
        oam[row + i] = first_word(oam[row + i], oam[prev + i], oam[prev + 4 + i]);
    }
    oam.copy_within(prev + 2..row, row + 2);
}
