// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! CGB speed-switch / halt-wake / dispatch engine bodies (the `Bus` trait
//! impl in the parent delegates here — a trait impl cannot split across
//! files; CLAUDE.md <1000-line cap). Holds `stop` (the STOP dance: gambatte
//! pause + the leave advance + the exit-table latches), the halt-wake
//! samplers, the IF ack (per-source ack windows), the dispatch retime
//! (carried-read arming) and the halt-entry view.

use super::*;

impl Interconnect {
    pub(super) fn halt_wake_mid_impl(&mut self) -> u8 {
        let mut w = self.pending_halt_wake();
        // DMG: the M-cycle after HALT's prefetch wakes only
        // on a flag that stood when the prefetch ended. The mode-0 rise at
        // `p (258, 259]` (SCX 3) wakes a HALT whose prefetch sampled at
        // `p = 254` on the M-cycle sampling at 262, and one whose prefetch
        // sampled at 258 an M-cycle later, at 266
        // (`halt/late_m0irq_halt_m0stat_scx3_{1b,1c}` against `_{2a,2b}`,
        // `late_m0int_halt_m0stat_scx3_*` likewise).
        let entry = std::mem::take(&mut self.halt_entry_if);
        if entry != 0 {
            w &= entry;
        }
        w
    }

    pub(super) fn halt_wake_impl(&self) -> u8 {
        // The halt-exit logic samples IE & IF *within* the M-cycle, not at
        // its end (SameBoy sm83_cpu.c `GB_cpu_run`: DMG samples mid-cycle
        // after 2 of 4 T-cycles, CGB/AGB at the start of the cycle), so a
        // timer reload + IF commit — which lands on the last T-substep
        // under the hardware DIV phase (div ≡ 0 mod 4 at boundaries) — is
        // missed until the next cycle: the halt wake comes one M-cycle
        // later than a running-CPU dispatch would (gambatte tima/tc*_irq_*
        // on both models; wilbertpol timer_if rounds 5/6 vs 3/4).
        //
        // The STAT bit joins the mask per event, not wholesale: the PPU
        // flags its second-half IF commits (line-start OAM pulses, mode-0
        // rises on dots ≡ 3,0 mod 4) via `Ppu::take_stat_halt_late`, which
        // ORs IF_STAT into `if_late` for exactly those cycles — the
        // gbmicrotest int_oam_*/int_hblank_halt_scx* grids and the
        // mooneye/wilbertpol hblank halt groupings pin the law, while
        // first-half STAT commits and the vblank IF stay live
        // (halt_ime1_timing2-GS, vblank, DMG). The known unmodelled
        // remainder is the CGB/AGB start-of-cycle staleness for first-half
        // PPU commits (halt_ime1_timing2-GS's "fail: CGB, AGB, AGS";
        // gambatte halt/*_cgb04c split rows): closing it needs a per-model
        // widening of the halt-late mask.
        (self.intf & !self.if_late) & self.ie & IF_MASK
    }

    pub(super) fn ack_impl(&mut self, bit: u8) {
        self.intf &= !(1 << bit);
        // gambatte Memory::ackIrq syncs the acked bit's source a few
        // T-cycles past the ack point before clearing, so a hardware
        // re-set landing just after the dispatch's IF clear is consumed
        // by it (see the `ack_squash_*` field docs for the window
        // derivation and the pinning ROMs).
        match bit {
            0 | 1 => {
                self.ack_squash_mask = 1 << bit;
                self.ack_squash_ticks = 0;
                // SameBoy clears IF two T-cycles into the PC-low push's
                // M-cycle (sm83_cpu.c: `pending_cycles -= 2`, flush, then the
                // `&= ~(1 << bit)`), with no source re-sync window: a
                // STAT/VBlank rise past that instant is DELIVERED and re-sets
                // IF (the six `late_*_retrigger` `_1` rows, want E2), while a
                // rise at or before it folded during the dispatch advance and
                // the clear consumes it (their `_2` siblings, want E0). This
                // acknowledge runs at the push's commit, so the window is the
                // remaining two T-cycles — 2 dots single speed, 1 in double
                // speed.
                self.ack_squash_dots = if self.double_speed { 1 } else { 2 };
                // Carried-read peek: arm `read_carried` for a STAT OAM/HBlank ISR
                // so the handler's first FF41 mode read takes the source's
                // read-position carry (`isr_read_carry_hd`). Cleared one-shot after
                // the FF41 read in `Bus::read`.
                if bit == 1 && (self.ppu.stat_rise_oam() || self.ppu.stat_rise_m0()) {
                    self.ppu.set_read_carried(true);
                }
            }
            2 | 3 => {
                // updateTimaIrq(cc + 2 + isCgb()) / updateSerial(cc + 3 +
                // isCgb()): with the timer IF on the last T-substep and
                // the serial IF on the DIV-edge boundary, both windows
                // cover the set produced by the machine tick after this
                // acknowledge on CGB/AGB and none of it on the DMG family.
                self.ack_squash_mask = 1 << bit;
                self.ack_squash_ticks = u8::from(self.model.is_cgb());
                self.ack_squash_dots = 0;
            }
            _ => {}
        }
    }

