// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Instruction decode and execution. CPU work package.
//!
//! Cycle model: every [`Bus::read`]/[`Bus::write`] and every internal
//! [`Bus::tick`] is exactly one M-cycle. Cycle counts and the placement of
//! internal cycles follow the per-instruction tables in *Game Boy: Complete
//! Technical Reference* (gbctr).

use super::{Bus, Cpu, flags};

/// Execute one instruction (preceded by interrupt dispatch if one is
/// pending and IME is set), one idle M-cycle of halt or stop mode, or a
/// halt wake (the waking cycle plus dispatch and/or the next instruction).
pub fn step(cpu: &mut Cpu, bus: &mut impl Bus) {
    if cpu.locked {
        // An illegal opcode hard-locks the CPU; it only burns cycles.
        bus.tick();
        return;
    }
    if cpu.halted {
        // halted and halt_bug are mutually exclusive by construction:
        // op_halt arms the bug *instead of* halting, so fetch_opcode below
        // never hits its halt_bug branch and the PC restores on the
        // discarded/aborted paths undo a plain increment.
        debug_assert!(!cpu.halt_bug);
        // Halt mode ends when IE & IF != 0 regardless of IME, and the CPU
        // re-evaluates that condition *within* every M-cycle: an IF bit
        // committed before the cycle's halt-exit sampling point wakes with
        // no delay over a NOP wait loop (mooneye acceptance/
        // halt_ime0_nointr_timing and halt_ime1_timing2-GS both pin this
        // by comparing DIV-measured latencies of the two paths, verified
        // on hardware), while a bit committed after it costs one extra
        // idle cycle (see the wake check below). Each idle M-cycle is a
        // read of PC, rolled back while the wake condition stays false.
        // The first is HALT's prefetch, a real fetch (gbctr 6.1: the next
        // opcode is fetched in an instruction's last M-cycle): its byte is
        // the one the halt bug runs twice and the one a held wake runs (age
        // halt/halt-m0-interrupt-dmgC-cgbBCE, passes dated on CPU CGB B, C,
        // E and DMG-CPU C; halt/late_m0irq_halt_dec_scx{2,3}_2, dmg08 and
        // cgb04c). A held wake's rows are at its two `held` branches below. The later ones stand for M-cycles of a gated core clock
        // (mooneye madness/mgb_oam_dma_halt_sprites, verified on hardware:
        // the OAM DMA on that clock freezes), so the interconnect gives
        // them no OAM bug and no cartridge-bus drive. No idle M-cycle
        // serves a VRAM-DMA block: "the transfer will also be halted and
        // will be resumed only when the CPU resumes execution" (Pan Docs
        // CGB_Registers.md, HBlank DMA; mealybug dma/hdma_during_halt-C,
        // verified on CGB and AGB).
        let pc_before = cpu.regs.pc;
        let opcode = fetch_opcode(cpu, bus);
        // The first idle fetch is HALT's prefetch, whose sample takes the
        // entry decision (`Bus::pending_at_halt_prefetch`).
        if bus.pending_at_halt_prefetch() != 0 {
            halt_not_entered(cpu, bus, pc_before, opcode);
            return;
        }
        // The wake check uses the halt-exit sampling point, which sits
        // earlier *within* the M-cycle than the running CPU's end-of-fetch
        // `pending()` view (see `Bus::pending_halt_wake`): an IF bit
        // committed after it — in practice the timer reload's IF — keeps
        // the CPU halted one more cycle. The same sample feeds both the
        // IME=1 dispatch and the IME=0 resume.
        if bus.pending_halt_wake_mid() == 0 {
            cpu.regs.pc = pc_before;
            cpu.halt_ir.get_or_insert(opcode);
            // Staying halted: gate the core clock (and with it the OAM DMA
            // controller) off. The gate engages only now — *after* the
            // first idle prefetch — not on HALT execution: the SM83
            // prefetches the next opcode before sleeping (the same prefetch
            // the halt bug replays, gbctr "halt"), and madness/
            // mgb_oam_dma_halt_sprites.s pins the hardware OAM DMA freeze
            // point exactly two M-cycles after the HALT opcode fetch
            // (`ldh (DMA),a / nop / halt` leaves bytes 0-1 copied and
            // byte 2 mid-access). Repeat calls are idempotent no-ops.
            bus.set_halted(true);
            return;
        }
        let held = bus.halt_prefetch_held();
        let prefetched = cpu.halt_ir.take();
        // Waking: the core clock restarts. The observing prefetch cycle
        // ticked with the gate still in its previous state (on, unless the
        // wake came at the very first prefetch); exact DMA resume timing
        // within the waking cycle is not pinned by any test ROM: oracle
        // only (a read of the OAM DMA's destination in the waking M-cycle
        // would settle it).
        bus.set_halted(false);
        cpu.halted = false;
        // The wake's own M-cycle serves a pending VRAM-DMA block
        // (`Bus::run_dma`) before any dispatch: the transfer resumes when
        // the CPU does (Pan Docs CGB_Registers.md, HBlank DMA).
        // irq_precedence/late_hdma_vs_tima_scx{1,2}_halt_1 and
        // hdma_vs_m0_scx2_halt (cgb04c, out1234) read back the stack slot
        // the block copied BEFORE the dispatch pushed PC over it; the
        // dma/hdma_transition_{,ei_}halt_* unhalt rows (cgb04c) read what
        // it wrote before the next instruction.
        bus.run_dma();
        if cpu.ime {
            // The observing cycle is the aborted prefetch of the dispatch
            // sequence: the vector fetch lands 5 M-cycles after the cycle
            // that saw IF rise, exactly like a dispatch aborting a NOP
            // fetch (acceptance/halt_ime1_timing2-GS rounds 3/4 vs 1/2).
            cpu.regs.pc = pc_before;
            if held {
                // The held byte runs before the dispatch, its operands read
                // from where PC stayed (`dma/hdma_transition_ei_halt_late_
                // unhalt_ldaaimm_hdma_scx1_{1,2}` follow `ei; halt` with
                // `EA 80 00`).
                // The dispatch then aborts the fetch that follows.
                let byte = prefetched.unwrap_or(opcode);
                bus.profile_pc(pc_before);
                bus.check_exec(pc_before, byte);
                execute(cpu, bus, byte);
                let _ = bus.fetch(cpu.regs.pc);
                bus.run_dma();
            }
            dispatch_interrupt(cpu, bus);
            let vec_pc = cpu.regs.pc;
            let vector_opcode = fetch_opcode(cpu, bus);
            bus.profile_pc(vec_pc);
            bus.check_exec(vec_pc, vector_opcode);
            execute(cpu, bus, vector_opcode);
        } else {
            // IME=0: the observing cycle already was the next instruction's
            // opcode fetch (acceptance/halt_ime0_nointr_timing: "halt +
            // nops 6" measures the same DIV delta as dispatch + jp hl).
            // This path runs the prefetched byte, re-sampled through
            // [`Bus::refetch`] after `Bus::run_dma`. The IME=1 branch discards
            // it for the vector fetch, so it must not re-read there.
            let opcode = if held {
                // The byte runs as the prefetch read it, with PC still on
                // it, so it is fetched and run again afterwards
                // (`dma/hdma_late_m3halt_m2unhalt_inc_scx{1,2}_{1,2,3}`:
                // `halt; inc a` leaves A = 1, 2, 1 with the HALT one M-cycle
                // later per rung; `hdma_transition_halt_hdmadst_unhalt` ends
                // with A = 1 and `hdma_transition_7fffhalt_inc_m3unhalt`
                // wakes in mode 3, where the `inc a` in VRAM reads $FF, and
                // still runs it once).
                cpu.regs.pc = pc_before;
                prefetched.unwrap_or(opcode)
            } else {
                bus.refetch(pc_before, opcode)
            };
            bus.profile_pc(pc_before);
            bus.check_exec(pc_before, opcode);
            execute(cpu, bus, opcode);
        }
        return;
    }
    if cpu.stopped {
        // Stop mode ends on joypad wake (Pan Docs, "Using the STOP
        // Instruction"). The raw P1 input lines are not visible through
        // `Bus`, so wake is modelled as IE & IF != 0, like halt; in stop
        // mode every other interrupt source is frozen, so a newly pending
        // bit can only be the joypad. Not modelled: hardware wakes on the
        // P1 lines even with IE bit 4 clear. Unlike halt, wake is sampled
        // here at the step boundary, one M-cycle coarser than halt's
        // within-cycle re-check: an IF bit raised during the idle cycle
        // below is only observed at the start of the next step, so the
        // resume fetch lands one M-cycle later than the equivalent halt
        // wake would. No test ROM pins stop wake latency.
        if bus.pending() == 0 {
            bus.tick();
            // Stop mode switches the core clock off like halt mode does
            // (same gate, so an in-flight OAM DMA freezes here too); the
            // gate engages after the idle cycle, mirroring the halt path's
            // gate placement (wake sampling differs; see above).
            bus.set_halted(true);
            return;
        }
        bus.set_halted(false);
        cpu.stopped = false;
    }
    // EI enables IME only after the instruction *following* EI completes
    // (gbctr; mooneye acceptance/ei_sequence, ei_timing, rapid_di_ei).
    let ei_delay = cpu.ime_pending;
    // The IE & IF check happens at the *end* of the opcode
    // fetch M-cycle, so an IF bit raised by that very cycle's tick still
    // triggers a dispatch; the fetched opcode is then discarded (PC is not
    // incremented) and re-fetched after the dispatch. The pass counters of
    // acceptance/serial/boot_sclk_align-dmgABCmgb and acceptance/intr_timing
    // pin the aborting behavior on hardware.
    let pc_before = cpu.regs.pc;
    let mut opcode = fetch_opcode(cpu, bus);
    // A flagged VRAM-DMA block takes the bus right after an opcode fetch,
    // the fetch sampling first: the program "is halted during the separate
    // transfers" (HBlank DMA) or "until the transfer has completed"
    // (General-Purpose DMA; Pan Docs CGB_Registers.md). The `_1`/`_2`
    // rungs of dma/gdma_cycles_* and hdma_cycles_* (cgb04c) bracket the
    // M-cycle the stalled CPU resumes on; mealybug dma/hdma_timing-C
    // (verified on CGB and AGB) times the start and the stall by STAT and
    // DIV.
    bus.run_dma();
    // The address of the instruction `execute` will run: `pc_before`, unless an
    // interrupt was dispatched, in which case it is the handler's entry (the
    // re-fetch reads from the vector). Used only by the profiler/exception
    // hooks below (both inert unless the live debugger armed them).
    let mut exec_pc = pc_before;
    if cpu.ime && bus.pending_dispatch() != 0 {
        cpu.regs.pc = pc_before;
        bus.set_dispatching(true);
        dispatch_interrupt(cpu, bus);
        bus.set_dispatching(false);
        exec_pc = cpu.regs.pc;
        opcode = fetch_opcode(cpu, bus);
        bus.run_dma();
    }
    bus.profile_pc(exec_pc);
    bus.check_exec(exec_pc, opcode);
    execute(cpu, bus, opcode);
    if ei_delay && cpu.ime_pending {
        cpu.ime_pending = false;
        cpu.ime = true;
    }
}

