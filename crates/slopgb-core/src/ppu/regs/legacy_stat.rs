// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! FF41 and FF45 writes on the legacy line clock (`LineClock::Legacy`): the
//! write-instant trigger tables and the staged engine views. The derived
//! clock's rules are in `stat_write.rs`.

use super::*;

impl Ppu {
    pub(super) fn legacy_stat_write(&mut self, value: u8) {
        let old = self.stat_en;
        let data = value & STAT_SRC_ALL;
        if self.enabled {
            let fire = if self.model.is_cgb() {
                // Retroactive pulse reach: the CGB line-start m2
                // pulse sits a sub-cycle after our dot-0 tick, so
                // a write committing in that same M-cycle still
                // decides it (the un-fire direction is
                // unrepresentable — m2enable disable_1 stays a
                // documented swap).
                let retro = self.dot == 0
                    && !self.glitch_line
                    && (1..=143).contains(&self.line)
                    && old & STAT_SRC_HBLANK == 0
                    && !self.m2_pulse_fires(old)
                    && self.m2_pulse_fires(data);
                // (The FF45-write edge-only engine-line guard does
                // NOT port here: the FF41 retro/m2 pulse reach is
                // event-like in the pinned m2enable cells — the guard
                // was built + measured +3 fails there.)
                retro || self.stat_write_trigger_cgb(old, data)
            } else {
                // The glitch trigger, plus the DMG pulse reach:
                // an m2 enable committing at the pulse's M-cycle
                // or the one after re-decides a pulse that did
                // not exist under the old enables (old m2en off),
                // blocked by the held LYC match — through the
                // *new* lyc enable at dot 0, either enable at
                // dot 4 (the m2enable late_enable /
                // late_enable_after_lycint(_disable) dmg08 cell
                // grids pin all eleven cells).
                // The cc+0 write records the STAT-enable a full M-cycle
                // (4 dots) EARLIER than the cc+4 frame the {0,4} window +
                // the data-only dot-0 lycen were calibrated against, so add
                // the +4 read-debt (`rd`) so the retro resolves in that
                // frame: late_enable_2 (dot4 → rd8, out of window, want
                // no-fire) + late_enable_after_lycint_disable_2 (dot0 → rd4,
                // held-LYC suppressed via the data|old lycen, want no-fire).
                let rd = self.dot + 4;
                let retro = (rd == 0 || rd == 4)
                    && !self.glitch_line
                    && (1..=144).contains(&self.line)
                    && old & (STAT_SRC_OAM | STAT_SRC_HBLANK) == 0
                    && data & STAT_SRC_OAM != 0
                    && data & STAT_SRC_HBLANK == 0
                    && {
                        let lycen = if rd == 0 { data } else { data | old };
                        !(lycen & STAT_SRC_LYC != 0 && self.lyc_ev_m == self.line - 1)
                    };
                retro || self.stat_write_trigger_dmg(old)
            };
            if fire {
                self.pending_if |= IF_STAT;
            }
            // Seed the held-high engine level for
            // the suppressed DS line-start carryover enable (the
            // `lyc_carryover` DS dots-0-1 suppression in
            // `stat_write_trigger_cgb`): hardware's line is still
            // HIGH from the previous line's mode-0 there, so the
            // post-write level (fresh bit6 + the held carryover
            // match) continues it — without the seed the next dot's
            // engine tick re-fires the same edge as a spurious 0→1.
            if self.model.is_cgb()
                && self.ds
                && self.dot < 2
                && old & STAT_SRC_HBLANK != 0
                && old & STAT_SRC_LYC == 0
                && data & STAT_SRC_LYC != 0
                && (1..=143).contains(&self.line)
                && self.lyc == self.line - 1
            {
                self.stat_update.force_level(true);
            }
            self.stat_en = data;
            // The CGB FF41 two-phase write for the engine
            // view (see `eng_stat_pending` for the full schedule):
            // phase-1 (mode bits new, bit6 old) applies at engine
            // tick commit+2 (= SameBoy T0), the final value at
            // commit+4, externals in between edging against the
            // armed phase-1.
            if self.model.is_cgb() && self.law_shift() == 0 && !self.ds {
                // Single speed: the two-phase engine view (see the
                // `eng_stat_pending` field doc for the schedule).
                // phase-1 = mode bits NEW, LYC enable (bit 6) OLD —
                // SameBoy `GB_CONFLICT_STAT_CGB` holds bit 6 one T
                // past the mode bits.
                //
                // Double speed: 1 T = half a dot — the whole window is
                // sub-dot, and the deferred DS write commit (+1 dot)
                // already lands at the hardware instant: the engine
                // sees the new value from the next tick (immediate),
                // with the write-after-tick order giving the
                // display-step-first collision semantics the
                // `lyc0_m1disable_ds` / `lyc153_m1disable_ds` pairs
                // pin (together with the DS line-153 lyfc table).
                let phase1 = (old & STAT_SRC_LYC) | (data & !STAT_SRC_LYC);
                self.eng_stat_pending = Some(EngStatPending {
                    phase1,
                    fin: data,
                    pre_high: self.stat_update.line(),
                    mfi_t0: 0,
                    k: 0,
                });
            } else if !self.model.is_cgb() && self.line == 153 && !self.glitch_line {
                // On LINE 153 the DMG FF41
                // engine-view (`eng_stat`) write commits its
                // disable/enable ~2 dots LATER than the cc+4 whole-
                // dot landing — the line-153 write quirk. SameBoy's
                // VBLANK-disable on line 153 lands COINCIDENT with the
                // LYC=153 re-latch (dot 6), so the held LYC match keeps
                // the STAT line high across the disable → no fresh edge
                // (`lycEnable/lyc153_late_m1disable_3` want E0; slopgb's
                // whole-dot cc+4 commit at dot 4 dropped the line 2 dots
                // before the LYC re-latch → spurious edge → E2). Deferring
                // ONLY the engine `eng_stat` view via the odd-half
                // `stat_update_half` resolves it at the
                // coincident sub-dot without moving the whole-dot cc+4
                // FF41-read frame. Line-153-scoped (the write side of the
                // documented line-153 LYC side-effect zone). The sibling
                // `m0enable/lycdisable_ff41_2` (line 1) is untouched.
                self.eng_stat_half = Some((data, 2));
                self.eng_stat_pending = None;
            } else {
                self.eng_stat = data;
                self.eng_stat_pending = None;
                // Record a DS LYC-enable DROP for the
                // m0-flip dip (see `ff41_ds_drop`).
                if self.model.is_cgb()
                    && self.ds
                    && old & STAT_SRC_LYC != 0
                    && data & STAT_SRC_LYC == 0
                {
                    self.ff41_ds_drop = Some((self.line, self.dot));
                }
            }
            self.stage_stat_copies();
            self.refresh_cmp(false);
            if fire {
                // When the write-trigger fired, re-sync the [`StatUpdate`]
                // line to the post-write level so the next dot-clocked
                // `stat_update_tick` does NOT re-fire the SAME edge — else
                // enabling a source whose condition is already met fires IF
                // twice (`ff41_enable_lyc_fires_once`). The edge is
                // discarded; this only seeds the line level. Gated on `fire`:
                // a write that does NOT trigger here must leave the line
                // untouched so a legitimate dot-engine rise next tick still
                // fires (the un-gated sync suppressed 15 lifts).
                let _ =
                    self.stat_update
                        .update(self.mode_for_interrupt, data, self.lyc_interrupt_line);
            }
            // Suppress the spurious mid-mode-2 OAM rise. Lines 1-143 carry
            // the OAM (mode-2) STAT source high only across the line-start
            // window (dots 0-3), then drop to NONE
            // (`update_mode_for_interrupt`). A FRESH OAM enable landing in
            // that window (the cc+0 write records it 4 dots before its true
            // cc+4 commit at dot 4, where mfi is already NONE) makes the
            // dot-engine see a 0→1 edge one dot later and fire IF — but the
            // line-start m2 pulse already passed, so SameBoy raises nothing
            // (`m2enable/late_enable_m0disable_2` want 0: enable at ly2 dot
            // 0, old=HBLANK excludes retro). When neither retro nor the
            // write-trigger fired (`!fire`), seed the engine line HIGH (STAT
            // blocking, no edge) so the post-window rise is spent; the line
            // falls silently at dot 4. A carried-from-prev-line OAM
            // (`old & OAM != 0`) fires its real dot-0 pulse and is excluded.
            if !self.model.is_cgb()
                && !fire
                && self.dot < 4
                && (1..=143).contains(&self.line)
                && !self.glitch_line
                && old & STAT_SRC_OAM == 0
                && data & STAT_SRC_OAM != 0
            {
                self.stat_update.force_level(true);
            }
        } else {
            self.stat_en = data;
            self.eng_stat = data;
            self.eng_stat_pending = None;
            self.flush_stat_copies();
            self.legacy_level_edge();
        }
    }

