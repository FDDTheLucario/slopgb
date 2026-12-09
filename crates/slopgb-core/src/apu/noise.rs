// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Noise channel 4 (docs/rederivation/apu.md §Noise channel; die sheet 20;
//! Pan Docs NR43). A divider of the 2 MHz clock counts down the period NR43's
//! r selects (2 MHz cycles: 2 for r = 0, else 4r) and each time it runs out
//! clocks a 14-stage ripple counter. The LFSR shifts when counter bit s (NR43
//! bits 4-7) rises; s = 14 or 15 selects nothing. Each shift writes
//! XNOR(bit 0, bit 1) into bit 14, and into bit 6 too in 7-bit mode; the
//! output is the volume while bit 0 is 1.
//!
//! The divider's representation (a countdown of 2 MHz cycles with a one-shot
//! realignment, the counted flag, the DMG's start wait and free-running
//! divider) and its per-revision first-count tables are oracle only: the
//! die (sheet 20) has a 3-bit divider on a 512 kHz stage, and only CPU CGB
//! E's same-suite `channel_4_*` tables pin instants (docs/rederivation/apu.md
//! §Noise channel, N1-N7).

use super::Revision;
use super::envelope::Envelope;
use super::length::LengthCounter;

#[derive(Clone)]
pub(super) struct Noise {
    pub(super) length: LengthCounter,
    pub(super) env: Envelope,
    /// NR43 as written.
    pub(super) reg: u8,
    /// The channel's NR52 status bit.
    pub(super) on: bool,
    pub(super) lfsr: u16,
    /// The ripple counter the shift select taps.
    pub(super) counter: u16,
    /// 2 MHz cycles left before the counter's next count.
    pub(super) divider: u16,
    /// Cycles a trigger adds once to the next reload, to bring r = 1's
    /// counts back onto the 512 kHz grid.
    pub(super) realign: u8,
    /// The counter counted in the last 2 MHz cycle.
    pub(super) counted: bool,
    /// DMG: 2 MHz cycles until a trigger written off the 512 kHz grid
    /// restarts the channel; 0 when none is pending.
    pub(super) start_wait: u8,
    /// 2 MHz cycles since the LFSR's output bit last rose, saturating.
    pub(super) since_rise: u8,
}

/// 2 MHz cycles a DMG trigger written half a 512 kHz cycle off the grid
/// waits before its restart (oracle only: no row times the DMG's noise
/// start; an NR52 read after a trigger at each 512 kHz phase would settle
/// it).
const DMG_START_WAIT: u8 = 6;

impl Noise {
    pub(super) fn new() -> Self {
        Self {
            length: LengthCounter::new(64),
            env: Envelope::default(),
            reg: 0,
            on: false,
            lfsr: 0,
            counter: 0,
            divider: 0,
            realign: 0,
            counted: false,
            start_wait: 0,
            since_rise: u8::MAX,
        }
    }

    fn r(&self) -> u16 {
        u16::from(self.reg & 7)
    }

    /// 2 MHz cycles between counts: r = 0 counts as ½ (Pan Docs NR43).
    fn period(&self) -> u16 {
        match self.r() {
            0 => 2,
            r => 4 * r,
        }
    }

    /// One 2 MHz cycle. The counter runs while the channel is on, and on
    /// the DMG from power-on whether or not it is (die sheet 20: only the
    /// APU reset clears it).
    pub(super) fn cycle(&mut self, free_running: bool) {
        self.counted = false;
        self.since_rise = self.since_rise.saturating_add(1);
        if (self.on || free_running) && self.divider != 0 {
            self.divider -= 1;
            if self.divider == 0 {
                self.divider = self.period() + u16::from(self.realign);
                self.realign = 0;
                self.count();
            }
        }
        if self.start_wait != 0 {
            self.start_wait -= 1;
            if self.start_wait == 0 {
                self.restart_dmg();
            }
        }
    }

