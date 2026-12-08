// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Pulse channels 1 and 2 (docs/rederivation/apu.md §Pulse channels; die
//! sheets 13, 14, 15). An 11-bit period counter counts the channel's 1 MHz
//! clock up from NRx3/NRx4 and *ticks* on overflow; each tick reloads it,
//! steps the 3-bit duty position and latches the duty table's bit at the new
//! position. The counter is kept here as the 2 MHz cycles left to the next
//! tick.

use super::Revision;
use super::envelope::Envelope;
use super::length::LengthCounter;

/// The duty table as a bit per position (bit k = position k), from the
/// gambatte `ch1_duty{0..3}_pattern_pos{0..8}` rows and same-suite
/// `channel_1_duty`: high at 7 (12.5 %); 0 and 7 (25 %); 0, 5, 6, 7 (50 %);
/// 1 to 6 (75 %).
const DUTY: [u8; 4] = [0b1000_0000, 0b1000_0001, 0b1110_0001, 0b0111_1110];

#[derive(Clone)]
pub(super) struct Pulse {
    /// NRx1 bits 6-7.
    pub(super) duty: u8,
    pub(super) length: LengthCounter,
    pub(super) env: Envelope,
    /// NRx3 / NRx4 bits 0-2.
    pub(super) period: u16,
    /// The channel's NR52 status bit.
    pub(super) on: bool,
    /// 2 MHz cycles of a trigger's start delay left before the counter
    /// counts.
    pub(super) wait: u8,
    /// 2 MHz cycles to the next tick; 0 while the counter is stopped.
    pub(super) countdown: u16,
    /// The counter holds a count: cleared by the APU reset until a trigger
    /// loads it, set from power-up (the oracle's CPU CGB E shifts a
    /// channel's first trigger after boot as it does a retrigger, gambatte
    /// `sound/ch2_init_pos_*` there; after an NR52 power cycle it does not,
    /// `div_write_trigger*`).
    pub(super) triggered: bool,
    /// The duty position, cleared only by the APU reset.
    pub(super) position: u8,
    /// The output latch, cleared only by the APU reset.
    pub(super) high: bool,
    /// 2 MHz cycles since the last tick, saturating: the tick's reload
    /// stays open to period writes while the tick flip-flop is set.
    pub(super) since_tick: u8,
    /// The last tick raised the output latch.
    pub(super) rose: bool,
    /// The period the counter last loaded at a tick.
    pub(super) loaded: u16,
}

impl Pulse {
    pub(super) fn new() -> Self {
        Self {
            duty: 0,
            length: LengthCounter::new(64),
            env: Envelope::default(),
            period: 0,
            on: false,
            wait: 0,
            countdown: 0,
            triggered: true,
            position: 0,
            high: false,
            since_tick: u8::MAX,
            rose: false,
            loaded: 0,
        }
    }

    /// 2 MHz cycles between ticks: two per 1 MHz count left to overflow.
    pub(super) fn tick_cycles(&self) -> u16 {
        (2048 - self.period) * 2
    }

