// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! BG fetcher + FIFO + the mode-0/IRQ-flip end-of-line grid (pipe-end projection, SCX hunt, flip/IRQ dot leads). Oracle: gbtr bgtile*/m0enable, gbmicrotest hblank_int/int_hblank, mooneye intr_2_mode0_timing.

use super::*;

impl Ppu {
    /// Consume one stall dot. While a sprite fetch holds the pipeline
    /// (prefill or mid-line), the BG fetcher keeps stepping in real time
    /// (`fetch_run`) until it parks with a completed row — see the field
    /// docs.
    pub(super) fn stall_tick(&mut self) {
        // The object-fetch marker counts down here; a DMG-family LCDC.1 clear
        // is applied where the write reaches the fetcher
        // (`Ppu::dmg_lcdc_write_conflict`). A CGB fetch, once started, always
        // completes (SameBoy memory.c:1562 aborts on `!GB_is_cgb` only).
        self.render.obj_abort = self.render.obj_abort.saturating_sub(1);
        self.sprite_plane_reads();
        self.render.stall -= 1;
        if self.render.fetch_run > 0 {
            self.render.fetch_run -= 1;
            self.fetcher_step();
        }
    }

    /// The DMG-family LCDC write as the pixel pipeline sees it (SameBoy
    /// `GB_CONFLICT_DMG_LCDC`, sm83_cpu.c): one dot before the pipeline view
    /// takes the new value (`last`, the commit), an LCDC.1 clear already
    /// lands while an object fetch is running, or — DMG, not MGB — when the
    /// next pixel out is pixel 0. Either way, a clear reaching a running
    /// object fetch aborts it (memory.c:1561, `during_object_fetch` LCDC
    /// write). The SGB has no early bit: it writes the new value and the old
    /// back on that dot, which only aborts (`GB_CONFLICT_SGB_LCDC`).
    ///
    /// Derived clock: LCDC.2 lands on that early dot, in both directions (the
    /// object planes read it there, `sprite_row_addr`), and LCDC.0 does not:
    /// mealybug `m3_lcdc_obj_size_change{,_scx}_dmg_blob.png` and
    /// `m3_lcdc_bg_en_change_dmg_blob.png`
    /// (`dmg_object_planes_see_lcdc2_a_dot_before_the_mixer_does`,
    /// `dmg_bg_enable_lands_with_the_rest_of_the_write`). The legacy clock
    /// reads `old | (new & BG_EN)` there, an LCDC.0 set a dot early.
    pub(in crate::ppu) fn dmg_lcdc_write_conflict(&mut self, value: u8, last: bool) {
        let old = self.eff.render_lcdc;
        let falls = old & LCDC_OBJ_ENABLE != 0 && value & LCDC_OBJ_ENABLE == 0;
        let fetching = self.render.obj_abort > 0;
        if last {
            self.eff.render_lcdc = value;
        } else if !matches!(self.model, Model::Sgb | Model::Sgb2) {
            let r = &self.render;
            let pixel0_next = r.lx == 0 && r.prefill_pos >= 8 && r.hunt_done && r.discard == 0;
            let early_clear = falls && (fetching || (self.model != Model::Mgb && pixel0_next));
            let obj = if early_clear {
                0
            } else {
                old & LCDC_OBJ_ENABLE
            };
            self.eff.render_lcdc = if self.derived() {
                (old & !(LCDC_OBJ_ENABLE | LCDC_OBJ_SIZE)) | obj | (value & LCDC_OBJ_SIZE)
            } else {
                (old & !LCDC_OBJ_ENABLE) | obj | (value & LCDC_BG_ENABLE)
            };
        }
        if falls && fetching {
            self.dmg_abort_obj_fetch();
        }
    }

    /// Cancel the running object fetch: the pipeline resumes on this dot
    /// (SameBoy cuts the fetch's sleep short and pops at once), and neither it
    /// nor any later object queued at the same position reads its row — the
    /// later ones never start, LCDC.1 now being clear. The objects stay
    /// marked fetched, as SameBoy keeps an aborted object in its list (the
    /// jump to display.c:2061 skips its `n_visible_objs--`), so the line
    /// keeps its object-fetch flip lead.
    fn dmg_abort_obj_fetch(&mut self) {
        let slot = usize::from(self.render.obj_abort_slot);
        self.render.obj_abort = 0;
        self.render.stall = 0;
        self.render.fetch_run = 0;
        let Some(&Sprite { x, .. }) = self.render.sprites.get(slot) else {
            return;
        };
        let r = &mut self.render;
        let n = usize::from(r.n_sprites);
        for (j, s) in r.sprites.iter().enumerate().take(n) {
            if s.x == x {
                r.obj_lo_at[j] = 0;
                r.obj_hi_at[j] = 0;
            }
        }
    }