    /// The multiplexer output an NR43 write on CPU CGB E or the AGB compares
    /// across itself, for select `shift`: the selected counter bit, or, for a
    /// select below 8, counter bit 6 too while the register being replaced
    /// held 7-bit mode, bit 7 while it held 15-bit mode, and for select 4
    /// bit 12 too; the AGB's is the selected bit alone (oracle only: on CPU
    /// CGB E a write moving the select between two stages below 8 clocks the
    /// LFSR only while that bit is clear, and one from a stage of 8 or more
    /// down to a low one clocks it whenever that bit is set and the old
    /// stage's bit is clear; each select 0-13 written over select 13 at each
    /// single-bit counter value reads its own stage and, for select 4 alone,
    /// stage 12, docs/rederivation/apu.md §Implementation round 4; a
    /// `channel_4_freq_change`-style kernel with the write at counter values
    /// 64 apart, in both widths, would settle it).
    fn write_select(&self, shift: u8, old: u8, revision: Revision) -> bool {
        let extra = if old & 8 != 0 { 6 } else { 7 };
        let bit = |b: u8| self.counter >> b & 1 != 0;
        let later = revision != Revision::Agb;
        shift < 14 && bit(shift) || later && (shift < 8 && bit(extra) || shift == 4 && bit(12))
    }

    /// One count of the ripple counter: the LFSR shifts when the selected
    /// bit rises.
    fn count(&mut self) {
        let old = self.counter;
        self.counter = (self.counter + 1) & 0x3FFF;
        self.counted = true;
        let shift = self.reg >> 4;
        if shift < 14 && (self.counter & !old) >> shift & 1 != 0 {
            self.shift();
        }
    }

    pub(super) fn shift(&mut self) {
        let was = self.lfsr & 1;
        let bit = !(self.lfsr ^ (self.lfsr >> 1)) & 1;
        self.lfsr = (self.lfsr >> 1) | (bit << 14);
        if self.reg & 8 != 0 {
            self.lfsr = (self.lfsr & !0x40) | (bit << 6);
        }
        if was == 0 && self.lfsr & 1 != 0 {
            self.since_rise = 0;
        }
    }

    /// The value CPU CGB C's PCM34 reads: an output that rose reads 0 for
    /// two 2 MHz cycles in single speed, one in double speed: the read's
    /// machine cycle (oracle only: same-suite `channel_4_delay`, `_lfsr`,
    /// `_lfsr15` and the other channel 4 tables read on a CPU CGB C; those
    /// ROMs run on one would settle it).
    pub(super) fn pcm_hiding_rise(&self, double_speed: bool) -> u8 {
        if self.since_rise < 2 - u8::from(double_speed) {
            0
        } else {
            self.digital()
        }
    }

    pub(super) fn digital(&self) -> u8 {
        if self.on && self.lfsr & 1 != 0 {
            self.env.volume
        } else {
            0
        }
    }

    /// The NR44 trigger. `phase` is the 2 MHz cycles since power-on (mod
    /// 4), `odd` the 1 MHz phase the pulse channels use, `double_speed`
    /// the CPU's speed: they place the counter's first count (oracle only,
    /// see [`first_count`]).
    pub(super) fn trigger(&mut self, revision: Revision, phase: u8, odd: bool, double_speed: bool) {
        if revision == Revision::Dmg {
            // The DMG restarts the channel and reloads its free-running
            // divider on the 512 kHz grid only; a trigger off it waits.
            if phase & 3 == 0 {
                self.restart_dmg();
            } else {
                self.start_wait = DMG_START_WAIT;
            }
            return;
        }
        self.restart();
        let (wait, realign) = first_count(revision, self.r(), phase, odd, double_speed);
        // CPU CGB C in double speed: a trigger with a select above 0 counts
        // one 2 MHz cycle later, and the counts keep that phase whatever
        // NR43 selects later (oracle only: the first-count tables of `$18`,
        // `$28`, `$38`, `$19`, `$29`, `$1A` sit one double-speed cycle behind
        // `$08`'s, `$09`'s and `$0A`'s on `cgb`, CPU CGB E's do not; NR43
        // written `$10` → `$00` keeps the lag, `$00` → `$10` does not take
        // it, docs/rederivation/apu.md §Implementation round 4; a
        // `channel_4_align`-style kernel for selects 1 to 3 on a CPU CGB C
        // would settle it).
        let lag = revision == Revision::CgbC && double_speed && self.reg >> 4 != 0;
        self.divider = wait + u16::from(lag);
        self.realign = realign;
    }

