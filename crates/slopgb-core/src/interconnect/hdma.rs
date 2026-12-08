// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! CGB VRAM DMA (FF51-FF55: HBlank and general-purpose), built from
//! docs/rederivation/vram-dma.md §Specification and its "Analysis: task 2".
//! An HBlank block is requested on a rising edge of "an HBlank transfer is
//! active" AND the HBlank level, seen by a latch that ticks once at the start
//! of every M-cycle the CPU clock runs in: not in a halted M-cycle, not in the
//! speed-switch pause. A general-purpose transfer is requested by its FF55
//! write. The CPU serves a request right after an opcode fetch
//! (`Bus::run_dma`), HALT's prefetch and STOP's operand M-cycle being fetches
//! too: each block steals 8 M-cycles in single speed and 16 in double, and
//! the service ends with one more M-cycle without the bus, except for a block
//! latched by a fetch that did not advance PC. A block writes VRAM through
//! `Ppu::vram_write_raw`; each M-cycle it steals hands the bytes it moved to
//! `Interconnect::oam_dma_bus_capture`, which a running OAM DMA latches.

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
/// HBlank transfer's arming, the request latch and the request it holds.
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
    /// The request latch: `hblank` AND the HBlank level at its last tick.
    pub(super) seen: bool,
    /// The latched request.
    pub(super) request: Request,
    /// Ticks to go until the M-cycle after the prefetch of a HALT that did not
    /// hold (2 when it is called, 0 when none): that tick requests nothing.
    pub(super) unheld_halt: u8,
    /// The pending block was latched by HALT's prefetch or STOP's operand
    /// M-cycle: its service has no trailing M-cycle. Set and served within
    /// one CPU step.
    pub(super) no_trailing: bool,
    /// STOP's operand byte, to run as an opcode: a block request met the
    /// operand M-cycle of a speed switch. Set and taken within the STOP.
    pub(super) kept_operand: Option<u8>,
    /// The pause M-cycles counted so far while a block the switch into double
    /// speed kept is copied inside the pause; `None` otherwise.
    pub(super) pause_copy: Option<u8>,
    /// The next M-cycle ticks after this many of its dots, not at its end
    /// (STOP's operand M-cycle out of double speed); 0 when none, `u8::MAX`
    /// once taken in the current M-cycle. Set and cleared within the STOP.
    pub(super) early_tick: u8,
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
            seen: false,
            request: Request::None,
            unheld_halt: 0,
            no_trailing: false,
            kept_operand: None,
            pause_copy: None,
            early_tick: 0,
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
        let trailing = !std::mem::take(&mut self.vram_dma.no_trailing);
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
        // A block latched by HALT's prefetch or STOP's operand M-cycle has
        // none: the wake's M-cycle and eight copy M-cycles are the nine of
        // `hdma_late_m3halt_m2unhalt_ly_scx{1,2}_{3,4}`, and leaving double
        // speed the copy and the operand's M-cycle are the 36 dots of
        // `hdma_late_m3speedchange_*_ds_2`. Which of the nine M-cycles is not
        // a copy is oracle only (the wake's): a bus capture of a wake with
        // the request pending would settle it.
        if trailing {
            self.tick_machine();
        }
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
    /// transfer, arm or cancel an HBlank one; the latch sees the write at the
    /// next M-cycle's tick, and the block itself is served later by
    /// [`Self::service_vram_dma`].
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
        // gets one block whatever the latch held, and is disarmed while FF55
        // goes on reading it as running: a later `$00` write then starts a
        // general-purpose transfer and a bit-7 write arms afresh.
        // `hdma_disable_display_{1,2}` pin the block (outside the level); the
        // rest is oracle only (docs/rederivation/vram-dma.md, task 2 §5;
        // probes `lcdoff_armed`, `hblank_lcdoff`, `lcdoff_served`): a CGB run
        // arming, switching the LCD off and on, and reading FF55 and VRAM a
        // few lines later would settle it.
        let d = &mut self.vram_dma;
        if d.hblank {
            d.request = Request::Block;
            d.hblank = false;
        }
    }

    /// The head of a machine M-cycle. Called by `tick_machine` right after
    /// [`Self::oam_dma_tick`], before the cycle's PPU dots. A block copied
    /// inside the speed-switch pause ends here, at the head of the pause
    /// M-cycle after its trailing one.
    pub(super) fn vram_dma_mcycle_head(&mut self) {
        if self.vram_dma.pause_copy == Some(self.vram_dma_copy_mcycles() + 1) {
            self.vram_dma_end_pause_copy();
        }
    }

    /// The end of a machine M-cycle. Called by `tick_machine` after the
    /// cycle's PPU dots and before the APU, serial and joypad advance. The
    /// PPU's dot counter here is the next read sample less 2 (single speed)
    /// or 1 (double speed), the instant the M-cycle starts on the line clock
    /// (docs/hardware-state/line-start-timeline.md, "the same split, seen from
    /// the PPU"): the latch ticks here unless the core clock is gated, and a
    /// block kept for the pause copies here while it is.
    pub(super) fn vram_dma_mcycle_tail(&mut self) {
        if self.vram_dma.early_tick == u8::MAX {
            self.vram_dma.early_tick = 0;
        } else if self.cpu_halted {
            self.vram_dma_pause_copy_step();
        } else {
            self.vram_dma_tick();
        }
    }

    /// A PPU dot completed at CPU cc `cc` (1..=4) of the current M-cycle.
    /// Called by `fold_ppu_events` once per completed dot, after the dot's
    /// IF bits are folded, from `tick_machine` and from the speed-switch
    /// realignment dots. The latch ticks here only in STOP's operand M-cycle
    /// out of double speed ([`Self::vram_dma_stop_begin`]); every other
    /// M-cycle ticks at its end ([`Self::vram_dma_mcycle_tail`]).
    pub(super) fn vram_dma_hblank_level(&mut self, cc: u8) {
        if self.vram_dma.early_tick == cc {
            self.vram_dma.early_tick = u8::MAX;
            // Oracle only, and a positional exception, not a mechanism: this
            // tick does not see the level on the next line's first dot, where
            // every other tick does (the VRAM DMA fuzz programs of
            // docs/rederivation/vram-dma.md, task 4: a fetch on dot 454 of the
            // line whose block was taken leaves the latch at 0, one on dot 452
            // at 1). No hardware evidence gives it a cause; delete it if
            // hardware disagrees. A CGB row timing the fetch across the line
            // end, as `hdma_late_m3speedchange_hdma5_scx1_ds_{1,2}` do across
            // the rise, would settle it.
            let first_dot = self.ppu.lcd_enabled() && self.ppu.scan_pos().1 == 0;
            let level = self.vram_dma_level_now() && !first_dot;
            self.vram_dma_take_tick(level);
        }
    }

    /// The CPU core clock is being gated off by HALT or a deep STOP
    /// (`halted` false to true). Called by `set_cpu_halted` before the gate
    /// engages. Takes no time. Nothing to do: the latch stops ticking with
    /// the gate ([`Self::vram_dma_mcycle_tail`]) and a request HALT's
    /// prefetch latched waits for the wake (mealybug `dma/hdma_during_halt-C`:
    /// FF55 unchanged after three halted lines).
    pub(super) fn vram_dma_halt_enter(&mut self) {}

    /// A HALT executed on a CGB model without holding because IE & IF was
    /// already pending (IME clear). Called by `Bus::pending_halt_entry`
    /// when it reports a wake; takes no time. The prefetch M-cycle that
    /// follows is a fetch whose tick may request (`hdma_late_if_and_ie_halt_2`:
    /// served after it). The tick after it sets the latch without a request:
    /// oracle only (probe `nonheld_halt`: the row's ROM with the HALT moved
    /// one byte earlier is served at the next fetch); a CGB run of
    /// `hdma_late_if_and_ie_halt_1` reading `80FA` again two M-cycles later
    /// would settle it.
    pub(super) fn vram_dma_halt_not_taken(&mut self) {
        self.vram_dma.unheld_halt = 2;
    }

    /// The core clock restarted. Called with `halt_wake` true by
    /// `set_cpu_halted` when a HALT or deep STOP wakes (after the OAM DMA
    /// controller's catch-up), and with `halt_wake` false by `stop_impl` when
    /// the speed-switch pause ends (after the gate is released). The M-cycle
    /// that observed a HALT wake already ran with the clock gated, so its
    /// tick, at its own start, is taken here (`hdma_late_m0unhalt_{1,2}`); the
    /// CPU serves a request right after. After the pause the first M-cycle has
    /// not run yet and ticks itself (`hdma_m3speedchange_late_m0wakeup_{1,2}`:
    /// the first cycle sampled 455 is served, one sampled 3 is not).
    pub(super) fn vram_dma_unhalt(&mut self, halt_wake: bool) {
        if halt_wake {
            self.vram_dma_tick();
        } else if self.vram_dma.pause_copy.is_some() {
            // A pause that ended with the trailing M-cycle: the transfer ends
            // here, ahead of the first M-cycle after it.
            self.vram_dma_end_pause_copy();
        }
    }

    /// Whether the halt about to end took a block request in the M-cycle
    /// after the HALT opcode (its prefetch). Called by
    /// `Bus::halt_prefetch_held`, asked before `set_halted(false)`; the CPU
    /// then runs the prefetched byte as read, with PC still on it, and the
    /// opcode fetch that follows reads the same address again. Takes no time.
    /// The clock stopped with the request latched, so it is the only one a
    /// halted machine can hold; it is served after the wake's M-cycle without
    /// a trailing M-cycle (`hdma_late_m3halt_m2unhalt_inc_scx{1,2}_2`: `inc a`
    /// runs twice; `hdma_transition_7fffhalt_inc_m3unhalt`: the latched opcode
    /// runs, not a byte read on the wake).
    pub(super) fn vram_dma_halt_prefetch_held(&mut self) -> bool {
        let held = self.cpu_halted && self.vram_dma.request == Request::Block;
        self.vram_dma.no_trailing |= held;
        held
    }

    /// The operand byte of the STOP just performed, if a block request met
    /// the operand's M-cycle so the byte runs as an opcode instead of being
    /// skipped. Called by `Bus::stop_operand_kept` right after `stop`
    /// returns; one-shot, takes no time.
    pub(super) fn vram_dma_stop_operand_kept(&mut self) -> Option<u8> {
        self.vram_dma.kept_operand.take()
    }

    /// STOP is executing. Called first in `stop_impl`, before any of its
    /// cycles; STOP's fetch has ticked and been served as any fetch
    /// (`hdma_late_m3speedchange_hdma5_scx{1,2}_3`: the block comes before
    /// the switch). A switch out of double speed runs the operand M-cycle at
    /// single speed (`stop_impl`), but the operand M-cycle still starts where
    /// the fetch's double-speed M-cycle ends, two dots after the fetch's tick:
    /// it ticks after its own second dot
    /// (`hdma_late_m3speedchange_hdma5_scx{1,2}_ds_{1,2}`, fetch sampled at
    /// 253 / 255 with SCX 1: `00` / `FF`; `_read_hdmadst00_*_ds_{1,2}`,
    /// `_tima_scx1_ds_{1..4}`).
    pub(super) fn vram_dma_stop_begin(&mut self) {
        if self.cgb_mode && self.key1_armed && self.double_speed {
            self.vram_dma.early_tick = 2;
        }
    }

    /// STOP's operand M-cycle has just been read (`operand`) at the old speed.
    /// Called by `switch_with_pause` after the operand M-cycle's `tick_machine`
    /// (no interrupt pending), when a block request is latched. `switching` is
    /// a KEY1 speed switch, `entering_ds` one into double speed. A request this
    /// cycle's tick latched is the STOP form of HALT's prefetch: the operand
    /// runs as an opcode ([`Self::vram_dma_stop_operand_kept`]). Entering
    /// double speed the block is copied inside the pause
    /// ([`Self::vram_dma_stop_pause`]); leaving it, it is served after the
    /// pause and the operand's M-cycle, with no trailing M-cycle
    /// (`hdma_late_m3speedchange_hdma5_scx{1,2}_ds_2`: `FF`;
    /// `hdma_late_speedchange_inc_scx1_ds_2`: `02`). A STOP that does not
    /// switch keeps nothing: the request waits for its wake (no row; oracle
    /// only).
    pub(super) fn vram_dma_stop_operand(
        &mut self,
        operand: u8,
        switching: bool,
        entering_ds: bool,
    ) {
        let d = &mut self.vram_dma;
        if switching && d.request == Request::Block {
            d.kept_operand = Some(operand);
            d.no_trailing = !entering_ds;
        }
    }

    /// STOP with no speed switch: a deep stop. Called by `stop_impl` just
    /// before it returns false; the CPU's stop idle then gates the core clock
    /// through `set_halted`. Nothing to do (no row; the latch stops with the
    /// gate as in HALT).
    pub(super) fn vram_dma_stop_unswitched(&mut self) {}

    /// A speed switch taken with IE & IF pending: no pause. Called by
    /// `switch_at_once` before any of its cycles. There was no operand
    /// M-cycle, so nothing is kept and no tick moves (no row).
    pub(super) fn vram_dma_stop_no_pause(&mut self) {
        self.vram_dma.early_tick = 0;
    }

    /// The speed-switch pause is about to start. Called by `run_pause` after
    /// the core clock gate is engaged, the one internal M-cycle ticked and
    /// the new speed applied (`entering_ds` as above), before the pause's
    /// M-cycles. A block the operand M-cycle latched on the way into double
    /// speed is copied in the pause's first M-cycles, which count toward it,
    /// and ends the transfer: bit 7 set, the length kept
    /// (`hdma_late_m3speedchange_hdma5_scx{1,2}_2`: `80`;
    /// `hdma_transition_speedchange_hdmalen{00,01,7f}_hdma5_scx1`: `80`, `81`,
    /// `FF`; `_hdmadst10_scx1`: no later block). The switch is then one
    /// double-speed M-cycle longer, the operand's. Oracle only: all 16 bytes
    /// (probe `stop_enter_bytes`; the rows read byte 0), and their place in
    /// the pause (FF55 turns `$80` at the head of the pause's 18th M-cycle);
    /// the row's ROM reading the other bytes on a CGB would settle the first.
    pub(super) fn vram_dma_stop_pause(&mut self, entering_ds: bool) {
        let d = &mut self.vram_dma;
        if entering_ds && d.kept_operand.is_some() && d.request == Request::Block {
            d.request = Request::None;
            d.pause_copy = Some(0);
        }
    }

    /// The VRAM-DMA portion of the interconnect's save-state stream, between
    /// the OAM DMA portion (which ends with the CGB C extra OAM bytes) and
    /// the RP byte (FF56): the counters, FF55, the arming, the latched
    /// request, the latch and the unheld-HALT countdown. The flags set and
    /// cleared within one CPU step are not kept: all are clear between steps.
    pub(super) fn write_vram_dma_state(&self, w: &mut Writer) {
        let d = &self.vram_dma;
        w.u16(d.src);
        w.u16(d.dst);
        w.u8(self.vram_dma_read_ff55());
        w.bool(d.hblank);
        w.u8(d.request as u8);
        w.bool(d.seen);
        w.u8(d.unheld_halt);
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
        let seen = r.bool()?;
        let unheld_halt = r.u8()?;
        self.vram_dma = VramDma {
            src,
            dst,
            len: ff55 & 0x7F,
            stopped: ff55 & 0x80 != 0,
            hblank,
            seen,
            request,
            unheld_halt,
            ..VramDma::default()
        };
        Ok(())
    }
}

