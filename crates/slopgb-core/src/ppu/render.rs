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
    LCDC_WIN_MAP, OBJ_ENABLE_LAG, Ppu,
};
use crate::SCREEN_W;
use crate::model::Model;

// Behavior-preserving submodules (each a second `impl Ppu` block). The Render
// struct, SpritePixel/FetchPhase types, consts, and the render_init/render_step
// driver stay here.
mod mode0;
mod sprite;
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
/// line: one dot finishing the BG fetcher's high-plane read, two reading the
/// object's OAM entry, two its low plane and one its high plane (SameBoy
/// display.c:1998-2047). The alignment wait before it is the BG fetcher
/// reaching that read (`Ppu::sprite_penalty`). The mode-0 flip leads the
/// sprite-extended pipe end by 3 dots (see `m0_flip_events`), so
/// intr_2_mode0_timing_sprites' X=0 case still flips at 264.
const OBJ_FETCH_DOTS: u16 = 6;

/// Bit of `Render::penalty_tiles` no tile key reaches (keys end at 52):
/// set when a window started mid-line under the derived clock, from where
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
    /// Leading pixels still to discard (the fixed post-match fine-scroll
    /// schedule, or 7-WX window columns for WX<7).
    discard: u8,
    /// Mode-3 dots elapsed (render_step calls), anchoring the fine-scroll
    /// comparator hunt below.
    mode3_dot: u16,
    /// Pause-aware mode-3 dot: counts only dots the pipeline actually
    /// advances (frozen through sprite-fetch and window-start stalls),
    /// mirroring the hardware position counter the WX comparator runs
    /// against. Anchors the WX 0-7 window trigger: with no stalls it
    /// equals `mode3_dot`, and a prefill (OAM X < 8) sprite stall shifts
    /// the match later by the stall instead of skipping the comparison
    /// dot (m3_lcdc_win_map_change2: WX=7 with X=1/X=5 sprites on every
    /// line still draws the window).
    pos_dot: u16,
    /// SCX fine-scroll position comparator index (hardware positions
    /// -16..-9, cycling). From mode-3 dot 5 — where the first (thrown
    /// away) tile's pixels start popping on hardware — the comparator
    /// advances one step per dot (one per pop once real pops begin),
    /// comparing against SCX&7 *live* each step; on a match the discard
    /// schedule is fixed (SameBoy render_pixel_if_possible: `(position &
    /// 7) == (SCX & 7) -> position = -8`, with the -9 -> -16 wrap when
    /// the match was missed; gambatte scx_during_m3 sweeps).
    /// (`pub(super)` with `hunt_done` for the glitch re-open, `regs.rs`.)
    pub(super) hunt_idx: u8,
    /// The comparator matched: the fine-scroll discard is locked in.
    pub(super) hunt_done: bool,
    /// The machine dot of the fine-scroll comparator match (0 = none yet). The
    /// glitch-line same-dot SCX-write hunt re-open keys on it (`regs.rs` FF43):
    /// a write landing on the match dot committed AFTER that dot's render tick,
    /// where hardware's comparator still sees the new value.
    pub(super) hunt_match_dot: u16,
    /// Pipeline frozen for this many dots (sprite fetches).
    stall: u16,
    /// While a sprite-fetch stall runs, the BG fetcher keeps stepping in
    /// real time for this many dots — the alignment penalty *is* the
    /// fetcher finishing its in-flight tile row, after which it parks in
    /// `Push` (m3_lcdc_tile_sel_change bands 8-17 pin the mid-line read
    /// dots landing on consecutive stall dots; m3_scy_change line 0 pins
    /// the prefill X<8 path's refetch sampling the SCY written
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
    /// fetch's first dot (SameBoy `GB_FETCHER_GET_TILE_T1`,
    /// `if (!(LCDC & WIN_ENABLE)) wx_triggered = false`).
    pub(super) win_end_pending: bool,
    /// First fetch of the line is thrown away (12-dot mode 3 startup).
    first_discard: bool,
    t_no: u8,
    t_attr: u8,
    t_lo: u8,
    t_hi: u8,
    /// LCDC and SCX (CGB) and SCY (CGB single speed) as the current fetch
    /// step formed its VRAM address on its first dot (`FetchPhase::TileNoWait`
    /// / `LoWait` / `HiWait`), SameBoy's `GB_FETCHER_GET_TILE_T1` and friends —
    /// the second dot reads VRAM at that address. At single speed only the map
    /// select is taken from `t_lcdc`, LCDC.4 being read on the second dot (see
    /// `Ppu::fetcher_step`).
    t_lcdc: u8,
    t_scx: u8,
    t_scy: u8,
    /// The last tile-data byte read in the $8000 addressing mode: an object
    /// plane, or a BG/window plane read while LCDC.4 was set. It is what a
    /// read caught in an LCDC.4 set returns (`Ppu::tile_data_read`,
    /// `Ppu::latch_tile_data`). The legacy clock keeps the last high-plane
    /// byte instead.
    sel_glitch_data: u8,

    // Sprites (selected during OAM scan). `pub(super)` for the
    // sprite-at-window-X check (`stat_irq.rs`), like `n_sprites` below.
    pub(super) sprites: [Sprite; 10],
    /// `pub(super)` so the `vis_mode_read` window-length law (`stat_irq.rs`)
    /// can exclude sprite-extended lines from the off-screen-window range
    /// (the bare `259+SCX&7` exit does not carry the sprite penalty).
    pub(super) n_sprites: u8,
    fetched: u16,
    /// Dots left in the first object fetch at this position, counting the
    /// trigger dot and not its last (SameBoy `during_object_fetch`): while
    /// non-zero a DMG-family LCDC.1 clear cancels the fetch
    /// (`Ppu::dmg_lcdc_write_conflict`). 0 outside an object fetch.
    obj_abort: u8,
    /// Per `sprites` slot, the mode-3 dot (`mode3_dot`) of the fetch's pending
    /// low/high-plane VRAM read, 0 = none (`Ppu::sprite_plane_reads`).
    obj_lo_at: [u16; 10],
    obj_hi_at: [u16; 10],
    /// The low plane each pending fetch read.
    obj_lo: [u8; 10],
    /// `sprites` slot the open abort window belongs to. Meaningless while
    /// `obj_abort` is 0.
    obj_abort_slot: u8,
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
    /// `pub(super)` for the half-dot bare-exit law's clean-bare
    /// guard (`stat_irq.rs::vis_mode_read`).
    pub(super) win_stalled: bool,
    /// The window was aborted mid-line by an LCDC.5 clear: on DMG the
    /// resumed BG fetch trails at the line tail, dropping the flip lead
    /// to 0 (gambatte window/late_disable_* rows carry dmg08_out3 vs
    /// cgb04c_out0 split expectations for the same read). `pub(super)` for
    /// the window-length read law (`stat_irq.rs::vis_mode_read`).
    pub(super) win_aborted: bool,
    /// A window enabled at line start was disabled by a mid-line
    /// LCDC.5 clear BEFORE it began drawing (`!win_mode` at the clear, set in
    /// `regs.rs::commit_eff`). SameBoy renders such a line BARE but with the
    /// SCX fine-scroll penalty DROPPED (mattcurrie §WIN_EN) → mode-3 exit
    /// cfl257, not 257+SCX&7; slopgb's whole-dot render over-extends it. The
    /// CGB-visible flag for the shadow bare-exit law (`stat_irq.rs::
    /// vis_mode_read`) — `win_aborted` is DMG-only. A POST-draw abort is NOT
    /// flagged (its exit extends by the tiles drawn, a per-config length not
    /// modelled on the whole-dot grid). Reset per line. `pub(super)` for the law.
    pub(super) win_predraw_abort: bool,
    /// The dot of a pre-draw window abort (see [`Self::
    /// win_predraw_abort`]). The bare exit still tracks the abort dot within
    /// the pre-draw class (an abort 1 M-cycle later catches the window's first
    /// tile → extends past the bare exit), so the read law thresholds on it.
    pub(super) win_predraw_abort_dot: u16,
    /// The dot a mid-mode-3 LCDC.5 RE-enable landed (0 if none this
    /// line), for the shadow window-reenable mode-3 length law (`stat_irq.rs::
    /// vis_mode_read`). A `late_reenable` window redraws from the re-enable
    /// point; its mode-3 extends past the read iff the re-enable beat the WX
    /// match (`re-enable_dot <= wx_match_dot - 3` — the redraw-start deadline).
    /// slopgb's whole-dot render collapses the re-enable-dot dependence. Reset
    /// per line. `pub(super)` for the read law.
    pub(super) win_reenable_dot: u16,
    /// LCDC.5 was cleared somewhere on this line (mode 2 or mode 3), so a later
    /// re-enable is a REDRAW and must beat the redraw deadline rather than
    /// starting freely like a first enable. Cleared with the rest of the
    /// per-line render state.
    pub(super) win_disabled_line: bool,
    /// The dot a mid-line LCDC.5 FIRST enable landed (0 if
    /// none this line; distinct from [`Self::win_reenable_dot`]: latched only
    /// when the window was neither active nor aborted, i.e. the enable IS the
    /// window trigger). A late-ENABLE-triggered first window line takes the
    /// STEADY mode-3 exit (`259+SCX&7+ds`) where a late-WY-triggered one
    /// extends later — the trigger SOURCE is the arm-1 first-line
    /// discriminator (`late_enable_ly0_ds` want-pair straddles the steady
    /// exit). Reset per line; CGB read-law input only.
    pub(super) win_enable_dot: u16,
    /// The dot a mid-line FF4B (WX) rewrite committed while
    /// the render was active (0 if none this line). A rewrite landing
    /// AT/BEFORE the WX match dot un-catches the window on SameBoy (the
    /// `late_wx_scx5` pair: write at the match dot 97 → bare, at 101 →
    /// extends) while slopgb's whole-dot render catches first. Reset per
    /// line; CGB law input only.
    pub(super) wx_write_dot: u16,
    /// Dot of a mid-mode-3 FF43 (SCX) rewrite, 0 = none this line. Flags the
    /// `late_scx_late_disable` anomaly: a mid-line SCX change shifts both the
    /// read frame (−5 not −4) and moves the bare exit's fine-scroll off the
    /// read-time SCX, which the whole-dot pre-draw-abort law (`read_laws.rs` arm
    /// D3) cannot represent — so the arm is skipped on such lines (the row keeps
    /// its native verdict, parked). Reset per line; law input only.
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
    /// `SCX & 7` at the fine-scroll comparator match — the value that fixed
    /// this line's discard, and therefore the alignment of `lx` to the tile
    /// grid. The BG map column only needs its position-derived form once the
    /// fine scroll moves away from it; while it holds, that form and the tile
    /// counter agree exactly.
    pub(super) hunt_fine: u8,
    /// History of `eff.scx` sampled once per BG fetcher advance, newest at
    /// `scx_ring_i`.
    pub(super) scx_ring: [u8; 8],
    pub(super) scx_ring_i: u8,
    /// History of `eff.scy` over the same advances, read at its own lead
    /// (`map_scy_formed`); shares `scx_ring_i`.
    pub(super) scy_ring: [u8; 8],
    /// WX comparator output on the previous dot: activations and
    /// reactivations fire on the rising edge only (the match holds while
    /// lx is frozen during the start stall and must not re-fire).
    win_match_prev: bool,
    /// Pause-aware prefill position (hardware positions -16..-9 as
    /// 0..=8): walks one step per *non-stalled* dot from mode-3 dot 5,
    /// driving both the SCX comparator hunt and the OBJ position
    /// comparator for sprites with OAM X 0-7 — an OBJ fetch freezes the
    /// walk (the SCX hunt pauses during an X<8 sprite fetch).
    prefill_pos: u8,
    /// **Shadow WX-activation dot (CGB only; 0 = no match yet).** The dot the
    /// raw WX comparator first matched this line, recorded *before* the
    /// `wy_ok`/`win_en` activation gate — so it is available even on a bare line
    /// the window never enters. The shadow
    /// WY-trigger ([`Ppu::wy_trig_sb`]) only extends mode 3 on a line where
    /// it was set at/before this dot (the SameBoy activation deadline).
    pub(super) wx_match_dot: u16,
    /// `scx & 7` at the WX-comparator match dot (the SCX effective at
    /// the window's fetch/activation, which sets its mode-3 fine-scroll
    /// length). Steady lines: equal to the read-time SCX. A mid-line SCX
    /// rewrite (`late_scx_late_disable`) diverges — the DMG pre-draw-abort
    /// exit must use THIS value, not the read-time SCX
    /// (`late_scx_late_disable` fetch SCX 0 vs read SCX 4).
    pub(super) wx_match_scx: u8,
}