    /// An NR43 write. It clocks the LFSR once when the multiplexer's output
    /// crosses it (CPU CGB E, AGB: [`Self::write_select`] rises) or holds a
    /// level (DMG, CPU CGB C: [`level_mask`]); on the DMG and CPU CGB C that
    /// clock writes bit 6 too, as 7-bit mode does, whatever either value's
    /// width (oracle only, docs/rederivation/apu.md §Implementation rounds 3
    /// and 4: `$00` written over `$00`, `$08` over `$00` and `$00` over `$08`
    /// at 40 counter values each on `cgb`).
    ///
    /// The divider keeps counting toward the reload it took, except when
    /// that reload happened in the write's own cycle: then it reloads again
    /// with the new period, moved onto the 512 kHz grid at least 4r (CPU CGB
    /// E, AGB) or 4r + 1 (DMG, CPU CGB C) cycles on (oracle only: same-suite
    /// `channel_4_freq_change` rows 1, 3-7 are the instants it reaches,
    /// Specification N4; 4r + 1 against 4r + 2 shows only at an odd phase,
    /// in double speed: r = 1-4 written over r = 0 on `cgb`,
    /// docs/rederivation/apu.md §Implementation round 4).
    pub(super) fn write_nr43(&mut self, value: u8, revision: Revision, phase: u8) {
        let old = self.reg;
        let clocks = match revision {
            Revision::Dmg | Revision::CgbC => self.counter & level_mask(value >> 4, old) != 0,
            Revision::CgbE | Revision::Agb => {
                !self.write_select(old >> 4, old, revision)
                    && self.write_select(value >> 4, old, revision)
            }
        };
        let level = matches!(revision, Revision::Dmg | Revision::CgbC);
        self.reg = value | if level { 8 } else { 0 };
        if clocks {
            self.shift();
        }
        self.reg = value;
        if !self.counted {
            return;
        }
        let r = self.r();
        if r == 0 {
            self.divider = 2;
            return;
        }
        let lead = u16::from(level);
        let earliest = u16::from(phase & 3) + 4 * r + lead;
        self.divider = 4 * r + lead + (2 + 4 - earliest % 4) % 4;
    }

    /// The channel restart: on with its DAC, envelope reloaded, LFSR
    /// cleared. The envelope's period counter takes the stage-2 fall that
    /// follows at once: the pulse channels' restart hold is not the noise
    /// channel's (oracle only: gambatte `sound/ch2_init_reset_env_counter_timing`
    /// rewritten to channel 4 matches the oracle on DMG, CPU CGB E and AGB
    /// only without it; a channel 4 version of those rows would settle it).
    fn restart(&mut self) {
        self.on = self.env.dac_on();
        self.env.restart();
        self.env.hold = 0;
        self.lfsr = 0;
    }

    /// The DMG's restart, on the 512 kHz grid.
    fn restart_dmg(&mut self) {
        self.restart();
        let (wait, realign) = first_count_dmg(self.r());
        self.divider = wait;
        self.realign = realign;
    }

    /// Power-on: the DMG's divider starts counting at once, its first
    /// count two cycles in.
    pub(super) fn power_on(&mut self, free_running: bool) {
        if free_running {
            self.divider = 2;
        }
    }

