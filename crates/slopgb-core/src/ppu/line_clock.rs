// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The hardware-derived line-start timeline behind [`LineClock::Derived`].
//!
//! Every instant here is a row of the table in
//! `docs/hardware-state/line-start-timeline.md`, which cites the captured
//! ROM rungs that bracket it. That document counts dots `p` from the LY
//! change; the PPU's own dot counter, seen after an M-cycle's ticks, is
//! `dot = p - 2` (the aligned single-speed grid samples at `p = 2 mod 4`,
//! which is `dot = 0 mod 4`). A bracket `(a, b]` in `p` is therefore the
//! single dot `b - 2`: the state changes on that dot's tick and a register
//! read or interrupt check after the tick sees it.
//!
//! In double speed a read sees the PPU one dot ahead of `p` instead of two
//! (`dot = p - 1`, half a double-speed M-cycle): see [`ds_late`].
//!
//! The LCD-on line runs this clock too, with its own mode-3 start
//! ([`LCD_ON_MODE3_DOT`]) and no line-start events; the access locks are in
//! `access_lock.rs`. Write rules not listed in that document's
//! implementation status keep the legacy model.

use super::*;

/// Which line-start timeline the machine runs. Change it with
/// `GameBoy::set_line_clock` before the first step; not part of a save
/// state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineClock {
    /// The calibrated model: line-start interrupt rises on M-cycle
    /// boundaries, FF41 read at the M-cycle's leading edge through the
    /// read-law tables. Selectable for A/B measurement.
    Legacy,
    /// The timeline derived from hardware captures: one sample instant for
    /// every register read and the dispatch check, events at their derived
    /// dots. The CPU-side and APU rules derived with it ride it too. The
    /// default.
    #[default]
    Derived,
}

/// LY changes at `p = 0`: two dots before the line's dot 0.
pub(crate) const LY_CHANGE_DOT: u16 = LINE_DOTS - 2;
/// STAT reads mode 2 from `p (2, 3]`.
pub(crate) const MODE2_DOT: u16 = 1;
/// The LYC interrupt, line 0's OAM interrupt, VBlank IF, the mode-1 STAT
/// interrupt and the mode-1 reading all rise at `p (3, 4]`.
pub(crate) const LINE_IRQ_DOT: u16 = 2;
/// Line 153: LY reads 0 from `p (5, 6]`.
pub(crate) const LY153_RESET_DOT: u16 = 4;
/// Line 153: the LYC=153 match ends inside `p (6, 9]`. Reads bracket it to
/// `(6, 10]` (`ly0/lycint152_lyc153flag_{2,3}`); a CGB LYC=153 write
/// effective after dot 6 no longer raises the interrupt, one effective after
/// dot 2 does (`lycEnable/lyc153_late_ff45_enable_{3,4}`).
pub(crate) const LYC153_END_DOT: u16 = 7;
/// Line 153, double speed: FF41 shows the LYC=153 flag past the match's
/// end, set at `p = 9` and clear at 11
/// (`ly0/lycint152_lyc153flag_ds_{3,4}`): to dot 9 or 10, taken as 9.
pub(crate) const LYC153_FLAG_END_DOT_DS: u16 = 9;
/// Line 153: the LYC=0 match starts at `p (10, 14]`; the ordinary compare
/// delayed by the 8 dots the LYC=153 match lasts puts it at 12.
pub(crate) const LYC0_START_DOT: u16 = 10;
/// STAT reads mode 3 from `p (82, 83]`.
pub(crate) const MODE3_DOT: u16 = 81;
/// The LCD-on line, dots from the start of the M-cycle that enables the
/// LCD: STAT reads mode 3 from inside `(76, 80]` in single speed
/// (`enable_display/nextstat_{1,2}`, gbmicrotest `lcdon_to_stat3_{a,b}`)
/// and `(78, 80]` in double speed
/// (`enable_display/frame0_m3stat_count_ds_{1,2}`). The dot that leaves
/// the line's mode 3 as long as any other line's — 172 dots at SCX 0, 173
/// in double speed — is taken.
pub(crate) const LCD_ON_MODE3_DOT: u16 = 79;