/// HALT's prefetch `P` (fetched from `pc_before`, read as `opcode`) saw
/// `IE AND IF` at its sample: the HALT was not entered, as when the flag
/// already stood at HALT's own fetch (`op_halt`), and the core clock never
/// gated. IME clear: the halt bug, `P`'s fetch leaves PC on the byte it read,
/// which runs now and is fetched again. IME set: the dispatch follows with
/// PC back on the HALT, so the handler returns into it (Pan Docs halt.md).
fn halt_not_entered(cpu: &mut Cpu, bus: &mut impl Bus, pc_before: u16, opcode: u8) {
    cpu.halted = false;
    bus.run_dma();
    let (exec_pc, opcode) = if cpu.ime {
        cpu.regs.pc = pc_before.wrapping_sub(1);
        bus.set_dispatching(true);
        dispatch_interrupt(cpu, bus);
        bus.set_dispatching(false);
        let vec_pc = cpu.regs.pc;
        let vector_opcode = fetch_opcode(cpu, bus);
        bus.run_dma();
        (vec_pc, vector_opcode)
    } else {
        cpu.regs.pc = pc_before;
        (pc_before, opcode)
    };
    bus.profile_pc(exec_pc);
    bus.check_exec(exec_pc, opcode);
    execute(cpu, bus, opcode);
}

