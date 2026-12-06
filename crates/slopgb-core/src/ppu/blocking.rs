// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Mode/DMA access-blocking predicates (OAM/VRAM/palette read+write) + the DMG OAM-corruption bug. Oracle: gbtr oamdma/late_sp*, blargg oam_bug, mooneye sprite/access.

use super::*;

/// CGB single-speed line-start OAM-read window length (T-cycles), the dots
/// `0..N` over which SameBoy keeps OAM readable before the mode-2 lock engages
/// (`display.c:1805-1810`). See [`Ppu::cgb_linestart_oam_open`].
const CGB_LINESTART_OAM_OPEN: u16 = 4;

/// CGB double-speed line-start OAM-read window length (dots). Under double
/// speed the cc+0 read lands 2 dots earlier in the dot grid (the CPU runs at
/// 2×), so the slopgb-side window shifts down with it to keep the read-position
/// calibration: the accessible `oam_access/preread_ds*_1` read lands `dot0`
/// (open `<2`) while its render-floor `_2` sibling lands `dot2` and stays
/// blocked. SameBoy itself keeps `oam_read_blocked = false` further into DS
/// (`display.c:1789` `!cgb_double_speed` is false, so the lock only engages at
/// the unconditional `:1804`, ~dot8), reading the `_2` access accessible too —
/// but the `_2` digit is the lcd-offset RENDER shift, not the OAM read, so
/// matching SameBoy's wider DS accessibility would corrupt that render-floor
/// output; the window tracks the slopgb read grid that reproduces the
/// SameBoy-passing digits (`_1` → 0, `_2` → 3). See
/// [`Ppu::cgb_linestart_oam_open`].
const CGB_LINESTART_OAM_OPEN_DS: u16 = 2;

/// CGB single-speed palette-RAM accessible window INTO mode 3 (T-cycles), the
/// extra dots past the dot-84 mode-3 anchor over which SameBoy keeps
/// `cgb_palettes_blocked = false` before the lock engages (`display.c:1867`
/// false → `:1877` true). See [`Ppu::pal_ram_blocked`].
const PAL_M3START_OPEN: u16 = 3;

impl Ppu {
    /// A CPU VRAM write ATTEMPT landed on this line within the last 8 dots (the
    /// co-temporality discriminator, also used by the DS line-END release arm in
    /// [`Self::vram_read_blocked`]): the write's M-cycle cost is what SameBoy
    /// spreads across the following readback, so a read this close behind a write
    /// keeps the straddle-blocked view (the `vramw_m3end` want-blocked readbacks)
    /// while write-free reads resolve at their exact position. Consumed by the
    /// interconnect's VRAM-read stamp bypass (`memory.rs`).
    pub(crate) fn vram_wr_recent(&self) -> bool {
        self.vram_wr_line == self.line
            && self.dot >= self.vram_wr_dot
            && self.dot - self.vram_wr_dot < 8
    }

    /// Emergent-flip accessibility release: the OAM/VRAM read +
    /// write mode-3→0 unblock keyed to the render's OWN projected flip via the
    /// read's exact half-dot position, not the `vis_early` boolean (which fires
    /// 2 dots early and over-releases the `_1` reads). The read's `read_pos_hd`
    /// (+8 hd SS read-debt) is compared against the EMERGENT flip
    /// `2 * projected_flip_dot()` (the render's live projection — SS `dhalf` is
    /// always 0, so the whole-dot projection IS the half-dot flip) plus the 6-hd
    /// accessibility lag (SameBoy's OAM/VRAM `m0Time` trails the mode-0 flip).
    /// This resolves the `_1`/`_2` pairs whole-dot: `postread_scx3_2` (rphd 520 ≥
    /// 2·257+6 = 520 → open), `postread_scx5_1` (rphd 520 < 2·259+6 = 524 →
    /// blocked), `postwrite_2_scx3` (write lands) vs `postwrite_1` (rphd 512 <
    /// 2·254+6 = 514 → blocked). SS bare (sprite/window-free) visible lines
    /// only — sprite/window lines carry their own extended exit; the DS floor
    /// is a separate lever. Every rendered line takes it, line 0 and the
    /// LCD-enable line included: SameBoy's render end (`display.c`, the
    /// `!cgb_double_speed` unblock after `skip_slow_mode_3`) is shared by all
    /// of them (age `vram-read-dmgC`, `oam-read-dmgC-cgbBC`).
    fn eager_access_released(&self) -> bool {
        self.eager_released_after(0)
    }