    pub(super) fn power_off(&mut self, clear_length: bool) {
        self.length.power_off(clear_length);
        self.env = Envelope::default();
        self.reg = 0;
        self.on = false;
        self.lfsr = 0;
        self.counter = 0;
        self.divider = 0;
        self.realign = 0;
        self.counted = false;
        self.start_wait = 0;
        self.since_rise = u8::MAX;
    }
}

/// The counter bits whose OR an NR43 write on the DMG or CPU CGB C reads as
/// the multiplexer's level for select `shift`: the selected stage, the stage
/// 8 above it, and below select 8 stage 7, and stage 3 for selects 1 and 2;
/// select 10 reads stage 11 too when the value replaced, `old`, held 7-bit
/// mode (oracle only: a write clocks the LFSR once exactly when one of these
/// counter bits is set, probed with each single-bit counter value for every
/// select 0-13 in both widths, over old values `$00`, `$08`, `$38`, `$78`,
/// `$80`, `$C8`, `$F0`, `$F8` on `cgb`, docs/rederivation/apu.md
/// §Implementation round 4; a `channel_4_lfsr_15_7`-style kernel with the
/// write at those counter values would settle it).
fn level_mask(shift: u8, old: u8) -> u16 {
    if shift >= 14 {
        return 0;
    }
    let low = match shift {
        0 | 3..=7 => 0x80,
        1 | 2 => 0x88,
        10 if old & 8 != 0 => 0x800,
        _ => 0,
    };
    (1 << shift | 1u16.checked_shl(u32::from(shift) + 8).unwrap_or(0) | low) & 0x3FFF
}

/// The DMG trigger on the 512 kHz grid: (cycles to the first count, the
/// realignment the reload after it adds).
fn first_count_dmg(r: u16) -> (u16, u8) {
    match r {
        0 => (4, 0),
        1 => (6, 2),
        r => (4 * r, 0),
    }
}

/// 2 MHz cycles from an NR44 trigger to the counter's first count, and the
/// realignment the reload after it adds, as the oracle shows them (no row
/// separates them all: same-suite `channel_4_delay`, `_frequency_alignment`
/// and `_equivalent_frequencies` fix the CPU CGB E cases they reach). CPU
/// CGB E and the AGB count first on the 1 MHz grid at least 6 (r = 0) or 8
/// (r = 1) cycles on, else on the first cycle ≡ 2 (mod 4) at least 4r + 2
/// on; CPU CGB C's counts follow a phase table of their own.
pub(super) fn first_count(
    revision: Revision,
    r: u16,
    phase: u8,
    odd: bool,
    double_speed: bool,
) -> (u16, u8) {
    let p = u16::from(phase & 3);
    if revision == Revision::CgbC {
        return first_count_cgb_c(r, p, odd, double_speed);
    }
    match r {
        0 => (6 + (p & 1), 0),
        1 => {
            let wait = 8 + (p & 1);
            (wait, if (p + wait) % 4 == 0 { 2 } else { 0 })
        }
        r => (4 * r + 2 + (4 - p) % 4, 0),
    }
}

/// CPU CGB C's first count (oracle only): single speed sees only even
/// phases, one cycle sooner than double speed's.
fn first_count_cgb_c(r: u16, p: u16, odd: bool, double_speed: bool) -> (u16, u8) {
    if r == 0 {
        return if double_speed {
            (6 + u16::from(!odd), 0)
        } else {
            (4, 0)
        };
    }
    let early = u16::from(!double_speed);
    match (r, p) {
        (1, 0) => (7 - early, 2),
        (1, 1) => (8, 0),
        (1, 2) => (11 - early, 0),
        (1, _) => (8, 2),
        (r, 0) => (4 * r + 1 - early, 0),
        (r, 1) => (4 * r + 4, 0),
        (r, 2) => (4 * r + 7 - early, 0),
        (r, _) => (4 * r + 2, 0),
    }
}
