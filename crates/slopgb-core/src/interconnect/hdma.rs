// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! CGB VRAM DMA (FF51-FF55: HBlank and general-purpose), built from
//! docs/rederivation/vram-dma.md §Specification. An HBlank block is requested
//! on a rising edge of "an HBlank transfer is active" AND the HBlank level,
//! taken at each M-cycle's sample while the CPU clock runs; a general-purpose
//! transfer is requested by its FF55 write. The CPU serves a request right
//! after an opcode fetch (`Bus::run_dma`): each block steals 8 M-cycles in
//! single speed and 16 in double, and the service ends with one more M-cycle
//! without the bus. A block writes VRAM through `Ppu::vram_write_raw`; each
//! M-cycle it steals hands the bytes it moved to
//! `Interconnect::oam_dma_bus_capture`, which a running OAM DMA latches. The
//! HALT and STOP request rules are open (§Open: HALT and STOP).

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The VRAM DMA request that the CPU's next service takes (its save-state
/// byte is the discriminant).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub(super) enum Request {
    #[default]
    None = 0,
    /// One block of the HBlank transfer.
    Block = 1,
    /// A general-purpose transfer: `len + 1` blocks back to back.
    General = 2,
}

impl Request {
    fn from_u8(byte: u8) -> Result<Self, StateError> {
        match byte {
            0 => Ok(Self::None),
            1 => Ok(Self::Block),
            2 => Ok(Self::General),
            _ => Err(StateError::Truncated),
        }
    }
}

/// The CGB VRAM DMA engine's state: the address and length counters, the
/// HBlank transfer's arming, the level it watches and the request it latched.
#[derive(Clone)]
pub(super) struct VramDma {
    /// Source address counter: FF51 loads bits 15-8, FF52 bits 7-4.
    pub(super) src: u16,
    /// Destination address counter, all 16 bits: FF53 loads bits 15-8, FF54
    /// bits 7-4; VRAM takes the low 13.
    pub(super) dst: u16,
    /// FF55 bits 6-0: the blocks left, less one.
    pub(super) len: u8,
    /// FF55 bit 7: no transfer running.
    pub(super) stopped: bool,
    /// An HBlank transfer is active.
    pub(super) hblank: bool,
    /// The HBlank level at the last M-cycle's sample.
    pub(super) level: bool,
    /// The edge latch: `hblank AND level` as last taken.
    pub(super) seen: bool,
    /// The latched request.
    pub(super) request: Request,
    /// The CPU's interrupt dispatch is pushing PC.
    pub(super) dispatching: bool,
    /// A block's byte-copy M-cycle is being ticked.
    pub(super) has_bus: bool,
}

impl Default for VramDma {
    fn default() -> Self {
        Self {
            src: 0,
            dst: 0,
            len: 0x7F,
            stopped: true,
            hblank: false,
            level: true,
            seen: false,
            request: Request::None,
            dispatching: false,
            has_bus: false,
        }
    }
}

