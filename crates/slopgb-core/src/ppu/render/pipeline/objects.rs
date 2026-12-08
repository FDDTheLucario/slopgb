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
    /// longer as the fetch ran), and before the line's first pixel it also
    /// holds off the prefill's comparators and reaches the mixer for pixel 0
    /// (mealybug `m3_lcdc_obj_en_change`, DMG-blob photograph; the mixer's
    /// side is `Ppu::mixer_lcdc`'s first-pixel latch). A clear whose first
    /// dot came before the fetch started stops it on the second
    /// (`sprite_late_disable_spx19_1`, `out0` against `_2`'s `out3`). An
    /// LCDC.1 set reaches the comparators with the rest of the write
    /// (`sprite_late_enable_spx*`).
    ///
    /// The MGB, the SGB and the DMG0 take the write as the DMG does: Pan Docs
    /// ("Specifications") gives them one PPU, and no capture separates them
    /// (the plane and pixel-0 rules move no gbtr row on those models).
    pub(in crate::ppu) fn dmg_lcdc_write_conflict(&mut self, value: u8, last: bool) {
        if last {
            if value & LCDC_OBJ_ENABLE == 0 {
                self.abort_object_fetch();
            }
            self.eff.render_lcdc = value;
            return;
        }
        let rl = &mut self.eff.render_lcdc;
        *rl = (*rl & !LCDC_OBJ_SIZE) | (value & LCDC_OBJ_SIZE);
        if value & LCDC_OBJ_ENABLE == 0 {
            self.abort_object_fetch();
            if self.render.lx == 0 {
                self.eff.render_lcdc &= !LCDC_OBJ_ENABLE;
            }
        }
    }

    /// LCDC.1 cleared while an object matched at the current position is
    /// being fetched: LCDC.1 gates the comparators that stop the shifter
    /// clock, so the pipeline resumes on this dot whichever fetch dot it is
    /// and whichever object of the group is fetching, and the objects not
    /// yet fetched at this position are dropped (docs/rederivation/
    /// ppu-pipeline.md, M6). They stay marked fetched: the gate is low from
    /// this dot on, so none of them matches again (gambatte
    /// `sprite_late_disable_spx1A_1`, `sprite_late_late_disable_spx1A_1`
    /// [dmg08]; mealybug `m3_lcdc_obj_en_change_variant`, DMG-blob photo).
    fn abort_object_fetch(&mut self) {
        let o = &self.render.objects;
        if self.render.stall == 0 || o.len == 0 || o.elapsed >= o.ends[usize::from(o.len) - 1] {
            return;
        }
        self.render.stall = 0;
        self.render.fetch_run = 0;
        self.render.objects.len = 0;
    }
}
