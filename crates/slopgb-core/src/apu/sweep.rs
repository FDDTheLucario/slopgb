// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Channel 1's frequency sweep (docs/rederivation/apu.md §Analysis: task 7;
//! die sheets 12, 13). Four pieces, every timing one of their clocks:
//!
//! - the frequency register (NR13 / NR14) is the adder's accumulator: the
//!   *write-back* clocks the sum into it;
//! - a 3-bit sweep timer, loaded with NR10's pace by the restart and by each
//!   sweep tick, clocked by sequencer stage 1's fall; its end is the *sweep
//!   tick*, held off while the pace reads 0;
//! - an 11-bit shift register and a 3-bit shift counter: the restart and the
//!   sweep tick copy the frequency into the register and load the counter
//!   with NR10's step, which then shifts the copy once per 1 MHz cycle;
//! - two latches and a combinational adder: when the counter ends, a strobe
//!   on the 2 MHz clock (the *calculation instant*) latches A = the
//!   frequency and B = the shifted copy, inverted while NR10's direction bit
//!   is set; `sum = A + B + direction` with NR10's live direction bit, and
//!   an *overflow* (direction clear, carry out) turns the channel off.
//!
//! Instants are master-clock dots on the APU's real-time count (`Clock`).

#[derive(Clone, Default)]
pub(super) struct Sweep {
    /// NR10 as written.
    pub(super) reg: u8,
    /// The sweep timer (3 bits).
    pub(super) timer: u8,
    /// The shift register's copy of the frequency.
    pub(super) copy: u16,
    /// The shift counter as loaded: the shifts the copy takes.
    pub(super) shifts: u8,
    /// The adder's two latched inputs.
    pub(super) a: u16,
    pub(super) b: u16,
    /// A calculation with the direction bit set has latched since the
    /// restart (Pan Docs §Obscure Behavior: leaving subtract mode after one
    /// turns the channel off).
    pub(super) subtracted: bool,
    /// The calculation instant, while the shift counter runs.
    pub(super) calc_at: Option<u32>,
    /// The calculation in flight was started by the restart, not by a sweep
    /// tick. No rule reads it: it is kept for the save-state layout.
    pub(super) from_restart: bool,
    /// A calculation the shift clock's gate stopped (NR10's step written 0
    /// while it ran).
    pub(super) stalled: bool,
    /// The restart's hold on the timer: a sequencer clock before this
    /// instant is lost.
    pub(super) hold_until: Option<u32>,
    /// The write-back is armed: set by the restart and the APU reset, never
    /// cleared. It writes the sum wrapped to 11 bits whether or not it
    /// carried: a channel its DAC, its length counter, leaving subtract mode
    /// or an overflow turned off still takes it (oracle only: a sweep tick
    /// after each of these kills moves the period the next trigger plays, on
    /// `cgbe`, `agb` and `cgb`: after the restart's overflow at `$600` with
    /// NR10 = `$11` it plays `$x80`, `$x81` once NR10 turned subtracting,
    /// docs/rederivation/apu.md §Implementation round 4; a
    /// `channel_1_sweep`-style kernel reading the period after such a tick
    /// would settle it).
    pub(super) live: bool,
}