impl Interconnect {
    /// Service any flagged VRAM-DMA request: the block stalls the CPU
    /// between two of its M-cycles. Called by `Bus::run_dma`, which the CPU
    /// calls after every opcode fetch and at the halt wake (after
    /// [`Self::vram_dma_unhalt`], before any dispatch). Takes no time itself;
    /// the stolen M-cycles are `tick_machine` calls made inside. Copies each
    /// stolen M-cycle's bytes into VRAM and, after that M-cycle's
    /// `tick_machine`, hands its (source address, byte) pairs in order to
    /// [`Self::oam_dma_bus_capture`], which a running OAM DMA latches.
    /// Does nothing while the CPU's interrupt dispatch is in progress
    /// ([`Self::vram_dma_set_dispatching`]) or when nothing is flagged.
    pub(super) fn service_vram_dma(&mut self) {
        if self.vram_dma.dispatching {
            return;
        }
        let blocks = match self.vram_dma.request {
            Request::None => return,
            Request::Block => 1,
            Request::General => u32::from(self.vram_dma.len) + 1,
        };
        let general = self.vram_dma.request == Request::General;
        self.vram_dma.request = Request::None;
        // The destination's carry out of bit 15 ends the transfer after the
        // block that produced it (`dma_dst_wrap_{1,2}`: `DFF0` goes on, `FFF0`
        // stops); the counter's low nibble is always 0 here. FF55 reads the
        // transfer stopped from its first stolen M-cycle when it will carry
        // (oracle only: the VRAM DMA fuzz programs of docs/rederivation/vram-dma.md;
        // the CPU cannot read FF55 during the stall).
        let room = (0x1_0000 - u32::from(self.vram_dma.dst)) >> 4;
        let carried = blocks >= room;
        if carried {
            self.vram_dma.stopped = true;
        }
        let done = blocks.min(room);
        for _ in 0..done {
            self.vram_dma_block();
        }
        // The trailing M-cycle, once per transfer: the CPU still has no bus.
        self.tick_machine();
        self.vram_dma_retire(general, carried, done as u8);
    }

    /// The running CPU's interrupt dispatch sequence started (`true`) or
    /// finished (`false`). Called by `Bus::set_dispatching` from the
    /// dispatch routine; takes no time. A block flagged while the dispatch
    /// pushes PC waits for the handler's first opcode fetch. The halt-wake
    /// dispatch is not wrapped.
    pub(super) fn vram_dma_set_dispatching(&mut self, on: bool) {
        self.vram_dma.dispatching = on;
    }

    /// Whether the stolen byte-copy M-cycles of a block are being ticked
    /// (not the trailing one). Asked by the OAM DMA controller in each
    /// M-cycle a transfer counts: from [`Self::oam_dma_tick`] at the head of
    /// the machine M-cycle, and from [`Self::oam_dma_wake`] at a HALT or STOP
    /// wake. While true the controller does not read its source;
    /// [`Self::oam_dma_bus_capture`] supplies the byte instead.
    pub(super) fn vram_dma_has_bus(&self) -> bool {
        self.vram_dma.has_bus
    }

    /// FF55 as a CPU or debugger read sees it (CGB mode only). Called by
    /// `io_read`, which is `&self`: it must not change state. The caller
    /// returns the byte as the register's value.
    pub(super) fn vram_dma_read_ff55(&self) -> u8 {
        u8::from(self.vram_dma.stopped) << 7 | self.vram_dma.len
    }

    /// A write of `value` to FF51-FF55 (`addr`), CGB mode only. Called by
    /// `io_write` inside the write's own M-cycle. FF55 may start a general
    /// transfer, arm or cancel an HBlank one, or request a block at once;
    /// the block itself is served later by [`Self::service_vram_dma`].
    pub(super) fn vram_dma_write(&mut self, addr: u16, value: u8) {
        let d = &mut self.vram_dma;
        match addr {
            0xFF51 => d.src = u16::from(value) << 8 | (d.src & 0x00FF),
            0xFF52 => d.src = (d.src & 0xFF00) | u16::from(value & 0xF0),
            0xFF53 => d.dst = u16::from(value) << 8 | (d.dst & 0x00FF),
            0xFF54 => d.dst = (d.dst & 0xFF00) | u16::from(value & 0xF0),
            _ => self.vram_dma_ff55_write(value),
        }
    }

