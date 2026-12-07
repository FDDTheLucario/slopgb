// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! OBJ pipeline: OAM scan (dot-serial + freeze-glitch), sprite fetch, pixel mix/priority, CGB color lookup. Oracle: gbtr sprites/*, mooneye intr_2_mode0_timing_sprites, mealybug obj photos.

use super::*;

impl Ppu {
    /// Whether the object fetcher may start a fetch on this dot.
    ///
    /// DMG family: LCDC.1 as the fetcher reads it on the trigger dot (SameBoy
    /// display.c:1986, `LCDC & OBJ_EN` at the position match) — the deferred
    /// `render_lcdc` view the mixer also reads. A clear arriving after the
    /// fetch started aborts it instead (`Ppu::dmg_lcdc_write_conflict`). Pinned
    /// by the gambatte `sprite_late_{enable,disable}_spx*` and
    /// `sprite_late_late_disable_spx*` ladders.
    ///
    /// CGB on the legacy clock: LCDC.1 must have been set for the whole window
    /// of [`OBJ_ENABLE_LAG`] dots ending here, on the live `eff` view.
    ///
    /// CGB on the derived clock: always. LCDC.1 hides object pixels at the
    /// mixer (`output_pixel`) and leaves the fetch, and so mode 3's length,
    /// alone. gambatte [cgb04c], all with LCDC.1 clear:
    /// `sprites/late_disable_ds_1` (clear since VBlank, mode 3 still read at
    /// `p = 355` of a ten-object line), `sprites/enable/late_disable_ds_{3,4}`
    /// (cleared a line earlier: mode 3 at 361, mode 0 at 363, the same
    /// bracket `_ds_{1,2}` give with it set), and the `oamdma/late_sp*_ds_*`,
    /// `oamdma/late_sp39x_4` rows, which never set it and read an
    /// object-length mode 3.
    pub(in crate::ppu) fn obj_fetch_enabled(&self) -> bool {
        if !self.model.is_cgb() {
            return self.eff.render_lcdc & LCDC_OBJ_ENABLE != 0;
        }
        if self.derived() {
            return true;
        }
        let window = (1u8 << (OBJ_ENABLE_LAG + 1)) - 1;
        self.obj_en_lag & window == window
    }

    /// Whether this line's selected objects cost mode-3 time: the scan chose
    /// one that can match a pixel (`Render::has_line_objects`) and the
    /// fetcher fetches objects. A DMG with LCDC.1 clear selects objects but
    /// never fetches them, so its line times bare (gambatte `scx_during_m3`
    /// and `window/late_wx_scx{3_2,5_1}` [dmg08]: OBJ off, references
    /// captured over a power-on OAM with objects on the measured lines —
    /// `power_on::dmg_obj_off_frame_ignores_power_on_oam`). CGB fetches
    /// regardless of LCDC.1 on the derived clock, so it keeps the selection.
    /// Both clocks apply it: with power-on OAM in place, a selection-only
    /// count times every DMG OBJ-off line as if its garbage objects were
    /// fetched.
    pub(in crate::ppu) fn line_fetches_objects(&self) -> bool {
        self.render.has_line_objects() && (self.model.is_cgb() || self.obj_fetch_enabled())
    }

    /// One dot of the serial OAM scan: latch + evaluate the entry whose
    /// slot this dot is, if any. Called for every dot below mode-3 start
    /// (84) of a visible non-glitch line.
    pub(in crate::ppu) fn oam_scan_step(&mut self) {
        let off = scan_latch_dot(0);
        if self.dot < off || !(self.dot - off).is_multiple_of(2) {
            return;
        }
        let i = (self.dot - off) / 2;
        if i >= 40 {
            return;
        }
        if i == 0 {
            self.render.n_sprites = 0;
        }
        self.oam_scan_entry(i as u8);
    }