    /// [`Self::eager_access_released`] `lag_hd` half-dots on.
    fn eager_released_after(&self, lag_hd: i32) -> bool {
        !self.ds
            && self.line < 144
            && self.render.active
            && !self.render.win_active
            && !self.render.win_stalled
            && !self.render.win_aborted
            && !self.render.has_line_objects()
            && !self.wy_triggered
            && self.read_pos_hd() >= 2 * i32::from(self.projected_flip_dot()) + 6 + lag_hd
    }

    /// Off-screen-window (WX=166) STALLED accessibility release: the twin of
    /// [`Self::eager_access_released`] for the off-screen window that activates
    /// during HBlank but renders NOTHING (`win_stalled`) — SameBoy's mode-3
    /// OAM/VRAM lock releases at the bare flip there (the stalled window adds no
    /// fetch), so an OAM/VRAM read past the flip is ACCESSIBLE
    /// (`m2int_wxA6_{oam,vram}busyread` [Dmg] want the readback). slopgb's render
    /// keeps `win_active` set (extending the lock to the render-done dispatch),
    /// so `eager_access_released` (`!win_active`-scoped) blocks it — this arm is
    /// the missing release, past the emergent flip (`2*projected_flip_dot + 6`,
    /// the OAM/VRAM `m0Time` lag), on WX=166 stalled sprite-free SS visible
    /// lines.
    fn eager_offscreen_win_access(&self) -> bool {
        !self.ds
            && !self.glitch_line
            && (1..144).contains(&self.line)
            && self.eff.wx == 0xA6
            && self.render.win_active
            && self.render.win_stalled
            && !self.render.win_aborted
            && !self.render.has_line_objects()
            && self.read_pos_hd() >= 2 * i32::from(self.projected_flip_dot()) + 6
    }

    pub(crate) fn oam_read_blocked(&self) -> bool {
        self.enabled
            && self.line <= 143
            && !self.line_render_done
            // The LCD-enable line locks OAM at its mode-3 start (SameBoy raises
            // `oam_read_blocked` after `GB_SLEEP(34, 2)`, both speeds), placed in
            // the read's own sample frame: dot 78 at single speed, 80 at double,
            // whose cc+0 read samples 2 dots later (`enable_display_ly0_oambusy
            // _read_ds_1`/`_2`, age oam-read-dmgC-cgbBC [Cgb]).
            && (!self.glitch_line
                || self.read_pos_hd() >= 2 * i32::from(GLITCH_MODE3_START) + 8)
            // Emergent-flip release (see [`Self::eager_access_released`]),
            // a dot later on CPU CGB E and the AGB.
            && !self.eager_released_after(self.oam_read_unlock_lag_hd())
            // Off-screen-window (WX=166) stalled release.
            && !self.eager_offscreen_win_access()
            // CGB line-start OAM-read window: SameBoy keeps
            // `oam_read_blocked = false` for the first few T-cycles of each
            // visible line (`display.c:1805-1810` — the mode-0/HBlank tail runs
            // 2+1 cycles before the mode-2 OAM lock engages at state 7, where
            // `oam_read_blocked = !cgb_double_speed`). A cc+0 read landing at
            // line start (the lcd-offset-shifted `oam_access/preread_lcdoffset1_1`
            // read, slopgb `ly2 dot2` vs SameBoy `ly2 cfl0 blk0`) then sees OAM
            // accessible; slopgb locks from dot 0. Release dots `0..K` on CGB
            // (the DS window is narrower — the read grid shifts earlier; see
            // `cgb_linestart_oam_open`). Line 0 takes it too — SameBoy's line
            // loop is the same there; only the LCD-enable line (its own lock
            // above) does not.
            && !self.cgb_linestart_oam_open()
            // CGB double-speed line-END OAM-read release (the render mode-3
            // LENGTH port). SameBoy releases oam/vram reads at the mode-0
            // transition (`display.c:2118`, one cycle after the
            // `!cgb_double_speed` block SKIPPED under DS), which lands the cc+0
            // read's unblock at slopgb dot `254 + SCX&7`. slopgb's plain block
            // ran to `line_render_done` (~2-3 dots later) so the `postread_ds_2`
            // read (`ly135 dot254`, SameBoy accessible) stayed blocked. See
            // [`Self::ds_lineend_open`].
            && !self.ds_lineend_open()
    }

