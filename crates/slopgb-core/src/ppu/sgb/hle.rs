// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The SGB command handling, `*_TRN` capture routing and border composite,
//! being re-derived (docs/rederivation/sgb-hle.md). Only the entry points
//! the rest of the emulator calls remain; each says when it is called and
//! what the caller does with the answer.

use super::*;

/// The state the SGB commands drive. Defined by the rederivation.
#[derive(Clone, Default)]
pub(super) struct SgbHle {}

impl SgbView {
    /// One completed command other than MLT_REQ, `cmd[0]` its header byte
    /// and `cmd` every byte of all its packets. Called by `Ppu::sgb_command`
    /// from the P1 write that completed it; a command that latches a `*_TRN`
    /// capture opens the window by setting `trn_countdown` to
    /// [`TRN_CAPTURE_DELAY`].
    pub(in crate::ppu) fn sgb_command(&mut self, _cmd: &[u8]) {
        todo!("rederive: sgb-hle")
    }

    /// Whether the presented frame is held: the caller (`Ppu::start_line`
    /// at line 144) skips swapping the rendered frame in.
    pub(in crate::ppu) fn holds_frame(&self) -> bool {
        todo!("rederive: sgb-hle")
    }

    /// The XRGB8888 fill the caller paints over the presented frame at line
    /// 144, or `None` for no fill.
    pub(in crate::ppu) fn mask_fill(&self) -> Option<u32> {
        todo!("rederive: sgb-hle")
    }

    /// The 2-bit shade of the pixel just rendered at framebuffer index `idx`
    /// (`ly*160 + lx`). Called per pixel from the DMG render path on SGB.
    pub(in crate::ppu) fn record_shade(&mut self, _idx: usize, _shade: u8) {
        todo!("rederive: sgb-hle")
    }

    /// The XRGB8888 colour of a 2-bit DMG `shade` at screen position
    /// (`lx`, `ly`). Called per pixel from `Ppu::dmg_shade` unless "disable
    /// SGB colors" is set.
    pub(in crate::ppu) fn shade_color(&self, _lx: u8, _ly: u8, _shade: usize) -> u32 {
        todo!("rederive: sgb-hle")
    }

    /// The `*_TRN` capture window opened by a command has expired
    /// (`trn_countdown` reached 0), or a later command superseded an
    /// unexpired one: capture the screen from the recorded shades and route
    /// it to its destination. Called by `tick_trn`; nothing is pending ->
    /// no-op. A border-changing capture sets `fade_pending`; a DATA_TRN
    /// capture bumps `data_trn_seq`.
    pub(in crate::ppu) fn run_pending_transfer(&mut self) {
        todo!("rederive: sgb-hle")
    }

    /// A line-8k boundary on SGB completed character row `band` (0-17):
    /// append its 20 tiles to `char_rows`. Called by `Ppu::sgb_stream_char_row`.
    pub(in crate::ppu) fn stream_char_row(&mut self, _band: u8) {
        todo!("rederive: sgb-hle")
    }

    /// Recompose `border_fb` from the presented frame `front`: the game's
    /// border once it has uploaded one, else the built-in default
    /// ([`Self::default_composite`] with `Some(front)`). Called by
    /// `Ppu::sgb_composite_border` at each frame boundary and after a state
    /// load.
    pub(in crate::ppu) fn compose_border(&mut self, _front: &[u32; SCREEN_PIXELS]) {
        todo!("rederive: sgb-hle")
    }

    /// The game-uploaded border data, or `None` if none has landed. Called
    /// by `Ppu::sgb_border_snapshot` ("GBC + initial SGB border" mode).
    pub(in crate::ppu) fn border_snapshot(&self) -> Option<BorderSnapshot> {
        todo!("rederive: sgb-hle")
    }

    /// Install a previously snapshotted border as the game's border. Called
    /// by `Ppu::sgb_restore_border`.
    pub(in crate::ppu) fn restore_border(
        &mut self,
        _tiles: Box<[u8; 8192]>,
        _raw: Box<[u8; 2176]>,
    ) {
        todo!("rederive: sgb-hle")
    }

    /// Install a border taken from a user-supplied BIOS: two 4096-byte tile
    /// banks (the second may be empty) and a 2176-byte map-and-palette
    /// payload, in the formats of [`BorderSnapshot`]. Returns whether it was
    /// accepted (a mis-sized payload is not). Called by
    /// `Ppu::sgb_install_border`.
    pub(in crate::ppu) fn install_border(
        &mut self,
        _chr0: &[u8],
        _chr1: &[u8],
        _pct: &[u8],
    ) -> bool {
        todo!("rederive: sgb-hle")
    }

    /// Install a BIOS-supplied title-to-palette table entry for the cart
    /// `title` (the header bytes `0x134..0x143`). Called by
    /// `Ppu::sgb_apply_bios_palette`; an empty table changes nothing.
    pub(in crate::ppu) fn apply_title_palette(&mut self, _title: &[u8], _table: &[[u16; 4]]) {
        todo!("rederive: sgb-hle")
    }

    /// The view's portion of the PPU save-state stream: it follows the
    /// `bool` that says an SGB view exists and ends the PPU's portion, after
    /// the DMG palette. It carries the command-driven state and the
    /// SNES-side queues and seams; the border surface and the fade are not
    /// saved (a loaded state has a settled border, `fade == 0`, and
    /// `Ppu::sgb_composite_border` rebuilds the surface).
    pub(in crate::ppu) fn write_view_state(&self, _w: &mut crate::state::Writer) {
        todo!("rederive: sgb-hle state")
    }

    /// Reads what [`Self::write_view_state`] writes, for every stream
    /// version that loads (the view exists from version 4).
    pub(in crate::ppu) fn read_view_state(
        &mut self,
        _r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        todo!("rederive: sgb-hle state")
    }
}