    /// Run a whole line's scan at once: selection equivalent of the serial
    /// grid on an undisturbed line. Test/diagnostic helper only — the dot
    /// path goes through [`Self::oam_scan_step`].
    #[cfg(test)]
    pub(super) fn oam_scan(&mut self) {
        // The per-dot loop keeps `scan_obj_size` one dot behind `eff`; on an
        // undisturbed line the two agree, so seed it here rather than model the
        // race this helper skips.
        self.scan_obj_size = self.eff.lcdc & LCDC_OBJ_SIZE != 0;
        self.render.n_sprites = 0;
        for i in 0..40 {
            self.oam_scan_entry(i);
        }
    }

    /// Latch OAM entry `i` from the PPU's OAM view and select it for this
    /// line if its Y matches, in OAM order, by Y only (X — even 0 or ≥168
    /// — does not affect selection; it only affects fetching: see
    /// `intr_2_mode0_timing_sprites`), capped at 10.
    ///
    /// The view is not always real OAM:
    ///
    /// * While an OAM DMA transfer sits frozen mid-byte on MGB (HALT gates
    ///   the core clock the DMA controller runs on), every entry reads as
    ///   the same glitched sprite — fully characterized by
    ///   madness/mgb_oam_dma_halt_sprites.s, hardware-verified by its
    ///   author (see [`Self::mgb_dma_freeze_glitch_entry`]).
    /// * While the OAM DMA controller owns OAM — running *or* frozen by
    ///   HALT/STOP on the other models ("DMG: A different sprite ... CGB:
    ///   Checkerboard without sprites" — the asm gives no reference data
    ///   for their glitches) — the scan is disconnected and latches $FF, a
    ///   disabled sprite (gambatte memory.cpp startOamDma/endOamDma switch
    ///   the OamReader source to rdisabledRam; the dmg08-verified
    ///   oamdma/late_sp* and oamdma_late_halt_stat families pin the
    ///   selection loss per slot).
    fn oam_scan_entry(&mut self, i: u8) {
        let (y, x, tile, flags) = if self.model == Model::Mgb && self.dma_freeze.is_some() {
            match self.mgb_dma_freeze_glitch_entry() {
                Some(e) => e,
                None => return,
            }
        } else if self.oam_dma_active {
            (0xFF, 0xFF, 0xFF, 0xFF)
        } else {
            let b = usize::from(i) * 4;
            (
                self.oam[b],
                self.oam[b + 1],
                self.oam[b + 2],
                self.oam[b + 3],
            )
        };
        // LCDC.2 reaches the scan's height comparator at a fixed phase after the
        // write, but our FF40 `eff` commit lands two dots earlier on the DMG
        // family than on CGB, so the DMG side reads the one-dot-old snapshot to
        // sit on the same phase (gambatte late_sizechange*, per slot). CGB takes
        // the two views' OR, which only differs from the live bit on the dot the
        // commit lands: a write on an entry's own latch dot then resolves TALL
        // whichever way the bit moved. The four boundary rungs pin that —
        // late_sizechange_{sp01,sp39}_2 shrink and late_sizechange2_{sp01,sp39}_1
        // grow at the same write and latch dots (the ROMs differ only in their
        // two swapped LCDC constants) and all four select the sprite.
        //
        // Derived clock, double speed: the live bit alone. Entry `n` takes a
        // shrink sampled at `p = 3 + 2n` and misses one at `5 + 2n`
        // (late_sizechange{,_sp00,_sp01,_sp39}_ds_{1,2} [cgb04c]) — the
        // single-speed cut-off, `(3, 4] + 2n` — and that write's M-cycle ends
        // on the dot before the latch, a dot nearer it than in single speed.
        // ponytail: a grow's cut-off is a dot later (`(4, 5] + 2n`); the live
        // bit puts it with the shrink's, which only an even-`p` double-speed
        // grid could tell apart and no capture has one. Keep the OR on a
        // half-dot-early commit if such a row appears.
        let live = self.eff.lcdc & LCDC_OBJ_SIZE != 0;
        let tall = if self.model.is_cgb() {
            live || (self.scan_obj_size && !(self.ds && self.derived()))
        } else {
            self.scan_obj_size
        };
        let h = if tall { 16u16 } else { 8 };
        let row = u16::from(self.ly) + 16;
        if self.render.n_sprites < 10 && row >= u16::from(y) && row < u16::from(y) + h {
            let n = usize::from(self.render.n_sprites);
            self.render.sprites[n] = Sprite {
                y,
                x,
                tile,
                flags,
                idx: i,
            };
            self.render.n_sprites += 1;
        }
    }