/// Interrupt dispatch, after the opcode fetch that found `IME && IE & IF`
/// (`step`: the running path, the halt wake with IME set, and
/// [`halt_not_entered`] when HALT's prefetch found it). Called with
/// `cpu.regs.pc` at the return address (the aborted instruction's; the
/// HALT's own from [`halt_not_entered`], Pan Docs halt.md) and
/// `cpu.regs.sp` as the program left it. On return the dispatch's M-cycles
/// have run on `bus`,
/// IME is clear (a pending EI enable swallowed), `cpu.regs.sp` points at the
/// pushed return address and `cpu.regs.pc` is where the caller fetches the
/// handler's first opcode. Behaviour: docs/rederivation/carryover.md, S1.
///
/// Four M-cycles: Pan Docs' two wait states (no address on the bus), then PC
/// pushed high byte first. The handler's first fetch follows, five M-cycles
/// after the aborted one (Pan Docs "Interrupt handling": 5 M-cycles).
fn dispatch_interrupt(cpu: &mut Cpu, bus: &mut impl Bus) {
    // Pan Docs "Interrupt handling": IME is reset, keeping further interrupts
    // out "until the program re-enables them". An EI still in its delay is
    // dropped with it, or it would set IME after the handler's first
    // instruction.
    cpu.ime = false;
    cpu.ime_pending = false;
    let ret = cpu.regs.pc;
    let [low, high] = ret.to_le_bytes();
    bus.tick();
    bus.tick();
    let sp = cpu.regs.sp;
    bus.write(sp.wrapping_sub(1), high);
    // The interrupt is chosen inside the low push's M-cycle: IE as the high
    // push left it (IE is a CPU core register, gbctr figure 5.3), IF after
    // the low push's flag rises, or IF before that M-cycle when the push
    // itself wrote IF. A rise in that same M-cycle is then left out; no ROM
    // covers it. Rows: docs/rederivation/carryover.md S1 (mooneye ie_push,
    // gambatte irq_precedence).
    let enabled = bus.ie();
    let flags_before_low = bus.iflags();
    let low_addr = sp.wrapping_sub(2);
    bus.write(low_addr, low);
    cpu.regs.sp = low_addr;
    let flags = if low_addr == IF_ADDR {
        flags_before_low
    } else {
        bus.iflags()
    };
    let chosen = enabled & flags;
    if chosen == 0 {
        // Nothing enabled and pending is left: no acknowledge, IME stays
        // clear and the handler fetch reads $0000 (ie_push rounds 1-2).
        cpu.regs.pc = 0x0000;
        return;
    }
    // Pan Docs "Interrupt priorities": the lowest set bit wins; vector
    // $40 + 8 x bit. The acknowledge clears only that bit, after the push
    // (ie_push round 3; late_if_via_sp_if_1 reads the pushed $7F less it).
    let bit = chosen.trailing_zeros() as u8;
    bus.ack(bit);
    cpu.regs.pc = 0x0040 + 8 * u16::from(bit);
}

/// IF, the interrupt flag register (Pan Docs "FF0F — IF").
const IF_ADDR: u16 = 0xFF0F;

/// Opcode fetch. The halt bug (HALT with IME=0 while IE & IF != 0) makes
/// exactly the next opcode fetch skip the PC increment (gbctr).
///
fn fetch_opcode(cpu: &mut Cpu, bus: &mut impl Bus) -> u8 {
    let opcode = bus.fetch(cpu.regs.pc);
    if cpu.halt_bug {
        cpu.halt_bug = false;
    } else {
        cpu.regs.pc = cpu.regs.pc.wrapping_add(1);
    }
    opcode
}

fn imm8(cpu: &mut Cpu, bus: &mut impl Bus) -> u8 {
    let v = bus.read(cpu.regs.pc);
    cpu.regs.pc = cpu.regs.pc.wrapping_add(1);
    v
}

fn imm16(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    let lo = imm8(cpu, bus);
    let hi = imm8(cpu, bus);
    u16::from_le_bytes([lo, hi])
}

fn flag(cpu: &Cpu, mask: u8) -> bool {
    cpu.regs.f() & mask != 0
}