    /// An FF40 write changed the LCD from `was_on` to `now_on`. Called by
    /// `io_write` after `Ppu::write` has applied the write, so
    /// `Ppu::lcd_enabled` already reports the new state. Called for every
    /// FF40 write, changed or not.
    pub(super) fn vram_dma_lcd_change(&mut self, was_on: bool, now_on: bool) {
        if !(was_on && !now_on) {
            return;
        }
        // The level is high while the LCD is off. An active HBlank transfer
        // gets one block at once whatever the level was, and is disarmed while
        // FF55 goes on reading it as running: a later `$00` write then starts
        // a general-purpose transfer and a bit-7 write arms afresh.
        // `hdma_disable_display_{1,2}` pin the block (outside the level); the
        // rest is oracle only (docs/rederivation/vram-dma.md §7; probes
        // `lcdoff_armed`, `hblank_lcdoff`): a CGB run arming, switching the LCD
        // off and on, and reading FF55 and VRAM a few lines later would settle it.
        let d = &mut self.vram_dma;
        d.level = true;
        if d.hblank {
            d.request = Request::Block;
            d.hblank = false;
        }
        d.seen = false;
    }

    /// The head of a machine M-cycle. Called by `tick_machine` right after
    /// [`Self::oam_dma_tick`], before the cycle's PPU dots. The engine does
    /// nothing there: it samples at the M-cycle's end.
    pub(super) fn vram_dma_mcycle_head(&mut self) {}

    /// The end of a machine M-cycle. Called by `tick_machine` after the
    /// cycle's PPU dots and before the APU, serial and joypad advance. The
    /// HBlank level is taken here, at the M-cycle's sample, and the edge
    /// latch with it unless the core clock is gated.
    pub(super) fn vram_dma_mcycle_tail(&mut self) {
        self.vram_dma.level = self.vram_dma_level_now();
        if !self.cpu_halted {
            self.vram_dma_take_edge();
        }
    }

    /// A PPU dot completed at CPU cc `cc` (1..=4) of the current M-cycle.
    /// Called by `fold_ppu_events` once per completed dot, after the dot's
    /// IF bits are folded, from `tick_machine` and from the speed-switch
    /// realignment dots. The engine does nothing per dot: it reads the PPU at
    /// each M-cycle's sample ([`Self::vram_dma_mcycle_tail`]).
    pub(super) fn vram_dma_hblank_level(&mut self, _cc: u8) {}

    /// The CPU core clock is being gated off by HALT or a deep STOP
    /// (`halted` false to true). Called by `set_cpu_halted` before the gate
    /// engages. Takes no time. Nothing yet: the edge latch freezes with the
    /// gate (`vram_dma_mcycle_tail`); the HALT and STOP request rules are open
    /// (docs/rederivation/vram-dma.md, Open: HALT and STOP).
    pub(super) fn vram_dma_halt_enter(&mut self) {}

    /// A HALT executed on a CGB model without holding because IE & IF was
    /// already pending (IME clear). Called by `Bus::pending_halt_entry`
    /// when it reports a wake; takes no time. The CPU's prefetch M-cycle
    /// that follows ticks with the clock still running. Nothing yet (HALT
    /// rules open, as [`Self::vram_dma_halt_enter`]).
    pub(super) fn vram_dma_halt_not_taken(&mut self) {}

    /// The core clock restarted. Called with `halt_wake` true by
    /// `set_cpu_halted` when a HALT or deep STOP wakes (after the OAM DMA
    /// controller's catch-up), and with `halt_wake` false by `stop_impl` when
    /// the speed-switch pause ends (after the gate is released). A block the
    /// halted period deferred or the wake lands on is flagged here for the
    /// CPU's next [`Self::service_vram_dma`]; the CPU calls that right after
    /// the wake. Today both exits take the edge at the wake's sample: a level
    /// that rose while the clock was gated requests a block (the HALT and STOP
    /// rules are open, as [`Self::vram_dma_halt_enter`]).
    pub(super) fn vram_dma_unhalt(&mut self, _halt_wake: bool) {
        self.vram_dma_take_edge();
    }

    /// Whether the halt about to end took a block request in the M-cycle
    /// after the HALT opcode (its prefetch). Called by
    /// `Bus::halt_prefetch_held`, asked before `set_halted(false)`; the CPU
    /// then runs the prefetched byte as read, with PC still on it, and the
    /// opcode fetch that follows reads the same address again. Takes no time.
    /// Always false for now (HALT rules open, as [`Self::vram_dma_halt_enter`]).
    pub(super) fn vram_dma_halt_prefetch_held(&mut self) -> bool {
        false
    }

