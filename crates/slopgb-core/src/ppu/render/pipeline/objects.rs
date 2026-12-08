// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The object store's side of the pipeline: which position an object
//! matches, its fetch's stall and plane reads, and the DMG family's LCDC write
//! as the object fetcher sees it.

use super::*;

impl Ppu {
    /// Whether an object at OAM X `x` matches the pixel position about to
    /// ship (`render.lx`) for the mid-line fetch trigger. Called by
    /// `render_step` for each unfetched object when the FIFO holds pixels,
    /// no discard is left and the fine scroll has locked. `H = lx + 8`; the
    /// objects at X 0-7 are matched before the first pixel
    /// (`fine_scroll_prefill_step`) and those at X ≥ 168 never.
    pub(in crate::ppu::render) fn object_at_position(&self, x: u8) -> bool {
        (8..168).contains(&x) && self.render.lx == x - 8
    }

    /// Start the fetch of the object in slot `i`, picked by `render_step`
    /// at the current position: marks it fetched, charges the object-fetch
    /// stall (`OBJ_FETCH_DOTS` plus `sprite_penalty`) onto
    /// `render.stall`, and arms the object plane reads and the abort
    /// window. Called for each picked object, in pick order.
    pub(in crate::ppu::render) fn fetch_picked_sprite(&mut self, i: usize) {
        if self.render.stall == 0 {
            self.render.objects.elapsed = 0;
            self.render.objects.len = 0;
        }
        self.render.fetched |= 1 << i;
        let cost = OBJ_FETCH_DOTS + self.sprite_penalty(self.render.sprites[i].x);
        self.render.stall += cost;
        let o = &mut self.render.objects;
        let n = usize::from(o.len);
        if n < o.slots.len() {
            let start = if n == 0 { 0 } else { o.ends[n - 1] };
            o.slots[n] = i as u8;
            o.ends[n] = start + cost;
            o.len += 1;
        }
    }

    /// One stalled dot, before the stall counter drops (`stall_tick`):
    /// runs the object row reads due on this dot (merging via
    /// `merge_sprite_row`) and advances the abort window.
    ///
    /// Each object's planes are read at the end of its six dots: the DMG
    /// forms each address on its read, the low plane three dots and the high
    /// plane one dot before the fetch ends; a CGB a dot earlier, four and two
    /// (mealybug `m3_lcdc_obj_size_change{,_scx}` photos, `_dmg_blob` and
    /// `_cgb_c`; docs/hardware-state/line-start-timeline.md).
    pub(in crate::ppu::render) fn object_fetch_dot(&mut self) {
        let lead = u16::from(self.model.is_cgb());
        let e = self.render.objects.elapsed;
        self.render.objects.elapsed = e + 1;
        for k in 0..usize::from(self.render.objects.len) {
            let end = self.render.objects.ends[k];
            let slot = usize::from(self.render.objects.slots[k]);
            if e + 3 + lead == end {
                let addr = self.object_row_addr(slot);
                let lo = self.vram[addr];
                self.render.sel_glitch_data = lo;
                self.render.objects.lo = lo;
            } else if e + 1 + lead == end {
                let addr = self.object_row_addr(slot) + 1;
                let hi = self.vram[addr];
                self.render.sel_glitch_data = hi;
                let lo = self.render.objects.lo;
                self.merge_sprite_row(slot, lo, hi);
            }
        }
    }

    /// The VRAM index of the low plane of store slot `slot`'s row on this
    /// line, at the object size the pipeline view shows now. A row selected
    /// tall and fetched short wraps into the 8-pixel object.
    fn object_row_addr(&self, slot: usize) -> usize {
        let s = self.render.sprites[slot];
        let tall = self.eff.render_lcdc & LCDC_OBJ_SIZE != 0;
        let h: u16 = if tall { 16 } else { 8 };
        let mut row = (u16::from(self.ly) + 16).wrapping_sub(u16::from(s.y)) & (h - 1);
        if s.flags & 0x40 != 0 {
            row = h - 1 - row;
        }
        let tile = if tall { s.tile & 0xFE } else { s.tile };
        let bank = if self.model.is_cgb() && !self.dmg_compat && s.flags & 0x08 != 0 {
            0x2000
        } else {
            0
        };
        bank + usize::from(tile) * 16 + usize::from(row) * 2
    }

