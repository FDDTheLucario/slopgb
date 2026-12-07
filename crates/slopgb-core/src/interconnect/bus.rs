// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `impl Bus for Interconnect`: the CPU-facing bus contract. Each
//! read/write/tick advances every peripheral one M-cycle then performs
//! the access; plus interrupt dispatch/ack, halt-wake, STOP, the
//! dispatch reclock, and the instruction-boundary clock flush. Oracle:
//! full mooneye + gbtr matrix.

use super::*;

impl Bus for Interconnect {
    fn read(&mut self, addr: u16) -> u8 {
        // Deferred-commit clock: pay the previous M-cycle's parked debt
        // and park this read's 4 T-cycles.
        let _leading_edge = self.clock.read();
        // Latch the leading-edge (cc+0) value for PPU-positional reads
        // *before* the PPU advances (`None` for non-positional addresses).
        let leading = self.leading_edge_sample(addr);
        // The carried-read peek (armed at the STAT ack in `ack_impl`) is
        // one-shot: `leading_edge_sample`'s FF41 read has now consumed
        // `read_carried` inside `vis_mode_read`, so clear it.
        if addr == 0xFF41 {
            self.ppu.set_read_carried(false);
        }
        self.tick_machine();
        // An opcode fetch samples first and the block follows it in
        // `Bus::run_dma` (see `Bus::fetch`). That is the only seam — a
        // block waits for the instruction in progress, operand and data
        // reads included. mealybug `dma/hdma_timing-C` reads FF55
        // around the block (SCX 1 / SCX 2, both speeds): with the request
        // in the `ldh a,(n)`'s operand cycle the read still finds the block
        // pending; one `nop` later, the request in the opcode fetch, it
        // finds it done. gambatte `hdma_transition_halt_late_unhalt_ldaaimm_
        // hdma_scx1_1`: an `ld a,(nn)` whose first operand cycle takes the
        // request reads its destination uncopied.
        self.maybe_oam_bug(addr, OamBugKind::Read);
        self.check_access(addr, false);
        let trailing = self.read_no_tick(addr);
        // FF0F read-frame peek: the CGB LYC/STAT engine rise lands beyond the
        // cc+0 read, so the raw `intf` misses the deterministically-imminent bit
        // SameBoy's events-first read frame has already folded. Fold it in as a
        // verdict-only value peek (`Ppu::ff0f_stat_peek`, less the LY0 pulse the
        // whole-dot frame set a dot early) — the same VALUE-at-cc+4 shape as the
        // halt-entry peek. `intf` is untouched; the rise still folds at its own dot.
        let trailing = if addr == 0xFF0F {
            (trailing | self.ppu.ff0f_stat_peek()) & !self.ppu.ff0f_ly0_pulse_mask()
        } else {
            trailing
        };
        self.derived_stat_read(addr).or(leading).unwrap_or(trailing)
    }

