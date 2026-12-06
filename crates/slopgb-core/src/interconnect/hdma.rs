// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! CGB VRAM (HBlank/General) DMA request engine: bus-stealing service seam, 2-bytes/cycle (1 in double speed), teardown cycle, halt/stop deferral. gambatte memory.cpp Hdma. Oracle: gbtr hdma_*, same-suite hdma.

use super::*;

impl Interconnect {
    /// Service any flagged VRAM-DMA request: the block stalls the CPU
    /// between two of its M-cycles. Called after every opcode fetch
    /// (`Bus::run_dma`), at the halt wake, and — on the legacy line clock
    /// only — after a data read's tick in `Bus::read`. The running CPU's
    /// interrupt dispatch holds the steal off entirely
    /// (`dma_dispatch_hold`), so a request flagged while PC is being pushed
    /// waits for the handler's first opcode fetch.
    pub(super) fn service_vram_dma(&mut self) {
        while self.vram_dma_req.is_some() && !self.vram_dma_stall && !self.dma_dispatch_hold {
            self.run_vram_dma();
        }
    }

    /// Whether a block flagged in THIS M-cycle reaches the bus only after the
    /// current read has sampled. Always, when one was flagged: the block
    /// reaches the bus two dots after the pipe-end level crosses (SameBoy
    /// enters mode 0 at `cfl` 257 and runs the block at 264), past the read's
    /// [`ACCESS_PHASE`] sample wherever in the cycle the level crossed.
    pub(super) fn read_precedes_hdma_trigger(&self) -> bool {
        self.hdma_trigger_edge.is_some()
    }

    /// Service one flagged VRAM-DMA request, stalling the CPU while the
    /// rest of the machine keeps running. Pace: 2 bytes per stolen M-cycle
    /// at normal speed, 1 in double speed (gambatte memory.cpp `dma()`:
    /// `cc += 2 + 2 * doubleSpeed` per byte), plus one teardown M-cycle
    /// per service (`cc += 4`). A block a halt deferred is no different:
    /// SameBoy runs the same `GB_hdma_run` after the wake, trailing cycles
    /// included (`hdma_late_m3halt_m2unhalt_ly_scx{1,2}_4`).
    pub(super) fn run_vram_dma(&mut self) {
        let Some(req) = self.vram_dma_req.take() else {
            return;
        };
        self.vram_dma_stall = true;
        let mut remaining = (usize::from(self.hdma5 & 0x7F) + 1) * 0x10;
        let mut length = if req == VramDmaReq::Gdma {
            remaining
        } else {
            0x10
        };
        // The full 16-bit destination counter terminates the transfer at
        // the 0x10000 crossing, latching FF55 bit 7 (gambatte dma():
        // `if (dmaDest + length >= 0x10000) { length = 0x10000 - dmaDest;
        // ioamhram_[0x155] |= 0x80; }`; hardware capture dma/dma_dst_wrap_2
        // — the transfer does NOT wrap back into VRAM).
        let to_wrap = 0x1_0000 - usize::from(self.hdma_dst);
        if length >= to_wrap {
            length = to_wrap;
            self.hdma5 |= 0x80;
        }
        remaining -= length;
        // A GDMA with the display off always retires its whole length
        // (gambatte dma(): `if (!(lcdc & en) && gdmaReqFlagged) dmaLength
        // = 0`), so a 0x10000-truncated copy still reads back $FF.
        if req == VramDmaReq::Gdma && !self.ppu.lcd_enabled() {
            remaining = 0;
        }
        let per_m = if self.double_speed { 1 } else { 2 };
        while length > 0 {
            // The byte-copy M-cycles own the bus: the OAM DMA controller's
            // own clocking is suppressed (the teardown cycle below is a
            // plain machine cycle again — gambatte restores
            // lastOamDmaUpdate_ before its `cc += 4`).
            self.vram_dma_owns_bus = true;
            self.tick_machine();
            self.vram_dma_owns_bus = false;
            for i in 0..per_m.min(length) {
                let src = self.hdma_src;
                let byte = self.vram_dma_source_read(src);
                self.ppu
                    .vram_write_raw(0x8000 | (self.hdma_dst & 0x1FFF), byte);
                self.hdma_src = src.wrapping_add(1);
                self.hdma_dst = self.hdma_dst.wrapping_add(1);
                length -= 1;
                if i + 1 == per_m {
                    // A concurrent OAM DMA advances once per stolen
                    // M-cycle, latching this cycle's last bus byte.
                    self.oam_dma_bus_capture(src, byte);
                }
            }
        }
        if req != VramDmaReq::HblankHeld {
            self.tick_machine(); // teardown (gambatte dma(): cc += 4)
        }
        if self.cpu_halted {
            // A block serviced while the core clock is gated — only the
            // speed-switch pause can do this (see `Interconnect::stop`) —
            // aborts the HBlank transfer: FF55 keeps its length bits and
            // gains bit 7 (gambatte dma(): `ioamhram_[0x155] = halted() ?
            // ioamhram_[0x155] | 0x80 : …`; pinned by
            // hdma_transition_speedchange_hdmalen*_hdma5).
            self.hdma5 |= 0x80;
        } else {
            self.hdma5 = ((remaining / 0x10) as u8).wrapping_sub(1) | (self.hdma5 & 0x80);
        }
        if self.hdma5 & 0x80 != 0 {
            // Completion/termination/abort disarms the HBlank engine
            // (gambatte dma(): `if ((FF55 & 0x80) && hdmaIsEnabled())
            // lcd_.disableHdma(cc)`).
            self.hdma_mode = HdmaMode::Disabled;
        }
        self.vram_dma_stall = false;
    }

