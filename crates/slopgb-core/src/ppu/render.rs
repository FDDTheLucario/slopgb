// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Mode 3 pixel pipeline: BG/window fetcher, pixel FIFO, sprite fetcher.
//!
//! Timing model: the pipeline starts at line dot 84 (the glitched
//! LCD-enable line blocks from dot 78 but starts its pipe at 82) and
//! performs one step per dot. The fetcher needs 12 dots before the first
//! pixel ships (a discarded first tile fetch plus a real one), each
//! shipped pixel takes one dot, and SCX%8 leading pixels are popped and
//! discarded, so an unobstructed line's pipe ends after 172 + SCX%8 dots
//! at dot 256 + SCX%8 — with the externally visible mode-0 flip and the
//! mode-0 IRQ source leading the pipe end by 2 dots (`m0_flip_events`),
//! matching `hblank_ly_scx_timing-GS`.
//!
//! Sprite fetches stall the pipeline for 6 dots each (`OBJ_FETCH_DOTS`),
//! plus a first-per-tile alignment penalty of max(0, 5 - (x + SCX) % 8)
//! dots (the BG fetcher finishing its current tile row in real time during
//! the stall). This reproduces every case table in
//! `intr_2_mode0_timing_sprites` exactly (Pan Docs "Mode 3 length" OBJ
//! penalty algorithm) — the mode-0 flip leads the sprite-extended pipe
//! end by 3 dots, keeping each case's flip on its mooneye dot.

use super::{
    LCDC_BG_ENABLE, LCDC_BG_MAP, LCDC_OBJ_ENABLE, LCDC_OBJ_SIZE, LCDC_TILE_DATA, LCDC_WIN_ENABLE,
    LCDC_WIN_MAP, Ppu,
};
use crate::SCREEN_W;
use crate::model::Model;
use pipeline::{FetchSamples, FetchSampling, FineScroll, ObjectFetch};

// Behavior-preserving submodules (each a second `impl Ppu` block). The Render
// struct, SpritePixel/FetchPhase types, consts, and the render_init/render_step
// driver stay here.
mod mode0;
mod pipeline;
mod sprite;
mod state;
mod window;

#[derive(Clone, Copy, Default)]
pub(super) struct Sprite {
    y: u8,
    /// `pub(super)` for the sprite-at-window-X check.
    pub(super) x: u8,
    tile: u8,
    flags: u8,
    idx: u8,
}

/// One pending sprite pixel, aligned to upcoming output positions.
#[derive(Clone, Copy)]
struct SpritePixel {
    color: u8,
    /// DMG: OBP number (0/1); CGB: palette index 0-7.
    palette: u8,
    /// OAM attribute bit 7 (BG-over-OBJ).
    bg_priority: bool,
    /// OAM index, for CGB priority resolution.
    oam_idx: u8,
}

const EMPTY_SPRITE_PIXEL: SpritePixel = SpritePixel {
    color: 0,
    palette: 0,
    bg_priority: false,
    oam_idx: 0xFF,
};

/// OBJ fetch stall base cost, on every model and for every object of the
/// line: six dots (Pan Docs "Mode 3 length"). The alignment wait before it
/// is the BG fetcher reaching its read (`Ppu::sprite_penalty`). The mode-0
/// flip leads the sprite-extended pipe end by 3 dots (see `m0_flip_events`),
/// so intr_2_mode0_timing_sprites' X=0 case still flips at 264.
const OBJ_FETCH_DOTS: u16 = 6;

/// Bit of `Render::penalty_tiles` no tile key reaches (keys end at 52):
/// set when a window started mid-line, from where
/// the object alignment penalty is measured on the window's tile grid
/// (`Ppu::penalty_pos`).
pub(in crate::ppu) const WINDOW_GRID: u64 = 1 << 63;

/// BG/window fetcher state. Each of the three VRAM reads (tile number, low
/// bitplane, high bitplane) takes 2 dots — the fetcher steps at half the dot
/// clock (Pan Docs "Pixel FIFO", "Get Tile"/"Get Tile Data Low"/"Get Tile
/// Data High" each lasting 2 dots) — modelled as an explicit wait state
/// before each read. The push into the FIFO retries every dot until the
/// FIFO drains (Pan Docs "Push": "this state is executed only if [the
/// FIFO] is empty").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::ppu) enum FetchPhase {
    /// First dot of the tile-number read.
    TileNoWait,
    /// Second dot: latch the tile number (+ CGB attributes).
    TileNo,
    /// First dot of the low-bitplane read.
    LoWait,
    /// Second dot: latch the low bitplane.
    Lo,
    /// First dot of the high-bitplane read.
    HiWait,
    /// Second dot: latch the high bitplane; push if the FIFO is empty.
    Hi,
    /// Tile row latched but the FIFO was full: retry the push each dot.
    Push,
}

