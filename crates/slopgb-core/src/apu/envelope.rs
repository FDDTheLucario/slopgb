// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Volume envelope of channels 1, 2 and 4 (docs/rederivation/apu.md
//! §Envelope; die sheets 13, 15, 20). A 3-bit period counter, loaded with
//! NRx2's period by the restart, counts down on the sequencer's stage-2
//! falls. A step flip-flop samples it on the sequencer bit's rise (oracle
//! only: the specification's die reading, Q4, has the count and the step on
//! two falls of the synchronised bit; the gambatte
//! `ch2_init_reset_env_counter_timing_*` rows fit either): run out
//! under a non-zero period, the flip-flop sets and the counter reloads, and
//! the next event steps the 4-bit volume counter in place of counting. A
//! latch, set by an arming that finds the volume at 15 going up or 0 going
//! down, stops it there.

#[derive(Clone)]
pub(super) struct Envelope {
    /// NRx2 as written.
    pub(super) reg: u8,
    /// The volume counter.
    pub(super) volume: u8,
    /// The period counter: stage-2 falls left to the period's end.
    pub(super) timer: u8,
    /// The rail latch: set by an arming that finds the volume at its
    /// direction's rail (0 or 15); the volume steps no further.
    pub(super) railed: bool,
    /// The step flip-flop: set by the sequencer bit's rise when the period
    /// counter has run out under a non-zero period; the next event steps.
    pub(super) armed: bool,
    /// 2 MHz cycles left of the restart's hold on the period counter.
    pub(super) hold: u8,
    /// 2 MHz cycles since the volume counter last stepped, saturating.
    pub(super) since_step: u8,
    /// The volume before that step.
    pub(super) step_from: u8,
}

/// 2 MHz cycles a trigger's restart holds the period counter at its load:
/// a stage-2 fall 4 dots after the trigger write's machine cycle is lost,
/// one 8 dots after is counted (gambatte
/// `sound/ch2_init_reset_env_counter_timing_{11,12}` against `_{9,10}` on
/// dmg08, `_{15,16}` against `_{13,14}` on cgb04c; docs/rederivation/apu.md
/// V1).
const RESTART_HOLD: u8 = 2;

impl Default for Envelope {
    fn default() -> Self {
        Self {
            reg: 0,
            volume: 0,
            timer: 0,
            railed: false,
            armed: false,
            hold: 0,
            since_step: u8::MAX,
            step_from: 0,
        }
    }
}

impl Envelope {
    /// The channel's DAC is on while NRx2's top five bits are not all 0
    /// (Pan Docs NR12).
    pub(super) fn dac_on(&self) -> bool {
        self.reg & 0xF8 != 0
    }

    fn period(&self) -> u8 {
        self.reg & 7
    }

    fn increasing(&self) -> bool {
        self.reg & 8 != 0
    }

    /// The restart a trigger raises: the volume and the period counter
    /// load, the step flip-flop and the rail latch clear.
    pub(super) fn restart(&mut self) {
        self.volume = self.reg >> 4;
        self.timer = self.period();
        self.railed = false;
        self.armed = false;
        self.hold = RESTART_HOLD;
    }

    /// One 2 MHz cycle: the restart's hold runs out.
    pub(super) fn cycle(&mut self) {
        self.hold = self.hold.saturating_sub(1);
        self.since_step = self.since_step.saturating_add(1);
    }

    /// The volume step a double-speed read on CPU CGB C sees in the machine
    /// cycle of the step: the bits of `out` (the channel's output after the
    /// step) that `mask` keeps, `mask` being made from the volume before the
    /// step; `out` otherwise.
    pub(super) fn pcm_step_mask(&self, out: u8, mask: impl Fn(u8) -> u8) -> u8 {
        if self.stepped() {
            out & mask(self.step_from)
        } else {
            out
        }
    }

    /// The volume counter stepped in the read's machine cycle (double
    /// speed: this 2 MHz cycle or the last).
    pub(super) fn stepped(&self) -> bool {
        self.since_step <= 1
    }

    /// Close the step's PCM12 window: a step made after the machine cycle's
    /// own clocks (a DIV write's event) is past by the next cycle's read.
    pub(super) fn close_step_window(&mut self) {
        if self.since_step == 0 {
            self.since_step = u8::MAX;
        }
    }