    /// The glitched entry every OAM slot reads as while an OAM DMA
    /// transfer sits frozen mid-byte on MGB, or `None` when the magic
    /// enable is absent. Everything here implements the hardware behavior
    /// documented in madness/mgb_oam_dma_halt_sprites.s:
    ///
    /// With `new` = the in-flight DMA source byte, `old` = the OAM byte it
    /// was about to replace and `next` = the OAM byte after that one, every
    /// OAM entry is seen as the same glitched sprite
    ///
    /// ```text
    /// Y: (old | new) & $FC      C: (old | new) & $FC
    /// X:  next | new            F:  next | new
    /// ```
    ///
    /// ("Why & $FC? I have no idea, but it seems that the low two bits are
    /// always 0"). Selection then proceeds as normal — Y match, 10-sprite
    /// cap — so a matching line gets its sprite slots filled with identical
    /// copies, which render as a single sprite shape (the asm's expected
    /// image shows exactly one).
    fn mgb_dma_freeze_glitch_entry(&self) -> Option<(u8, u8, u8, u8)> {
        let (index, new) = self.dma_freeze?;
        // "This is the data that somehow enables sprite rendering": without
        // at least one aligned magic entry in OAM, no sprite renders.
        if !oam_glitch_magic_enable(&self.oam) {
            return None;
        }
        // The interconnect caps the in-flight index at 159, but the pub
        // freeze API accepts any u8: out-of-range degrades to the
        // undriven-bus value like `next` below (matching `oam_dma_write`'s
        // bounds check) instead of panicking.
        let old = self.oam.get(usize::from(index)).copied().unwrap_or(0xFF);
        // The byte after the in-flight one. A freeze on the final byte
        // (index 159) has no successor; the asm does not pin that case and
        // $FF is the usual undriven-bus value.
        let next = self
            .oam
            .get(usize::from(index) + 1)
            .copied()
            .unwrap_or(0xFF);
        let y = (old | new) & 0xFC;
        let x = next | new;
        Some((y, x, y, x))
    }

