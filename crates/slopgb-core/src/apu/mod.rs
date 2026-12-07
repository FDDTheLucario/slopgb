// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU: 2 pulse channels, wave, noise (FF10-FF3F). APU work package.
//!
//! The frame sequencer (length/envelope/sweep) is clocked by falling edges
//! of DIV bit 4 (bit 5 in CGB double speed) — "DIV-APU". Power-off (NR52)
//! clears registers; length counters are writable while off on DMG only.
//! Emulates obscure behaviors: trigger while sweep negate, wave RAM access
//! during playback, length clocking on enable edge, etc.
//!
//! References: Pan Docs ("Audio Registers", "Audio Details") and the gbdev
//! wiki "Game Boy Sound Operation" page (Blargg's dmg_sound research).

mod envelope;
mod length;
mod noise;
mod output;
mod pulse;
mod wave;

use envelope::Envelope;
use length::LengthCounter;
use noise::Noise;
use pulse::Pulse;
use wave::Wave;

use crate::Model;

/// SameBoy's `model <= GB_MODEL_CGB_C`: the DMG family and CPU CGB C, not
/// CPU CGB E or the AGB — the side most revision splits in apu.c key on.
fn le_cgb_c(model: Model) -> bool {
    !matches!(model, Model::CgbE | Model::Agb)
}

/// Default output sample rate in Hz for [`GameBoy::drain_audio`], in effect
/// until a frontend overrides it via [`GameBoy::set_sample_rate`]. Exported
/// so frontends can size resamplers against it instead of copying the
/// literal.
///
/// [`GameBoy::drain_audio`]: crate::GameBoy::drain_audio
/// [`GameBoy::set_sample_rate`]: crate::GameBoy::set_sample_rate
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

/// Power-on DIV-event skip state (SameBoy apu.c, `GB_apu_init` /
/// `GB_apu_div_event`): "APU glitch: When turning the APU on while DIV's
/// bit 4 (or 5 in double speed mode) is on, the first DIV/APU event is
/// skipped." The first event after such a power-on is consumed entirely
/// (`Skip` -> `Skipped`), the second runs its clocks without incrementing
/// the divider (`Skipped` -> `Inactive`), and the divider parity starts
/// shifted (div_divider = 1, like SameBoy's `GB_apu_init`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SkipDivEvent {
    Inactive,
    Skip,
    Skipped,
}

/// A DIV-APU edge the APU's own clock has not reached yet. The frame
/// sequencer is observable only at the 2 MHz granule boundaries the APU
/// advances on (see [`Apu::lag`]), so an edge raised inside a granule takes
/// effect at the next boundary, not at the machine cycle that raised it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DivEdge {
    /// Falling edge of the DIV-APU bit: a frame-sequencer step.
    Falling,
    /// Rising edge: the "secondary event" that arms envelope ticks.
    Rising,
}