    /// Advance the output position and fire the pipe-end anchors:
    ///
    /// * lx 159 (gambatte xpos 167): the HBlank DMA trigger leads the
    ///   pipe end by one dot (see [`Ppu::hdma_lead`]).
    /// * lx 160 (xpos 168): the pipeline ends; `render_finished` anchors
    ///   the HBlank-DMA window and CGB palette-RAM blocking (gambatte
    ///   hdma_start/cgbpAccessible calibration — must not move with the
    ///   visible flip, which leads it: see [`Ppu::m0_flip_events`]).
    pub(super) fn advance_lx(&mut self) {
        self.render.lx += 1;
        match self.render.lx {
            159 => self.hdma_lead = true,
            160 => {
                self.render.active = false;
                self.render_finished = true;
                // Record the pipe-end dot for the palette unblock law
                // (see `Ppu::pal_open_dot`).
                self.pal_open_dot = self.dot;
                // The CGB palette-RAM unblock (this `render_finished` rise)
                // is half-classified by the interconnect for the cc+2
                // MID-phase FF69/FF6B read (sub-dot event-phase model);
                // bare steady-state lines only (see `m0_access_flip`). The
                // `lead_eighths` carried here is 0 (net-zero whole-M-cycle
                // commit).
                self.pal_access_flip =
                    (self.render.fetched == 0 && !self.render.win_active && !self.glitch_line)
                        .then_some(0i8);
                if !self.m0_src {
                    // Zero-lead lines (DMG aborted windows) flip at the
                    // pipe end itself; also the safety net for any
                    // projection miss.
                    self.m0_src = true;
                    self.m0_rise_dot = true;
                    self.line_render_done = true;
                    self.irq_done = true;
                    self.flip_dot = self.dot;
                }
            }
            _ => {}
        }
    }