fn set_flags(cpu: &mut Cpu, z: bool, n: bool, h: bool, c: bool) {
    cpu.regs
        .set_f((u8::from(z) << 7) | (u8::from(n) << 6) | (u8::from(h) << 5) | (u8::from(c) << 4));
}

/// `cc` condition codes: 0=NZ, 1=Z, 2=NC, 3=C.
fn condition(cpu: &Cpu, idx: u8) -> bool {
    match idx {
        0 => !flag(cpu, flags::Z),
        1 => flag(cpu, flags::Z),
        2 => !flag(cpu, flags::C),
        3 => flag(cpu, flags::C),
        _ => unreachable!(),
    }
}

/// 8-bit operand table: 0=B 1=C 2=D 3=E 4=H 5=L 6=(HL) 7=A. Index 6 costs
/// one memory M-cycle.
fn r8_get(cpu: &mut Cpu, bus: &mut impl Bus, idx: u8) -> u8 {
    match idx {
        0 => cpu.regs.b,
        1 => cpu.regs.c,
        2 => cpu.regs.d,
        3 => cpu.regs.e,
        4 => cpu.regs.h,
        5 => cpu.regs.l,
        6 => bus.read(cpu.regs.hl()),
        7 => cpu.regs.a,
        _ => unreachable!(),
    }
}

fn r8_set(cpu: &mut Cpu, bus: &mut impl Bus, idx: u8, v: u8) {
    match idx {
        0 => cpu.regs.b = v,
        1 => cpu.regs.c = v,
        2 => cpu.regs.d = v,
        3 => cpu.regs.e = v,
        4 => cpu.regs.h = v,
        5 => cpu.regs.l = v,
        6 => bus.write(cpu.regs.hl(), v),
        7 => cpu.regs.a = v,
        _ => unreachable!(),
    }
}

/// 16-bit register pair table used by most 16-bit ops: 0=BC 1=DE 2=HL 3=SP.
fn rp_get(cpu: &Cpu, idx: u8) -> u16 {
    match idx {
        0 => cpu.regs.bc(),
        1 => cpu.regs.de(),
        2 => cpu.regs.hl(),
        3 => cpu.regs.sp,
        _ => unreachable!(),
    }
}

fn rp_set(cpu: &mut Cpu, idx: u8, v: u16) {
    match idx {
        0 => cpu.regs.set_bc(v),
        1 => cpu.regs.set_de(v),
        2 => cpu.regs.set_hl(v),
        3 => cpu.regs.sp = v,
        _ => unreachable!(),
    }
}

/// PUSH/POP register pair table: 0=BC 1=DE 2=HL 3=AF.
fn rp2_get(cpu: &Cpu, idx: u8) -> u16 {
    match idx {
        0 => cpu.regs.bc(),
        1 => cpu.regs.de(),
        2 => cpu.regs.hl(),
        3 => cpu.regs.af(),
        _ => unreachable!(),
    }
}

fn rp2_set(cpu: &mut Cpu, idx: u8, v: u16) {
    match idx {
        0 => cpu.regs.set_bc(v),
        1 => cpu.regs.set_de(v),
        2 => cpu.regs.set_hl(v),
        3 => cpu.regs.set_af(v), // F low nibble forced to zero
        _ => unreachable!(),
    }
}

/// Two write M-cycles: high byte first, then low (gbctr).
fn push16(cpu: &mut Cpu, bus: &mut impl Bus, v: u16) {
    cpu.regs.sp = cpu.regs.sp.wrapping_sub(1);
    bus.write(cpu.regs.sp, (v >> 8) as u8);
    cpu.regs.sp = cpu.regs.sp.wrapping_sub(1);
    bus.write(cpu.regs.sp, v as u8);
}

/// Two read M-cycles: low byte first, then high (gbctr). SP increments
/// share the read M-cycles (16-bit inc/dec unit), so reads from
/// $FE00-$FEFF trigger the OAM bug's "read during increase" pattern
/// (blargg oam_bug/2-causes test 8: POP with SP=$FDFF corrupts via its
/// second read; 8-instr_effect test 3 pins the pattern).
fn pop16(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    let lo = bus.read_inc(cpu.regs.sp);
    cpu.regs.sp = cpu.regs.sp.wrapping_add(1);
    let hi = bus.read_inc(cpu.regs.sp);
    cpu.regs.sp = cpu.regs.sp.wrapping_add(1);
    u16::from_le_bytes([lo, hi])
}

fn alu_add(cpu: &mut Cpu, v: u8, carry_in: bool) {
    let a = cpu.regs.a;
    let c = u8::from(carry_in);
    let r = a.wrapping_add(v).wrapping_add(c);
    let h = (a & 0x0F) + (v & 0x0F) + c > 0x0F;
    let cy = u16::from(a) + u16::from(v) + u16::from(c) > 0xFF;
    set_flags(cpu, r == 0, false, h, cy);
    cpu.regs.a = r;
}

fn alu_sub(cpu: &mut Cpu, v: u8, carry_in: bool, store: bool) {
    let a = cpu.regs.a;
    let c = u8::from(carry_in);
    let r = a.wrapping_sub(v).wrapping_sub(c);
    let h = (a & 0x0F) < (v & 0x0F) + c;
    let cy = u16::from(a) < u16::from(v) + u16::from(c);
    set_flags(cpu, r == 0, true, h, cy);
    if store {
        cpu.regs.a = r;
    }
}