impl Render {
    pub(in crate::ppu) fn add_stall(&mut self, n: u16) {
        self.stall += n;
    }
    pub(in crate::ppu) fn lx_add(&mut self, n: u8) {
        self.lx = self.lx.saturating_add(n);
    }
    /// Whether the OAM scan selected an object that can match a pixel
    /// position. Objects at X >= 168 still take a scan slot but never match
    /// (SameBoy's `x_for_object_match` peaks at 167), so a line holding only
    /// those renders and times as a bare line.
    pub(in crate::ppu) fn has_line_objects(&self) -> bool {
        self.sprites[..usize::from(self.n_sprites)]
            .iter()
            .any(|s| s.x < 168)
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
            hunt_idx: 0,
            hunt_done: false,
            hunt_match_dot: 0,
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
            t_lcdc: 0,
            t_scx: 0,
            t_scy: 0,
            sel_glitch_data: 0,
            sprites: [Sprite::default(); 10],
            n_sprites: 0,
            fetched: 0,
            obj_abort: 0,
            obj_lo_at: [0; 10],
            obj_hi_at: [0; 10],
            obj_lo: [0; 10],
            obj_abort_slot: 0,
            penalty_tiles: 0,
            sp_fifo: [EMPTY_SPRITE_PIXEL; 8],
            win_active: false,
            win_stalled: false,
            win_aborted: false,
            win_predraw_abort: false,
            win_predraw_abort_dot: 0,
            win_reenable_dot: 0,
            win_disabled_line: false,
            win_enable_dot: 0,
            wx_write_dot: 0,
            scx_write_dot: 0,
            hunt_fine: 0,
            scx_ring: [0; 8],
            scx_ring_i: 0,
            scy_ring: [0; 8],
            win_match_prev: false,
            prefill_pos: 0,
            wx_match_dot: 0,
            wx_match_scx: 0,
            win_pending_until: 0,
        }
    }
}