    /// The mode-0 STAT IRQ rise and the externally visible mode-0 flip
    /// (STAT mode bits read 0, OAM/VRAM unblock), evaluated once per
    /// mode-3 dot (after the dot's render step). Both land on the same
    /// dot, leading the pipe end *including every late stall* by 2 dots
    /// on a bare line — 254 + SCX%8 + penalties — 1 dot in double speed
    /// or after a window start, 0 after a DMG window abort (the `lead`
    /// computation below; gambatte's xpos-166/167 event pair and its
    /// cc+2 access offset fold to one dot in our end-sampled lattice).
    /// The pins: the gbmicrotest hblank_int_scx0-7 dispatch
    /// grid and hblank_int_scx*_if_b/c FF0F-vs-dispatch races (IRQ),
    /// the wilbertpol intr_2_mode0_scx*_nops STAT polls and mooneye's
    /// intr_2_mode0_timing/_sprites windows (flip), and mooneye
    /// hblank_ly_scx_timing-GS plus gbmicrotest int_hblank_halt_scx0-7
    /// (the halt-wake view of the same rise).
    ///
    /// On hardware this is the fetcher/sprite machinery going idle
    /// while the FIFO drains its last pixels, a combinational condition
    /// — modelled here as a projection over the renderer's committed
    /// state: the line ends in `stall + refill + pixels-left` dots once
    /// no sprite fetch or window start can intervene. The projection is
    /// exact for every pinned case; window starts inside the final tile
    /// (WX 164-166) can land it ±1 dot (the gambatte wx_166 rows judge
    /// those).
    ///
    /// `m0_src` also takes over the OAM blocking level gaplessly so an
    /// enabled mode-2 source still blocks the edge (gambatte
    /// m2int_m0irq).
    pub(in crate::ppu) fn m0_flip_events(&mut self) {
        if self.m0_src || !self.render.active {
            return;
        }
        let (proj, lead) = self.flip_projection();
        let r = &self.render;
        // The sub-dot event-phase model calibrates the
        // accessibility-unblock sub-dot phase for STEADY-STATE BARE-line
        // flips only. Sprite/window mode-3 extensions push the visible
        // flip onto its mooneye/gbmicrotest-frozen dot (above), and the
        // LCD-enable glitch line runs a 452-dot/dot-82-pipe geometry — both
        // carry a different cc+2 accessibility phase (gambatte
        // oam_access/10spritesprline_postread_2 reads unblocked; gbmicrotest
        // lcdon_to_oam_unlock/oam_read_l0 + mooneye lcdon_timing-GS unlock
        // earlier). Gate the OAM-read MID signal to those lines.
        let bare_flip = r.fetched == 0 && !r.win_active && !self.glitch_line;
        // Back-date the CPU-visible mode→0 boundary (`vis_mode`) AHEAD of the
        // dispatch flip (single
        // speed): `vis_early` rises here while `m0_src`/`line_render_done` (the
        // IRQ dispatch) stay at `proj <= lead` below, so the visible mode reads 0
        // at SameBoy's `visible_mode0_dot` without moving the dispatch — the
        // instrumented kernel-pair separator (`m0int_m3stat_2` read reads mode 0,
        // `m2int_m3stat_1` stays mode 3). Bare lines use `lead + 3` (our-line
        // dot 251, the kernel −1 net shift); sprite/window lines use `lead + 4`:
        // their sprite-extended mode-3 geometry shifts the boundary, and +4
        // lands it at SameBoy's frame there — measured to lift the gambatte
        // sprite `m3stat_2` reads (the sprite analogs of the kernel m0int) + mooneye
        // `intr_2_mode0_timing_sprites`, window reads neutral. The LCD-enable
        // glitch line also takes `lead + 4`: there +4 is the *full*
        // single-speed read offset, so the visible mode→0 EXIT is observationally
        // neutral — `vis_early` anticipates `line_render_done` by the same 4 dots
        // the cc+0 read samples early, and `vis_mode`'s glitch branch (paired with
        // its 78→74 entry back-date) reproduces the cc+4 view
        // (`lcdon_timing-GS` STAT tables; gambatte enable_display / post-enable
        // m3stat). `bare_flip` is false on the glitch line, so it lands in the +4
        // arm. DS excluded (the DS read offset is 2, deferred). `vis_early`
        // anticipates the visible mode→0 flip by the same dots the cc+0 read
        // samples early, and IS set below on single-speed lines (`!self.ds`).
        // The IRQ side (`mode_for_interrupt`/`prev_done`, reclock.rs) keys on
        // `line_render_done`, never `vis_early`, so the counter-pinned dispatch
        // dot is untouched. Bare-flip lines lead the dispatch by 3, others by 4;
        // single-speed only (`!self.ds`).
        let early_lead = if bare_flip { 3 } else { 4 };
        if !self.ds && !self.vis_early && proj <= lead + early_lead {
            self.vis_early = true;
        }
        // A WX = 0xA6 window renders nothing, so the IRQ-side latch flips where
        // the line would have ended without it — the bare-line end, 254 + SCX&7
        // — while the CPU-visible mode bits keep the window's extension that
        // `Ppu::vis_exit_hd` models. SameBoy's two-latch split
        // (`mode_for_interrupt` against `STAT & 3`) in the one configuration
        // where the two genuinely separate.
        // Pins gambatte/window/m2int_wxA6{,_spxA7}_m0irq*_2 and
        // m0enable/enable_wxA6_2x_spxA7_ds_{1..4}, whose STAT reads straddle the
        // raise: those rows bracket the base to 253..255, and 254 is the bare
        // flip the rest of the PPU already uses.
        if !self.irq_done
            && self.render.win_active
            && self.eff.wx >= 0xA6
            && self.line < 144
            && self.dot >= 254 + u16::from(self.eff.scx & 7)
        {
            self.irq_done = true;
        }
        // Derived clock, double speed: the mode-0 interrupt rises at
        // `p (254, 255] + SCX`, with the mode-0 reading and a dot before the
        // render's flip (`m2int_m0irq/m2int_m0irq{,_scx5}_ds_{1,2}`: FF0F
        // clear at `p = 253` / `259`, set at 255 / 261).
        // On the LCD-on line likewise, `252 + SCX` dots after the enabling
        // M-cycle starts (`enable_display/ly0_m0irq_scx{0,1}_ds_{1,2}`).
        //
        // At either speed the interrupt does not wait for objects at X 167:
        // they are matched on the last pixel position, which is where the
        // line ends for the interrupt, and only FF41 and the locks keep
        // mode 3 through their fetches. Gambatte
        // `sprites/10spritesPrLine_10xposA7_m0irq_{1,2}` [dmg08, cgb04c]:
        // FF0F is clear at `p = 254` and set at 258, the bare line's
        // bracket, on a line whose FF41 reads mode 3 at 306 and mode 0 at 310
        // (`10spritesPrLine_10xposA7_m3stat_{1,2}`). One position earlier
        // the interrupt waits with the mode: `10xposA6_m0irq_{1,2}` are clear
        // at 306 and set at 310.
        if !self.irq_done && self.derived() {
            let (irq_proj, irq_lead) = self.projection(false);
            if irq_proj <= irq_lead + u16::from(self.ds) {
                self.irq_done = true;
            }
        }
        if proj <= lead {
            self.m0_src = true;
            self.m0_rise_dot = true;
            self.line_render_done = true;
            self.irq_done = true;
            self.flip_dot = self.dot;
            // The window vis-HOLD foundation. SameBoy
            // extends a TRIGGERING window's CPU-visible mode-3 to ≈ `263 + SCX&7`
            // (the measured window-length law), PAST this counter-pinned dispatch
            // dot; slopgb's window flip is flat at ~261. Record the hold target so
            // `vis_mode` keeps reading mode 3 until it, WITHOUT moving the dispatch
            // (`line_render_done`). Set here for win-active single-speed lines
            // (`!self.ds && self.render.win_active`); it is the visible-mode half
            // of the window-length model. See the `vis_hold_until` field docs.
            if !self.ds && self.render.win_active {
                self.vis_hold_until = 263 + u16::from(self.scx & 7);
            }
            // The accessibility unblock (this `line_render_done` rise) is
            // half-classified by the interconnect for the cc+2 MID-phase
            // OAM read (sub-dot event-phase model).
            //
            // Boundary-coincident accessibility release. The interconnect's
            // stamp blocks an OAM/VRAM access landing in the unblock M-cycle's
            // SECOND HALF (`event_phase` commit eighth > ACCESS_PHASE) — the cc+2
            // MID-frame model. But under the cc+0 read SameBoy unblocks AT the
            // boundary: `vram_m3`/`oam_access` `postread_scx2/scx5_2` read
            // ACCESSIBLE on the dot `line_render_done` fires, not the trailing
            // mode 3. A read 4 dots earlier (`_1`, a different M-cycle) sees no
            // stamp and stays blocked, so releasing the boundary M-cycle's stamp
            // is a clean separation (CGB single speed). Push
            // the M0Access edge to phase 0 (`lead = -8` clamps there) so the cc+0
            // access is never pre-empted. SINGLE SPEED only: the same release in
            // double speed unblocks the DS VRAM-WRITE path too (the stamp gates
            // writes at `memory.rs` `0x8000..=0x9FFF if stamp_blocks`), regressing
            // the `vramw_m3end_scx5_ds_{2,4}` write-end floors — the DS read grid
            // stays parked. Bare lines + `!ds`.
            let access_lead = if !self.ds { -8i8 } else { 0i8 };
            // (The derived clock places the release on a whole dot,
            // `Ppu::m3_over`: no sub-cycle stamp.)
            self.m0_access_flip = (bare_flip && !self.derived_cpu()).then_some(access_lead);
            // The STAT mode-bit flip routes the double-speed FF41 mode-bit
            // read at the cc+2 MID phase (sub-dot event-phase model; gambatte
            // sprites m3stat_ds). Gated to
            // sprite-extended lines (`r.fetched != 0`): bare-line DS reads
            // that reach FF41 through the DMA-cycle / lcd-offset chains
            // (dma/gdma/hdma_cycles_scx5_ds_2, lcd_offset m0stat_count) sit at
            // a different sub-cycle offset within the same M-cycle half, so the
            // sprite-extended gate is the only line class this override covers.
            // Sprite lines are the clean, hold-floor-safe subset.
            self.m0_stat_flip = (r.fetched != 0).then_some(0i8);
        }
    }

