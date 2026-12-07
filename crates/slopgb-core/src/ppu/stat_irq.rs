// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! STAT IRQ event engine: per-source predicates (m0/m1/m2/LYC) with delayed FF41/FF45 copies, mode readout, FF41-write trigger tables, edge/IF takers. Port of gambatte mstat_irq.h. Oracle: gbtr m2int/m0irq/lycm2int, gbmicrotest hblank_int/oam_int, mooneye intr_2_*/stat_irq_blocking.

use super::*;

impl Ppu {
    pub(super) fn vis_mode(&self) -> u8 {
        if !self.enabled {
            return 0;
        }
        if self.line >= 144 {
            if self.line == 144 && self.dot < 4 {
                0
            } else {
                1
            }
        } else if self.glitch_line {
            // cc+0 reads sample the PPU 4 dots before the trailing cc+4 view,
            // so at single speed the glitch line's mode-3 window is back-dated
            // the same 4 dots to stay observationally neutral: the ENTRY
            // boundary (mode 0→3) moves 78→74 and the EXIT (the visible 3→0
            // flip) is anticipated by `vis_early` rising 4 dots early (the +4
            // `early_lead` in `m0_flip_events`). Restricted to `vis_mode`: the
            // OAM/VRAM/palette accessibility reads keep the raw
            // `GLITCH_MODE3_START` (`lcdon_timing-GS` OAM/VRAM legs).
            let start = if !self.ds {
                GLITCH_MODE3_START - 4
            } else {
                GLITCH_MODE3_START
            };
            if self.dot < start || self.line_render_done || self.vis_early {
                0
            } else {
                3
            }
        } else if self.dot < 4 {
            // CGB line 0: the vblank's mode 1 persists through dots 0-3
            // — there is no mode-0 gap before the OAM scan (wilbertpol
            // ly00_mode1_2-C vs ly00_mode1_0-GS; SameBoy display.c only
            // clears the mode bits at the line-0 LY-write dot on DMG;
            // gambatte getStat's mode-1 window runs to 3 cycles before
            // line 0's mode 2).
            u8::from(self.model.is_cgb() && self.line == 0)
        } else if self.dot < self.mode3_entry_dot() {
            2
        } else if !(self.line_render_done || self.vis_early) {
            // `vis_early` back-dates the CPU-visible mode→0 boundary to
            // SameBoy's frame (3-4 dots before the dispatch flip on bare
            // single-speed lines; set in `m0_flip_events`). Load-bearing: it is
            // what moves the visible EXIT ahead of the counter-pinned dispatch
            // dot, so do not fold this term away. See the field docs.
            3
        } else if self.dot < self.vis_hold_until {
            // Window vis-HOLD: a triggering window extends the CPU-visible
            // mode-3 PAST the dispatch flip to SameBoy's `263 + SCX&7` exit
            // (`vis_hold_until`, set in `m0_flip_events` for win-active
            // single-speed lines; 0 = no hold). See the `vis_hold_until` docs.
            3
        } else {
            0
        }
    }

    /// The dot the CPU-visible STAT mode flips 2→3 (the mode-2 OAM scan end).
    ///
    /// The boundary is back-dated by the read offset (4 dots, single speed) to
    /// dot 80, so the cc+0 FF41 read reproduces the cc+4 mode-3 detection
    /// timing: the read latches the PPU 4 dots before the trailing view, and
    /// moving the boundary the same 4 dots makes it observationally neutral for
    /// the mode-2→3 entry (mooneye `intr_2_mode3_timing`). The mode-0 *exit*
    /// differs (`early_lead` in `m0_flip_events`): it keeps a back-date because
    /// the kernel separation needs the −1 net shift.
    pub(super) fn mode3_entry_dot(&self) -> u16 {
        // The cc+0 FF41 value peek samples the PPU pre-tick — one M-cycle
        // (SS 4 dots / DS 2 dots) before the trailing cc+4 view — so the
        // mode-2→3 entry back-dates to 80 at BOTH speeds to land that peek on
        // mode 3 where SameBoy's cc+4 view reads mode 3 (`intr_2_mode3_timing`,
        // `m2int_m2stat_ds_2`).
        80
    }