    /// The operand byte of the STOP just performed, if a block request met
    /// the operand's M-cycle so the byte runs as an opcode instead of being
    /// skipped. Called by `Bus::stop_operand_kept` right after `stop`
    /// returns; one-shot, takes no time. Always `None` for now (STOP rules
    /// open, as [`Self::vram_dma_halt_enter`]).
    pub(super) fn vram_dma_stop_operand_kept(&mut self) -> Option<u8> {
        None
    }

    /// STOP is executing. Called first in `stop_impl`, before any of its
    /// cycles. Nothing yet (STOP rules open, as [`Self::vram_dma_halt_enter`]).
    pub(super) fn vram_dma_stop_begin(&mut self) {}

    /// STOP's operand M-cycle has just been read (`operand`) at the old
    /// speed. Called by `stop_operand_cycle` after its `tick_machine`, only
    /// when no interrupt is pending. `switching` is a KEY1 speed switch,
    /// `entering_ds` one into double speed. A block request this cycle
    /// flagged and the switch keeps is remembered, and the operand with it
    /// ([`Self::vram_dma_stop_operand_kept`]). Nothing yet (STOP rules open,
    /// as [`Self::vram_dma_halt_enter`]).
    pub(super) fn vram_dma_stop_operand(
        &mut self,
        _operand: u8,
        _switching: bool,
        _entering_ds: bool,
    ) {
    }

    /// STOP with no speed switch: a deep stop. Called by `stop_impl` just
    /// before it returns false; the CPU's stop idle then gates the core clock
    /// through `set_halted`. Nothing yet (STOP rules open).
    pub(super) fn vram_dma_stop_unswitched(&mut self) {}

    /// A speed switch taken with IE & IF pending: no pause. Called by
    /// `stop_impl` just before it returns true. Nothing yet (STOP rules open).
    pub(super) fn vram_dma_stop_no_pause(&mut self) {}

    /// The speed-switch pause is about to start. Called by `stop_impl` after
    /// the core clock gate is engaged, the one internal M-cycle ticked and
    /// the new speed applied (`entering_ds` as above), before the pause's
    /// M-cycles. A block request the switch kept may be served inside the
    /// pause, which counts toward it; the pause's own `tick_machine` calls
    /// follow. Nothing yet (STOP rules open, as [`Self::vram_dma_halt_enter`]).
    pub(super) fn vram_dma_stop_pause(&mut self, _entering_ds: bool) {}

    /// The VRAM-DMA portion of the interconnect's save-state stream, between
    /// the OAM DMA portion (which ends with the CGB C extra OAM bytes) and
    /// the RP byte (FF56): the counters, FF55, the arming, the latched request
    /// and the level the edge latch watches. The dispatch flag and the bus
    /// flag are not kept: both are clear between CPU steps.
    pub(super) fn write_vram_dma_state(&self, w: &mut Writer) {
        let d = &self.vram_dma;
        w.u16(d.src);
        w.u16(d.dst);
        w.u8(self.vram_dma_read_ff55());
        w.bool(d.hblank);
        w.u8(d.request as u8);
        w.bool(d.level);
        w.bool(d.seen);
    }

    /// Reads what [`Self::write_vram_dma_state`] writes, for every stream
    /// version that loads; before v39 through [`Self::read_vram_dma_state_v38`].
    pub(super) fn read_vram_dma_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        if r.version() < 39 {
            return self.read_vram_dma_state_v38(r);
        }
        let src = r.u16()?;
        let dst = r.u16()?;
        let ff55 = r.u8()?;
        let hblank = r.bool()?;
        let request = Request::from_u8(r.u8()?)?;
        let level = r.bool()?;
        let seen = r.bool()?;
        self.vram_dma = VramDma {
            src,
            dst,
            len: ff55 & 0x7F,
            stopped: ff55 & 0x80 != 0,
            hblank,
            level,
            seen,
            request,
            dispatching: false,
            has_bus: false,
        };
        Ok(())
    }
}