    /// The fetcher-grid position the OBJ alignment penalty is measured from.
    /// The penalty is the fetcher finishing its current tile row, so it runs off
    /// whichever grid the fetcher is on: normally the BG's `x + SCX`, but a
    /// WX 0-7 window owns the fetcher from before the first pixel pops, so its
    /// own column (origin `WX - 7`) sets the tile phase for the whole line. The
    /// `+255` keeps that form non-negative without disturbing the low three bits
    /// or the tile key.
    ///
    /// Legacy clock: a window starting mid-line keeps the BG phase. Derived
    /// clock: a window start restarts the fetcher, so from there the phase is
    /// the window's ([`WINDOW_GRID`]) and an object on the window's first
    /// pixel waits out a whole tile fetch. `sprites/space/1pos8_8pos9_wx08_
    /// m3stat_ds_{1,2}` [cgb04c] (one object on pixel 0, eight on pixel 1 where
    /// a WX 8 window starts) read mode 3 at `p = 323` and mode 0 at 325,
    /// against 319 / 321 for `9pos8_wx08_m3stat_ds_{1,2}` (all nine on
    /// pixel 0): the line is 3 to 5 dots longer, the 5 of a phase-0 fetch.
    /// `window/m2int_wxA6_spxA7_m3stat_{4,5}` [cgb04c] (a WX 166 window and
    /// an object both on pixel 159) read mode 3 at `p = 270` and mode 0 at
    /// 274: 16 to 19 dots over the bare line, 6 for the window, 6 for the
    /// object and 5 for its alignment. A DMG WX 166 window never starts in
    /// its own line, and `m2int_wxA6_spxA7_m3stat_{1,2}` [dmg08] (mode 3 at
    /// 258, mode 0 at 262) leave room for the object's 6 dots only.
    ///
    /// Derived clock: the BG phase is the fine scroll the line's start
    /// latched, not the live SCX. `sprites/space/10spritesPrLine_late_scx4_
    /// ds_{1,2}` [cgb04c] write SCX 4 at `p` = 87 / 89 on a line of ten
    /// objects eight pixels apart: the first shortens the line to the SCX 4
    /// length (alignment 1 per object, as `10spritesPrLine_scx4_m3stat_ds`),
    /// the second, past the latch, leaves the SCX 0 length (alignment 5).
    ///
    /// An OAM X 0 object is matched before the fine-scroll discard (SameBoy's
    /// `x_for_object_match` reads 0 across the discard positions), with the
    /// fetcher at the start of its tile, so SCX&7 does not enter its phase.
    pub(super) fn penalty_pos(&self, x: u8) -> u16 {
        if self.render.win_mode
            && (self.eff.wx <= 7 || self.render.penalty_tiles & WINDOW_GRID != 0)
        {
            u16::from(x) + 255 - u16::from(self.eff.wx)
        } else if x == 0 {
            u16::from(self.eff.scx & !7)
        } else if self.derived() && self.render.hunt_done {
            u16::from(x) + u16::from(self.eff.scx & !7) + u16::from(self.render.hunt_fine & 7)
        } else {
            u16::from(x) + u16::from(self.eff.scx)
        }
    }

    /// First-per-tile sprite alignment penalty (Pan Docs OBJ penalty
    /// algorithm; verified against intr_2_mode0_timing_sprites).
    pub(super) fn sprite_penalty(&mut self, x: u8) -> u16 {
        let v = self.penalty_pos(x);
        let key = v >> 3;
        if self.render.penalty_tiles & (1u64 << key) != 0 {
            0
        } else {
            self.render.penalty_tiles |= 1u64 << key;
            5u16.saturating_sub(v & 7)
        }
    }

    /// Run the object-fetch VRAM reads due on this mode-3 dot: each plane of a
    /// sprite's row is read on its own dot near the end of its fetch, the low
    /// plane 3 dots and the high plane 1 dot before the pipeline resumes, and
    /// the row joins the sprite FIFO with the high read (SameBoy display.c:
    /// 2019-2047 — the address, object size included, is formed afresh for
    /// each plane). Derived clock, CGB: a dot earlier each, where the address
    /// forms (`Ppu::fetch_picked_sprite`).
    ///
    /// LCDC.2 against those dots, with `e` the dot the pipeline resumes on
    /// and `p` the write's sample: a CGB low plane takes a write sampled by
    /// `p = e - 6` and the high plane one by `e - 4`; the DMG planes by
    /// `e - 3` and `e - 1` (mealybug `m3_lcdc_obj_size_change{,_scx}`
    /// photos; unit tests `cgb_object_plane_addresses_form_a_dot_before_the_
    /// reads`, `dmg_object_planes_see_lcdc2_a_dot_before_the_mixer_does`).
    pub(super) fn sprite_plane_reads(&mut self) {
        let now = self.render.mode3_dot;
        for i in 0..usize::from(self.render.n_sprites).min(10) {
            if self.render.obj_lo_at[i] == now {
                self.render.obj_lo_at[i] = 0;
                self.render.obj_lo[i] = self.vram[self.sprite_row_addr(i)];
                if self.derived() {
                    self.render.sel_glitch_data = self.render.obj_lo[i];
                }
            }
            if self.render.obj_hi_at[i] == now {
                self.render.obj_hi_at[i] = 0;
                let hi = self.vram[self.sprite_row_addr(i) + 1];
                self.render.sel_glitch_data = hi;
                self.merge_sprite_row(i, self.render.obj_lo[i], hi);
            }
        }
    }

