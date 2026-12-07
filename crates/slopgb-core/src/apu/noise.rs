// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Noise channel (channel 4): 15-bit LFSR clocked from a 14-bit counter.
//!
//! Port of SameBoy 1.0.2 apu.c (hardware-verified): the LFSR has no private
//! period timer — a 14-bit counter increments every `divisor` 2 MHz cycles
//! (divisor = (NR43 & 7) * 4, or 2 for code 0) and the LFSR steps on each
//! RISING edge of counter bit `NR43 >> 4`. A trigger resets the LFSR but NOT
//! the counter (SameSuite channel_4_equivalent_frequencies /
//! channel_4_frequency_alignment). On CGB the counter only runs while the
//! channel is on; on the DMG family it always runs ("The noise channel can
//! step even if inactive on the DMG"). The LFSR is SameBoy's polarity:
//! seeded 0, inverted feedback `(lfsr ^ lfsr>>1 ^ 1) & 1` into bit 14 (and
//! bit 6 in 7-bit mode), output bit 0 (set = volume).
//!
//! The NR43/NR44 handlers split on the CGB revision ([`le_cgb_c`]); see the
//! table in docs/hardware-state/apu.md.

use super::envelope::Envelope;
use super::le_cgb_c;
use super::length::LengthCounter;
use crate::Model;

#[derive(Clone)]
pub(super) struct Noise {
    pub(super) enabled: bool,
    pub(super) dac: bool,
    pub(super) length: LengthCounter,
    pub(super) envelope: Envelope,
    /// NR43 bits 7-4.
    pub(super) clock_shift: u8,
    /// NR43 bit 3: 7-bit LFSR mode.
    pub(super) width7: bool,
    /// NR43 bits 2-0.
    pub(super) divisor_code: u8,
    /// 14-bit counter (SameBoy `noise_channel.counter`).
    pub(super) counter: u16,
    /// 2 MHz cycles until the next counter increment (the increment lands on
    /// the cycle that counts this down from 1).
    pub(super) counter_countdown: u16,
    /// Extra 2 MHz cycles the counter period after the next increment runs
    /// (SameBoy `noise_channel.delta`: a divisor-code-1 trigger early in the
    /// 4-cycle alignment splits its correction across two periods).
    delta: u8,
    /// The last 2 MHz cycle processed incremented the counter.
    pub(super) countdown_reloaded: bool,
    /// Free-running 2 MHz cycle counter, low bits only (SameBoy
    /// `noise_channel.alignment`); the trigger corrections key on it.
    pub(super) alignment: u8,
    /// DMG only: a trigger landing at `alignment & 3 != 0` is deferred this
    /// many 2 MHz cycles (SameBoy `dmg_delayed_start`).
    dmg_delayed_start: u8,
    pub(super) lfsr: u16,
    /// LFSR bit 0 latched at the last LFSR step.
    pub(super) current_sample: u8,
}

impl Noise {
    pub(super) fn new() -> Self {
        Self {
            enabled: false,
            dac: false,
            length: LengthCounter::new(64),
            envelope: Envelope::new(),
            clock_shift: 0,
            width7: false,
            divisor_code: 0,
            counter: 0,
            counter_countdown: 0,
            delta: 0,
            countdown_reloaded: false,
            alignment: 0,
            dmg_delayed_start: 0,
            lfsr: 0,
            current_sample: 0,
        }
    }

    /// Counter increment period in 2 MHz cycles: `(NR43 & 7) * 4`, with
    /// divisor code 0 counting as 2 (SameBoy GB_apu_run).
    fn divisor_2mhz(&self) -> u16 {
        let d = u16::from(self.divisor_code) << 2;
        if d == 0 { 2 } else { d }
    }

    /// The counter as the NR43 write's bit select sees it (SameBoy
    /// `effective_channel4_counter`, "the holy grail glitch of revision
    /// detection"): set counter bits smear into lower ones, per revision. The
    /// DMG family takes the CGB-C table (upstream: pre-CGB revisions "are
    /// assumed to be like CGB-C"). Reads the OLD NR43 width bit.
    fn effective_counter(&self, model: Model) -> u16 {
        let mut c = self.counter;
        match model {
            Model::CgbE => {
                if c & (if self.width7 { 0x40 } else { 0x80 }) != 0 {
                    c |= 0xFF;
                }
                if c & 0x1000 != 0 {
                    c |= 0x10;
                }
            }
            Model::Agb => {}
            _ => {
                if c & 8 != 0 {
                    c |= 0xE;
                }
                if c & 0x80 != 0 {
                    c |= 0xFF;
                }
                for (bit, smear) in [(0x100, 1), (0x200, 2), (0x400, 4)] {
                    if c & bit != 0 {
                        c |= smear;
                    }
                }
                if c & 0x800 != 0 {
                    if self.width7 {
                        c |= 0x400;
                    }
                    c |= 8;
                }
                if c & 0x1000 != 0 {
                    c |= 0x10;
                }
                if c & 0x2000 != 0 {
                    c |= 0x20;
                }
            }
        }
        c
    }

