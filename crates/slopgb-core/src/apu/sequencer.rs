// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Frame sequencer (docs/rederivation/apu.md §Frame sequencer, die sheet 1):
//! a flip-flop samples the divider's sequencer bit (DIV bit 12, bit 13 in
//! double speed; Pan Docs `Audio_details.md` §DIV-APU), and every fall it
//! sees after having seen the bit high is an *event*. Events clock a
//! three-stage ripple counter whose stage falls clock the consumers: length
//! on stage 0, the sweep timer on stage 1, the envelope period counters on
//! stage 2.

/// The sampler and the event counter. The APU reset (power-off) clears the
/// counter and leaves the sampler holding "bit seen high", so powering on
/// with the bit low makes the first sample an event of its own (gambatte
/// `sound/ch2_late_reset_nr52_1{a,b}` against `_2{a,b}`).
#[derive(Clone, Default)]
pub(super) struct Sequencer {
    /// The sampler's last view of the sequencer bit.
    pub(super) seen_high: bool,
    /// The sampler's input, the sequencer bit, as the divider showed it at
    /// the end of the last machine cycle.
    pub(super) input: bool,
    /// The divider as of the last machine cycle.
    pub(super) div: u16,
    /// Events counted since power-on, three bits.
    pub(super) events: u8,
    /// Where the sequencer is in its first two falls after a power-on that
    /// saw the bit high ([`PowerOnPhase`]).
    pub(super) phase: PowerOnPhase,
}

/// A power-on that finds the sequencer bit high: its first fall counts and
/// the second clocks the length counters as usual, but between the two the
/// NRx4 extra length clock reads as if the next event would not clock them
/// (oracle only: gambatte `sound` and same-suite rows have no NRx4 write in
/// that window; a power cycle with the bit set, a fall and an NRx4 length
/// enable would settle it).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum PowerOnPhase {
    /// Past the window, or the power-on found the bit low.
    #[default]
    Settled,
    /// Released from reset, not yet sampled.
    Released,
    /// The first sample saw the bit high; the first fall is next.
    SawHigh,
    /// Between the first and second fall.
    Misread,
}

/// What one sample of the sequencer bit saw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Edge {
    None,
    /// The bit rose: the envelopes' step flip-flops sample their period
    /// counters.
    Rise,
    /// The bit fell: an event.
    Fall(Event),
}

/// Which consumers an event clocks.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Event {
    /// Stage 0 fell: the length counters.
    pub(super) length: bool,
    /// Stage 1 fell: the sweep timer.
    pub(super) sweep: bool,
    /// Stage 2 fell: the envelope period counters.
    pub(super) envelope: bool,
}

impl Sequencer {
    /// The power-on state: no events counted, the sampler holding "high".
    pub(super) fn reset(&mut self) {
        self.seen_high = true;
        self.events = 0;
        self.phase = PowerOnPhase::Released;
    }

    /// Sample the sequencer bit: a high-to-low change is an event, a
    /// low-to-high change a [`Edge::Rise`].
    pub(super) fn sample(&mut self, bit: bool) -> Edge {
        if self.phase == PowerOnPhase::Released {
            self.phase = if bit {
                PowerOnPhase::SawHigh
            } else {
                PowerOnPhase::Settled
            };
        }
        let was = self.seen_high;
        self.seen_high = bit;
        match (was, bit) {
            (true, false) => {
                self.phase = match self.phase {
                    PowerOnPhase::SawHigh => PowerOnPhase::Misread,
                    _ => PowerOnPhase::Settled,
                };
                Edge::Fall(self.count())
            }
            (false, true) => Edge::Rise,
            _ => Edge::None,
        }
    }

    /// Clock the ripple counter once.
    pub(super) fn count(&mut self) -> Event {
        self.events = (self.events + 1) & 7;
        Event {
            length: self.events & 1 == 0,
            sweep: self.events & 3 == 0,
            envelope: self.events == 0,
        }
    }

    /// Whether the next event clocks the length counters (stage 0 is set):
    /// the NRx4 "extra length clock" is taken when it does not (Pan Docs
    /// §Obscure Behavior; blargg `dmg_sound` 03).
    pub(super) fn next_clocks_length(&self) -> bool {
        self.events & 1 == 1 && self.phase != PowerOnPhase::Misread
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_falls_clock_length_sweep_and_envelope_in_turn() {
        let mut s = Sequencer::default();
        s.reset();
        let got: Vec<Event> = (0..8).map(|_| s.count()).collect();
        let len: Vec<bool> = got.iter().map(|e| e.length).collect();
        let sweep: Vec<bool> = got.iter().map(|e| e.sweep).collect();
        let env: Vec<bool> = got.iter().map(|e| e.envelope).collect();
        assert_eq!(len, [false, true, false, true, false, true, false, true]);
        assert_eq!(
            sweep,
            [false, false, false, true, false, false, false, true]
        );
        assert_eq!(env, [false, false, false, false, false, false, false, true]);
    }

    #[test]
    fn power_on_with_the_bit_low_is_an_event() {
        let mut s = Sequencer::default();
        s.reset();
        assert!(
            matches!(s.sample(false), Edge::Fall(_)),
            "the release sees low after high"
        );
        assert_eq!(s.sample(false), Edge::None);
        let mut s = Sequencer::default();
        s.reset();
        assert_eq!(
            s.sample(true),
            Edge::None,
            "high at power-on: the fall is next"
        );
        assert!(matches!(s.sample(false), Edge::Fall(_)));
        assert_eq!(s.sample(true), Edge::Rise);
    }
}