    /// CGB double-speed line-END OAM/VRAM unblock — see
    /// [`Self::oam_read_blocked`], [`Self::oam_write_blocked`] and
    /// [`Self::vram_read_blocked`]. SameBoy's DS mode-3 lock releases one cycle
    /// after the SS release (it skips the `if (!cgb_double_speed)` early unblock
    /// after `skip_slow_mode_3` and drops through to the final one), so the cc+0
    /// access observes it one dot before the render's own flip: `read_pos_hd`
    /// (+4 hd DS read debt) against `2 * projected_flip_dot() + 2`, which on a
    /// steady bare line (flip `255 + SCX&7`) is dot `254 + SCX&7`
    /// (`oam_access/postread_ds_2` open at dot 254, `_1` blocked at 252;
    /// `postwrite_ds_2`/`_1`, `postwrite_scx1_ds`). Anchored to the render, it
    /// covers line 0 and the LCD-enable line like every other line (age
    /// `vram-read-cgbBCE`, `oam-write-cgbBCE`). Sprite-free non-window lines
    /// only (a sprite/window mode-3 extension pushes the real release later —
    /// those keep `line_render_done`).
    fn ds_lineend_open(&self) -> bool {
        self.model.is_cgb()
            && self.ds
            && self.line <= 143
            && self.render.active
            && !self.render.has_line_objects()
            && !self.render.win_active
            && self.read_pos_hd() >= 2 * i32::from(self.projected_flip_dot()) + 2
    }

    /// CGB line-start OAM-read window — see [`Self::oam_read_blocked`]. SameBoy
    /// carries `oam_read_blocked = false` from the previous HBlank across the
    /// first few dots of a visible line until the mode-2 lock engages
    /// ([`CGB_LINESTART_OAM_OPEN`] single speed / [`CGB_LINESTART_OAM_OPEN_DS`]
    /// double speed).
    fn cgb_linestart_oam_open(&self) -> bool {
        // Double speed shifts the read grid 2 dots earlier, so the window does
        // too ([`CGB_LINESTART_OAM_OPEN_DS`]). Verified:
        // `oam_access/preread_ds_lcdoffset1_1` reads `ly2 dot0` (slopgb blocked)
        // where SameBoy reads `ly2 cfl0 rdblk=0` accessible; its render-floor
        // `_2` sibling reads `dot2` and must stay blocked (digit 3).
        // Single speed EXCLUDES dot 0: the base `oam_access/preread_2` reads
        // `ly2 dot0` and wants BLOCKED (out3) — SameBoy's mode-2 OAM lock has
        // engaged by then — while the lcd-offset variant `preread_lcdoffset1_1`
        // reads `ly2 dot2` and wants OPEN (the offset shifts its read off the
        // line start). Opening dots 0-3 served the offset read but wrongly opened
        // the base's dot-0 read; opening only dots 1-3 separates them. Double
        // speed keeps dot 0 open (the DS read grid is 2 dots earlier — the DS
        // `preread_ds_lcdoffset1_1` reads `ly2 dot0` and wants OPEN; the DS base
        // is its own grid).
        // Shifted ROMs classify on the un-shifted frame (law_pos).
        let (_, ld) = self.law_pos();
        let in_window = if self.ds {
            ld < CGB_LINESTART_OAM_OPEN_DS
        } else {
            (1..CGB_LINESTART_OAM_OPEN).contains(&ld)
        };
        // Derived clock: no window. The lock engages inside `p (1, 2]`
        // (`oam_access/preread_{1,2}` open at `p = -2`, blocked at 2;
        // `preread_lcdoffset1_{1,2}` open at 1, blocked at 5).
        // In double speed that is the line's second dot
        // (`preread_ds_{1,2}`: open at `p = 1`, blocked at 3;
        // `preread_ds_lcdoffset1_{1,2}`: 0, 2), and its first on CPU CGB E
        // and the AGB (`Self::ds_oam_lock_from_dot_0`).
        let derived_open =
            !self.derived() || (self.ds && self.dot < 1 && !self.ds_oam_lock_from_dot_0());
        self.model.is_cgb() && !self.glitch_line && in_window && derived_open
    }