/// ALU operation table: 0=ADD 1=ADC 2=SUB 3=SBC 4=AND 5=XOR 6=OR 7=CP.
fn alu(cpu: &mut Cpu, kind: u8, v: u8) {
    match kind {
        0 => alu_add(cpu, v, false),
        1 => {
            let c = flag(cpu, flags::C);
            alu_add(cpu, v, c);
        }
        2 => alu_sub(cpu, v, false, true),
        3 => {
            let c = flag(cpu, flags::C);
            alu_sub(cpu, v, c, true);
        }
        4 => {
            cpu.regs.a &= v;
            let z = cpu.regs.a == 0;
            set_flags(cpu, z, false, true, false);
        }
        5 => {
            cpu.regs.a ^= v;
            let z = cpu.regs.a == 0;
            set_flags(cpu, z, false, false, false);
        }
        6 => {
            cpu.regs.a |= v;
            let z = cpu.regs.a == 0;
            set_flags(cpu, z, false, false, false);
        }
        7 => alu_sub(cpu, v, false, false),
        _ => unreachable!(),
    }
}

fn op_inc_r8(cpu: &mut Cpu, bus: &mut impl Bus, idx: u8) {
    let v = r8_get(cpu, bus, idx);
    let r = v.wrapping_add(1);
    let c = flag(cpu, flags::C);
    set_flags(cpu, r == 0, false, v & 0x0F == 0x0F, c);
    r8_set(cpu, bus, idx, r);
}

fn op_dec_r8(cpu: &mut Cpu, bus: &mut impl Bus, idx: u8) {
    let v = r8_get(cpu, bus, idx);
    let r = v.wrapping_sub(1);
    let c = flag(cpu, flags::C);
    set_flags(cpu, r == 0, true, v & 0x0F == 0, c);
    r8_set(cpu, bus, idx, r);
}

/// ADD HL,rp: Z preserved, H from bit 11, C from bit 15. One internal cycle.
fn op_add_hl(cpu: &mut Cpu, bus: &mut impl Bus, idx: u8) {
    let hl = cpu.regs.hl();
    let v = rp_get(cpu, idx);
    let (r, carry) = hl.overflowing_add(v);
    let h = (hl & 0x0FFF) + (v & 0x0FFF) > 0x0FFF;
    let z = flag(cpu, flags::Z);
    set_flags(cpu, z, false, h, carry);
    cpu.regs.set_hl(r);
    bus.tick();
}

/// Shared by ADD SP,e and LD HL,SP+e: reads the offset byte and computes
/// SP+e. Z=N=0; H and C come from the *unsigned* low-byte addition
/// (gbctr; this is what makes negative offsets produce "carry" flags).
fn sp_plus_e(cpu: &mut Cpu, bus: &mut impl Bus) -> u16 {
    let e = imm8(cpu, bus);
    let sp = cpu.regs.sp;
    let h = (sp & 0x000F) + u16::from(e & 0x0F) > 0x000F;
    let c = (sp & 0x00FF) + u16::from(e) > 0x00FF;
    set_flags(cpu, false, false, h, c);
    sp.wrapping_add(e as i8 as u16)
}

/// Decimal adjust, exactly as the SM83 does it (gbctr): in add mode (N=0)
/// the 0x60 correction also sets carry; in subtract mode carry is never
/// cleared and corrections depend only on the incoming H/C flags.
fn op_daa(cpu: &mut Cpu) {
    let n = flag(cpu, flags::N);
    let h = flag(cpu, flags::H);
    let mut c = flag(cpu, flags::C);
    let mut a = cpu.regs.a;
    if n {
        if c {
            a = a.wrapping_sub(0x60);
        }
        if h {
            a = a.wrapping_sub(0x06);
        }
    } else {
        if c || a > 0x99 {
            a = a.wrapping_add(0x60);
            c = true;
        }
        // The 0x60 correction does not change the low nibble, so checking
        // the adjusted value here is equivalent to checking the original.
        if h || a & 0x0F > 0x09 {
            a = a.wrapping_add(0x06);
        }
    }
    set_flags(cpu, a == 0, n, false, c);
    cpu.regs.a = a;
}

fn op_halt(cpu: &mut Cpu, bus: &mut impl Bus) {
    // Halt bug: HALT with IME=0 while IE & IF != 0 does not halt; instead
    // the next opcode fetch fails to increment PC (gbctr). An EI directly
    // before HALT behaves like the IME=1 case instead, because the delayed
    // enable commits while halting (mooneye acceptance/halt_ime0_ei). The
    // decision is the sample of HALT's prefetch M-cycle: what stands now is
    // taken here, a flag rising inside that M-cycle at the first halted
    // fetch ([`halt_not_entered`]).
    if !cpu.ime && !cpu.ime_pending {
        if bus.pending_halt_entry() != 0 {
            cpu.halt_bug = true;
        } else {
            cpu.halted = true;
        }
        return;
    }
    // IME set (or EI pending) with a flag already pending at entry: the CPU
    // does not halt and PC goes back onto the HALT, so the handler returns
    // onto it and it runs again (Pan Docs halt.md, the `ei` case; SameSuite
    // interrupt/ei_delay_halt). Which byte the aborted fetch reads is not
    // covered by any ROM. Rows: docs/rederivation/carryover.md S2.
    if bus.halt_entry_rewind() {
        cpu.regs.pc = cpu.regs.pc.wrapping_sub(1);
        return;
    }
    cpu.halted = true;
}