    /// Test set-up: mode 3 with the pixel pipe `left` dots from its end
    /// and nothing but pixels to shift out.
    #[cfg(test)]
    pub(in crate::ppu) fn set_pipe_left(&mut self, left: u8) {
        let r = &mut self.render;
        (r.active, r.bg_count, r.stall, r.lx) = (true, 8, 0, 160 - left);
    }

    /// The pure flip projection `(proj, lead)` exactly as
    /// [`Self::m0_flip_events`] evaluates it each mode-3 dot: the dispatch
    /// fires when `proj <= lead`, so the PROJECTED dispatch dot from any
    /// mid-render read position is `dot + proj - lead`. Split out so the
    /// half-dot bare-exit law (`stat_irq.rs::vis_mode_read`) can
    /// anchor the CPU-visible mode-3→0 exit to the render's own projected
    /// flip BEFORE it fires — which tracks mid-line SCX writes through the
    /// fine-scroll hunt (late_scx4 / scx_m3_extend) where a live-`scx`
    /// closed form cannot. Pure (`&self`).
    pub(in crate::ppu) fn flip_projection(&self) -> (u16, u16) {
        self.projection(true)
    }

    /// [`Self::flip_projection`], with or without the fetches of objects
    /// still ahead on the last pixel position (X 167), which the mode-0
    /// interrupt does not wait for (`Ppu::m0_flip_events`).
    fn projection(&self, last_position_objects: bool) -> (u16, u16) {
        let r = &self.render;
        let mut proj = r.stall + (160 - u16::from(r.lx));
        // Dots until the FIFO can pop again (it refills mid-fetch only
        // after a window start in the final tile).
        if r.bg_count == 0 {
            proj += match r.phase {
                FetchPhase::TileNoWait => 6,
                FetchPhase::TileNo => 5,
                FetchPhase::LoWait => 4,
                FetchPhase::Lo => 3,
                FetchPhase::HiWait => 2,
                FetchPhase::Hi | FetchPhase::Push => 1,
            };
        }
        // Sprite fetches still ahead of the output position: the base
        // cost plus the first-per-tile alignment penalty (mirrors the
        // fetch path without committing the tile set).
        if self.obj_fetch_enabled() {
            let mut tiles = r.penalty_tiles;
            for i in 0..usize::from(r.n_sprites) {
                if r.fetched & (1 << i) != 0 {
                    continue;
                }
                let x = r.sprites[i].x;
                if x == 167 && !last_position_objects {
                    continue;
                }
                if (8..168).contains(&x) && x - 8 >= r.lx {
                    proj += OBJ_FETCH_DOTS;
                    let v = self.penalty_pos(x);
                    if tiles & (1u64 << (v >> 3)) == 0 {
                        tiles |= 1u64 << (v >> 3);
                        proj += 5u16.saturating_sub(v & 7);
                    }
                }
            }
        }
        // A window start still ahead: 6 dots (FIFO restart) plus the dot the
        // WX comparator takes to see the pixel at `WX - 7` pop (it fires the
        // dot after), or the 2-dot DMG WX=166 aborted-start freeze. A
        // reactivation zero pixel (±1 dot, boundary-dependent) is not
        // projected.
        let wx = self.eff.wx;
        if self.eff.lcdc & LCDC_WIN_ENABLE != 0
            && self.wy_triggered
            && (7..=166).contains(&wx)
            && wx - 7 >= r.lx
        {
            let dmg_166 = !self.model.is_cgb() && wx == 166;
            // Derived clock: a DMG WX 166 match does not hold the line
            // (`Ppu::window_trigger_step`).
            let freeze = if self.derived() { 0 } else { 2 };
            if !r.win_active {
                proj += if dmg_166 { freeze } else { 7 };
            } else if dmg_166 && !self.win_start_pending {
                proj += freeze;
            }
        }
        // Sprite-laden lines flip 3 dots before the pipe end: the 6-dot
        // object fetch (`OBJ_FETCH_DOTS`) puts the pixels a dot later than
        // the mode-0 flip the mooneye/gbmicrotest IRQ grids hold (the
        // photographs move the pixels, the IRQ grids hold the flip).
        let lead = (2 + u16::from(r.fetched != 0) - u16::from(self.ds))
            .saturating_sub(u16::from(r.win_stalled) + u16::from(r.win_aborted));
        (proj, lead)
    }