    /// STOP's operand M-cycle: the read of the byte after the opcode. Returns
    /// the HBlank-DMA request that cycle took, if the switch keeps it.
    fn stop_operand_cycle(
        &mut self,
        skipped_addr: u16,
        switching: bool,
        entering_ds: bool,
    ) -> Option<VramDmaReq> {
        self.tick_machine();
        self.maybe_oam_bug(skipped_addr, OamBugKind::Read);
        let operand = self.read_no_tick(skipped_addr);
        // A block flagged by this M-cycle is pending at the STOP and
        // survives the pause, while one flagged a cycle later is suppressed.
        // The cycle runs at the OLD speed, so leaving double speed it is only
        // the first half of this (already single-speed) read; its end is
        // inclusive (`hdma_late_m3speedchange_*_scx1_2` trigger on it and
        // want the block).
        let stop_cycle_end = if entering_ds { END_PHASE } else { MID_PHASE };
        if !switching || !self.hdma_trigger_edge.is_some_and(|e| e <= stop_cycle_end) {
            return None;
        }
        let own = self.vram_dma_req.take();
        // With an HBlank-DMA request meeting the operand's
        // M-cycle, the operand is not skipped: it runs as an opcode after
        // the pause, as read here. `dma/hdma_late_m3speedchange_inc_scx1_
        // {1,2,3}` (`stop` with operand `inc a`, the STOP one M-cycle later
        // per rung) leave A = 1, 2, 1, and `hdma_late_speedchange_inc_scx1_
        // ds_{1,2,3}` the same leaving double speed. It costs an M-cycle:
        // `hdma_late_m3speedchange_ly_scx1_{3,4}` see LY change one M-cycle
        // of post-switch stream earlier than the neighbouring rungs' spacing
        // gives, and `hdma_transition_speedchange_oamdma` finds a running
        // OAM DMA one byte further on. The value is this cycle's:
        // `hdma_transition_speedchange_7fffstop_inc` runs the `inc a` at
        // $8000 although VRAM reads $FF (mode 3) when the pause ends.
        if own.is_some() {
            self.stop_operand_kept = Some(operand);
        }
        own
    }

    /// How far the carry has come when STOP's reset lands on the divider's
    /// step (`Timer::stop_div_reset`).
    fn stop_carry_reach(&self) -> u16 {
        if self.ppu.later_revision() {
            crate::timer::STOP_CARRY_REACH_CGB_E
        } else {
            crate::timer::STOP_CARRY_REACH
        }
    }

    /// STOP's DIV reset with no interrupt pending. STOP resets DIV on every
    /// model (Pan Docs "FF04 — DIV"). The reset lands on the divider's step
    /// at the end of the M-cycle after the operand read, the second after
    /// the `stop` fetch, on CPU CGB B, C and E alike. The pause is counted
    /// from the reset (age `spsw-div-cgbBCE`: DIV rolls 64 M-cycles after the
    /// CPU resumes whatever the divider held), so the reset is applied here,
    /// at the end of the operand read, with that M-cycle's step run first
    /// (`Timer::stop_div_reset_next_cycle`). The APU's frame-sequencer tap is
    /// above the carry's reach on that step and falls only if it is high
    /// before it (`Apu::div_write`: gambatte `speedchange_ch2_nr52_1a`, the
    /// step raising the tap, still reads channel 2 on; in `_2b`, the STOP an
    /// M-cycle later, the reset has stepped the frame sequencer).
    fn stop_div_reset(&mut self, leaving_ds: bool) {
        if leaving_ds {
            self.apu.div_write_switching();
        } else {
            self.apu.div_write(self.double_speed);
        }
        self.timer
            .stop_div_reset_next_cycle(self.stop_carry_reach());
    }

