// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Interrupt acknowledge, HALT wake and entry, IF / STAT write commits, and
//! STOP with the CGB speed switch (docs/rederivation/interrupts-halt-stop.md
//! "Specification" and "Implementation status"). The `Bus` trait impl
//! (`bus.rs`) and the per-M-cycle advance (`tick.rs`) call these; the CPU
//! side (`cpu/execute.rs`) drives the dispatch, the halt loop and the STOP
//! opcode through `Bus`.
//!
//! One time base: every IF source sets its bit at a known point of the
//! M-cycle (the timer's reload substep, the PPU dot's clock step, the serial
//! port at the cycle's end). The halted CPU's wake check, the acknowledge and
//! the write commits are comparisons against those points.

use super::*;
use crate::state::{Reader, StateError, Writer};
use crate::timer::{STOP_CARRY_REACH, STOP_CARRY_REACH_CGB_E, TimerTick};

/// Machine M-cycles of a speed switch's pause after the divider clear: the
/// divider runs `2^17` counts (4 per M-cycle) and the CPU clock restarts as
/// it wraps the second time. `speedchange{,2}_div{,_nop}_{1,2}` read DIV
/// `00` / `01` on the 62nd / 63rd M-cycle after the first fetch (the divider
/// as if cleared in the M-cycle before it), and the `speedchange*_ly44_m3_*`
/// STAT ladders put the release 65545 / 131080 dots after the STOP fetch
/// (spec "The speed switch", `stop-ppu-rows.tsv`).
const PAUSE_MCYCLES: u32 = 1 << 15;

/// The acknowledge, halt-wake, write-commit and speed-switch state the
/// interconnect carries between M-cycles.
#[derive(Clone, Default)]
pub(super) struct IrqHaltStop {
    /// IF bits that went from 0 to 1 during the M-cycle last ticked.
    rose: u8,
    /// Of [`Self::rose`], the bits set in that M-cycle's second half.
    rose_second_half: u8,
    /// IF bits raised by the PPU dot a write commit ran ahead
    /// ([`Self::lead_steps`]): rises of the next M-cycle's first half.
    lead_rose: u8,
    /// Clock steps (from cc 1) of the next M-cycle whose PPU half-dots a
    /// write commit already ran.
    lead_steps: u8,
    /// The bit an acknowledge just cleared, for the M-cycle after it: a PPU
    /// rise of that bit in the cycle's first half is consumed by the clear.
    ack_ppu: u8,
    /// The same for the timer and serial bits, over the whole M-cycle
    /// (CGB family only).
    ack_timer_serial: u8,
    /// The core clock gated at the end of the M-cycle last ticked: the
    /// halted CPU's first check after it sees only bits that stood before
    /// the next M-cycle, on every model.
    gate_fresh: bool,
    /// M-cycle starts until an immediate speed switch's divider clear,
    /// which lands one M-cycle before the one it is applied in (0: none).
    div_clear_due: u8,
    /// Machine M-cycles ticked, wrapping; the pause counts its own with it.
    mcycles: u32,
}

impl Interconnect {
    /// OR `bits` into IF as set at the current point of the M-cycle,
    /// `second_half` saying which half.
    fn irq_raise(&mut self, bits: u8, second_half: bool) {
        let fresh = bits & IF_MASK & !self.intf;
        self.intf |= bits & IF_MASK;
        self.irq.rose |= fresh;
        if second_half {
            self.irq.rose_second_half |= fresh;
        }
    }

    /// The timer's result for this M-cycle. Called by `tick_machine` once
    /// per M-cycle, right after `Timer::tick` and before the OAM DMA step and
    /// the PPU dots: the M-cycle's interrupt bookkeeping starts here.
    pub(super) fn irq_fold_timer(&mut self, t: TimerTick) {
        if self.irq.div_clear_due > 0 {
            self.irq.div_clear_due -= 1;
            if self.irq.div_clear_due == 0 {
                self.stop_div_clear_late();
            }
        }
        self.irq.rose = std::mem::take(&mut self.irq.lead_rose);
        self.irq.rose_second_half = 0;
        self.irq_raise(t.iff & !self.irq.ack_timer_serial, t.late);
    }