impl Interconnect {
    /// The portion as streams v1-v38 hold it, the same in every version: the
    /// source and destination counters, the FF55 byte, the arming (0 none, 1
    /// armed with the LCD off, 2 with it on), the latched request (an option
    /// whose kind is 0 for a block and 2 for a general-purpose transfer) and
    /// four bytes of HALT bookkeeping. Counters, FF55, arming and request
    /// convert exactly; the bookkeeping is dropped with the HALT rules it
    /// served (docs/rederivation/vram-dma.md, Open: HALT and STOP). The level
    /// is read from the PPU and the latch taken as holding it.
    fn read_vram_dma_state_v38(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let src = r.u16()?;
        let dst = r.u16()?;
        let ff55 = r.u8()?;
        let hblank = r.u8()? != 0;
        let request = match r.read_opt(Reader::u8)? {
            None => Request::None,
            Some(2) => Request::General,
            Some(_) => Request::Block,
        };
        r.skip(4)?;
        self.vram_dma = VramDma {
            src,
            dst,
            len: ff55 & 0x7F,
            stopped: ff55 & 0x80 != 0,
            hblank,
            request,
            ..VramDma::default()
        };
        let level = self.vram_dma_level_now();
        self.vram_dma.level = level;
        self.vram_dma.seen = hblank && level;
        Ok(())
    }

    /// One 16-byte block: one byte per 2 dots at either speed, so 8 M-cycles
    /// of two bytes in single speed and 16 of one in double speed (Pan Docs'
    /// two bus captures; `gdma_cycles_*`, `hdma_cycles*`).
    fn vram_dma_block(&mut self) {
        let per_cycle = if self.double_speed { 1 } else { 2 };
        for _ in 0..16 / per_cycle {
            self.vram_dma.has_bus = true;
            self.tick_machine();
            self.vram_dma.has_bus = false;
            let mut moved = [(0, 0); 2];
            for slot in &mut moved[..per_cycle] {
                let (src, dst) = (self.vram_dma.src, self.vram_dma.dst);
                let byte = self.vram_dma_source_read(src);
                self.ppu.vram_write_raw(0x8000 | (dst & 0x1FFF), byte);
                *slot = (src, byte);
                self.vram_dma.src = src.wrapping_add(1);
                self.vram_dma.dst = dst.wrapping_add(1);
            }
            self.oam_dma_bus_capture(&moved[..per_cycle]);
        }
    }