/// Dots by which the LY change, the previous line's LYC flag clearing and
/// line 153's LY reset trail their single-speed dot in double speed.
///
/// A double-speed read sees the PPU one dot ahead of `p` (`dot = p - 1`),
/// a single-speed one two. The interrupt rises and the mode 1 / 2 / 3
/// readings then fall on the same dots at both speeds — OAM `(0, 1]`, mode 2
/// `(1, 2]`, LYC / VBlank / line 0's OAM `(2, 3]`, mode 3 `(81, 82]` against
/// the single-speed `(1, 2]`, `(2, 3]`, `(3, 4]`, `(82, 83]` — while these
/// three, at the same `p` in both, are a dot later.
///
/// CPU CGB E and the AGB have the three on those later dots in single
/// speed too ([`Ppu::ly_late`]), so `late` is "double speed, or a later
/// revision".
pub(crate) fn ds_late(late: bool) -> u16 {
    u16::from(late)
}

/// FF44 at `(line, dot)`. LY=153 lasts 6 dots; a CGB read on the change
/// dot itself returns `old & new`
/// (`lcd_offset/offset2_lyc98int_ly_count_2`,
/// `offset1_lyc98int_ly_count_ds_2`). Both instants are one dot later in
/// double speed and on the later revisions ([`ds_late`]).
///
/// Single-speed CPU CGB C reads `old & new` on the dot after its change
/// as well, the dot the others change on: age `lcd-align-ly-cgbBC` reads
/// it after two speed-switch round trips (`p = 0`) and after three
/// (`p = 1`), `lcd-align-ly-cgbE` after three only.
pub(crate) fn ly(cgb: bool, late: bool, line: u8, dot: u16) -> u8 {
    let change = LY_CHANGE_DOT + ds_late(late);
    let cur = if line == 153 && dot >= LY153_RESET_DOT + ds_late(late) {
        0
    } else {
        line
    };
    if dot < change {
        return cur;
    }
    let next = if line == 153 { 0 } else { line + 1 };
    if cgb && (dot == change || (!late && dot == change + 1)) {
        cur & next
    } else {
        next
    }
}

/// The LY value the LYC comparator holds at `(line, dot)`, `None` in the
/// gap between the previous line's match ending (`p (1, 2]`) and this
/// line's starting. The flag sets inside `p (2, 6]`; it is placed with the
/// interrupt it raises.
///
/// The same dots at both speeds. In double speed a LYC=153 write first
/// seen on dot 6 still raises the interrupt and one seen on dot 7 does not
/// (`lycEnable/lyc153_late_ff45_enable_ds_{5,6}`, sampled at `p = 5` / `7`;
/// `..._ds_lcdoffset1_{1,2}` at 4 / 6), and the LYC=0 flag reads clear at
/// `p = 9` and set at 11 (`ly0/lycint152_lyc0flag_ds_{1,2}`).
pub(crate) fn lyc_compare(line: u8, dot: u16) -> Option<u8> {
    match line {
        0 => Some(0),
        153 => match dot {
            d if d < LINE_IRQ_DOT => None,
            d if d < LYC153_END_DOT => Some(153),
            d if d < LYC0_START_DOT => None,
            _ => Some(0),
        },
        _ if dot < LINE_IRQ_DOT => None,
        _ => Some(line),
    }
}

/// The LYC comparator holds its result from the dot after the LY change
/// to the line's own compare: a new LYC seen on the change dot (`p = 0`)
/// still meets the ending line, one seen later meets nothing until
/// `p (3, 4]`. A CGB write is first seen three dots after its sample
/// ([`cgb_lyc_lag_dots`]): `lycEnable/late_ff45_enable_lcdoffset1_{1,2}`
/// (samples `p = -3` / `1`: interrupt / none) and `late_ff45_enable_{1,2}`
/// [Cgb] (`p = -6` / `-2`: interrupt / none) put the hold's start inside
/// `p (0, 1]`.
///
/// Double speed holds from the same dot, the LY change's own there: a
/// write first seen on dot 454 meets the ending line and one seen on 455
/// does not (`late_ff45_enable_ds_{1,2}`, sampled at `p = 453` / 455;
/// `late_ff45_enable_ds_lcdoffset1_{1,2}` at 452 / 454), and a held match
/// carries a write seen inside the hold into the new line without an edge
/// (`ff45_enable_weirdpoint_ds_{1..4}`, `..._ds_lcdoffset1_{1..4}`).
pub(crate) fn lyc_compare_held(dot: u16) -> bool {
    dot > LY_CHANGE_DOT
}