/// `a` is before `b` on the wrapping dot count.
pub(super) fn before(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

impl Sweep {
    pub(super) fn pace(&self) -> u8 {
        (self.reg >> 4) & 7
    }

    /// The APU reset (power-off): NR10, the shift register and the latches
    /// clear, the write-back is armed, and the timer is cleared, which puts
    /// it seven clocks from its end, as an up counter ending at all ones
    /// (oracle only: after a power cycle, with channel 1 not triggered
    /// since, the 7th sweep clock is a tick at any NR10 written before it,
    /// and it writes back the cleared latches' sum, the carry-in alone,
    /// even after an overflow kill before the power cycle; register fuzz
    /// seed 168 on every revision. A `channel_1_sweep`-style kernel run
    /// after a power cycle, with no trigger before its first sweep tick,
    /// would settle it).
    pub(super) fn reset() -> Self {
        Self {
            timer: 7,
            live: true,
            ..Self::default()
        }
    }

    pub(super) fn step(&self) -> u8 {
        self.reg & 7
    }

    fn subtracting(&self) -> bool {
        self.reg & 8 != 0
    }

    /// The adder's sum, the carry-in being NR10's live direction bit.
    fn sum(&self) -> u16 {
        self.a + self.b + u16::from(self.subtracting())
    }

    /// An overflow: direction clear and a carry out of the 11-bit sum.
    fn overflow(&self) -> bool {
        !self.subtracting() && self.sum() > 0x7FF
    }

    /// The shifted copy as the B latch takes it.
    fn shifted(&self) -> u16 {
        let b = self.copy >> self.shifts;
        if self.subtracting() { b ^ 0x7FF } else { b }
    }

    /// The channel's restart (an NR14 trigger): the timer loads the pace,
    /// the latches clear, the copy and the shift counter load, and a
    /// calculation starts at `calc` when the step is not 0. A sequencer
    /// clock before `hold_until` is lost.
    pub(super) fn restart(&mut self, period: u16, hold_until: u32, calc: u32) {
        self.timer = self.pace();
        self.a = 0;
        self.b = 0;
        self.subtracted = false;
        self.copy = period;
        self.shifts = self.step();
        self.stalled = false;
        self.hold_until = Some(hold_until);
        self.calc_at = (self.step() != 0).then_some(calc);
        self.from_restart = true;
        self.live = true;
    }

    /// Sequencer stage 1's fall at instant `t`: the timer counts (a timer
    /// at 0 wraps to 7: "the timer treats a period of 0 as 8") and its end
    /// is a sweep tick unless the pace reads 0. Returns whether it ticks.
    pub(super) fn clock(&mut self, t: u32) -> bool {
        if let Some(h) = self.hold_until {
            if before(t, h) {
                return false;
            }
            self.hold_until = None;
        }
        self.timer = if self.timer == 0 { 7 } else { self.timer - 1 };
        self.timer == 0 && self.pace() != 0
    }

    /// A sweep tick at `t` on a channel with frequency `period`: the timer
    /// reloads; the write-back writes the sum when the step is not 0 and the
    /// write-back is armed ([`Self::live`]); then the next calculation
    /// starts from the frequency, at `calc`.
    ///
    /// The write-back is the adder's sum of the latches as they stand, so a
    /// tick while the restart's own calculation still shifts writes the
    /// cleared latches' sum, the carry-in alone (DMG-CPU B sheets 12 and 13:
    /// the restart clears both latches through `KYLY`; they load only on
    /// `ADAD`, the strobe `BYTE` raises when the shift counter ends, and the
    /// tick `BEXA` resets `BYTE` and reloads that counter; `BEXA` clocks the
    /// sum into the frequency register, `CH1_FREQ_UPD`). No row has a tick
    /// there: a `channel_1_sweep_restart`-style kernel with the tick inside
    /// the restart's calculation, reading the period it plays, would show it.
    pub(super) fn tick(&mut self, period: u16, calc: u32) -> Option<u16> {
        self.timer = self.pace();
        let new = (self.step() != 0 && self.live).then(|| self.sum() & 0x7FF);
        self.copy = new.unwrap_or(period);
        self.shifts = self.step();
        self.stalled = false;
        self.from_restart = false;
        self.calc_at = Some(calc);
        new
    }

    /// The calculation instant: the latches take the frequency and the
    /// shifted copy. Returns whether the sum overflows.
    pub(super) fn calculate(&mut self, period: u16) -> bool {
        self.calc_at = None;
        self.a = period;
        self.b = self.shifted();
        self.subtracted |= self.subtracting();
        self.overflow()
    }

    /// An NR10 write at `now`. `next_edge` is the next 2 MHz edge after it.
    /// Returns whether the channel turns off and whether the write is a
    /// sweep tick (a pace written over a timer at its end).
    ///
    /// Step 0 stops a running calculation's shift clock (die: `NO_SWEEP`);
    /// a stalled calculation completes at the next 2 MHz edge when a
    /// non-zero step is written again, with its original shift count
    /// (oracle only; a `channel_1_sweep_restart`-style kernel would settle
    /// it).
    ///
    /// `latch_period` is CPU CGB C's: there a write while a calculation
    /// runs also latches the adder's inputs at once, the frequency and the
    /// shifted copy under the written direction (oracle only: same-suite
    /// `channel_1_sweep_restart.gb` round 3 on CPU CGB C, NR10 = `$00` a
    /// cycle after a sweep tick, turns the channel off at the write, as any
    /// write with the direction bit clear does there; a capture of that ROM
    /// on a CPU CGB C would settle it).
    pub(super) fn write(
        &mut self,
        value: u8,
        now: u32,
        next_edge: u32,
        latch_period: Option<u16>,
    ) -> (bool, bool) {
        let running = self.calc_at.is_some();
        let step = value & 7;
        if running && step == 0 && self.step() != 0 {
            self.stalled = true;
            self.calc_at = None;
        } else if self.stalled && step != 0 {
            self.stalled = false;
            self.calc_at = Some(next_edge);
        }
        let was_paused = self.pace() == 0;
        let left_subtract = self.subtracting() && value & 8 == 0 && self.subtracted;
        self.reg = value;
        if let Some(period) = latch_period
            && running
        {
            self.a = period;
            self.b = self.shifted();
        }
        let off = left_subtract || self.overflow();
        let held = self.hold_until.is_some_and(|h| before(now, h));
        let tick = was_paused && self.pace() != 0 && self.timer == 0 && !held;
        (off, tick)
    }
}