#[derive(Clone)]
pub(super) struct Render {
    pub(super) active: bool,
    /// Next output pixel x (0-159).
    lx: u8,
    /// Leading pixels still to discard (the fine-scroll schedule, or 7-WX
    /// window columns for WX<7).
    discard: u8,
    /// Mode-3 dots elapsed (render_step calls).
    mode3_dot: u16,
    /// Pause-aware mode-3 dot: counts only dots the pipeline actually
    /// advances (frozen through sprite-fetch and window-start stalls),
    /// mirroring the hardware position counter the WX comparator runs
    /// against. Anchors the WX 0-7 window trigger: with no stalls it
    /// equals `mode3_dot`, and a stall from an object at OAM X < 8 shifts
    /// the match later by the stall instead of skipping the comparison
    /// dot (m3_lcdc_win_map_change2: WX=7 with X=1/X=5 sprites on every
    /// line still draws the window).
    pos_dot: u16,
    /// The fine-scroll discard state (see `render/pipeline.rs`).
    #[expect(
        dead_code,
        reason = "rederive: ppu-pipeline, read once the entry points are implemented"
    )]
    scroll: FineScroll,
    /// Pipeline frozen for this many dots (sprite fetches).
    stall: u16,
    /// While a sprite-fetch stall runs, the BG fetcher keeps stepping in
    /// real time for this many dots — the alignment penalty *is* the
    /// fetcher finishing its in-flight tile row, after which it parks in
    /// `Push` (m3_lcdc_tile_sel_change bands 8-17 pin the mid-line read
    /// dots landing on consecutive stall dots; m3_scy_change line 0 pins
    /// the X<8 object stall's refetch sampling the SCY written
    /// mid-stall). The first pixel still pops on the stall-shifted dot:
    /// see `push_allowed`.
    fetch_run: u16,

    // BG FIFO: 8 pixels as shift registers, all from one tile (pushes only
    // happen into an empty FIFO).
    bg_lo: u8,
    bg_hi: u8,
    bg_attr: u8,
    bg_count: u8,

    // Fetcher.
    phase: FetchPhase,
    /// Tile column counter (BG: added to SCX/8; window: from 0).
    fetch_x: u8,
    /// Fetching window tiles instead of BG.
    win_mode: bool,
    /// An LCDC.5 clear reached a window fetch already past its first dot:
    /// that fetch still draws the window, and the window ends on the next
    /// fetch's first dot.
    pub(super) win_end_pending: bool,
    /// First fetch of the line is thrown away (12-dot mode 3 startup).
    first_discard: bool,
    t_no: u8,
    t_attr: u8,
    t_lo: u8,
    t_hi: u8,
    /// When each fetch step takes LCDC, SCX and SCY.
    #[expect(
        dead_code,
        reason = "rederive: ppu-pipeline, read once the entry points are implemented"
    )]
    sampling: FetchSampling,
    /// The last tile-data byte read in the $8000 addressing mode: an object
    /// plane, or a BG/window plane read while LCDC.4 was set. It is what a
    /// read caught in an LCDC.4 set returns (`Ppu::tile_data_read`,
    /// `Ppu::latch_tile_data`).
    sel_glitch_data: u8,

    // Sprites (selected during OAM scan). `pub(super)` for the object-fetch
    // projection (`render/mode0.rs`), like `n_sprites` below.
    pub(super) sprites: [Sprite; 10],
    pub(super) n_sprites: u8,
    fetched: u16,
    /// The object fetch's dots, plane reads and abort window.
    #[expect(
        dead_code,
        reason = "rederive: ppu-pipeline, read once the entry points are implemented"
    )]
    objects: ObjectFetch,
    /// BG tiles that already paid the first-sprite alignment penalty,
    /// keyed by (x + SCX) / 8.
    penalty_tiles: u64,
    sp_fifo: [SpritePixel; 8],

    pub(super) win_active: bool,
    /// A window start (or aborted DMG WX=166 start) stalled this line:
    /// the restarted fetcher idles one dot later at the line tail, so
    /// the mode-0 flip/IRQ lead over the pipe end shrinks to 1 dot
    /// (gambatte window/late_* m3stat rows pin the later flip; the
    /// gbmicrotest win*_b line-1 grid prefers a 2-dot lead there and
    /// stays in the baseline — a documented one-dot conflict).
    pub(super) win_stalled: bool,
    /// The window was aborted mid-line by an LCDC.5 clear: on DMG the
    /// resumed BG fetch trails at the line tail, dropping the flip lead
    /// to 0 (gambatte window/late_disable_* rows carry dmg08_out3 vs
    /// cgb04c_out0 split expectations for the same read). DMG only.
    pub(super) win_aborted: bool,
    /// A window enabled at line start was disabled by a mid-line LCDC.5
    /// clear BEFORE it began drawing (`!win_mode` at the clear, set by
    /// `Ppu::window_abort_flags`), or a CGB start was called off
    /// (`window_start_called_off`): the abort's render half leaves such a
    /// line as those decided it. Reset per line.
    pub(super) win_predraw_abort: bool,
    /// The dot a mid-mode-3 LCDC.5 RE-enable landed (0 if none this line):
    /// a re-enabled window redraws only if the re-enable beats the redraw
    /// deadline (`window_trigger_step`). Reset per line.
    pub(super) win_reenable_dot: u16,
    /// LCDC.5 was cleared somewhere on this line (mode 2 or mode 3), so a later
    /// re-enable is a REDRAW and must beat the redraw deadline rather than
    /// starting freely like a first enable. Cleared with the rest of the
    /// per-line render state.
    pub(super) win_disabled_line: bool,
    /// The dot a mid-line FF4B (WX) rewrite committed while the render was
    /// active (0 if none this line): a rewrite landing at or before the WX
    /// match un-catches the window (`window_trigger_step`, the `late_wx`
    /// pairs). Reset per line.
    pub(super) wx_write_dot: u16,
    /// Dot of a mid-mode-3 FF43 (SCX) rewrite, 0 = none this line. A DMG
    /// pre-draw abort refetches when the rewrite invalidated the in-flight
    /// fetch's fine scroll (`window_abort_render`,
    /// `late_scx_late_disable_{0,1,2}`). Reset per line.
    pub(super) scx_write_dot: u16,

    /// While non-zero, the dot up to which a WX comparator match that failed
    /// ONLY on the window-Y latch stays live. SameBoy re-tests
    /// `wy_triggered && WX == position_in_line + 7` every dot until it fires,
    /// and its `position_in_line` reaches that position
    /// [`Ppu::win_activation_lead`] dots after slopgb's fixed prefill match, so
    /// a WY write landing in between still catches the line
    /// (`late_wy_FFto2_ly2_scx5_ds`: SameBoy's write at `ly2 cfl100`, compare
    /// at 101, activation at 102, against slopgb's match at dot 97). Reset per
    /// line and at activation.
    pub(super) win_pending_until: u16,
    /// WX comparator output on the previous dot: activations and
    /// reactivations fire on the rising edge only (the match holds while
    /// lx is frozen during the start stall and must not re-fire).
    win_match_prev: bool,
    /// **Shadow WX-activation dot (CGB only; 0 = no match yet).** The dot the
    /// raw WX comparator first matched this line, recorded *before* the
    /// `wy_ok`/`win_en` activation gate — so it is available even on a bare line
    /// the window never enters. The shadow
    /// WY-trigger ([`Ppu::wy_trig_sb`]) only extends mode 3 on a line where
    /// it was set at/before this dot (the SameBoy activation deadline).
    pub(super) wx_match_dot: u16,
}