#[derive(Clone)]
pub struct Apu {
    cgb: bool,
    /// The machine, for the CGB-revision splits (CPU CGB C vs E — SameBoy
    /// apu.c `model <= GB_MODEL_CGB_C` / `== GB_MODEL_CGB_E`; see the table in
    /// docs/hardware-state/apu.md). Not serialized: a state loads into a
    /// same-model machine, like `Interconnect::model`.
    model: Model,
    /// The machine runs the hardware-derived rules (the default line clock,
    /// [`crate::debug::LineClock::Derived`]); the legacy clock keeps the ones
    /// it was measured with. Not serialized, like `model`.
    derived: bool,
    /// Bits a PCM12/PCM34 read drops this machine cycle (CGB 0-C, SameBoy
    /// `apu.pcm_mask`): reset every [`Self::tick`]; the noise channel stepping
    /// on the cycle's last 2 MHz edge from a 0 sample hides its new sample
    /// from a read in that cycle, and a double-speed envelope step masks the
    /// volume bits. The pulse channels' part is [`Self::pulse_rise`].
    pcm_mask: [u8; 2],
    /// Pulse channels that stepped from a 0 sample in the latest 2 MHz cycle
    /// (bits 0-1: channels 1 and 2) and in the one before (bits 2-3): what
    /// CPU CGB C's PCM12 hides ([`Self::read_mask`]).
    pulse_rise: u8,
    /// NR52 bit 7.
    power: bool,
    ch1: Pulse,
    ch2: Pulse,
    ch3: Wave,
    ch4: Noise,
    nr50: u8,
    nr51: u8,
    /// Per-channel mute mask: bit `(channel-1)` set => channel silenced in
    /// [`Self::mix`]. A frontend/debugger control (bgb's "Sound channel"
    /// submenu), NOT hardware — it survives NR52 power cycles and defaults
    /// to 0 (all audible) so it never perturbs golden output.
    mute_mask: u8,
    /// DIV-APU event divider (3 bits), incremented at the start of each
    /// event like SameBoy's `div_divider`: lengths clock on odd values,
    /// sweep at `divider&3 == 3`, envelope countdowns at `divider&7 == 7`.
    div_divider: u8,
    skip_div_event: SkipDivEvent,
    /// Machine-global dot phase within the 1 MHz cycle, low 2 bits only.
    /// Bit 1 is SameBoy's `lf_div` — the 2 MHz phase bit the pulse trigger
    /// delays are anchored to ("To align the square signal to 1MHz",
    /// SameBoy apu.c). The pulse frequency units step once per 2 dots, when
    /// this wraps to even. Restarts at 2, so `lf_div` reads 1, on an NR52
    /// power cycle ([`Self::phase_runs_while_off`]).
    phase: u8,
    prev_div: u16,
    /// `double_speed` of the latest [`Self::tick`]: an NR52 power-on (which
    /// lands between ticks) must test the DIV-APU bit the machine is
    /// currently running on.
    last_double_speed: bool,
    /// One-shot: the next [`Self::tick`] is two dots longer for the APU
    /// ([`Self::set_double_speed_lag`]). Raised and dropped inside one
    /// switching STOP, so no save state can observe it set.
    speed_lag: bool,
    /// How far the APU's own clock trails the CPU's machine-cycle grid, in
    /// dots. The APU advances in whole 2 MHz granules of two dots, and
    /// whatever is left over stays behind, so the machine observes the APU
    /// as of the last granule boundary rather than as of its own cycle
    /// (gambatte sound.cpp `PSG::generateSamples` truncates the same way).
    /// 0 — the two grids in step — or 1 at a machine-cycle boundary: an NR52
    /// power-on sets it ([`Self::power_on`]) and a STOP that leaves double
    /// speed moves it ([`Self::leave_double_speed`]), the next tick settling
    /// a negative one.
    /// A trailing grid is what lets two reads a machine cycle apart straddle
    /// a length clock: the earlier one lands inside the granule that carries
    /// the clock and reads the channel still on (gambatte speedchange
    /// ch2_nr52 `1a`/`1b`).
    lag: i8,
    /// A DIV-APU edge waiting for the APU's clock, with how far ahead of the
    /// APU's position it was raised (counted down a granule at a time, so it
    /// fires at the first boundary at or past it).
    pending_edge: Option<(i8, DivEdge)>,
    // Output stage.
    cycles_per_sample: f64,
    sample_frac: f64,
    sum_l: f32,
    sum_r: f32,
    sum_count: u32,
    hp_charge: f32,
    hp_cap_l: f32,
    hp_cap_r: f32,
    samples: Vec<(f32, f32)>,
    /// Cap on `samples` (one second of audio) so headless runs that never
    /// call [`Self::drain_samples`] stay flat in memory.
    max_samples: usize,
    /// Raw audio tap: one stereo sample per dot, taken straight off
    /// [`Self::mix`] *before* the box-average resampler and the high-pass
    /// stage of [`Self::output_cycle`] (see [`Self::drain_raw_samples`]).
    raw_samples: Vec<(f32, f32)>,
    /// Joypad → "Audio channels" recording tap (a frontend control, NOT
    /// hardware). When set, [`Self::output_cycle`] also emits each channel's
    /// isolated mono analog output into `channel_samples`, box-averaged over
    /// the *same* window as the mixed `samples` (so the four tracks line up
    /// with the mix). Default off — the tap is fully gated, so the golden
    /// path is byte-identical and it never feeds emulated state.
    record_channels: bool,
    channel_samples: [Vec<f32>; 4],
    ch_sum: [f32; 4],
    ch_count: u32,
}

/// Cap on [`Apu::raw_samples`] (two frames of dots): the tap exists for
/// single-frame test assertions — a consumer further behind has lost the
/// window it cares about — and headless runs never drain at all.
const RAW_SAMPLE_CAP: usize = 2 * crate::CYCLES_PER_FRAME as usize;

// Per-channel register-write plumbing, shared by all four channels. These
// take the individual fields (not the channel structs) because pulse, wave
// and noise are distinct types whose step/trigger/digital logic differs
// structurally — only the register bookkeeping is common.

/// 256 Hz length clock: disable the channel when its counter expires.
fn clock_length(length: &mut LengthCounter, enabled: &mut bool) {
    if length.clock() {
        *enabled = false;
    }
}

/// NRx1 for the pulse channels: duty in bits 7-6, length load in bits 5-0.
fn write_pulse_nrx1(ch: &mut Pulse, value: u8) {
    ch.duty = value >> 6;
    ch.length.load(value & 0x3F);
}

/// NRx2: store the envelope parameters and refresh the DAC flag; a channel
/// whose DAC turns off (bits 7-3 all zero) is disabled immediately, and a
/// write to an *active* channel goes through the envelope "zombie mode"
/// glitch ([`Envelope::write_active`], SameBoy `nrx2_glitch`; `through_ff`
/// on CPU CGB C).
fn write_nrx2(
    envelope: &mut Envelope,
    dac: &mut bool,
    enabled: &mut bool,
    value: u8,
    through_ff: bool,
) {
    if value & 0xF8 == 0 {
        envelope.write(value);
        *dac = false;
        *enabled = false;
    } else {
        if *enabled {
            envelope.write_active(value, through_ff);
        } else {
            envelope.write(value);
        }
        *dac = envelope.dac_enabled();
    }
}

/// NRx3: frequency low byte.
fn write_freq_low(freq: &mut u16, value: u8) {
    *freq = (*freq & 0x0700) | u16::from(value);
}

