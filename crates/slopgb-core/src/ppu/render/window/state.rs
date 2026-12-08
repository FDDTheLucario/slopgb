// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The window machine's portion of the PPU save-state stream.

use super::*;
use crate::state::{Reader, StateError, Writer};

impl Sample {
    fn write_state(&self, w: &mut Writer) {
        w.u8(self.h);
        w.bool(self.latch);
        w.u8(self.wx);
        w.bool(self.tile_end);
    }

    fn read_state(r: &mut Reader<'_>) -> Result<Self, StateError> {
        Ok(Self {
            h: r.u8()?,
            latch: r.bool()?,
            wx: r.u8()?,
            tile_end: r.bool()?,
        })
    }
}

impl Window {
    fn write_state(&self, w: &mut Writer) {
        w.bool(self.y_latch);
        w.u8(self.y_latch_line);
        w.u16(self.y_latch_dot);
        w.bool(self.compare_enable);
        w.write_opt(&self.wy_due, |w, &(v, n)| {
            w.u8(v);
            w.u8(n);
        });
        w.write_opt(&self.enable_due, |w, &(v, n)| {
            w.bool(v);
            w.u8(n);
        });
        w.bool(self.enable_unread);
        w.bool(self.request);
        w.bool(self.request_before);
        w.write_opt(&self.sample, |w, s| s.write_state(w));
        w.bool(self.active);
        w.bool(self.fetching);
        w.bool(self.leaving);
        w.bool(self.enable);
        w.u16(self.enable_dot);
        w.bool(self.enable_before);
        w.u8(self.row);
        w.u8(self.h);
        w.u8(self.h_hold);
        w.write_opt(&self.pre_pop, |w, &(dot, count)| {
            w.u16(dot);
            w.u8(count);
        });
        w.bool(self.started);
        w.bool(self.restarting);
        w.u8(self.start_lx);
        w.u16(self.start_m3);
        w.u16(self.grid as u16);
        w.bool(self.cut_after_load);
        w.write_opt(&self.wx0_rise, |w, &v| w.u16(v));
        w.write_opt(&self.set_aside, |w, r| r.write_state(w));
    }

    fn read_state(&mut self, r: &mut Reader<'_>, cgb: bool) -> Result<(), StateError> {
        self.y_latch = r.bool()?;
        self.y_latch_line = r.u8()?;
        self.y_latch_dot = r.u16()?;
        self.compare_enable = r.bool()?;
        self.wy_due = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.enable_due = r.read_opt(|r| Ok((r.bool()?, r.u8()?)))?;
        self.enable_unread = r.bool()?;
        self.request = r.bool()?;
        self.request_before = r.bool()?;
        self.sample = r.read_opt(Sample::read_state)?;
        self.active = r.bool()?;
        self.fetching = r.bool()?;
        self.leaving = r.bool()?;
        self.enable = r.bool()?;
        self.enable_dot = r.u16()?;
        self.enable_before = r.bool()?;
        self.row = r.u8()?;
        self.h = r.u8()?;
        self.h_hold = r.u8()?;
        self.pre_pop = r.read_opt(|r| Ok((r.u16()?, r.u8()?)))?;
        self.started = r.bool()?;
        self.restarting = r.bool()?;
        self.start_lx = r.u8()?;
        self.start_m3 = r.u16()?;
        self.grid = r.u16()? as i16;
        self.cut_after_load = r.bool()?;
        self.wx0_rise = r.read_opt(Reader::u16)?;
        self.set_aside = r.read_opt(|r| {
            let mut bg = Render::new();
            bg.read_state(r, cgb)?;
            Ok(Box::new(bg))
        })?;
        Ok(())
    }
}