    /// Wake-side HBlank-DMA re-evaluation, shared by halt/stop wake and
    /// the end of the speed-switch pause (gambatte Memory::event,
    /// `intevent_unhalt` and the halted `intevent_interrupts` path): a
    /// deferred request re-flags (without the teardown cycle), and an
    /// armed transfer whose halt began outside the hblank window fires if
    /// the wake lands inside one.
    ///
    /// `halt_wake` picks the window. A halt wake takes the wrap-lagged one
    /// ([`Ppu::hdma_period_halt`]): waking in a line's first two dots still
    /// lands inside the hblank it is leaving, which fires
    /// `hdma_late_m0unhalt[_ds]_2`'s block before its FF55 read while `_1`,
    /// one M-cycle later at dot 4, reads before any block. The speed-switch
    /// pause exit keeps the un-lagged window: it lands at dot 1 of a visible
    /// line in `hdma_late_m3speedchange_tima_scx1_ds_{1,2}`, whose TIMA count
    /// needs the block at that line's own mode-0 entry instead. The two exits
    /// already differ over the OAM-DMA catch-up M-cycle the same way
    /// (docs/hardware-state/dma.md).
    pub(super) fn vram_dma_unhalt(&mut self, halt_wake: bool) {
        let in_window = if halt_wake {
            self.ppu.hdma_period_halt()
        } else {
            self.ppu.hdma_period_law()
        };
        match self.halt_hdma {
            HaltHdmaState::Requested => {
                // Derived clock: the request met the M-cycle after the HALT
                // or STOP opcode, and the byte read there runs once more
                // than it would have (`Bus::halt_prefetch_held`,
                // `Bus::stop_operand_kept`). The block and that extra
                // M-cycle together take as long as the block alone:
                // `dma/hdma_late_m3halt_m2unhalt_ly_scx{1,2}_{3,4}` read LY
                // change after the same 85 / 86 `nop`s as rungs `_{1,2}`,
                // and `hdma_late_m3speedchange_tima_scx1_ds_{3,4}` read TIMA
                // step between 3 and 4 `nop`s after the `stop`. Modelled as
                // the block having no trailing M-cycle: the fetch after
                // the held byte's run stands where it was, whether it is
                // run or aborted by a dispatch
                // (`hdma_late_ei_m3halt_m2unhalt_ly_scx1_{3,4}`).
                let held = self.halt_pc_held || self.stop_operand_kept.is_some();
                self.vram_dma_req = Some(if held {
                    VramDmaReq::HblankHeld
                } else {
                    VramDmaReq::Hblank
                });
            }
            HaltHdmaState::Low
                if self.hdma_mode == HdmaMode::ArmedLcdOn
                    && (in_window || self.ppu.m0_stat_flip_reached()) =>
            {
                self.vram_dma_req = Some(VramDmaReq::Hblank);
            }
            _ => {}
        }
        self.halt_hdma = HaltHdmaState::Low;
    }

    /// VRAM DMA source read. VRAM itself and the 0xE000+ region are not
    /// valid sources (Pan Docs); they read as 0xFF here (SameBoy
    /// Core/memory.c GB_hdma_run drives the bus only for ROM/SRAM/WRAM
    /// sources and leaves the idle data-bus byte for everything else —
    /// `gdma_invalid_sources_fill_destination_with_ff`; gambatte reads its
    /// decaying cart-bus latch, unmodelled here).
    fn vram_dma_source_read(&mut self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF => {
                let byte = self.cart.read_rom(addr);
                self.drive_ext_bus(byte)
            }
            0xA000..=0xBFFF => self.read_cart_ram(addr),
            0xC000..=0xDFFF => self.wram[self.wram_index(addr)],
            _ => 0xFF,
        }
    }

    /// FF55 write (gambatte memory.cpp nontrivial_ff_write case 0x55; the
    /// `hdma_mode` branches mirror `lcd_.hdmaIsEnabled()`).
    pub(super) fn hdma5_write(&mut self, value: u8) {
        // The write always replaces the live length bits — cancelling
        // latches the *written* length with bit 7 set, not the old
        // remaining count (gambatte: `ioamhram_[0x155] = data & 0x7F`
        // before the cancel branch; SameBoy memory.c GB_IO_HDMA5 likewise
        // sets hdma_steps_left first).
        self.hdma5 = value & 0x7F;
        if self.hdma_mode != HdmaMode::Disabled {
            if value & 0x80 == 0 {
                self.hdma5 |= 0x80;
                self.hdma_mode = HdmaMode::Disabled;
            }
            // Bit 7 set while armed: only the length bits change.
        } else if value & 0x80 != 0 {
            // gambatte video.cpp enableHdma: with the LCD off one block
            // copies immediately (flagHdmaReq, SameBoy: `(STAT & 3) == 0
            // && display_state != 7 → hdma_on = true`); with the LCD on a
            // block fires at once only inside the arm window.
            if self.ppu.lcd_enabled() {
                self.hdma_mode = HdmaMode::ArmedLcdOn;
                if self.ppu.hdma_arm_window() {
                    self.vram_dma_req = Some(VramDmaReq::Hblank);
                }
            } else {
                self.hdma_mode = HdmaMode::ArmedLcdOff;
                self.vram_dma_req = Some(VramDmaReq::Hblank);
            }
        } else {
            // General-purpose DMA: requested now, serviced at the next
            // instruction boundary (gambatte flagGdmaReq). Note a stale
            // active-looking FF55 (HBlank arming killed by an LCD
            // disable) reaches this branch too, exactly like upstream.
            self.vram_dma_req = Some(VramDmaReq::Gdma);
        }
    }
}
