// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The pipeline's save state: its own portion of the render block (v38 on)
//! and the fields an older stream held inside the block.

use super::*;
use crate::state::{Reader, StateError, Writer};

impl Render {
    /// The pipeline's portion of the render save-state block, after the
    /// window fields (the last written by [`Render::write_state`]) and
    /// before the next member of the PPU stream, `Ppu::write_state`'s
    /// closing section. It carries the three placeholder types' state and
    /// no field of any other struct.
    pub(in crate::ppu::render) fn write_pipeline_state(&self, w: &mut Writer) {
        let s = &self.scroll;
        w.u8(s.compares);
        w.bool(s.locked);
        w.u8(s.value);
        w.u16(s.lock_dot);
        w.u16(s.lock_count);
        w.u16(s.dot_count);
        w.u8(s.dot_lx);
        let f = &self.sampling;
        w.u8(f.map_lcdc);
        w.u8(f.data_lcdc);
        w.u8(f.scx);
        w.u8(f.scy);
        w.u16(f.h);
        for &(x, y) in &f.back {
            w.u8(x);
            w.u8(y);
        }
        let o = &self.objects;
        w.u16(o.elapsed);
        w.bytes(&o.slots);
        for &e in &o.ends {
            w.u16(e);
        }
        w.u8(o.len);
        w.u8(o.lo);
    }

    /// Reads what [`Self::write_pipeline_state`] writes, for every stream
    /// version that loads. `cgb`: the machine is a CGB model.
    pub(in crate::ppu::render) fn read_pipeline_state(
        &mut self,
        r: &mut Reader<'_>,
        _cgb: bool,
    ) -> Result<(), StateError> {
        let s = &mut self.scroll;
        s.compares = r.u8()?;
        s.locked = r.bool()?;
        s.value = r.u8()?;
        s.lock_dot = r.u16()?;
        s.lock_count = r.u16()?;
        s.dot_count = r.u16()?;
        s.dot_lx = r.u8()?;
        let f = &mut self.sampling;
        f.map_lcdc = r.u8()?;
        f.data_lcdc = r.u8()?;
        f.scx = r.u8()?;
        f.scy = r.u8()?;
        f.h = r.u16()?;
        for b in &mut f.back {
            *b = (r.u8()?, r.u8()?);
        }
        let o = &mut self.objects;
        o.elapsed = r.u16()?;
        r.bytes_into(&mut o.slots)?;
        // A slot indexes the ten-entry store: a crafted stream must not
        // reach past it.
        for slot in &mut o.slots {
            *slot = (*slot).min(9);
        }
        for e in &mut o.ends {
            *e = r.u16()?;
        }
        o.len = r.u8()?.min(10);
        o.lo = r.u8()?;
        Ok(())
    }
}

/// The places in the render block where the pipeline's fields sat up to v37
/// (`Render::read_state`).
#[derive(Clone, Copy)]
pub(in crate::ppu::render) enum InterleavedPart {
    /// After `pos_dot`: the fine scroll.
    FineScroll,
    /// After `t_hi`: a CGB fetch step's latched LCDC, SCX and SCY.
    Sampling,
    /// After `fetched`: the object fetch's abort window and each store
    /// slot's plane dots and low plane.
    Objects,
    /// Before `wx_match_dot`: one byte, dropped.
    Window,
}

impl Render {
    /// Reads one part of an older stream's pipeline fields
    /// ([`InterleavedPart`]) into this module's state; what the older
    /// streams lack is derived once the PPU is loaded
    /// ([`Ppu::pipeline_state_from_interleaved`]).
    pub(in crate::ppu::render) fn read_interleaved_pipeline_state(
        &mut self,
        r: &mut Reader<'_>,
        part: InterleavedPart,
        cgb: bool,
    ) -> Result<(), StateError> {
        let v = r.version();
        match part {
            InterleavedPart::FineScroll => {
                let value = r.u8()? & 7;
                let locked = r.bool()?;
                let lock_dot = if v >= 2 { r.u16()? } else { 0 };
                self.scroll = FineScroll {
                    value,
                    locked,
                    lock_dot,
                    ..FineScroll::default()
                };
            }
            InterleavedPart::Sampling if v >= 23 => {
                let (lcdc, scx, scy) = (r.u8()?, r.u8()?, r.u8()?);
                if cgb {
                    let f = &mut self.sampling;
                    (f.map_lcdc, f.data_lcdc, f.scx, f.scy) = (lcdc, lcdc, scx, scy);
                }
            }
            InterleavedPart::Objects => {
                if v >= 12 {
                    r.skip(2)?; // the abort window: the queue below says it
                }
                if v >= 21 {
                    self.read_interleaved_objects(r, cgb)?;
                }
            }
            InterleavedPart::Window => r.skip(1)?,
            _ => {}
        }
        Ok(())
    }

    /// Each store slot's plane dots (on the mode-3 dot count; 0 once read)
    /// and low plane, up to v37: the objects whose high plane is still to
    /// be read form the fetch queue, counted from the next dot. Up to v30 a
    /// CGB's dots were the read dots, one after the address dots.
    fn read_interleaved_objects(
        &mut self,
        r: &mut Reader<'_>,
        cgb: bool,
    ) -> Result<(), StateError> {
        let v = r.version();
        let mut pending: Vec<(u16, u8, u8)> = Vec::new();
        for slot in 0..10u8 {
            let _lo_dot = r.u16()?;
            let hi_dot = r.u16()?;
            let lo = r.u8()?;
            let hi_dot = hi_dot.saturating_sub(u16::from(cgb && v <= 30));
            if hi_dot > self.mode3_dot {
                pending.push((hi_dot, slot, lo));
            }
        }
        pending.sort_unstable();
        let o = &mut self.objects;
        *o = ObjectFetch::default();
        for &(hi_dot, slot, lo) in &pending {
            let n = usize::from(o.len);
            o.slots[n] = slot;
            o.ends[n] = hi_dot - self.mode3_dot + u16::from(cgb);
            if n == 0 {
                o.lo = lo;
            }
            o.len += 1;
        }
        Ok(())
    }
}

impl Ppu {
    /// After an older stream's render block: what its pipeline fields did
    /// not hold, as the line would have it with no stall and no SCX write
    /// since the comparator's first compare.
    pub(in crate::ppu) fn pipeline_state_from_interleaved(&mut self) {
        let (dot, scx, scy) = (self.dot, self.eff.scx, self.eff.scy);
        let r = &mut self.render;
        let fs = &mut r.scroll;
        fs.dot_lx = r.lx;
        fs.dot_count = r
            .pos_dot
            .saturating_add(u16::from(r.stall > 0 && r.lx == 0));
        if fs.locked {
            fs.lock_count = r.pos_dot.saturating_sub(dot.saturating_sub(fs.lock_dot));
        } else {
            fs.compares = r.mode3_dot.saturating_sub(HUNT_FIRST_DOT - 1).min(255) as u8;
        }
        r.sampling.back = [(scx, scy); 3];
        self.render.sampling.h = self.x_counter();
    }
}