    /// Sprite `i`'s row address on this line at the object size LCDC.2 shows
    /// the fetcher now (`render_lcdc`).
    fn sprite_row_addr(&self, i: usize) -> usize {
        let s = self.render.sprites[i];
        let tall = self.eff.render_lcdc & LCDC_OBJ_SIZE != 0;
        let h: u8 = if tall { 16 } else { 8 };
        // Selection bounded the row by the height LCDC.2 held at OAM-scan
        // time (dot 80), but LCDC.2 is re-read here at fetch time: a game
        // clearing it (16 -> 8) mid-mode-3 can leave row >= h. Mask into the
        // current height (h is a power of two) — the hardware row counter
        // feeds the tile-data address through these low bits either way —
        // so the Y flip below cannot underflow.
        let mut row = self.ly.wrapping_add(16).wrapping_sub(s.y) & (h - 1);
        if s.flags & 0x40 != 0 {
            row = h - 1 - row; // Y flip.
        }
        let tile = if tall {
            // 8x16: bit 0 of the tile index is ignored (Pan Docs).
            (s.tile & 0xFE) + (row >> 3)
        } else {
            s.tile
        };
        let bank = if self.model.is_cgb() && s.flags & 0x08 != 0 {
            0x2000
        } else {
            0
        };
        bank + usize::from(tile) * 16 + usize::from(row & 7) * 2
    }

    /// Merge sprite `i`'s row (`lo`/`hi` planes) into the sprite FIFO.
    fn merge_sprite_row(&mut self, i: usize, mut lo: u8, mut hi: u8) {
        let s = self.render.sprites[i];
        if s.flags & 0x20 != 0 {
            lo = lo.reverse_bits();
            hi = hi.reverse_bits();
        }
        let cgb = self.model.is_cgb();
        // CGB with OPRI bit 0 clear: lower OAM index wins regardless of X;
        // otherwise (DMG, or OPRI=1) earlier-fetched (= leftmost, then
        // lowest OAM index) sprites keep their pixels.
        let index_priority = cgb && self.opri & 1 == 0;
        for px in 0..8u8 {
            let screen = i16::from(s.x) - 8 + i16::from(px);
            let slot = screen - i16::from(self.render.lx);
            if !(0..8).contains(&slot) {
                continue;
            }
            let bit = 7 - px;
            let c = (((hi >> bit) & 1) << 1) | ((lo >> bit) & 1);
            let entry = &mut self.render.sp_fifo[slot as usize];
            let replace = if entry.color == 0 {
                true
            } else {
                index_priority && c != 0 && s.idx < entry.oam_idx
            };
            if replace {
                *entry = SpritePixel {
                    // Integration addition: in DMG compatibility mode the
                    // CGB PPU uses the DMG palette bit (OAM flag bit 4,
                    // selecting OBP0/OBP1 -> obj palette 0/1), not the CGB
                    // palette bits (Pan Docs "DMG compatibility mode").
                    palette: if cgb && !self.dmg_compat {
                        s.flags & 0x07
                    } else {
                        (s.flags >> 4) & 1
                    },
                    color: c,
                    bg_priority: s.flags & 0x80 != 0,
                    oam_idx: s.idx,
                };
            }
        }
    }

    /// Derived clock, DMG family: the pixel popping now is the line's
    /// first, which is latched after the write of its own dot has gone
    /// through. The mixer reads LCDC.0 and the palettes for it as that
    /// write leaves them (docs/hardware-state/line-start-timeline.md, "The
    /// first pixel is latched past the write").
    fn first_pixel_latch(&self) -> bool {
        self.render.lx == 0 && self.derived() && !self.model.is_cgb()
    }