    /// End of an M-cycle: the DIV reset of a speed switch taken with IE & IF
    /// pending. That switch has no operand read and no pause, so the CPU sees
    /// the reset directly. It keeps the instant it has without an interrupt,
    /// the divider's step at the end of the second M-cycle after the `stop`
    /// fetch: age `caution/spsw-interrupts-cgbBC` reads DIV (and a 16 kHz
    /// TIMA) roll on the 66th M-cycle after the fetch and not on the 65th,
    /// for each IF bit and both directions. The `-cgbE` build's handler sees
    /// the roll one M-cycle sooner, and its 16 kHz timer is clocked by a
    /// reset whose tap rose on the first M-cycle's step — which CPU CGB E's
    /// carry does not reach on the reset's own step
    /// (`timer::STOP_CARRY_REACH_CGB_E`). So the reset is where it is on
    /// B/C and CPU CGB E's handler starts one M-cycle later (`stop_impl`; no
    /// AGB capture: it is given CPU CGB E's). The APU sees the tap it had at
    /// the STOP.
    pub(super) fn stop_div_reset_step(&mut self) {
        if self.stop_div_reset_in == 0 {
            return;
        }
        self.stop_div_reset_in -= 1;
        if self.stop_div_reset_in == 0 {
            if self.double_speed {
                self.apu.div_write(false);
            } else {
                self.apu.div_write_switching();
            }
            self.timer.stop_div_reset(self.stop_carry_reach());
        }
    }