    /// NR43 write (SameBoy GB_IO_NR43): the bit select moves under the
    /// effective counter, and a select that now reads 1 steps the LFSR — on
    /// CGB-C and older even when it already read 1, as a 7-bit step. A write
    /// landing on a counter-increment cycle reloads the countdown from the
    /// new divisor plus an alignment term.
    pub(super) fn write_nr43(&mut self, value: u8, model: Model) {
        let le_c = le_cgb_c(model);
        let eff = self.effective_counter(model);
        let old_bit = (eff >> self.clock_shift) & 1 != 0;
        self.clock_shift = value >> 4;
        self.width7 = value & 0x08 != 0;
        self.divisor_code = value & 0x07;
        let new_bit = (eff >> self.clock_shift) & 1 != 0;
        if self.countdown_reloaded {
            let divisor = self.divisor_2mhz();
            let table = if le_c { [2, 1, 4, 3] } else { [2, 1, 0, 3] };
            self.counter_countdown = divisor
                + if divisor == 2 {
                    0
                } else {
                    table[usize::from(self.alignment & 3)]
                };
            self.delta = 0;
        }
        if new_bit && (!old_bit || le_c) {
            if le_c {
                let width7 = std::mem::replace(&mut self.width7, true);
                self.step_lfsr();
                self.width7 = width7;
            } else {
                self.step_lfsr();
            }
        }
    }

    pub(super) fn read_nr43(&self) -> u8 {
        (self.clock_shift << 4) | (u8::from(self.width7) << 3) | self.divisor_code
    }

    /// One LFSR step: inverted-feedback 15-bit shift (SameBoy `step_lfsr`),
    /// latching bit 0 as the output sample.
    fn step_lfsr(&mut self) {
        let high_mask: u16 = if self.width7 { 0x4040 } else { 0x4000 };
        let new_high = (self.lfsr ^ (self.lfsr >> 1) ^ 1) & 1 == 1;
        self.lfsr >>= 1;
        if new_high {
            self.lfsr |= high_mask;
        } else {
            // Not redundant: relevant when switching LFSR widths.
            self.lfsr &= !high_mask;
        }
        self.current_sample = (self.lfsr & 1) as u8;
    }

    /// Advance one 2 MHz cycle; returns whether the LFSR stepped. On CGB the
    /// counter only runs while the channel is on.
    pub(super) fn step(&mut self, model: Model) -> bool {
        let start = self.dmg_delayed_start != 0 && {
            self.dmg_delayed_start -= 1;
            self.dmg_delayed_start == 0
        };
        self.alignment = self.alignment.wrapping_add(1);
        let mut stepped = false;
        if self.enabled || !model.is_cgb() {
            let divisor = self.divisor_2mhz();
            if self.counter_countdown == 0 {
                self.counter_countdown = divisor;
            }
            if self.counter_countdown == 1 {
                self.counter_countdown = divisor + u16::from(std::mem::take(&mut self.delta));
                // Clock shifts 14/15 tap above the 14-bit counter: no edges,
                // the LFSR freezes (Pan Docs: "no clocks").
                let old_bit = (self.counter >> self.clock_shift) & 1 != 0;
                self.counter = (self.counter + 1) & 0x3FFF;
                let new_bit = (self.counter >> self.clock_shift) & 1 != 0;
                if new_bit && !old_bit {
                    self.step_lfsr();
                    stepped = true;
                }
                self.countdown_reloaded = true;
            } else {
                self.counter_countdown -= 1;
                self.countdown_reloaded = false;
            }
        }
        if start {
            // The deferred NR44 write lands after this cycle (SameBoy
            // `start_ch4`); the DMG never leaves single speed, where `lf_div`
            // reads 1.
            self.trigger(model, 1, false);
        }
        stepped
    }

    /// Current digital output, 0-15: the latched LFSR bit times the live
    /// envelope volume.
    pub(super) fn digital(&self) -> u8 {
        if self.enabled && self.current_sample == 1 {
            self.envelope.volume
        } else {
            0
        }
    }