fn op_stop(cpu: &mut Cpu, bus: &mut impl Bus) {
    // Per the STOP flowchart in Pan Docs ("Using the STOP Instruction"):
    // with no interrupt pending STOP is a 2-byte opcode and the byte after
    // it is skipped — at the cost of a real read M-cycle, performed inside
    // `Bus::stop`; with IE & IF != 0 it stays a 1-byte
    // opcode with no read. Branches not modelled (the joypad input state
    // is not visible through `Bus`): a held button turns STOP into a
    // 1-byte HALT (or a plain 1-byte NOP if an interrupt is also pending).
    // An armed speed switch with an interrupt pending switches at once and
    // the dispatch follows the opcode, one M-cycle later on CPU CGB E (age
    // `caution/spsw-interrupts-*`).
    let pending = bus.pending() != 0;
    let skipped = cpu.regs.pc;
    if !pending {
        cpu.regs.pc = cpu.regs.pc.wrapping_add(1);
    }
    // true: the bus performed an armed CGB speed switch (including the
    // CPU pause while the rest of the machine runs — see `Bus::stop`) and
    // execution continues. false: deep stop; the CPU sleeps like in halt
    // mode until the joypad wakes it (see `step`).
    if !bus.stop(skipped, pending) {
        cpu.stopped = true;
    }
    if let Some(op) = bus.stop_operand_kept() {
        // The operand runs as read in STOP's own cycle, after one M-cycle
        // that reads nothing.
        bus.tick();
        bus.run_dma();
        bus.profile_pc(skipped);
        bus.check_exec(skipped, op);
        execute(cpu, bus, op);
    }
}

