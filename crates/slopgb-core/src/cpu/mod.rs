// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! SM83 CPU core: registers, decode/execute, interrupt dispatch.
//!
//! The CPU is the machine's clock master. Every memory access it performs is
//! one M-cycle; internal cycles with no bus access call [`Bus::tick`]. The
//! `Bus` implementation advances every peripheral by one M-cycle at the
//! *start* of each of these calls, then performs the access. The CPU itself
//! never counts time beyond issuing these calls.

mod execute;
mod registers;

pub use registers::{Registers, flags};

use crate::model::Model;

/// One M-cycle granular view of the rest of the machine, as seen by the CPU.
///
/// Contract (see docs/ARCHITECTURE.md §Timing):
/// * Each of [`read`](Bus::read), [`write`](Bus::write), [`tick`](Bus::tick)
///   and their OAM-bug-carrying variants [`tick_addr`](Bus::tick_addr) /
///   [`read_inc`](Bus::read_inc) advances the machine by exactly one
///   M-cycle, then performs the access (if any).
/// * The access part of [`read`](Bus::read) must have no side effects
///   beyond the DMG OAM corruption bug (any $FE00-$FEFF access during the
///   mode-2 OAM scan corrupts OAM — Pan Docs "OAM Corruption Bug");
///   otherwise a read may differ from [`tick`](Bus::tick) only in the
///   value it returns. The halted CPU issues a discarded read of PC every
///   idle M-cycle (see `execute::step`); after HALT's prefetch these stand
///   for M-cycles of a gated core clock, so while the gate is on the
///   interconnect gives them no bus effect: no OAM bug, no cartridge-bus
///   drive (see `Interconnect::set_cpu_halted`).
/// * [`pending`](Bus::pending) and [`ack`](Bus::ack) take no time.
pub trait Bus {
    /// One M-cycle ending in a memory read.
    fn read(&mut self, addr: u16) -> u8;
    /// One M-cycle ending in a memory write.
    fn write(&mut self, addr: u16, value: u8);
    /// One M-cycle with no memory access.
    fn tick(&mut self);
    /// One M-cycle with no memory access, but with `value` — a 16-bit
    /// register the SM83's 16-bit increment/decrement unit operates on
    /// this cycle (INC rr/DEC rr, the PUSH/CALL/RST pre-push cycle's SP,
    /// LD SP,HL's HL) — driven onto the address bus. A value in
    /// $FE00-$FEFF during a DMG-family mode-2 OAM scan triggers the OAM
    /// corruption bug's write pattern (Pan Docs "OAM Corruption Bug");
    /// otherwise identical to [`tick`](Bus::tick), which is the default.
    fn tick_addr(&mut self, _value: u16) {
        self.tick();
    }
    /// One M-cycle ending in a memory read whose address register is
    /// incremented/decremented by the 16-bit inc/dec unit in the same
    /// cycle (POP/RET reads via SP, LD A,(HL+)/(HL-)). A $FE00-$FEFF
    /// address during a DMG-family mode-2 OAM scan triggers the OAM
    /// corruption bug's "read during increase" pattern instead of the
    /// plain read pattern; otherwise identical to [`read`](Bus::read),
    /// which is the default.
    fn read_inc(&mut self, addr: u16) -> u8 {
        self.read(addr)
    }
    /// Record that the instruction at `pc` is about to execute — the execution
    /// profiler's per-PC tally hook (MB5). Takes no emulated time and has no
    /// architectural effect. The default is a no-op; only the real
    /// [`Interconnect`](crate::interconnect::Interconnect) bus implements it,
    /// and even there it is inert unless profiling was explicitly enabled, so a
    /// golden/test run is byte-identical.
    fn profile_pc(&mut self, _pc: u16) {}
    /// Check the instruction at `pc` (opcode `opcode`, about to execute) against
    /// the debugger exception-break mask (bgb's Options → Exceptions: break on
    /// `LD B,B` / invalid opcode). Takes no time and has no architectural
    /// effect. The default is a no-op; only the real
    /// [`Interconnect`](crate::interconnect::Interconnect) implements it, and
    /// even there it is inert unless an exception was armed, so a golden/test
    /// run is byte-identical.
    fn check_exec(&mut self, _pc: u16, _opcode: u8) {}
    /// Check a 16-bit `INC rr`/`DEC rr` whose pre-op register value `addr` rides
    /// the bus this cycle against the exception-break mask (bgb's "break on 16
    /// bits inc/dec FE00-FEFF"). No time, no architectural effect; the default is
    /// a no-op and the real bus is inert unless that exception is armed, so a
    /// golden/test run is byte-identical.
    fn check_incdec16(&mut self, _addr: u16) {}
    /// `IF & IE & 0x1F` right now. Takes no time.
    fn pending(&self) -> u8;
    /// `IE & 0x1F` right now. Takes no time.
    fn ie(&self) -> u8;
    /// `IF & 0x1F` right now. Takes no time.
    fn iflags(&self) -> u8;
    /// `IF & IE & 0x1F` as the halted CPU's wake check sees it. Takes no
    /// time; defaults to [`pending`](Bus::pending).
    fn pending_halt_wake(&self) -> u8 {
        self.pending()
    }
    /// The halt loop's wake sample for one idle M-cycle, allowed to advance
    /// the machine to its sample instant first. Nonzero wakes the CPU.
    /// Defaults to [`pending_halt_wake`](Bus::pending_halt_wake).
    fn pending_halt_wake_mid(&mut self) -> u8 {
        self.pending_halt_wake()
    }
    /// `IF & IE & 0x1F` standing when HALT executes, the part of its entry
    /// decision known before its prefetch M-cycle (nonzero with IME clear:
    /// do not halt, arm the halt bug). Defaults to
    /// [`pending`](Bus::pending).
    fn pending_halt_entry(&mut self) -> u8 {
        self.pending()
    }
    /// `IF & IE & 0x1F` at the sample of HALT's prefetch M-cycle, asked by
    /// the halted CPU once per idle fetch: nonzero only on that first fetch,
    /// before the core clock gates, and then the HALT was not entered (a
    /// rise inside the prefetch M-cycle; IME clear: the halt bug, IME set:
    /// the dispatch returns onto the HALT). Takes no time; defaults to 0.
    fn pending_at_halt_prefetch(&mut self) -> u8 {
        0
    }
    /// `IF & IE & 0x1F` as the running CPU's end-of-fetch dispatch check
    /// sees it. Defaults to [`pending`](Bus::pending).
    fn pending_dispatch(&mut self) -> u8 {
        self.pending()
    }
    /// Whether HALT executed with IME set (or EI pending) finds an interrupt
    /// already pending at its entry, so it does not halt
    /// (docs/rederivation/carryover.md, S2). Defaults to false.
    fn halt_entry_rewind(&mut self) -> bool {
        false
    }
    /// The running CPU's interrupt dispatch sequence has started (`true`) or
    /// finished (`false`). A flagged VRAM DMA block is not served inside the
    /// dispatch, so a block flagged while the dispatch is pushing PC waits for
    /// the handler's first opcode fetch (gambatte
    /// irq_precedence/late_hdma_vs_{ei,ie,tima}). The halt-wake dispatch is
    /// deliberately NOT wrapped: the wake itself services the block
    /// ([`Bus::run_dma`]), which is where the `*_halt` rows of that family
    /// want it. Takes no time; default no-op.
    fn set_dispatching(&mut self, _on: bool) {}
    /// Service any flagged VRAM-DMA block. Called right after an opcode
    /// fetch and at the halt wake. Takes no time itself; the block's stolen
    /// cycles do. Default no-op.
    fn run_dma(&mut self) {}
    /// An opcode fetch. It samples before any flagged VRAM-DMA block takes
    /// the bus, so the block lands after it ([`Bus::run_dma`]).
    /// Defaults to a plain read.
    fn fetch(&mut self, addr: u16) -> u8 {
        self.read(addr)
    }
    /// Re-sample an opcode already fetched this M-cycle, without spending
    /// another one. The halt wake folds the resumed fetch into the idle cycle
    /// that observed the wake and calls this after [`Bus::run_dma`], so the
    /// byte the CPU runs is the one at `addr` once the wake's VRAM DMA service
    /// has run (oracle only: no row moves when the
    /// unheld wake runs the byte its idle fetch read; a CGB ROM whose IME = 0
    /// HALT wakes unheld onto a byte the wake's HBlank DMA block rewrites would
    /// settle it. `hdma_transition_halt_hdmadst_unhalt`'s wake is a held
    /// prefetch, which does not re-sample:
    /// [`halt_prefetch_held`](Bus::halt_prefetch_held)). Default keeps
    /// `current`.
    fn refetch(&mut self, _addr: u16, current: u8) -> u8 {
        current
    }
    /// Clear bit `bit` (0..=4) of IF: the dispatch acknowledges it after
    /// both pushes. Takes no time.
    fn ack(&mut self, bit: u8);
    /// The CPU executed STOP. `skipped_addr` is the byte after the opcode
    /// and `interrupt_pending` the caller's end-of-fetch
    /// [`pending`](Bus::pending) sample. If a speed switch is armed (CGB
    /// KEY1.0) the bus performs it and returns true; otherwise it returns
    /// false and the CPU enters stop mode, sleeping until
    /// [`pending`](Bus::pending) becomes non-zero.
    ///
    /// Takes time: the bus runs STOP's whole tail (the skipped byte's read
    /// when no interrupt is pending, the DIV reset, the switch and its
    /// pause) so it can sequence the machine cycles against the switch.
    fn stop(&mut self, skipped_addr: u16, interrupt_pending: bool) -> bool;
    /// Whether the halt about to end took a VRAM DMA request in the
    /// M-cycle after the HALT opcode (its prefetch): the prefetched byte
    /// then runs as read, with PC still on it, and the opcode fetch that
    /// follows — run again, or aborted by a dispatch — reads the same
    /// address (see `Interconnect::vram_dma_unhalt`). Asked before
    /// [`set_halted`](Bus::set_halted)`(false)`; takes no time.
    fn halt_prefetch_held(&mut self) -> bool {
        false
    }
    /// The operand byte of the [`stop`](Bus::stop) just performed, if it is
    /// to run as an opcode instead of being skipped (a VRAM DMA request
    /// met the operand's M-cycle; see `Interconnect::stop_impl`). One-shot;
    /// takes no time.
    fn stop_operand_kept(&mut self) -> Option<u8> {
        None
    }
    /// Halt/stop mode gated the CPU core clock off (`true`) or the CPU woke
    /// up (`false`). The CPU engages the gate only *after* the post-HALT
    /// prefetch M-cycle (see `execute::step`). Takes no time; calls are
    /// idempotent. Defaults to a no-op.
    fn set_halted(&mut self, _halted: bool) {}
}

