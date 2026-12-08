// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Super Game Boy presentation layer: the SNES-side colorization of the DMG
//! output and the 256x224 border surface, driven by SGB command packets. A
//! submodule of [`Ppu`] (a second `impl` block via `use super::*`).
//!
//! The command handling, the `*_TRN` screen capture routing and the border
//! composite are `hle.rs` (docs/rederivation/sgb-hle.md, Specification).
//! Here are the view's frame, the `*_TRN` capture-window clock and the
//! SNES-side queues (`transfer.rs`), the boot fade (`fade.rs`) and the
//! built-in default border (`defaults.rs`).
//!
//! Golden-safe by construction: [`Ppu::sgb`] is `Some` only on
//! `Model::Sgb`/`Sgb2` (and a border-only view on a CGB machine that asks
//! for one), so `Dmg`/`Cgb` output is byte-identical.

use super::*;
use crate::{SCREEN_H, SCREEN_W, SgbSound};

mod defaults;
mod fade;
mod hle;
mod transfer;

use hle::SgbHle;

/// 256x224 SNES border surface dimensions (32x28 tiles of 8x8).
pub(super) const BORDER_W: usize = crate::SGB_BORDER_W;
pub(super) const BORDER_H: usize = crate::SGB_BORDER_H;
pub(super) const BORDER_PIXELS: usize = BORDER_W * BORDER_H;
/// The GB screen inset origin in the border surface: tile (6,5) -> px (48,40).
pub(super) const INSET_X: usize = 48;
pub(super) const INSET_Y: usize = 40;

/// `*_TRN` capture-window length: the capture happens on the SNES side
/// during the frame after the command (Pan Docs "SGB Functions - VRAM
/// Transfer" wants the screen visible then), so one GB frame of cycles.
pub(super) const TRN_CAPTURE_DELAY: u32 = 70_224;

/// Border boot-intro / cross-fade length, in frames (~0.4 s at 60 Hz). The
/// power-on default border fades up from black; a later border change
/// cross-fades from the previous one. Purely presentational.
const FADE_LEN: u16 = 24;

/// A captured SGB border's raw data: CHR_TRN tiles (256x32 B) + PCT_TRN
/// tilemap/palettes (2176 B). See [`SgbView::border_snapshot`].
pub(crate) type BorderSnapshot = (Box<[u8; 8192]>, Box<[u8; 2176]>);

/// The SNES-side presentation state an SGB applies over the DMG picture.
///
/// Big buffers are boxed so `Option<SgbView>` (inline in [`Ppu`]) stays small
/// on the non-SGB models that never allocate one.
#[derive(Clone)]
pub(super) struct SgbView {
    /// The state the SGB commands drive.
    hle: SgbHle,
    /// Cycles left in the open `*_TRN` capture window (0 = no window). Runs
    /// on the machine clock, the SNES side's capture timing, so a GB
    /// LCD-off stretch never stalls it. A command that latches a transfer
    /// opens the window with [`TRN_CAPTURE_DELAY`].
    trn_countdown: u32,

    /// Recomposited 256x224 border surface (GB screen inset + border art).
    /// Derived state (rebuilt each frame boundary), so not serialized.
    border_fb: Box<[u32; BORDER_PIXELS]>,

    /// Boot-intro / cross-fade state (presentational). `fade` = frames left
    /// in the current transition (0 = settled); `fade_from` = the surface
    /// being blended *from*; `fade_pending` = a CHR_TRN or PCT_TRN capture
    /// (`run_pending_transfer`) or a BIOS border install landed since the
    /// last frame boundary and a new fade must start.
    fade: u16,
    fade_from: Box<[u32; BORDER_PIXELS]>,
    fade_pending: bool,