/// The LY value behind the FF41 LYC flag at `(line, dot)`: the comparator's
/// ([`lyc_compare`]), except that the previous line's flag clears inside
/// `p (1, 2]` at both speeds, a dot into the line in double speed
/// (`ly0/lycint152_lyc0flag_ds_{3,4}`: set at `p = 1`, clear at 3;
/// `lcd_offset/offset1_lyc8fint_m1stat_ds_1`: clear at 2). `late` is
/// [`Ppu::ly_late`]: the later revisions read both late flags on the
/// double-speed dots in single speed as well.
pub(crate) fn lyc_flag(late: bool, line: u8, dot: u16) -> Option<u8> {
    if late && dot == 0 {
        return Some(match line {
            0 => 0,
            l => l - 1,
        });
    }
    if late && line == 153 && (LYC153_END_DOT..LYC153_FLAG_END_DOT_DS).contains(&dot) {
        return Some(153);
    }
    lyc_compare(line, dot)
}

/// Whether the window-Y compare (WY against the line) runs on `dot`.
///
/// It runs every fourth dot from the LY change on (`p = 0 mod 4`, dots
/// `2 mod 4`): the compare on `p = 0` still holds the ending line, the one
/// on `p = 4` the new one. Pinned by the `window/late_wy*` and
/// `window/arg/late_wy_*` write ladders, with a DMG write effective on the
/// dot its M-cycle ends (`s`) and a CGB one two dots later (the same lag as
/// STAT and IF writes), a write landing on a compare being too late for it:
///
/// - `late_wy_10to0_ly1`, `late_wy_FFto1_ly2`: a write making WY equal the
///   ending line arms the window at `s = 452` on DMG and `s = 448` on CGB,
///   not at `s = 452` on CGB (effective on dot 454 = `p 0`) nor later;
/// - `late_wy_1toFF`, `late_wy_2toFF`: a WY->FF write disarms the new line
///   at `s = 0` on DMG but not on CGB (effective on dot 2), and at `s = 4`
///   on neither;
/// - `late_wy_FFto2_ly2{,_scx2,_scx3,_scx5,_wx00,_wx0f}`: mid-line, the cut
///   is one M-cycle earlier on CGB than on DMG in all six.
///
/// CGB skips line 0's first compare: there `late_wy_{1,2}` disarm at
/// `s = 0` (effective on dot 2) and not at `s = 4` (dot 6), so the first
/// compare is on dot 6, where DMG's `s = 0` / `s = 4` pair puts it on dot 2.
pub(crate) fn wy_compare_dot(cgb: bool, line: u8, dot: u16) -> bool {
    dot % 4 == 2 && !(cgb && line == 0 && dot == LINE_IRQ_DOT)
}

/// Dots from the end of a CGB FF45 write M-cycle to the first dot whose
/// events see the new LYC: effective half an M-cycle on (two dots, one in
/// double speed — see [`cgb_write_lag_hd`]), after that dot's events.
pub(crate) fn cgb_lyc_lag_dots(ds: bool) -> u8 {
    if ds { 2 } else { 3 }
}

/// Dots from the end of an LCDC write M-cycle to the dot the pixel pipeline
/// takes the write on. With `p` the write's sample that is dot `p + 2` on a
/// CGB at either speed (the M-cycle ends on dot `p - 2`, `p - 1` in double
/// speed) and `p + 1` on the DMG family. Every consumer then reads the
/// register at its own step: a CGB fetch step and object plane form their
/// address on the dot before the read, the DMG family on the read dot, the
/// mixer as the pixel pops.
///
/// CGB, mealybug `m3_lcdc_tile_sel_change_cgb_c.png` (LCDC.4 set sampled at
/// `p` = 106, cleared at 114; the object of each band moves the tile at
/// x 8-15, whose low address forms on dot 99 of a bare line, one dot):
/// with the address on dots 110 / 109 / 108 (lines 0-23) both planes read
/// the new area; on 107 (lines 24-31) the write lands on the low read
/// instead; on 106 (lines 32-39) the low plane reads the old area. The
/// double-speed cut-offs of
/// [`line-start-timeline.md`](../../../../docs/hardware-state/line-start-timeline.md),
/// "Render-register writes", are the same `p`.
///
/// DMG, mealybug `m3_lcdc_bg_en_change_dmg_blob.png` (LCDC.0 cleared at
/// `p` = 106 and 126, set at 118 and 134): on lines 0-7, where pixel `x`
/// pops on dot `108 + x`, the BG is blank on x 0-10 and 19-26, the pixels
/// popping on dots 107-118 and 127-134.
pub(crate) fn lcdc_pipe_lag(cgb: bool, ds: bool) -> u8 {
    if cgb { 4 - u8::from(ds) } else { 3 }
}