    /// A stall source engaged after the mode-0 flip already fired (a
    /// late WY/WX/LCDC write armed a window start or sprite fetch inside
    /// the final tile): the flip is a combinational level on hardware —
    /// the fetcher waking back up drops STAT back to mode 3, re-blocks
    /// OAM/VRAM and lowers the IRQ source until the projection re-fires
    /// (gambatte window/late_wy_* and late_disable_* m3stat rows pin the
    /// drop; an IF bit already latched stays latched, matching the
    /// edge-pulse the hardware line produced).
    pub(super) fn m0_unflip(&mut self) {
        if self.m0_src && self.render.active {
            self.m0_src = false;
            self.m0_rise_dot = false;
            self.line_render_done = false;
            self.irq_done = false;
            self.flip_dot = 0;
            // The visible back-date drops with the dispatch. See the
            // `vis_early` field docs.
            self.vis_early = false;
            self.vis_hold_until = 0;
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the background fetcher, one arm per fetch step"
    )]
    pub(super) fn fetcher_step(&mut self) {
        self.render.scx_ring_i = (self.render.scx_ring_i + 1) & 7;
        let ri = self.render.scx_ring_i as usize;
        self.render.scx_ring[ri] = self.eff.scx;
        // The fetcher reads the pipeline view of LCDC (`render_lcdc`: bit 3 BG
        // map, bit 4 tile data, bit 6 window map), which a mid-mode-3 write
        // reaches on its landing dot. The DMG family reads it on each VRAM
        // read's own dot. A CGB forms the address on the step's first dot
        // (`Render::t_lcdc`): the legacy clock reads the single-speed
        // tile-data bit on the read dot instead.
        if self.render.phase == FetchPhase::TileNoWait
            && std::mem::take(&mut self.render.win_end_pending)
        {
            self.window_abort_render();
        }
        let lcdc = self.eff.render_lcdc;
        self.render.scy_ring[ri] = self.eff.scy;
        // CGB: each step forms its VRAM address on its first dot and reads on
        // its second (SameBoy `GB_FETCHER_GET_TILE_T1` / `_DATA_LOWER_T1` /
        // `_DATA_HIGH_T1`, display.c:945-1067): the map select and SCX are taken
        // there at both speeds, SCY (`fetcher_y` afresh for every step on
        // CGB-C) at single speed. The pipeline views land on SameBoy's write
        // instants (`Ppu::stage_write`), so the fetch reads what SameBoy's does.
        let t1_frame = self.model.is_cgb() && !self.ds;
        // The line's first visible tile is fetched two dots late on our grid
        // (see `map_scy_formed`), so its scroll comes from two dots back.
        let first_tile = if self.render.fetch_x == 0 && !self.render.first_discard {
            2
        } else {
            0
        };
        if t1_frame
            && matches!(
                self.render.phase,
                FetchPhase::TileNoWait | FetchPhase::LoWait | FetchPhase::HiWait
            )
        {
            self.render.t_scy = self.render.scy_ring[(ri + 8 - first_tile) & 7];
        }
        // CGB: the tile-data address is formed on the step's first dot too,
        // area bit included (the legacy clock: double speed only). A write
        // landing on the read dot does not move the address; it corrupts the
        // read (`Ppu::tile_data_read`).
        let first_dot_area = self.model.is_cgb() && (self.ds || self.derived());
        if first_dot_area && matches!(self.render.phase, FetchPhase::LoWait | FetchPhase::HiWait) {
            self.render.t_lcdc = lcdc;
        }
        let data_lcdc = if first_dot_area {
            self.render.t_lcdc
        } else {
            lcdc
        };
        if self.model.is_cgb() && self.render.phase == FetchPhase::TileNoWait {
            self.render.t_lcdc = lcdc;
            // Double speed takes the first tile's SCX two dots back as well;
            // single speed reads it live (`scx_0761c0/scx_during_m3_3/_4` [Cgb]
            // break with the lead, measured).
            let lead = if self.ds { first_tile } else { 0 };
            self.render.t_scx = self.render.scx_ring[(ri + 8 - lead) & 7];
        }
        let scy = if t1_frame {
            self.render.t_scy
        } else {
            map_scy_formed(&self.render, self.ds && !self.derived())
        };
        let scx = self.eff.scx;
        match self.render.phase {
            FetchPhase::TileNoWait => self.render.phase = FetchPhase::TileNo,
            FetchPhase::TileNo => {
                // Tile number (+ attributes on CGB) from the tile map. The
                // row is sampled from SCY here for the *map* address only;
                // the data reads re-sample it (see `bg_tile_addr`).
                let map_lcdc = if self.model.is_cgb() {
                    self.render.t_lcdc
                } else {
                    lcdc
                };
                let map_scx = if self.model.is_cgb() {
                    self.render.t_scx
                } else {
                    map_scx_formed(&self.render, self.obj_fetch_enabled())
                };
                let (map_bit, row, col) = if self.render.win_mode {
                    (LCDC_WIN_MAP, self.win_line >> 3, self.render.fetch_x & 31)
                } else {
                    (
                        LCDC_BG_MAP,
                        self.ly.wrapping_add(scy) >> 3,
                        bg_map_col(
                            map_scx,
                            self.render.lx,
                            self.render.fetch_x,
                            self.model.is_cgb(),
                            self.render.stall == 0,
                            self.render.hunt_done,
                            scx & 7 != self.render.hunt_fine,
                        ),
                    )
                };
                let base = if map_lcdc & map_bit != 0 {
                    0x1C00
                } else {
                    0x1800
                };
                let map = base + usize::from(row) * 32 + usize::from(col);
                self.render.t_no = self.vram[map];
                self.render.t_attr = if self.model.is_cgb() {
                    self.vram[0x2000 + map]
                } else {
                    0
                };
                self.render.phase = FetchPhase::LoWait;
            }
            FetchPhase::LoWait => self.render.phase = FetchPhase::Lo,
            FetchPhase::Lo => {
                let addr = self.bg_tile_addr(data_lcdc, scy);
                self.render.t_lo = self.tile_data_read(addr);
                self.latch_tile_data(data_lcdc, addr, false);
                self.render.phase = FetchPhase::HiWait;
            }
            FetchPhase::HiWait => self.render.phase = FetchPhase::Hi,
            FetchPhase::Hi => {
                let addr = self.bg_tile_addr(data_lcdc, scy) + 1;
                self.render.t_hi = self.tile_data_read(addr);
                self.latch_tile_data(data_lcdc, addr, true);
                if self.render.first_discard {
                    // The first tile fetch of the line is thrown away and
                    // restarted: 12 dots of mode 3 before the first pixel.
                    self.render.first_discard = false;
                    self.render.phase = FetchPhase::TileNoWait;
                } else if self.render.bg_count == 0 && self.push_allowed() {
                    self.push_bg_row();
                } else {
                    self.render.phase = FetchPhase::Push;
                }
            }
            FetchPhase::Push => {
                if self.render.bg_count == 0 && self.push_allowed() {
                    self.push_bg_row();
                }
            }
        }
    }