    fn write(&mut self, addr: u16, value: u8) {
        // Deferred-commit clock: a write commits per its per-model conflict
        // class (`write_conflict`, the SameBoy `cycle_write` map). The commit
        // position is currently discarded (nothing samples it).
        let conflict = self.write_conflict(addr);
        let _commit = self.clock.write(conflict);
        // The CPU drives the data bus during the second half of the write
        // M-cycle (gbctr "Memory access timing"), which the dot-clocked
        // pixel pipeline can observe mid-cycle: stage rendering-register
        // writes with the PPU before ticking. The architectural commit
        // below is unchanged — `Ppu::stage_write` affects only the
        // pipeline's register view (mealybug m3_* mid-mode-3 writes).
        if let 0xFF40 | 0xFF42 | 0xFF43 | 0xFF47..=0xFF4B = addr {
            // Per-register render-frame stage offsets: mid-mode-3
            // SCX/SCY/palette/WX/LCDC land at the render position
            // `stage_write_dots` picks.
            let dots = self.stage_write_dots(addr);
            self.ppu.stage_write(addr, value, dots);
        }
        self.tick_machine();
        // Write-conflict commit: a CGB single-speed WriteCpu-conflict engine
        // write (FF41 STAT / FF0F IF / FF45 LYC) commits its engine-visible
        // effect (`eng_stat`/`intf`/LYC compare) ONE T past the M-cycle boundary
        // in SameBoy (`GB_CONFLICT_WRITE_CPU`), not at the boundary where the
        // whole-M-cycle tick lands `write_no_tick`. At single speed 1 T = 1 dot,
        // so borrow the next M-cycle's first PPU dot here — running this dot's
        // engine tick (folding any co-instant STAT rise into `intf` FIRST)
        // before the write commits — then the next `tick_machine` skips cc 1 to
        // restore phase, landing `write_no_tick` at the WriteCpu dot (D+1).
        // DMG is single-speed with the same 4-dot M-cycle and 1-T WriteCpu
        // commit as CGB single-speed, so the identical whole-dot borrow applies
        // to the DMG FF0F-clear straddle (`m2int_m0irq_scx3_ifw_2`/`_4`,
        // `ly0/lycint152_lyc153irq_ifw_2`). Scoped to FF0F on DMG: the FF41
        // WriteCpu borrow holds on CGB but is a net-negative trade on DMG
        // (`m0enable/lycdisable_ff41_2` inverts — floor-class index), so only
        // the FF0F IF-clear borrow crosses to DMG.
        //
        // No borrow for FF45: with the LCD on the write carries its own lag
        // (`Ppu::write` stages it); with the LCD off it lands at once and
        // nothing compares it (`Ppu::derived_lyc_write`).
        //
        // Double speed: an IF write is committed one dot (two half-dot
        // ticks) after its sample; STAT carries its own lag.
        let borrow = if self.double_speed {
            addr == 0xFF0F && self.ppu.lcd_enabled()
        } else if self.model.is_cgb() {
            matches!(addr, 0xFF0F | 0xFF41)
        } else {
            addr == 0xFF0F
        };
        if borrow {
            let a = self.ppu.tick_half();
            let b = self.ppu.tick_half();
            self.fold_ppu_events(a | b, 1);
            self.eager_wr_borrow = true;
        }
        // Corruption first, then the (mode-blocked) write attempt — during
        // the scan the CPU byte never lands (oam_write_blocked).
        self.maybe_oam_bug(addr, OamBugKind::Write);
        self.check_access(addr, true);
        // Exception break: disabling the LCD outside vblank — sample the *old*
        // LCDC (`write_no_tick` commits the new one below).
        self.check_exc_lcd(addr, value);
        // The CPU drives the cartridge bus for every write that targets it:
        // ROM-area MBC writes, cart RAM, DMG-family WRAM. A write derailed
        // by an OAM DMA conflict never reaches that bus (gambatte
        // `oamdma_src{A000,BF00}_busypushA001_2`: the transfer's next read of
        // absent cart RAM still sees $FF).
        let cart_bus = match addr {
            0x0000..=0x7FFF | 0xA000..=0xBFFF => true,
            0xC000..=0xFDFF => !self.model.is_cgb(),
            _ => false,
        };
        let derailed = self
            .dma_conflict
            .is_some_and(|c| self.in_dma_conflict_area(c.kind, addr));
        if cart_bus && !derailed {
            self.drive_ext_bus(value);
        }
        self.write_no_tick(addr, value);
    }

    fn tick(&mut self) {
        // Deferred-commit clock: an internal M-cycle parks +4 without
        // committing (SameBoy `cycle_no_access`); the next access pays it.
        self.clock.internal();
        self.tick_machine();
    }

    fn tick_addr(&mut self, value: u16) {
        // Deferred-commit clock: the OAM-bug-carrying internal M-cycle (a
        // 16-bit register driven on the address bus) is SameBoy's
        // `cycle_oam_bug` (`sm83_cpu.c:326`), which — unlike `cycle_no_access`
        // — commits the previous debt at the leading edge and reparks 4, just
        // like a read. (Conserves the same 4 T as `internal`; the difference
        // is the commit *phase*, which matters once a later stage samples on
        // this cycle.)
        let _leading_edge = self.clock.read();
        self.tick_machine();
        self.maybe_oam_bug(value, OamBugKind::Write);
    }