/// Dots from the start of a DMG-family palette write's M-cycle to the dot
/// the register reads `old | new` on: the dot before the written value
/// lands, which is the dot an LCDC write lands on ([`lcdc_pipe_lag`]). With
/// `p` the write's sample the blend is dot `p`, so the pixel popping there
/// (x = `p - 97 - SCX` on a bare line) is drawn through both values and a
/// bit that rises shows a pixel before one that falls.
///
/// Mealybug `m3_bgp_change`, the DMG-blob photograph (BGP rewritten at
/// `p` = 98, 170 and 242 and restored twelve dots on, SCX 0, every pixel
/// colour 0): a pulse to a darker shade covers x 1-13, 73-85 and 145-157,
/// thirteen pixels, and one to a lighter shade x 2-12, 74-84 and 146-156,
/// eleven. Age `m3-bg-bgp-dmgC.png` (a `$FF` pulse at `p` = 86..118 under
/// SCX 0..7): thirteen pixels from x = `p - 97 - SCX`.
pub(crate) fn dmg_palette_blend_lag() -> u8 {
    4 + lcdc_pipe_lag(false, false) - 1
}

/// Dots from a window-Y compare to the window logic seeing its latch: the
/// legacy model runs the compare on dots `0 mod 4` against a window
/// activation instant the mid-line ladders fit; the compare is really two
/// dots earlier (`wy_compare_dot`), and `late_wy_FFto2_ly2_scx{2,3}` (a
/// compare on dot 98 is too late at SCX 2 and 3, the one on 94 in time) and
/// `..._wx00` (86 in time, 90 too late) need the activation to follow by the
/// same two dots.
pub(crate) const WY_LATCH_LAG: u16 = 2;

/// Half-dots from the end of a CGB write M-cycle to the dot after the one
/// it takes effect on: effective half an M-cycle on — two dots, one in
/// double speed — and an event on that dot still sees the old value.
///
/// Double speed: a STAT=00 write sampled at `p = 253` stops the SCX-0
/// mode-0 interrupt (`(254, 255]`) and one at 255 does not; at SCX 5
/// (`(259, 260]`) 257 does and 259 does not
/// (`m0enable/disable{,_scx5}_ds_{1,2}`). An FF0F=00 write sampled at 257
/// clears the SCX-3 flag (`(257, 258]`) and not the SCX-4 one
/// (`m2int_m0irq/m2int_m0irq_scx{3,4}_ifw_ds_{1,2}`). Both put the write
/// between the event one dot after its sample and the next.
pub(crate) fn cgb_write_lag_hd(ds: bool) -> u8 {
    if ds { 3 } else { 5 }
}

/// The STAT mode bits outside the pixel transfer: `None` from the mode-3
/// start of a visible line on, where the render decides.
///
/// Line 0 stops reading mode 1 at `p (1, 2]` at both speeds: an LY-class
/// event ([`ds_late`]). Single speed then has one dot of mode 0 before
/// mode 2 (`ly0/lycint152_ly0stat_2`, `enable_display/frame1_m2stat_count_1`,
/// age `stat-mode-dmgC-cgbBC`, `stat-mode-ncmBC`: mode 0 at `p = 2`). `late`
/// — double speed (`ly0/lycint152_ly0stat_ds_2`: mode 1 at `p = 1`), CPU CGB
/// E and the AGB (age `stat-mode-cgbE`, wilbertpol `ly00_mode1_2-C`: mode 1
/// at 2) — mode 1 runs into mode 2.
pub(crate) fn line_start_mode(late: bool, line: u8, dot: u16) -> Option<u8> {
    match line {
        144 => Some(u8::from(dot >= LINE_IRQ_DOT)),
        145..=153 => Some(1),
        0 if dot < ds_late(late) => Some(1),
        _ if dot < MODE2_DOT => Some(0),
        _ if dot < MODE3_DOT => Some(2),
        _ => None,
    }
}

impl Ppu {
    pub(crate) fn line_clock(&self) -> LineClock {
        self.line_clock
    }

    pub(crate) fn set_line_clock(&mut self, clock: LineClock) {
        self.line_clock = clock;
    }

