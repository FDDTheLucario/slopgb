// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! SGB `*_TRN` capture-window clock and the SNES-side queues the host drains.
//! A command opens a [`TRN_CAPTURE_DELAY`] window; the capture happens when
//! that machine-clocked window expires (`tick_trn`), one GB frame later.
//! Deliberately *not* the LCD frame boundary: an LCD-off stretch would skip
//! it and silently lose a latched screen.

use super::*;

impl SgbView {
    /// Advance the `*_TRN` capture clock by `cycles` (ticked from the machine
    /// step on SGB models, whatever the GB LCD is doing); an expiring window
    /// captures the screen.
    pub(crate) fn tick_trn(&mut self, cycles: u32) {
        if self.trn_countdown > 0 {
            self.trn_countdown = self.trn_countdown.saturating_sub(cycles);
            if self.trn_countdown == 0 {
                self.run_pending_transfer();
            }
        }
    }

    pub(super) fn take_char_row(&mut self) -> Option<(u8, Box<[u8; 320]>)> {
        self.char_rows.pop_front()
    }

    pub(super) fn take_sound_event(&mut self) -> Option<SgbSound> {
        if self.sound_events.is_empty() {
            None
        } else {
            Some(self.sound_events.remove(0))
        }
    }

    pub(super) fn take_data_snd(&mut self) -> Option<Vec<u8>> {
        if self.data_snd.is_empty() {
            None
        } else {
            Some(self.data_snd.remove(0))
        }
    }

    pub(super) fn sou_trn_data(&self) -> Option<&[u8]> {
        self.sou_trn.as_deref().map(|b| &b[..])
    }

    pub(super) fn obj_data(&self) -> Option<&[u8]> {
        self.obj_data.as_deref().map(|b| &b[..])
    }

    pub(super) fn data_trn_data(&self) -> Option<&[u8]> {
        self.data_trn.as_deref().map(|b| &b[..])
    }

    pub(super) fn data_trn_seq(&self) -> u64 {
        self.data_trn_seq
    }

    pub(super) fn flags(&self) -> crate::SgbFlags {
        crate::SgbFlags {
            atrc_en: self.atrc_en,
            test_en: self.test_en,
            icon_en: self.icon_en,
            pal_pri: self.pal_pri,
            jump: self.jump,
        }
    }
}

impl Ppu {
    /// Advance the SGB `*_TRN` capture window (machine-clocked; see
    /// [`SgbView::tick_trn`]). No-op off SGB.
    pub(crate) fn sgb_tick_trn(&mut self, cycles: u32) {
        if let Some(s) = self.sgb.as_mut() {
            s.tick_trn(cycles);
        }
    }

    /// At a line-8k boundary on SGB, stream the just-completed character
    /// row (the ICD2 `$7800` feed). No-op off SGB — golden-safe.
    pub(crate) fn sgb_stream_char_row(&mut self, line: u8) {
        if line.is_multiple_of(8)
            && (8..=144).contains(&line)
            && let Some(s) = self.sgb.as_mut()
        {
            s.stream_char_row(line / 8 - 1);
        }
    }

    /// Drain one streamed ICD2 character row (`(row 0-17, 320 bytes)`).
    pub(crate) fn sgb_take_char_row(&mut self) -> Option<(u8, Box<[u8; 320]>)> {
        self.sgb.as_mut().and_then(SgbView::take_char_row)
    }

    /// Drain one queued SGB SOUND ($08) effect event. The S-DSP seam:
    /// the host pulls these and feeds them to the sound engine. `None` off SGB
    /// or when the queue is empty. (Pan Docs "SGB Command $08 — SOUND".)
    pub(crate) fn sgb_take_sound_event(&mut self) -> Option<SgbSound> {
        self.sgb.as_mut().and_then(SgbView::take_sound_event)
    }

    /// The most recent SOU_TRN ($09) SPC700 program upload (4096 bytes), or
    /// `None`. S-DSP seam.
    pub(crate) fn sgb_sou_trn_data(&self) -> Option<&[u8]> {
        self.sgb.as_ref().and_then(SgbView::sou_trn_data)
    }

    /// The most recent OBJ_TRN ($18) payload (SGB OBJ palettes/attributes).
    pub(crate) fn sgb_obj_trn_data(&self) -> Option<&[u8]> {
        self.sgb.as_ref().and_then(SgbView::obj_data)
    }

    /// The most recent DATA_TRN ($10) payload destined for SNES RAM.
    pub(crate) fn sgb_data_trn_data(&self) -> Option<&[u8]> {
        self.sgb.as_ref().and_then(SgbView::data_trn_data)
    }

    /// The DATA_TRN capture counter — bumps once per completed capture, so a
    /// consumer can skip re-reading (and re-hashing) an unchanged payload.
    pub(crate) fn sgb_data_trn_seq(&self) -> Option<u64> {
        self.sgb.as_ref().map(SgbView::data_trn_seq)
    }

    /// Drain one queued DATA_SND ($0F) inline SNES-RAM write. SNES-side seam.
    pub(crate) fn sgb_take_data_snd(&mut self) -> Option<Vec<u8>> {
        self.sgb.as_mut().and_then(SgbView::take_data_snd)
    }

    /// The current SGB flag/JUMP state (ATRC_EN/TEST_EN/ICON_EN/PAL_PRI + JUMP
    /// target), or `None` off SGB.
    pub(crate) fn sgb_flags(&self) -> Option<crate::SgbFlags> {
        self.sgb.as_ref().map(SgbView::flags)
    }
}
