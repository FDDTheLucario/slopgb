// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The pixel pipeline's register-sampling instants and object rules
//! (docs/rederivation/ppu-pipeline.md, "Specification"). Three counters carry
//! them: the X counter `H` (the pixel position; `H = x + 8` for visible pixel
//! `x`), the fine-scroll comparator that holds `H` at 0 until the shifter's
//! pixel-in-tile count matches `SCX & 7`, and the object store's comparators,
//! which stop the shifter while an object at `X = H` is fetched. The fetcher
//! states, the pixel FIFO, the tile data addressing, the alignment penalty,
//! the sprite mixer and the mode-0 flip projection live in the files around
//! this one.

use super::*;

mod objects;
mod state;

pub(super) use state::InterleavedPart;

/// The mode-3 dot (`Render::mode3_dot`, stalled dots included) of the
/// fine-scroll comparator's first compare, which is also the first dot the
/// object comparators can stop the pipeline on. On a line with no stall the
/// first pixel pops on dot `97 + SCX & 7`, eight dots after the match.
/// Gambatte `sprites/late_scx4*` (an SCX write sampled at `p` = 86 reaches
/// the compare of value 0, one at 90 does not); on the LCD-on line, whose
/// first four mode-3 dots are stalled, `enable_display/ly0_late_scx7_
/// m3stat_scx{0,1,3}_{1,2,3}` put the compare of value `k` on that line's
/// dot `83 + k`, four dots ahead of its pixel pipe.
const HUNT_FIRST_DOT: u16 = 5;

/// Compares the fine-scroll comparator makes before the line's first tile
/// starts shifting: the pixel-in-tile values 0-7 of the prefill.
const HUNT_PREFILL_COMPARES: u8 = 8;

/// Pixels the shifter drops after a match made while it is already shifting
/// (an SCX write moved the value behind the count): the rest of that tile
/// period, so the line's first pixel still pops eight dots after the match
/// and a miss costs one tile period. Gambatte
/// `scx_during_m3/scx_0360c0/scx_during_m3_ds_{2,3}` [cgb04c] (SCX 3
/// rewritten to `$60` behind the count): 6 and 8 each move those captures'
/// first column.
const MISS_DISCARD: u8 = 7;

/// The fine-scroll discard and the objects fetched before the first pixel
/// ships.
#[derive(Clone, Default)]
pub(super) struct FineScroll {
    /// Compares the comparator has made this line: the shifter's
    /// pixel-in-tile count, `& 7`.
    compares: u8,
    /// The comparator matched, or a window start took the fetcher.
    locked: bool,
    /// `SCX & 7` the comparator matched.
    value: u8,
    /// Machine dot of the lock.
    lock_dot: u16,
    /// Pause-aware count of the lock: `H = 0` there.
    lock_count: u16,
    /// Pause-aware count of the current unstalled dot (frozen through a
    /// stall: the X counter does not move while an object is fetched).
    dot_count: u16,
    /// `Render::lx` at the start of the current unstalled dot.
    dot_lx: u8,
}

/// When each fetch step takes LCDC, SCX and SCY.
#[derive(Clone, Default)]
pub(super) struct FetchSampling {
    /// LCDC as the tile-number step took it (CGB: on its first dot).
    map_lcdc: u8,
    /// LCDC as the current data step took it (CGB: on its first dot).
    data_lcdc: u8,
    /// SCX as the tile-number step took it.
    scx: u8,
    /// SCY as the current step took it.
    scy: u8,
    /// The X counter on the tile-number step's first dot.
    h: u16,
    /// SCX and SCY at the three previous fetcher advances, newest first.
    back: [(u8, u8); 3],
}

/// The objects matched at one position: their store slots in pick order and
/// the dot (counted from the first object's start) each fetch ends on.
#[derive(Clone, Default)]
pub(super) struct ObjectFetch {
    /// Dots of the current group's fetch so far.
    elapsed: u16,
    slots: [u8; 10],
    ends: [u16; 10],
    len: u8,
    /// The low plane of the object being fetched, read ahead of its high
    /// plane.
    lo: u8,
}

