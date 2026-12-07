// SPDX-License-Identifier: GPL-2.0-only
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
///   value it returns. The halted CPU issues a discarded prefetch read of
///   PC every idle M-cycle to model its NOP-loop-equivalent wake timing
///   (see `execute::step`), even though the halted CPU performs no bus
///   accesses on hardware; the interconnect therefore suppresses the OAM
///   bug while the core clock is gated off (see
///   `Interconnect::set_cpu_halted`), keeping those phantom reads
///   side-effect-free.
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
    /// `IE & 0x1F` right now — the interrupt dispatch latches it after the
    /// PC-high push. Takes no time. Required (not defaulted) alongside
    /// [`iflags`](Bus::iflags): the dispatch ANDs the two, so a bus that
    /// supplied only one would pick a vector its IE never enabled.
    fn ie(&self) -> u8;
    /// `IF & 0x1F` right now — the dispatch samples it after the PC-low push.
    /// Takes no time. See [`ie`](Bus::ie).
    fn iflags(&self) -> u8;
    /// `IF & IE & 0x1F` as seen by the halted CPU's wake check (both the
    /// IME=1 dispatch and the IME=0 resume). Takes no time; defaults to
    /// [`pending`](Bus::pending).
    ///
    /// The SM83's halt-exit logic samples IE & IF earlier *within* the
    /// M-cycle than the end-of-cycle view [`pending`](Bus::pending)
    /// models (SameBoy sm83_cpu.c, `GB_cpu_run`: mid-cycle on DMG,
    /// start-of-cycle on CGB): an IF bit committed after that point — in
    /// practice the timer reload's IF, which lands on the last T-substep —
    /// is missed until the next cycle, waking the CPU one M-cycle later
    /// than a running-CPU dispatch would (gambatte tima/tc*_irq_*;
    /// wilbertpol acceptance/timer/timer_if rounds 5/6 vs 3/4). The
    /// running CPU's end-of-fetch sampling keeps using
    /// [`pending`](Bus::pending) — that contract is frozen.
    fn pending_halt_wake(&self) -> u8 {
        self.pending()
    }
    /// The sub-M-cycle WAKE clock — the halt loop's wake sample, allowed to
    /// advance the machine to its true sample T first.
    /// SameBoy's DMG halt loop advances 2 T, samples `interrupt_queue`,
    /// then advances the remaining 2 (`GB_cpu_run`, `sm83_cpu.c:1621-1628`),
    /// so the halt-exit check runs on a HALF-M-cycle grid and a wake resumes
    /// the CPU — and its whole dispatch + handler read stream — at that
    /// sub-M-cycle T, holding the 2-T offset until the machine re-aligns. The
    /// default (the base impl and every
    /// non-interconnect test bus) is the plain end-sampled
    /// [`pending_halt_wake`](Bus::pending_halt_wake); the interconnect overrides
    /// it for CGB single-speed only (`halt_wake_mid_impl`'s
    /// `is_cgb() && !double_speed` arm) — the DMG half-M-cycle sampler is not
    /// modelled, so DMG keeps the end-sampled default.
    fn pending_halt_wake_mid(&mut self) -> u8 {
        self.pending_halt_wake()
    }
    /// `IF & IE & 0x1F` as seen by HALT's own entry decision (the
    /// halt-bug / no-halt arm). SameBoy's `halt()` performs the prefetch
    /// `cycle_read` (advancing the machine through the HALT opcode-fetch
    /// M-cycle) and then checks IE & IF, so the entry decision observes the
    /// machine at the fetch's END (t0+4), one M-cycle past the deferred
    /// leading-edge view `pending()` gives (sm83_cpu.c:1036-1058). The
    /// default (non-interconnect buses) keeps `pending()`; the interconnect
    /// overrides it.
    fn pending_halt_entry(&mut self) -> u8 {
        self.pending()
    }
    /// `IF & IE & 0x1F` as seen by the running CPU's end-of-fetch
    /// dispatch check. SameBoy's `cycle_read` advances the machine through
    /// the opcode-fetch M-cycle before `GB_cpu_run`'s interrupt check reads
    /// IF, so a rise landing INSIDE the fetch M-cycle still dispatches at
    /// that boundary; the deferred leading-edge `pending()` view is one
    /// M-cycle stale there. The interconnect is already flushed to the
    /// boundary by this point (the previous step's `flush_pending`), so this
    /// default's plain `pending()` sees every rise before it — the SameBoy
    /// view — and needs no interconnect override: only the m0-rise
    /// visibility deadline (the same frame offset the halt samples consult)
    /// would apply on top. An extra flush here is NOT SameBoy's semantics — it
    /// would re-frame every following instruction's deferred operand timing.
    fn pending_dispatch(&mut self) -> u8 {
        self.pending()
    }
    /// Whether HALT executed with IME set (or EI-pending) while
    /// IE & IF is already nonzero at the entry view should NOT halt and
    /// instead rewind PC into the HALT (SameBoy `halt()`
    /// sm83_cpu.c:1043-1047), so the dispatched ISR returns into the halt.
    /// Default false; the interconnect enables it.
    fn halt_entry_rewind(&mut self) -> bool {
        false
    }
    /// The running CPU's interrupt dispatch sequence has started (`true`) or
    /// finished (`false`). SameBoy's `GB_cpu_run` services a flagged VRAM DMA
    /// block only in its run branch, after an opcode fetch — never inside the
    /// dispatch branch — so a block flagged while the dispatch is pushing PC
    /// waits for the handler's first opcode fetch (gambatte
    /// irq_precedence/late_hdma_vs_{ei,ie,tima}). The halt-wake dispatch is
    /// deliberately NOT wrapped: its block is already serviced at the wake
    /// (`vram_dma_unhalt`), which is where the `*_halt` rows of that family
    /// want it. Takes no time; default no-op.
    fn set_dispatching(&mut self, _on: bool) {}
    /// Service any flagged VRAM-DMA block. SameBoy calls `GB_hdma_run` only
    /// from `GB_cpu_run`'s run branch, right after an opcode fetch, so the
    /// copy is anchored to the instruction stream rather than to the bus
    /// cycle the trigger fired in. Takes no time itself; the block's stolen
    /// cycles do. Default no-op.
    fn run_dma(&mut self) {}
    /// An opcode fetch. It samples before any flagged VRAM-DMA block takes
    /// the bus — SameBoy's `GB_cpu_run` reads the opcode and only then calls
    /// `GB_hdma_run` — so the block lands after it ([`Bus::run_dma`]).
    /// Defaults to a plain read.
    fn fetch(&mut self, addr: u16) -> u8 {
        self.read(addr)
    }
    /// Re-sample an opcode already fetched this M-cycle, without spending
    /// another one. The halt wake folds the resumed fetch into the idle cycle
    /// that observed the wake, but the unhalt's VRAM-DMA block reaches the bus
    /// first (gambatte `Memory::event` intevent_unhalt), so a block copying
    /// over the resume address changes the byte the CPU runs
    /// (`hdma_transition_halt_hdmadst_unhalt` halts at `$7FFF` and resumes at
    /// `$8000`, inside the block's destination; under the derived line clock
    /// that row's wake is a held prefetch, which does not re-sample — see
    /// [`halt_prefetch_held`](Bus::halt_prefetch_held)). Default keeps
    /// `current`.
    fn refetch(&mut self, _addr: u16, current: u8) -> u8 {
        current
    }
    /// Clear bit `bit` (0..=4) of IF. Takes no time.
    fn ack(&mut self, bit: u8);
    /// CPU executed STOP: if a speed switch is armed (CGB KEY1.0), perform
    /// it and return true; otherwise return false and the CPU enters stop
    /// mode, sleeping until [`pending`](Bus::pending) becomes non-zero
    /// (joypad wake).
    ///
    /// Takes *time*: the bus runs STOP's whole tail so it can sequence the
    /// machine cycles against the speed toggle. With `interrupt_pending`
    /// false (the caller's end-of-fetch [`pending`](Bus::pending) sample)
    /// the skipped byte at `skipped_addr` costs one real read M-cycle
    /// (SameBoy sm83_cpu.c `stop()`: `cycle_read(gb, gb->pc++)` happens
    /// only without a pending interrupt), and an armed switch then pauses
    /// the CPU for ~0x8000 M-cycles on the new clock while the rest of the
    /// machine keeps running (gambatte-core memory.cpp `Memory::stop`:
    /// `intreq_.setEventTime<intevent_unhalt>(cc + 0x20000 + 4)`). With
    /// `interrupt_pending` true STOP stays a 1-byte opcode and an armed
    /// switch happens with no pause (SameBoy gates both on
    /// `!interrupt_pending`; age caution/spsw-interrupts), after one M-cycle
    /// on CPU CGB E under the derived line clock.
    fn stop(&mut self, skipped_addr: u16, interrupt_pending: bool) -> bool;
    /// Whether the halt about to end took an HBlank-DMA request in the
    /// M-cycle after the HALT opcode (its prefetch): the prefetched byte
    /// then runs as read, with PC still on it, and the opcode fetch that
    /// follows — run again, or aborted by a dispatch — reads the same
    /// address (see `Interconnect::vram_dma_unhalt`). Asked before
    /// [`set_halted`](Bus::set_halted)`(false)`; takes no time.
    fn halt_prefetch_held(&mut self) -> bool {
        false
    }
    /// The operand byte of the [`stop`](Bus::stop) just performed, if it is
    /// to run as an opcode instead of being skipped (an HBlank-DMA request
    /// met the operand's M-cycle; see `Interconnect::stop_impl`). One-shot;
    /// takes no time.
    fn stop_operand_kept(&mut self) -> Option<u8> {
        None
    }
    /// Halt/stop mode gated the CPU core clock off (`true`) or the CPU woke
    /// up (`false`). The OAM DMA controller runs on that clock and freezes
    /// with it (madness/mgb_oam_dma_halt_sprites.s; see
    /// `Interconnect::set_cpu_halted`). The CPU engages the gate only
    /// *after* the post-HALT prefetch M-cycle (see `execute::step`). Takes
    /// no time; calls are idempotent. Defaults to a no-op for `Bus`
    /// implementations that do not model the DMA engine.
    fn set_halted(&mut self, _halted: bool) {}

    /// Instruction boundary: drain the deferred-commit clock's parked debt
    /// (SameBoy `flush_pending_cycles`, `sm83_cpu.c:336`). Called exactly
    /// once per [`Cpu::step`] invocation, after the instruction (or idle /
    /// dispatch step) completes, so the next instruction begins at a clean
    /// cc+0. Takes no time. Defaults to a no-op for `Bus` implementations
    /// without a cycle clock.
    fn flush_pending(&mut self) {}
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