impl Interconnect {
    /// The portion as streams v1-v38 hold it, the same in every version: the
    /// source and destination counters, the FF55 byte, the arming (0 none, 1
    /// armed with the LCD off, 2 with it on), the latched request (an option
    /// whose kind is 0 for a block and 2 for a general-purpose transfer) and
    /// four bytes of HALT bookkeeping, of which the first is the halt's view
    /// of the latch: 0 none or a halt begun outside the level, 1 a halt begun
    /// inside it, 2 a request HALT's prefetch latched (read from the oracle's
    /// states inside the halts of `hdma_late_m0halt_{1,2}`,
    /// `hdma_m0halt_late_m3unhalt_scx1_2`, `hdma_late_m3halt_m0unhalt_scx1_{2,3}`
    /// and `hdma_transition_oamdma_2`). A halt with the LCD off, where the
    /// level is high throughout, holds 0 too and its wake serves no block, so
    /// the latch takes the level there (the oracle's states inside the halts
    /// of a program that arms with the LCD off and HALTs on the timer trace
    /// on identically; a latch left clear copies a block at the wake). The
    /// other three (the level, then two always 0 there) are dropped: the level
    /// is the PPU's. Outside a halt the latch holds `hblank` AND the level at
    /// the last M-cycle's tick, which is where the PPU stands at a step
    /// boundary. The unheld-HALT countdown came in the HALT latch group
    /// ([`Self::read_vram_dma_halt_byte_v38`]) and is kept.
    fn read_vram_dma_state_v38(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let src = r.u16()?;
        let dst = r.u16()?;
        let ff55 = r.u8()?;
        let hblank = r.u8()? != 0;
        let mut request = match r.read_opt(Reader::u8)? {
            None => Request::None,
            Some(2) => Request::General,
            Some(_) => Request::Block,
        };
        let halt_view = r.u8()?;
        r.skip(3)?;
        if halt_view == 2 && request == Request::None {
            request = Request::Block;
        }
        let seen = match halt_view {
            0 if self.cpu_halted => hblank && !self.ppu.lcd_enabled(),
            0 => hblank && self.vram_dma_level_now(),
            _ => true,
        };
        self.vram_dma = VramDma {
            src,
            dst,
            len: ff55 & 0x7F,
            stopped: ff55 & 0x80 != 0,
            hblank,
            seen,
            request,
            // Set by `read_irq_halt_stop_state` from v26; older streams have none.
            unheld_halt: if r.version() >= 26 {
                self.vram_dma.unheld_halt
            } else {
                0
            },
            ..VramDma::default()
        };
        Ok(())
    }