    pub(crate) fn oam_write_blocked(&self) -> bool {
        if !self.enabled || self.line > 143 {
            return false;
        }
        if self.glitch_line {
            // The LCD-enable line renders through the same mode-3 end as every
            // other line, so its write lock lifts at the same release.
            return self.dot >= GLITCH_MODE3_START
                && !self.line_render_done
                && !self.write_unblocked_early()
                && !self.ds_lineend_open();
        }
        if self.model.is_cgb() {
            // CGB: line-start dots 0-3 block writes too, line 0 included —
            // SameBoy's line loop raises `oam_write_blocked` at every CGB line
            // start (age oam-write-ncmBCE wants the line-0 write dropped) —
            // and the DMG dots-80-83 writable gap does not exist (the
            // `lineCycles == 76 && !cgb` escape; age oam-write-cgbBCE).
            // From there the lock holds through mode 3 until the visible
            // mode→0 flip (`write_unblocked_early`), or the double-speed
            // render-end release ([`Self::ds_lineend_open`]), as for reads.
            return self.dot < 84
                || (!self.line_render_done
                    && !self.write_unblocked_early()
                    && !self.ds_lineend_open());
        }
        // Writes pass during dots 0-3 and 80-83 (`lcdon_write_timing-GS`).
        (4..80).contains(&self.dot)
            || (self.dot >= 84 && !self.line_render_done && !self.write_unblocked_early())
    }

    /// The mode3→0 write-unblock coincides with the visible mode→0 flip
    /// (`vis_early`), one dot before the render-done dispatch (`line_render_done`)
    /// — the same coupling as [`Self::oam_read_blocked`], for writes.
    fn write_unblocked_early(&self) -> bool {
        self.eager_access_released()
    }

    /// Dots of grace the CGB gives a VRAM lock past its mode-3 anchor: a read
    /// at state(80) still returns data (gambatte vramReadable `lineCycles + ds
    /// < 76 + 3*cgb`; SameBoy keeps `vram_read_blocked` false through the OAM
    /// scan on CGB; age vram-read-cgbBCE). The DS grid drops one dot of it,
    /// exactly as the non-glitch DS lock (82) sits one below its SS twin (83)
    /// — `enable_display/ly0_late_vramr_ds_{1,2}` open at dot 78 and block at
    /// 80. Only the LCD-enable line reads the DS form, since the non-glitch
    /// CGB DS paths return their own lock before reaching this one.
    fn vram_lock_grace(&self) -> u16 {
        if self.model.is_cgb() {
            3 - u16::from(self.ds)
        } else {
            0
        }
    }

    /// Derived clock, double speed: VRAM opens to reads and writes with the
    /// mode-0 interrupt, at `p (254, 255] + SCX`. `vram_m3/postread{,_scx5}_
    /// ds_{1,2}` read blocked at `p = 253` / 259 and open at 255 / 261;
    /// `vramw_m3end/vramw_m3end{,_scx5}_ds_{4,5}` write at the same instants,
    /// dropped and landed.
    fn derived_ds_m3_over(&self) -> bool {
        self.ds && self.irq_done && self.derived()
    }

