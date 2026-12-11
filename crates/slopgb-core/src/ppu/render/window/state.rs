// SPDX-License-Identifier: MIT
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
        w.u16(0); // retired slot: the start's mode-3 dot
        w.u16(self.grid as u16);
        w.bool(false); // retired slot: a clear past the first tile load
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
        r.u16()?;
        self.grid = r.u16()? as i16;
        r.bool()?;
        self.wx0_rise = r.read_opt(Reader::u16)?;
        self.set_aside = r.read_opt(|r| {
            let mut bg = Render::new();
            bg.read_state(r, cgb)?;
            Ok(Box::new(bg))
        })?;
        Ok(())
    }
}

/// Bytes the earlier window machine kept in a v1-v40 stream, at four of its
/// five places: the PPU block after `pal_open_dot` (the head), and the render
/// block after `fetch_x`, before `prefill_pos` and after it. The fifth is
/// the [`EARLIER_TAIL`] after `ds`. v38-v40 keep v36-v37's counts; from
/// v38 the pipeline's fields, the prefill position among them, follow the
/// render block as one portion, so the last two places are adjacent.
/// Measured from the recorded fixture of every version (the bytes around
/// each place align with the neighbouring versions' and with the current
/// fields: every version's PPU span ends in the same two tail bytes after
/// `staged_ds` and `ds`) and from the oracle's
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

/// The earlier window bytes after the PPU block's `ds`, in every v1-v40
/// stream: the row counter, then a byte this machine has no use for.
const EARLIER_TAIL: usize = 2;

/// The earlier window bytes after the render block's `fetch_x`.
pub(in crate::ppu) fn render_bytes_after_fetch_x(version: u16) -> usize {
    if version >= 41 {
        0
    } else {
        earlier_layout(version)[1]
    }
}

/// The earlier window bytes before the render block's `prefill_pos`.
pub(in crate::ppu) fn render_bytes_before_prefill(version: u16) -> usize {
    if version >= 41 {
        0
    } else {
        earlier_layout(version)[2]
    }
}

/// The earlier window bytes after the render block's `prefill_pos`.
pub(in crate::ppu) fn render_bytes_after_prefill(version: u16) -> usize {
    if version >= 41 {
        0
    } else {
        earlier_layout(version)[3]
    }
}

/// The earlier window machine's bytes of a v1-v40 render block, read where
/// [`render_bytes_after_fetch_x`], [`render_bytes_before_prefill`] and
/// [`render_bytes_after_prefill`] place them.
pub(in crate::ppu) struct EarlierRender {
    pub(in crate::ppu) after_fetch_x: Vec<u8>,
    pub(in crate::ppu) before_prefill: Vec<u8>,
    pub(in crate::ppu) after_prefill: Vec<u8>,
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
    /// v1-v40 stream it reads the earlier head and returns it for
    /// [`Self::window_from_earlier`]; of a current one, nothing.
    pub(in crate::ppu) fn read_window_state(
        &mut self,
        r: &mut Reader<'_>,
    ) -> Result<Vec<u8>, StateError> {
        if r.version() >= 41 {
            self.window.read_state(r, self.model.is_cgb())?;
            return Ok(Vec::new());
        }
        r.bytes_vec(earlier_layout(r.version())[0])
    }

    /// Of a v1-v40 stream, the earlier tail after `ds`; of a current one,
    /// nothing.
    pub(in crate::ppu) fn read_earlier_window_tail(
        r: &mut Reader<'_>,
    ) -> Result<Vec<u8>, StateError> {
        if r.version() < 41 {
            r.bytes_vec(EARLIER_TAIL)
        } else {
            Ok(Vec::new())
        }
    }

    /// A v1-v40 window, built once the render block is read, from the bytes
    /// `docs/rederivation/ppu-window.md` ("Frozen save-state layouts")
    /// places: the window-Y latch (v14 on: head byte 0; v1-v13: the line's
    /// sampled latch, head byte 0, or the immediate-compare latch `head[7]` that
    /// `skip_retired_stop_fields` appends), the dot that set it (head bytes
    /// 1-2 from v16), the CGB WY / LCDC.5 lag (head byte 3 from v25), the row
    /// counter and the DMG's held WX = 166 request (tail bytes 0 and 1), and
    /// in mode 3 the render block's window flags. The rest starts as an
    /// LCD-on machine's, with the pixel counter and its last sample rebuilt
    /// from the output position.
    pub(in crate::ppu) fn window_from_earlier(
        &mut self,
        version: u16,
        head: &[u8],
        tail: &[u8],
        render: &EarlierRender,
    ) {
        self.window = Window {
            compare_enable: self.lcdc & WIN_EN != 0,
            enable_unread: true,
            ..Window::default()
        };
        let latch = if version >= 14 {
            head.first().is_some_and(|&b| b != 0)
        } else {
            head.first().is_some_and(|&b| b != 0) || head.get(7).is_some_and(|&b| b != 0)
        };
        let w = &mut self.window;
        w.y_latch = latch;
        w.y_latch_line = self.line;
        if version >= 16
            && let &[_, lo, hi, lag] = head
        {
            let dot = u16::from_le_bytes([lo, hi]);
            // v16-v25 keep the dot of whatever line set the latch; past the
            // current dot it was an earlier line's.
            w.y_latch_dot = if version >= 26 || dot <= self.dot {
                dot
            } else {
                0
            };
            if version >= 25 && self.model.is_cgb() {
                // Half-dots left; a count of 0 lands on the next half-dot.
                let left = (lag & 0x3F).max(1);
                if lag & 0x80 != 0 {
                    // A WY write on its way to the compare: the written value
                    // is the pipeline copy's.
                    w.wy_due = Some((self.eff.wy, left));
                } else if lag & 0x40 != 0 {
                    w.enable_due = Some((true, left));
                    w.compare_enable = false;
                }
            }
        }
        if let &[row, carry] = tail {
            w.row = row;
            w.request = carry != 0;
            w.request_before = w.request;
        }
        self.window_counter_from_output();
        if version >= 2 {
            self.window_episode_from_earlier(version, render);
        }
        self.window_carry_from_earlier();
    }