    /// A BG/window tile-data read at `addr`, through the CGB `tile_sel`
    /// glitch: a read on the dot the pipeline takes an LCDC.4 change
    /// (`tile_sel_glitch`) does not return the byte at its address. Caught
    /// in a clear it returns the tile number, when that is below $80; caught
    /// in a set, the last byte read in the $8000 addressing mode
    /// (`Render::sel_glitch_data`).
    ///
    /// Matt Currie, "The Comprehensive Game Boy PPU Documentation" (TILE_SEL):
    /// a clear "on the same T-cycle as a bitplane data read" uses the tile
    /// index, a set "bitplane 1 data from the most recently drawn sprite" or
    /// from the tile drawn "when TILE_SEL was last reset". Mealybug
    /// `m3_lcdc_tile_sel_change2_cgb_c.png` decodes to exactly that. Its
    /// writes are sampled at `p` = 122 / 130, 146 / 154 and 170 / 178, and
    /// each band's two objects move the tile grid one dot. Lines 24-31: the
    /// set at 122 lands on tile C's low read, which shows the object's high
    /// plane; the clear at 130 on D's low read (the tile number); the set at
    /// 146 on F's low read, which shows D's low plane from the $8000 area;
    /// the set at 170 on I's, which shows G's. Lines 40-47 are the same on
    /// the high reads. One dot earlier (lines 16-23) C's low read takes the
    /// new area, one dot later (lines 32-39) the old one. Age `m3-bg-lcdc`
    /// [Cgb] line 64, writes sampled at `p` = 130 and 146 landing on low
    /// reads: the clear gives the tile number `$55` (x 40), the set the last
    /// byte read from the $8000 area, `$00` (x 56).
    ///
    /// The legacy clock glitches a single-speed clear only, and reads the
    /// last high-plane byte for a double-speed set.
    pub(in crate::ppu) fn tile_data_read(&self, addr: usize) -> u8 {
        if self.tile_sel_glitch != 1 {
            return self.vram[addr];
        }
        // The area the step formed its address in, before the change.
        let area_8000 = !(self.ds || self.derived()) || self.render.t_lcdc & LCDC_TILE_DATA != 0;
        if !area_8000 {
            self.render.sel_glitch_data
        } else if self.render.t_no < 0x80 {
            self.render.t_no
        } else {
            self.vram[addr]
        }
    }