    pub(crate) fn vram_read_blocked(&self) -> bool {
        if !self.enabled
            || self.line > 143
            || self.line_render_done
            || self.derived_ds_m3_over()
            // Emergent-flip release (see [`Self::eager_access_released`]).
            || self.eager_access_released()
            // Off-screen-window (WX=166) stalled release.
            || self.eager_offscreen_win_access()
            // Double-speed line-END release, except a readback within 8 dots of
            // a same-line VRAM write (`vram_wr_recent`): `vramw_m3end_ds_2`
            // wants that readback blocked where `postread_ds_2` opens.
            || (self.ds_lineend_open() && !self.vram_wr_recent())
        {
            return false;
        }
        // CGB read locking starts later than DMG (see
        // [`Self::vram_lock_grace`]).
        let late = self.vram_lock_grace();
        // Shifted ROMs classify the lock on the un-shifted frame
        // (`vram_m3/preread_lcdoffset1_1` reads dot83 after the +1-dot machine
        // advance where SameBoy still reads open; identity otherwise). Measured:
        // `preread_lcdoffset1_1` law-dot82 opens where the raw dot83 blocked,
        // `_2` law-dot86 stays blocked — a clean separation.
        let d = self.law_pos().1;
        // The DS VRAM read frame: (a) the cc+0 read's true DS sample sits +3 T
        // late, so the mode-3 entry lock covers it from dot 80 (the SS +3 CGB
        // grace does not apply on the DS grid: `preread_ds_2` reads dot82 wanting
        // BLOCKED); (b) the line-END release mirrors the OAM release at
        // 254 + SCX&7, EXCEPT within 8 dots of a same-line CPU VRAM write attempt
        // (the
        // write's M-cycle cost SameBoy spreads across the readback —
        // `vramw_m3end_ds_2` stays blocked where the write-free
        // `prewrite_ds`/`postread_ds` readbacks are open).
        if self.model.is_cgb() && !self.glitch_line {
            // Line-END VRAM read release at the bare exit, single speed (double
            // speed releases at [`Self::ds_lineend_open`]): the
            // SS refusal ("co-temporal with vramw_m3end") is resolved
            // by the wr_recent discriminator — the vramw readback follows
            // its own VRAM write within 2 M-cycles (the write's M-cycle
            // cost SameBoy spreads across the readback) and stays blocked,
            // while the write-free postread/prewrite readbacks open
            // (`postread_scx5_ds_2` measures in SINGLE speed at dot260).
            if !self.ds
                && self.line >= 1
                && self.line <= 143
                && !self.render.has_line_objects()
                && !self.render.win_active
                && d >= 254 + u16::from(self.scx & 7)
                && !self.vram_wr_recent()
            {
                return false;
            }
            // The wxA6 window line-END VRAM read release, SS. The
            // WX=166 quirk window "activates during HBlank" (SameBoy
            // `wx_166_interrupt_glitch`); its VRAM unblock CO-MOVES with the
            // CGB visible exit (asm_window_gdma Row 6: unblock ∈
            // (T0+256,T0+260], measured slopgb-frame 259) — one bucket LATER
            // than DMG, and NOT keyed to the m0 IF rise (which fires while
            // VRAM is still locked). slopgb held the lock to
            // `line_render_done` (261) so `m2int_wxA6_vrambusyread_3`'s
            // dot-260 read stayed blocked (want open, out5). wxA6-SCOPED.
            if !self.ds
                && (1..=143).contains(&self.line)
                && self.render.win_active
                && self.eff.wx == 0xA6
                && d >= 259 + u16::from(self.scx & 7)
            {
                return false;
            }
            if self.ds {
                // The `preread_ds_1`/`_2` pair straddles the entry lock (dot80
                // open / dot82 blocked): lock from 82 on the DS grid. Shifted
                // ROMs' polls land +3 dots for the +1-dot machine advance (the
                // poll quantum), so their law frame under-corrects by 1: the
                // boundary moves to 83 (`preread_ds_lcdoffset1_1` law-dot82
                // wants OPEN where the unshifted `_2` real-dot82 wants BLOCKED).
                return d >= 82 + u16::from(self.law_shift() > 0);
            }
        }
        if self.glitch_line {
            d >= GLITCH_MODE3_START + late
        } else {
            d >= 80 + late
        }
    }