    pub(super) fn stop_impl(&mut self, skipped_addr: u16, interrupt_pending: bool) -> bool {
        let switching = self.cgb_mode && self.key1_armed;
        let entering_ds = switching && !self.double_speed;
        // Pin the post-switch exit-table anchor: the FIRST LCD-on
        // switching STOP since the last enable classifies the dance
        // (mid-frame speedchange anchor vs the VBlank/boot prologue frame).
        if switching {
            self.ppu.note_switch_stop();
        }
        // gambatte Memory::stop snapshots the HDMA situation at the
        // pre-read cc: a block request still pending when STOP executes
        // (flagged mid-instruction — no boundary came) is deferred when
        // leaving double speed (haltHdmaState_ = hdma_requested +
        // ackDmaReq) but stays flagged when entering it, firing *inside*
        // the pause where the gated core clock aborts the HBlank transfer
        // with the count latched (dma()'s halted path; pinned by
        // hdma_transition_speedchange_hdmalen*_hdma5 → $80|len vs
        // hdma_late_m3speedchange_hdma5_*_ds_1 → still active).
        let in_window = self.hdma_mode == HdmaMode::ArmedLcdOn && self.ppu.hdma_period();
        let mut pending_req = self.vram_dma_req.take();
        if switching && !entering_ds {
            // Leaving double speed: the PPU/APU re-pace from the cycle
            // right after the STOP opcode fetch (gambatte lcd_/psg_
            // .speedChange at cc_ = cc + 8 * !isDoubleSpeed(): offset 0
            // leaving, +8 entering), so the toggle precedes the
            // skipped-byte read below; entering double speed it lands
            // after the read + internal cycle instead.
            self.double_speed = false;
            self.ppu.set_double_speed(false);
            // The APU re-anchors its 2 MHz granule grid one CPU cycle behind
            // the CPU's counter in this direction only (`Apu::leave_double_
            // speed`); entering double speed re-paces with a whole extra
            // granule instead (`Apu::set_double_speed_lag`, below).
            self.apu.leave_double_speed();
        }
        if !interrupt_pending {
            // The skipped byte costs one real read M-cycle (SameBoy
            // stop(): `cycle_read(gb, gb->pc++)`, gated on no pending
            // interrupt). The value is discarded; the address still
            // drives the bus (OAM bug).
            let own = self.stop_operand_cycle(skipped_addr, switching, entering_ds);
            pending_req = pending_req.or(own);
        }
        if switching && interrupt_pending {
            // No operand read and no pause; the DIV reset keeps its instant, two M-cycles on (`stop_div_reset_step`).
            self.stop_div_reset_in = 2;
        } else {
            self.stop_div_reset(switching && !entering_ds);
        }
        if !switching {
            // Deep stop: hand a still-pending block request back — the
            // CPU's stop idle engages the halt gate, which defers it
            // (gambatte's non-switch stop path calls Memory::halt).
            self.vram_dma_req = pending_req.or(self.vram_dma_req);
            return false;
        }
        self.key1_armed = false;
        if interrupt_pending {
            // With IE & IF pending the switch has no skipped-byte read and
            // no pause (SameBoy stop() gates the halt countdown on
            // !interrupt_pending; age caution/spsw-interrupts).
            if entering_ds {
                self.double_speed = true;
                self.ppu.set_double_speed(true);
            }
            self.vram_dma_req = pending_req.or(self.vram_dma_req);
            if self.ppu.later_revision() {
                // CPU CGB E goes on one M-cycle later (`stop_div_reset_step`).
                self.tick_machine();
            }
            return true;
        }
        // The OAM DMA controller freezes after the read cycle (gambatte
        // Memory::stop: updateOamDma(cc + 4), then intreq_.halt()); the
        // halt-hdma snapshot below is installed first so the wake path
        // can re-evaluate it.
        self.halt_hdma = if pending_req.is_some() && !entering_ds {
            HaltHdmaState::Requested
        } else if in_window {
            HaltHdmaState::High
        } else {
            HaltHdmaState::Low
        };
        self.engage_halt_gate(true);
        // One internal M-cycle before the pause (gambatte Memory::stop
        // returns cc + 8: the operand read plus one cycle), still at the
        // old PPU/APU pace when entering double speed.
        self.tick_machine();
        if entering_ds {
            self.double_speed = true;
            self.ppu.set_double_speed(true);
            // The APU's divider re-paces one machine cycle after the CPU and
            // PPU, so the first cycle of the pause below still divides for
            // single speed (`Apu::set_double_speed_lag`).
            self.apu.set_double_speed_lag(true);
        }
        // Mode-0 entries seen by the two cycles above never flag a block:
        // gambatte defers all LCD events into the pause, where the halted
        // gate suppresses the flag; the live window is re-checked at wake.
        self.vram_dma_req = None;
        // The pause: the CPU sleeps for 0x7FFF more M-cycles on the *new*
        // clock — with the read + internal cycles that totals 0x8001
        // M-cycles ≙ gambatte's unhalt event at cc + 0x20000 + 4 (cc
        // counts 4 per M-cycle at either speed) — while PPU/APU/timer run
        // on. IE & IF != 0 ends it early, exactly like halt mode
        // (gambatte's pause *is* a halt: the halted intevent_interrupts
        // path unhalts; SameBoy keeps gb->halted under
        // speed_switch_halt_countdown). SameBoy's 0x20008 countdown runs on
        // CPU T-cycles at the new speed (sm83_cpu.c stop(), timing.c
        // GB_advance_cycles decrements it before the speed scale), so it
        // doubles in dots when leaving double speed too; with its 5-T PPU
        // freeze it lands the next fetch on the same M-cycle-start instant
        // as this pause does — leaving, with the k = 2 advance below.
        let dots_per_m: u64 = if self.double_speed { 2 } else { 4 };
        let target = self.cycles + 0x7FFF * dots_per_m;
        if entering_ds && pending_req.is_some() {
            // The surviving block request fires at the first event check
            // inside the pause: the halted service aborts the transfer
            // (see run_vram_dma). Its stall counts toward the pause.
            self.vram_dma_req = pending_req;
            self.run_vram_dma();
        }
        // A negative advance is the PPU standing still at the start of the
        // pause. A pause that never ticks (IE & IF already raised at the
        // STOP) drops that hold: the PPU grid of a switch with an interrupt
        // pending is not modelled.
        let derived_k = self.ppu.derived_switch_hd(entering_ds);
        let mut hold = derived_k.map_or(0, |k| k.min(0).unsigned_abs());
        while self.cycles < target && self.intf & self.ie & IF_MASK == 0 {
            self.tick_machine_ppu_held(hold);
            hold = 0;
        }
        // The APU's re-pace lag covers the pause's first cycle only; a pause
        // that never ticked (IE & IF already raised) leaves none behind.
        self.apu.set_double_speed_lag(false);
        // Post-switch CPU↔PPU realignment, in 8 MHz half-dots. LCD on: K is
        // `derived_switch_hd` — +4 entering; leaving, 0 here, the -2 being
        // the held dot at the pause's start above. LCD off: entering 0,
        // leaving 2, or 6 where the `sb_dsa8` shadow of SameBoy's
        // `double_speed_alignment` reads 4.
        {
            let k = if let Some(k) = derived_k {
                k.max(0) as u64
            } else if entering_ds {
                0
            } else if self.ppu.sb_dsa() & 7 == 4 {
                6
            } else {
                2
            };
            // Record the leave for the post-switch exit table (LCD checked
            // at the pause-end instant, so an LCD-off leave stays excluded).
            if !entering_ds {
                self.ppu.note_switch_leave(self.ppu.derived_leave_class());
            }
            for _ in 0..k {
                let ppu_if = self.ppu.tick_half();
                if self.ppu.dot_completed() {
                    self.fold_ppu_events(ppu_if, 4);
                    self.cycles += 1;
                }
            }
            // Every switching STOP's pause (enter AND leave) leaves the
            // alignment shadow −4 mod 8 of SameBoy's (pause-length + freeze
            // withholding delta; pinned by the offset1/offset2/offset3 dsa
            // values). Applied AFTER the k-advance so the NEXT leave reads the
            // corrected alignment.
            self.ppu.dsa_pause_correction();
        }
        self.engage_halt_gate(false);
        self.vram_dma_unhalt(false);
        // An HBlank starting in the first M-cycle after the pause starts no
        // block. `dma/hdma_m0speedchange_late_m3wakeup_scx{1,2}_{1,2}` end
        // the pause around the mode-0 start with two blocks armed and read
        // FF55 three M-cycles on: `_1` reads $FF at both SCX (the HBlank is
        // at least one M-cycle after the pause, and its block ran), `_2`,
        // four dots later, $00 at both — at SCX 1 the HBlank began under the
        // pause, at SCX 2 one dot later, inside this M-cycle.
        self.halt_exit_gate = 1;
        true
    }