/// What one fetcher advance reads from the registers, as
/// [`Ppu::fetch_samples`] answers it.
pub(super) struct FetchSamples {
    /// LCDC for the BG map select (bit 3); read on the tile-number step.
    pub map_lcdc: u8,
    /// LCDC for the tile-data area select (bit 4) of the step's data reads.
    pub data_lcdc: u8,
    /// SCY for the BG map row and for the tile-data rows.
    pub scy: u8,
    /// The BG tile-map column, 0-31; read on the tile-number step of a BG
    /// fetch (a window fetch takes its column from `fetch_x`).
    pub map_col: u8,
}

impl Ppu {
    /// Mode 3 begins on this line (`render_init`, after the shared
    /// per-line reset). Resets the pipeline's per-line state from the
    /// pipeline view of the registers (`self.eff`).
    pub(super) fn pipeline_line_init(&mut self) {
        self.render.scroll = FineScroll {
            value: self.eff.scx & 7,
            ..FineScroll::default()
        };
        self.render.objects = ObjectFetch::default();
    }

    /// One unstalled mode-3 dot, before the window trigger and the
    /// mid-line object fetches (`render_step`): decides whether the line's
    /// first pixels are still being discarded and fetches the objects at OAM
    /// X 0-7 before any pixel pops. Locks the fine scroll (`discard` takes
    /// the leading pixels to drop) once that is decided. Returns true when an
    /// object fetch started on this dot: the stall is charged, and the
    /// caller ends the dot (the BG fetcher keeps running through it, see
    /// `Render::fetch_run`, as for a mid-line fetch).
    ///
    /// Before the line's first pixel the X counter is the count since the
    /// comparator matched (0 until then), so an object at X 0 is matched on
    /// the comparator's first dot, ahead of its first compare, and one at
    /// X 1-7 that many counts after the match (age
    /// `stat-mode-sprites-dmgC-cgbBCE`; gambatte
    /// `1spritesPrLine_xpos01{,_scx4}_m3stat_*`).
    pub(super) fn fine_scroll_prefill_step(&mut self) -> bool {
        let count = self.render.pos_dot.saturating_add(1);
        let fs = &mut self.render.scroll;
        fs.dot_count = count;
        fs.dot_lx = self.render.lx;
        if self.render.mode3_dot < HUNT_FIRST_DOT {
            return false;
        }
        if self.render.lx == 0 && self.prefill_object_fetch() {
            self.render.fetch_run = self.render.stall;
            self.stall_tick();
            return true;
        }
        let fs = &self.render.scroll;
        if !fs.locked && fs.compares < HUNT_PREFILL_COMPARES {
            self.hunt_compare(fs.compares);
        }
        false
    }

    /// The objects at OAM X 0-7 matching the X counter before the line's
    /// first pixel: fetched in OAM order, the first paying the alignment
    /// wait. Returns whether a fetch started.
    fn prefill_object_fetch(&mut self) -> bool {
        if !self.obj_fetch_enabled() {
            return false;
        }
        let h = self.x_counter();
        if h >= 8 {
            return false;
        }
        let mut started = false;
        for i in 0..usize::from(self.render.n_sprites) {
            if self.render.fetched & (1 << i) == 0 && u16::from(self.render.sprites[i].x) == h {
                self.fetch_picked_sprite(i);
                started = true;
            }
        }
        started
    }

    /// One compare of the fine-scroll comparator: the pixel-in-tile count
    /// `count` against the live `SCX & 7`. A match locks the line's fine
    /// scroll; the shifter then drops pixels until eight counts after it.
    fn hunt_compare(&mut self, count: u8) {
        if count & 7 == self.eff.scx & 7 {
            let discard = if count < HUNT_PREFILL_COMPARES {
                count
            } else {
                MISS_DISCARD
            };
            let value = self.eff.scx & 7;
            let dot = self.dot;
            let fs = &mut self.render.scroll;
            fs.locked = true;
            fs.value = value;
            fs.lock_dot = dot;
            fs.lock_count = fs.dot_count;
            self.render.discard = discard;
        } else {
            self.render.scroll.compares = count.wrapping_add(1);
        }
    }

    /// One popped BG pixel on a line whose fine scroll has not locked
    /// (`fine_scroll_locked` false) and with no `discard` left: decides
    /// whether the discard is still open. The popped pixel is dropped
    /// either way; locking sets the remaining `discard`. Called by
    /// `render_step` in place of the pixel output.
    pub(super) fn fine_scroll_pop_step(&mut self) {
        let count = self.render.scroll.compares;
        self.hunt_compare(count);
    }