impl Render {
    pub(in crate::ppu) fn add_stall(&mut self, n: u16) {
        self.stall += n;
    }
    pub(in crate::ppu) fn lx_add(&mut self, n: u8) {
        self.lx = self.lx.saturating_add(n);
    }
    pub(in crate::ppu) fn phase_of(&self) -> FetchPhase {
        self.phase
    }
    pub(super) fn new() -> Self {
        Self {
            active: false,
            lx: 0,
            discard: 0,
            mode3_dot: 0,
            pos_dot: 0,
            scroll: FineScroll::default(),
            stall: 0,
            fetch_run: 0,
            bg_lo: 0,
            bg_hi: 0,
            bg_attr: 0,
            bg_count: 0,
            phase: FetchPhase::TileNoWait,
            fetch_x: 0,
            win_mode: false,
            win_end_pending: false,
            first_discard: true,
            t_no: 0,
            t_attr: 0,
            t_lo: 0,
            t_hi: 0,
            sampling: FetchSampling::default(),
            sel_glitch_data: 0,
            sprites: [Sprite::default(); 10],
            n_sprites: 0,
            fetched: 0,
            objects: ObjectFetch::default(),
            penalty_tiles: 0,
            sp_fifo: [EMPTY_SPRITE_PIXEL; 8],
            win_active: false,
            win_stalled: false,
            win_aborted: false,
            win_predraw_abort: false,
            win_reenable_dot: 0,
            win_disabled_line: false,
            wx_write_dot: 0,
            scx_write_dot: 0,
            win_match_prev: false,
            wx_match_dot: 0,
            win_pending_until: 0,
        }
    }
}