    /// LCDC as the mixer sees it for the pixel popping now: the pipeline
    /// view, and for the first pixel LCDC.0 as the write landing on the
    /// next dot sets it ([`Self::first_pixel_latch`]). Mealybug
    /// `m3_lcdc_bg_en_change`, the DMG-blob photograph and
    /// `_dmg_blob.png`, BG off sampled at `p` = 106: with an X 2 object
    /// (lines 16-23) pixel 0 pops on dot 106, the dot before the write
    /// lands, and is blank; with an X 3 object (lines 24-31) pixel 1 pops
    /// there and shows the tile.
    fn mixer_lcdc(&self) -> u8 {
        match self.render_lcdc_pending {
            Some((value, 1)) if self.first_pixel_latch() => {
                let mix = LCDC_BG_ENABLE;
                (self.eff.render_lcdc & !mix) | (value & mix)
            }
            _ => self.eff.render_lcdc,
        }
    }

    /// A DMG palette register (`addr` FF47-FF49) as the mixer reads it for
    /// the pixel popping now: the pipeline view, `old | new` on a write's
    /// blend dot (`strobe_tick`), and for the first pixel the written value
    /// there ([`Self::first_pixel_latch`]).
    ///
    /// Age `m3-bg-bgp-dmgC.png`: lines 9 and 21 are white at x = 0, where
    /// the `$FF` pulse's closing blend pixel falls (it is black at x = 1 on
    /// lines 8 and 20, one SCX step back); gambatte
    /// `dmgpalette_during_m3_scx1_4` [dmg08] is white at x = 0 on lines
    /// 1..143 likewise. BGP only: no capture has an object-palette bit
    /// falling on pixel 0, so OBP0/OBP1 keep the blend there.
    fn mixer_palette(&self, addr: u16) -> u8 {
        match &self.staged {
            Some(s)
                if addr == 0xFF47
                    && s.addr == addr
                    && s.dots_left == 0
                    && self.first_pixel_latch() =>
            {
                s.value
            }
            _ => match addr {
                0xFF47 => self.eff.bgp,
                0xFF48 => self.eff.obp0,
                _ => self.eff.obp1,
            },
        }
    }