    /// A DMG-family LCDC write as the pixel pipeline sees it, from
    /// `Ppu::tick` on the pipeline view's two landing dots: `last` false
    /// one dot before `eff.render_lcdc` takes `value`, true on the dot it
    /// takes it (the implementation sets `eff.render_lcdc`). Not called on
    /// a CGB. May cancel a running object fetch.
    ///
    /// The object side takes the write on the first of the two dots: the
    /// plane addresses see LCDC.2 there (`dmg_object_planes_see_lcdc2_a_dot_
    /// before_the_mixer_does`), an LCDC.1 clear stops the comparators and
    /// so the object being fetched (gambatte `sprite_late_disable_spx*`,
    /// `sprite_late_late_disable_spx*` [dmg08]: the line is as many dots
    /// longer as the fetch ran), and on `Model::Dmg` it reaches the mixer
    /// for the line's first pixel (mealybug `m3_lcdc_obj_en_change`,
    /// DMG-blob photograph). A clear whose first dot came before the fetch
    /// started stops it on the second (`sprite_late_disable_spx19_1`, `out0`
    /// against `_2`'s `out3`). An LCDC.1 set reaches the comparators with the
    /// rest of the write (`sprite_late_enable_spx*`).
    ///
    /// Oracle only: the SGB's object planes take LCDC.2 with the rest of the
    /// write (mealybug `m3_lcdc_obj_size_change{,_scx}` run on an SGB; the
    /// photos are DMG and CGB ones). What would settle it: those ROMs
    /// photographed on an SGB.
    pub(in crate::ppu) fn dmg_lcdc_write_conflict(&mut self, value: u8, last: bool) {
        if last {
            if value & LCDC_OBJ_ENABLE == 0 {
                self.abort_object_fetch();
            }
            self.eff.render_lcdc = value;
            return;
        }
        if !matches!(self.model, Model::Sgb | Model::Sgb2) {
            let rl = &mut self.eff.render_lcdc;
            *rl = (*rl & !LCDC_OBJ_SIZE) | (value & LCDC_OBJ_SIZE);
        }
        if value & LCDC_OBJ_ENABLE == 0 {
            self.abort_object_fetch();
            if matches!(self.model, Model::Dmg | Model::Dmg0) && self.render.lx == 0 {
                self.eff.render_lcdc &= !LCDC_OBJ_ENABLE;
            }
        }
    }

    /// LCDC.1 cleared while the first object matched at a position is being
    /// fetched: the comparators no longer hold the shifter, so the pipeline
    /// resumes on this dot. The object stays fetched.
    ///
    /// Oracle only: on the DMG, the MGB and the DMG0 a clear landing on the
    /// third dot of the fetch proper (past the alignment wait) lets that dot
    /// run first; the SGB resumes at once. No row lands a clear there with a
    /// capture behind it: gambatte `sprites/late_disable_group_image_{8,9}`
    /// (`dmg08` pictures, emulator-drawn) are where the two differ. What
    /// would settle it: a DMG ROM landing the clear on each of the six fetch
    /// dots, read back by line length, and the same on an SGB.
    fn abort_object_fetch(&mut self) {
        let o = &self.render.objects;
        if self.render.stall == 0 || o.len == 0 || o.elapsed >= o.ends[0] {
            return;
        }
        let into_fetch = (o.elapsed + OBJ_FETCH_DOTS).checked_sub(o.ends[0]);
        let sgb = matches!(self.model, Model::Sgb | Model::Sgb2);
        // Oracle only, and a predicate rather than a mechanism: the DMG family
        // lets an LCDC.1 clear landing on the third fetch dot run that dot.
        // Chosen against the oracle on `late_disable_group_image_{8,9}`
        // (emulator-drawn dmg08 pictures); a hardware capture should replace it.
        let finish = !sgb && into_fetch == Some(2);
        self.render.stall = u16::from(finish);
        self.render.fetch_run = self.render.fetch_run.min(self.render.stall);
        if !finish {
            self.render.objects.len = 0;
        }
    }
}