/// Line dot on which the serial mode-2 scan latches + evaluates OAM
/// entry `i` (gbctr "OAM scan": one entry per 2 dots across mode 2;
/// each entry is latched at the same 2-cycle rate).
///
/// Anchoring (the one free parameter, like `oam_bug_row`'s): the
/// gambatte oamdma late_sp00/01/02/39 x/y `_1`/`_2` pairs each race an
/// OAM DMA start (x) or end (y) one M-cycle apart around a single
/// slot's latch dot and read the resulting mode-3 length. On both
/// model families they cohere on entry 0 latching on dot 3 or 4 — the
/// slot-39 rows (78-dot grid span vs 80-dot delay span) cut each
/// family's window to {3,4}, indistinguishable at the single-speed
/// M-cycle granularity; 3 is taken as the canonical anchor, and the `_ds`
/// siblings pass on it too (docs/hardware-state/ppu-render.md). The last
/// entry's latch (dot 81) lands before mode 3 consumes the selection at
/// dot 84.
const SCAN_OFF: u16 = 3;

fn scan_latch_dot(i: u16) -> u16 {
    2 * i + SCAN_OFF
}

impl Ppu {
    pub(super) fn render_init(&mut self) {
        let r = &mut self.render;
        r.active = true;
        r.lx = 0;
        r.discard = 0;
        r.mode3_dot = 0;
        r.pos_dot = 0;
        r.stall = 0;
        r.fetch_run = 0;
        r.bg_count = 0;
        r.phase = FetchPhase::TileNoWait;
        r.fetch_x = 0;
        r.win_mode = false;
        r.win_end_pending = false;
        r.first_discard = true;
        r.fetched = 0;
        r.penalty_tiles = 0;
        r.sp_fifo = [EMPTY_SPRITE_PIXEL; 8];
        r.win_active = false;
        r.win_stalled = false;
        r.win_aborted = false;
        r.win_predraw_abort = false;
        r.win_reenable_dot = 0;
        r.wx_write_dot = 0;
        r.scx_write_dot = 0;
        r.win_match_prev = false;
        r.wx_match_dot = 0;
        r.win_pending_until = 0;
        if self.glitch_line {
            // No OAM scan ran on the glitched LCD-enable line: no sprites.
            r.n_sprites = 0;
            // The glitched line's pixel pipe starts 4 dots after its
            // blocking start: the lcdon_timing-GS OAM/VRAM tables pin the
            // unblock inside (248, 252] — the flip at 252 + SCX%8 sits at
            // the window top — and the gbmicrotest line-0 grids
            // (hblank_int_l0, int_hblank_nops/incs_scx0-7 dispatches,
            // int_hblank_halt_scx0-7 halt wakes) pin the IRQ rise at
            // 252 + SCX%8 for all eight SCX classes. Blocking begins at
            // dot 78, the pipe at 82, ending at 254 + SCX%8.
            r.stall = 4;
        }
        self.pipeline_line_init();
        // A window-start request carried over from a DMG WX=166 match
        // (see `win_start_pending`): consumed at the next line's mode-3
        // start, which begins the line with the window drawing from the
        // left edge (a pending start request with the window enabled
        // starts the window and increments the row counter; otherwise the
        // request drops). The line runs the
        // normal 12-dot startup whose thrown-away first fetch consumes
        // window column 0 — the on_screen/wxA6_wy00 reference pins the
        // diagonal marker tiles one column left of their map position —
        // and the SCX&7 fine-scroll discard still applies.
        if std::mem::take(&mut self.win_start_pending) && self.eff.lcdc & LCDC_WIN_ENABLE != 0 {
            self.win_line = self.win_line.wrapping_add(1);
            if self.render.win_disabled_line {
                // TWO starts on this line, so the row counter moves twice: the
                // carried request above, and the re-enable that put LCDC.5 back
                // on before mode 3 began. A line that never switched the window
                // off has only the one.
                // Pins gambatte/window/on_screen/wxA6_late_we_reenable_{1,2,3}
                // [Dmg], which toggle LCDC.5 off and on again during mode 2 of
                // every line and draw their staircase one window row per two
                // lines as a result.
                self.win_line = self.win_line.wrapping_add(1);
            }
            let r = &mut self.render;
            // Counts as this line's activation: the line's own WX match
            // must not increment the counter again.
            r.win_active = true;
            r.win_mode = true;
            r.fetch_x = 1;
        }
    }