    /// NR44 trigger (SameBoy GB_IO_NR44). `lf_div` is the APU's 2 MHz phase
    /// bit, `ds` double speed. On the DMG family a trigger at `alignment & 3
    /// != 0` releases the envelope now and defers the rest 6 2 MHz cycles;
    /// otherwise the LFSR resets (NOT the counter) and the countdown reloads
    /// with the alignment corrections measured on hardware, which differ
    /// between CGB-C-and-older and CGB-D-and-newer.
    pub(super) fn trigger(&mut self, model: Model, lf_div: u16, ds: bool) {
        self.envelope.release();
        if !model.is_cgb() && self.alignment & 3 != 0 {
            self.dmg_delayed_start = 6;
            return;
        }
        let le_c = le_cgb_c(model);
        let divisor = self.divisor_2mhz();
        self.delta = 0;
        let mut cd = divisor + 4;
        if divisor == 2 {
            if le_c {
                cd += lf_div;
                if !ds {
                    cd -= 1;
                }
            } else {
                cd += 1 - lf_div;
            }
        } else {
            let table = if le_c { [2, 1, 4, 3] } else { [2, 1, 0, 3] };
            cd += table[usize::from(self.alignment & 3)];
            if (self.alignment.wrapping_add(1) & 3) < 2 {
                if self.divisor_code == 1 {
                    cd -= 2;
                    self.delta = 2;
                } else {
                    cd -= 4;
                }
            }
        }
        if le_c {
            if ds {
                if self.clock_shift == 0 && self.divisor_code != 0 {
                    cd -= 1;
                } else if self.clock_shift != 0 && self.divisor_code == 0 {
                    cd += 1;
                }
            } else {
                cd -= 2;
            }
        }
        self.counter_countdown = cd;
        self.envelope.trigger();
        self.lfsr = 0;
        self.current_sample = 0;
        self.enabled = self.dac;
    }

    pub(super) fn power_off(&mut self, clear_length_counter: bool) {
        let length = std::mem::replace(&mut self.length, LengthCounter::new(64));
        *self = Self::new();
        self.length = length;
        self.length.power_off(clear_length_counter);
    }
}

// --- Save state (see `crate::state`) ---
impl Noise {
    pub(super) fn write_state(&self, w: &mut crate::state::Writer) {
        w.bool(self.enabled);
        w.bool(self.dac);
        self.length.write_state(w);
        self.envelope.write_state(w);
        w.u8(self.clock_shift);
        w.bool(self.width7);
        w.u8(self.divisor_code);
        w.u16(self.counter);
        w.u16(self.counter_countdown);
        w.u8(self.delta);
        w.bool(self.countdown_reloaded);
        w.u8(self.alignment);
        w.u8(self.dmg_delayed_start);
        w.u16(self.lfsr);
        w.u8(self.current_sample);
    }
    pub(super) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.enabled = r.bool()?;
        self.dac = r.bool()?;
        self.length.read_state(r)?;
        self.envelope.read_state(r)?;
        self.clock_shift = r.u8()?;
        self.width7 = r.bool()?;
        self.divisor_code = r.u8()?;
        self.counter = r.u16()?;
        self.counter_countdown = r.u16()?;
        if r.version() >= 22 {
            self.delta = r.u8()?;
        } else {
            // Up to v21: four counter run/step flags of the noise model v22
            // replaced with SameBoy 1.0.2's; none maps onto `delta`.
            r.skip(4)?;
        }
        self.countdown_reloaded = r.bool()?;
        self.alignment = r.u8()?;
        self.dmg_delayed_start = r.u8()?;
        self.lfsr = r.u16()?;
        self.current_sample = r.u8()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing_noise(nr43: u8) -> Noise {
        let mut n = Noise::new();
        n.envelope.write(0xF0); // volume 15
        n.dac = true;
        n.write_nr43(nr43, Model::Cgb);
        n.trigger(Model::Cgb, 1, false);
        n
    }

    /// Step until the LFSR changes; returns the 2 MHz cycle count taken.
    fn cycles_to_lfsr_step(n: &mut Noise) -> u32 {
        let lfsr = n.lfsr;
        let mut c = 0;
        while n.lfsr == lfsr {
            n.step(Model::Cgb);
            c += 1;
            assert!(c < 100_000, "LFSR never stepped");
        }
        c
    }

    #[test]
    fn nr43_round_trips() {
        let mut n = Noise::new();
        n.write_nr43(0xAD, Model::Cgb);
        assert_eq!(n.read_nr43(), 0xAD);
        assert_eq!(n.clock_shift, 0xA);
        assert!(n.width7);
        assert_eq!(n.divisor_code, 5);
    }