    /// Whether the fine scroll of this line has locked: the comparator
    /// matched, or a window start ended the BG fetching. Read by the
    /// object-fetch gate in `render_step`, by the window start (the BG
    /// pixels still to drop) and by the DMG write-commit offsets
    /// (`stage_write_dots`, `stage_write`).
    pub(in crate::ppu) fn fine_scroll_locked(&self) -> bool {
        self.render.scroll.locked
    }

    /// `SCX & 7` as it stood when the fine scroll locked: the alignment of
    /// the output position to the tile grid. Read by the window code
    /// (activation skew, abort and start-call-off costs,
    /// `win_activation_lead`).
    pub(in crate::ppu) fn fine_scroll_value(&self) -> u8 {
        self.render.scroll.value
    }

    /// The machine dot (`self.dot`) on which the fine scroll locked, 0 when
    /// it has not. Read by the DMG SCX write-commit offset in
    /// `stage_write`.
    pub(in crate::ppu) fn fine_scroll_lock_dot(&self) -> u16 {
        let fs = &self.render.scroll;
        if fs.locked { fs.lock_dot } else { 0 }
    }

    /// A window start takes over the BG fetching mid-line: the fine scroll
    /// counts as locked
    /// (`window_trigger_step`, which sets the window's own `discard`).
    pub(super) fn lock_fine_scroll(&mut self) {
        if self.render.scroll.locked {
            return;
        }
        let value = self.eff.scx & 7;
        let dot = self.dot;
        let fs = &mut self.render.scroll;
        fs.locked = true;
        fs.value = value;
        fs.lock_dot = dot;
        fs.lock_count = fs.dot_count;
    }

    /// The X counter `H` on the current dot: `lx + 8` once the line's first
    /// pixel has shipped, the count since the comparator matched before
    /// that, 0 while it has not matched.
    fn x_counter(&self) -> u16 {
        let fs = &self.render.scroll;
        if fs.dot_lx > 0 {
            u16::from(fs.dot_lx) + 8
        } else if fs.locked {
            fs.dot_count.saturating_sub(fs.lock_count)
        } else {
            0
        }
    }