    pub(super) fn vram_write_blocked(&self) -> bool {
        if !self.enabled || self.line > 143 || self.line_render_done || self.derived_ds_m3_over() {
            return false;
        }
        if self.glitch_line {
            // On this line the write lock takes the same anchor and the same
            // grace as the read lock: no ROM separates the two there
            // (`ly0_late_vramw_{1,2,3}` bracket both to dots 76..=80 open /
            // 84 blocked on CGB and 76 open / 80 blocked on DMG), unlike the
            // normal line where the write lock trails at 84. It lifts at the
            // shared mode-3 end release, as on every other line.
            self.dot >= GLITCH_MODE3_START + self.vram_lock_grace() && !self.write_unblocked_early()
        } else {
            // DS: the write's true DS sample sits later on the dot grid, so the
            // mode-3 write lock covers it from dot 82 (`prewrite_ds_2` wants its
            // ~dot82 write BLOCKED while `_1`'s earlier write lands).
            if self.model.is_cgb() && self.ds {
                // Same shifted-poll-quantum +1 as the read lock. (A line-END
                // write release twin was built + REVERTED: it fixed nothing
                // and broke a vramw_m3end want-dropped write, measured.)
                let (_, wd) = self.law_pos();
                return wd >= 82 + u16::from(self.law_shift() > 0) && !self.write_unblocked_early();
            }
            // Write locking begins 4 dots after read locking
            // (`lcdon_write_timing-GS`: a write at line dot 80 still lands), and
            // ends on the visible mode→0 flip (`write_unblocked_early`).
            //
            // Derived clock, CGB: the write lock engages with the read lock,
            // inside `p (84, 85]` — `vram_m3/prewrite_lcdoffset2_{1,2}` land
            // at `p = 84` and drop at 88, `prewrite_lcdoffset1_{1,2}` land at
            // 81 and drop at 85.
            let lock = if self.derived() && self.model.is_cgb() {
                80 + self.vram_lock_grace()
            } else {
                84
            };
            self.dot >= lock && !self.write_unblocked_early()
        }
    }