    /// The copy's source read. Only the cartridge bus and WRAM are on it (Pan
    /// Docs gives `0000-7FFF` and `A000-DFFF`), with the banks current now
    /// (`hdma_late_wrambank_{1,2}`); everything else reads `$FF`: HRAM
    /// (`dma_hiram_read_result`), VRAM and OAM (`dma_vram_read`, `dma_oam_read`:
    /// not the source data), echo RAM and the I/O page (oracle only, probe
    /// `sources`).
    fn vram_dma_source_read(&mut self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF => {
                let byte = self.cart.read_rom(addr);
                self.drive_ext_bus(byte)
            }
            0xA000..=0xBFFF => self.read_cart_ram(addr),
            0xC000..=0xDFFF => self.read_wram_bus(addr),
            _ => 0xFF,
        }
    }

    /// FF55 after a service of `done` blocks: the length counts one down per
    /// block, and passing `00` completes the transfer (Pan Docs; mealybug
    /// sub-tests 6-8; every `gdma_*` row reads `$FF` after a whole
    /// general-purpose transfer). A general-purpose transfer always stops,
    /// and so does one that carried. What a carry leaves is oracle only (the
    /// spec's probe `overflow` and the VRAM DMA fuzz programs): the
    /// counted-down length with bit 7 set, except a general-purpose transfer
    /// with the LCD off, which reads `$FF`.
    fn vram_dma_retire(&mut self, general: bool, carried: bool, done: u8) {
        let lcd_on = self.ppu.lcd_enabled();
        let d = &mut self.vram_dma;
        d.len = d.len.wrapping_sub(done) & 0x7F;
        if general && carried && !lcd_on {
            d.len = 0x7F;
        }
        if general || carried || d.len == 0x7F {
            d.stopped = true;
            d.hblank = false;
        }
    }

    /// An FF55 write. With no HBlank transfer active, bit 7 clear requests a
    /// general-purpose transfer and bit 7 set arms an HBlank one; with one
    /// active, bit 7 clear cancels it (a request already latched stays,
    /// `hdma_late_disable_2`) and bit 7 set only loads the length
    /// (`hdma_late_length_1`). Every write loads the length. The edge is taken
    /// again after the write: an arm inside the HBlank level requests at once
    /// (`hdma_late_enable*_1`; SameSuite `dma/hdma_lcd_off`).
    fn vram_dma_ff55_write(&mut self, value: u8) {
        let d = &mut self.vram_dma;
        d.len = value & 0x7F;
        if d.hblank {
            if value & 0x80 == 0 {
                d.hblank = false;
                d.stopped = true;
            }
        } else if value & 0x80 != 0 {
            d.hblank = true;
            d.stopped = false;
        } else {
            d.stopped = false;
            d.request = Request::General;
        }
        if !self.cpu_halted {
            self.vram_dma_take_edge();
        }
    }

    /// The edge latch: a rising `hblank AND level` requests a block. It is
    /// clocked by the CPU and so frozen while the core clock is gated.
    fn vram_dma_take_edge(&mut self) {
        let d = &mut self.vram_dma;
        let up = d.hblank && d.level;
        if up && !d.seen {
            d.request = Request::Block;
        }
        d.seen = up;
    }

    /// The HBlank level at this M-cycle's sample: high while the LCD is off;
    /// with it on, on lines 0-143 from one dot before the pixel pipe's end to
    /// the last sample a whole M-cycle before the line ends.
    ///
    /// The rise, on a bare line `p (256, 257] + SCX&7` single speed and
    /// `(255, 256] + SCX&7` double (the PPU's pipe end is one dot later at both
    /// speeds), is bracketed by mealybug `dma/hdma_timing-C` sub-tests 14 / 6
    /// (SCX 2 / 1, single speed: the fetch sampled at 258 is not / is served)
    /// and 38 / 30 (double speed, 257), and by `hdma_start_scx5_{1,2}`,
    /// `hdma_start_scx5_ds_{1,2}`. On a line that objects lengthen it follows
    /// the pipe end, not the mode-0 interrupt rise that leads it there by
    /// three dots: oracle only (the AGB fuzz program `io_seed3` of
    /// `tests/oracle.rs`); an `hdma_start`-style ladder on an object line would
    /// settle it.
    ///
    /// The end is the last sample `p = 454` single speed, `455` double:
    /// `hdma_late_enable_1` (454) and `_lcdoffset3_1` (451) arm in time,
    /// `_lcdoffset3_2` (455) and `_2` do not; `hdma_late_enable_ds_1` (455) and
    /// `_ds_lcdoffset1_1` (454) in time, `_ds_lcdoffset1_2` (456) and `_ds_2`
    /// not. No level in VBlank: `hdma_start_ly0_{1,2}` armed on line 153 are
    /// served on line 0.
    fn vram_dma_level_now(&self) -> bool {
        if !self.ppu.lcd_enabled() {
            return true;
        }
        let (line, dot) = self.ppu.scan_pos();
        let line_len = if self.ppu.glitch_active() { 452 } else { 456 };
        let mcycle = if self.double_speed { 2 } else { 4 };
        line <= 143 && self.ppu.pipe_ends_within_a_dot() && dot + mcycle <= line_len
    }
}