    /// The sequencer bit's rise: a period counter run out under a
    /// non-zero period reloads and sets the step flip-flop, and a volume
    /// that has already reached its direction's rail sets the rail latch
    /// (oracle only: a volume stepped to 15 takes two NRx2 = `$08` writes
    /// as an unlatched period 0 until this arming, and as a latched one
    /// after it; a `channel_1_volume`-style table started from a volume
    /// stopped at 0 or 15 would settle it).
    pub(super) fn arm(&mut self) {
        if self.timer == 0 && self.period() != 0 {
            self.timer = self.period();
            self.armed = true;
            let rail = if self.increasing() { 15 } else { 0 };
            if self.volume == rail {
                self.railed = true;
            }
        }
    }

    /// One sequencer event. `count` is set when the event is a stage-2 fall
    /// and the period counter is not held by a restart. A set step
    /// flip-flop steps the volume instead of the count (Q4: the count on
    /// stage 2's fall, the step on the next event).
    pub(super) fn event(&mut self, count: bool) {
        if self.armed {
            self.armed = false;
            self.step();
        } else if count && self.hold == 0 {
            self.timer = self.timer.wrapping_sub(1) & 7;
        }
    }

    fn step(&mut self) {
        if self.railed {
            return;
        }
        self.since_step = 0;
        self.step_from = self.volume;
        // A 4-bit up/down counter: only the rail latch holds it at a rail
        // (die sheet 20, the stop latch FYNO beside the volume counters), so
        // one that reached a rail through an NRx2 write after its last
        // arming steps across it (oracle only: register fuzz seed 233 on
        // `dmg`, NR42 = `$4D` then `$12` on a running channel with the step
        // pending, steps 0 down to 15; a `channel_1_volume`-style kernel with
        // the write between the arming and the step would settle it).
        self.volume = if self.increasing() {
            self.volume + 1
        } else {
            self.volume.wrapping_sub(1)
        } & 0xF;
    }

    /// An NRx2 write. CPU CGB C follows Pan Docs §Obscure Behavior's rules
    /// for CGB-02 / CGB-04: +1 when the old period was 0 and the volume is
    /// not stopped at a rail, else +2 when the old mode was decrease, then
    /// 16 − volume on a mode change; the rail latch stays set. The other
    /// revisions follow [`Self::write_later`].
    pub(super) fn write(&mut self, new: u8, cgb_c: bool) {
        if !cgb_c {
            self.write_later(new);
            return;
        }
        let old = self.reg;
        self.reg = new;
        let mut v = self.volume;
        if old & 7 == 0 && !self.railed {
            v += 1;
        } else if old & 8 == 0 {
            v += 2;
        }
        if (old ^ new) & 8 != 0 {
            v = 16u8.wrapping_sub(v);
        }
        self.volume = v & 0xF;
        self.reload_if_armed();
    }

    /// An NRx2 write on CPU CGB E (same-suite `channel_1_volume`,
    /// `channel_{1,2}_nrx2_glitch`): a direction change inverts the volume
    /// counter, and some period changes clock it once in the old direction.
    /// The rail latch stays set, and a volume stopped at a rail under an old
    /// period of 0 clocks as a non-zero period would (oracle only, the DMG
    /// and AGB too: no row writes NRx2 over a stopped volume; a
    /// `channel_1_volume`-style table from a railed start would settle it).
    fn write_later(&mut self, new: u8) {
        let old = self.reg;
        self.reg = new;
        let (a_inc, za) = (old & 8 != 0, old & 7 == 0 && !self.railed);
        let (b_inc, zb) = (new & 8 != 0, new & 7 == 0);
        let mut v = self.volume;
        if a_inc != b_inc {
            v = !v & 0xF;
        }
        let tick = match (a_inc, b_inc) {
            (true, false) => !za || zb,
            (false, true) => !za,
            (true, true) => za,
            (false, false) => za && !zb,
        };
        if tick {
            v = if a_inc { v + 1 } else { v.wrapping_sub(1) } & 0xF;
        }
        self.volume = v;
        self.reload_if_armed();
    }

    /// An NRx2 write while the step flip-flop is set reloads the period
    /// counter from the new period, and a period of 0 clears the flip-flop
    /// (gambatte `sound/ch2_init_env_counter_timing_1`: the locking write
    /// between the rise and the step cancels it).
    fn reload_if_armed(&mut self) {
        if self.armed {
            self.timer = self.period();
            self.armed = self.timer != 0;
        }
    }
}