    pub(super) fn legacy_lyc_write(&mut self, value: u8) {
        let old = self.lyc;
        self.lyc = value;
        // Fresh-write signal for the line-153 STAT-delivery retime
        // (see `l153_lyc_write_dot`). CGB only.
        if self.model.is_cgb() && self.line == 153 {
            self.l153_lyc_write_dot = self.dot;
        }
        // The comparison retriggers immediately on LYC writes while
        // the comparison clock runs (`stat_lyc_onoff`).
        if self.enabled && old != value {
            let before = self.pending_if;
            if self.model.is_cgb() {
                self.write_lyc_cgb(old, value);
            } else {
                self.write_lyc_dmg(old, value);
            }
            if (self.pending_if & !before) & IF_STAT != 0 {
                // `& !before` keys on a NEWLY-set STAT bit (the trigger
                // fired this call), not one already pending from an earlier
                // tick this M-cycle, so the sync only fires for the
                // double-fire case (the un-gated form dropped 15
                // SameBoy-passing rows). The FF45 analogue of the FF41
                // re-sync above: the LYC-write trigger just fired, so
                // re-derive `lyc_interrupt_line` for the NEW LYC and re-sync
                // the `StatUpdate` line so the next dot tick does NOT re-fire
                // the same match (`ff45_match_fires_once`). The edge
                // is discarded.
                let ly = self.ly_for_comparison();
                if ly != -1 {
                    self.lyc_interrupt_line = ly == i16::from(self.lyc);
                }
                let _ = self.stat_update.update(
                    self.mode_for_interrupt,
                    self.stat_en,
                    self.lyc_interrupt_line,
                );
            }
        } else {
            self.lyc_event = value;
            self.lyc_ev_m = value;
            self.legacy_level_edge();
        }
    }
}