    /// FF44, the previous line's LYC flag, line 153's LY reset and the end
    /// of its LYC=153 flag sit on their later dots ([`ds_late`]): in double
    /// speed on every CGB, and at either speed on CPU CGB E and the AGB.
    ///
    /// Single-speed captures of the later revisions, `p` the sample:
    ///
    /// - FF44 reads the old line at `p = 0`, `old & new` at 1 and the new
    ///   line at 2: age `lcd-align-ly-cgbE` after two and three speed-switch
    ///   round trips (`lcd-align-ly-cgbBC` reads `old & new` at 0) and on
    ///   the aligned grid.
    /// - LY reads 153 at `p = 6` and 0 at 7: age `ly-cgbE`, `ly-ncmE`
    ///   (aligned: 153 at 6, 0 at 10, where `ly-dmgC-cgbBC` reads 0 at 6),
    ///   `lcd-align-ly-cgbE` after one round trip (0 at 7); wilbertpol
    ///   `ly_new_frame-C`.
    /// - the previous line's LYC flag reads set at `p = 2` and clear at 6:
    ///   wilbertpol `ly_lyc-C`, `ly_lyc_144-C`, `ly_lyc_0-C` (CPU CGB C has
    ///   it clear at 2: `lycint_lycflag/lycint_lycflag_4`).
    /// - line 153's LYC=153 flag reads set at `p = 10` and clear at 14:
    ///   wilbertpol `ly_lyc_153-C` (CPU CGB C: clear at 10,
    ///   `ly0/lycint152_lyc153flag_3`).
    ///
    /// The double-speed rows of `ly-cgbE` and `lcd-align-ly-cgbE` are the
    /// `-cgbBC` builds'.
    pub(crate) fn ly_late(&self) -> bool {
        self.ds || self.later_revision()
    }

    /// CPU CGB E or the AGB. The age `-cgbE` captures are CPU CGB E's and
    /// the wilbertpol `-C` ones were verified on a CGB and an AGS; where
    /// only the first exists the AGB is taken to follow CPU CGB E.
    pub(crate) fn later_revision(&self) -> bool {
        matches!(self.model, Model::CgbE | Model::Agb)
    }

    /// Dots by which a single-speed OAM read unlocks after CPU CGB C's at
    /// the end of mode 3: one on the later revisions.
    ///
    /// Age `oam-read`, the aligned read at the mode-0 edge (`p = 258` on
    /// lines 1 and 143): open up to SCX 3 in `oam-read-dmgC-cgbBC` and up
    /// to SCX 2 in `oam-read-cgbE`, and likewise one SCX step apart on the
    /// rung after it (SCX 7 against 6) and on the LCD-on line (SCX 1
    /// against 0). The same ROMs' double-speed rungs there, OAM writes
    /// (`oam-write-cgbBCE`) and VRAM reads (`vram-read-cgbBCE`) are one
    /// capture for all three revisions.
    pub(in crate::ppu) fn oam_read_unlock_lag(&self) -> u16 {
        u16::from(!self.ds && self.later_revision())
    }

    /// Double speed: the OAM read lock engages on the line's first dot on
    /// the later revisions, a dot before CPU CGB C's `p (1, 2]`.
    ///
    /// Age `oam-read`, the double-speed read at the mode-2 edge of lines 1
    /// and 143 and of the next frame's lines 0 and 1: the rung sampling
    /// `p = 1` is open in `oam-read-dmgC-cgbBC` and locked in
    /// `oam-read-cgbE` at every SCX; the rungs at -1 and 3 read open and
    /// locked in both, so the lock is in `(-1, 1]`. The single-speed rungs
    /// (-2 open, 2 locked) are shared.
    pub(in crate::ppu) fn ds_oam_lock_from_dot_0(&self) -> bool {
        self.ds && self.later_revision()
    }

    /// The derived timeline governs this dot: LCD on.
    pub(crate) fn derived(&self) -> bool {
        self.derived_grid() && self.enabled
    }

    /// The CPU-side rules of the derived clock apply (HALT entry and wake,
    /// the speed switch): they hold whatever the PPU is doing.
    pub(crate) fn derived_cpu(&self) -> bool {
        self.derived_grid()
    }

    /// The machine runs the derived clock at all: the CPU grid keeps its
    /// real phase across a speed switch, whatever the PPU is doing.
    pub(in crate::ppu) fn derived_grid(&self) -> bool {
        self.line_clock == LineClock::Derived
    }