    /// Keep the byte a tile-data read at `addr` found, for a later read
    /// caught in an LCDC.4 set (`Ppu::tile_data_read`). Derived clock: every
    /// read made in the $8000 addressing mode, a read caught in an LCDC.4
    /// clear included (the fetcher takes the tile number, VRAM is still read
    /// at the address the step formed). The legacy clock keeps high-plane
    /// bytes and a glitched low read's.
    fn latch_tile_data(&mut self, data_lcdc: u8, addr: usize, high: bool) {
        let glitch = self.tile_sel_glitch == 1;
        let area_8000 = data_lcdc & LCDC_TILE_DATA != 0;
        let keep = if self.derived() {
            area_8000
        } else if high {
            // A glitched $8800-area read leaves the byte as it was.
            !glitch || !self.ds || area_8000
        } else {
            glitch && area_8000
        };
        if keep {
            self.render.sel_glitch_data = self.vram[addr];
        }
    }

    /// The first push of a line waits for the pause-aware startup walk:
    /// the FIFO ships nothing before pause-aware dot 13 (pos_dot 12 is
    /// the push dot of the bare 12-dot startup), so a prefill sprite
    /// stall whose free-running fetch completes early still pops pixel 0
    /// exactly `stall` dots late (the mooneye X=0 cost-10 anchor and the
    /// hblank_ly_scx grids). Mid-line pushes are never gated (pos_dot is
    /// past 12 from the first shipped pixel on), and a window start
    /// replaces the walk with its own 6-dot restart — its push ships at
    /// trigger+6 even when the trigger sits inside the startup window
    /// (m3_window_timing/m3_window_timing_wx_0: pixel 0 at dot 103).
    fn push_allowed(&self) -> bool {
        self.render.win_mode || self.render.pos_dot >= 12
    }

    fn push_bg_row(&mut self) {
        let r = &mut self.render;
        let (lo, hi) = if r.t_attr & 0x20 != 0 {
            // X flip (CGB BG attribute bit 5).
            (r.t_lo.reverse_bits(), r.t_hi.reverse_bits())
        } else {
            (r.t_lo, r.t_hi)
        };
        r.bg_lo = lo;
        r.bg_hi = hi;
        r.bg_attr = r.t_attr;
        r.bg_count = 8;
        r.fetch_x = r.fetch_x.wrapping_add(1);
        r.phase = FetchPhase::TileNoWait;
    }

    /// Tile-data address for the current fetch's Lo/Hi read. The fine row
    /// is re-derived from SCY (or the window line counter) at *each* data
    /// access rather than latched at the tile-number read: an SCY write
    /// landing between the accesses fetches the new scroll's rows under
    /// the old tile number (mealybug m3_scy_change; gambatte scy/). The
    /// CGB Y-flip applies to whatever row the access samples.
    ///
    /// `lcdc`/`scy` carry the caller's sampling view (see
    /// `fetcher_step`).
    fn bg_tile_addr(&self, lcdc: u8, scy: u8) -> usize {
        let r = &self.render;
        let fine = if r.win_mode {
            self.win_line & 7
        } else {
            self.ly.wrapping_add(scy) & 7
        };
        let fine = if r.t_attr & 0x40 != 0 {
            7 - fine // Y flip (CGB BG attribute bit 6).
        } else {
            fine
        };
        let bank = if self.model.is_cgb() && r.t_attr & 0x08 != 0 {
            0x2000
        } else {
            0
        };
        let base = if lcdc & LCDC_TILE_DATA != 0 {
            usize::from(r.t_no) * 16
        } else {
            (0x1000i32 + i32::from(r.t_no as i8) * 16) as usize
        };
        bank + base + usize::from(fine) * 2
    }
}