/// NRx4 bits 2-0: frequency high bits (pulse and wave channels only).
fn write_freq_high(freq: &mut u16, value: u8) {
    *freq = (*freq & 0x00FF) | (u16::from(value & 7) << 8);
}

/// NRx4 trigger/length plumbing: apply the length-enable write (with its
/// "extra length clock" edge cases, see [`LengthCounter::write_nrx4`]) and
/// return whether the trigger bit was set so the caller can run the
/// channel's own trigger logic afterwards.
fn write_nrx4(
    length: &mut LengthCounter,
    enabled: &mut bool,
    value: u8,
    next_step_clocks_length: bool,
) -> bool {
    let trigger = value & 0x80 != 0;
    if length.write_nrx4(value & 0x40 != 0, trigger, next_step_clocks_length) {
        *enabled = false;
    }
    trigger
}

impl Apu {
    pub fn new(model: Model) -> Self {
        let cgb = model.is_cgb();
        let mut apu = Self {
            cgb,
            model,
            derived: true,
            pcm_mask: [0xFF; 2],
            pulse_rise: 0,
            // The boot ROM leaves the APU powered on; the interconnect's
            // post-boot writes assume it is already accepting writes.
            power: true,
            ch1: Pulse::new(),
            ch2: Pulse::new(),
            ch3: Wave::new(cgb),
            ch4: Noise::new(),
            nr50: 0,
            nr51: 0,
            mute_mask: 0,
            div_divider: 0,
            skip_div_event: SkipDivEvent::Inactive,
            phase: 2,
            prev_div: 0,
            last_double_speed: false,
            speed_lag: false,
            lag: 0,
            pending_edge: None,
            cycles_per_sample: 0.0,
            sample_frac: 0.0,
            sum_l: 0.0,
            sum_r: 0.0,
            sum_count: 0,
            hp_charge: 0.0,
            hp_cap_l: 0.0,
            hp_cap_r: 0.0,
            samples: Vec::new(),
            max_samples: 0,
            raw_samples: Vec::new(),
            record_channels: false,
            channel_samples: Default::default(),
            ch_sum: [0.0; 4],
            ch_count: 0,
        };
        apu.set_sample_rate(DEFAULT_SAMPLE_RATE);
        apu
    }

    /// A DIV reset reaches the frame sequencer within the write's own
    /// M-cycle: if the DIV-APU bit was high, the reset is its falling edge
    /// and clocks the sequencer now rather than at the next sampled tick
    /// (Pan Docs "DIV-APU": "writing to DIV ... can clock the APU's frame
    /// sequencer"; same shape as [`crate::serial::Serial::div_write`] —
    /// the once-per-M-cycle sampled tick would land the event one cycle
    /// late, which the gambatte speedchange ch2_nr52 a/b phase pairs
    /// resolve). The caller's next [`Self::tick`] passes the restarted
    /// counter.
    /// The DIV reset of a STOP that *leaves* double speed: the counter
    /// restarts like [`Self::div_write`], but no frame-sequencer edge comes out
    /// of it, because the DIV-APU tap is moving from bit 13 back to bit 12 in
    /// the same instant. Neither tap explains the gambatte
    /// `speedchange*_ch2_nr52` `a` rungs on its own — the two adjacent DIV
    /// values they stop on (`1FFC`, one below the bit-13 boundary, and `2000`,
    /// exactly on it) both have to leave the length counter unclocked, and bit
    /// 12 fires on the first while bit 13 fires on the second.
    pub fn div_write_switching(&mut self) {
        self.prev_div = 0;
    }

    pub fn div_write(&mut self, double_speed: bool) {
        let bit = if double_speed { 13 } else { 12 };
        let was_high = (self.prev_div >> bit) & 1 == 1;
        self.prev_div = 0;
        if self.power && was_high {
            self.div_event(true);
        }
    }

    /// Advance one M-cycle (4 CPU cycles at either speed). `div` is the
    /// timer's internal DIV counter after this cycle; `double_speed` selects
    /// the DIV-APU bit and how many 2 MHz granules the cycle holds.
    pub fn tick(&mut self, div: u16, double_speed: bool) {
        self.pcm_mask = [0xFF; 2];
        // DIV-APU: falling edge of DIV register bit 4 (bit 5 in double
        // speed). DIV is the top byte of the internal counter, so that is
        // bit 12 (13) here — a 512 Hz edge in real time either way.
        let bit = if double_speed { 13 } else { 12 };
        let was = (self.prev_div >> bit) & 1;
        let now = (div >> bit) & 1;
        self.prev_div = div;
        self.last_double_speed = double_speed;
        if self.power {
            if was == 1 && now == 0 {
                self.raise_edge(DivEdge::Falling, double_speed);
            } else if was == 0 && now == 1 {
                // Rising edge: the "secondary event" (SameBoy timing.c —
                // falling edge of the DIV-APU bit fires GB_apu_div_event,
                // rising edge GB_apu_div_secondary_event) arms the envelope
                // ticks of active channels whose countdown reached 0.
                self.raise_edge(DivEdge::Rising, double_speed);
            }
        }
        // The APU consumes the machine cycle's dots two at a time — and the
        // first machine cycle after a switching STOP entered double speed is
        // two dots longer for it (see [`Self::set_double_speed_lag`]).
        let entered = std::mem::take(&mut self.speed_lag);
        let dots = if double_speed { 2 } else { 4 } + 2 * i8::from(entered);
        let available = self.lag + dots;
        self.lag = available % 2;
        let n = available / 2;
        for i in 0..n {
            self.run_granule(i + 1 == n);
        }
    }

