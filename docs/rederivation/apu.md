# APU channels and frame sequencer: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes, for the granule grid**
(two mechanisms from gambatte `sound.cpp`); the rest is SameBoy `Core/apu.c`
(Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/apu/`.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Granule grid: the APU advances in whole 2-dot steps, the remainder kept as a lag; the DIV-APU edge deferred to a step boundary in double speed | `mod.rs:123-140, 346-372, 377-390, 425-427` | gambatte `sound.cpp` PSG::generateSamples | **gambatte**, derived |
| NR52 power-on re-anchors the grid a dot short in single speed | `mod.rs:810-812` | gambatte `sound.cpp` `PSG::reset` | **gambatte**, derived |
| Revision predicate (CPU CGB C and older) | `mod.rs:30-34, 74-78` | SameBoy `model <= GB_MODEL_CGB_C` | port |
| Frame sequencer body, power-on skip state, secondary (rising-edge) event, the 2 MHz phase bit | `mod.rs:45-69, 102-113, 338-344, 384-411, 454-460, 482-546, 813-821` | GB_apu_init, GB_apu_div_event, GB_apu_div_secondary_event, GB_apu_run | port |
| Sweep calculation lead on a DIV write | `mod.rs:486-490, 539-544`; pulse.rs:384-393 | `trigger_sweep_calculation` (the DIV-write compensation) | derived |
| PCM12/PCM34 read masks (CPU CGB C) | `mod.rs:79-84, 326, 417-419, 514-529, 900-922` | `memory.c` PCM reads and their mask, `tick_*_envelope` | port |
| Pulse countdown, sample latch, suppression, NRx3/NRx4 writes, trigger delays, CGB D/E trigger advance | pulse.rs:9-14, 50-74, 156-232, 468-538; `mod.rs:474-480, 824-827` | `apu.c` square channel code | port |
| Sweep unit: nine countdown fields, NR10 write and its two glitch forms, delayed overflow calculation, trigger tail, restart hold | pulse.rs:81-121, 234-466; `mod.rs:644-669` | "field-by-field port" of `apu.c` | port |
| Noise: 14-bit counter, LFSR polarity, counter smear tables, NR43 write step, NR44 trigger alignment, DMG delayed start, DMG free-running counter | noise.rs:4-290 | "Port of SameBoy 1.0.2 apu.c" | port, three small tables transcribed |
| Envelope: countdown, arm on the rising edge, rail lock, NRx2 write glitch (twice on CPU CGB C) | envelope.rs:4-201 | the envelope clock setter, `tick_*_envelope`, the NRx2 glitch routine | port |

Clean (hardware documents and ROM rows only, no change planned):
`wave.rs`, `length.rs`, `output.rs`, the register read masks and power
gating in `mod.rs`, the speed-switch dot counts (`mod.rs:115-122, 301-311,
430-452`), the CGB C/E trigger-ahead and off-phase rules (`mod.rs:462-472,
773-787`), the lost envelope and sweep clocks inside a restart
(pulse.rs:75-80, `mod.rs:533-538`).

Live: everything above, on every machine (the PCM masks on `Model::Cgb`).

## Behaviour to preserve

The mixer's raw sample stream (`GameBoy::drain_audio_raw`), the per-channel
taps, PCM12/PCM34 and NR52 on every T-cycle, for any register write sequence,
on every model and at both speeds.

## Acceptance

The [gate](README.md#acceptance-gate). The golden fingerprint carries an audio
hash for each of its 9020 (ROM, model) lines, so frame 16's stream must be
sample-identical in all of them. Specific to this plan:

- The [oracle](README.md#the-oracle) differential with the APU observables
  switched on: raw left/right samples and the four channel taps per T-cycle,
  PCM12/PCM34 and NR52 per M-cycle. Corpus: every ROM under `gambatte/sound`,
  `same-suite/apu`, `blargg/dmg_sound`, `blargg/cgb_sound`, all 16 frames.
- A register-write fuzzer: seeded programs that write FF10-FF26, FF04 and
  FF4D/STOP at random M-cycle offsets, 20 000 programs per model across the
  seven models, zero divergence.
- `same_suite_cgb_c_matches_sameboy` keeps passing (see the evidence map for
  what it is worth).

## Clean-room procedure

Allowed: Pan Docs `Audio.md`, `Audio_Registers.md`, `Audio_details.md`; the
SameSuite `apu/*.asm` sources and the tables their ROMs carry (each prints
what hardware returned); gambatte `test/hwtests/sound/*.asm` with the expected
value in each name; blargg's test sources and readme; `docs/hardware-state/apu.md`
sections "Derived instants" (written from captures); black-box runs of the
oracle. Forbidden: SameBoy `Core/apu.c`, `timing.c`, `memory.c`; gambatte
`libgambatte/src/sound*`; the text of pulse.rs, noise.rs, envelope.rs
and the ported ranges of `mod.rs` (removed from the implementer's worktree;
`wave.rs`, `length.rs`, `output.rs` stay). The specification names no upstream
identifier: fields are named for what they count.

## Evidence map

"Two-sided" means rows fail on either side of the value.

| Behaviour | Hardware evidence | Status |
|---|---|---|
| Sequencer step order and rates | Pan Docs; blargg `dmg_sound` 01-07, `cgb_sound` | pinned |
| Power-on skip of the first DIV-APU event | SameSuite `div_write_trigger_10`, `div_trigger_volume_10`; gambatte `sound/ch2_late_reset_nr52{,_ds}_{1,2}{a,b}` | pinned two-sided |
| Envelope armed on the rising edge, ticked on the next step | SameSuite `channel_{1,2,4}_volume_div`; gambatte `ch2_init_env_counter_timing_*` | pinned |
| Pulse period, sample latch, trigger delay by write phase | SameSuite `channel_{1,2}_align`, `channel_{1,2}_duty_delay`; gambatte `ch1_duty0_pos6_to_pos7_timing*`, `ch1_init_pos_*` | pinned two-sided |
| NRx4 non-trigger duty step back | SameSuite `channel_1_freq_change_timing-{cgb0BC,cgbDE,A}` | pinned per revision |
| Sweep timing and kills | SameSuite `channel_1_sweep`, `channel_1_sweep_restart` rounds 1-3, `_restart_2`; gambatte `ch1_init_reset_sweep_counter_timing_{1..12}`; blargg 04, 05 | pinned on CPU CGB E and the DMG rows |
| NRx2 write to a live channel | SameSuite `channel_1_volume` result table (CPU CGB E) | pinned on E |
| Noise counter, LFSR, alignment | SameSuite `channel_4_*` on CPU CGB E | pinned on E |
| Step grid across a speed switch (today's granule grid) | gambatte `speedchange*_ch2_nr52` `1a`/`1b`; SameSuite `channel_1_sweep_restart_2` | pinned; the mechanism is to be re-derived |
| **CPU CGB C behaviour of channels 1, 2, 4** | none. `tests/gbtr/same_suite.rs:181-233` pins 43 ROMs to SameBoy 1.0.2's verdict (11 pass, 32 fail) | **gap: an emulator's verdict** |
| NRx2 glitch applied twice on CPU CGB C; NR10 forced negate on C; sweep reload timer 3 on C and older | only those 43 rows | **gap** |
| Both NR10 in-flight glitch forms | no row; one unit test reaches one path | **gap** |
| Sweep lead on a DIV write | no row | **gap** |
| CPU CGB D/E trigger-time position advance | unnamed SameSuite rows on `CgbE`; AGB excluded without evidence | **weak** |
| Noise smear tables and NR43/NR44 arms for C, DMG and AGB | a SameBoy trace only; DMG reuses C by the upstream's assumption | **gap** |
| DMG delayed noise start; DMG counter running while off | no row | **gap** |
| PCM34 nibble mask and the double-speed envelope PCM12 mask (CPU CGB C) | no row, no unit test | **gap** |
| NR52 power-on grid re-anchor | `sound/ch2_late_reset_nr52_ds_{1,2}b`, named in `docs/hardware-state/apu.md` only | pinned, to be re-cited |

Closing the gaps. First, task 1 measures each one: mutate the behaviour in a
scratch copy and list the rows and golden lines that move; a behaviour that
moves nothing is unobserved by the whole corpus. Then, per gap: (a) the
SameSuite ROMs print per-step tables, so a CPU CGB C run of the 43 ROMs on
hardware settles the largest group, and the plan lists the ROMs to run; (b)
for the DMG and AGB noise arms, a new test ROM (read NR52 after a trigger at
each of the four write phases; AGB via PCM34); (c) until then the behaviour
is reproduced from the oracle and entered in the README's open-evidence
table as "oracle only". None of these is derivable today.

## Design

One clock, three consumers. The mechanism replacing both the granule grid and
the 2 MHz phase bit:

- **APU clock tree.** The channels run on dividers of the system counter: a
  2 MHz and a 1 MHz phase, each a bit of the T-cycle count, not counters of
  their own. A write lands at a known T-cycle, so "which half of the step the
  write fell in" is read off the count. A speed switch moves the CPU's
  M-cycle grid against the count; it does not move the APU. The lag and
  re-anchor rules become statements about that grid, each with its rows.
- **Sequencer.** An edge detector on the DIV-APU bit: falling edge steps
  lengths, sweep and envelope; rising edge arms the envelopes. Power-on with
  the bit high swallows the first falling edge.
- **Channel = period divider + position + start delay.** The trigger's start
  delay is a per-revision constant measured in T-cycles from the write, cited
  to its `align` rows. Suppression until the first expiry is a flag.
- **Sweep as a timed adder.** State: shadow period, a busy timer started by
  the sequencer step or the trigger, and the result latch. Overflow is tested
  when the timer ends. NR10 writes while busy are resolved by which side of
  the timer's end they fall on.
- **Noise.** One free-running 14-bit divider selected by NR43's shift; the
  LFSR clocks on the selected bit's rising edge. A write that changes the
  selection clocks it when the selected bit rises under the write.
- **Revision table.** One `const` table per revision, one line per
  parameter, each citing its rows or marked oracle-only.

Whether the single-clock form reproduces the oracle exactly is the first
thing the differential decides. If a behaviour cannot be expressed in it,
that behaviour is recorded as an artefact of the port with its counter-rows.

## Migration

1. Pin census (task 1) and the fuzzer with the oracle hook (task 2).
2. Specification from evidence, channel by channel, sweep last.
3. Implementation in a new module tree `apu/derived/` behind a constructor
   switch read from `SLOPGB_APU=port` (harness only, as the line clock's
   switch was); the default flips when the differential is clean; then
   pulse.rs, noise.rs, envelope.rs and the ported `mod.rs` ranges are
   deleted with their SameBoy-quoting tests rewritten against rows.
4. Save states: the channel fields change, so `STATE_VERSION` goes up. A v35
   stream's countdowns map onto the new dividers exactly when the mapping is
   a function of the stored fields; the specification tabulates it and the
   cross-version check (README) proves it on states saved mid-note. A field
   with no exact image is dropped per `crates/slopgb-core/CLAUDE.md`, and
   the instants where that is audible are listed here before the switch.

## Specification

Specification role, 2026-12-07. Read: the DMG-CPU-B die trace
(`DMG-CPU-Inside/Schematics`, sheets 1, 9, 13, 14, 15, 20, cited as "die
sheet N"), Pan Docs `Audio.md`, `Audio_Registers.md`, `Audio_details.md`, the
SameSuite `apu/` sources and README, the gambatte `sound/` and `speedchange/`
test sources and the results their names carry, the case text blargg's sound
ROMs embed, the game-boy-test-roms howto, the two "Derived instants" sections
of `docs/hardware-state/apu.md`, and the oracle run as a black box. Not read:
any emulator source, anything under `crates/`, this repository's history.

Tasks 3 and 7 are marked fable recommended and are not attempted here; the
[clock tree](#clock-tree) and [sweep](#sweep-channel-1) subsections say what
each needs. Everything else the task list specifies (4, 5, 6, 9, 10) is below,
with the parts that depend on task 3's placement marked.

Row tables beside this file, in `apu/`:

| File | Holds |
|---|---|
| `gambatte_instants.tsv` | every gambatte `sound/` ROM and every `speedchange/` ROM that touches the APU, on each model its name carries (370 rows): the expected result from the name and every APU-register access, timed against the divider |
| `sequencer_rows.tsv` | the 130 sequencer-driven gambatte rows (length, power-on, DIV write, envelope start and restart hold), each predicted from this specification by applying its rules to the timed accesses |
| `gambatte_rows.tsv` | every gambatte sound row by family: kernel parameter, the edge each pair brackets, and its status under this specification |
| `same_suite_rows.tsv` | every SameSuite channel 1, 2, 4 and DIV-APU ROM: kernel, the hardware table it compares against, what the table shows, the subsection that covers it |
| `same_suite_oracle_verdicts.tsv` | the oracle's verdict on every SameSuite APU ROM on `cgbe`, `cgb`, `agb`, `dmg`, beside what the suite's README says hardware does |
| `blargg_rows.tsv` | the twelve `dmg_sound` and twelve `cgb_sound` singles, the cases each names, and the subsection that covers them |

### Conventions

- **Units.** A *dot* is one period of the 4 MHz master clock. A machine
  cycle is 4 dots in single speed, 2 in double speed. A *2 MHz cycle* is 2
  dots, a *1 MHz cycle* 4.
- **D** is the CPU's 16-bit divider (FF04 is its high byte); it counts 4 per
  machine cycle at either speed. "A write ending at D = x" is a write whose
  machine cycle ends with D at x. The *sequencer bit* is D bit 12 in single
  speed and bit 13 in double (Pan Docs `Audio_details.md` §DIV-APU: FF04 bit
  4 or 5); it falls at every multiple of `$2000` (`$4000`).
- **P** = 2048 − period, in 1 MHz cycles (machine cycles in single speed).
  **Δ** is the machine cycle of a PCM12 / PCM34 read minus that of the write
  it is measured from, SameSuite's convention: a read in the cycle of a change
  sees it.
- **Models.** dmg08 is gambatte's DMG, cgb04c its CPU CGB C (the oracle's
  `cgb`, `Model::Cgb`), CPU CGB E is the oracle's `cgbe`, the AGB its `agb`.
- **How the instants were taken.** `obs_trace <rom> <model> 6 --dump <f>`
  for f = 0 to 5. Each M record carries FF04 after the cycle; the cycle in
  which that byte steps up ends with D = byte × `$100`, D runs on by 4 per
  record and restarts at 0 after a DIV write; each S record carries the
  T-cycle count, which places STOP. This times the CPU's accesses against the
  divider, which is the CPU and timer's behaviour, not the APU's. It
  reproduces every instant the Derived instants sections quote (for example
  `ch2_late_reset_nr52_1a`: NR52 ending `$0FF8`, the reads ending `$9FFC` and
  `$A000`).

### Clock tree

**Mechanism (die sheets 1, 9, 15, 20).** Every APU clock is a flip-flop
divider of the 4 MHz master clock: a 2 MHz toggle (sheet 9) and from it a
1 MHz toggle for channel 1; a 2 MHz and 1 MHz pair of channel 2's own (sheet
15); a 2 MHz, 1 MHz and 512 kHz chain feeding the noise channel (sheet 1). All
of them toggle on the same master-clock edge, and all are held clear by the
APU reset net, which is driven by the flip-flop holding NR52 bit 7 (sheet 9):
they start counting when the power-on write releases it, so their phases
against each other are fixed. No APU flip-flop is clocked by the CPU clock
except the stages that capture a register write and hand it to an APU clock
(the trigger synchronisers below).

Why this structure: it is the one the die shows, and it is the only one of
the forms the rows allow that keeps no CPU-clocked state in the APU. A step
grid tied to the CPU's machine cycle, a lag carried across a speed switch,
or channel countdowns kept in CPU cycles all fit the single-speed rows and
all contradict the die and Pan Docs `Audio.md` §APU ("the length of APU ticks
is not affected by CGB double speed").

Consequences:

1. On the DMG every APU phase restarts at the power-on write.
2. In single speed a machine cycle is one 1 MHz cycle, so each 1 MHz edge
   sits at the same place inside every machine cycle: any APU delay is a
   fixed number of machine cycles whichever cycle the write falls in. In
   double speed a machine cycle is one 2 MHz cycle and the 1 MHz phase of a
   write alternates; that is where the sub-cycle structure becomes visible.
3. A speed switch moves the CPU against these clocks, never the clocks. The
   STOP pause counts real time: entering lasts 1.5 to 2.5 dots longer than its
   machine cycles and leaving 0.5 to 1.5 dots shorter, the PPU's values lying
   inside both brackets (Derived instants, "The APU keeps real time through a
   speed switch", from the 44 cgb04c `*ch1_duty0_pos6_to_pos7_timing*` rows).

**A DIV write moves the CGB pulse grid.** On CPU CGB E every SameSuite kernel
that writes DIV 4 to 6 machine cycles after a trigger sees the first tick at
Δ = P + 3 instead of P + 2 (P1 below), and the whole grid after it one cycle
later (`channel_{1,2}_stop_div`, `channel_{1,2}_volume_div`, `channel_1_sweep`
rounds 1 and 3, `channel_1_sweep_restart`); a DIV write before the trigger
changes nothing (`channel_2_volume.gb`). The DMG die has no path from the
divider to the APU clocks, so on the CGB either the APU clocks are taken from
the divider (at a bit that moves with the speed, as the sequencer's does,
since double speed leaves the APU's rate alone) or the divider's clear
reaches them. This is evidence, not oracle; the mechanism is task 3's.

CGB revisions (no die): CPU CGB E's 1 MHz phase restarts at the power-on
write (`channel_1_align_cpu` moves the power-off and reads the same); CPU CGB
C's two captures agree only if its 1 MHz phase restarts at the power-off write
and runs while the APU is off, one 2 MHz cycle ahead of CPU CGB E. Both are
from Derived instants, "The step grid"; the CPU CGB C anchor is one-sided (no
CPU CGB C capture moves the power-off inside one kernel).

**Open: task 3 (fable recommended, not attempted).** Place every
`channel_{1,2}_align*`, `channel_{1,2}_duty_delay`, `*pos6_to_pos7*` and
`late_reset_nr52*` rung on the dot count, state the grid at each speed and
across a switch, and say whether the 1 MHz phases of channels 1, 2 and 4 are
one grid on the CGB as on the DMG die. Inputs ready for it:
`gambatte_instants.tsv` (each rung's accesses, the STOP instants as
`SWITCH(...)/T`), the `align`, `channel_{1,2}_align_cpu`, `channel_{1,2}_duty_delay`, `delay` and
`channel_1_freq_change_timing-*` tables in `same_suite_rows.tsv`, and the brackets above.
The 28 `speedchange*_ch2_nr52*` rows are part of it: the sequencer rules
below predict every row without a switch while the APU is on, but these need
where in the pause the divider restarts and which bit the sampler watches
when, which is the switch timing task 3 derives.

### Frame sequencer

**Mechanism (die sheet 1).** One flip-flop samples the *inverted* sequencer
bit on the APU 2 MHz clock; the APU reset clears it to the state "bit seen
high". Its rising output, the bit seen low after being seen high, is a
*sequencer event*. Events clock a three-stage ripple counter, E: stage 0
(256 Hz) toggles on every event, stage 1 (128 Hz) when stage 0 falls, stage 2
(64 Hz; one copy per enveloped channel on the die, all identical) when stage 1
falls. The APU reset clears all three, so power-on leaves E = 0.

Events come from three sources: the bit falling as D counts; a DIV write that
clears D while the bit is set (Pan Docs §DIV-APU); and power-on with the bit
low, where the first sample after the release reads low against the cleared
"high".

Consumers, each on a stage's fall:

| Consumer | Clocked when | E after the event |
|---|---|---|
| Length counters, all channels (`length.rs`, unchanged) | stage 0 falls | 0, 2, 4, 6 |
| Sweep timer (task 7) | stage 1 falls | 0, 4 |
| Envelope period counters | stage 2 falls | 0 |
| Envelope volume step | the event after the period counter reaches its end (a flip-flop clocked by every event samples the counter's end state) | any |

Pan Docs' table (length on steps 0, 2, 4, 6, sweep on 2 and 6, envelope on 7)
is the same sequence counted from another origin. The plan's design had
"falling edge steps, rising edge arms the envelopes": on the die both are
falling edges of the one synchronised signal, the arming being the period
counter's count on stage 2's fall and the step the next event's sample of
its end.

The NRx4 "extra length clock" (Pan Docs §Obscure Behavior; blargg 03, "Enabling
in first half of length period should clock length") asks whether the next
event clocks length, which is "E is even now".

**Constants.**

| # | Constant | Value | Rows below | Rows above | Status |
|---|---|---|---|---|---|
| Q1 | Power-on sample | the first sample sees the sequencer bit as it is after the divider's next increment past the end of the NR52 = `$80` write's machine cycle (+4 in D) | `ch2_late_reset_nr52_1{a,b}` dmg08, cgb04c: write ending `$0FF8`, bit low at `$0FFC`, so the release is an event and a length of 3 ends at `$A000` (`$9FFC` reads `$F2`, `$A000` `$F0`); `_ds_1{a,b}` cgb04c (`$1FF8`) | `_2{a,b}`: `$0FFC`, bit high at `$1000`, no release event, ends at `$8000`; `_ds_2{a,b}` (`$1FFC`) | two-sided, both speeds, DMG and CPU CGB C |
| Q1′ | the same, read through the envelope | | `ch2_init_reset_env_counter_timing_{1,2}` dmg08 (`$AFF8`) | `_{5,6}` dmg08 (`$AFFC`) | two-sided; cgb04c `_{3,4}` / `_{7,8}` likewise |
| Q2 | DIV write | an event exactly when the bit is set at the end of the write's machine cycle | `ch{1,2,3,4}_late_div_write_nr52_1{a,b}`: ending `$0FFC`, no event, length ends `$A000` | `_2{a,b}`: ending `$1000`, event, ends `$8000`; `ch2_late_div_write_nr52_ds_{1,2}{a,b}` (`$1FFC` / `$2000`) | two-sided, four channels, both speeds |
| Q3 | Event against a write in the same machine cycle | the event at D = x acts before a write ending at x | `ch2_init_reset_length_counter_timing_{1,2}` dmg08: trigger ending `$DFFC` takes the extra clock (E even) | `_{3,4}` dmg08: ending `$E000` takes none (the `$E000` event already made E odd); cgb04c `_{5,6}` / `_{7,8}` (`$5FFC` / `$6000`) | two-sided |
| Q4 | Envelope period clock and step | period counter on stage 2's fall, volume step on the next event | `ch2_init_reset_env_counter_timing_{1,2}` dmg08: E = 1 at power-on, period 1, stage 2 falls at `$8000`, the step at `$A000`: `NR22 = $08` ending `$9FFC` locks volume 0, ending `$A000` volume 1 | `_{5,6}`: E = 0 at power-on, the step one event later, `$BFFC` / `$C000` | two-sided |
| Q5 | Boot hand-off | E = 2 on dmg08, 1 on cgb04c when the boot ROM hands over (a boot-state datum the APU must accept, see [boot-and-power-on-data](boot-and-power-on-data.md)) | `ch2_init_env_counter_timing_{1,2}` (no power cycle: dmg08 locks ending `$7FFC` / `$8000` read 0 / 1; cgb04c `_{3,4}`, `$FFFC` / `$0000`) | E = 1 fails dmg08 `_2`, E = 3 fails `_1`; every E but 1 fails a cgb04c row | two-sided |

`sequencer_rows.tsv` applies these rules, the length unit and the restart
hold below to the timed accesses of all 130 sequencer-driven rows without a
switch while powered (`ch{1..4}_late_div_write*`, `ch{1..4}_div_write_reset*`,
`ch2_late_reset_nr52*`, `ch2_init_reset_length*`, `ch2_reset_length*`,
`ch2_init_env*`, `ch2_init_reset_env*`): 126 predicted outright, the four
`ch2_init_env_counter_timing` rows with Q5.

Not pinned: power-on one increment before a fall (the sample then reads low
and the fall is no event; no row has it, Derived instants).

### Envelope (channels 1, 2, 4)

**Mechanism (die sheets 13, 15, 20; the three channels alike).**

- *Period counter*, 3 bits: loaded from NRx2 bits 0-2 while the restart is
  high and when a step fires; counts on stage 2's fall; ends after `period`
  counts, a loaded 0 counting 8 (Pan Docs §Obscure Behavior: "The volume
  envelope and sweep timers treat a period of 0 as 8").
- *Step flip-flop*: clocked by every event, samples the period counter's end
  state; it reloads the counter and clocks the volume counter; the restart
  clears it. Steps are gated off while NRx2's period field is 0 (a NOR of
  the three register bits).
- *Volume counter*, 4 bits up/down: loaded with NRx2 bits 4-7 by the
  restart; direction is NRx2 bit 3 read live from the register; a latch
  stops it at 15 going up or 0 going down and is cleared by the restart.
- *Restart hold*: the load of the period counter is "restart or step", so a
  stage-2 fall while the restart is high is lost.

| # | Constant | Value | Rows below | Rows above | Status |
|---|---|---|---|---|---|
| V1 | Restart hold, single speed | covers an event 4 dots after the end of the trigger write's machine cycle, not one 8 dots after | `ch2_init_reset_env_counter_timing_{11,12}` dmg08 (trigger ending `$7FFC`: the `$8000` count lost, the step eight events later) | `_{9,10}` dmg08 (`$7FF8`: counted); cgb04c `_{13,14}` / `_{15,16}` (`$FFF8` counted, `$FFFC` lost) | two-sided, DMG and CPU CGB C, channel 2 |
| V2 | Pace 0 → non-zero while running (CPU CGB E) | the NRx2-write effect at once (below), then one extra step at the next even-numbered event; the regular steps keep their places | `channel_{1,2}_nrx2_speed_change` | pinned on E |

In die terms the restart rises on the channel's first 1 MHz edge after the
write is captured and falls on the next (pulse trigger, below); with a
single-speed machine cycle equal to one 1 MHz cycle it ends 4 to 8 dots after
the write's cycle. Not measured: channel 1 and 4's hold (channel 1's restart
is the same circuit; channel 4's runs on the 512 kHz clock, so its hold may be
longer: oracle only), a retrigger of a running channel, double speed.

**Writes to NRx2 while the channel runs.** Pan Docs §Obscure Behavior gives
the CGB-02 / CGB-04 rules (old period 0 with the envelope still running: +1;
else old mode decrease: +2; a mode change: 16 − volume; low 4 bits kept) and
says other models differ. The die does not decide them at the level the rows
need (the write changes the counter's direction input and its step gating
asynchronously). So the per-revision rule is a table from rows. On CPU CGB E,
`channel_1_volume` prints the result of every (old, new) pair of direction
and "pace is 0" for eight starting volumes (`same_suite_rows.tsv`); it does
not match the Pan Docs rules (a direction change gives NOT v, adjusted by one
step in some cases; decrease / pace 0 rewritten the same leaves v), and
`channel_{1,2}_nrx2_glitch`, `channel_{1,2}_restart_nrx2_glitch` agree with it. On dmg08
and cgb04c the gambatte lock writes give one case: `$08` over a running
period-1 increase leaves the volume. Everything else is oracle only (below).

### Pulse channels (1, 2)

**Mechanism (die sheets 13, 14, 15).**

- *Period counter*, 11 bits, counting up on the channel's 1 MHz clock while
  the DAC is on and the trigger has passed its synchroniser. On overflow a
  *tick* flip-flop sets and is cleared in the 1 MHz clock's next phase: one
  tick per overflow. The tick reloads the counter from NRx3 / NRx4 (Pan Docs
  NR13: the counter is an up counter reloaded from the register on overflow,
  so a period write is used at the next reload, SameSuite
  `channel_1_freq_change.gb`).
- *Duty position*, 3 bits, clocked by the tick and cleared only by the APU
  reset (Pan Docs §Pulse channels: reset only by turning the APU off).
- *Output latch*, clocked by the tick, samples the duty table at the new
  position; cleared only by the APU reset, so a channel outputs 0 until its
  first tick after power-on (Pan Docs §Obscure Behavior). The PCM nibble is
  latch AND channel-on, times the envelope volume.
- *Duty table*: a decode of the 3-bit position (die sheet 15; its legend
  counts from another origin and polarity). From the 36 gambatte
  `ch1_duty{0..3}_pattern_pos{0..8}` ROMs, dmg08 and cgb04c alike, and
  SameSuite `channel_1_duty.gb`: high at position 7 (duty 0); 0 and 7 (1); 0, 5,
  6, 7 (2); 1 to 6 (3), position k being the k-th tick after power-on.
  `pos8` reads position 0 after a full turn, `pos0` the cleared latch.
- *Trigger*: NRx4 bit 7 is captured on the write strobe, re-sampled on the CPU
  clock, then by the channel's 1 MHz clock, which raises the restart for one
  1 MHz cycle; two more 1 MHz stages follow (die sheet 13: three flip-flops on
  the channel's 1 MHz after the CPU-clock stage). The restart loads the
  envelope and sweep counters and clears the step flip-flop. Pan Docs §Obscure
  Behavior: the trigger reloads the period counter except its low two bits.

| # | Constant | Value | Rows | Status |
|---|---|---|---|---|
| P1 | First tick after a trigger from off, single speed (CPU CGB E) | visible at Δ = P + 2 | `channel_{1,2}_delay` (P = 1: first change at Δ 3; P = 2: 4), `channel_{1,2}_duty_delay` (P = 8: 10), `channel_{1,2}_freq_change` (P = 4: 6), `channel_2_volume.gb` | two-sided per table |
| P1′ | Retrigger of a running channel | the position is kept; next tick at Δ = P + 1; a retrigger in a tick's own cycle counts that tick as taken | `channel_{1,2}_restart`, `channel_{1,2}_restart_nrx2_glitch`, `channel_1_sweep_restart.gb` round 2 | two-sided |
| P1″ | DAC off (NRx2 = 0) then trigger | position frozen at the stop; next tick at Δ = P + 2 | `channel_{1,2}_stop_restart` | two-sided |
| P1‴ | First tick, double speed (CPU CGB E) | 2(P + 2) DS cycles when the trigger is an even number of DS cycles after power-on, one more when odd: the 1 MHz grid is anchored at power-on | `channel_{1,2}_align` (power-on → trigger 19: 7; 20, 22: 6), `channel_{1,2}_align_cpu` (power-on and trigger moved together: unchanged), `_duty`, `channel_1_freq_change_timing-*` | two-sided; CPU CGB C one 2 MHz cycle sooner and the AGB as CPU CGB E (Derived instants, "The step grid"); placement on the dot count: task 3 |
| P2 | Duty write | used from the first tick strictly after the write; a write in a tick's own cycle is too late for it | `channel_{1,2}_duty_delay`; gambatte `ch1_duty0_to_duty3_pos3_*` | two-sided |
| P3 | Period write | the start delay is fixed at the trigger (writes at Δ 2-5 do not move the first tick); later, the tick's reload takes the period written up to and including the tick's own cycle (single speed, all revisions) | `channel_{1,2}_freq_change`, `freq_change_timing-*` single-speed rows | two-sided |
| P4 | Period write against a tick, double speed | per revision; the three tables fit two readings: one tick instant for all revisions with the reload open through the tick's DS cycle (AGB, CPU CGB C) or one cycle longer (CPU CGB E); or CPU CGB C's tick one 2 MHz cycle earlier with a two-cycle window on C and E and one on the AGB (Derived instants, "The frequency-high write race"). The gambatte cgb04c double-speed rows choose the second | `freq_change_timing-cgbDE` (`00 00 00 0F 0F 0F 0F FF`), `-cgb0BC` (`00 00 0F 0F 0F 0F 0F 0F`), `-A` (`00 00 0F 0F 0F 0F 0F FF`) | two-sided per capture; the choice is task 3's |
| P5 | CPU CGB C PCM12 read of a rising tick | returns 0 (in single speed: in the tick's cycle; in double speed: for two 2 MHz cycles under the second reading of P4) | `-cgb0BC` | one capture |

The die's form of P3 and P4: the tick reloads the counter while the tick
flip-flop is set, so a register write that lands inside that pulse is what
gets loaded; how long the pulse lasts against a double-speed machine cycle is
the per-revision quantity.

Rows that need task 3 before they are predicted: the 44 cgb04c
`*pos6_to_pos7*` rows, the double-speed SameSuite tables (`align*`, `duty`,
the second row of each `channel_1_freq_change_timing-*`), and through P4 and P5 the
CPU CGB C and AGB variants. Rows that need the boot hand-off state of channel
1 (it is still running from the boot beep): `ch1_init_pos_*`. `ch2_init_pos_*`
are predicted: channel 2 was never triggered and outputs its cleared latch.

### Sweep (channel 1)

**Open: task 7 (fable recommended, not attempted).** What it starts from:

- *Structure (die sheet 13).* A 3-bit sweep timer loaded from NR10's pace by
  the restart and at its own end, clocked when stage 1 falls; its end is
  re-sampled on the APU 2 MHz clock before it acts. A 3-bit shift counter
  loaded from NR10's step counts on channel 1's 1 MHz clock, so a calculation
  spans `step` 1 MHz cycles and the adder works on the frequency while it
  runs. The restart loads the timer, so a hold like the envelope's applies.
- *Rows that time it.* `ch1_init_reset_sweep_counter_timing_{1..12}` and
  `_nr52_{1..4}` (`gambatte_instants.tsv`): the restart hold covers the
  stage-1 fall 4 dots after the trigger write and not the one 8 dots after on
  dmg08, and covers 8 dots and not 12 on cgb04c (Derived instants); with pace
  2 and step 0 the overflow is seen one machine cycle after the event (dmg08:
  NR52 reads `$F1` ending `$8000`, `$F0` ending `$8004`; cgb04c `$0000` /
  `$0004`), where a length expiry is seen in the event's own cycle (Q3). The
  `_2`, `_5`, `_8`, `_11` rows put the NR10 write on the calculation itself;
  their names record `xoutaudio1lowpitch` (sound at a lower pitch) rather
  than a plain level. SameSuite on CPU CGB E: `channel_1_sweep` (the
  write-back's second overflow check disables 8 machine cycles after the
  tick), `channel_1_sweep_restart` (NR10 rewritten after the tick decides that
  second check; a retrigger one cycle after the tick moves it to 9 cycles
  after the retrigger), `channel_1_sweep_restart_2` (a step-0 overflow shows 1
  cycle after the tick, as on dmg08 and cgb04c; only a retrigger 3 cycles
  before the tick dies; CPU CGB D differs). blargg 04, 05, 06
  (`blargg_rows.tsv`).
- *Undecided by any row* (the plan's evidence map): both NR10 in-flight
  glitch forms, the sweep lead on a DIV write (but see the DIV-write grid
  delay under [Clock tree](#clock-tree)), CPU CGB C's forced negate and
  reload of 3.

### Noise channel (4)

**Mechanism (die sheet 20; Pan Docs NR43, §Noise channel).**

- *Clock.* The noise channel's 512 kHz stage (power-on anchored, above)
  clocks a 3-bit divider that is reloaded with NR43 bits 0-2 (r) at its own
  end and by the restart; its end, gated with the noise 1 MHz clock, is one
  count of a 14-stage ripple counter. Rate: 262144 / (r × 2^s) Hz with r = 0
  counting as ½ (Pan Docs NR43).
- *Shift select.* NR43 bits 4-7 (s) choose counter stage s through a
  multiplexer; s = 14 or 15 choose nothing and the LFSR never clocks (Pan
  Docs). The LFSR shifts on the rising edge of the multiplexer's output.
- *LFSR.* 15 bits; each clock writes XNOR(bit 0, bit 1) into bit 14, and into
  bit 6 too when NR43 bit 3 is set, then shifts right; the output is the
  volume when bit 0 is 1. The restart clears it. Starting from 0 the first
  1 comes on the 7th clock (7-bit) or the 15th (15-bit): most of the "start
  delay" the ROMs see is this run of zeros (`channel_4_lfsr`, `lfsr15`: both
  tables are the state sequence itself; the inverted model fails them).
- *Trigger.* NR44 bit 7 is captured on the write strobe, re-sampled on the
  CPU clock, then by three 512 kHz stages (die sheet 20). The first raises
  the restart, which clears the LFSR and reloads the divider; the divider's
  clock is held until the last.

**Per revision.** The DMG die clears the 14-stage counter only with the APU
reset: on the DMG it runs whether or not the channel is on and a trigger does
not touch it. CPU CGB E's rows say the low stages restart at the trigger:
with r = 0 the first clock comes 2 + 2^s machine cycles after the trigger
whether it lands an odd or even number of cycles after power-on
(`channel_4_delay`; `channel_4_frequency_alignment.gb` A = 20 / 21 for `$18`,
`$28`, `$38`), while with r ≥ 1 the parity matters, which is the 512 kHz
stage's power-on phase. Which of the two the AGB and CPU CGB C follow: no row
(the plan's "DMG free-running counter" is the die's structure; its phase
against a trigger and the DMG's start delay are oracle only).

| # | Constant (CPU CGB E, single speed) | Value | Rows | Status |
|---|---|---|---|---|
| N1 | First clock after a trigger from off, r = 0 | Δ = 2 + 2^s (3, 4, 6, 10 for s = 0..3), both widths | `channel_4_delay` (first non-zero at Δ 15 / 31 / 28 / 54 for `$08` / `$00` / `$18` / `$28`), `channel_4_frequency_alignment.gb` | two-sided per row (each table steps 0 → `$F0` inside its window) |
| N2 | First clock, r ≥ 1 | with B = 2r cycles: B + 2 + (2^s − 1)·B when power-on → trigger is odd; when even, one cycle less for r ≥ 2 and one more for r = 1 | `channel_4_frequency_alignment.gb` (`$09` 29/28, `$0A` 53/54, `$0B` 79/80, `$1A` 105/106, `$0C` 105/106, `$29` 107/106 for A = 20/21), `channel_4_equivalent_frequencies.gb` | two-sided per row; the r = 1 case has no mechanism here |
| N3 | Shift-only NR43 write | moves the selector, resets nothing: the new clock lands at t = 122 for writes at 117 and 118 | `channel_4_freq_change.gb` rows 0, 2 | two-sided; whether a select change that raises the multiplexer output is itself a clock is not separated by these rows (the die clocks the LFSR from the multiplexer output, so it would be) |
| N4 | NR43 write changing r | rows 1, 3-7 of `channel_4_freq_change.gb` give the first new clock at 129, 127, 132, 121, 133, 119 | same | rows pinned, no mechanism derived (the ROM's author calls the logic unclear); other instants oracle only |
| N5 | Width change | LFSR contents kept; a clock visible in the write's own cycle uses the old width, clocks from 2 cycles after it the new | `channel_4_lfsr_15_7` (`lfsr_7_15` fits W to W + 3) | two-sided for 15 → 7 |
| N6 | Retrigger of a running channel | clears the LFSR; the clock grid runs on and the LFSR stays clear through 2 to 3 cycles after the write | `channel_4_lfsr_restart.gb` (R = 131), `_fast` (R = 3) | two-sided |
| N7 | Double speed | the noise timing has 1 MHz resolution against power-on | `channel_4_align.gb` (first `$F0` at 30 / 31 DS cycles for even / odd power-on → trigger) | one ROM; power-on relative or absolute not separable (task 3) |

A PCM34 read in the machine cycle of a clock already sees it (N1's
convention). Envelope on channel 4: `channel_4_volume_div` (CPU CGB E) gives
the first step on the 8th event after power-on and a DIV write with the bit
set as an extra event: the sequencer rules above. Channel 4's restart hold is
not measured.

### PCM12 and PCM34

The registers read the channels' digital outputs (Pan Docs `Audio_details.md`
§PCM registers): channel 1 / 3 in the low nibble, 2 / 4 in the high. A pulse
channel's value is its output latch AND channel-on, times its volume; the
noise channel's is LFSR bit 0 AND channel-on, times its volume.

CPU CGB C and older: a read in the machine cycle a channel 1, 2 or 4 output
changes returns a glitched value (SameSuite README, "To Do"). The one form a
capture measures is P5. SameSuite's channel 1, 2 and 4 tables were captured on
CPU CGB E, so on CPU CGB C each such ROM fails exactly when one of its reads
lands on a change; the oracle's split (11 of the 43 ROMs pass on `cgb`,
`same_suite_oracle_verdicts.tsv`) is SameBoy 1.0.2's, not a capture.

### Power (NR52)

The power-off write asserts the APU reset: every flip-flop above (clocks, E,
synchronisers, period counters, duty positions and latches, envelopes, the
noise counter and LFSR) clears and stays clear until the power-on write. The
divider is not touched (Pan Docs NR52). Register clearing and the DMG length
counters that survive power-off are `length.rs` and the register code, both
unchanged.

### Save states

Implementation role, 2026-12-07. The channel block is `STATE_VERSION` 37's
(`apu/state.rs`). The v31-v36 block (165 bytes after the APU's `cgb` flag)
was decoded from the oracle's `--save-at` files alone: register writes of
known values, then about 8000 states saved at random instants of the sound
ROMs and of register fuzz programs, each set beside this tree's state at the
same instant. Its fields map onto the units as follows (`old_pulse`,
`old_noise`, `old_sweep`, `read_v31_channels`):

| v36 field | this tree |
|---|---|
| NRx2 as initial volume, direction, period; volume, period counter | `Envelope::reg`, `volume`, `timer` |
| the envelope's step flag; a flag its reload clears (dropped); the rail latch | `armed`; `railed` |
| a pulse channel's restart flag | `hold` = 2 (pulse only: the v36 noise channel has none, and neither has this tree's) |
| the pulse period counter `c` and its start delay `d` (`d - 1` cycles left, 0 when none) | `wait = d - 1`, `countdown = c + 1 - wait`; `c = $FFFF` is a counter the APU reset cleared (`triggered = false`) |
| duty position, output latch, the "silent until the first tick" flag | `position`, `high` = latch and not the flag |
| ticked since the trigger | `since_tick` = the cycles since the tick when the counter is within one cycle of its reload, else saturated; `loaded` = the period; `rose` from the duty table at the previous position |
| noise NR43 as shift, width, divisor; counter, divider, trigger realignment, counted flag, DMG start wait, LFSR | the same fields of `Noise` |
| the 2 MHz count (stored with the noise channel) | `phase` |
| the step the sequencer last took, its power-on window state (0, 1: saw the bit high, 2: between the two falls) | `events = step + 1`; `SawHigh` with 0 events, `Misread` with 1 |
| the DIV value the sequencer last sampled | `seen_high` (bit 12, 13 in double speed) |
| the 1 MHz phase as a dot offset (0 or 2), the speed, a flag the NR52 power-on write sets (dropped) | `odd` = offset 0, `double_speed` |

Not exact, and dropped or approximated:

- **The sweep.** NR10 and the shadow period carry over; the unit's timer
  restarts from the pace and its negate history is cleared, since this
  tree's sweep is not the oracle's (task 7 open). A state saved while a sweep
  is running may step or overflow at another instant.
- **The speed-switch dot.** The dot a switch out of double speed leaves the
  APU owing (`pending`) has no field of its own in the v36 block: it loads
  as 0, so a state saved after such a switch runs the APU one dot early.
- **The PCM12 rise hide** after a duty change between two ticks takes the
  new duty's previous bit (CPU CGB C only, one cycle after a tick).
- **v1-v30.** Dropped: those blocks (159 bytes to v17, 161 to v21, 162 to
  v30) are skipped and the fresh machine's channels, NR50, NR51 and wave
  RAM stay.

- **The power-on window.** A state saved in the machine cycle right after
  the NR52 power-on write, before the sequencer's first sample, loads as
  settled: that sample's event is lost.

Checked by `tests/oracle.rs` `oracle_save_state` (the corpus: all agree) and
`oracle_apu_state_runs_on` (200 instants in sound ROMs: 197 agree; the three
others are `cgb_sound` states whose run reaches the sweep's overflow-on-trigger
instant, where the plain run differs from the oracle too, task 7), by
loading a converted state beside this tree's own run to the same instant
(the same state but for the idle sweep timer), and by the v36
fixtures `tests/savestate_fixtures/v36-dmg.slz` and `v36-cgb.slz`, saved by the oracle's `obs_trace`
at the fixture point (its power-on RAM is the suites' pinned seed, so its
HRAM hash differs from the v35 fixture's).

### Evidence table

"Two-sided": rows fail on either side of the value. Instants are in
`gambatte_instants.tsv`, tables in `same_suite_rows.tsv`.

| Behaviour | Evidence | Status |
|---|---|---|
| APU clocks are master-clock dividers held clear while NR52 bit 7 = 0 | die sheets 1, 9, 15, 20; Pan Docs `Audio.md` §APU | die (DMG); CPU CGB E power-on anchor from `channel_1_align_cpu`, `channel_4_frequency_alignment.gb` |
| CPU CGB C 1 MHz phase anchored at power-off | Derived instants, "The step grid" (two captures agree only so) | one-sided |
| STOP counts real time (+1.5..2.5 entering, −0.5..1.5 leaving, dots) | 44 cgb04c `*pos6_to_pos7*` rows (Derived instants) | two-sided brackets |
| Sequencer: 2 MHz sampler, events, three-stage counter, consumers on stage falls | die sheet 1; `sequencer_rows.tsv` (126 of 130 rows predicted outright, 4 with Q5); SameSuite `div_write_trigger*`, `div_trigger_volume_10`, `channel_{1,2,4}_volume_div`, `channel_{1,2}_stop_div`; blargg 03, 07 | pinned |
| Q1 power-on sample after the next increment | `ch2_late_reset_nr52_{1,2}{a,b}`, `_ds_`, `ch2_init_reset_env_counter_timing_{1,2,5,6}` (and cgb04c `{3,4,7,8}`) | two-sided, both speeds |
| Q2 DIV write with the bit set is an event | `ch{1..4}_late_div_write_nr52_{1,2}{a,b}`, `ch2_late_div_write_nr52_ds_*`; `div_write_trigger*` | two-sided |
| Q3 event before a write in the same cycle | `ch2_init_reset_length_counter_timing_{1..8}`; `channel_4_extra_length_clocking-cgb0B` (a write in the event's cycle sees the post-event step) | two-sided |
| Q4 envelope count on stage 2, step on the next event | `ch2_init_reset_env_counter_timing_{1..8}`; `channel_{1,4}_volume_div` (8th event after power-on) | two-sided |
| Q5 boot hand-off E = 2 (DMG), 1 (CPU CGB C) | `ch2_init_env_counter_timing_{1..4}` | two-sided; boot-state datum |
| V1 restart hold (envelope), 4 not 8 dots | `ch2_init_reset_env_counter_timing_{9..16}` | two-sided, DMG and CPU CGB C, channel 2 |
| Restart hold (sweep), DMG 4 not 8, CPU CGB C 8 not 12 dots | `ch1_init_reset_sweep_counter_timing_{1..12}` | two-sided (task 7) |
| V2 envelope pace 0 → non-zero: an extra step at the next even event | `channel_{1,2}_nrx2_speed_change` (CPU CGB E) | pinned on E |
| NRx2 write to a live channel | `channel_1_volume` 16-case table, `nrx2_glitch`, `channel_{1,2}_restart_nrx2_glitch` (CPU CGB E); gambatte lock writes (DMG, CPU CGB C, the `$08`-over-period-1 case only) | pinned on E; one case on DMG / C |
| Duty table, cleared output latch | `ch1_duty{0..3}_pattern_pos{0..8}`, `ch2_init_pos_*`; `channel_1_duty.gb`; die sheet 15 (a decode of the position) | pinned |
| P1 family: first tick P + 2 after a trigger from off (single speed, CPU CGB E); P + 1 after a retrigger of a running channel; P + 2 after a DAC-off stop, position frozen | `channel_{1,2}_delay`, `channel_{1,2}_duty_delay`, `channel_{1,2}_freq_change`, `restart`, `channel_{1,2}_stop_restart`, `channel_{1,2}_restart_nrx2_glitch`, `channel_2_volume.gb` | two-sided per table |
| Double-speed tick grid on 1 MHz anchored at power-on (CPU CGB E): 2(P + 2) DS cycles, +1 from an odd power-on distance | `channel_{1,2}_align`, `channel_{1,2}_align_cpu`, `_duty`, `channel_1_freq_change_timing-*` | pinned on E; CPU CGB C via Derived instants |
| P2 duty write affects ticks strictly after it | `channel_{1,2}_duty_delay`; gambatte `ch1_duty0_to_duty3_pos3_*` | pinned |
| P3, P4 period write: start delay fixed at the trigger; later ticks take the period written up to the tick's cycle | `channel_{1,2}_freq_change`, `freq_change_timing-*` | pinned; double-speed window per revision with task 3 |
| P5 CPU CGB C PCM read of a changing channel 1, 2, 4 | `freq_change_timing-cgb0BC`; SameSuite README | one capture (the pulse rise); other forms oracle only |
| DIV write after a trigger delays the pulse grid one cycle | `channel_{1,2}_stop_div`, `channel_{1,2}_volume_div`, `channel_1_sweep` rounds 1 and 3, `channel_1_sweep_restart.gb` (CPU CGB E) | pinned on E for DIV writes 4 to 6 cycles after the trigger; mechanism open (task 3) |
| Noise LFSR polarity, taps, clear on trigger | Pan Docs; `channel_4_lfsr`, `lfsr15` | pinned |
| Noise N1-N7 | `channel_4_*` (CPU CGB E) | as in the noise table |
| Noise counter free across triggers on the DMG | die sheet 20 | die only; no DMG row can see it |

### Oracle-only and open behaviours

Reproduced from the oracle until the named evidence exists; each is a row to
add to the README's open-evidence table when this plan lands.

| Behaviour | Why it is open | What would settle it |
|---|---|---|
| Channels 1, 2, 4 on CPU CGB C: 43 SameSuite ROMs (11 pass, 32 fail on `cgb`) | the split is SameBoy 1.0.2's verdict, not a capture | the 43 ROMs on a CPU CGB C: each prints its own table |
| NRx2 writes on CPU CGB C ("twice"), DMG, MGB, SGB, AGB | only CPU CGB E's table exists; Pan Docs calls the DMG's "crazy" | `channel_1_volume` and `nrx2_glitch` on those units (DMG and MGB through an audio capture: they have no PCM12) |
| CPU CGB C PCM34 mask and the double-speed envelope PCM12 mask | no row, no unit test (plan's map) | a `channel_1_freq_change_timing-*`-style kernel on channel 4 and on an envelope step, read on a CPU CGB C |
| CPU CGB C sweep: forced negate, reload of 3; both NR10 in-flight glitch forms; the sweep lead on a DIV write | no row (task 7) | per-step tables around a sweep tick on CPU CGB C and E |
| Noise on DMG, CPU CGB C, AGB: the counter's phase against a trigger, the NR43 r-change cases, the DMG start delay | die structure only (DMG); tables only on CPU CGB E | the SameSuite channel 4 ROMs on CPU CGB C and AGB; for the DMG, an NR52 read after a trigger at each 512 kHz phase |
| Channel 4's restart hold (512 kHz synchroniser) and channel 1's | not measured | a channel 4 / channel 1 copy of `ch2_init_reset_env_counter_timing_*` |
| Why a DIV write moves the CGB pulse grid | the DMG die has no path from the divider to the APU clocks | DIV writes at every offset after a trigger on CPU CGB E (the rows only cover 4 to 6 cycles) |
| V2 and the NRx2 table on revisions other than E | `channel_{1,2}_nrx2_speed_change`, `channel_1_volume` are CPU CGB E | the ROMs on the other units |
| Power-on one increment before a fall | no row (Derived instants) | a `ch2_late_reset_nr52_*` rung one cycle earlier |
| The r = 1 case of N2 | one table, no mechanism | finer `channel_4_frequency_alignment.gb` rungs for r = 1 |
| A speed switch with the APU running | task 3 | (the 28 `speedchange*_ch2_nr52` rows may suffice once task 3 places the pause) |
| An NRx4 trigger in a tick's reload window keeps the tick's position step (a plain NRx4 write there steps it back) | oracle only; the `ch1_init_pos_*` rows retrigger there but read only the output level | an NR52 / PCM12 read of the position after such a retrigger, on any unit |
| CPU CGB E: a channel's first trigger after power-up takes the retrigger shift; after an NR52 power cycle it does not | oracle only (`ch2_init_pos_*` on CPU CGB E, `div_write_trigger*`) | the `ch2_init_pos_*` rows on a CPU CGB E |
| The DMG noise counter runs from power-up, not from the boot ROM's NR52 write | oracle only (die sheet 20 has the reset alone stopping it) | a noise trigger before any NR52 write on a DMG, read through the output |
| An NRx2 write leaves the rail latch set; over a railed volume an old period of 0 clocks as a non-zero one (CPU CGB E, AGB, DMG) | oracle only: register fuzz with all I/O writes | a `channel_1_volume`-style table started from a volume stopped at 0 or 15 |
| Channel 4's restart takes the next envelope clock (no hold) | oracle only: the `ch2_init_reset_env_counter_timing` rows rewritten to channel 4 agree with the oracle on DMG, CPU CGB E and AGB only without it | as the "restart hold" row above |

### Test-ROM families

| Family | Rows | Predicted by this specification | Not predicted, and why |
|---|---|---|---|
| gambatte sequencer rows (`late_div_write*`, `div_write_reset*`, `late_reset_nr52*`, `init_reset_length*`, `reset_length*`, `init_env*`, `init_reset_env*`) | 130 (ROM × model) | all: 126 from the rules, 4 with Q5 (`sequencer_rows.tsv`) | none |
| gambatte `ch1_duty*_pattern*`, `ch2_init_pos_*` | 76 | all: duty table and latch | none |
| gambatte `ch1_init_pos_*` | 16 | | need channel 1's boot hand-off state (period, position, countdown left by the boot beep) |
| gambatte `ch1_duty0_pos6_to_pos7*`, `ch1_duty0_to_duty3*`, `speedchange*_ch1_*` | 54 | | need task 3's tick placement at each speed and across a switch |
| gambatte `speedchange*_ch2_nr52*` | 28 | | need task 3's switch timing (the sequencer rules hold up to the switch) |
| gambatte `ch1_init_reset_sweep_counter_timing*` | 32 | the restart hold (V1's mechanism, with the longer cgb04c hold) | the overflow instant: task 7 |
| gambatte `ch3_reset_*` (wave reads and writes) | 34 | out of this plan (`wave.rs` unchanged) | |
| SameSuite `div_*` | 5 ROMs | all (sequencer) | none |
| SameSuite `channel_{1,2}` pulse timing (`align*`, `delay`, `duty*`, `freq_change*`, `restart`, `channel_{1,2}_stop_restart`) | 19 ROMs | single-speed tables (P1, P1′, P1″, P2, P3) | double-speed placement and the CPU CGB C / AGB variants: task 3 |
| SameSuite `channel_{1,2}` envelope (`volume*`, `nrx2_*`, `channel_{1,2}_restart_nrx2_glitch`) | 10 ROMs | CPU CGB E from the case table, V2 and the sequencer | the post-trigger DIV-write delay inside `channel_{1,2}_volume_div` (open) |
| SameSuite `channel_{1,2}_stop_div` | 2 ROMs | the length half | the DIV-write grid delay (open) |
| SameSuite `channel_1_sweep*` | 3 ROMs | | task 7 |
| SameSuite `channel_4_*` | 12 ROMs | `delay`, `lfsr`, `lfsr15`, `lfsr_restart*`, `lfsr_15_7`, `lfsr_7_15`, `channel_4_volume_div.gb`, `channel_4_frequency_alignment.gb` and `channel_4_equivalent_frequencies.gb` through N1 and N2, `channel_4_freq_change.gb` rows 0 and 2 | `channel_4_freq_change.gb` rows 1, 3-7 (N4: rows, no mechanism), the r = 1 parity of N2 (rows, no mechanism), `align` (task 3) |
| SameSuite `channel_{1,2,4}_extra_length_clocking-cgb0B` | 3 ROMs | fail on every modelled revision, as the oracle does: their tables are CPU CGB 0 / B | |
| SameSuite on CPU CGB C, AGB | the oracle's split | | oracle only (above) |
| blargg `dmg_sound`, `cgb_sound` | 24 singles | 01-03, 07, 08, 11 (the unchanged length and register code with Q1-Q3) | 04-06 (task 7); 09, 10, 12 out of plan (`wave.rs`) |

### Corrections to the plan above

- Evidence map, "Envelope armed on the rising edge, ticked on the next
  step": both are falling edges of the synchronised sequencer bit (Q4). The
  Design's "rising edge arms the envelopes" goes with it.
- Evidence map, "Power-on skip of the first DIV-APU event": nothing is
  skipped. Power-on with the bit low is an event of its own (Q1), and the
  rows the map cites follow from that.
- Design, "Noise: one free-running 14-bit divider": free-running on the DMG
  die; on CPU CGB E the low stages restart at the trigger.
- Design, "Sweep as a timed adder": the die's form is a shift counter
  running `step` 1 MHz cycles. Task 7 decides.
- Evidence map, "NR52 power-on grid re-anchor … pinned": the
  `late_reset_nr52_ds` rows are predicted by Q1 alone; no separate
  re-anchor is needed for them.

## Tasks

```xml
<plan goal="APU channels and sequencer derived from SameSuite, gambatte and blargg rows">
  <task id="1" model="opus" deps="none">
    <do>mutation census: for each mechanism in the table above, perturb it in a scratch copy and record the census rows and golden lines that move</do>
    <test>apu_pin_census.tsv lists every mechanism with its moved rows; a mechanism with none is marked unobserved</test>
    <done>the evidence map's gap column is confirmed or corrected by measurement</done>
    <why>decides what is evidence and what is oracle-only before anything is specified</why>
  </task>
  <task id="2" model="opus" deps="none">
    <do>add the APU observables to the oracle trace and write the register-write fuzzer</do>
    <test>apu_fuzz_matches_oracle: 100 seeded programs per model produce identical per-T-cycle sample and PCM hashes on the unmodified tree</test>
    <done>harness runs 20 000 programs per model in under ten minutes</done>
  </task>
  <analysis id="3" model="fable" deps="1">
    <do>derive the clock-tree model: place every align, duty_delay, pos6_to_pos7 and late_reset_nr52 rung on the T-cycle count and state the step grid at each speed and across a switch</do>
    <done>specification section with one bracket per constant; the granule lag and the 2 MHz phase bit both follow from it or the counter-rows are listed</done>
    <why>fable recommended: the hardest derivation here, it replaces the gambatte-derived grid and the SameBoy phase bit with one mechanism</why>
  </analysis>
  <task id="4" model="opus" deps="3">
    <do>implement the sequencer edge detector and power-on skip on the derived clock</do>
    <test>power_on_with_the_div_apu_bit_high_swallows_one_step, citing div_write_trigger_10 and ch2_late_reset_nr52 rungs</test>
    <done>differential clean on the sequencer observables (NR52 length bits) over the corpus</done>
  </task>
  <task id="5" model="opus" deps="3">
    <do>specify and implement the envelope unit from the volume_div rows and the channel_1_volume table</do>
    <test>envelope evidence table: each row is a ROM, a write instant and the volume hardware printed</test>
    <done>differential clean with pulse and noise still on the port</done>
  </task>
  <task id="6" model="opus" deps="3">
    <do>specify and implement the pulse divider, sample latch, trigger delay and frequency-write rules</do>
    <test>pulse evidence table over channel_1/2_align, duty_delay, freq_change_timing and ch1_duty0_pos6_to_pos7 rungs</test>
    <done>differential clean for channels 1 and 2 with the sweep still on the port</done>
  </task>
  <analysis id="7" model="fable" deps="6">
    <do>derive the sweep unit's timing from channel_1_sweep, sweep_restart rounds and ch1_init_reset_sweep_counter_timing; state which NR10-write cases the rows decide and which only the oracle decides</do>
    <done>specification with the busy timer's length per revision and speed, and the undecided cases listed</done>
    <why>fable recommended: nine coupled countdowns in the port, the least documented unit</why>
  </analysis>
  <task id="8" model="opus" deps="7">
    <do>implement the sweep unit</do>
    <test>sweep evidence table; plus the fuzzer restricted to NR10/NR13/NR14 writes around a sequencer step</test>
    <done>differential clean for channel 1</done>
  </task>
  <task id="9" model="opus" deps="3">
    <do>specify and implement the noise divider, LFSR and the NR43/NR44 write rules per revision</do>
    <test>noise evidence table over the channel_4 rows on CPU CGB E; oracle-only parameters asserted against recorded oracle traces and tagged</test>
    <done>differential clean for channel 4</done>
  </task>
  <task id="10" model="opus" deps="4,5,6,8,9">
    <do>PCM12/PCM34 read rules for CPU CGB C on the derived channels</do>
    <test>cgb_c_pcm_read_rows: the freq_change_timing-cgb0BC capture rows; the two unevidenced masks asserted against oracle traces and tagged</test>
    <done>differential clean with PCM observables on</done>
  </task>
  <task id="11" model="opus" deps="10">
    <do>v35 state translation for the APU and the STATE_VERSION bump</do>
    <test>apu_state_from_v35_runs_on: states saved by the oracle at 200 seeded instants in sound ROMs load and stay sample-identical for 30 frames</test>
    <done>savestate_migration passes with the new fixture added</done>
  </task>
  <task id="12" model="sonnet" deps="11">
    <do>flip the default, delete the ported modules and the switch, rewrite tests that quote upstream, update docs/hardware-state/apu.md</do>
    <test>the full gate; the provenance check finds no upstream identifier under src/apu</test>
    <done>gate green, census and golden identical</done>
  </task>
</plan>
```

12 steps: 2 fable (recommended), 9 opus, 1 sonnet. Critical path
1 → 3 → 6 → 7 → 8 → 10 → 11 → 12.

## Risks and size

- **Sample-exact identity is a hard target.** A model that is right on every
  row and wrong by one T-cycle somewhere unobserved fails the golden. The
  fuzzer exists to find that before the golden does.
- **The CPU CGB C channel behaviour has no hardware evidence at all.** The
  plan reproduces it and says so; it does not become derived until the 43
  ROMs are run on a CPU CGB C.
- **A port behaviour may be an artefact.** The inventory found the DMG
  delayed noise start reachable from one of its three cases only, and able to
  re-defer itself. The differential still requires the same output; the
  specification records it as observed, with the reason it is suspect.
- Size: **L**. About 1500 lines of ported code across four files, 1500 lines
  of tests to re-anchor.