/// Bytes the earlier window machine kept in a v1-v37 stream, at four of its
/// five places: the PPU block after `pal_open_dot` (the head), and the render
/// block after `fetch_x`, before `prefill_pos` and after it. The fifth is
/// the [`EARLIER_TAIL`] after `ds`. Measured from the recorded fixture of
/// every version (the bytes around each place align with the neighbouring
/// versions' and with the current fields: every version's PPU span ends in
/// the same two tail bytes after `staged_ds` and `ds`) and from the oracle's
/// v36 states, whose `ds` byte follows the four head bytes and is set
/// exactly when the CPU runs at double speed; v37 changed only the
/// interconnect's OAM DMA portion. v1's four render bytes after `fetch_x`'s
/// one sit before `prefill_pos` (its fixture holds 0 on both sides and
/// cannot place them).
fn earlier_layout(version: u16) -> [usize; 4] {
    match version {
        1 => [3, 1, 4, 0],
        2..=13 => [7, 1, 15, 3],
        14 => [2, 1, 15, 5],
        15 => [2, 1, 16, 5],
        16..=24 => [4, 1, 16, 5],
        25..=35 => [4, 2, 16, 5],
        _ => [4, 2, 12, 4],
    }
}

/// The earlier window bytes after the PPU block's `ds`, in every v1-v37
/// stream: the row counter, then a byte this machine has no use for.
const EARLIER_TAIL: usize = 2;

/// The earlier window bytes after the render block's `fetch_x`.
pub(in crate::ppu) fn render_bytes_after_fetch_x(version: u16) -> usize {
    if version >= 38 {
        0
    } else {
        earlier_layout(version)[1]
    }
}

/// The earlier window bytes before the render block's `prefill_pos`.
pub(in crate::ppu) fn render_bytes_before_prefill(version: u16) -> usize {
    if version >= 38 {
        0
    } else {
        earlier_layout(version)[2]
    }
}

/// The earlier window bytes after the render block's `prefill_pos`.
pub(in crate::ppu) fn render_bytes_after_prefill(version: u16) -> usize {
    if version >= 38 {
        0
    } else {
        earlier_layout(version)[3]
    }
}

impl Ppu {
    /// The window machine's portion of the PPU save-state stream. Written
    /// after `pal_open_dot` and before `ds`; it carries every window-owned
    /// field the PPU and the pixel pipeline hold, so `Render`'s own block
    /// has none.
    pub(in crate::ppu) fn write_window_state(&self, w: &mut Writer) {
        self.window.write_state(w);
    }

    /// Reads what [`Self::write_window_state`] wrote, at the same position
    /// (after `pal_open_dot`, before the retired STOP fields and `ds`). Of a
    /// v1-v37 stream it reads the earlier head and returns it for
    /// [`Self::read_earlier_window_tail`]; of a current one, nothing.
    pub(in crate::ppu) fn read_window_state(
        &mut self,
        r: &mut Reader<'_>,
    ) -> Result<Vec<u8>, StateError> {
        if r.version() >= 38 {
            self.window.read_state(r, self.model.is_cgb())?;
            return Ok(Vec::new());
        }
        r.bytes_vec(earlier_layout(r.version())[0])
    }

    /// Of a v1-v37 stream, reads the earlier tail after `ds` and builds the
    /// window from it and `head` ([`Self::read_window_state`]'s bytes).
    pub(in crate::ppu) fn read_earlier_window_tail(
        &mut self,
        r: &mut Reader<'_>,
        head: &[u8],
    ) -> Result<(), StateError> {
        if r.version() < 38 {
            let tail = r.bytes_vec(EARLIER_TAIL)?;
            self.window_from_earlier(r.version(), head, &tail);
        }
        Ok(())
    }

    /// A v1-v37 window: v36 and v37 hold the window-Y latch and the dot that
    /// set it (head bytes 0 and 1-2 of four) and the row counter (tail byte
    /// 0), which carry over; the rest starts as an LCD-on machine's.
    fn window_from_earlier(&mut self, version: u16, head: &[u8], tail: &[u8]) {
        let mut w = Window {
            compare_enable: self.lcdc & WIN_EN != 0,
            enable_unread: true,
            ..Window::default()
        };
        if version >= 36
            && let (&[latch, dot_lo, dot_hi, _], &[row, _]) = (head, tail)
        {
            w.y_latch = latch != 0;
            w.y_latch_line = self.line;
            w.y_latch_dot = u16::from_le_bytes([dot_lo, dot_hi]);
            w.row = row;
        }
        self.window = w;
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