    /// One 2 MHz cycle of the period counter. Returns whether it ticked.
    pub(super) fn cycle(&mut self) -> bool {
        if self.countdown == 0 || !self.on {
            return false;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        self.since_tick = self.since_tick.saturating_add(1);
        self.countdown -= 1;
        if self.countdown != 0 {
            return false;
        }
        self.since_tick = 0;
        self.countdown = self.tick_cycles();
        self.loaded = self.period;
        self.step_position();
        true
    }

    /// The duty table's bit at `position` for the current duty.
    pub(super) fn duty_bit(&self, position: u8) -> bool {
        DUTY[usize::from(self.duty)] >> (position & 7) & 1 != 0
    }

    /// Step the duty position and latch the table's bit there.
    fn step_position(&mut self) {
        self.position = (self.position + 1) & 7;
        let high = self.duty_bit(self.position);
        self.rose = high && !self.high;
        self.high = high;
    }

    /// The period counter as an up-counter: the 1 MHz counts it has made
    /// toward overflow (2048) since a zero.
    fn counter(&self) -> i32 {
        2048 - (i32::from(self.countdown) + 1) / 2
    }

    /// A write to NRx3 or NRx4's period bits. The counter keeps counting
    /// toward the period it was loaded with, except while the last tick's
    /// reload is still open, `open` 2 MHz cycles past the tick's own: then
    /// the reload takes the new period (same-suite
    /// `channel_1_freq_change_timing-cgbDE` / `-cgb0BC`: open for one cycle
    /// after the tick, `-A`: the tick's cycle only).
    ///
    /// An NRx4 write that does not trigger (`step_back`), within
    /// `step_open` cycles of the tick, that takes the period's high bits off
    /// 7 also steps the duty position back (oracle only; no row isolates it;
    /// the window is CPU CGB C's even where its single-speed reload has
    /// closed). A trigger there keeps the tick's step.
    pub(super) fn write_period(&mut self, period: u16, open: u8, step_open: u8, step_back: bool) {
        self.period = period;
        if !self.on {
            return;
        }
        if step_back && self.since_tick <= step_open && self.loaded >= 0x700 && period < 0x700 {
            self.position = (self.position + 7) & 7;
        }
        if self.since_tick <= open {
            self.countdown = self.tick_cycles() - u16::from(self.since_tick);
            self.loaded = period;
        }
    }

    /// The value CPU CGB C's PCM12 reads: a rising tick reads 0 in its own
    /// 2 MHz cycle and the next (same-suite
    /// `channel_1_freq_change_timing-cgb0BC`, the SameSuite README's PCM
    /// glitch; Derived instants "The frequency-high write race").
    pub(super) fn pcm_hiding_rise(&self) -> u8 {
        if self.rose && self.since_tick <= 1 {
            0
        } else {
            self.digital()
        }
    }

    /// The digital output, 0-15.
    pub(super) fn digital(&self) -> u8 {
        if self.on && self.high {
            self.env.volume
        } else {
            0
        }
    }

    /// The NRx4 trigger. The next tick lands on the 1 MHz grid: the first
    /// grid point at least `delay` 2 MHz cycles past the period from the
    /// write, `odd` being the grid's phase at the write.
    ///
    /// A trigger of a counter that an earlier trigger loaded also moves the
    /// duty position, whether or not the channel is on (oracle only, see
    /// [`Self::retrigger_shift`]).
    pub(super) fn trigger(&mut self, delay: u16, odd: bool, revision: Revision) {
        if self.triggered && self.retrigger_shift(revision) == 1 {
            self.step_position();
        }
        if !self.on {
            // A stopped channel restarts silent: its output stays 0 until
            // the first tick latches the table again.
            self.high = false;
        }
        self.on = self.env.dac_on();
        self.env.restart();
        self.wait = (delay + u16::from(odd)) as u8;
        self.countdown = self.tick_cycles();
        self.triggered = true;
        self.since_tick = u8::MAX;
    }

    /// The duty-position step a trigger of a counter already loaded takes,
    /// as the oracle shows it on CPU CGB E (no hardware row isolates it; the
    /// same-suite `channel_{1,2}_restart` rows fit it): one step forward when
    /// the period counter has reached `$400` and the new period has not, its
    /// bit 10 cleared under the counter's. The other revisions take none.
    fn retrigger_shift(&self, revision: Revision) -> i8 {
        let cleared = self.counter() >= 0x400 && self.period < 0x400;
        i8::from(revision == Revision::CgbE && cleared)
    }

    /// The APU reset.
    pub(super) fn power_off(&mut self, clear_length: bool) {
        self.duty = 0;
        self.length.power_off(clear_length);
        self.env = Envelope::default();
        self.period = 0;
        self.on = false;
        self.wait = 0;
        self.countdown = 0;
        self.triggered = false;
        self.position = 0;
        self.high = false;
        self.since_tick = u8::MAX;
        self.loaded = 0;
    }
}

/// Channel 1's frequency sweep (Pan Docs NR10).
#[derive(Clone, Default)]
pub(super) struct Sweep {
    /// NR10 as written.
    pub(super) reg: u8,
    /// The shadow period the calculations work on.
    pub(super) shadow: u16,
    /// The sweep timer: stage-1 falls left to the next sweep step.
    pub(super) timer: u8,
    /// Set by the trigger when the pace or the step is not 0.
    pub(super) enabled: bool,
    /// A subtraction has been calculated since the trigger.
    pub(super) negated: bool,
}

impl Sweep {
    pub(super) fn pace(&self) -> u8 {
        (self.reg >> 4) & 7
    }

    pub(super) fn step(&self) -> u8 {
        self.reg & 7
    }

    /// The adder's result for the shadow period.
    pub(super) fn calculate(&mut self) -> u16 {
        let delta = self.shadow >> self.step();
        if self.reg & 8 != 0 {
            self.negated = true;
            self.shadow.wrapping_sub(delta)
        } else {
            self.shadow + delta
        }
    }

    fn reload_timer(&mut self) {
        self.timer = match self.pace() {
            0 => 8,
            p => p,
        };
    }

    /// The trigger. Returns whether the channel survives the overflow
    /// check made when the step is not 0.
    pub(super) fn trigger(&mut self, period: u16) -> bool {
        self.shadow = period;
        self.reload_timer();
        self.negated = false;
        self.enabled = self.pace() != 0 || self.step() != 0;
        if self.step() != 0 {
            return self.calculate() <= 2047;
        }
        true
    }

    /// A stage-1 fall. Returns the new period to install, or `Err` when the
    /// calculation overflows and disables the channel.
    pub(super) fn clock(&mut self) -> Result<Option<u16>, ()> {
        self.timer = self.timer.saturating_sub(1);
        if self.timer != 0 {
            return Ok(None);
        }
        self.reload_timer();
        if !self.enabled || self.pace() == 0 {
            return Ok(None);
        }
        let new = self.calculate();
        if new > 2047 {
            return Err(());
        }
        if self.step() == 0 {
            return Ok(None);
        }
        self.shadow = new;
        if self.calculate() > 2047 {
            return Err(());
        }
        Ok(Some(new))
    }
}