#[expect(clippy::too_many_lines, reason = "the SM83 opcode dispatch match")]
fn execute(cpu: &mut Cpu, bus: &mut impl Bus, op: u8) {
    match op {
        // --- 0x00..=0x3F ---
        0x00 => {}
        0x10 => op_stop(cpu, bus),
        // LD rp,nn
        0x01 | 0x11 | 0x21 | 0x31 => {
            let v = imm16(cpu, bus);
            rp_set(cpu, (op >> 4) & 3, v);
        }
        // LD (BC)/(DE)/(HL+)/(HL-),A
        0x02 => bus.write(cpu.regs.bc(), cpu.regs.a),
        0x12 => bus.write(cpu.regs.de(), cpu.regs.a),
        0x22 => {
            let hl = cpu.regs.hl();
            bus.write(hl, cpu.regs.a);
            cpu.regs.set_hl(hl.wrapping_add(1));
        }
        0x32 => {
            let hl = cpu.regs.hl();
            bus.write(hl, cpu.regs.a);
            cpu.regs.set_hl(hl.wrapping_sub(1));
        }
        // LD A,(BC)/(DE)/(HL+)/(HL-)
        0x0A => cpu.regs.a = bus.read(cpu.regs.bc()),
        0x1A => cpu.regs.a = bus.read(cpu.regs.de()),
        // The 16-bit inc/dec unit adjusts HL in the same M-cycle as the
        // read, which selects the OAM bug's "read during increase/decrease"
        // pattern when HL is in $FE00-$FEFF (Pan Docs OAM_Corruption_Bug.md,
        // "Affected Operations", "Read During Increase/Decrease"; blargg
        // oam_bug/8-instr_effect "LD A,(HL+/-) pattern", passed on
        // DMG-CPU-08). The HL+/- *stores* above stay plain writes: a write
        // during an increase "behaves just like a single write" (Pan Docs,
        // "Write During Increase/Decrease").
        0x2A => {
            let hl = cpu.regs.hl();
            cpu.regs.a = bus.read_inc(hl);
            cpu.regs.set_hl(hl.wrapping_add(1));
        }
        0x3A => {
            let hl = cpu.regs.hl();
            cpu.regs.a = bus.read_inc(hl);
            cpu.regs.set_hl(hl.wrapping_sub(1));
        }
        // INC/DEC rp: one internal cycle, no flags. The *pre*-op value
        // rides the address bus during that cycle: the inc/dec unit "is
        // directly tied to the address bus", and the bug needs the
        // content "before the operation" in $FE00-$FEFF (Pan Docs
        // OAM_Corruption_Bug.md). blargg oam_bug, passed on DMG-CPU-08:
        // 2-causes corrupts on `INC DE` / `DEC DE` from $FE00 and `INC DE`
        // from $FEFF, 4-scanline_timing and 5-timing_bug place `INC DE` in
        // mode 2, 8-instr_effect checks the pattern; 3-non_causes is clean
        // on `INC DE` from $FDFF and `DEC DE` from $FF00.
        0x03 | 0x13 | 0x23 | 0x33 => {
            let i = (op >> 4) & 3;
            let v = rp_get(cpu, i);
            rp_set(cpu, i, v.wrapping_add(1));
            bus.check_incdec16(v);
            bus.tick_addr(v);
        }
        0x0B | 0x1B | 0x2B | 0x3B => {
            let i = (op >> 4) & 3;
            let v = rp_get(cpu, i);
            rp_set(cpu, i, v.wrapping_sub(1));
            bus.check_incdec16(v);
            bus.tick_addr(v);
        }
        // INC/DEC r8 (incl. (HL): read + write cycles)
        0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C => {
            op_inc_r8(cpu, bus, (op >> 3) & 7);
        }
        0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => {
            op_dec_r8(cpu, bus, (op >> 3) & 7);
        }
        // LD r,n
        0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => {
            let v = imm8(cpu, bus);
            r8_set(cpu, bus, (op >> 3) & 7, v);
        }
        // Accumulator rotates: Z always 0
        0x07 => {
            let c = cpu.regs.a & 0x80 != 0;
            cpu.regs.a = cpu.regs.a.rotate_left(1);
            set_flags(cpu, false, false, false, c);
        }
        0x0F => {
            let c = cpu.regs.a & 0x01 != 0;
            cpu.regs.a = cpu.regs.a.rotate_right(1);
            set_flags(cpu, false, false, false, c);
        }
        0x17 => {
            let c_in = u8::from(flag(cpu, flags::C));
            let c = cpu.regs.a & 0x80 != 0;
            cpu.regs.a = cpu.regs.a << 1 | c_in;
            set_flags(cpu, false, false, false, c);
        }
        0x1F => {
            let c_in = u8::from(flag(cpu, flags::C));
            let c = cpu.regs.a & 0x01 != 0;
            cpu.regs.a = cpu.regs.a >> 1 | c_in << 7;
            set_flags(cpu, false, false, false, c);
        }
        // LD (nn),SP: low byte at nn, high at nn+1
        0x08 => {
            let addr = imm16(cpu, bus);
            bus.write(addr, cpu.regs.sp as u8);
            bus.write(addr.wrapping_add(1), (cpu.regs.sp >> 8) as u8);
        }
        0x09 | 0x19 | 0x29 | 0x39 => op_add_hl(cpu, bus, (op >> 4) & 3),
        // JR e / JR cc,e: internal cycle only when taken
        0x18 => {
            let e = imm8(cpu, bus);
            bus.tick();
            cpu.regs.pc = cpu.regs.pc.wrapping_add(e as i8 as u16);
        }
        0x20 | 0x28 | 0x30 | 0x38 => {
            let e = imm8(cpu, bus);
            if condition(cpu, (op >> 3) & 3) {
                bus.tick();
                cpu.regs.pc = cpu.regs.pc.wrapping_add(e as i8 as u16);
            }
        }
        0x27 => op_daa(cpu),
        0x2F => {
            cpu.regs.a = !cpu.regs.a;
            let z = flag(cpu, flags::Z);
            let c = flag(cpu, flags::C);
            set_flags(cpu, z, true, true, c);
        }
        0x37 => {
            let z = flag(cpu, flags::Z);
            set_flags(cpu, z, false, false, true);
        }
        0x3F => {
            let z = flag(cpu, flags::Z);
            let c = flag(cpu, flags::C);
            set_flags(cpu, z, false, false, !c);
        }

        // --- 0x40..=0xBF ---
        0x76 => op_halt(cpu, bus),
        // LD r,r' (LD B,B doubles as the mooneye debug breakpoint)
        0x40..=0x75 | 0x77..=0x7F => {
            if op == 0x40 {
                cpu.debug_breakpoint = true;
            }
            let v = r8_get(cpu, bus, op & 7);
            r8_set(cpu, bus, (op >> 3) & 7, v);
        }
        0x80..=0xBF => {
            let v = r8_get(cpu, bus, op & 7);
            alu(cpu, (op >> 3) & 7, v);
        }

        // --- 0xC0..=0xFF ---
        // RET cc: internal cycle for the condition, then pop + internal
        0xC0 | 0xC8 | 0xD0 | 0xD8 => {
            bus.tick();
            if condition(cpu, (op >> 3) & 3) {
                cpu.regs.pc = pop16(cpu, bus);
                bus.tick();
            }
        }
        0xC9 => {
            cpu.regs.pc = pop16(cpu, bus);
            bus.tick();
        }
        // RETI: like RET but IME is set immediately (no EI-style delay)
        0xD9 => {
            cpu.regs.pc = pop16(cpu, bus);
            bus.tick();
            cpu.ime = true;
        }
        0xC1 | 0xD1 | 0xE1 | 0xF1 => {
            let v = pop16(cpu, bus);
            rp2_set(cpu, (op >> 4) & 3, v);
        }
        // PUSH: internal cycle *before* the writes (POP has none). The
        // not-yet-decremented SP rides the address bus during it, the
        // inc/dec unit preparing the push (Pan Docs OAM_Corruption_Bug.md:
        // push's "implied `dec sp`" writes). blargg oam_bug/2-causes
        // `LD SP,$FE00 : PUSH BC` corrupts although both writes land at
        // $FDFF and $FDFE, outside OAM; 8-instr_effect checks the pattern
        // (passed on DMG-CPU-08).
        0xC5 | 0xD5 | 0xE5 | 0xF5 => {
            bus.tick_addr(cpu.regs.sp);
            let v = rp2_get(cpu, (op >> 4) & 3);
            push16(cpu, bus, v);
        }
        // JP nn / JP cc,nn: internal cycle only when taken
        0xC3 => {
            let nn = imm16(cpu, bus);
            bus.tick();
            cpu.regs.pc = nn;
        }
        0xC2 | 0xCA | 0xD2 | 0xDA => {
            let nn = imm16(cpu, bus);
            if condition(cpu, (op >> 3) & 3) {
                bus.tick();
                cpu.regs.pc = nn;
            }
        }
        0xE9 => cpu.regs.pc = cpu.regs.hl(),
        // CALL nn: fetch, lo, hi, internal, push hi, push lo.
        0xCD => {
            let nn = imm16(cpu, bus);
            push_internal_cycle(cpu, bus, op);
            let pc = cpu.regs.pc;
            push16(cpu, bus, pc);
            cpu.regs.pc = nn;
        }
        0xC4 | 0xCC | 0xD4 | 0xDC => {
            let nn = imm16(cpu, bus);
            if condition(cpu, (op >> 3) & 3) {
                push_internal_cycle(cpu, bus, op);
                let pc = cpu.regs.pc;
                push16(cpu, bus, pc);
                cpu.regs.pc = nn;
            }
        }
        // RST: same tail as CALL (internal, push hi, push lo)
        0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
            push_internal_cycle(cpu, bus, op);
            let pc = cpu.regs.pc;
            push16(cpu, bus, pc);
            cpu.regs.pc = u16::from(op & 0x38);
        }
        // ALU A,n
        0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
            let v = imm8(cpu, bus);
            alu(cpu, (op >> 3) & 7, v);
        }
        0xE0 => {
            let n = imm8(cpu, bus);
            bus.write(0xFF00 | u16::from(n), cpu.regs.a);
        }
        0xF0 => {
            let n = imm8(cpu, bus);
            cpu.regs.a = bus.read(0xFF00 | u16::from(n));
        }
        0xE2 => bus.write(0xFF00 | u16::from(cpu.regs.c), cpu.regs.a),
        0xF2 => cpu.regs.a = bus.read(0xFF00 | u16::from(cpu.regs.c)),
        0xEA => {
            let addr = imm16(cpu, bus);
            bus.write(addr, cpu.regs.a);
        }
        0xFA => {
            let addr = imm16(cpu, bus);
            cpu.regs.a = bus.read(addr);
        }
        // ADD SP,e: two internal cycles after the offset read
        0xE8 => {
            let r = sp_plus_e(cpu, bus);
            bus.tick();
            bus.tick();
            cpu.regs.sp = r;
        }
        // LD HL,SP+e: one internal cycle after the offset read
        0xF8 => {
            let r = sp_plus_e(cpu, bus);
            bus.tick();
            cpu.regs.set_hl(r);
        }
        // LD SP,HL: one internal cycle
        0xF9 => {
            cpu.regs.sp = cpu.regs.hl();
            push_internal_cycle(cpu, bus, op);
        }
        // DI takes effect immediately and cancels a pending EI enable
        0xF3 => {
            cpu.ime = false;
            cpu.ime_pending = false;
        }
        0xFB => cpu.ime_pending = true,
        0xCB => {
            let cb = imm8(cpu, bus);
            execute_cb(cpu, bus, cb);
        }
        // Illegal opcodes hard-lock the CPU permanently (gbctr).
        0xD3 | 0xDB | 0xDD | 0xE3 | 0xE4 | 0xEB | 0xEC | 0xED | 0xF4 | 0xFC | 0xFD => {
            cpu.locked = true;
        }
    }
}