    /// What this fetcher advance takes from LCDC, SCX and SCY. Called once
    /// per fetcher advance (`fetcher_step`, every `FetchPhase`, after the
    /// window-abort re-anchor and before the phase arm), also on advances
    /// that run during an object-fetch stall. The caller reads the BG map
    /// select and column on the tile-number step and the tile-data select
    /// and SCY on the low and high plane steps; the answer follows the
    /// model, the speed and the pipeline view of the registers
    /// (`self.eff`, including the pending LCDC).
    ///
    /// The DMG forms each address on its read dot, a CGB on the step's first
    /// dot (docs/hardware-state/line-start-timeline.md, "Render-register
    /// writes": mealybug `m3_lcdc_bg_map_change`, `m3_lcdc_tile_sel_change`
    /// photos; gambatte `scy/scy_during_m3*`). Tiles are eight dots apart
    /// from the line's first one on, which puts that tile's steps two dots
    /// ahead of the fetcher's second prefill fetch:
    ///
    /// - CGB, at both speeds: the first tile's map read takes SCX and SCY,
    ///   and its plane reads SCY, from two fetcher advances back. Gambatte
    ///   `scy/scy_during_m3_{2,3}` and `_ds_{2,3}`, `scx_during_m3/
    ///   scx_0060c0/scx_during_m3_ds_{2,3}` [cgb04c]; mealybug
    ///   `m3_scy_change_cgb_c.png` (an object at X 0-7 on lines 0-63).
    /// - DMG: every map read before the line's first pixel takes SCX and SCY
    ///   from three advances back (two dots before its step's first).
    ///   `scx_during_m3/scx_0363c0/scx_during_m3_{4,5}` [dmg08]: SCX 3 →
    ///   `$63` landing on dot 95 reaches the tile at x 5-12, one on 96 does
    ///   not; `scx_0060c0/scx_during_m3_{2,3}` the same for the first tile.
    ///   The first tile's plane reads take SCY from there too: its three
    ///   reads are two dots apart on the hardware's steps, the low and high
    ///   ones two and four dots after its map read (an SCY write sampled at
    ///   `p` = 94 lands after the high read; oracle only, fuzz ROM
    ///   `sgb_fuzz_31321` line 7: the live SCY gave that tile's high plane
    ///   the new fine row).
    ///
    /// The hardware reads the line's first tile's map entry with `H` at 0
    /// (a CGB on dot 89, whatever `SCX & 7`; the DMG on 90, where `H` is 1
    /// only after a match of 0, which carries nothing), so its column is
    /// SCX's tile whatever the X counter says on this fetcher's later step.
    /// Oracle only: `scx_during_m3/scx_0761c0/scx_during_m3_3` with the `$61`
    /// rewrite patched to `$62` [dmg] (the hunt matches 2 on dot 91).
    pub(super) fn fetch_samples(&mut self) -> FetchSamples {
        let lcdc = self.eff.render_lcdc;
        let now = (self.eff.scx, self.eff.scy);
        let phase = self.render.phase;
        let first_tile = !self.render.first_discard && self.render.fetch_x == 0;
        let line_first_tile = first_tile && self.render.lx == 0;
        let h = if line_first_tile { 0 } else { self.x_counter() };
        let smp = &mut self.render.sampling;
        let back = smp.back;
        smp.back = [now, back[0], back[1]];
        if !self.model.is_cgb() {
            let (map_scx, map_scy) = if h < 8 { back[2] } else { now };
            let scy = if phase == FetchPhase::TileNo || line_first_tile {
                map_scy
            } else {
                now.1
            };
            return FetchSamples {
                map_lcdc: lcdc,
                data_lcdc: lcdc,
                scy,
                map_col: self.bg_map_col(map_scx, h),
            };
        }
        let smp = &mut self.render.sampling;
        match phase {
            FetchPhase::TileNoWait => {
                let (map_scx, map_scy) = if first_tile { back[1] } else { now };
                smp.map_lcdc = lcdc;
                smp.scx = map_scx;
                smp.h = h;
                smp.scy = map_scy;
            }
            FetchPhase::LoWait | FetchPhase::HiWait => {
                smp.data_lcdc = lcdc;
                smp.scy = if first_tile { back[1].1 } else { now.1 };
            }
            _ => {}
        }
        let (map_lcdc, data_lcdc, scy, map_scx, map_h) =
            (smp.map_lcdc, smp.data_lcdc, smp.scy, smp.scx, smp.h);
        FetchSamples {
            map_lcdc,
            data_lcdc,
            scy,
            map_col: self.bg_map_col(map_scx, map_h),
        }
    }

    /// The BG map column a tile-number read forms from SCX and the X
    /// counter `h` (a CGB's on the step's first dot, the DMG's on the read).
    /// The adder takes `H + SCX` (furrtek's DMG-CPU-B, page 26). Until a
    /// mid-line write moves `SCX & 7` that is SCX's tile plus the column
    /// counter (`fetch_x`, which the window abort re-anchors); after one, the
    /// write's carry or borrow moves the column. Gambatte
    /// `scx_during_m3/scx_0360c0/scx_during_m3_ds_*` [cgb04c]: SCX 3 → `$60`
    /// behind the comparator's count shifts the first tile out whole and
    /// holds the map column back one; `scx_0761c0/scx_during_m3_*` [dmg08]
    /// the same at the line's end.
    ///
    /// A write that makes the hunt miss its first round holds `H` at 0
    /// through the next tile's fetch, so that fetch reads SCX's tile again,
    /// not the column counter's next one (oracle only: fuzz ROM
    /// `sgb_fuzz_22826` line 7, SCX `$FE` → `$9D` sampled at `p` = 94; no
    /// gambatte miss rung re-matches after that fetch's read).
    fn bg_map_col(&self, scx: u8, h: u16) -> u8 {
        let r = &self.render;
        if r.scx_write_dot == 0 {
            (scx >> 3).wrapping_add(r.fetch_x) & 31
        } else {
            ((h + u16::from(scx)) >> 3) as u8 & 31
        }
    }