/// SM83 CPU. Owns architectural registers, IME, halt state.
#[derive(Clone)]
pub struct Cpu {
    regs: Registers,
    /// Interrupt master enable.
    ime: bool,
    /// EI executed, IME turns on after the *next* instruction.
    ime_pending: bool,
    halted: bool,
    /// STOP executed without an armed speed switch: the CPU sleeps,
    /// consuming tick cycles until the joypad wakes it (modelled as a
    /// pending interrupt; see `execute::step`).
    stopped: bool,
    /// Halt bug armed: next opcode fetch does not increment PC.
    halt_bug: bool,
    /// The byte HALT's prefetch read, while the halt holds (`None` awake, and
    /// until the first idle M-cycle). A wake on a held prefetch
    /// ([`Bus::halt_prefetch_held`]) runs this value, not a fresh read.
    halt_ir: Option<u8>,
    /// Set once `LD B,B` (0x40) executes — mooneye "test done" breakpoint.
    debug_breakpoint: bool,
    /// CPU fetched an illegal opcode and is permanently locked up,
    /// consuming tick cycles forever.
    locked: bool,
}

impl Cpu {
    /// CPU with the post-boot register values of `model`.
    pub fn new(model: Model) -> Self {
        Self {
            regs: Registers::post_boot(model),
            ime: false,
            ime_pending: false,
            halted: false,
            stopped: false,
            halt_bug: false,
            halt_ir: None,
            debug_breakpoint: false,
            locked: false,
        }
    }

