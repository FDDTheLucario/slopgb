// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Per-M-cycle machine advance (the clock-master step) + the HALT/STOP core-clock gate. docs/ARCHITECTURE.md §Timing.

use super::*;

impl Interconnect {
    /// Advance the whole machine by one CPU M-cycle (docs/ARCHITECTURE.md
    /// §Timing: timer, OAM DMA engine, PPU dots, APU, serial, joypad; IF bits
    /// OR-ed in as produced). VRAM DMA is *not* serviced here: `Bus::run_dma`
    /// drives it (`service_vram_dma`), since a block steals cycles around
    /// the CPU's own bus access.
    pub(super) fn tick_machine(&mut self) {
        let dots: u64 = if self.double_speed { 2 } else { 4 };
        self.cycles += dots;
        // Read-only diagnostic (GB-CPU-usage meter): the fraction of elapsed
        // cycles spent HALT-gated. Bumped in lockstep with `cycles`; never read
        // by emulation, so it can't perturb the golden output.
        if self.cpu_halted {
            self.halt_cycles += dots;
        }
        let t = self.timer.tick();
        self.irq_fold_timer(t);
        self.oam_dma_tick();
        self.vram_dma_mcycle_head();
        // Advance the M-cycle one CPU cc at a time (cc=1..=4), advancing the
        // PPU per 8-MHz half-dot (2 per dot SS, 1 DS) and folding on the
        // dot-completing half. `cycles` is bumped once above (`dots`), so no
        // per-dot bump here.
        for cc in 1..=4u8 {
            if self.irq_write_lead_repays(cc) {
                continue;
            }
            let half_dots = if self.double_speed { 1 } else { 2 };
            for _ in 0..half_dots {
                let ppu_if = self.ppu.tick_half();
                if self.ppu.dot_completed() {
                    self.fold_ppu_events(ppu_if, cc);
                }
            }
        }
        self.vram_dma_mcycle_tail();
        let div = self.timer.div_counter();
        self.apu.tick(div, self.double_speed);
        let serial_if = self.serial.tick(div);
        self.irq_fold_serial(serial_if);
        self.intf |= self.joypad.take_irq() & IF_MASK;
        // RTC wall time is dot time (2 dots per M-cycle in double speed).
        self.cart.tick_time(dots as u32);
        // The cartridge PHI pin runs at the CPU clock: one pulse per M-cycle
        // in either speed (Pan Docs "Game Boy Camera" timing).
        self.cart.tick_phi();
        self.irq_mcycle_end();
        self.trace_mcycle();
    }

    /// Fold a completed PPU dot's IF bits into IF ([`Self::irq_fold_ppu`]) and
    /// run the VRAM DMA hooks for cc `cc` (1..=4). `ppu_if` is the raw IF the
    /// PPU tick returned. Called by the half-dot loop in `tick_machine` (once
    /// per completed PPU dot).
    pub(super) fn fold_ppu_events(&mut self, ppu_if: u8, cc: u8) {
        self.irq_fold_ppu(ppu_if, cc);
        self.vram_dma_hblank_level(cc);
    }

    /// Gate (true) or ungate (false) the CPU core clock (HALT/STOP).
    ///
    /// The OAM DMA controller runs on that clock while the PPU keeps its
    /// own, so a transfer in progress freezes; the frozen access
    /// ([`Self::oam_dma_frozen_access`]) goes to the PPU, whose MGB OAM scan
    /// shows a glitch derived from it (mooneye
    /// madness/mgb_oam_dma_halt_sprites.s, hardware-verified;
    /// `Ppu::set_oam_dma_freeze`).
    pub fn set_cpu_halted(&mut self, halted: bool) {
        if self.cpu_halted == halted {
            return;
        }
        self.irq_halt_gate_changed(halted);
        if halted {
            self.vram_dma_halt_enter();
        }
        self.engage_halt_gate(halted);
        if !halted {
            self.oam_dma_wake();
            self.vram_dma_unhalt(true);
        }
    }

    /// The raw core-clock gate: freezes the OAM DMA controller and hands
    /// the frozen access to the PPU (see [`Self::set_cpu_halted`] for the
    /// VRAM-DMA hooks layered on top; `Interconnect::stop` drives this
    /// directly because the speed-switch pause sequences them itself).
    pub(super) fn engage_halt_gate(&mut self, halted: bool) {
        self.cpu_halted = halted;
        let freeze = if halted {
            self.oam_dma_frozen_access()
        } else {
            None
        };
        self.ppu.set_oam_dma_freeze(freeze);
    }
}