    /// The VRAM DMA byte of the HALT latch group in streams v26-v38, read by
    /// `read_irq_halt_stop_state` ahead of [`Self::read_vram_dma_state`]: the
    /// unheld-HALT countdown, 2 at the step boundary after a HALT that did
    /// not hold (read from the oracle's states around
    /// `hdma_late_if_and_ie_halt_{1,2}`'s HALT), 1 at the step boundary after
    /// every speed-switch pause, into double speed or out of it (the oracle's
    /// states right after a program's two KEY1 STOPs), 0 otherwise. A load at
    /// 1 takes no request at its first tick; the oracle's states at the pause
    /// ends of the `gambatte/dma` speedchange ROMs, loaded so, trace on as the
    /// oracle does.
    pub(super) fn read_vram_dma_halt_byte_v38(&mut self, byte: u8) {
        self.vram_dma.unheld_halt = byte.min(2);
    }

    /// One latch tick, at the start of an M-cycle the CPU clock runs in: a
    /// rising `hblank AND level` requests a block, except while a block
    /// copies (`hdma_transition_halt_late_unhalt_scx1_{1,2}` and
    /// `hdma_transition_ei_halt_late_unhalt_scx1_{1,2}`: a copy M-cycle that
    /// starts on the rise leaves the line without a block, a copy that ends on
    /// it lets the next fetch request) and at the tick after an unheld HALT's
    /// prefetch ([`Self::vram_dma_halt_not_taken`]); the latch takes the
    /// level either way.
    fn vram_dma_tick(&mut self) {
        let level = self.vram_dma_level_now();
        self.vram_dma_take_tick(level);
    }