    /// Half-dots the PPU is advanced by across a speed switch's pause, asked
    /// as the pause begins (the PPU already at the new speed when leaving);
    /// `None` on the legacy clock (and with the LCD off, where an enable
    /// re-anchors the frame).
    ///
    /// A register read sees the PPU half an M-cycle ahead of the dot the
    /// timeline counts it on: `dot = p - 2` in single speed, `p - 1` in
    /// double speed (an LCD enable gives exactly that at either speed: line
    /// 1's `p = 0` is 450 dots after the enabling M-cycle starts in single
    /// speed, 451 in double speed — `enable_display/frame0_m2irq_count{,_ds}`).
    ///
    /// - Entering, the aligned grid (`p = 2 mod 4`) lands on odd `p` with
    ///   the first reads after the `stop` at `p = 1` and `3`
    ///   (`speedchange/speedchange_ly44_m3_stat_{1,2}` read mode 0, then
    ///   mode 2 across its start at `p (1, 2]`): two dots.
    /// - Leaving, the single-speed grid samples where the `stop`'s own
    ///   double-speed M-cycle did, so the PPU gives back the dot between the
    ///   two frames: -1 (the round trip is +1 in all, which the reads that
    ///   follow a leave without an interrupt in between pin:
    ///   `speedchange2_ly44_m3_m3stat_scx{2,3}_{1,2}`).
    ///   `lcd_offset/offset1_*`, `offset2_*`
    ///   and `offset3_*` then sample at `p = 1, 0, 3 mod 4` (the
    ///   `m0stat_count` SCX ladders and the `ly_count` rows), and with the
    ///   LCD enabled in double speed `speedchange2_lcdoff_m2int_m3stat_
    ///   scx{2_2,3_1}` (`stop` 12 dots after the enable) read mode 0 / 3 on
    ///   one sample, `p = 257`; `..._lcdoff_nop_..._scx1_1` / `scx4_2` (14
    ///   dots) read mode 3 at SCX 1 and, four dots on, mode 0 at SCX 4:
    ///   `p = 255, 259`.
    pub(crate) fn derived_switch_hd(&self, entering: bool) -> Option<i8> {
        // Not `derived()`: the grid is the CPU's, so a pause an interrupt
        // ends on the LCD-on line is the same length.
        (self.derived_grid() && self.enabled).then_some(if entering { 4 } else { -2 })
    }

    /// The leave class the legacy post-switch exit table (`vis_exit_hd`,
    /// still read on sprite and window lines) is keyed on: the advance the
    /// legacy clock would have applied.
    pub(crate) fn derived_leave_class(&self) -> u8 {
        if self.lcd_enable_in_ds && !self.stop_leave_lcd_on {
            6
        } else {
            2
        }
    }

    /// The dots a post-switch access is mapped back by before the
    /// frame-anchored laws classify it (see [`Self::law_pos`]). The derived
    /// clock keeps the CPU grid's real phase across a switch, so there the
    /// laws read the access where it is.
    pub(in crate::ppu) fn law_shift(&self) -> u16 {
        if self.derived_grid() {
            0
        } else {
            self.lcd_shift_dots
        }
    }

    /// A STAT write enabling the mode-0 source lands while the ending
    /// line's HBlank still drives it: the source lasts to `p (3, 4]` of
    /// lines 1-143, past the OAM rise at `(1, 2]`. Called on the dot whose
    /// events follow the write.
    ///
    /// `m0enable/late_enable_lcdoffset1_{1,2}` [Cgb]: a write sampled at
    /// `p = 1` (landing before dot 2's events) fires, one at `p = 5` does
    /// not; `m0enable/late_enable_{1,2,3}`: the aligned CGB write at
    /// `p = 2` (landing after dot 2's events) does not, the DMG one,
    /// effective on its sample, does, and neither at `p = 6`. Line 144's
    /// HBlank source ends on the same dot, where mode 1 begins
    /// (`m1/ly143_late_m0enable{,_lcdoffset1}_{1,2}`).
    ///
    /// Double speed ends it a dot earlier, where STAT starts reading mode
    /// 2: `m0enable/late_enable_ds_{1,2}` (sampled at `p = -1` fires, at 1
    /// not), `late_enable_ds_lcdoffset1_{1,2}` (0 and 2).
    pub(in crate::ppu) fn m0_source_tail(&self, stat: u8) -> bool {
        stat & STAT_SRC_HBLANK != 0
            && (1..=143).contains(&self.line)
            && self.dot <= LINE_IRQ_DOT - u16::from(self.ds)
    }

