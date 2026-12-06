// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! OAM / VRAM / palette access locks under [`LineClock::Derived`].
//!
//! An access is judged where every register read is: on the PPU state after
//! its M-cycle's ticks, `dot = p - 2` in single speed and `p - 1` in double
//! speed (`p` = the sample instant of
//! `docs/hardware-state/line-start-timeline.md`). Each lock is a first dot
//! and the one release instant [`Ppu::m3_over`]; the legacy clock's
//! predicates in `blocking.rs` are not consulted.

use super::*;

/// The LCD-on line, dots from the start of the enabling M-cycle: OAM
/// locks to writes inside `(76, 78]` and to reads inside `(78, 80]`.
/// `enable_display/enable_display_ly0_oambusy_read_{1,2}` read open at 76
/// and locked at 80, `..._ds_{1,2}` open at 78 and locked at 80;
/// `ly0_late_oamw_{1,2}` land at 76 and drop at 80, `ly0_late_oamw_ds_{1,2}`
/// land at 76 and drop at 78. The read lock is on the dot mode 3 starts
/// reading ([`line_clock::LCD_ON_MODE3_DOT`]), the write lock a dot before
/// it, as at the start of a double-speed line ([`Ppu::oam_lock_dot`]).
const LCD_ON_OAM_WRITE_LOCK: u16 = 78;

/// The LCD-on line's VRAM lock on DMG, inside `(76, 80]`; a CGB locks 3
/// dots later and 2 in double speed ([`Ppu::vram_lock_dot`]).
const LCD_ON_VRAM_LOCK: u16 = 78;

impl Ppu {
    /// The mode-3 locks have released: the instant FF41 starts reading mode
    /// 0, three dots before the last pixel leaves the pipe and two in
    /// double speed — `p (254, 255] + SCX` on a bare line. `lag` dots later
    /// while the pipe is still running.
    ///
    /// - OAM reads: `oam_access/postread{,_scx2,_scx3,_scx5}_{1,2}` (bare,
    ///   blocked at `p = 254` and open at 258 up to SCX 3; SCX 5 blocked at
    ///   258, open at 262), `postread{,_scx5}_ds_{1,2}` (253 / 255, 259 /
    ///   261), `10spritesprline_postread_{1,2}`.
    /// - OAM writes: `oam_access/postwrite_{1,2}`, `postwrite_2_scx3`,
    ///   `postwrite{,_scx1}_ds_{1,2}`.
    /// - VRAM reads: `vram_m3/postread{,_scx2,_scx3,_scx5}_{1,2}`,
    ///   `postread{,_scx5}_ds_{1,2}`, `10spritesprline_postread_{1,2}`.
    /// - VRAM writes: `vramw_m3end/vramw_m3end{,_scx3}_{1..6}`,
    ///   `vramw_m3end{,_scx5}_ds_{1..6}`.
    /// - The LCD-on line releases the same way: age `oam-read`, `oam-write`,
    ///   `vram-read` first rows; gbmicrotest `lcdon_to_oam_unlock_{a..d}`.
    pub(in crate::ppu) fn m3_over(&self, lag: u16) -> bool {
        self.line_render_done
            || (self.render.active && self.flip_projection().0 + lag <= 3 - u16::from(self.ds))
    }

    /// First dot of the line on which OAM is locked.
    ///
    /// CGB single speed: inside `p (1, 2]`, reads and writes —
    /// `oam_access/preread_{1,2}` (open at `p = -2`, locked at 2),
    /// `preread_lcdoffset1_{1,2}` (1, 5); `prewrite_{1,2}` [cgb04c] (-2, 2),
    /// `prewrite_lcdoffset1_{1,2}` (1, 5).
    ///
    /// CGB double speed: reads inside `p (1, 2]` — `preread_ds_{1,2}` (1,
    /// 3), `preread_ds_lcdoffset1_{1,2}` (0, 2) — and writes a dot earlier,
    /// inside `(0, 1]`: `prewrite_ds_{1,2}` (landed at -1, dropped at 1),
    /// `prewrite_ds_lcdoffset1_{1,2}` (0, 2). CPU CGB E and the AGB lock
    /// reads with the writes ([`Self::ds_oam_lock_from_dot_0`]).
    ///
    /// DMG reads lock inside `p (-2, 2]` (`preread_{1,2}` [dmg08]); the
    /// line's first dot is taken. DMG writes:
    /// [`Self::derived_oam_write_blocked`].
    fn oam_lock_dot(&self, read: bool) -> u16 {
        if self.glitch_line {
            LCD_ON_OAM_WRITE_LOCK + u16::from(read)
        } else {
            u16::from(read && self.ds && !self.ds_oam_lock_from_dot_0())
        }
    }

    pub(in crate::ppu) fn derived_oam_read_blocked(&self) -> bool {
        self.line <= 143
            && self.dot >= self.oam_lock_dot(true)
            && !self.m3_over(self.oam_read_unlock_lag())
    }