    /// The fetcher-grid position the OBJ alignment penalty of an object at
    /// OAM X `x` is measured from, when the BG (not a window) owns the
    /// fetcher. Called by [`Ppu::penalty_pos`], so by the penalty charged
    /// at a fetch and by the flip projection ([`Ppu::flip_projection`]).
    ///
    /// The shifter's tile period starts where the fine-scroll comparator
    /// matched: `X + SCX` with SCX's low bits as the line locked them
    /// (gambatte `sprites/space/10spritesPrLine_late_scx4_ds_{1,2}`
    /// [cgb04c]). Before the match the shifter has not started, so an object
    /// matched then (X 0) is at the start of a period whatever SCX is (age
    /// `stat-mode-sprites-dmgC-cgbBCE`: an X 0 object's line grows by exactly
    /// `SCX & 7`).
    pub(super) fn bg_penalty_pos(&self, x: u8) -> u16 {
        let fs = &self.render.scroll;
        let fine = if fs.locked { fs.value } else { 0 };
        u16::from(x) + u16::from(self.eff.scx & !7) + u16::from(fine)
    }

    /// The pixel at `render.lx` has shipped: advance the output position.
    /// Called by `render_step` and by the window start that skips pixels.
    /// On the 160th pixel the render ends (`render.active` false,
    /// `render_finished`, `pal_open_dot`, and the mode-0 flip if the
    /// projection has not already fired it).
    pub(super) fn advance_lx(&mut self) {
        self.render.lx = self.render.lx.saturating_add(1);
        if self.render.lx < 160 {
            return;
        }
        self.render.active = false;
        self.render_finished = true;
        self.pal_open_dot = self.dot;
        if !self.line_render_done {
            self.m0_src = true;
            self.line_render_done = true;
            self.irq_done = true;
            self.flip_dot = self.dot;
        }
    }

    /// A window with WX >= 0xA6 is active on a visible line whose mode-0
    /// IRQ latch (`irq_done`) has not flipped (`m0_flip_events`, each
    /// mode-3 dot). Flips the IRQ-side latch where this line's interrupt
    /// belongs, which can differ from the visible flip (`line_render_done`).
    ///
    /// The interrupt rises once the X counter has reached the last pixel
    /// position (`H` = 167, `lx` 159), where a window with WX 166 starts:
    /// only the visible mode waits out that start (gambatte
    /// `window/m2int_wxA6_m0irq{,2}_{1,2}`: the same outcome on `dmg08`,
    /// which starts no window there, and `cgb04c`). A DMG line whose window
    /// the previous line's WX 166 match started at its left edge ends like
    /// any window line.
    pub(super) fn wx166_irq_latch(&mut self) {
        if self.render.lx >= 159 {
            self.irq_done = true;
        }
    }

    /// Half-dots between the architectural commit of a CGB write to FF42,
    /// FF43 or FF47-FF49 and the pipeline view (`eff`) taking it, beyond
    /// the `dots` the stage already carries. `stage_write` calls it for
    /// those registers at single speed (SCY and SCX off the LCD-enable
    /// line) and, in double speed, for every staged register other than WX
    /// with the LCD on and LCDC with the LCD on; the caller turns the
    /// answer into `StagedWrite::dots_left`.
    ///
    /// Counted from the stage: single speed, the palettes reach the mixer
    /// 12 half-dots on (CPU CGB C; 10 on CPU CGB E and the AGB) and SCY and
    /// SCX the fetcher 14; double speed, every register 8.
    /// `cgb_render_registers_land_on_their_write_instants` and
    /// `later_cgb_revisions_show_a_palette_write_one_dot_earlier` hold the
    /// single-speed values (mealybug `m3_bgp_change` [Cgb] line 5; age
    /// `m3-bg-bgp-ncmE` against `-ncmBC`), `ds_scx_lands_on_its_write_instant`
    /// the double-speed one: at 6 the golden moves on 16 `_ds` runs
    /// (gambatte `scx_during_m3/*/scx_during_m3_ds_*` among them).
    pub(in crate::ppu) fn cgb_pipeline_write_debt(&self, addr: u16, dots: u8) -> i32 {
        let total = if self.ds {
            8
        } else if matches!(addr, 0xFF42 | 0xFF43) {
            14
        } else if self.later_revision() {
            10
        } else {
            12
        };
        total - i32::from(dots) * 2
    }
}