    /// Double speed: a STAT write enabling the OAM source lands while line
    /// 144's pulse still drives it, from `p (0, 1]` to the mode-1 start at
    /// `(2, 3]`. `m1/ly143_late_m2enable_ds_{1,2}`: an enable sampled at
    /// `p = 1` fires and one at 3 does not; `..._ds_lcdoffset1_{1,2}`: 0 and
    /// 2. Called like [`Self::m0_source_tail`].
    pub(in crate::ppu) fn line_144_oam_tail(&self, stat: u8) -> bool {
        self.ds && self.line == 144 && self.dot <= LINE_IRQ_DOT && stat & STAT_SRC_OAM != 0
    }

    /// Line 144's OAM source holds the STAT line from its rise (`p (1, 2]`,
    /// `(0, 1]` in double speed) until mode 1 starts, so with both sources
    /// enabled the mode-1 start is not an edge. `mfi` is the mode source of
    /// the dot being evaluated.
    ///
    /// - `m1/m2m1irq_ifw_{1,2,3}` (STAT=`30`, FF0F cleared at `p` = -2 / 2 /
    ///   6): cleared after the OAM rise and before mode 1, FF0F then shows
    ///   VBlank alone. `m2m1irq_ifw_ds_{1,2,3}` likewise.
    /// - `m1/m1irq_m2disable_lycdisable_{1,2,3}` (LYC=143 held, STAT `70` to
    ///   `10` at the same samples): the write that leaves the OAM source up
    ///   through the mode-1 start gets no STAT flag, the earlier one does.
    /// - `m1/m1irq_m2enable_lyc_{1,2,3}` (STAT `50` to `70`): the mirror
    ///   image, and with STAT=`50` throughout the mode-1 start is an edge.
    pub(in crate::ppu) fn line_144_oam_bridge(&self, mfi: u8) -> bool {
        const BOTH: u8 = STAT_SRC_OAM | STAT_SRC_VBLANK;
        self.derived()
            && self.line == 144
            && self.dot == LINE_IRQ_DOT
            && mfi == 1
            && self.eng_stat & BOTH == BOTH
            && !(self.eng_stat & STAT_SRC_LYC != 0 && self.lyc_interrupt_line)
    }

    /// Single-speed CGB, mid-line: the comparator takes a new LYC on its
    /// next dot — every fourth, the cadence of the line's own compare at
    /// `p (3, 4]` ([`LINE_IRQ_DOT`]) and of the window-Y compare
    /// ([`wy_compare_dot`]) — whether the write ends a match or starts one.
    ///
    /// `m0enable/lycdisable_ff45{,_scx1,_scx2,_scx3}_{1,2,3}` [Cgb] write
    /// LYC=`FF` under a held match with STAT=`48` just before the mode-0
    /// rise at `p (255, 256] + SCX`; the rise raises the flag only if the
    /// line fell first. A write sampled at `p = 246` (seen from 249, falls
    /// at 252) gives a gap at SCX 0; one at 250 (seen from 253, falls at
    /// 256) does not at SCX 0 — it falls with the rise — and does at SCX
    /// 1, 2 and 3; one at 254 (falls at 260) at none of them.
    ///
    /// `lycEnable/lyc_ff45_trigger_delay_{1,2,3}` write a matching LYC with
    /// STAT=`40` at `p = 78` of line 6 and time the handler by its FF41
    /// read at the next line's start: `cgb04c` dispatches one M-cycle after
    /// `dmg08` (modes 0, 2, 2 against 0, 0, 2). Seen from `p = 81`, the
    /// match starts at 84, past the dispatch sample at 82; the DMG compare,
    /// a dot after the write, is ahead of it.
    pub(in crate::ppu) fn lyc_compare_waits(&self) -> bool {
        self.derived()
            && self.model.is_cgb()
            && !self.ds
            && self.dot > LINE_IRQ_DOT
            && self.dot % 4 != LINE_IRQ_DOT
    }

    /// FF44 under the derived clock. It reads 0 with the LCD off and for
    /// the whole LCD-on line: line 1's LY change is 450 dots after the
    /// enabling M-cycle starts and 451 in double speed
    /// (`enable_display/frame0_ly_count{,_ds}_{1,2}`), which every grid an
    /// enable leaves samples as the first dots of line 1.
    pub(in crate::ppu) fn derived_ly(&self) -> Option<u8> {
        if !self.derived_grid() {
            return None;
        }
        Some(if !self.enabled || self.glitch_line {
            0
        } else {
            ly(self.model.is_cgb(), self.ly_late(), self.line, self.dot)
        })
    }