/// The internal M-cycle of CALL nn (0xCD), a taken CALL cc, RST and
/// LD SP,HL (0xF9; `cpu.regs.sp` already holds HL), identified by `op`.
/// Called once per such instruction, at the point of the internal cycle;
/// it must advance exactly one M-cycle, through [`Bus::tick`] or, when the
/// 16-bit inc/dec unit puts a value on the address bus that the DMG OAM
/// corruption bug (Pan Docs "OAM Corruption Bug") reacts to, through
/// [`Bus::tick_addr`] with that value.
///
/// In every case the inc/dec unit drives SP's value: CALL and RST
/// pre-decrement SP for the push (gbctr: M-cycle 4 of CALL, 2 of RST,
/// address bus SP, `SP ← SP - 1`), which Pan Docs counts as one of a
/// push's two glitched writes; LD SP,HL moves HL into SP through the unit
/// (gbctr: M-cycle 2, address bus HL). gbctr's address-bus rows also
/// separate blargg `oam_bug/2-causes` (INC/DEC rr, PUSH, POP, LD A,(HL±):
/// the register on the bus) from `3-non_causes` (ADD HL,rr, ADD SP,e,
/// LD HL,SP+e: $0000 on the bus). No row runs these three with SP or HL
/// in OAM during the scan.
fn push_internal_cycle(cpu: &Cpu, bus: &mut impl Bus, _op: u8) {
    bus.tick_addr(cpu.regs.sp);
}

/// CB-prefixed rotate/shift table: 0=RLC 1=RRC 2=RL 3=RR 4=SLA 5=SRA 6=SWAP
/// 7=SRL. All set Z from the result (unlike the A-register rotates).
fn cb_rot(cpu: &mut Cpu, kind: u8, v: u8) -> u8 {
    let c_in = u8::from(flag(cpu, flags::C));
    let (r, c) = match kind {
        0 => (v.rotate_left(1), v & 0x80 != 0),
        1 => (v.rotate_right(1), v & 0x01 != 0),
        2 => (v << 1 | c_in, v & 0x80 != 0),
        3 => (v >> 1 | c_in << 7, v & 0x01 != 0),
        4 => (v << 1, v & 0x80 != 0),
        5 => (v >> 1 | (v & 0x80), v & 0x01 != 0),
        6 => (v.rotate_left(4), false),
        7 => (v >> 1, v & 0x01 != 0),
        _ => unreachable!(),
    };
    set_flags(cpu, r == 0, false, false, c);
    r
}

fn execute_cb(cpu: &mut Cpu, bus: &mut impl Bus, op: u8) {
    let idx = op & 7;
    // Decode field y (bits 5..3): the rotate/shift kind in the 0x00..=0x3F
    // range, the bit index for BIT/RES/SET.
    let y = (op >> 3) & 7;
    match op >> 6 {
        // Rotates/shifts: (HL) is read-modify-write
        0 => {
            let v = r8_get(cpu, bus, idx);
            let r = cb_rot(cpu, y, v);
            r8_set(cpu, bus, idx, r);
        }
        // BIT: read only; C preserved, H set
        1 => {
            let v = r8_get(cpu, bus, idx);
            let c = flag(cpu, flags::C);
            set_flags(cpu, v & 1 << y == 0, false, true, c);
        }
        2 => {
            let v = r8_get(cpu, bus, idx);
            r8_set(cpu, bus, idx, v & !(1 << y));
        }
        3 => {
            let v = r8_get(cpu, bus, idx);
            r8_set(cpu, bus, idx, v | 1 << y);
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
#[path = "execute_tests.rs"]
mod tests;