    // --- SNES-side seams: stored, exposed read-only for the host to drain ---
    /// OBJ_TRN ($18) captured payload (SGB OBJ palettes/attributes).
    obj_data: Option<Box<[u8; 4096]>>,
    /// SOU_TRN ($09) captured SPC700 program.
    sou_trn: Option<Box<[u8; 4096]>>,
    /// DATA_TRN ($10) captured payload destined for SNES RAM.
    data_trn: Option<Box<[u8; 4096]>>,
    /// Bumps once per completed DATA_TRN capture: the cheap change signal
    /// consumers poll instead of hashing the 4 KB payload every call.
    data_trn_seq: u64,
    /// ICD2 character-row stream: each completed 8-line band of the
    /// rendered screen as 20 GB 2bpp tiles (320 bytes, fullsnes "SGB Port
    /// 7800h"), awaiting the coprocessor's drain. Bounded, oldest dropped.
    char_rows: std::collections::VecDeque<(u8, Box<[u8; 320]>)>,
    /// DATA_SND ($0F) inline packets written to SNES RAM (drained by the host).
    data_snd: Vec<Vec<u8>>,
    /// SOUND ($08) effect events (drained by the host).
    sound_events: Vec<SgbSound>,

    /// ATRC_EN ($0C) / TEST_EN ($0D) / ICON_EN ($0E) / PAL_PRI ($19) flags.
    atrc_en: bool,
    test_en: bool,
    icon_en: bool,
    pal_pri: bool,
    /// JUMP ($12) SNES target (24-bit PC), latched for the 65C816 consumer.
    jump: Option<u32>,
}

fn boxed_u32<const N: usize>(fill: u32) -> Box<[u32; N]> {
    vec![fill; N]
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!())
}

impl SgbView {
    pub(super) fn new() -> Self {
        let mut v = Self {
            hle: SgbHle::default(),
            trn_countdown: 0,
            border_fb: boxed_u32(0),
            // Boot intro: the default border fades up from black.
            fade: FADE_LEN,
            fade_from: boxed_u32(0),
            fade_pending: false,
            obj_data: None,
            sou_trn: None,
            data_trn: None,
            data_trn_seq: 0,
            char_rows: std::collections::VecDeque::new(),
            data_snd: Vec::new(),
            sound_events: Vec::new(),
            atrc_en: false,
            test_en: false,
            icon_en: false,
            pal_pri: false,
            jump: None,
        };
        // Seed the default border so `sgb_border()` is valid before the first
        // frame renders (power-on shows the built-in border).
        v.default_composite(None);
        v
    }

    /// The presented border surface. An SGB always has one: the ROM's border
    /// once it has uploaded one, else the built-in default.
    pub(super) fn border_fb(&self) -> Option<&[u32; BORDER_PIXELS]> {
        Some(&*self.border_fb)
    }
}

impl Ppu {
    /// Apply a completed SGB command forwarded from the P1 write site. A no-op
    /// on non-SGB models (`self.sgb` is `None`), so it can be called
    /// unconditionally.
    pub(crate) fn sgb_command(&mut self, cmd: &[u8]) {
        if let Some(sgb) = self.sgb.as_mut() {
            sgb.sgb_command(cmd);
        }
    }

    /// Map a 2-bit DMG `shade` (0-3, already through BGP/OBP) to an XRGB8888
    /// color: through the SGB view when one is present, else straight
    /// through [`Self::dmg_palette`] (byte-identical on every non-SGB model).
    pub(super) fn dmg_shade(&self, lx: u8, shade: usize) -> u32 {
        match &self.sgb {
            // "disable SGB colors" (default off) drops through to the plain
            // DMG palette.
            Some(s) if !self.sgb_mono => s.shade_color(lx, self.ly, shade),
            _ => self.dmg_palette[shade],
        }
    }

    /// Record a rendered pixel's 2-bit shade for the SGB screen-capture
    /// transfers. No-op off SGB. `idx` = `ly*160 + lx`.
    pub(super) fn record_sgb_shade(&mut self, idx: usize, shade: u8) {
        if let Some(s) = self.sgb.as_mut() {
            s.record_shade(idx, shade);
        }
    }