    /// Raise a DIV-APU edge at the CPU's current cycle, which is [`Self::lag`]
    /// dots ahead of where the APU's own clock stands — so a trailing grid
    /// carries it into the next granule.
    ///
    /// Only in double speed, where a granule spans the whole machine cycle and
    /// the deferral is therefore observable: at single speed both granules sit
    /// inside the raising cycle, and moving the step between them costs
    /// same-suite `channel_1_sweep_restart_2` (a row SameBoy passes, so it
    /// outranks a gambatte-derived intra-cycle order — see
    /// docs/hardware-state/apu.md).
    fn raise_edge(&mut self, edge: DivEdge, double_speed: bool) {
        let offset = if double_speed { self.lag } else { 0 };
        self.pending_edge = Some((offset, edge));
    }

    /// One 2 MHz granule: the DIV-APU edge it has reached, if any, then the
    /// two dots of channel time the granule covers, which is also how far it
    /// carries a pending edge's countdown.
    fn run_granule(&mut self, last: bool) {
        if let Some((offset, edge)) = self.pending_edge
            && offset <= 0
        {
            self.pending_edge = None;
            match edge {
                DivEdge::Falling => self.div_event(false),
                DivEdge::Rising => {
                    self.ch1.envelope.arm(self.ch1.enabled);
                    self.ch2.envelope.arm(self.ch2.enabled);
                    self.ch4.envelope.arm(self.ch4.enabled);
                }
            }
        }
        for _ in 0..2 {
            if self.power || self.phase_runs_while_off() {
                self.phase = (self.phase + 1) & 3;
            }
            if self.power {
                if self.phase & 1 == 0 {
                    // A full 2 MHz cycle elapsed: step the pulse and noise
                    // units (both run on the 2 MHz clock in hardware).
                    // Channel 1's sweep machinery leads, like SameBoy
                    // GB_apu_run (sweep countdowns before the sample
                    // countdowns): the calculation grid is 1 MHz — the
                    // cycle completing as `lf_div` wraps to 0 — and the
                    // restart hold runs on the full 2 MHz clock. Neither
                    // is gated on the channel being enabled (a pending
                    // calculation outlives an overflow kill).
                    if self.phase == 0 {
                        self.ch1.sweep_machine_step();
                    }
                    self.ch1.sweep_hold_step();
                    let silent = [self.ch1.digital(), self.ch2.digital(), self.ch4.digital()];
                    let stepped = [self.ch1.step(), self.ch2.step(), self.ch4.step(self.model)];
                    let rose = |k: usize| u8::from(stepped[k] && silent[k] == 0);
                    self.pulse_rise = (self.pulse_rise << 2 | rose(0) | rose(1) << 1) & 0xF;
                    // The 2 MHz edge ending the granule is the last one before a
                    // read in this machine cycle (the half-granule after it is
                    // the 4 MHz tail of the same edge).
                    if last && rose(2) != 0 {
                        self.pcm_mask[1] &= 0x0F;
                    }
                }
                self.ch3.step();
            }
            self.output_cycle();
        }
        if let Some((offset, _)) = &mut self.pending_edge {
            *offset -= 2;
        }
    }

    /// The APU side of a switching STOP that LEAVES double speed. The APU
    /// keeps real time through a switch, and this one is a dot shorter than
    /// its machine cycles — the dot the PPU is held for
    /// (`Ppu::derived_switch_hd`): the grid moves a dot against the CPU's,
    /// and with the two in step that dot comes out of a whole 2 MHz cycle.
    /// The gambatte `*ch1_duty0_pos6_to_pos7_timing*` pairs bracket the
    /// switch to within a dot of that (docs/hardware-state/apu.md). The
    /// legacy clock moves the grid a dot either way and gives up no cycle.
    pub fn leave_double_speed(&mut self) {
        self.lag = if self.derived {
            self.lag - 1
        } else {
            self.lag ^ 1
        };
    }

    /// The pause of a switching STOP that ENTERS double speed is two dots
    /// longer than its machine cycles, for the APU as for the PPU
    /// (`Ppu::derived_switch_hd`): its first cycle hands the 2 MHz grid one
    /// extra cycle. The gambatte `*ch1_duty0_pos6_to_pos7_timing*` pairs
    /// bracket the pause to within a dot of that.
    ///
    /// The caller raises it for the pause and drops it afterwards: a pause
    /// that exits before ticking (IE & IF raised by the cycles ahead of it)
    /// must leave nothing behind for the next instruction.
    pub fn set_double_speed_lag(&mut self, lag: bool) {
        self.speed_lag = lag;
    }

    /// SameBoy's `lf_div`: the 2 MHz phase bit within the machine's 1 MHz
    /// grid, as seen by a register write landing between ticks. Constant 1
    /// in single speed (writes always land on the same phase); alternates
    /// per M-cycle in double speed.
    fn lf_div(&self) -> u16 {
        u16::from(self.phase >> 1) & 1
    }