    pub(super) fn halt_entry_impl(&mut self) -> u8 {
        // SameBoy's `halt()` checks IE & IF *after* the prefetch `cycle_read`
        // advanced the machine through the HALT fetch M-cycle (t0+4)
        // (sm83_cpu.c:1036-1058). A mode-0 rise landing inside the fetch M-cycle
        // therefore arms SameBoy's halt-bug (no halt; the following byte runs
        // twice), while slopgb's t0 entry sample below misses it and would wake
        // one M-cycle short. DMG + single-speed CGB; double speed keeps the
        // plain masks (its 2-dot M grid re-frames the rise).
        let mut w = self.pending();
        // The entry sample sits at t0 — 4 dots before SameBoy's post-fetch view —
        // so a mode-0 rise landing inside the fetch M-cycle is invisible, the
        // rewind does not arm, and the post-wake stream runs one halt round early
        // (`late_m0int_halt_m0stat_*`). Fold the rise in as a VALUE peek at t0+4
        // rather than advancing: advancing would tick the timers 4 T early (the
        // TIMA-counted `int_hblank_halt` rows pin that).
        //
        // DMG-scoped. CGB stays on the t0 sample: the same peek there would arm
        // the entry view for the `_3b` skip-path
        // (`late_m0int_halt_m0stat_scx3_3b` [Cgb], want out2) but regresses
        // another CGB case.
        if (!self.model.is_cgb() || !self.double_speed)
            && self.ie & IF_STAT_BIT != 0
            && self.ppu.stat_m0_rise_within(4)
        {
            w |= IF_STAT_BIT;
        }
        w
    }

    pub(super) fn halt_entry_rewind_impl(&mut self) -> bool {
        // The IME=1 halt-entry rewind (SameBoy `halt()`), DMG/CGB-single-speed
        // scoped like the entry check — SameBoy's own halt semantics.
        if self.model.is_cgb() && self.double_speed {
            return false;
        }
        self.halt_entry_impl() != 0
    }
}