    pub(in crate::ppu) fn derived_oam_write_blocked(&self) -> bool {
        if self.line > 143 || self.m3_over(0) {
            return false;
        }
        if self.model.is_cgb() || self.glitch_line {
            // No writable gap at the mode-3 start (age `oam-write-cgbBCE`).
            return self.dot >= self.oam_lock_dot(false);
        }
        // DMG: a write lands in the line's first M-cycle and in the one
        // ending the scan (mooneye `lcdon_write_timing-GS`;
        // `oam_access/prewrite_{1,2,3}`, `midwrite_{1,2,3}` [dmg08]).
        (4..80).contains(&self.dot) || self.dot >= 84
    }

    /// First dot on which VRAM is locked, reads and writes.
    ///
    /// - CGB single speed: inside `p (84, 85]`. Reads:
    ///   `vram_m3/preread_lcdoffset2_{1,2}` (open at 84, locked at 88),
    ///   `preread_lcdoffset1_{1,2}` (81, 85), `preread_{2,3}` [cgb04c]
    ///   (82, 86). Writes: `prewrite_lcdoffset2_{1,2}` (84, 88),
    ///   `prewrite_lcdoffset1_{1,2}` (81, 85).
    /// - CGB double speed: inside `p (82, 83]`. `preread_ds_{1,2}` (81, 83),
    ///   `preread_ds_lcdoffset1_{1,2}` (82, 84); `prewrite_ds_{1,2}`,
    ///   `prewrite_ds_lcdoffset1_{1,2}` the same.
    /// - DMG reads: inside `p (78, 82]` (`preread_{1,2}` [dmg08]); writes a
    ///   whole M-cycle later, `(82, 86]` (`vramw_m3start_{1,2}`, mooneye
    ///   `lcdon_write_timing-GS`). Dots 80 and 84 are taken.
    /// - The LCD-on line, dots from the enabling M-cycle's start:
    ///   `enable_display/ly0_late_vram{r,w}_{1,2,3}` are open at 76, at 80
    ///   only on CGB, and locked at 84; `ly0_late_vramr_ds_{1,2}` open at
    ///   78 and locked at 80.
    fn vram_lock_dot(&self, read: bool) -> u16 {
        let cgb = self.model.is_cgb();
        if self.glitch_line {
            LCD_ON_VRAM_LOCK + if cgb { 3 - u16::from(self.ds) } else { 0 }
        } else if cgb {
            83 - u16::from(self.ds)
        } else if read {
            80
        } else {
            84
        }
    }

    pub(in crate::ppu) fn derived_vram_blocked(&self, read: bool) -> bool {
        self.line <= 143 && self.dot >= self.vram_lock_dot(read) && !self.m3_over(0)
    }

    /// DMG family: FEA0-FEFF reads `$FF` while OAM is locked to reads, `$00`
    /// otherwise (Pan Docs "FEA0-FEFF range"). The legacy clock keys it on
    /// the mode bits FF41 would show.
    pub(crate) fn prohibited_area_locked(&self) -> bool {
        if self.derived_cpu() {
            self.oam_read_blocked()
        } else {
            self.mode_bits() >= 2
        }
    }

    /// CGB palette RAM: locked from inside `p (85, 86]` in single speed and
    /// `(83, 84]` in double speed until the pixel pipe has ended, a dot
    /// longer in single speed.
    ///
    /// - Start: `cgbpal_m3/cgbpal_{read,write}_m3start_{1,2}` (open at
    ///   `p = 82`, locked at 86), `..._lcdoffset1_{1,2}` (85, 89),
    ///   `..._ds_{1,2}` (83, 85), `..._ds_lcdoffset1_{1,2}` (82, 84).
    /// - End, as dots past the mode-0 reading at `p (254, 255] + SCX`:
    ///   `cgbpal_m3end{,_scx2,_scx3,_scx5}_{1,2}` read locked at `p = 258`
    ///   and open at 262 for SCX 0, 2 and 3, and locked at 262, open at 266
    ///   for SCX 5 — SCX 0 allows `(3, 7]` dots, SCX 3 `(0, 4]` and SCX 5
    ///   `(2, 6]`, which together leave `(3, 4]`, the dot after the pipe's last.
    ///   `cgbpal_m3end{,_scx5}_ds_{1,2}` (255 / 257 at SCX 0, 261 / 263 at
    ///   SCX 5) leave `(1, 2]`, the pipe's last dot.
    /// - The LCD-on line locks two dots before another line, as its mode 3
    ///   starts: `enable_display/ly0_late_cgbp{r,w}_{1,2}` are open 80 dots
    ///   after the enabling M-cycle starts and locked at 84,
    ///   `..._ds_{1,2}` open at 80 and locked at 82.
    pub(in crate::ppu) fn derived_pal_blocked(&self) -> bool {
        let lock = 84 - u16::from(self.ds) - 2 * u16::from(self.glitch_line);
        let ended = self.render_finished && self.dot >= self.pal_open_dot + u16::from(!self.ds);
        self.line <= 143 && self.dot >= lock && !ended
    }
}

#[cfg(test)]
#[path = "access_lock_tests.rs"]
mod tests;
