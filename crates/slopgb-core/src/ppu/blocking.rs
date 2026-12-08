// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Mode/DMA access-blocking predicates (OAM/VRAM/palette read+write) + the DMG OAM-corruption bug. Oracle: gbtr oamdma/late_sp*, blargg oam_bug, mooneye sprite/access.
//!
//! Each `*_blocked` predicate answers from `access_lock.rs`.

use super::*;

impl Ppu {
    pub(crate) fn oam_read_blocked(&self) -> bool {
        self.enabled && self.derived_oam_read_blocked()
    }

    pub(crate) fn oam_write_blocked(&self) -> bool {
        self.enabled && self.derived_oam_write_blocked()
    }

    pub(crate) fn vram_read_blocked(&self) -> bool {
        self.enabled && self.derived_vram_blocked(true)
    }

    pub(super) fn vram_write_blocked(&self) -> bool {
        self.enabled && self.derived_vram_blocked(false)
    }

    /// Palette RAM (BCPD/OCPD) is inaccessible while the PPU is reading
    /// palettes, i.e. during mode 3 (Pan Docs).
    pub(super) fn pal_ram_blocked(&self) -> bool {
        self.enabled && self.derived_pal_blocked()
    }

    /// Byte base (8..=0x98) of the OAM row the mode-2 scan makes
    /// vulnerable to the DMG OAM corruption bug for an access observing
    /// the current state, or `None` outside the scan.
    ///
    /// Anchoring (the one free parameter, calibrated against blargg's
    /// oam_bug ROMs, which are the only hardware oracle in the corpus):
    /// under tick-then-access an access at state(T) covers dots T-4..T.
    /// 4-scanline_timing pins the first corrupting INC DE of a visible
    /// line to the cycle covering dots 0-3 and the last to 72-75, with
    /// 76-79 already clean; 5-timing_bug confirms dots 0-3 on lines 0, 1
    /// and 143; 6-timing_no_bug brackets every visible line and hammers
    /// vblank. That is 19 corruptible M-cycles for the 19 corruptible
    /// rows 1..=19, so the access at state(T) corrupts row T/4, base
    /// (T/4)*8, for T in 4..80. The row-per-cycle mapping is pinned by
    /// 8-instr_effect's OAM-dump CRCs and by 7-timing_effect's expected
    /// CRC $7D792E7C: the combined oam_bug.gb checks it as shipped, the
    /// single once its text mirror is stubbed (`DEFECTIVE`,
    /// tests/gbtr/blargg.rs). No scan runs on vblank lines or the
    /// 452-dot LCD-enable glitch line (lcdon_timing-GS), and rows 0xA0
    /// bytes apart never reach row 0 (Pan Docs: the first row is never
    /// the corrupted row).
    pub(crate) fn oam_bug_row(&self) -> Option<u8> {
        if !self.scan_running() || !(4..80).contains(&self.dot) {
            return None;
        }
        Some((self.dot / 4 * 8) as u8)
    }

    /// Whether this line has a mode-2 OAM scan: a visible line, not the
    /// LCD-enable glitch line.
    fn scan_running(&self) -> bool {
        self.enabled && self.line <= 143 && !self.glitch_line
    }

    /// A CPU write to OAM offset `addr` landed (already stored). Called on
    /// every CPU OAM write the mode locks let through, on any model and LCD
    /// state.
    ///
    /// On the DMG family a write in a line's first M-cycle (dots 0-3, the
    /// scan's row 0, which [`Self::oam_bug_row`] leaves out) still lands,
    /// and the scan's row 0 takes the written row: its first word by Pan
    /// Docs' write-corruption formula `((a ^ c) & (b ^ c)) ^ c` with a =
    /// row 0's first word, b = the written row's first word and c = the
    /// word just written; its other three words copied from the written
    /// row. Pinned by age `oam-write-dmgC` on [Dmg] (verified on DMG-CPU
    /// C), whose line-start writes to $FE08 and $FE0A rewrite row 0: it
    /// fails without the glitch, with row 0 taking the whole written row,
    /// without the copy of words 1-3, or with the written row's third word
    /// as c. In its writes the formula's result equals the written word, so
    /// the choice of the formula over "row 0's first word takes the written
    /// word" is oracle only (probes over pseudo-random OAM: row 0
    /// rewritten for writes at $FE0C/$FE40/$FE45/$FE9A on lines 0, 1, 2
    /// and 143; untouched on line 144, on the LCD-enable line and on
    /// CGB-family models), settled by a DMG ROM that dumps OAM after such a
    /// write.
    pub(super) fn oam_write_line_start_glitch(&mut self, addr: usize) {
        if self.model.is_cgb() || !self.scan_running() || self.dot >= 4 {
            return;
        }
        let row = addr & !7;
        let word = addr & !1;
        for i in 0..2 {
            let (a, b, c) = (self.oam[i], self.oam[row + i], self.oam[word + i]);
            self.oam[i] = ((a ^ c) & (b ^ c)) ^ c;
        }
        self.oam.copy_within(row + 2..row + 8, 2);
    }

    /// A read in the same M-cycle as a 16-bit increase/decrease of its
    /// address register (POP/RET via SP, LD A,(HL+)/(HL-)) while the scan
    /// is on the row at byte base `row` (8..=0x98, from
    /// [`Self::oam_bug_row`]). Called from [`Self::oam_bug`] for
    /// [`OamBugKind::ReadIncrease`]; applies the whole corruption of that
    /// access, including the read's own effect.
    ///
    /// Pan Docs "Read During Increase/Decrease": on rows 4-18 (byte bases
    /// $20-$90) the preceding row's first word becomes
    /// `(b & (a | c | d)) | (a & c & d)` (a = first word two rows back,
    /// b = that word, c = the accessed row's first word, d = the preceding
    /// row's third word) and the preceding row is copied over the accessed
    /// row and the one two back; then, on every row, the read pattern.
    /// blargg `oam_bug/8-instr_effect` checks LD A,(HL+)/(HL-) and POP's
    /// OAM CRCs; the row bounds are Pan Docs' alone (no row moves without
    /// them), settled by a ROM reading OAM after the access on rows 1-4
    /// and 18-19.
    fn oam_bug_read_increase(&mut self, row: usize) {
        if (0x20..=0x90).contains(&row) {
            let prev = row - 8;
            for i in 0..2 {
                let (a, b, c, d) = (
                    self.oam[row - 16 + i],
                    self.oam[prev + i],
                    self.oam[row + i],
                    self.oam[prev + 4 + i],
                );
                self.oam[prev + i] = (b & (a | c | d)) | (a & c & d);
            }
            self.oam.copy_within(prev..row, row);
            self.oam.copy_within(prev..row, row - 16);
        }
        oam_bug_read_pattern(&mut self.oam, row);
    }

    /// Apply the DMG OAM corruption bug for an access of the given kind
    /// happening this M-cycle. The interconnect gates on model family,
    /// address range, halt state and OAM DMA; everything PPU-positional
    /// is decided here via [`Self::oam_bug_row`].
    pub(crate) fn oam_bug(&mut self, kind: OamBugKind) {
        let Some(row) = self.oam_bug_row() else {
            return;
        };
        let row = usize::from(row);
        match kind {
            OamBugKind::Write => oam_bug_write_pattern(&mut self.oam, row),
            OamBugKind::Read => oam_bug_read_pattern(&mut self.oam, row),
            OamBugKind::ReadIncrease => self.oam_bug_read_increase(row),
        }
    }
}