    /// The pixel counter on a loaded mode-3 instant: eight ahead of the
    /// output position once a pixel has left (`H` counts the eight unseen
    /// pixels); before that, the pipeline dots since the fine-scroll walk
    /// locked (`FIRST_SAMPLE_DOT`, one edge a dot); and the sample the last
    /// pixel-clock edge left for the request flip-flop.
    fn window_counter_from_output(&mut self) {
        let r = &self.render;
        if !r.active || !self.fine_scroll_locked() || r.pos_dot <= FIRST_SAMPLE_DOT {
            return;
        }
        let h = if r.lx > 0 {
            r.lx + 8
        } else {
            // The fine scroll as it stands: an older stream's locked value
            // is not always the line's own.
            let locked = FIRST_SAMPLE_DOT - 1 + u16::from(self.eff.scx & 7);
            r.pos_dot.saturating_sub(locked).min(8) as u8
        };
        if h == 0 {
            return;
        }
        let edge = r.stall == 0;
        let tile_end = r.bg_count.is_multiple_of(8);
        // A CGB's comparator output carries LCDC.5 (`Ppu::window_edge`).
        let enable = self.eff.render_lcdc & WIN_EN != 0;
        let latch = self.window_latch_seen() && (!self.model.is_cgb() || enable);
        let wx = self.eff.wx;
        let w = &mut self.window;
        w.h = h;
        if edge {
            w.sample = Some(Sample {
                h: h - 1,
                latch,
                wx,
                tile_end,
            });
        }
    }

    /// v2-v40, mode 3: the window episode the render block records (the
    /// window-fetch flag after `fetch_x`, from v25 the window-end flag after
    /// it, the restart flag second before `prefill_pos`, the WX match's line
    /// dot after it).
    fn window_episode_from_earlier(&mut self, version: u16, render: &EarlierRender) {
        if !self.render.active {
            return;
        }
        let drawing = render.after_fetch_x.first().is_some_and(|&b| b != 0);
        let ending = version >= 25 && render.after_fetch_x.get(1).is_some_and(|&b| b != 0);
        let started = render.before_prefill.get(1).is_some_and(|&b| b != 0);
        let enable = self.eff.render_lcdc & WIN_EN != 0;
        let origin = self.dot.saturating_sub(self.render.mode3_dot);
        let start_dot = match render.after_prefill.as_slice() {
            &[lo, hi, ..] => u16::from_le_bytes([lo, hi]),
            _ => 0,
        };
        let wx = self.eff.wx;
        let fine = self.window_fine();
        let w = &mut self.window;
        w.fetching = drawing;
        w.leaving = ending;
        w.active = drawing && enable && !ending;
        w.started = started;
        if started {
            let start_m3 = start_dot.saturating_sub(origin);
            w.start_lx = wx.saturating_sub(7).min(159);
            w.grid = if wx == 0 {
                7 + i16::from(fine) + i16::from(fine > 0)
            } else {
                7 - i16::from(wx)
            };
            w.restarting = self.render.mode3_dot < start_m3 + RESTART_DOTS;
            if w.restarting {
                // The start's request is held through the restart (no
                // pixel-clock edge resamples it), and no sample is pending.
                w.request = true;
                w.request_before = true;
                w.sample = None;
            }
        }
    }

    /// The DMG's held WX = 166 request outside mode 3: LCDC.5 on, it has set
    /// window mode, from the match in HBlank and again from the line start
    /// (the earlier stream stepped the row where the line's pixel transfer
    /// began, this machine at the line start).
    fn window_carry_from_earlier(&mut self) {
        if self.render.active {
            // In mode 3 the byte is the start's request, held only through
            // the restart (`Self::window_episode_from_earlier`).
            if !self.window.restarting {
                self.window.request = false;
                self.window.request_before = false;
            }
            return;
        }
        if !self.window.request || self.eff.render_lcdc & WIN_EN == 0 {
            return;
        }
        let new_line = !self.render_finished;
        let w = &mut self.window;
        w.active = true;
        if new_line {
            w.row = w.row.wrapping_add(1);
        }
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