    /// 2 MHz cycles by which a pulse trigger starts ahead of CPU CGB E's
    /// ([`Pulse::trigger`]): one on CPU CGB C. An odd and an even number of
    /// double-speed cycles after its 1 MHz phase restarted, CPU CGB C steps
    /// 68 and 67 cycles after a trigger at frequency `$7E0` (gambatte
    /// `sound/ch1_duty0_pos6_to_pos7_timing_ds_{1,2}` and `_ds_{5,6}`,
    /// cgb04c: 35 and 36 after the power-off) and CPU CGB E the equivalent of
    /// 69 and 68 (same-suite `channel_1_align`: 19 and 20 after the
    /// power-on).
    fn trigger_ahead(&self) -> u16 {
        u16::from(self.derived && self.model == Model::Cgb)
    }

    /// Whether the NRx4 frequency-high step-back fires on either countdown
    /// parity ([`Pulse::write_nrx4_freq`]): everywhere but the AGB, whose
    /// same-suite `channel_1_freq_change_timing-A` row has it in the first
    /// cycle after a step only. The legacy clock, whose CPU CGB C steps a
    /// cycle later, keeps both parities to CPU CGB E.
    fn step_back_any_parity(&self) -> bool {
        if self.derived {
            self.model != Model::Agb
        } else {
            self.model == Model::CgbE
        }
    }

    /// One DIV-APU event (falling edge of the DIV-APU bit), structured like
    /// SameBoy's GB_apu_div_event: increment the divider, then gate each
    /// unit on the divider value — envelope countdowns at `divider&7 == 7`,
    /// armed envelope ticks every event, lengths on odd dividers, sweep at
    /// `divider&3 == 3`. `during_div_write` marks the event as raised by a
    /// DIV write (see [`Self::div_write`]): the sweep calculation's lead
    /// time drops to 1 in single speed (SameBoy apu.c
    /// `trigger_sweep_calculation`, the `during_div_write` compensation
    /// for the write landing later in the cycle than a natural edge).
    fn div_event(&mut self, during_div_write: bool) {
        match self.skip_div_event {
            // Power-on glitch (see [`SkipDivEvent`]): the first event is
            // consumed entirely...
            SkipDivEvent::Skip => {
                self.skip_div_event = SkipDivEvent::Skipped;
                return;
            }
            // ...and the second runs its clocks without incrementing the
            // divider.
            SkipDivEvent::Skipped => self.skip_div_event = SkipDivEvent::Inactive,
            SkipDivEvent::Inactive => self.div_divider = (self.div_divider + 1) & 7,
        }
        if self.div_divider & 7 == 7 {
            // A clock inside a trigger's restart is lost
            // ([`Pulse::envelope_hold`]).
            let holds = self.derived;
            for ch in [&mut self.ch1, &mut self.ch2] {
                if !(holds && ch.envelope_hold != 0) {
                    ch.envelope.countdown_event();
                }
            }
            self.ch4.envelope.countdown_event();
        }
        let volumes = [
            self.ch1.envelope.tick_event(),
            self.ch2.envelope.tick_event(),
            self.ch4.envelope.tick_event(),
        ];
        // Double speed: a stepping envelope also masks PCM12 bits by its
        // pre-step volume, with SameBoy's bit placement verbatim — channel 2
        // and channel 4 both mask PCM12 through `(volume << 2) | 0x1F`
        // (`tick_square_envelope`/`tick_noise_envelope`).
        if self.last_double_speed {
            for (k, v) in volumes.into_iter().enumerate() {
                if let Some(v) = v {
                    self.pcm_mask[0] &= if k == 0 { v | 0xF1 } else { (v << 2) | 0x1F };
                }
            }
        }
        if self.div_divider & 1 == 1 {
            self.clock_lengths();
        }
        // The restart also holds the sweep's 128 Hz counter at its load: a
        // trigger 4 cycles ahead of the clock loses it on dmg08 and 8 ahead
        // keeps it, 8 ahead loses it on cgb04c and 12 ahead keeps it
        // (gambatte `sound/ch1_init_reset_sweep_counter_timing_{1..12}`).
        let held = self.derived && self.ch1.sweep_restart_hold != 0;
        if self.div_divider & 3 == 3 && !held {
            let reload = if during_div_write && !self.last_double_speed {
                1
            } else {
                1 + self.lf_div() as u8
            };
            self.ch1.sweep_clock(reload);
        }
    }

    fn clock_lengths(&mut self) {
        clock_length(&mut self.ch1.length, &mut self.ch1.enabled);
        clock_length(&mut self.ch2.length, &mut self.ch2.enabled);
        clock_length(&mut self.ch3.length, &mut self.ch3.enabled);
        clock_length(&mut self.ch4.length, &mut self.ch4.enabled);
    }

    /// True when the next frame-sequencer step is one of 0/2/4/6. NRx4
    /// writes in the other phase produce the "extra length clock".
    fn next_step_clocks_length(&self) -> bool {
        self.div_divider.is_multiple_of(2)
    }