    /// FF41 under the derived clock, sampled where every other register is:
    /// after the M-cycle's ticks. `None` where the legacy read still
    /// answers: a DMG line whose drawing window LCDC.5 switched off.
    pub(crate) fn derived_stat(&self) -> Option<u8> {
        if !self.derived_grid() {
            return None;
        }
        if !self.enabled || self.glitch_line {
            return Some(self.derived_lcd_on_stat());
        }
        let mode = match line_start_mode(self.ly_late(), self.line, self.dot) {
            Some(m) => m,
            None => {
                if self.render.win_aborted {
                    // DMG, LCDC.5 cleared under a drawing window: the line's
                    // length after the clear is not placed on this clock
                    // (`window/late_disable_scx5_2` [dmg08] reads mode 3 a
                    // dot past our pipe's exit).
                    return None;
                }
                // Mode 0 reads from three dots before the pixel pipe ends
                // (two in double speed), whatever lengthened the line. On
                // a bare line that is `p (254, 255] + SCX`
                // (`m2int_m3stat/scx/m2int_scx{1..7}_m3stat_ds`, the
                // `lcd_offset` `m0stat_count` ladders); with objects,
                // `sprites/{1,4,8,10}spritesPrLine_m3stat{,_ds}_{1,2}`;
                // with a window, `window/m2int_wx{03,07}_scx5_m3stat_{1,2}`
                // and `..._m3stat_ds_{1,2}`; with both,
                // `sprites/space/10spritesPrLine_wx{0..7}_m3stat_ds_{1,2}`.
                if self.m3_over(0) { 0 } else { 3 }
            }
        };
        Some(self.derived_stat_byte(mode))
    }

    /// FF41 with the LCD off and on the LCD-on line.
    ///
    /// LCD off: mode 0, the LYC flag as the comparator left it (mooneye
    /// `stat_lyc_onoff`, `enable_display/disable_display_regs_{1,2,3}`).
    ///
    /// The LCD-on line: no mode 2; mode 0 up to [`LCD_ON_MODE3_DOT`], mode
    /// 3 until the pixel pipe is three dots from its end (two in double
    /// speed), like every other line; the comparator holds LY 0 from the
    /// enable on (`stat_lyc_onoff` round 4). With `k` the dots from the
    /// start of the LCD-enabling write's M-cycle to the start of the
    /// read's, FF41 reads mode 0 from `k = 251 + SCX` in single speed and
    /// `252 + SCX` in double speed: the age `stat-mode` ladders
    /// (`stat-mode-dmgC-cgbBC`: SCX 0-1 read mode 0 at `k = 252`, SCX 2-5
    /// at 256, SCX 6-7 later; `stat-mode-ds-cgbBCE`: 252, 254, 254, 256,
    /// 256, 258, 258 for SCX 0-6) and
    /// `enable_display/ly0_late_scx7_m3stat_scx1_2`. The mode-0 interrupt is
    /// at `252 + SCX` at both speeds (`enable_display/ly0_m0irq_scx{0,1}{,_ds}_
    /// {1,2}`, gbmicrotest `int_hblank_{incs,nops}_scxN`): a dot after the
    /// reading in single speed and with it in double speed, as on every
    /// other line. With objects: `enable_display/enable_display_ly0_sprites_
    /// m0stat_{1,2}`.
    fn derived_lcd_on_stat(&self) -> u8 {
        if !self.enabled {
            return 0x80 | self.stat_en | (u8::from(self.lyc_interrupt_line) << 2);
        }
        let mode = if self.dot < LCD_ON_MODE3_DOT || self.m3_over(0) {
            0
        } else {
            3
        };
        0x80 | self.stat_en | (u8::from(self.lyc == 0) << 2) | mode
    }

    fn derived_stat_byte(&self, mode: u8) -> u8 {
        let cmp = lyc_flag(self.ly_late(), self.line, self.dot) == Some(self.lyc);
        0x80 | self.stat_en | (u8::from(cmp) << 2) | mode
    }
}

#[cfg(test)]
#[path = "line_clock_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "line_clock_rev_tests.rs"]
mod rev_tests;