    pub(super) fn render_step(&mut self) {
        self.render.mode3_dot += 1;
        if self.render.stall > 0 {
            self.stall_tick();
            return;
        }
        self.render.fetch_run = 0;

        // Fine-scroll discard and the objects at OAM X 0-7 (pipeline entry point).
        if self.fine_scroll_prefill_step() {
            return;
        }

        // Window trigger first: when the WX match and a sprite trigger
        // land on the same dot, the window start preempts the sprite
        // fetch — the restarted fetcher reads the window tile before the
        // sprite stall, and the sprite (FIFO now empty) defers to the
        // refill (m3_lcdc_win_map_change band 8: sprite X=8 with WX=7
        // shares dot 97 and the photo shows the window tile fetched
        // ahead of the toggle).
        if self.window_trigger_step() {
            return;
        }

        // Sprite fetch triggers at the current output position, but only
        // once the pipeline is actually about to ship that pixel (the FIFO
        // holds pixels and SCX discarding is done) — the alignment penalty
        // is the BG fetcher finishing the tile row it is mid-way through.
        // Multiple sprites can share a trigger only in the left-clipped
        // X <= 8 group (all trigger at lx == 0); they are fetched in
        // ascending (X, OAM index) order, not OAM order: on hardware the
        // OBJ position match also covers the first 8 pixels,
        // so an X=3 sprite is fetched before an X=8 one. That keeps the
        // first-fetched-wins FIFO merge equal to the DMG lower-X-wins rule
        // (Pan Docs "Drawing priority": smaller X = higher priority, OAM
        // order only breaks ties).
        let fine_scrolling = !self.render.win_mode && !self.fine_scroll_locked();
        if self.obj_fetch_enabled()
            && self.render.bg_count > 0
            && self.render.discard == 0
            && !fine_scrolling
        {
            loop {
                let mut pick: Option<usize> = None;
                for i in 0..usize::from(self.render.n_sprites) {
                    if self.render.fetched & (1 << i) != 0 {
                        continue;
                    }
                    let s = self.render.sprites[i];
                    if !self.object_at_position(s.x) {
                        continue;
                    }
                    // Strict `<` keeps the earlier slot (= lower OAM
                    // index) on equal X.
                    if pick.is_none_or(|p| s.x < self.render.sprites[p].x) {
                        pick = Some(i);
                    }
                }
                let Some(i) = pick else { break };
                self.fetch_picked_sprite(i);
                self.m0_unflip();
            }
            if self.render.stall > 0 {
                // The BG fetcher free-runs through the stall (trigger dot
                // included): the alignment wait is the fetcher finishing
                // its tile row in real time, reads landing on consecutive
                // stall dots (see `fetch_run`).
                self.render.fetch_run = self.render.stall;
                self.stall_tick();
                return;
            }
        }

        // Pop one BG/window pixel.
        if self.render.bg_count > 0 {
            let locked = self.fine_scroll_locked();
            let r = &mut self.render;
            let c = ((r.bg_hi >> 7) << 1) | (r.bg_lo >> 7);
            r.bg_lo <<= 1;
            r.bg_hi <<= 1;
            r.bg_count -= 1;
            let attr = r.bg_attr;
            if r.discard > 0 {
                r.discard -= 1;
            } else if !locked {
                self.fine_scroll_pop_step();
            } else {
                self.output_pixel(c, attr);
                self.advance_lx();
                if !self.render.active {
                    return;
                }
            }
        }

        self.fetcher_step();
    }
}

/// "Magic enable" for the MGB frozen-OAM-DMA sprite glitch: sprites render
/// at all only if OAM holds at least one properly aligned 4-byte entry whose
/// bytes lie within `[$98-$9F, $00-$A7, $09-$9F, $00-$A7]`. "The position in
/// OAM does not matter, and there can be more than one. ... If any value is
/// out of range, the data will have no effect."
/// (madness/mgb_oam_dma_halt_sprites.s)
fn oam_glitch_magic_enable(oam: &[u8; 0xA0]) -> bool {
    oam.chunks_exact(4).any(|e| {
        (0x98..=0x9F).contains(&e[0])
            && e[1] <= 0xA7
            && (0x09..=0x9F).contains(&e[2])
            && e[3] <= 0xA7
    })
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