    /// Read FF10-FF3F (unused bits read 1, wave RAM access rules apply).
    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            0xFF10 => self.ch1.read_nr10(),
            0xFF11 => 0x3F | (self.ch1.duty << 6),
            0xFF12 => self.ch1.envelope.read(),
            0xFF13 => 0xFF,
            0xFF14 => 0xBF | (u8::from(self.ch1.length.enabled) << 6),
            0xFF16 => 0x3F | (self.ch2.duty << 6),
            0xFF17 => self.ch2.envelope.read(),
            0xFF18 => 0xFF,
            0xFF19 => 0xBF | (u8::from(self.ch2.length.enabled) << 6),
            0xFF1A => 0x7F | (u8::from(self.ch3.dac) << 7),
            0xFF1B => 0xFF,
            0xFF1C => 0x9F | (self.ch3.volume_code << 5),
            0xFF1D => 0xFF,
            0xFF1E => 0xBF | (u8::from(self.ch3.length.enabled) << 6),
            0xFF20 => 0xFF,
            0xFF21 => self.ch4.envelope.read(),
            0xFF22 => self.ch4.read_nr43(),
            0xFF23 => 0xBF | (u8::from(self.ch4.length.enabled) << 6),
            0xFF24 => self.nr50,
            0xFF25 => self.nr51,
            0xFF26 => {
                0x70 | (u8::from(self.power) << 7)
                    | u8::from(self.ch1.enabled)
                    | (u8::from(self.ch2.enabled) << 1)
                    | (u8::from(self.ch3.enabled) << 2)
                    | (u8::from(self.ch4.enabled) << 3)
            }
            0xFF30..=0xFF3F => self.ch3.read_ram(usize::from(addr - 0xFF30)),
            // FF15, FF1F, FF27-FF2F: unmapped, read 0xFF.
            _ => 0xFF,
        }
    }

    /// Write FF10-FF3F.
    #[expect(
        clippy::too_many_lines,
        reason = "one match over every FF10-FF3F register"
    )]
    pub fn write(&mut self, addr: u16, value: u8) {
        // NR52 and wave RAM work regardless of the power state.
        if addr == 0xFF26 {
            self.write_nr52(value);
            return;
        }
        if let 0xFF30..=0xFF3F = addr {
            self.ch3.write_ram(usize::from(addr - 0xFF30), value);
            return;
        }
        if !self.power {
            // While powered off, registers ignore writes — except that on
            // DMG the length counters remain writable (the duty bits of
            // NRx1 are NOT stored). Blargg dmg_sound 08-len ctr during power.
            if !self.cgb {
                match addr {
                    0xFF11 => self.ch1.length.load(value & 0x3F),
                    0xFF16 => self.ch2.length.load(value & 0x3F),
                    0xFF1B => self.ch3.length.load(value),
                    0xFF20 => self.ch4.length.load(value & 0x3F),
                    _ => {}
                }
            }
            return;
        }
        let next_clocks = self.next_step_clocks_length();
        match addr {
            0xFF10 => {
                let lf_div = self.lf_div();
                let ds = self.last_double_speed;
                let (le_c, cgb_c) = (le_cgb_c(self.model), self.model == Model::Cgb);
                self.ch1.write_nr10(value, lf_div, ds, le_c, cgb_c);
            }
            0xFF11 => write_pulse_nrx1(&mut self.ch1, value),
            0xFF12 => write_nrx2(
                &mut self.ch1.envelope,
                &mut self.ch1.dac,
                &mut self.ch1.enabled,
                value,
                self.model == Model::Cgb,
            ),
            0xFF13 => self.ch1.write_nrx3(value),
            0xFF14 => {
                // `was_active` feeds the sweep trigger tail (SameBoy
                // captures it at the head of the NR14 case; the length
                // extra-clock path cannot kill the channel when the
                // trigger bit is set, so capturing before `write_nrx4`
                // matches).
                let was_active = self.ch1.enabled;
                let old_freq = self.ch1.freq;
                let cgb_e = self.model == Model::CgbE;
                self.ch1.write_nrx4_freq(value, self.step_back_any_parity());
                if write_nrx4(
                    &mut self.ch1.length,
                    &mut self.ch1.enabled,
                    value,
                    next_clocks,
                ) {
                    let lf_div = self.lf_div();
                    let ahead = self.trigger_ahead();
                    self.ch1.trigger(lf_div, ahead, cgb_e, value, old_freq);
                    self.ch1.trigger_sweep(
                        lf_div,
                        was_active,
                        self.cgb,
                        self.last_double_speed,
                        le_cgb_c(self.model),
                    );
                }
            }
            0xFF16 => write_pulse_nrx1(&mut self.ch2, value),
            0xFF17 => write_nrx2(
                &mut self.ch2.envelope,
                &mut self.ch2.dac,
                &mut self.ch2.enabled,
                value,
                self.model == Model::Cgb,
            ),
            0xFF18 => self.ch2.write_nrx3(value),
            0xFF19 => {
                let old_freq = self.ch2.freq;
                let cgb_e = self.model == Model::CgbE;
                self.ch2.write_nrx4_freq(value, self.step_back_any_parity());
                if write_nrx4(
                    &mut self.ch2.length,
                    &mut self.ch2.enabled,
                    value,
                    next_clocks,
                ) {
                    let (lf_div, ahead) = (self.lf_div(), self.trigger_ahead());
                    self.ch2.trigger(lf_div, ahead, cgb_e, value, old_freq);
                }
            }
            0xFF1A => {
                self.ch3.dac = value & 0x80 != 0;
                if !self.ch3.dac {
                    self.ch3.enabled = false;
                }
            }
            0xFF1B => self.ch3.length.load(value),
            0xFF1C => self.ch3.volume_code = (value >> 5) & 3,
            0xFF1D => write_freq_low(&mut self.ch3.freq, value),
            0xFF1E => {
                write_freq_high(&mut self.ch3.freq, value);
                if write_nrx4(
                    &mut self.ch3.length,
                    &mut self.ch3.enabled,
                    value,
                    next_clocks,
                ) {
                    self.ch3.trigger();
                }
            }
            0xFF20 => self.ch4.length.load(value & 0x3F),
            0xFF21 => write_nrx2(
                &mut self.ch4.envelope,
                &mut self.ch4.dac,
                &mut self.ch4.enabled,
                value,
                self.model == Model::Cgb,
            ),
            0xFF22 => self.ch4.write_nr43(value, self.model),
            // Channel 4 has no frequency; NR44 is trigger/length only.
            0xFF23 => {
                if write_nrx4(
                    &mut self.ch4.length,
                    &mut self.ch4.enabled,
                    value,
                    next_clocks,
                ) {
                    let lf_div = self.lf_div();
                    self.ch4.trigger(self.model, lf_div, self.last_double_speed);
                }
            }
            0xFF24 => self.nr50 = value,
            0xFF25 => self.nr51 = value,
            // FF15, FF1F, FF27-FF2F: unmapped.
            _ => {}
        }
    }

    fn write_nr52(&mut self, value: u8) {
        let on = value & 0x80 != 0;
        if self.power && !on {
            self.power_off();
        } else if !self.power && on {
            self.power_on();
        }
    }

    /// NR52 bit 7 cleared: zero every register FF10-FF25 and stop all
    /// channels. On DMG the length counters survive; on CGB they are
    /// cleared too. Wave RAM is unaffected.
    fn power_off(&mut self) {
        self.power = false;
        if self.phase_runs_while_off() {
            self.phase = 2;
        }
        // The frame sequencer is off: an edge that has not reached the APU's
        // clock yet never arrives.
        self.pending_edge = None;
        self.pulse_rise = 0;
        let clear_len = self.cgb;
        self.ch1.power_off(clear_len);
        self.ch2.power_off(clear_len);
        self.ch3.power_off(clear_len);
        self.ch4.power_off(clear_len);
        self.nr50 = 0;
        self.nr51 = 0;
    }

    /// Whether the 1 MHz phase restarts at the NR52 power-off write and runs
    /// on while the APU is off: CPU CGB C. Elsewhere the power-on write
    /// restarts it.
    ///
    /// CPU CGB C, powered on 5 double-speed cycles after the power-off, steps
    /// a pulse on one grid point whether triggered 30 or 31 cycles later
    /// (gambatte `sound/ch1_duty0_pos6_to_pos7_timing_ds_{1..6}`); powered on
    /// 4 cycles after it and triggered 25 later, it steps on the grid of a
    /// trigger 29 after the power-off, not 25 after the power-on (same-suite
    /// `channel_1_freq_change_timing-cgb0BC`). CPU CGB E steps the same
    /// distance from the power-on write 4 and 5 cycles after the power-off
    /// (same-suite `channel_1_align_cpu`).
    fn phase_runs_while_off(&self) -> bool {
        self.derived && self.model == Model::Cgb
    }

    /// NR52 bit 7 set: the frame sequencer restarts (div_divider), the 2 MHz
    /// granule grid re-anchors, the pulse duty units restart, and the wave
    /// sample buffer is cleared (gbdev wiki, "Power Control").
    ///
    /// Power-on glitch (see [`SkipDivEvent`]): if the DIV-APU input bit is
    /// HIGH when the frame sequencer first samples it, the first DIV-APU event
    /// is skipped and the divider parity starts shifted — div_divider = 1 like
    /// SameBoy — which also flips the NRx4 "extra length clock" phase.
    ///
    /// That first sample is of the counter after its next increment, one
    /// machine cycle past the write, and the increment itself is no edge to a
    /// sequencer that was in reset across it. gambatte
    /// `sound/ch2_late_reset_nr52{,_ds}_{1,2}{a,b}` (dmg08, cgb04c) bracket it
    /// to that one increment: powered on 8 cycles short of the bit's rising
    /// edge a length of 3 expires on the fifth event, 4 cycles short on the
    /// fourth.
    fn power_on(&mut self) {
        self.power = true;
        if !self.phase_runs_while_off() {
            self.phase = 2;
        }
        // The grid re-anchors to the CPU's machine cycles, a dot short of them
        // in single speed (gambatte sound.cpp `PSG::reset`).
        self.lag = i8::from(!self.last_double_speed);
        let bit = if self.last_double_speed { 13 } else { 12 };
        if self.derived {
            self.prev_div = self.prev_div.wrapping_add(4);
        }
        if (self.prev_div >> bit) & 1 == 1 {
            self.skip_div_event = SkipDivEvent::Skip;
            self.div_divider = 1;
        } else {
            self.skip_div_event = SkipDivEvent::Inactive;
            self.div_divider = 0;
        }
        self.ch1.duty_pos = 0;
        self.ch2.duty_pos = 0;
        // SameBoy `GB_apu_init`: both square countdowns start at -1, which the
        // CGB-D/E trigger reads as a position with bit 10 set.
        self.ch1.sample_countdown = 0xFFFF;
        self.ch2.sample_countdown = 0xFFFF;
        self.ch3.sample_byte = 0;
    }

    /// Mute or un-mute one APU channel (1-4) in the mixer. A frontend/
    /// debugger control, not hardware: see [`Self::mute_mask`]. Channels
    /// outside 1..=4 are ignored.
    pub fn set_channel_mute(&mut self, channel: u8, muted: bool) {
        if let 1..=4 = channel {
            let bit = 1u8 << (channel - 1);
            if muted {
                self.mute_mask |= bit;
            } else {
                self.mute_mask &= !bit;
            }
        }
    }

    /// Whether channel `channel` (1-4) is currently muted by
    /// [`Self::set_channel_mute`]. Out-of-range channels read `false`.
    #[must_use]
    pub fn channel_muted(&self, channel: u8) -> bool {
        matches!(channel, 1..=4) && self.mute_mask & (1 << (channel - 1)) != 0
    }

    /// Install the frame-sequencer step the boot ROM left behind
    /// ([`crate::PostBootState::apu_div_step`]). The DIV-APU divider counts
    /// from the NR52 power-on write, which the boot ROM does in its first
    /// dozen machine cycles, so hand-off lands mid-sequence.
    pub(crate) fn set_post_boot_div_step(&mut self, step: u8) {
        self.div_divider = step & 7;
    }

    /// The frame-sequencer step, for the post-boot install's tests.
    #[cfg(test)]
    pub(crate) fn div_step(&self) -> u8 {
        self.div_divider
    }

    /// Advance channel 1's frequency unit by `cycles` 2 MHz cycles without
    /// running the rest of the APU: the post-boot install's beep tail
    /// ([`crate::PostBootState::beep_duty_advance`]). An unenabled channel
    /// steps nothing, which is what makes this inert on SGB — that boot
    /// writes the frequency but never triggers.
    pub(crate) fn advance_beep_duty(&mut self, cycles: u16) {
        for _ in 0..cycles {
            self.ch1.step();
        }
    }

    /// The raw 16 stored wave-RAM bytes (FF30-FF3F), for the debug I/O viewer.
    /// Bypasses the CPU read gating of [`Self::read`] (which returns 0xFF or the
    /// volatile current sample byte while the channel plays). Side-effect-free.
    #[must_use]
    pub fn wave_ram(&self) -> [u8; 16] {
        self.ch3.ram()
    }

    /// The stored wave-RAM bytes, for the power-on fill and the post-boot
    /// install.
    pub(crate) fn wave_ram_mut(&mut self) -> &mut [u8; 16] {
        self.ch3.ram_mut()
    }

    /// CGB PCM12 (FF76): channel 1 digital output in the low nibble,
    /// channel 2 in the high nibble (Pan Docs "PCM amplitude readouts").
    /// A channel with its DAC off reads 0.
    pub fn pcm12(&self) -> u8 {
        let c1 = if self.ch1.dac { self.ch1.digital() } else { 0 };
        let c2 = if self.ch2.dac { self.ch2.digital() } else { 0 };
        (c1 | (c2 << 4)) & self.read_mask(0)
    }

    /// The bits a PCM read drops: CPU CGB C only (SameBoy memory.c
    /// PCM12/PCM34, `model <= GB_MODEL_CGB_C ? pcm_mask : 0xFF`).
    ///
    /// A pulse channel's rising step is hidden for two 2 MHz cycles, the
    /// read's own machine cycle in single speed. Same-suite
    /// `channel_1_freq_change_timing-cgb0BC` reads 0 in the step's
    /// double-speed cycle and in the next one; at single speed 0 in the
    /// step's machine cycle and the sample in the one after. The legacy
    /// clock hides the latest cycle's step only.
    fn read_mask(&self, i: usize) -> u8 {
        if self.model != Model::Cgb {
            return 0xFF;
        }
        let mut mask = self.pcm_mask[i];
        if i == 0 {
            let rose = self.pulse_rise & if self.derived { 0b1111 } else { 0b0011 };
            if rose & 0b0101 != 0 {
                mask &= 0xF0;
            }
            if rose & 0b1010 != 0 {
                mask &= 0x0F;
            }
        }
        mask
    }

    /// Follow the machine's line clock ([`crate::GameBoy::set_line_clock`]).
    pub(crate) fn set_line_clock(&mut self, clock: crate::debug::LineClock) {
        self.derived = clock == crate::debug::LineClock::Derived;
    }

    /// CGB PCM34 (FF77): channel 3 low nibble, channel 4 high nibble.
    pub fn pcm34(&self) -> u8 {
        let c3 = if self.ch3.dac { self.ch3.digital() } else { 0 };
        let c4 = if self.ch4.dac { self.ch4.digital() } else { 0 };
        (c3 | (c4 << 4)) & self.read_mask(1)
    }
}

#[path = "state.rs"]
mod state;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
