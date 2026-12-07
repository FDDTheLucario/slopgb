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
