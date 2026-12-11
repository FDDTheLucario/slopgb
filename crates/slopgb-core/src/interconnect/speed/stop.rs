// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! STOP and the CGB speed switch (docs/rederivation/interrupts-halt-stop.md
//! "STOP"), a second `impl Interconnect` block of `speed.rs`. `F` is the STOP
//! opcode's fetch, `F+1` the M-cycle after it, `P1`.. the pause's M-cycles.

use super::*;
use crate::interconnect::hdma::Request;

impl Interconnect {
    /// `Bus::stop`: the CPU executed STOP, `skipped_addr` being the byte
    /// after the opcode and `interrupt_pending` the caller's `IE & IF != 0`
    /// sample. Returns true when an armed CGB speed switch was performed
    /// (its pause ticks the machine), false for the plain stop mode, after
    /// which the CPU sleeps until `IE AND IF`. Either way the divider is
    /// cleared (Pan Docs STOP flowchart); without a pending interrupt the
    /// skipped byte's M-cycle runs first.
    pub(in crate::interconnect) fn stop_impl(
        &mut self,
        skipped_addr: u16,
        interrupt_pending: bool,
    ) -> bool {
        self.vram_dma_stop_begin();
        if !(self.cgb_mode && self.key1_armed) {
            if !interrupt_pending {
                self.tick_machine();
            }
            self.stop_div_clear(false);
            self.vram_dma_stop_unswitched();
            return false;
        }
        self.key1_armed = false;
        let entering = !self.double_speed;
        if interrupt_pending {
            self.switch_at_once(entering);
        } else {
            self.switch_with_pause(skipped_addr, entering);
        }
        true
    }

    /// An armed switch with an interrupt pending: no pause, the CPU runs at
    /// the new speed from `F+1`, and the divider clear lands at the end of
    /// the dispatch's first M-cycle (CPU CGB C), or of one extra new-speed
    /// M-cycle inside STOP (CPU CGB E; the AGB arm is oracle only: no
    /// AGB row or document; `spsw-interrupts-cgbE` run on an AGB would settle
    /// it). Age `spsw-interrupts-cgbBC` / `-cgbE` "immediate interrupt"
    /// ladders, each passing only on its own revision. The PPU and the APU
    /// keep their phase against the CPU: no pause, no held dot.
    fn switch_at_once(&mut self, entering: bool) {
        self.vram_dma_stop_no_pause();
        self.set_speed(entering);
        if self.ppu.later_revision() {
            self.tick_machine();
            self.irq.div_clear_due = 1;
        } else {
            self.irq.div_clear_due = 2;
        }
    }

    /// An armed switch with nothing pending: `F+1`, the divider clear, the
    /// pause, the release.
    ///
    /// Entering, `F+1` and `P1` run at single speed and the rest of the pause
    /// at double speed; leaving, double speed ends before `F+1`. With the LCD
    /// on the PPU then takes the switch's half-dot shift
    /// (`Ppu::derived_switch_hd`): entering, 2 dots at the release; leaving, it
    /// is held one dot in `P2`. That puts the first fetch 65545 / 131080 dots
    /// after `F`'s sample, as the `speedchange` STAT and LY rows and the
    /// `lcd_offset` grids require (spec "Release").
    fn switch_with_pause(&mut self, skipped_addr: u16, entering: bool) {
        if !entering {
            self.set_speed(false);
        }
        self.tick_machine();
        // A VRAM DMA block request `F+1` latched keeps the operand to run as
        // an opcode after the pause (`Self::vram_dma_stop_operand`).
        if self.vram_dma.request == Request::Block {
            let operand = self.read_no_tick(skipped_addr);
            self.vram_dma_stop_operand(operand, true, entering);
        }
        self.stop_div_clear(!entering);
        self.engage_halt_gate(true);
        let shift = self.ppu.derived_switch_hd(entering);
        if !entering {
            self.apu.leave_double_speed();
        }
        let full = self.run_pause(entering, shift.is_some());
        self.release(entering, shift);
        // The LCD half-dot count's switch step (oracle only): 4 half-dots,
        // except for a full pause leaving with the LCD on, whose held dot is
        // the whole of it.
        let step = if !entering && shift.is_some() && full {
            0
        } else {
            4
        };
        let count = self.ppu.lcd_half_dots();
        self.ppu.set_lcd_half_dots(count + step);
        self.engage_halt_gate(false);
        self.vram_dma_unhalt(false);
    }