    pub(super) fn output_pixel(&mut self, bg_c: u8, bg_attr: u8) {
        // Shift the sprite FIFO in step with shipped pixels.
        let mut sp = self.render.sp_fifo[0];
        self.render.sp_fifo.copy_within(1.., 0);
        self.render.sp_fifo[7] = EMPTY_SPRITE_PIXEL;
        // LCDC.1 also gates sprite pixels at the mix: pixels already in
        // the FIFO stop showing on dots where the OBJ enable reads low
        // (mealybug m3_lcdc_obj_en_change: sprites fetched during the
        // prefill turn into background mid-glyph at the disable commit).
        let cgb = self.model.is_cgb();
        // The mixer's LCDC bits sample the DEFERRED view (`render_lcdc`), like
        // the BG fetch's map/data bits: a mid-mode-3 toggle lands its column
        // at the SameBoy render dot, not the earlier flip dot. LCDC.1 is read
        // as the pixel pops (SameBoy `render_pixel_if_possible`,
        // display.c:706); on DMG this view also carries the early bits of
        // `Ppu::dmg_lcdc_write_conflict`.
        let render_lcdc = self.mixer_lcdc();
        if render_lcdc & LCDC_OBJ_ENABLE == 0 {
            sp = EMPTY_SPRITE_PIXEL;
        }

        // DMG LCDC bit 0: BG and window disabled — they show as white
        // (color 0 for sprite priority purposes). DMG compatibility mode on
        // CGB behaves the same way (integration addition). The BG-priority
        // bit (LCDC bit0) rides `render_lcdc` (no length coupling).
        let bg_off = (!cgb || self.dmg_compat) && render_lcdc & LCDC_BG_ENABLE == 0;
        let bg_c = if bg_off { 0 } else { bg_c };

        let sprite_wins = sp.color != 0
            && if cgb {
                // CGB: BG color 0 always loses; LCDC bit 0 clear strips all
                // BG priority; else BG attribute bit 7 or OAM bit 7 wins.
                bg_c == 0
                    || render_lcdc & LCDC_BG_ENABLE == 0
                    || !(bg_attr & 0x80 != 0 || sp.bg_priority)
            } else {
                !(sp.bg_priority && bg_c != 0)
            };

        // On SGB the DMG output's 2-bit shade is captured (into the shade
        // buffer) alongside the color, for the `*_TRN` screen-read transfers.
        // `None` on the CGB paths (SGB is never CGB) and on non-SGB DMG (where
        // `record_sgb_shade` is a no-op) — inert off SGB.
        let mut sgb_shade: Option<u8> = None;
        let color = if sprite_wins {
            if cgb {
                // Integration addition: DMG compatibility mode remaps the
                // pixel through OBP0/OBP1 before the (boot-installed)
                // compat palette (Pan Docs "DMG compatibility mode").
                let c = if self.dmg_compat {
                    let obp = if sp.palette == 1 {
                        self.eff.obp1
                    } else {
                        self.eff.obp0
                    };
                    (obp >> (sp.color * 2)) & 3
                } else {
                    sp.color
                };
                self.cgb_color(&self.obj_pal_ram, sp.palette, c)
            } else {
                let obp = self.mixer_palette(if sp.palette == 1 { 0xFF49 } else { 0xFF48 });
                // SGB colorizes DMG output: the 2-bit shade selects a color in
                // the per-cell SGB palette (else straight through dmg_palette).
                let shade = usize::from((obp >> (sp.color * 2)) & 3);
                sgb_shade = Some(shade as u8);
                self.dmg_shade(self.render.lx, shade)
            }
        } else if cgb {
            // Integration addition: compat mode remaps BG pixels through
            // BGP; BG attributes are all zero (VRAM bank 1 is locked), so
            // palette 0 is used either way.
            let c = if self.dmg_compat && !bg_off {
                (self.eff.bgp >> (bg_c * 2)) & 3
            } else {
                bg_c
            };
            self.cgb_color(&self.bg_pal_ram, bg_attr & 0x07, c)
        } else if bg_off {
            sgb_shade = Some(0);
            self.dmg_shade(self.render.lx, 0)
        } else {
            let shade = usize::from((self.mixer_palette(0xFF47) >> (bg_c * 2)) & 3);
            sgb_shade = Some(shade as u8);
            self.dmg_shade(self.render.lx, shade)
        };

        // `get_mut` rather than `[idx]`: during normal rendering ly<144 and
        // lx<160 so this is always in bounds, but a crafted save-state can put
        // the machine mid-render at an impossible ly/lx — bound the sole
        // framebuffer write so a hostile state is a dropped pixel, not a panic.
        let idx = usize::from(self.ly) * SCREEN_W + usize::from(self.render.lx);
        if let Some(slot) = self.back.get_mut(idx) {
            *slot = color;
        }
        if let Some(sh) = sgb_shade {
            self.record_sgb_shade(idx, sh);
        }
    }

    /// RGB555 palette RAM entry to XRGB8888: straight 5→8 bit expansion
    /// ((c << 3) | (c >> 2)), no color correction in the core.
    pub(super) fn cgb_color(&self, ram: &[u8; 64], palette: u8, color: u8) -> u32 {
        let i = usize::from(palette) * 8 + usize::from(color) * 2;
        let raw = u16::from(ram[i]) | (u16::from(ram[i + 1]) << 8);
        let expand = |c: u16| -> u32 { u32::from(((c << 3) | (c >> 2)) & 0xFF) };
        let r = expand(raw & 0x1F);
        let g = expand((raw >> 5) & 0x1F);
        let b = expand((raw >> 10) & 0x1F);
        (r << 16) | (g << 8) | b
    }
}
