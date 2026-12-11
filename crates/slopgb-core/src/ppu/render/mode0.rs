// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! BG fetcher + FIFO + the mode-0/IRQ-flip end-of-line grid (pipe-end projection, flip/IRQ dot leads). Oracle: gbtr bgtile*/m0enable, gbmicrotest hblank_int/int_hblank, mooneye intr_2_mode0_timing.

use super::*;

impl Ppu {
    /// Consume one stall dot. While a sprite fetch holds the pipeline
    /// (at the line start or mid-line), the BG fetcher keeps stepping in real time
    /// (`fetch_run`) until it parks with a completed row — see the field
    /// docs.
    pub(super) fn stall_tick(&mut self) {
        self.object_fetch_dot();
        self.render.stall -= 1;
        if self.render.fetch_run > 0 {
            self.render.fetch_run -= 1;
            self.fetcher_step();
        }
    }

    /// The mode-0 STAT IRQ rise and the externally visible mode-0 flip
    /// (STAT mode bits read 0, OAM/VRAM unblock), evaluated once per
    /// mode-3 dot (after the dot's render step). The flip leads the pipe
    /// end *including every late stall* by 2 dots (254 + SCX%8 + penalties
    /// on a bare line), 1 dot in double speed, on every line class (the
    /// `lead` computation below). The rise keeps the 2 dots at both speeds
    /// ([`Self::rise_projection`]), so on a single-speed line with nothing
    /// on X 167 the rise and the flip fall on the same dot.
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
    /// no sprite fetch or window start can intervene.
    ///
    /// `m0_src` also takes over the OAM blocking level gaplessly so an
    /// enabled mode-2 source still blocks the edge (gambatte
    /// m2int_m0irq).
    pub(in crate::ppu) fn m0_flip_events(&mut self) {
        if self.m0_src || !self.render.active {
            return;
        }
        let (proj, lead) = self.flip_projection();
        // Double speed: the mode-0 interrupt rises at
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
        if !self.irq_done && self.rise_projection() == 0 {
            self.irq_done = true;
        }
        if proj <= lead {
            self.m0_src = true;
            self.line_render_done = true;
            self.irq_done = true;
            self.flip_dot = self.dot;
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
    /// FF41 mode bits and the locks (`Ppu::m3_over`) can see the render's own
    /// flip BEFORE it fires — which tracks mid-line SCX writes while the discard is open
    /// (late_scx4 / scx_m3_extend) where a live-`scx` closed form cannot.
    /// Pure (`&self`).
    pub(in crate::ppu) fn flip_projection(&self) -> (u16, u16) {
        self.projection(false)
    }

    /// The mode-0 interrupt's projection `(proj, lead)`: it rises on the
    /// dot where `proj <= lead` plus one in double speed
    /// ([`Self::m0_flip_events`]).
    pub(in crate::ppu) fn irq_projection(&self) -> (u16, u16) {
        self.projection(true)
    }

    /// Dots from now to the mode-0 interrupt's rise (0: this dot or
    /// earlier), as [`Self::m0_flip_events`] evaluates it each mode-3 dot:
    /// the flip projection without the fetches of objects still ahead on
    /// the last pixel position (X 167), which the interrupt does not wait
    /// for.
    ///
    /// The rise is the pixel counter reaching its end value, and the FF41
    /// mode flip follows it by one dot (`docs/rederivation/stat-irq.md`,
    /// Analysis of task 3, the die's item 3), so the rise keeps FF41's
    /// relation to the pipe end, and FF41's mode-0 read (`Ppu::m3_over`)
    /// has no window term. A window's first tile fetch stalls the counter
    /// itself: the rise moves with the pipe end, to `260 + SCX mod 8` where
    /// a bare line has `254 + SCX mod 8`. FF0F reads bracket it on both
    /// captures: clear on dot 256 (`window/m2int_wxA5_m0irq_1` [dmg08,
    /// cgb04c], `out0`), set on dot 260 (`m2int_wxA5_m0irq_2`, `out2`). No
    /// row reads the flag on a line where an LCDC.5 clear ended the window
    /// after its first tile loaded; the rise there takes the same relation.
    /// Pure (`&self`).
    pub(in crate::ppu) fn rise_projection(&self) -> u16 {
        let (proj, lead) = self.irq_projection();
        proj.saturating_sub(lead + u16::from(self.ds))
    }

    /// [`Self::flip_projection`], or with `irq` the interrupt's view
    /// [`Self::irq_projection`].
    fn projection(&self, irq: bool) -> (u16, u16) {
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
                if x == 167 && irq {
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
        // A window start still ahead. The interrupt does not wait for one on
        // the last pixel position (CGB WX 166): its stall starts on the edge
        // after the WX match, the one that took the counter to its end
        // (`window/m2int_wxA6_m0irq_{1,2}` [cgb04c]: FF0F clear at `p = 254`,
        // set at 258, while FF41 leaves mode 3 six dots late,
        // `m2int_wxA6_m3stat_{2,3}`).
        if !(irq && self.window_draws_nothing()) {
            proj += self.window_flip_projection_dots();
        }
        // The flip and the interrupt lead the pipe end by 2 dots (1 in
        // double speed): at 1, 135 rows fail (age `halt-m0-interrupt` and
        // `stat-int`, gambatte `halt`, `enable_display`); at 3, 288 (those,
        // age `stat-mode-sprites`, mooneye and wilbertpol
        // `intr_2_mode0_timing*`, gbmicrotest); without the double-speed
        // term, 123 (`m0enable/*_ds_*`, `sprites/*_ds_*` [cgb04c]).
        //
        // One more once an object has been fetched on the line. Oracle only,
        // and against the die: `WODU` has no input that remembers a fetch,
        // and the interrupt and FF41's mode both follow it (sheet 21). Two
        // more fails 164 rows; none fails no gbtr row and moves no golden
        // line, the rise then coming a dot later on object lines. It stays
        // because 64 `oracle_stat_fuzz` cases and `oracle_fuzz` `io_seed1`
        // [dmg, mgb] differ without it and have no exemption yet
        // (docs/rederivation/final-debias.md, PIPE-10). FF0F read on each
        // dot around the rise on a line with one object at X 8-159 and
        // STAT = `08`, on a DMG, would settle it.
        // No window term: a window start moves the pipe end itself (its
        // restart, in `proj`). DMG-CPU B sheet 21: INT_HBL (`TARU`) and
        // FF41's mode (`XYMU`, reset through `VOGA`) both come from `WODU`,
        // which has no window input (`docs/rederivation/ppu-window.md`,
        // de-bias D2).
        let lead = 2 + u16::from(r.fetched != 0) - u16::from(self.ds);
        (proj, lead)
    }

    /// A stall source engaged after the mode-0 flip already fired (a
    /// late write armed a window start or sprite fetch inside the final
    /// tile): the flip is a combinational level on hardware — the fetcher
    /// waking back up drops STAT back to mode 3, re-blocks OAM/VRAM and
    /// lowers the IRQ source until the projection re-fires (an IF bit
    /// already latched stays latched). DMG-CPU B sheet 21: the source,
    /// `WODU`, is the pixel counter at 167 without an object match, a level.
    /// Oracle only beyond that: without this function no gbtr row and no
    /// golden line moves; an LCDC.1 set or WX write on the last pixels of a
    /// line with STAT = `08`, FF0F cleared after the first rise and read
    /// again, would settle it.
    pub(super) fn m0_unflip(&mut self) {
        if self.m0_src && self.render.active {
            self.m0_src = false;
            self.line_render_done = false;
            self.irq_done = false;
            self.flip_dot = 0;
        }
    }

    pub(super) fn fetcher_step(&mut self) {
        self.window_fetch_begin();
        let FetchSamples {
            map_lcdc,
            data_lcdc,
            scy,
            map_col,
        } = self.fetch_samples();
        match self.render.phase {
            FetchPhase::TileNoWait => self.render.phase = FetchPhase::TileNo,
            FetchPhase::TileNo => {
                // Tile number (+ attributes on CGB) from the tile map. The
                // row is sampled from SCY here for the *map* address only;
                // the data reads re-sample it (see `bg_tile_addr`).
                let (map_bit, row, col) = if self.window_fetch_active() {
                    (
                        LCDC_WIN_MAP,
                        self.window_row() >> 3,
                        self.render.fetch_x & 31,
                    )
                } else {
                    (LCDC_BG_MAP, self.ly.wrapping_add(scy) >> 3, map_col)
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
                self.render.t_lo = self.tile_data_step(addr, data_lcdc);
                self.render.phase = FetchPhase::HiWait;
            }
            FetchPhase::HiWait => self.render.phase = FetchPhase::Hi,
            FetchPhase::Hi => {
                let addr = self.bg_tile_addr(data_lcdc, scy) + 1;
                self.render.t_hi = self.tile_data_step(addr, data_lcdc);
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

    /// A BG/window tile-data read at `addr`, the byte the fetcher's low or
    /// high step keeps. `data_lcdc`: LCDC as the step formed its address
    /// (`FetchSamples`). Off the dot the pipeline takes a CGB LCDC.4 change
    /// (`tile_sel_glitch`) it is the byte at `addr`. On that dot (Matt
    /// Currie, "The Comprehensive Game Boy PPU Documentation", TILE_SEL;
    /// docs/rederivation/carryover.md, S3) the step's area decides:
    ///
    /// - formed in the $8800 mode, the change is a set: the fetcher keeps
    ///   the last byte read in the $8000 mode (`sel_glitch_data`), not the
    ///   VRAM read. Age `m3-bg-lcdc` [Cgb] line 64, x 56-63 white where
    ///   the $9000-area tile is black; mealybug
    ///   `m3_lcdc_tile_sel_change2_cgb_c.png` lines 24-31 (C's low plane is
    ///   the object's high plane, F's is D's low plane) against lines 16-23
    ///   and 32-39 (a dot either side: VRAM).
    /// - formed in the $8000 mode, the change is a clear: the fetcher keeps
    ///   the tile number (age `m3-bg-lcdc` line 64, x 40-47: tile `$55` as
    ///   the low plane over the black $9000-area high plane; the same
    ///   mealybug image, D's low plane). VRAM is still read at `addr`
    ///   ([`Self::tile_data_step`]).
    ///
    /// The mealybug, age and gambatte `bgtiledata` rows draw tiles
    /// `$00`-`$58` only. Oracle only, from probe programs: a set keeps
    /// `sel_glitch_data` whatever the tile number, and a clear keeps the
    /// tile number only below $80.
    pub(in crate::ppu) fn tile_data_read(&self, addr: usize, data_lcdc: u8) -> u8 {
        let byte = self.vram[addr];
        if self.tile_sel_glitch != 1 {
            return byte;
        }
        if data_lcdc & LCDC_TILE_DATA == 0 {
            return self.render.sel_glitch_data;
        }
        // Oracle only: a tile numbered $80 or above keeps the VRAM byte.
        // Currie gives "the tile index" with no condition; an LCDC.4 clear
        // landing on a read of such a tile on a CGB would settle it
        // (carryover.md, S3).
        if self.render.t_no < 0x80 {
            self.render.t_no
        } else {
            byte
        }
    }

    /// The fetcher's low or high read: the byte the step keeps
    /// ([`Self::tile_data_read`]), and a read in the $8000 mode leaves its
    /// VRAM byte in `sel_glitch_data`, as the object fetch does, even when a
    /// clear lands on it (mealybug `m3_lcdc_tile_sel_change2_cgb_c.png`
    /// lines 24-31: F's set returns D's $8000-area low plane, read under
    /// the clear that gave D its tile number, with two $8800-mode tiles
    /// read in between, which leave it alone). The step's mode decides, not
    /// the address: an $8800-mode read of a tile numbered $80 or above
    /// reads the same $8800-$8FFF bytes and still leaves it alone (oracle
    /// only, from probe programs; no row reads such a tile).
    fn tile_data_step(&mut self, addr: usize, data_lcdc: u8) -> u8 {
        let kept = self.tile_data_read(addr, data_lcdc);
        if data_lcdc & LCDC_TILE_DATA != 0 {
            self.render.sel_glitch_data = self.vram[addr];
        }
        kept
    }

    /// The first push of a line waits for the pause-aware startup walk:
    /// the FIFO ships nothing before pause-aware dot 13 (pos_dot 12 is
    /// the push dot of the bare 12-dot startup), so an X<8 sprite
    /// stall whose free-running fetch completes early still pops pixel 0
    /// exactly `stall` dots late (the mooneye X=0 cost-10 anchor and the
    /// hblank_ly_scx grids). Mid-line pushes are never gated (pos_dot is
    /// past 12 from the first shipped pixel on), and a window fetch
    /// replaces the walk with its own restart.
    fn push_allowed(&self) -> bool {
        self.window_fetch_active() || self.render.pos_dot >= 12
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
        let fine = if self.window_fetch_active() {
            self.window_row() & 7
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