    /// The pause: [`PAUSE_MCYCLES`] machine M-cycles after the clear, cut
    /// short by `IE AND IF` with no wake lag: the M-cycle whose tick sets the
    /// flag ends it (age `caution/spsw-interrupts-cgbBC` / `-cgbE` timer
    /// cases: the handler's DIV reads after `DELAY` 6 and 7 give `0F` and
    /// `10`, which a halted CGB's one-M-cycle lag moves; both revisions),
    /// though not while a VRAM DMA block it carries is copying
    /// (`Self::vram_dma_pause_copying`). The VRAM DMA engine's pause hook
    /// runs after `P1` and the new speed, before that check
    /// (`Self::vram_dma_stop_pause`). Returns whether the pause ran to its
    /// end.
    fn run_pause(&mut self, entering: bool, lcd_on: bool) -> bool {
        let start = self.irq.mcycles;
        loop {
            let k = self.irq.mcycles.wrapping_sub(start);
            if k >= PAUSE_MCYCLES {
                return true;
            }
            if k == 1 && !entering && lcd_on {
                // The PPU is held one dot (`Ppu::derived_switch_hd`).
                self.irq.lead_steps = 1;
            }
            // The first double-speed M-cycle is two dots longer for the APU
            // (`Apu::set_double_speed_lag`).
            self.apu.set_double_speed_lag(entering && k == 1);
            self.tick_machine();
            self.apu.set_double_speed_lag(false);
            if k == 0 {
                if entering {
                    self.set_speed(true);
                }
                self.vram_dma_stop_pause(entering);
            }
            if self.intf & self.ie & IF_MASK != 0 && !self.vram_dma_pause_copying() {
                return false;
            }
        }
    }

    /// The release: entering with the LCD on, the PPU and the cycle count
    /// take the switch's 2 dots; leaving with the LCD off, the CPU realigns
    /// by 6 half-dots when the LCD half-dot count reads 4, else by 2. No row
    /// sees the realignment (spec "LCD off": the enable re-anchors the
    /// PPU); the oracle's cycle count does.
    fn release(&mut self, entering: bool, shift: Option<i8>) {
        let half_dots = match (entering, shift) {
            (true, Some(hd)) => hd.unsigned_abs(),
            (false, None) if self.ppu.lcd_half_dots() == 4 => 6,
            (false, None) => 2,
            _ => return,
        };
        self.cycles += u64::from(half_dots / 2);
        for _ in 0..half_dots {
            let ppu_if = self.ppu.tick_half();
            if self.ppu.dot_completed() {
                self.fold_ppu_events(ppu_if, 4);
            }
        }
    }

    /// How far the divider's carry reaches into the STOP reset: on the later
    /// revisions (`Ppu::later_revision`) the reset outruns it below the
    /// 262 kHz tap ([`STOP_CARRY_REACH_CGB_E`]).
    fn stop_carry_reach(&self) -> u16 {
        if self.ppu.later_revision() {
            STOP_CARRY_REACH_CGB_E
        } else {
            STOP_CARRY_REACH
        }
    }

    /// STOP's divider clear at the end of the M-cycle just ticked, its
    /// falling-edge check seeing the divider one M-cycle further on
    /// (`Timer::stop_div_reset_next_cycle`: age `spsw-tima` `TEST_INC_EDGE`,
    /// `speedchange{,2}_tima0{0,1,2,3}*`). `leaving` double speed, the frame
    /// sequencer takes no edge from it (`Apu::div_write_switching`).
    fn stop_div_clear(&mut self, leaving: bool) {
        self.stop_div_side_effects(leaving);
        let reach = self.stop_carry_reach();
        self.timer.stop_div_reset_next_cycle(reach);
    }

    /// An immediate switch's clear, applied in the M-cycle after its own
    /// once the divider has stepped through it: the check sees that step and
    /// the counter restarts at its end.
    pub(in crate::interconnect) fn stop_div_clear_late(&mut self) {
        // Only an immediate switch defers it, and that switch has already
        // changed speed.
        self.stop_div_side_effects(!self.double_speed);
        let reach = self.stop_carry_reach();
        self.timer.stop_div_reset(reach);
    }

    /// The divider clear's edges into the serial clock and the frame
    /// sequencer, before the counter restarts.
    fn stop_div_side_effects(&mut self, leaving: bool) {
        let iff = self.serial.div_write(self.timer.div_counter());
        self.intf |= iff & IF_MASK;
        if leaving {
            self.apu.div_write_switching();
        } else {
            self.apu.div_write(self.double_speed);
        }
    }

    fn set_speed(&mut self, double_speed: bool) {
        self.double_speed = double_speed;
        self.ppu.set_double_speed(double_speed);
    }
}