    /// SGB frame-boundary work (called from [`Self::start_line`] at line 144):
    /// start a pending cross-fade, recomposite the border and advance the
    /// fade. A no-op off SGB, so the whole call is inert on DMG/CGB.
    pub(super) fn sgb_frame_boundary(&mut self) {
        if let Some(s) = self.sgb.as_mut()
            && std::mem::take(&mut s.fade_pending)
        {
            // Snapshot the current (pre-recomposite) surface as the
            // cross-fade source before the composite overwrites it.
            s.fade_from.copy_from_slice(&s.border_fb[..]);
            s.fade = FADE_LEN;
        }
        self.sgb_composite_border();
        if let Some(s) = self.sgb.as_mut() {
            s.apply_fade();
        }
    }

    /// Recomposite the SGB border surface from the just-presented `front`
    /// frame. A no-op with no `SgbView` attached. Called at the frame
    /// boundary and after a save-state load.
    pub(in crate::ppu) fn sgb_composite_border(&mut self) {
        let front = &self.front;
        if let Some(s) = self.sgb.as_mut() {
            s.compose_border(front);
        }
    }

    /// The 256x224 SNES border surface with the GB screen composited as a
    /// 160x144 inset. `Some` for any attached `SgbView`, `None` with no view.
    /// The frontend renders this in place of the bare 160x144 frame.
    pub(crate) fn sgb_border(&self) -> Option<&[u32; BORDER_PIXELS]> {
        self.sgb.as_ref().and_then(SgbView::border_fb)
    }

    /// The view's save-state portion (`SgbView::write_view_state`), or
    /// `None` off SGB. Read-only.
    pub(crate) fn sgb_view_state(&self) -> Option<Vec<u8>> {
        self.sgb.as_ref().map(|s| {
            let mut w = crate::state::Writer::new();
            s.write_view_state(&mut w);
            w.into_vec()
        })
    }

    /// Attach a border-only [`SgbView`] to a non-SGB machine, showing the
    /// built-in default SGB border: the "GBC + initial SGB border" fallback.
    /// On a CGB machine the inner screen keeps rendering GBC color, so only
    /// the border comes from SGB. Idempotent.
    pub(crate) fn enable_sgb_border(&mut self) {
        if self.sgb.is_none() {
            self.sgb = Some(SgbView::new());
        }
    }

    /// Snapshot the game-uploaded SGB border, if one has landed. `None` off
    /// SGB or before the game has uploaded one.
    pub(crate) fn sgb_border_snapshot(&self) -> Option<BorderSnapshot> {
        self.sgb.as_ref().and_then(SgbView::border_snapshot)
    }

    /// Install a snapshotted border into this PPU's view (creating a
    /// border-only view if absent), so the border shows while the machine
    /// renders in its native (CGB) mode.
    pub(crate) fn sgb_restore_border(&mut self, tiles: Box<[u8; 8192]>, raw: Box<[u8; 2176]>) {
        self.enable_sgb_border();
        if let Some(s) = self.sgb.as_mut() {
            s.restore_border(tiles, raw);
        }
    }

    /// Install a border extracted from a user-supplied SGB BIOS in place of
    /// the command path. A no-op off SGB; returns whether it was installed.
    /// Frontend seam via `GameBoy::load_sgb_bios`.
    pub(crate) fn sgb_install_border(&mut self, chr0: &[u8], chr1: &[u8], pct: &[u8]) -> bool {
        self.sgb
            .as_mut()
            .is_some_and(|s| s.install_border(chr0, chr1, pct))
    }

    /// Apply a BIOS-extracted title-to-palette table for a non-SGB-aware
    /// cart. A no-op off SGB or on an empty table. Frontend seam via
    /// `GameBoy::load_sgb_bios`.
    pub(crate) fn sgb_apply_bios_palette(&mut self, title: &[u8], table: &[[u16; 4]]) {
        if let Some(s) = self.sgb.as_mut() {
            s.apply_title_palette(title, table);
        }
    }
}

#[cfg(test)]
#[path = "sgb_tests.rs"]
mod tests;