    /// The whole-dot STAT mode ([`Self::vis_mode`]), for the debugger's
    /// LCD-off-outside-VBlank exception (`Interconnect::check_exc_lcd`).
    pub(crate) fn mode_bits(&self) -> u8 {
        self.vis_mode()
    }

    /// Whether the STAT IF bit handed out by the last [`Self::tick`] was a
    /// second-half commit that the halt-exit sampler must miss for one
    /// M-cycle (see the `stat_halt_late` field docs). Drained by the
    /// interconnect into its `if_late` halt-wake mask.
    pub(crate) fn take_stat_halt_late(&mut self) -> bool {
        std::mem::take(&mut self.stat_halt_late)
    }

    /// The render's projected mode-3→0 flip dot: the flip projection applied
    /// to the current dot. Shared by the halt-wake peeks below and the FF0F
    /// peeks (`stat_irq/ff0f.rs`).
    pub(in crate::ppu) fn projected_flip_dot(&self) -> u16 {
        let (proj, lead) = self.flip_projection();
        self.dot + proj.saturating_sub(lead)
    }

    /// Whether the mode-0 HBlank STAT rise lands within the next `dots` dots —
    /// a pure VALUE peek of the emergent mode-3 exit, advancing nothing.
    ///
    /// SameBoy's `halt()` samples `IE & IF` *after* the prefetch `cycle_read`
    /// walked the machine through the HALT fetch M-cycle (t0+4). Our entry
    /// sample sits at t0 and would miss a rise that lands inside the fetch, so
    /// we reconstruct the rise's VALUE at t0+4 to restore the SameBoy view
    /// without fabricating machine time (advancing the clock here would tick
    /// the timers 4 T early and break the TIMA-counted rows).
    ///
    /// Mirrors the DS FF0F read-view peek in `stat_irq/ff0f.rs` (`rise <= dot + 1`).
    pub(crate) fn stat_m0_rise_within(&self, dots: u16) -> bool {
        self.eng_stat & STAT_SRC_HBLANK != 0
            && self.line <= 143
            && !self.line_render_done
            && self.render.active
            && self.projected_flip_dot() <= self.dot + dots
    }

    /// Whether `self.dot` sits in the M-cycle that contains the current line's
    /// mode-0 (HBlank) STAT flip — a pure dot-space peek robust after the render
    /// completes (unlike [`Self::stat_m0_rise_within`], which needs
    /// `!line_render_done`). The whole-M-cycle wake commits the mode-0 IF at the
    /// END of the M-cycle containing the flip, so two lines whose flips differ
    /// by <4 dots (an SCX&7 delta) wake at the same boundary; this recovers the
    /// flip's own dot (`flip_dot` once recorded, else the projection) and
    /// confines the wake peek to the flip's own M-cycle `[flip, flip+4)`
    /// (single-speed) so the wake lands at the sub-M-cycle wake instant instead
    /// of the whole-M-cycle IF commit — and does NOT re-fire on the stale,
    /// already-passed flip after a halt rewind.
    pub(crate) fn m0_stat_flip_reached(&self) -> bool {
        if self.eng_stat & STAT_SRC_HBLANK == 0 || self.line > 143 {
            return false;
        }
        let flip = if self.line_render_done {
            if self.flip_dot == 0 {
                return false;
            }
            self.flip_dot
        } else if self.render.active {
            self.projected_flip_dot()
        } else {
            return false;
        };
        flip <= self.dot && self.dot < flip + 4
    }

    /// Whether the STAT IF bit handed out by the last [`Self::tick`] came
    /// from the mode-0 source rise (`m0_flip_events`). The interconnect
    /// drains this and, when the rise landed in the second half of the
    /// CPU's M-cycle, masks it from the halt-exit sampler for one
    /// M-cycle (see the `m0_rise` field docs).
    pub(crate) fn take_m0_rise(&mut self) -> bool {
        std::mem::take(&mut self.m0_rise)
    }

    /// The CGB palette-RAM unblock's `lead_eighths` `Some(_)` if it fired on
    /// the dot just stepped, else `None` (see the `pal_access_flip` field
    /// docs). The interconnect stamps the edge at
    /// `event_phase(PalAccess, cc, lead)` so a cc+2 MID-phase FF69/FF6B read
    /// still reads $FF while the palette is blocked.
    pub(crate) fn take_pal_access_flip(&mut self) -> Option<i8> {
        self.pal_access_flip.take()
    }
}