/// BG tile-map column.
///
/// SameBoy `display.c` `GB_FETCHER_GET_TILE_T1` forms it as
/// `(SCX + position_in_line + 8 - (is_cgb && !during_object_fetch)) / 8`: SCX
/// summed with the pixel output position and divided **once**, so SCX's low
/// bits carry into the tile index. Dividing the coarse part out first and
/// counting tiles separately cannot express that carry, which is what the
/// gambatte `scx_during_m3/scx_*c0` ladders measure.
fn bg_map_col(
    scx: u8,
    lx: u8,
    fetch_x: u8,
    cgb: bool,
    lead: bool,
    hunted: bool,
    fine_moved: bool,
) -> u8 {
    // The tile counter is exact unless the fine scroll has moved away from the
    // value that fixed this line's discard: `lx == 0` is the pre-output band,
    // `!lead` a running sprite stall (our BG fetcher free-runs there while the
    // output position is frozen, where SameBoy parks its fetcher in `PUSH`).
    if (lx == 0 && !hunted) || !lead || !fine_moved {
        return (scx >> 3).wrapping_add(fetch_x) & 31;
    }
    // `lx` is the output position; the anchor is 6 because our `lx` sits at
    // `8 * fetch_x - 6` at the tile-number read rather than a multiple of 8 —
    // we re-fetch the discarded first tile where SameBoy pushes and pops it.
    // The DMG blob's pipeline runs a dot behind the CGB's (6-dot OBJ fetches
    // against the CGB's 5, mode-0 flip leading by 3 not 2), so its output
    // position anchors one higher.
    let anchor = if cgb { 6 } else { 7 };
    let v = i32::from(scx) + i32::from(lx) + anchor;
    (v.div_euclid(8) & 31) as u8
}

/// SCX as of N fetcher advances before the tile-number read, on DMG (CGB takes
/// it on the step's first dot instead, see `fetcher_step`). `obj_fetch`: the
/// fetcher would fetch objects ([`Ppu::obj_fetch_enabled`]).
fn map_scx_formed(r: &Render, obj_fetch: bool) -> u8 {
    // The BG map address is formed two fetcher steps before the VRAM access,
    // so an SCX write inside that window cannot retarget the fetch already in
    // flight — but not on a line that fetches sprites: an OBJ fetch stalls the
    // BG fetcher and moves the address formation with it (gambatte
    // `scx_during_m3_spx*`). With LCDC.1 clear a DMG selects objects but never
    // fetches them, so the line forms its addresses like a bare one (gambatte
    // `scx_during_m3` [dmg08]: OBJ off, and the reference unit's power-on OAM,
    // `fexx_ffxx_dumper_dmg08.bin`, holds entry 37 at Y=14 on lines 0-5).
    // Before the line's first pixel ships (`lx == 0`)
    // the address forms one step earlier still (gambatte `scx_during_m3`
    // rounds 4/5 of every `scx_03*` directory, whose first full tile must miss
    // a write committing one dot after the CGB's cut-off).
    let d = if r.n_sprites > 0 && obj_fetch {
        0
    } else if r.lx == 0 {
        3
    } else {
        2
    };
    r.scx_ring[(usize::from(r.scx_ring_i) + 8 - d) & 7]
}

/// The SCY a DMG or double-speed BG fetch reads: live at the access, their
/// FF42 commit already landing in the fetch's own frame (`stage_write_dots`).
/// CGB single speed instead takes it on each step's first dot (`fetcher_step`).
///
/// The line's first visible tile takes two steps back: hardware fetches that
/// tile once, where we throw the first fetch away and re-run it six dots later
/// (`first_discard`), so its reads sit that much late on our grid.
/// `fetch_x == 0` with the discard already spent is exactly the re-fetch; a
/// window fetch rows off `win_line` and never reads this value.
///
/// `first_live` leaves the first tile on the live value: double speed on the
/// legacy clock. The derived clock steps back at both speeds — gambatte
/// `scy/scy_during_m3_ds_{2,3}` [cgb04c] put tile 0's cut-off between writes
/// sampled at `p` = 87 and 89, eight dots before tile 1's (`_ds_{6,7}`: 95,
/// 97), as in single speed (`scy_during_m3_{2,3}` and `_{4,5}`).
fn map_scy_formed(r: &Render, first_live: bool) -> u8 {
    let d = if !first_live && r.fetch_x == 0 && !r.first_discard {
        2
    } else {
        0
    };
    r.scy_ring[(usize::from(r.scx_ring_i) + 8 - d) & 7]
}