    /// The raw IF bits of a completed PPU dot, `cc` (1..=4) being the CPU
    /// clock step of the M-cycle the dot belongs to.
    pub(super) fn irq_fold_ppu(&mut self, ppu_if: u8, cc: u8) {
        let mut bits = ppu_if;
        if cc <= 2 {
            bits &= !self.irq.ack_ppu;
        }
        self.irq_raise(bits, cc > 2);
    }

    /// The serial port's IF bits for this M-cycle, set at its end.
    pub(super) fn irq_fold_serial(&mut self, iff: u8) {
        self.irq_raise(iff & !self.irq.ack_timer_serial, true);
    }

    /// End of a machine M-cycle: an acknowledge's consuming window closes.
    pub(super) fn irq_mcycle_end(&mut self) {
        self.irq.ack_ppu = 0;
        self.irq.ack_timer_serial = 0;
        self.irq.mcycles = self.irq.mcycles.wrapping_add(1);
    }

    /// A CPU write to `addr` is being committed, after the cycle's
    /// `tick_machine`. An IF write (every model) and a CGB single-speed STAT
    /// write take effect one dot into the next M-cycle: that dot's PPU events
    /// run first, so a rise on it is cleared by an IF write of 0, and the
    /// next M-cycle skips them ([`Self::irq_write_lead_repays`]). Spec "Write
    /// commit `W`": `m2int_m0irq_scx{3,4}_ifw{,_ds}_{1,2}`,
    /// `m0enable/disable_scx{0,1}` [cgb04c].
    pub(super) fn irq_write_commit_lead(&mut self, addr: u16) {
        let leads = addr == 0xFF0F || (addr == 0xFF41 && self.model.is_cgb() && !self.double_speed);
        if !leads {
            return;
        }
        // One dot: one clock step in single speed, two in double speed.
        let (steps, half_dots) = if self.double_speed { (2, 1) } else { (1, 2) };
        let held = (self.irq.rose, self.irq.rose_second_half);
        self.irq.rose = 0;
        for cc in 1..=steps {
            for _ in 0..half_dots {
                let ppu_if = self.ppu.tick_half();
                if self.ppu.dot_completed() {
                    self.fold_ppu_events(ppu_if, cc);
                }
            }
        }
        self.irq.lead_rose = self.irq.rose;
        (self.irq.rose, self.irq.rose_second_half) = held;
        self.irq.lead_steps = steps;
    }

    /// Whether the PPU half-dots of clock step `cc` (1..=4) of the M-cycle
    /// being ticked already ran: ahead of a write commit, or held back by a
    /// speed switch leaving double speed.
    pub(super) fn irq_write_lead_repays(&mut self, cc: u8) -> bool {
        if self.irq.lead_steps == 0 {
            return false;
        }
        // A loaded state can carry any count: the M-cycle's last step ends it.
        if cc >= self.irq.lead_steps.min(4) {
            self.irq.lead_steps = 0;
        }
        true
    }

    /// The CPU core clock was gated (`halted`) or released.
    pub(super) fn irq_halt_gate_changed(&mut self, halted: bool) {
        self.irq.gate_fresh = halted;
    }

    /// `IE AND IF` as the halted CPU's wake check sees it. The check comes
    /// before the running CPU's read sample: half an M-cycle on the DMG
    /// family, a whole one on the CGB family (spec "Wake `L`":
    /// `halt/m0int_m0stat_scx{2,3,4,5}_*`, `..._ds_*`), so a bit set after
    /// it waits for the next M-cycle. The first check after the clock gates
    /// takes the whole M-cycle on every model (oracle only).
    fn halt_wake_view(&self) -> u8 {
        let unseen = if self.model.is_cgb() || self.irq.gate_fresh {
            self.irq.rose
        } else {
            self.irq.rose_second_half
        };
        self.intf & self.ie & IF_MASK & !unseen
    }

    /// `Bus::pending_halt_wake_mid`: the halted CPU's wake sample, taken
    /// once per idle M-cycle after the cycle's fetch.
    pub(super) fn halt_wake_mid_impl(&mut self) -> u8 {
        let view = self.halt_wake_view();
        self.irq.gate_fresh = false;
        view
    }

    /// `Bus::pending_halt_wake`: the same sample without advancing anything.
    pub(super) fn halt_wake_impl(&self) -> u8 {
        self.halt_wake_view()
    }