    #[test]
    fn lfsr_steps_on_rising_edge_of_tapped_counter_bit() {
        // Divisor code 1 (4 2MHz cycles per counter increment), shift 0:
        // bit 0 of the counter rises every second increment — the LFSR
        // steps every 8 cycles in steady state.
        let mut n = playing_noise(0x01);
        cycles_to_lfsr_step(&mut n); // consume the trigger-time alignment
        // ...and the trigger's split correction: a code-1 trigger early in
        // the alignment lengthens the second counter period by 2 (`delta`).
        assert_eq!(cycles_to_lfsr_step(&mut n), 10);
        assert_eq!(cycles_to_lfsr_step(&mut n), 8);
        assert_eq!(cycles_to_lfsr_step(&mut n), 8);
        // Effective LFSR rate: divisor * 2^(shift+1) cycles. Shift 1
        // doubles it.
        let mut n = playing_noise(0x11);
        cycles_to_lfsr_step(&mut n);
        assert_eq!(cycles_to_lfsr_step(&mut n), 16);
    }

    /// The trigger's first counter increment, from a fresh APU (alignment 0,
    /// single speed, `lf_div` 1), for divisor code 0: CGB-C and older run 4
    /// 2 MHz cycles, CGB-D and newer 6 (SameBoy apu.c GB_IO_NR44; a SameBoy
    /// 1.0.2 trace of SameSuite channel_4_lfsr shows the same 4 vs 6).
    #[test]
    fn trigger_countdown_splits_on_the_cgb_revision() {
        for (model, want) in [(Model::Cgb, 4), (Model::CgbE, 6), (Model::Agb, 6)] {
            let mut n = Noise::new();
            n.dac = true;
            n.write_nr43(0x08, model);
            n.trigger(model, 1, false);
            assert_eq!(n.counter_countdown, want, "{model:?}");
        }
    }

    /// An NR43 write whose new bit select already reads 1 steps the LFSR on
    /// CGB-C and older (as a 7-bit step) but not on CGB-E (SameBoy GB_IO_NR43,
    /// `new_bit && (!old_bit || model <= GB_MODEL_CGB_C)`).
    #[test]
    fn nr43_write_onto_a_set_bit_steps_the_lfsr_on_cgb_c_only() {
        for (model, steps) in [(Model::Cgb, true), (Model::CgbE, false)] {
            let mut n = Noise::new();
            n.counter = 0x0002; // bit 1 set, nothing for the tables to smear
            n.write_nr43(0x10, model); // select bit 1: 0 -> 1 below
            n.lfsr = 0;
            n.write_nr43(0x10, model); // select stays on the set bit
            assert_eq!(n.lfsr != 0, steps, "{model:?}");
        }
    }

    /// The bit select reads a smeared counter (SameBoy
    /// `effective_channel4_counter`): on CGB-C counter bit 7 sets every lower
    /// bit, on CGB-E only in 15-bit mode (7-bit mode keys on bit 6).
    #[test]
    fn nr43_bit_select_reads_the_revision_smeared_counter() {
        let mut c = Noise::new();
        c.counter = 0x0080;
        assert_eq!(c.effective_counter(Model::Cgb), 0x00FF);
        assert_eq!(c.effective_counter(Model::CgbE), 0x00FF);
        c.width7 = true;
        assert_eq!(c.effective_counter(Model::CgbE), 0x0080);
        c.counter = 0x0040;
        assert_eq!(c.effective_counter(Model::CgbE), 0x00FF);
        assert_eq!(c.effective_counter(Model::Agb), 0x0040);
    }

    #[test]
    fn lfsr_15bit_sequence_from_zero_seed() {
        // SameBoy polarity: seed 0, inverted feedback into bit 14, output
        // bit 0 (set = audible). First step turns bit 14 on; ones reach
        // bit 0 after 15 steps.
        let mut n = Noise::new();
        n.enabled = true;
        n.step_lfsr();
        assert_eq!(n.lfsr, 0x4000);
        n.step_lfsr();
        assert_eq!(n.lfsr, 0x6000);
        let mut n = Noise::new();
        n.enabled = true;
        for _ in 0..14 {
            n.step_lfsr();
        }
        assert_eq!(n.lfsr, 0x7FFE);
        assert_eq!(n.current_sample, 0);
        n.step_lfsr();
        assert_eq!(n.current_sample, 1, "ones reach bit 0 after 15 steps");
    }