    /// Run one instruction (including any interrupt dispatch that precedes
    /// it), one idle M-cycle of halt or stop mode, or a halt wake (the
    /// waking cycle plus dispatch and/or the next instruction).
    pub fn step(&mut self, bus: &mut impl Bus) {
        execute::step(self, bus);
    }

    pub fn regs(&self) -> Registers {
        self.regs
    }

    pub fn regs_mut(&mut self) -> &mut Registers {
        &mut self.regs
    }

    /// True power-on CPU state (PC=0, all regs 0), for the opt-in boot-ROM path
    /// (`GameBoy::new_with_boot`): the boot ROM runs from the reset vector and
    /// installs the post-boot register state itself.
    pub fn power_on() -> Self {
        Self {
            regs: Registers::power_on(),
            ime: false,
            ime_pending: false,
            halted: false,
            stopped: false,
            halt_bug: false,
            halt_ir: None,
            debug_breakpoint: false,
            locked: false,
        }
    }

    /// Interrupt master enable, for the debugger registers panel.
    pub fn ime(&self) -> bool {
        self.ime
    }

    /// `EI` has executed but its IME-enable is still one instruction away
    /// (the EI delay). For the debugger registers panel.
    pub fn ime_pending(&self) -> bool {
        self.ime_pending
    }

    pub fn debug_breakpoint_hit(&self) -> bool {
        self.debug_breakpoint
    }

    /// `(halted, stopped)`: HALT or STOP is holding the CPU.
    pub fn sleep(&self) -> (bool, bool) {
        (self.halted, self.stopped)
    }

    /// True once the CPU has executed an undefined opcode and entered the
    /// permanent hard-lock (gbctr "undefined opcodes": the CPU hangs and
    /// interrupts do not wake it). Harness hook — wilbertpol's mooneye
    /// fork ends its tests with 0xED.
    pub fn debug_undefined_hit(&self) -> bool {
        self.locked
    }
}

// --- Save state (manual serialization; see `crate::state`) ---
impl Cpu {
    pub(crate) fn write_state(&self, w: &mut crate::state::Writer) {
        self.regs.write_state(w);
        for b in [
            self.ime,
            self.ime_pending,
            self.halted,
            self.stopped,
            self.halt_bug,
            self.debug_breakpoint,
            self.locked,
        ] {
            w.bool(b);
        }
        w.bool(self.halt_ir.is_some());
        w.u8(self.halt_ir.unwrap_or(0));
    }
    pub(crate) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.regs.read_state(r)?;
        self.ime = r.bool()?;
        self.ime_pending = r.bool()?;
        self.halted = r.bool()?;
        self.stopped = r.bool()?;
        self.halt_bug = r.bool()?;
        self.debug_breakpoint = r.bool()?;
        self.locked = r.bool()?;
        if r.version() >= 27 {
            let (held, ir) = (r.bool()?, r.u8()?);
            self.halt_ir = held.then_some(ir);
        }
        Ok(())
    }
}