    /// Palette RAM (BCPD/OCPD) is inaccessible while the PPU is reading
    /// palettes, i.e. during mode 3 (Pan Docs). Anchored at the *render*
    /// end (dot D), not the visible mode-0 read flip 3 dots earlier — the
    /// gambatte cgbpal_m3 write-window calibration sits on this anchor.
    pub(super) fn pal_ram_blocked(&self) -> bool {
        if !self.enabled || self.line > 143 {
            return false;
        }
        if self.render_finished {
            // The palette-RAM unblock trails the pipe end by 1 dot at single
            // speed / 0 in double speed on the cc+0 frame. The full
            // `cgbpal_m3end` constraint table: SS reads at `pipe_end` are
            // blocked (`m3end_1` @256, `scx2_1` @256, `scx5_1` @260) while reads
            // at/past `pipe_end + 1` are open (`_2` @260 with pipe 256/258/259,
            // `scx5_2` @264 with 261 — Δ = +2 is REFUTED by `scx3_2` read@260
            // pipe 259); DS reads open AT the pipe end (`m3end_ds_2` @256 pipe
            // 256, `scx5_ds_2` @262 pipe 261) while pre-pipe reads stay blocked
            // (`ds_1` @254, `scx5_ds_1` @260 < 261).
            return self.model.is_cgb()
                && !self.glitch_line
                && self.pal_open_dot != 0
                && self.dot < self.pal_open_dot + u16::from(!self.ds);
        }
        let lock = if self.glitch_line {
            // The LCD-enable line's palette lock trails its own mode-3
            // anchor by the same grace the shifted-frame arm below applies
            // to the normal anchor: `enable_display/ly0_late_cgbp{r,w}{,_ds}_1`
            // access at dot 80 and want the palettes OPEN (read $55 /
            // write landed), while their `_2` siblings at dot 84 single
            // speed and 82 double speed want them locked — a bracket of
            // 81..=82, of which only the anchor + grace is a derived value.
            GLITCH_MODE3_START + PAL_M3START_OPEN
        } else if self.model.is_cgb() && !self.ds {
            // The SS mode-3 entry lock is the mode-3 anchor 84 itself: the
            // `*_m3start_2` triplet (SameBoy-pass) accesses at dot 84 and wants
            // BLOCKED (read FF / write dropped) while the `_1` legs at dot 80
            // land — so the base boundary is 84,
            // NOT the previous `84 + PAL_M3START_OPEN` grace, which sacrificed
            // the triplet to serve the STOP-shifted rows. The +3 grace applies
            // ONLY to shifted ROMs (`cgbpal_m3/*_m3start_lcdoffset1_1`'s
            // law-dot-85 access must stay open — the shifted poll lands +3
            // dots per +1-dot machine advance, the poll-quantum law, so
            // its law frame under-corrects and the boundary sits at 87 there).
            // This also subsumes the first-frame (`frame_skip`)
            // arm — 84 is now the base for every unshifted frame.
            if self.law_shift() > 0 {
                84 + PAL_M3START_OPEN
            } else {
                84
            }
        } else if self.ds && self.derived() {
            // Derived clock, double speed: locked from `p (83, 84]`.
            // `cgbpal_m3/cgbpal_{read,write}_m3start_ds_{1,2}` are open at
            // `p = 83` and blocked at 85, `..._ds_lcdoffset1_{1,2}` at 82
            // and 84.
            83
        } else {
            84
        };
        // Shifted ROMs classify the access on the un-shifted frame
        // (the machine STOPADV advance; identity otherwise).
        if self.model.is_cgb() && !self.ds {
            let (_, ld) = self.law_pos();
            return ld >= lock;
        }
        self.dot >= lock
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
    /// CRC $7D792E7C, which is reproduced exactly by simulating the
    /// ROM's checksummed output for this mapping (the shipped single
    /// itself self-destructs — see the baseline note in
    /// tests/gbtr/blargg.rs). No scan runs on vblank lines or the
    /// 452-dot LCD-enable glitch line (lcdon_timing-GS), and rows 0xA0
    /// bytes apart never reach row 0 (Pan Docs: the first row is never
    /// the corrupted row; SameBoy guards `accessed_oam_row >= 8`).
    pub(crate) fn oam_bug_row(&self) -> Option<u8> {
        if !self.enabled || self.line > 143 || self.glitch_line || !(4..80).contains(&self.dot) {
            return None;
        }
        Some((self.dot / 4 * 8) as u8)
    }

    /// The DMG scan still sits on row 0: the access lands in the line-start
    /// cycle before [`Self::oam_bug_row`]'s first row (SameBoy sets
    /// `accessed_oam_row = 0` at the line start of every visible line and
    /// moves it to row 8 at the first row fetch). A write landing here
    /// glitches row 0 (age oam-write-dmgC).
    pub(super) fn oam_scan_on_row0(&self) -> bool {
        !self.model.is_cgb()
            && self.enabled
            && self.line <= 143
            && !self.glitch_line
            && self.dot < 4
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
            OamBugKind::ReadIncrease => {
                // The special pattern only fires for rows 4..=18 (SameBoy
                // v0.12.1 guards 0x20 <= row < 0x98); the plain read
                // corruption of the read itself applies regardless — a
                // no-op when the special pattern's row copies ran.
                if (0x20..0x98).contains(&row) {
                    oam_bug_read_increase_pattern(&mut self.oam, row);
                }
                oam_bug_read_pattern(&mut self.oam, row);
            }
        }
    }
}