    /// [`Self::vram_dma_tick`] on the HBlank level `level`.
    fn vram_dma_take_tick(&mut self, level: bool) {
        let d = &mut self.vram_dma;
        let level = d.hblank && level;
        let unheld = d.unheld_halt == 1;
        d.unheld_halt = d.unheld_halt.saturating_sub(1);
        if level && !d.seen && !d.has_bus && !unheld {
            d.request = Request::Block;
        }
        d.seen = level;
    }

    /// The copy M-cycles of one block: 8 single speed, 16 double.
    fn vram_dma_copy_mcycles(&self) -> u8 {
        if self.double_speed { 16 } else { 8 }
    }

    /// One 16-byte block: one byte per 2 dots at either speed, so 8 M-cycles
    /// of two bytes in single speed and 16 of one in double speed (Pan Docs'
    /// two bus captures; `gdma_cycles_*`, `hdma_cycles*`).
    fn vram_dma_block(&mut self) {
        for _ in 0..self.vram_dma_copy_mcycles() {
            self.vram_dma.has_bus = true;
            self.tick_machine();
            self.vram_dma.has_bus = false;
            self.vram_dma_copy_mcycle();
        }
    }

    /// The bytes of one copy M-cycle, after its `tick_machine`: two single
    /// speed, one double, each handed on to a running OAM DMA.
    fn vram_dma_copy_mcycle(&mut self) {
        let per_cycle = if self.double_speed { 1 } else { 2 };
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

    /// Whether a block kept for the speed-switch pause still has M-cycles to
    /// run, copy or trailing: the pause does not end before they have, even
    /// with IE & IF set (oracle only: the VRAM DMA fuzz programs of
    /// docs/rederivation/vram-dma.md, task 4, where an interrupt raised in
    /// the pause's first 17 M-cycles still lets it run the block's 17; one
    /// pending at the STOP gives no pause at all; a CGB run of
    /// `hdma_late_m3speedchange_hdma5_scx1_2` with an interrupt raised there,
    /// reading DIV after it, would settle it).
    pub(super) fn vram_dma_pause_copying(&self) -> bool {
        self.vram_dma
            .pause_copy
            .is_some_and(|n| n <= self.vram_dma_copy_mcycles())
    }

    /// A gated M-cycle of the speed-switch pause while a kept block copies:
    /// the copy M-cycles first, then the trailing one.
    fn vram_dma_pause_copy_step(&mut self) {
        let Some(n) = self.vram_dma.pause_copy else {
            return;
        };
        self.vram_dma.pause_copy = Some(n + 1);
        if n < self.vram_dma_copy_mcycles() {
            self.vram_dma_copy_mcycle();
        }
    }

    /// The end of a block copied inside the pause: the transfer ends with
    /// bit 7 set and the length as it was ([`Self::vram_dma_stop_pause`]).
    fn vram_dma_end_pause_copy(&mut self) {
        let d = &mut self.vram_dma;
        d.pause_copy = None;
        d.stopped = true;
        d.hblank = false;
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
    /// spec's probes `overflow` and `carry`): the counted-down length with
    /// bit 7 set, except a general-purpose transfer with the LCD off, which
    /// reads `$FF` (the VRAM DMA fuzz programs).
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
    /// (`hdma_late_length_1`). Every write loads the length. The write
    /// commits at the start of the next M-cycle, before that M-cycle's tick:
    /// an arm whose next tick sees the HBlank level requests then
    /// (`hdma_late_enable*_1`; SameSuite `dma/hdma_lcd_off`), a cancel
    /// committing on the rise leaves nothing (`hdma_late_disable*_1`).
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
    }

    /// The HBlank level at this M-cycle's tick: high while the LCD is off;
    /// with it on, on lines 0-143 from the pixel pipe's end to the next
    /// line's first dot, a tick there included.
    ///
    /// The rise, on a bare line at the tick on dot `255 + SCX&7` at both
    /// speeds (the read sample `p (256, 257] + SCX&7` single speed and
    /// `(255, 256] + SCX&7` double), is bracketed by mealybug
    /// `dma/hdma_timing-C` sub-tests 14 / 6 (SCX 2 / 1, single speed: the
    /// fetch sampled at 258, ticking on dot 256, is not / is served) and 38 /
    /// 30 (double speed, 257), and by `hdma_start_scx5_{1,2}`,
    /// `hdma_start_scx5_ds_{1,2}`, `hdma_late_m3halt_m2unhalt_scx{1,2}_{1,2}`.
    /// On a line that objects lengthen it follows the pipe end, not the mode-0
    /// interrupt rise that leads it there by three dots: oracle only (the AGB
    /// fuzz program `io_seed3` of `tests/oracle.rs`); an `hdma_start`-style
    /// ladder on an object line would settle it.
    ///
    /// The fall is one dot into the next line, at both speeds: a tick on its
    /// dot 0 sees the level, one on dot 1 does not. Writes: the arm sampled at
    /// `p = 454` single speed commits on dot 0 (`hdma_late_enable_1`), the one
    /// sampled at 455 on dot 1 (`_lcdoffset3_2`); double speed
    /// `hdma_late_enable_ds_lcdoffset1_{1,2}` (sampled 454 / 456). HALT's
    /// prefetch: `hdma_late_m0halt_{1,2}` (dots 0 / 4), `_lcdoffset3_{1,2}`
    /// (453 / 1), `_ds_lcdoffset1_{1,2}` (455 / 1). No level in VBlank:
    /// `hdma_start_ly0_{1,2}` armed on line 153 are served on line 0.
    pub(super) fn vram_dma_level_now(&self) -> bool {
        if !self.ppu.lcd_enabled() {
            return true;
        }
        let (line, dot) = self.ppu.scan_pos();
        if dot == 0 {
            return (1..=144).contains(&line);
        }
        line <= 143 && self.ppu.pipe_ends_within_a_dot()
    }
}