    #[test]
    fn lfsr_15bit_period_is_32767() {
        let mut n = Noise::new();
        n.step_lfsr(); // leave the all-zero state
        let snapshot = n.lfsr;
        let mut count = 0u32;
        loop {
            n.step_lfsr();
            count += 1;
            if n.lfsr == snapshot {
                break;
            }
            assert!(count < 40_000, "LFSR never returned to snapshot");
        }
        assert_eq!(count, 32767);
    }

    #[test]
    fn lfsr_7bit_period_is_127() {
        let mut n = Noise::new();
        n.width7 = true;
        for _ in 0..200 {
            n.step_lfsr();
        }
        let snapshot = n.lfsr;
        let mut count = 0u32;
        loop {
            n.step_lfsr();
            count += 1;
            if n.lfsr == snapshot {
                break;
            }
            assert!(count < 1000, "no 7-bit cycle found");
        }
        assert_eq!(count, 127);
    }

    #[test]
    fn output_is_latched_bit0_times_volume() {
        let mut n = Noise::new();
        n.enabled = true;
        n.envelope.write(0x90);
        n.envelope.trigger(); // volume 9
        n.lfsr = 0x7FFE;
        n.step_lfsr(); // bit 0 becomes 1 (15 ones case ends in bit 0 set)
        assert_eq!(n.current_sample, 1);
        assert_eq!(n.digital(), 9);
        n.enabled = false;
        assert_eq!(n.digital(), 0);
    }

    #[test]
    fn shift_14_and_15_freeze_lfsr() {
        // The tapped bit sits above the 14-bit counter: no rising edges.
        for shift in [14u8, 15] {
            let mut n = playing_noise(shift << 4);
            for _ in 0..(8u32 << 15) + 16 {
                n.step(Model::Cgb);
            }
            assert_eq!(n.lfsr, 0, "shift {shift}");
        }
    }

    #[test]
    fn trigger_resets_lfsr_but_not_the_counter() {
        // SameSuite channel_4_equivalent_frequencies /
        // channel_4_frequency_alignment: the 14-bit counter keeps its value
        // through triggers — only the LFSR restarts.
        let mut n = playing_noise(0x01);
        for _ in 0..99 {
            n.step(Model::Cgb);
        }
        let counter = n.counter;
        assert_ne!(n.lfsr, 0);
        assert!(counter > 0);
        n.trigger(Model::Cgb, 1, false);
        assert_eq!(n.lfsr, 0);
        assert_eq!(n.counter, counter, "counter must keep its value");
    }

    #[test]
    fn counter_stops_with_the_channel_on_cgb_but_not_on_dmg() {
        // SameBoy GB_apu_run: "The noise channel can step even if inactive
        // on the DMG" — counter and LFSR both.
        for (model, runs) in [(Model::Cgb, false), (Model::Dmg, true)] {
            let mut n = playing_noise(0x00);
            for _ in 0..50 {
                n.step(model);
            }
            n.enabled = false; // e.g. length expiry
            let (counter, lfsr) = (n.counter, n.lfsr);
            for _ in 0..64 {
                n.step(model);
            }
            assert_eq!(n.counter != counter, runs, "{model:?} counter");
            assert_eq!(n.lfsr != lfsr, runs, "{model:?} LFSR");
        }
    }

    #[test]
    fn dmg_trigger_is_delayed_6_cycles_when_misaligned() {
        // SameBoy GB_IO_NR44: on DMG a trigger at alignment & 3 != 0 defers
        // the actual start by 6 2 MHz cycles.
        let mut n = Noise::new();
        n.envelope.write(0xF0);
        n.dac = true;
        n.write_nr43(0x01, Model::Dmg);
        n.step(Model::Dmg);
        n.step(Model::Dmg); // alignment = 2
        n.trigger(Model::Dmg, 1, false);
        assert!(!n.enabled, "start deferred");
        for _ in 0..5 {
            n.step(Model::Dmg);
        }
        assert!(!n.enabled, "still deferred");
        n.step(Model::Dmg);
        assert!(n.enabled, "started after 6 cycles");
    }

    #[test]
    fn power_off_resets_noise_state_but_keeps_dmg_length() {
        let mut n = playing_noise(0x35);
        n.length.load(64 - 12);
        for _ in 0..100 {
            n.step(Model::Cgb);
        }
        n.power_off(false);
        assert!(!n.enabled);
        assert_eq!(n.counter, 0);
        assert_eq!(n.alignment, 0);
        assert_eq!(n.read_nr43(), 0);
        assert_eq!(n.length.counter, 12, "DMG keeps the length counter");
        let mut n = playing_noise(0x35);
        n.length.load(64 - 12);
        n.power_off(true);
        assert_eq!(n.length.counter, 0, "CGB clears it");
    }
}