    /// `Bus::ack`: the dispatch chose interrupt `bit` (0..=4) and clears it
    /// from IF, after the PC-low push. The clear also consumes a re-set of
    /// the bit by its own source in the next M-cycle: a VBlank / STAT rise in
    /// that cycle's first half (the seven `late_*_retrigger` pairs, both
    /// models), a timer or serial set anywhere in it on the CGB family
    /// (`tima/tc00_irq_late_retrigger_2`,
    /// `serial/start_wait_trigger_int8_read_if_2`: `E4` / `E8` on dmg08,
    /// `E0` on cgb04c).
    pub(super) fn ack_impl(&mut self, bit: u8) {
        let mask = 1 << bit;
        self.intf &= !mask;
        match bit {
            0 | 1 => self.irq.ack_ppu = mask,
            2 | 3 if self.model.is_cgb() => self.irq.ack_timer_serial = mask,
            _ => {}
        }
    }

    /// `Bus::pending_halt_entry`: HALT's own entry decision with IME clear,
    /// nonzero meaning "do not halt, arm the halt bug". The decision is
    /// taken at the sample of `P`, the M-cycle after HALT's fetch: in single
    /// speed it sees the mode-0 STAT rise that `P` brings
    /// (`halt/late_m0irq_halt_dec_scx2_2` against
    /// `late_m0irq_halt_m0stat_scx3_{2a,2b}`); other rises in `P`, and any
    /// in double speed, are left to the wake check (oracle only).
    pub(super) fn halt_entry_impl(&mut self) -> u8 {
        let m0 = if !self.double_speed && self.ppu.m0_irq_rise_within(4) {
            0x02
        } else {
            0
        };
        (self.intf | m0) & self.ie & IF_MASK
    }

    /// `Bus::halt_entry_rewind`: HALT with IME set (or EI pending). True
    /// when the halt is not entered and PC rewinds onto the HALT, by the
    /// same decision as [`Self::halt_entry_impl`].
    pub(super) fn halt_entry_rewind_impl(&mut self) -> bool {
        self.halt_entry_impl() != 0
    }

    /// The acknowledge, halt and STOP portion of the interconnect's
    /// save-state stream, between `ie` and the OAM DMA portion: what can be
    /// in flight at an instruction boundary (a write commit's run-ahead dot,
    /// the first gated M-cycle, a deferred divider clear). The HBlank-DMA
    /// gate after a HALT that did not hold is the VRAM DMA engine's, in its
    /// own portion.
    pub(super) fn write_irq_halt_stop_state(&self, w: &mut Writer) {
        w.u8(self.irq.lead_steps);
        w.u8(self.irq.lead_rose);
        w.bool(self.irq.gate_fresh);
        w.u8(self.irq.div_clear_due);
    }

    /// Reads what [`Self::write_irq_halt_stop_state`] writes, and the older
    /// streams' block in that span (docs/ui-state/save-states-and-link.md):
    /// v36-v38 (7 bytes) keep the deferred divider clear (byte 3), which
    /// means the same here, and v39 (6 bytes, without the HBlank-DMA gate)
    /// keeps it in byte 2; the rest of an older block is dropped. The
    /// HBlank-DMA gate of v26-v38 (byte 2 from v36, byte 31 before) goes to
    /// the VRAM DMA engine (`read_vram_dma_halt_byte_v38`).
    pub(super) fn read_irq_halt_stop_state(
        &mut self,
        r: &mut Reader<'_>,
    ) -> Result<(), StateError> {
        match r.version() {
            40.. => {
                self.irq.lead_steps = r.u8()?;
                self.irq.lead_rose = r.u8()?;
                self.irq.gate_fresh = r.bool()?;
                self.irq.div_clear_due = r.u8()?;
            }
            39 => {
                let old = r.bytes_vec(6)?;
                self.irq.div_clear_due = old[2];
            }
            36..=38 => {
                let old = r.bytes_vec(7)?;
                self.read_vram_dma_halt_byte_v38(old[2]);
                self.irq.div_clear_due = old[3];
            }
            26..=27 => {
                let old = r.bytes_vec(39)?;
                self.read_vram_dma_halt_byte_v38(old[31]);
            }
            26.. => {
                let old = r.bytes_vec(40)?;
                self.read_vram_dma_halt_byte_v38(old[31]);
            }
            19..=25 => r.skip(39)?,
            2.. => r.skip(40)?,
            _ => {}
        }
        Ok(())
    }
}

mod stop;