/// Line dot on which the serial mode-2 scan latches + evaluates OAM
/// entry `i` (gbctr "OAM scan": one entry per 2 dots across mode 2;
/// gambatte sprite_mapper.cpp `OamReader::update` latches (y,x) per
/// entry at the same 2-cycle rate; SameBoy display.c's mode-2 loop).
///
/// Anchoring (the one free parameter, like `oam_bug_row`'s): the
/// gambatte oamdma late_sp00/01/02/39 x/y `_1`/`_2` pairs each race an
/// OAM DMA start (x) or end (y) one M-cycle apart around a single
/// slot's latch dot and read the resulting mode-3 length. On both
/// model families they cohere on entry 0 latching on dot 3 or 4 — the
/// slot-39 rows (78-dot grid span vs 80-dot delay span) cut each
/// family's window to {3,4}, indistinguishable at the single-speed
/// M-cycle granularity; 3 is taken as the canonical anchor. The `_ds`
/// siblings miss by a whole double-speed M-cycle at either anchor (the
/// late double-speed write, docs/hardware-state/ppu-render.md). The last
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
        r.hunt_idx = 0;
        r.hunt_done = false;
        r.hunt_match_dot = 0;
        r.stall = 0;
        r.fetch_run = 0;
        r.bg_count = 0;
        r.phase = FetchPhase::TileNoWait;
        r.fetch_x = 0;
        r.win_mode = false;
        r.win_end_pending = false;
        r.first_discard = true;
        r.fetched = 0;
        r.obj_abort = 0;
        r.obj_abort_slot = 0;
        r.obj_lo_at = [0; 10];
        r.obj_hi_at = [0; 10];
        r.penalty_tiles = 0;
        r.sp_fifo = [EMPTY_SPRITE_PIXEL; 8];
        r.win_active = false;
        r.win_stalled = false;
        r.win_aborted = false;
        r.win_predraw_abort = false;
        r.win_predraw_abort_dot = 0;
        r.win_reenable_dot = 0;
        r.win_enable_dot = 0;
        r.wx_write_dot = 0;
        r.scx_write_dot = 0;
        r.hunt_fine = self.eff.scx & 7;
        r.scx_ring = [self.eff.scx; 8];
        r.scx_ring_i = 0;
        r.scy_ring = [self.eff.scy; 8];
        r.win_match_prev = false;
        r.prefill_pos = 0;
        r.wx_match_dot = 0;
        r.wx_match_scx = 0;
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
        // A window-start request carried over from a DMG WX=166 match
        // (see `win_start_pending`): consumed at the next line's mode-3
        // start, which begins the line with the window drawing from the
        // left edge (gambatte M3Start::f0: a pending win_draw_start with
        // the window enabled becomes win_draw_started and increments
        // winYPos; otherwise the request drops). The line runs the
        // normal 12-dot startup whose thrown-away first fetch consumes
        // window column 0 — the on_screen/wxA6_wy00 reference pins the
        // diagonal marker tiles one column left of their map position —
        // and the SCX&7 fine-scroll hunt still applies (gambatte
        // M3Start::f1 discards scx % 8 regardless of the window state).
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

    /// Commit the sprite the fetch loop just picked at slot `i`: charge the
    /// object-fetch base + per-sprite X penalty onto `stall`, mark it fetched
    /// and run the fetch. The identical tail of both the prefill and mid-line
    /// sprite loops.
    fn fetch_picked_sprite(&mut self, i: usize) {
        let s = self.render.sprites[i];
        let base = OBJ_FETCH_DOTS;
        self.render.fetched |= 1 << i;
        let wait = self.sprite_penalty(s.x);
        // The fetch ends when the stall already charged at this position
        // plus its own cost has run out; its planes are read 3 and 1 dots
        // before that (`Ppu::sprite_plane_reads`). A CGB forms each plane's
        // address the dot before its read, and that dot is the one kept
        // (VRAM cannot change in between).
        let end = self.render.mode3_dot + self.render.stall + base + wait;
        let lead = u16::from(self.derived() && self.model.is_cgb());
        self.render.obj_lo_at[i] = end - 3 - lead;
        self.render.obj_hi_at[i] = end - 1 - lead;
        if self.render.stall == 0 {
            // SameBoy's `during_object_fetch`: raised once per position and
            // dropped before each fetch's final dot (display.c:1984, :2033), so
            // it covers the first object fetched at a position for its whole
            // length but the last dot. Only the DMG family aborts a fetch on an
            // LCDC.1 clear inside it (memory.c:1562, `!GB_is_cgb`).
            self.render.obj_abort = (base + wait) as u8;
            self.render.obj_abort_slot = i as u8;
        }
        self.render.stall += base + wait;
    }

    #[expect(clippy::too_many_lines, reason = "the per-dot pixel-transfer sequence")]
    pub(super) fn render_step(&mut self) {
        self.render.mode3_dot += 1;
        if self.render.stall > 0 {
            self.stall_tick();
            return;
        }
        self.render.fetch_run = 0;

        // SCX fine-scroll comparator hunt, dot-rate phase: on hardware the
        // first (thrown away) tile's pixels pop on mode-3 dots 5-12 while
        // the position comparator hunts for SCX&7 (see `hunt_idx`); our
        // pipeline never pushes that tile, so the comparator runs here as
        // a bare counter. A match at dot 5+n fixes the discard schedule
        // at n leading pixels (pixel 0 then ships at dot 13+n, matching
        // `hblank_ly_scx_timing-GS` for stable SCX). A line that *begins*
        // in window mode (DMG WX=166 carryover) still runs the hunt —
        // gambatte M3Start::f1 applies the scx % 8 discard regardless of
        // the window state; mid-line window starts set `hunt_done`.
        if self.render.mode3_dot >= 5 && self.render.prefill_pos < 8 {
            let pos = self.render.prefill_pos;
            if !self.render.hunt_done {
                if self.render.hunt_idx == self.eff.scx & 7 {
                    self.render.hunt_done = true;
                    self.render.discard = pos;
                    self.render.hunt_match_dot = self.dot;
                    self.render.hunt_fine = self.eff.scx & 7;
                } else {
                    self.render.hunt_idx = (self.render.hunt_idx + 1) & 7;
                }
            }
            // OBJ position comparator, prefill phase: sprites with OAM X
            // 0-7 are reached while the thrown-away first tile shifts
            // out — before any pixel pops — and their fetches freeze the
            // pipeline *including the SCX hunt* (gambatte runs
            // LoadSprites from xpos 0 with the M3Start scx discard
            // resuming afterwards). The stall arithmetic is unchanged
            // (mooneye intr_2_mode0_timing_sprites is the frozen
            // oracle). The BG fetcher free-runs through the stall like
            // the mid-line path, sampling eff (m3_scy_change line 0 pins
            // the refetch rows to the SCY written mid-stall) — the
            // 12-dot startup anchor is held by the `pos_dot` push gate
            // in `push_allowed`, not by freezing the fetch.
            self.render.prefill_pos += 1;
            if self.render.prefill_pos == 8
                && !self.render.hunt_done
                && (!self.ds || self.derived() || self.ly >= 1 || self.eff.scx & 7 != 0)
            {
                // The prefill ran out with no comparator match: an SCX write
                // moved `SCX & 7` behind the counter, so the whole first tile
                // shifts out while the hunt carries on through the real pops
                // below. That tile is thrown away like the line's first fetch,
                // so it must not advance the map column either — hold the
                // counter back one tile, or every column on the line reads one
                // too high (gambatte scx_during_m3 `scx_0360c0`/`scx_0761c0`
                // rounds 2-5, whose references keep the pre-write coarse column
                // at pixel 0). The subtraction wraps when the tile has not
                // pushed yet — `push_allowed` shares this dot — which is the
                // same hold: `push_bg_row`'s increment brings the counter back
                // to the index the dropped tile would have taken, and
                // `bg_map_col` masks to 5 bits either way.
                //
                // Double speed carves out ONE case: line 0 with the fine
                // scroll back at 0. The hold is otherwise required there too —
                // `scx_0360c0/_ds_3`'s reference demands an EVEN first column
                // (12/14/../30) and an ODD last (1..11), which only the held
                // indices 0 and 19 produce, and `scx_0761c0/_ds_3` needs it on
                // line 0 itself.
                //
                // The carve-out is `old/offset_3/_ds_1`, and it is a CPU-phase
                // artefact rather than a render law. That ROM drives its kernel
                // purely from STAT (it takes no VBlank interrupt at all), so
                // between the line-144 dispatch and the line-0 one the CPU runs
                // off the end of the kernel's NOP sled. The line-0 dispatch
                // therefore completes mid-instruction — dot 10, where every
                // other line dispatches at dot 6 — which lands the line's `$c0`
                // write 4 dots late (commit 247, read 250) and makes the held
                // last tile column 11 where the reference wants 12..31. No map
                // lead reaches it (swept 0..7, plain and with a pre-output
                // exemption); the rows that break need writes landing closer
                // still to stay visible. Constraint tables in
                // docs/hardware-state/ppu-render.md.
                //
                // Derived clock: no carve-out. Line 0's handler runs two dots
                // after the other lines' there, and with its writes on those
                // dots line 0 holds the column like every line:
                // `scx_0360c0/scx_during_m3_ds_2` (line 0 shows what `_ds_3`
                // shows on the others), `old/offset_3/scx_during_m3_ds_{1,2}`.
                self.render.fetch_x = self.render.fetch_x.wrapping_sub(1);
            }
            if self.obj_fetch_enabled() {
                loop {
                    let mut pick: Option<usize> = None;
                    for i in 0..usize::from(self.render.n_sprites) {
                        if self.render.fetched & (1 << i) != 0 {
                            continue;
                        }
                        let s = self.render.sprites[i];
                        if s.x == pos && pick.is_none() {
                            pick = Some(i);
                        }
                    }
                    let Some(i) = pick else { break };
                    self.fetch_picked_sprite(i);
                }
                if self.render.stall > 0 {
                    self.render.fetch_run = self.render.stall;
                    self.stall_tick();
                    return;
                }
            }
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
        // OBJ position comparator also runs through the 8-pixel prefill,
        // so an X=3 sprite is reached before an X=8 one. That keeps the
        // first-fetched-wins FIFO merge equal to the DMG lower-X-wins rule
        // (Pan Docs "Drawing priority": smaller X = higher priority, OAM
        // order only breaks ties).
        let fine_scrolling = !self.render.win_mode && !self.render.hunt_done;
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
                    if s.x < 8 || s.x >= 168 || s.x - 8 != self.render.lx {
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
            let fine_scx = self.eff.scx & 7;
            let r = &mut self.render;
            let c = ((r.bg_hi >> 7) << 1) | (r.bg_lo >> 7);
            r.bg_lo <<= 1;
            r.bg_hi <<= 1;
            r.bg_count -= 1;
            let attr = r.bg_attr;
            if r.discard > 0 {
                r.discard -= 1;
            } else if !r.hunt_done {
                // Comparator hunt, pop-rate phase: the match was missed
                // during dots 5-12 (an SCX write moved it), so the
                // counter wrapped (-9 -> -16) and keeps hunting through
                // the real pops, each one discarded; a match here leaves
                // the 7 remaining -8..-1 drops (see `hunt_idx`).
                if r.hunt_idx == fine_scx {
                    r.hunt_done = true;
                    r.discard = 7;
                    r.hunt_fine = fine_scx;
                } else {
                    r.hunt_idx = (r.hunt_idx + 1) & 7;
                }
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

// --- Save state (manual serialization; see `crate::state`) ---
impl Sprite {
    pub(super) fn write_state(&self, w: &mut crate::state::Writer) {
        w.u8(self.y);
        w.u8(self.x);
        w.u8(self.tile);
        w.u8(self.flags);
        w.u8(self.idx);
    }
    pub(super) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.y = r.u8()?;
        self.x = r.u8()?;
        self.tile = r.u8()?;
        self.flags = r.u8()?;
        self.idx = r.u8()?;
        Ok(())
    }
}

impl SpritePixel {
    pub(super) fn write_state(&self, w: &mut crate::state::Writer) {
        w.u8(self.color);
        w.u8(self.palette);
        w.bool(self.bg_priority);
        w.u8(self.oam_idx);
    }
    pub(super) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.color = r.u8()?;
        self.palette = r.u8()?;
        self.bg_priority = r.bool()?;
        self.oam_idx = r.u8()?;
        Ok(())
    }
}

impl FetchPhase {
    fn to_u8(self) -> u8 {
        match self {
            FetchPhase::TileNoWait => 0,
            FetchPhase::TileNo => 1,
            FetchPhase::LoWait => 2,
            FetchPhase::Lo => 3,
            FetchPhase::HiWait => 4,
            FetchPhase::Hi => 5,
            FetchPhase::Push => 6,
        }
    }
    fn from_u8(v: u8) -> Result<Self, crate::state::StateError> {
        Ok(match v {
            0 => FetchPhase::TileNoWait,
            1 => FetchPhase::TileNo,
            2 => FetchPhase::LoWait,
            3 => FetchPhase::Lo,
            4 => FetchPhase::HiWait,
            5 => FetchPhase::Hi,
            6 => FetchPhase::Push,
            _ => return Err(crate::state::StateError::Truncated),
        })
    }
}

impl Render {
    pub(super) fn write_state(&self, w: &mut crate::state::Writer) {
        w.bool(self.active);
        w.u8(self.lx);
        w.u8(self.discard);
        w.u16(self.mode3_dot);
        w.u16(self.pos_dot);
        w.u8(self.hunt_idx);
        w.bool(self.hunt_done);
        w.u16(self.hunt_match_dot);
        w.u16(self.stall);
        w.u16(self.fetch_run);
        w.u8(self.bg_lo);
        w.u8(self.bg_hi);
        w.u8(self.bg_attr);
        w.u8(self.bg_count);
        w.u8(self.phase.to_u8());
        w.u8(self.fetch_x);
        w.bool(self.win_mode);
        w.bool(self.win_end_pending);
        w.bool(self.first_discard);
        w.u8(self.t_no);
        w.u8(self.t_attr);
        w.u8(self.t_lo);
        w.u8(self.t_hi);
        w.u8(self.t_lcdc);
        w.u8(self.t_scx);
        w.u8(self.t_scy);
        w.u8(self.sel_glitch_data);
        for s in &self.sprites {
            s.write_state(w);
        }
        w.u8(self.n_sprites);
        w.u16(self.fetched);
        w.u8(self.obj_abort);
        w.u8(self.obj_abort_slot);
        for i in 0..10 {
            w.u16(self.obj_lo_at[i]);
            w.u16(self.obj_hi_at[i]);
            w.u8(self.obj_lo[i]);
        }
        w.u64(self.penalty_tiles);
        for p in &self.sp_fifo {
            p.write_state(w);
        }
        w.bool(self.win_active);
        w.bool(self.win_stalled);
        w.bool(self.win_aborted);
        w.bool(self.win_predraw_abort);
        w.u16(self.win_predraw_abort_dot);
        w.u16(self.win_reenable_dot);
        w.bool(self.win_disabled_line);
        w.u16(self.win_enable_dot);
        w.u16(self.wx_write_dot);
        w.u16(self.scx_write_dot);
        w.bool(self.win_match_prev);
        w.u8(self.prefill_pos);
        w.u16(self.wx_match_dot);
        w.u8(self.wx_match_scx);
        w.u16(self.win_pending_until);
    }
    pub(super) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.active = r.bool()?;
        self.lx = r.u8()?;
        self.discard = r.u8()?;
        self.mode3_dot = r.u16()?;
        self.pos_dot = r.u16()?;
        self.hunt_idx = r.u8()?;
        self.hunt_done = r.bool()?;
        self.hunt_match_dot = r.u16()?;
        self.stall = r.u16()?;
        self.fetch_run = r.u16()?;
        self.bg_lo = r.u8()?;
        self.bg_hi = r.u8()?;
        self.bg_attr = r.u8()?;
        self.bg_count = r.u8()?;
        self.phase = FetchPhase::from_u8(r.u8()?)?;
        self.fetch_x = r.u8()?;
        self.win_mode = r.bool()?;
        self.win_end_pending = r.bool()?;
        self.first_discard = r.bool()?;
        self.t_no = r.u8()?;
        self.t_attr = r.u8()?;
        self.t_lo = r.u8()?;
        self.t_hi = r.u8()?;
        self.t_lcdc = r.u8()?;
        self.t_scx = r.u8()?;
        self.t_scy = r.u8()?;
        self.sel_glitch_data = r.u8()?;
        for s in &mut self.sprites {
            s.read_state(r)?;
        }
        self.n_sprites = r.u8()?;
        self.fetched = r.u16()?;
        self.obj_abort = r.u8()?;
        self.obj_abort_slot = r.u8()?;
        for i in 0..10 {
            self.obj_lo_at[i] = r.u16()?;
            self.obj_hi_at[i] = r.u16()?;
            self.obj_lo[i] = r.u8()?;
        }
        self.penalty_tiles = r.u64()?;
        for p in &mut self.sp_fifo {
            p.read_state(r)?;
        }
        self.win_active = r.bool()?;
        self.win_stalled = r.bool()?;
        self.win_aborted = r.bool()?;
        self.win_predraw_abort = r.bool()?;
        self.win_predraw_abort_dot = r.u16()?;
        self.win_reenable_dot = r.u16()?;
        self.win_disabled_line = r.bool()?;
        self.win_enable_dot = r.u16()?;
        self.wx_write_dot = r.u16()?;
        self.scx_write_dot = r.u16()?;
        self.win_match_prev = r.bool()?;
        self.prefill_pos = r.u8()?;
        self.wx_match_dot = r.u16()?;
        self.wx_match_scx = r.u8()?;
        self.win_pending_until = r.u16()?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