    fn read_inc(&mut self, addr: u16) -> u8 {
        // Deferred-commit clock: same leading-edge read as `read`.
        let _leading_edge = self.clock.read();
        // Leading-edge sample (cc+0).
        let leading = self.leading_edge_sample(addr);
        // Mirror `Bus::read`: clear the one-shot carried-read peek once
        // the FF41 read has consumed it.
        if addr == 0xFF41 {
            self.ppu.set_read_carried(false);
        }
        self.tick_machine();
        self.maybe_oam_bug(addr, OamBugKind::ReadIncrease);
        self.check_access(addr, false);
        let trailing = self.read_no_tick(addr);
        self.derived_stat_read(addr).or(leading).unwrap_or(trailing)
    }

    /// Inert unless the live debugger enabled profiling — `prof` is `None` on
    /// every golden/test path, so this records nothing and the emulated state
    /// (and the fingerprint) is byte-identical.
    fn profile_pc(&mut self, pc: u16) {
        // CDL: mark the executed instruction's opcode byte as code (X=4). Operand
        // bytes are marked R by the fetch read path (acceptable over-approx).
        // `None` when the log is off → no-op, so golden is byte-identical.
        self.cdl_mark(pc, 4);
        if let Some(m) = &mut self.prof {
            let count = m.entry(pc).or_insert(0);
            let first_seen = *count == 0;
            *count += 1;
            // Break mode: remember an address's first execution so the free run
            // can halt there (consumed by `take_prof_break_hit`).
            if first_seen && self.prof_break {
                self.prof_break_hit = Some(pc);
            }
        }
    }

    /// Inert unless an opcode exception was armed (`exc_mask == 0` on every
    /// golden/test path), so this is byte-identical there.
    fn check_exec(&mut self, pc: u16, opcode: u8) {
        self.exec_exception(pc, opcode);
    }

    fn check_incdec16(&mut self, addr: u16) {
        self.incdec16_exception(addr);
    }

    fn pending(&self) -> u8 {
        self.intf & self.ie & IF_MASK
    }

    fn ie(&self) -> u8 {
        self.ie & IF_MASK
    }

    fn iflags(&self) -> u8 {
        self.intf & IF_MASK
    }

    fn pending_halt_wake_mid(&mut self) -> u8 {
        self.halt_wake_mid_impl()
    }

    fn pending_halt_wake(&self) -> u8 {
        self.halt_wake_impl()
    }

    fn run_dma(&mut self) {
        self.service_vram_dma();
    }

    fn fetch(&mut self, addr: u16) -> u8 {
        self.hdma_opcode_fetch = true;
        let v = self.read(addr);
        self.hdma_opcode_fetch = false;
        v
    }

    fn refetch(&mut self, addr: u16, _current: u8) -> u8 {
        self.read_no_tick(addr)
    }

    fn set_dispatching(&mut self, on: bool) {
        self.dma_dispatch_hold = on;
    }

    fn ack(&mut self, bit: u8) {
        self.ack_impl(bit)
    }

    fn stop(&mut self, skipped_addr: u16, interrupt_pending: bool) -> bool {
        self.stop_impl(skipped_addr, interrupt_pending)
    }

    fn halt_prefetch_held(&mut self) -> bool {
        self.halt_pc_held = self.cpu_halted && self.halt_hdma == HaltHdmaState::Requested;
        self.halt_pc_held
    }

    fn stop_operand_kept(&mut self) -> Option<u8> {
        self.stop_operand_kept.take()
    }

    fn set_halted(&mut self, halted: bool) {
        self.set_cpu_halted(halted);
    }

    fn pending_halt_entry(&mut self) -> u8 {
        let w = self.halt_entry_impl();
        if w != 0 && self.model.is_cgb() {
            self.halt_exit_gate = 2;
        }
        w
    }

    fn halt_entry_rewind(&mut self) -> bool {
        self.halt_entry_rewind_impl()
    }

    fn flush_pending(&mut self) {
        // Instruction boundary: drain the deferred-commit clock's parked debt
        // (SameBoy `flush_pending_cycles`), keeping `clock.now()` exact at
        // boundaries for the leading-edge sampling.
        self.clock.flush();
    }
}
