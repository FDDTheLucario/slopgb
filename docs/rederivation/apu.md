# APU channels and frame sequencer: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes, for the granule grid**
(two mechanisms from gambatte `sound.cpp`); the rest is SameBoy `Core/apu.c`
(Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/apu/`.

## Status (2026-12-08): replaced

The clean-room module is merged on `rederive`; census identical, golden changed only on lines the user's decisions name. Round 5 (2026-12-10) closed the 12 CPU CGB C `oracle_irq_halt_stop` cases: PCM12's rise lag now runs through a retrigger, saved from STATE_VERSION 44 (landed on `rederive` as 5041b708, C; the gate passes outright, no oracle exemption).

Final pass (2026-12-11, [final-debias.md](final-debias.md)): the first mutation census of the APU (23 mutations). A sweep tick inside the restart's own calculation now writes the cleared latches' sum, as die sheets 12 and 13 give it (the "oracle only; the die gives 0" row of the NR10 table below is closed that way); the duty step-back, the sampler across a speed switch and the wave buffer clear cite the rows that pin them. Census identical, golden untouched, no oracle exemption, no stream change.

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
| NRx4 non-trigger duty step back | SameSuite `channel_1_freq_change_timing-{cgb0BC,cgbDE,A}` pin PCM12 at their instants | PCM12 pinned per revision; the duty-position step back that gives it is oracle only, a suspected port artefact (§Oracle-only and open behaviours) |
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

Tasks 3 and 7 were left to a later session of this role; they are
[Analysis: task 3](#analysis-task-3) and [Analysis: task 7](#analysis-task-7). Everything else the task list specifies (4, 5, 6, 9, 10) is below,
with the parts that depend on task 3's placement marked.

Row tables beside this file, in `apu/`:

| File | Holds |
|---|---|
| `gambatte_instants.tsv` | every gambatte `sound/` ROM and every `speedchange/` ROM that touches the APU, on each model its name carries (370 rows): the expected result from the name and every APU-register access, timed against the divider |
| `sequencer_rows.tsv` | the 130 sequencer-driven gambatte rows (length, power-on, DIV write, envelope start and restart hold), each predicted from this specification by applying its rules to the timed accesses |
| `gambatte_rows.tsv` | every gambatte sound row by family: kernel parameter, the edge each pair brackets, and its status under this specification |
| `same_suite_rows.tsv` | every SameSuite channel 1, 2, 4 and DIV-APU ROM: kernel, the hardware table it compares against, what the table shows, the subsection that covers it |
| `same_suite_oracle_verdicts.tsv` | the oracle's verdict on every SameSuite APU ROM on `cgbe`, `cgb`, `agb`, `dmg`, beside what the suite's README says hardware does |
| `clock_tree_rungs.tsv` | task 3: every `pos6_to_pos7`, `align`, `duty_delay`, `delay`, `late_reset_nr52` and `speedchange*_ch2_nr52` rung with its instants on the T count, its placement by the clock-tree model and the prediction |
| `model/` | tasks 3 and 7: `apu_model.py`, the clock tree, sequencer, pulse counters and sweep unit as a program that reads an oracle trace and predicts PCM12 and NR52 per machine cycle; `oracle_trace.py` (runs the oracle), `probe_rom.py` (probe ROM builder), `random_sweep.py` (random programs around a sweep clock) |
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

**A DIV write does not move the pulse grid.** An earlier reading here had
the first tick at Δ = P + 3 in every SameSuite kernel that writes DIV after a
trigger. It came from timing `ld [rDIV], a` as a 4-cycle instruction; the
ROMs carry the 3-cycle `ldh` (`E0 04`, no `EA 04 FF` in any of them), the
write is 3 cycles after the trigger, and the tick is at P + 2 as everywhere
else. The oracle agrees: a DIV write 3 to 32 cycles after a trigger leaves
every tick where it was ([Analysis: task 3](#analysis-task-3)).

CGB revisions (no die): CPU CGB E's 1 MHz phase restarts at the power-on
write (`channel_1_align_cpu` moves the power-off and reads the same); CPU CGB
C's two captures agree only if its 1 MHz phase restarts at the power-off write
and runs while the APU is off, one 2 MHz cycle ahead of CPU CGB E. Both are
from Derived instants, "The step grid"; the CPU CGB C anchor is one-sided (no
CPU CGB C capture moves the power-off inside one kernel).

**Task 3** is [below](#analysis-task-3): the grid at each speed and across
a switch, the pause lengths, the sequencer through a pause, and every rung
placed in `apu/clock_tree_rungs.tsv`.

### Analysis: task 3

Specification role (Fable), 2026-12-07. Read: the evidence the plan lists and
the oracle as a black box, on the stock ROMs and on small probe ROMs written
for this analysis (a few `ldh` writes, `stop`, `nop` sleds; the oracle's
behaviour on them is not hardware evidence and is marked "oracle" below).
Every rung is placed in [`apu/clock_tree_rungs.tsv`](apu/clock_tree_rungs.tsv)
(100 rows, each with its prediction).

**Instants.** T is the oracle's T-cycle count; an access "at T" is one whose
machine cycle ends at T (`obs_trace --dump`: each S record carries the count
after its instruction and is followed by that instruction's M records). The
`/T` values in `gambatte_instants.tsv` are the *next* S record's, one
instruction late; this section's table was re-timed. **R** is real time in
dots (master-clock periods), defined below; all APU statements are in R.

#### The mechanism

One master-clock count. Everything the plan calls the granule grid, the lag,
the re-anchor and the 2 MHz phase bit is the value of one number: the dots
elapsed since the NR52 write that released the APU's dividers.

1. **The APU keeps real time; the CPU does not.** Channels, sequencer
   sampler and noise run on dividers of the master clock (die sheets 1, 9,
   15, 20). A speed switch pauses the CPU for a real interval during which
   the APU runs on: **65548 dots entering double speed, 131077 leaving**,
   from the machine-cycle end before the `stop` opcode's fetch to the end of
   the `stop` step. 65548 is a multiple of 4 and 131077 one more than one:
   each leave moves the CPU's machine-cycle ends one dot earlier against
   every APU clock, an enter does not move them. The same slip is
   derived for the PPU from other rows (`line-start-timeline.md`, "Grid
   phases after a speed switch": a round trip moves the single-speed grid by
   −1 dot), so the APU and PPU share the real clock. The oracle's T count is
   not R: with the LCD on a pause adds 65548 / 131078 to T, with it off
   65546 / 131081, and the APU advances 65548 / 131077 either way (oracle).
2. **Power-on starts the dividers.** The NR52 write that sets bit 7 releases
   the reset; the 2 MHz clock's edges are then every 2 dots and the 1 MHz
   clock's every 4, the first 1 MHz edge **3 dots after the end of a
   single-speed write's machine cycle and 4 dots after a double-speed
   one's** (CPU CGB E, AGB). All three pulse/noise clock chains share this
   grid (the die's separate dividers are released by the same net on the same
   edge). Nothing later moves it: not a DIV write, not a trigger, not a speed
   switch.
3. **CPU CGB C.** The 1 MHz phase is taken from the power-*off* write, and
   the pulse counters run on its other half: their edges are 1 dot after a
   single-speed power-off's machine cycle and 2 after a double-speed one's,
   every 4 (the grid of item 2 anchored at power-off, 2 dots early; the
   sweep unit keeps the un-shifted grid). The 2 MHz sampler of the sequencer
   (item 6) restarts at power-on as on E. A clock that never restarts is
   excluded by rows (below); power-off against power-on anchoring is not.
4. **Trigger.** An NRx4 write with bit 7 is captured by the first 1 MHz edge
   at least 3 dots after its machine cycle's end (1 dot on CPU CGB C). From
   off, tick k is `capture + 4 + 4kP`; a retrigger of a running channel
   keeps the position, takes the ticks at or before the write's end, drops
   the old count and ticks at `capture + 4P`.
5. **Accesses against ticks.** A read at R sees every tick at or before R; a
   write at R is seen by ticks after R. On CPU CGB C PCM12 shows a *rising*
   pulse output 4 dots late (falls are not delayed). An NRx3 write is the
   period a tick reloads when it lands up to 1 dot after the tick (3 on CPU
   CGB C).
6. **Sequencer.** The divider bit (D bit 12, or 13 in double speed) is
   sampled on the 2 MHz grid of item 2: a fall that FF04 shows at the
   machine-cycle end F is an event at the first 2 MHz edge at or after
   F − 3 in single speed, at or after F in double speed. The sequencer rows
   and probes only need the single-speed lead to be 1 to 4 dots (the event
   is seen at F on every grid offset); 3 is what the sweep unit's ordering
   needs ([Analysis: task 7](#analysis-task-7), W1). **The sequencer runs
   through a pause**: the
   divider counts on at the old speed (65544 counts entering, 262152
   leaving, 8 and 16 falls of the old bit), is cleared when the pause ends,
   and that clear is an event when the bit is set, as a DIV write is (Q2).
   FF04 restarts from 0 at the end of the `stop` step.
7. **Noise.** With r = 0 the noise clock is on the 1 MHz edges of item 2;
   with r ≥ 1 on a 512 kHz phase of the same grid (CPU CGB E, AGB).

#### The step grid

`o` = (first 1 MHz edge after a machine-cycle end) − (that end), 1 to 4 dots.

| CPU state | Machine-cycle ends | o | Consequence |
|---|---|---|---|
| Single speed, powered on in single speed | every 4 dots | 3 on every cycle | one 1 MHz edge per machine cycle, 1 dot before its end: every APU delay is a whole number of cycles (tick k seen by the read at `trig + 4(kP + 2)`, the edge itself 1 dot earlier) |
| Double speed, powered on in double speed | every 2 dots | 4, 2 alternating | a trigger an even number of cycles after power-on is captured 4 dots on, an odd number 6 dots on: `channel_{1,2}_align` |
| Double speed after an enter (grid from single speed) | every 2 dots | 3, 1 alternating | 2 MHz edges fall mid-cycle: a sequencer event shows one cycle after the divider's fall |
| After each leave | the old ends, 1 dot earlier against the grid | o grows by 1 (mod 4) per leave | four round trips bring the CPU back; after an odd number of leaves the 2 MHz edges are on cycle ends in single speed |

The plan's four ported pieces in these terms: the *granule lag* is `o mod 2`
(whether a machine cycle ends on a 2 MHz edge); the *2 MHz phase bit* is
`(o − 1) div 2` (which 2 MHz edge is the 1 MHz edge); the *power-on
re-anchor a dot short in single speed* is the 3-against-4 of item 2; the
*DIV-APU edge deferred to a step boundary in double speed* is item 6's
sampling. None needs state of its own.

#### Constants and their brackets

Hardware brackets are from the 44 cgb04c `*pos6_to_pos7*` rows (each pair a
retrigger one machine cycle apart, silent then audible), fitted with every
access placed at its machine-cycle end and the other constants at the
oracle's values; half-dot steps.

| # | Constant | Oracle | Hardware bracket | Fails just below | Fails just above | Status |
|---|---|---|---|---|---|---|
| K1 | Enter pause, real dots | 65548 | (65547.5, 65548.5) | `speedchange{2,3}_ch1_…_timing{,_nop}_2` | `speedchange{4,5}_ch1_…_timing{,_nop}_1` | two-sided |
| K2 | Leave pause, real dots | 131077 | (131076.5, 131077.5) | the same `_2` rows | the same `_1` rows | two-sided; only K1 + K2 is free of the access-placement convention (196625 ± 0.5) |
| K3 | First 1 MHz edge after a single-speed anchor write (C: power-off) | Woff + 1 | (0.5, 1.5) | `ch1_duty0_pos6_to_pos7_timing_2` | `speedchange2_ch1_…_nop_2`, `speedchange3_ch1_…_2` | two-sided on C |
| K4 | The same, double-speed anchor write | Woff + 2 | (1, 2.5) | `speedchange2_ch1_…_ds_1`, `speedchange2_nop_…_ds_1` | `ch1_duty0_pos6_to_pos7_timing_ds_{2,4,6}` | two-sided on C; K4 − K3 is in [0.5, 1.5] for every fit, so the 1-dot speed difference is evidence |
| K5 | Capture threshold (C), dots after the write | 1 | single speed: (−3, 1]; double speed: (0, 1.5) | `ch1_…_timing_ds_{1,3}` | `speedchange_ch1_nr4init_…_2`; single speed `ch1_…_timing_2` | two-sided in double speed |
| K6 | K3, K4 on CPU CGB E / AGB | W0 + 3, W0 + 4 | K4: (2, 4] from `channel_{1,2}_align` (first `$08` at trig + 28 for even, trig + 30 for odd distances); K3 only as (0, 4] (`channel_{1,2}_delay`) | | | K3 = 3 and K4 = 4 exactly: oracle only (slip probes: a grid from a single-speed power-on stops being seen in its cycle after the second leave, one from double speed after the first). Settled by the `speedchange*_ch1_*` kernels read through PCM12 on a CPU CGB E |
| K7 | Capture threshold (E, AGB) | 3 | (2, 4] in double speed (`channel_{1,2}_align`: an edge 2 dots after the write is not taken, one 4 dots after is) | | | 3 against 4: oracle only (probe: triggers after 0 to 3 leaves) |
| K8 | First tick after capture | 4(P + 1) from off, 4P running | `channel_{1,2}_delay`, `channel_{1,2}_restart` (CPU CGB E); `ch1_duty0_pos6_to_pos7_timing_{1,2}` (dmg08, cgb04c: tick 7 in (trig + 1796, trig + 1800]) | | | two-sided per table |
| K9 | Sequencer sample | first 2 MHz edge ≥ F − 3 (single; any lead of 1 to 4 fits the sequencer rows), ≥ F (double) | after an enter with the APU on, `speedchange_ch2_nr52_1{a,b}`: read at T 94240 `$F2`, 94242 `$F0`, the divider's fall at 94240; powered on in double speed, `ch2_late_div_write_nr52_ds_1{a,b}`: `$F2` one cycle before the fall, `$F0` at it | | | two-sided given FF04's restart at the pause's end (the timer's behaviour, not derived here) |
| K10 | Divider counts through a pause | 65544 entering; 262152 leaving | [65544, 65548); [262152, 262156) | `speedchange_ch2_nr52_1{a,b}` (`stop` with D = `$0FF4`: 8 events, expiry at the 3rd fall after) | `_2{a,b}` (`$0FF8`: a 9th event, expiry at the 2nd); `_ds_1` / `_ds_2` (`$1FF4` / `$1FF8`) for the leave | two-sided; all 28 `speedchange*_ch2_nr52*` rows predicted |
| K11 | NRx3 write against a tick | caught up to 1 dot after (E, AGB), 3 (C) | single speed: a write in the tick's cycle is caught, the next is not (P3) | | | the dot value: oracle only (probe: writes on grids slipped by 0 to 3 leaves) |

P4 (the NRx4 write race) under this placement: on the double-speed-anchored
grid the tick is on a cycle end; the reload takes an NRx4 write up to 2 dots
after it on CPU CGB E, 3 on C, 1 on the AGB, and with those three numbers the
model reproduces the oracle on every machine cycle of the three
`channel_1_freq_change_timing-*` ROMs on all three models. Whether NRx4's
window differs from NRx3's off those kernels was not run: task 6.

#### What the rows decide

- **Pause lengths (K1, K2)** and with them the previous "+1.5..2.5 entering,
  −0.5..1.5 leaving": the same brackets, now against stated instants.
- **The sequencer through a pause (K10).** Previously open ("where in the
  pause the divider restarts and which bit the sampler watches when"): the
  old bit until the end, the clear an event, the new bit after. NR21 in the
  five kernel generations (`$3A`, `$36`/`$32`, `$2E`, `$26`, `$22`) drops by
  4 per enter and 8 per leave: 4 and 8 length clocks per pause.
- **CPU CGB C's clock is anchored by an NR52 write.** A 1 MHz clock that
  never restarts (one phase from boot, any thresholds) fits none of the
  half-dot grid over the 44 rows. Power-off against power-on anchoring is
  *not* separated: the rows keep power-off → power-on at 20 dots in single
  speed and 10 in double, so "power-on, with the double-speed grid 1 dot
  *earlier*" fits them equally (176 fits each). The two then differ on
  `channel_1_freq_change_timing-cgb0BC`'s second row (power-off → power-on
  8 dots): power-off anchoring gives CPU CGB C the reload window of E plus
  one dot and a read delay of 4 dots at both speeds; power-on anchoring
  needs a window and a read delay each one double-speed cycle longer than in
  single speed. The specification keeps power-off (the oracle's, and the
  simpler); `channel_1_align_cpu` run on a CPU CGB C settles it.
- **Noise alignment is power-on relative (N7).** `channel_4_align`'s 64
  subtests differ in length by one double-speed cycle each, so their
  absolute phase alternates while its rows depend only on the power-on →
  trigger parity.
- **A DIV write does not move the pulse grid** (correction below).

#### Checked against the oracle

The model above, written out as a program and run over oracle traces,
predicts PCM12 (pulse output high or low) or NR52 (channel 2's length) on
every machine cycle of the runs below. The program kept beside this file,
[`apu/model/apu_model.py`](apu/model/apu_model.py) (`<rom> <model> <frames>`;
it drives `~/.cache/slopgb-oracle/obs_trace`), is the final form and
repeats the SameSuite and gambatte lines of the table:

| Runs | Models | Result |
|---|---|---|
| `channel_{1,2}_align`, `channel_{1,2}_align_cpu`, `channel_{1,2}_duty_delay`, `channel_1_delay`, `channel_1_duty`, `channel_1_freq_change`, `channel_1_restart` | cgbe | identical |
| `channel_1_freq_change_timing-{cgbDE,cgb0BC,A}` | cgbe, cgb, agb (nine runs) | identical |
| all 54 gambatte `sound/ch2_*` ROMs (NR52 bit 1) | cgb, dmg | identical |
| the 28 `speedchange*_ch2_nr52*` ROMs (NR52 bit 1) | cgb | identical |
| probes: a channel running through up to 4 round trips, LCD on and off, power-on in either speed; triggers and retriggers after 0 to 3 round trips | cgbe, agb, cgb | identical |
| random programs: 25 of power cycles, triggers from off and switches on each of cgbe, agb, cgb; 34 with retriggers, NRx3 writes and LCD off on cgbe; 9 on agb | as listed | identical |
| random programs with retriggers on cgb | cgb | 10 of 12 differ, in PCM12 reads only around duty and period writes: CPU CGB C's read glitch (task 10), not the grid |

#### Still open

| Item | State | What settles it |
|---|---|---|
| K6, K7, K11 dot values on E / AGB | oracle only; the captures bracket them to a machine cycle | the `speedchange*_ch1_*` and `channel_1_freq_change_timing` kernels behind 0 to 3 leaves on a CPU CGB E, read through PCM12 |
| CPU CGB C anchor: power-off or power-on | parsimony, above | `channel_1_align_cpu` on a CPU CGB C |
| CPU CGB C with an odd number of dots between power-off and power-on (a leave between them) | not probed: the 1 MHz edges then lie off the 2 MHz grid of item 6 | the differential fuzzer (task 2) decides what the oracle does; no capture |
| CPU CGB C noise with r ≥ 1 | differs from E in one of eight probe phases | task 9, oracle only |
| DMG | no double speed: K3 and K7 are unobservable below a machine cycle; the model with E's values predicts every dmg08 row | nothing needed |
| The T count with the LCD off (65546 / 131081) | the CPU and PPU's bookkeeping, [interrupts-halt-stop](interrupts-halt-stop.md) | the APU must be driven by R, not by T |
| A half-dot reading (edges 2.5 dots after a single-speed write, 4 after a double-speed one) | fits everything the integer reading fits | not separable through machine-cycle-aligned accesses |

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
| P1‴ | First tick, double speed (CPU CGB E) | 2(P + 2) DS cycles when the trigger is an even number of DS cycles after power-on, one more when odd: the 1 MHz grid is anchored at power-on | `channel_{1,2}_align` (power-on → trigger 19: 7; 20, 22: 6), `channel_{1,2}_align_cpu` (power-on and trigger moved together: unchanged), `_duty`, `channel_1_freq_change_timing-*` | two-sided; CPU CGB C one 2 MHz cycle sooner and the AGB as CPU CGB E (Derived instants, "The step grid"); placed on the dot count in [Analysis: task 3](#analysis-task-3) (K6, K7; C: K3 to K5) |
| P2 | Duty write | used from the first tick strictly after the write; a write in a tick's own cycle is too late for it | `channel_{1,2}_duty_delay`; gambatte `ch1_duty0_to_duty3_pos3_*` | two-sided |
| P3 | Period write | the start delay is fixed at the trigger (writes at Δ 2-5 do not move the first tick); later, the tick's reload takes the period written up to and including the tick's own cycle (single speed, all revisions) | `channel_{1,2}_freq_change`, `freq_change_timing-*` single-speed rows | two-sided |
| P4 | Period write against a tick, double speed | per revision; the three tables fit two readings: one tick instant for all revisions with the reload open through the tick's DS cycle (AGB, CPU CGB C) or one cycle longer (CPU CGB E); or CPU CGB C's tick one 2 MHz cycle earlier with a two-cycle window on C and E and one on the AGB (Derived instants, "The frequency-high write race"). The gambatte cgb04c double-speed rows choose the second | `freq_change_timing-cgbDE` (`00 00 00 0F 0F 0F 0F FF`), `-cgb0BC` (`00 00 0F 0F 0F 0F 0F 0F`), `-A` (`00 00 0F 0F 0F 0F 0F FF`) | two-sided per capture; the second, under power-off anchoring, with the windows in dots in [Analysis: task 3](#analysis-task-3) |
| P5 | CPU CGB C PCM12 read of a rising tick | returns 0 (in single speed: in the tick's cycle; in double speed: for two 2 MHz cycles under the second reading of P4) | `-cgb0BC` | one capture |

The die's form of P3 and P4: the tick reloads the counter while the tick
flip-flop is set, so a register write that lands inside that pulse is what
gets loaded; how long the pulse lasts against a double-speed machine cycle is
the per-revision quantity.

The 44 cgb04c `*pos6_to_pos7*` rows, the double-speed SameSuite tables
(`align*`, `duty`, the second row of each `channel_1_freq_change_timing-*`)
and the CPU CGB C and AGB variants are placed in
[Analysis: task 3](#analysis-task-3). Rows that need the boot hand-off state of channel
1 (it is still running from the boot beep): `ch1_init_pos_*`. `ch2_init_pos_*`
are predicted: channel 2 was never triggered and outputs its cleared latch.

### Sweep (channel 1)

Task 7 is [Analysis: task 7](#analysis-task-7), after this list of what the
earlier session collected:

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

### Analysis: task 7

Specification role (Fable), 2026-12-07. Read: die sheets 12 and 13 (the sweep
adder, timer, shift counter and their control gates, cited by net name), Pan
Docs, the three SameSuite sweep sources and tables, the gambatte
`ch1_init_reset_sweep_counter_timing*` sources, blargg's case texts, and the
oracle as a black box on those ROMs and on probe ROMs. Instants are in the
real dots and grid of [Analysis: task 3](#analysis-task-3). The mechanism is
written out as a program in [`apu/model/apu_model.py`](apu/model/apu_model.py)
(run against the oracle, below).

#### Mechanism (die sheets 12, 13)

There is no busy timer and no shadow register as separate things. The unit is
four pieces, and every timing below is one of their clocks.

1. **The frequency register is the adder's accumulator.** NR13 / NR14 hold
   it; a CPU write sets it, and the *write-back* clocks the adder's sum into
   it (`CH1_FREQ_UPD`).
2. **Sweep timer.** A 3-bit counter loaded with NR10's pace by the restart
   and by each sweep tick, clocked when sequencer stage 1 falls (E = 0, 4).
   Its end, sampled on the 2 MHz clock, is the **sweep tick** (`BEXA`), a
   one-edge pulse; the sample is held off while NR10's pace reads 0, live. A
   pace of 0 loads the counter *at* its end, and an unloaded counter wraps
   after 8 clocks: this is "the timer treats 0 as 8", and it is why a timer
   loaded with pace 0 ticks as soon as a non-zero pace is written.
3. **Shift register and shift counter.** The restart and the sweep tick copy
   the frequency register into an 11-bit shift register (the "private copy")
   and load a 3-bit counter with NR10's step. The counter then shifts the
   copy once per 1 MHz cycle, `step` times; the shift clock is gated off
   while NR10's step reads 0, live (`NO_SWEEP`).
4. **Latches and adder.** When the counter ends, a flip-flop on the 2 MHz
   clock raises the latch strobe (`ADAD`): the **calculation instant**. It
   captures A = the frequency register and B = the shifted copy, inverted if
   NR10's direction bit is set. The adder is combinational from there:
   `sum = A + B + direction`, the carry-in being NR10's *live* direction bit;
   **overflow** = direction bit clear (live) and carry out. The restart
   clears both latches.

What follows from the structure, before any row:

- A sweep tick does two things at once: the write-back (when the step is not
  0, the channel is on and there is no overflow) and the start of the next
  calculation from the value just written. The "second overflow check" is
  that calculation's instant, `step` 1 MHz cycles later.
- Overflow acts whenever it becomes true: at a calculation instant, or when
  NR10's direction bit is cleared after a subtracting calculation (the
  latched B is then an inverted value and the sum carries). Pan Docs'
  "clearing the negate bit disables the channel" is this gate (`ATYS`).
- A calculation started with step 0 has no shifts and latches one sample
  later; a restart with step 0 starts none (the counter is already at its
  end and nothing raises the strobe again).
- Writing step 0 while a calculation is shifting stops the shift clock: the
  strobe never comes and nothing is checked.
- The step is the counter's as loaded at the tick: rewriting NR10's step
  mid-calculation changes neither the instant nor the shift count.

#### Timing

F is the machine-cycle end at which FF04 shows the sweep clock's fall. "Seen
at" is the first NR52 or PCM12 read that shows the effect.

| # | Quantity | Value | Rows | Status |
|---|---|---|---|---|
| W1 | Sweep tick | the sequencer event: the first 2 MHz edge at or after F − 3 in single speed, at or after F in double speed; a DIV write that clears a set bit ticks the same way from its own cycle end | sequencer rows of task 3 | the 3 (against task 3's bracket of 1 to 4): oracle only, fixed by a tick and a calculation instant 2 dots apart (probe) |
| W2 | Calculation instant after a tick | the first opposite-phase 1 MHz edge (2 dots off the tick grid) after the tick, plus 4·step dots: seen at F + 4(step + 1) in single speed, all models | step 7: `channel_1_sweep_restart.gb` rounds 8, 9 (`$F1` through tick + 7, `$F0` from tick + 8), `channel_1_sweep.gb` round 3 (CPU CGB E). Step 0: `channel_1_sweep_restart_2.gb` row 0 (`$F1` at the tick's cycle, `$F0` one later, CPU CGB E); `ch1_init_reset_sweep_counter_timing_nr52_{1,2}` (dmg08), `_{3,4}` (cgb04c): `$F1` then `$F0` one cycle apart | two-sided at steps 0 and 7; steps 1 to 6 from the die's counter, confirmed by the oracle on dmg, cgb, cgbe, agb |
| W3 | The same in double speed | 4·step + 2 dots after a tick on a 1 MHz edge, 4·step + 4 after one between (CPU CGB E, AGB) | none | oracle only |
| W4 | Calculation instant after a trigger (step ≠ 0) | the pulse start of task 3 (capture edge, + 4 from off) + 2 + 4·step: seen 12 + 4·step dots after a trigger from off, 8 + 4·step after a retrigger | retrigger, step 7: `channel_1_sweep_restart.gb` round 6 (`$F0` from 9 cycles after the retrigger). From off: blargg 04 and 06 only as "disables" | two-sided for the retrigger at step 7; else oracle |
| W5 | Restart hold on the timer | a sweep clock is lost when its tick falls between the end of the trigger write's machine cycle and 2 dots (DMG) or 6 dots (CGB) after the trigger's capture edge: the trigger write ending 4 dots before F on the DMG, 4 or 8 on the CGB | dmg08 and cgb04c: `ch1_init_reset_sweep_counter_timing_{1..12}` (4 not 8; 8 not 12). CPU CGB E: `channel_1_sweep_restart_2.gb` (a retrigger 3 cycles before the tick is ticked and dies, 2 or 1 before is held) | two-sided on dmg08, cgb04c, CPU CGB E; AGB oracle only. The envelope's hold (V1) is 4 dots shorter on the CGB: same gate on the die, so the difference is a CGB datum |
| W6 | Write-back against the pulse counter | a register write at the tick: a pulse tick inside its reload window (K11) reloads the new period | `channel_1_sweep.gb` round 2 (the first long step starts at the tick) | pinned on E |

#### NR10 writes: what decides each case

| Case | Behaviour | Decided by |
|---|---|---|
| NR10 = 0 one cycle after a tick, step-7 calculation in flight | no check, channel stays on | rows: `channel_1_sweep_restart.gb` rounds 3, 7; the die's `NO_SWEEP` gate |
| Step 7 → 1 one cycle after a tick | check at the original instant with 7 shifts | rows: rounds 4, 8; the die's counter load |
| NR10 rewritten with the same value | nothing | rows: rounds 5, 9 |
| Direction bit cleared after a subtracting calculation, step ≠ 0 | channel off at once | rows: blargg 05 ("Exiting negate mode after calculation disables channel"); the die's overflow gate |
| Pace 0: no ticks; timer period 8 | | rows: blargg 05 ("Timer treats period 0 as 8"); the die's wrap |
| Pace 0 → non-zero with the timer at its end (loaded with pace 0, no sweep clock since) | a tick at the next 2 MHz edge: write-back, then a calculation | die (item 2) and Pan Docs ("reloaded as soon as it's set to something else"); oracle agrees; no row |
| Direction bit set between a calculation and the write-back | the sum written is one higher (the live carry-in) | die (item 4); oracle agrees; no row |
| Step 0 at the trigger, then a step and a tick | the write-back writes 0 (latches cleared by the restart, no calculation since) | die; oracle agrees; no row |
| A tick while the trigger's own calculation is still shifting | frequency ← copy >> step (as if A were 0 and the shifts done) | **oracle only**; the die gives 0 (both latches clear) |
| A stalled calculation (step written 0) when a non-zero step is written again | completes at the next 2 MHz edge with the original shift count | **oracle only** |
| Direction bit cleared after a subtracting calculation with step 0 | channel off | **oracle only**; the die's adder gives no carry (A + NOT A) |
| Several NR10 writes of a new pace or direction between a trigger and the next sweep clock; two retriggers 15 and 6 cycles before a sweep clock | 4 of 110 random single-speed programs differ from the model (`apu/model/random_sweep.py cgbe trig,nr10,nr13 0 110`: seeds 40, 47, 67, 71) | **oracle only, not characterised** |
| CPU CGB C: forced direction, reload of 3 (the plan's evidence map) | not found as separate rules: the model with W5's CGB hold reproduces the oracle on the gambatte cgb04c rows and on 10 random programs but for PCM12 reads | the CPU CGB C sweep in double speed differs from E by 4 dots in one of two phases (probe); **oracle only** |

The plan's "sweep lead on a DIV write" is W1: a DIV write's event is placed
like a natural fall, and the calculation follows at W2's distance. No row; in
the oracle the check is seen 4(step + 1) dots after the write's cycle end.

#### Checked against the oracle

`apu/model/apu_model.py <rom> <model> <frames>` compares the pulse output
(high or low) and NR52 bits 0-1 on every machine cycle after the first
power-off.

| Runs | Models | Result |
|---|---|---|
| `channel_1_sweep`, `channel_1_sweep_restart`, `channel_1_sweep_restart_2`, 150 frames each (2.6 million cycles) | cgbe | identical |
| the 16 `ch1_init_reset_sweep_counter_timing*` ROMs | dmg (NR52), cgb | identical |
| blargg `dmg_sound` 04, 05, 06, first 160 frames (NR52) | dmg | identical |
| `div_write_trigger`, `div_write_trigger_10`, `channel_1_stop_div` | cgbe | identical |
| probes: overflow after a tick for steps 0 to 7 (also in double speed on cgbe, agb); a sweep clock made by a DIV write, steps 0, 3, 7 | dmg, cgb, cgbe, agb | identical |
| random programs around a sweep clock (retriggers, NR10 and NR13 writes), single speed | cgbe: 106 of 110; agb, dmg, cgb: 29 of 30 (the one a CPU CGB C PCM12 read) | the four cgbe cases are the row above |
| the same in double speed | cgbe, agb: 24 of 24 | identical |

#### Open

- Steps 1 to 6 of W2, W3, W4 from off, and every "oracle only" row above:
  a `channel_1_sweep_restart`-style kernel per case on a CPU CGB E, reading
  NR52 at tick + 0..15.
- The two die-against-oracle differences (a tick during the trigger's
  calculation; direction cleared at step 0) are where a capture would show
  whether the oracle is an artefact of its port.
- CPU CGB D fails `channel_1_sweep_restart_2` on hardware (SameSuite
  README): its hold differs from E's; no table.
- The first trigger after power-on with step 0: on the die the latch strobe
  has not fired since the reset, so one calculation could follow; the oracle
  does none. Not probed further.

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
| N7 | Double speed | the noise timing has 1 MHz resolution against power-on | `channel_4_align.gb` (first `$F0` at 30 / 31 DS cycles for even / odd power-on → trigger) | one ROM; power-on relative: its subtests alternate in absolute phase and its rows do not ([Analysis: task 3](#analysis-task-3)) |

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

### Implementation of tasks 3 and 7

Implementation role, 2026-12-08 (`apu/clock.rs`, `apu/sweep.rs`). Built from
[Analysis: task 3](#analysis-task-3) and [Analysis: task 7](#analysis-task-7)
and checked against the oracle on probe ROMs (channels running through 0 to
4 switches from a power-on in either speed, envelopes and lengths through
switches, a leave at every divider phase of a `$4000` period, the
random-sweep programs of `apu/model/random_sweep.py`). Where the oracle
departs from the analysis, the oracle is reproduced and the row says so.

- **One count.** `ChannelUnits::clock` is real time in dots; a machine cycle
  adds its dots, a switch's pause its real length (`ENTER_EXTRA_DOTS` +2 in
  the pause's first double-speed cycle, `LEAVE_EXTRA_DOTS` -1 in the first
  cycle after the leave: K1, K2 fix the totals; where the dots fall is
  oracle only). `grid2` (the 2 MHz grid, anchored at power-on: first edge 3
  dots after a single-speed write's cycle end, 4 after a double-speed one's)
  and `grid1` (the pulse 1 MHz grid; CPU CGB C: anchored at power-off) are
  instants on it. The channels and the mixer have run the dots up to the
  last 2 MHz edge the clock has reached; the edge acts before the mixer's
  sample of its dot. That one rule is the granule lag (`o mod 2`), the
  re-anchor "a dot short" and the 2 MHz phase bit. A power-on that moves the
  grid moves the run point with it: one dot is sampled twice, or skipped
  (oracle only, from the raw audio; no row).
- **Sequencer sampler** (K9): on the grid's edges in the machine cycle, the
  divider bit seen from 3 dots before the cycle end in single speed and at
  it in double speed; an event acts from the start of the machine cycle its
  edge falls in (the oracle's raw audio places an envelope step there). A
  DIV write is a fall at its cycle end (Q2).
- **K10 is not the oracle's.** Inside a pause the oracle's sequencer follows
  the CPU's divider (reset by the STOP, then counting at the new speed), not
  a divider running on at the old speed: the in-pause envelope steps of a
  channel running through a switch fall where the reset divider puts them.
  The counts agree with K10 on the 28 `speedchange*_ch2_nr52` rows. At a
  leave the oracle adds no event for the reset, and the move of the sampled
  bit from 13 to 12 at the operand read is no edge (the sampler re-reads the
  previous divider value with the new bit); bit 12 falling in the operand
  read is an event (`speedchange_ch2_nr52_ds_2{a,b}`). Oracle only.
- **Sweep**: the four die pieces of task 7 (`Sweep`), instants as in W1-W6,
  hold 2 dots (DMG) / 6 (CGB) after the capture edge (W5). CPU CGB C: an NR10
  write while a calculation runs latches the adder at once (oracle only:
  same-suite `channel_1_sweep_restart.gb` round 3 on `cgb` dies at the
  write). The model and this code agree on every random-sweep program that
  was run; the four uncharacterised cases of task 7 (`rs006`-style: a pace
  written over a timer at its end inside the restart's calculation) still
  differ from the oracle.
- **CPU CGB C noise**: PCM34 hides a rising noise output for the read's
  machine cycle (two 2 MHz cycles in single speed, one in double), as PCM12
  hides a pulse's rise; with it the first-count tables match the oracle in
  single speed. An NR43 write clocks the LFSR once when r is 0 or the
  selected counter bit is high (`channel_4_lfsr_15_7` on `cgb`). Both oracle
  only. The three `Model::Cgb` golden lines this left (`channel_4_align`,
  `channel_4_freq_change`, `channel_4_lfsr_7_15`) are closed by
  [round 3](#implementation-round-3).
- **Open after this session** (superseded by
  [round 3](#implementation-round-3)). The three `Model::Cgb` golden lines above
  (CPU CGB C noise). An APU-only register fuzz (300 random writes to
  FF10-FF26 and FF04, 24 seeds, `cgb`, `cgbe`, `dmg`, `agb`) still differs
  from the oracle in 10 seeds: an NR43 write changing r on a running noise
  channel (all revisions; N4 has no mechanism), the uncharacterised sweep
  cases above, and DMG-only audio differences not isolated. The given
  `tests/oracle.rs` cases all agree.
- **NRx2 rail latch** (task item): set by an arming that finds the volume at
  its direction's rail, not by the step that reaches it (oracle only;
  probe: an increasing period-1 envelope at 15, NRx2 = `$08` twice before
  the next arming ends at volume 0, after it at 15, on `cgbe`, `cgb` and
  through the raw audio on `dmg`).

### Implementation round 3

Implementation role, 2026-12-08. Every rule below is **oracle only** (no
row): probe ROMs built with `apu/model/probe_rom.py`, run on this tree and
the oracle and compared per machine cycle (PCM12 / PCM34) or, on the DMG,
per frame (the raw-audio hash). The tools are in `apu/model/round3/`:
`seq.py` (writes at chosen machine cycles, first differing cycle),
`minim.py` (shrinks a failing fuzz program, removed writes becoming NOPs so
the timing holds), `dsfuzz.py` (the fuzz programs run after a switch to
double speed). A write's effect was read by temporarily forcing this tree's
NR43 clock to 0, 1 or 2 shifts and keeping the count whose trace equals the
oracle's.

| Behaviour | Rule (code) | Probes |
|---|---|---|
| CPU CGB C noise, double speed, r = 0 first count | one 2 MHz cycle later when the pulse grid's 1 MHz phase is even at the trigger (`noise.rs` `first_count_cgb_c`; the parity was inverted) | `channel_4_align` on `cgb`; power-off → trigger distances 0-6 |
| CPU CGB C noise, double speed, select above 0 | the LFSR shift lands one 2 MHz cycle after the counter bit rises (replaced in [round 4](#implementation-round-4): the lag is the trigger's count phase) | first counts of `$08 $18 $28 $38 $09 $19 $29 $0A $1A $0B` at four power-cycle phases: selects 1-3 one cycle behind select 0, CPU CGB E not |
| NR43 write, CPU CGB E and AGB | one LFSR clock when the compared output rises; CPU CGB E compares the selected counter bit OR, for a select below 8, bit 6 (old value in 7-bit mode) or bit 7 (15-bit); the AGB the bit alone (`Noise::write_select`) | select changes 0↔1, 0↔2, 0→3, 0↔4, 1→2, 0→5-9, 8→1, 9, 10, 13 → 0, 0↔14, 15→7 at every counter value below 1024, both widths; r changes 0↔1, 1↔2, 3→5, 7→1; selects 13 → 3 and 4 → 3 decoded at r = 1, 2, 4, 6 |
| NR43 write, DMG and CPU CGB C | one LFSR clock when `counter & level_mask(new select)` is not 0: stage s, stage s + 8, below select 8 stage 7, and stage 3 for selects 1 and 2; the clock writes bit 6 too when the old value was in 7-bit mode (round 4: in either width; select 10 over 7-bit mode also reads stage 11) | single-bit counter values for selects 0-4 and 8 on `dmg` and `cgb`; 5 select pairs × 100 writes on `dmg` (all agree with "new select"; the old select agrees in 70-86); `channel_4_lfsr_7_15` on `cgb` |
| Sweep write-back | armed by the restart, disarmed only by an overflow at a calculation instant; the overflow that gates it is the one latched at the calculation, so a channel its DAC, its length counter or leaving subtract mode turned off still takes it, the last as the wrapped sum (round 4: never disarmed, no overflow gate) | `cgbe`, `agb`: a sweep tick after each of these kills moves the period the next trigger plays (NR10 = `$1D`, trigger at `$400`, NR10 = `$A3`: the next trigger plays `$45A`) |
| CPU CGB C double-speed PCM12 at an envelope step | a read in the machine cycle of a step keeps only some bits of the new volume, chosen by the old one (none from 0): channel 1 `old \| 1`, channel 2 `old >> 2 \| 1`; single speed, CPU CGB E and channel 4 read the new volume (`Apu::pcm12`, `Envelope::pcm_step_mask`; round 4: channel 4's step masks channel 2, a DIV write's step is past by the next read) | period-1 envelopes up and down through every volume on both channels, `cgb` in double speed; the double-speed fuzz programs (task item 3) |

**Checks** (this tree, 2026-12-08): the golden fingerprint is unchanged and
the census has 7199 rows passing; `oracle_corpus`, `oracle_fuzz`,
`oracle_save_state` and `oracle_apu_state_runs_on` agree. The APU fuzz
(`tests/oracle.rs` `oracle_apu_fuzz`, 300 writes to FF10-FF26 and DIV per
program) at 100 seeds: CPU CGB E and the AGB agree in every case (at 300
seeds all but seed 168), CPU CGB C differs in 15, the DMG in 9 (from 36,
18, 5 and 31 at the start of the round). The double-speed variant
(`dsfuzz.py`) at 100 seeds: CPU CGB E differs in 2, CPU CGB C in 37.

**Still differing**, each the first difference of a shrunk fuzz program
(machine cycles from the program start, `minim.py`):

- DMG and CPU CGB C, an NR43 write that changes r on a running noise
  channel, single and double speed. `dmg` seed 9: NR42 = `$B0`, NR44 =
  `$BD`, then 14172 cycles later NR43 = `$01`; `cgb` seeds 7, 9, 19, 36
  alike (NR43 `$00` → `$16`, `$01`, `$05`, `$61`). Decoded on `cgb` for `$00`
  → `$01` at an odd counter: the oracle's LFSR after the write is the
  pre-write one with bit 7 set (`$7000` → `$7080`), and its next shift comes
  one count sooner than any divider reload here allows (as if the counter's
  bit 0 were cleared). No rule found; the DMG's same-select writes at an odd
  counter (`$50` → `$00`) differ in the raw audio the same way.
- CPU CGB C, an NRx2 write on a running channel in double speed (`ds`
  seed 15: NR13 = `$30`, NR12 = `$8A` 2079 cycles later).
- CPU CGB E, double speed: `ds` seed 35 (NR22 `$F1`, DIV write, NR24
  `$C3`, NR22 `$69` while running) and seed 50 (noise, three NR43 writes on
  a running channel).
- CPU CGB E and AGB, single speed, seed 168: power cycle (NR52 `$68`, then
  `$F8` 2174 cycles later), NR10 = `$CC`, NR12 = `$3C`, NR14 = `$B4`: the
  duty position after the trigger differs (not isolated).

### Implementation round 4

Implementation role, 2026-12-08. Every rule below is **oracle only**
unless it names a row. The fuzz now has a double-speed form
(`tests/oracle.rs` `oracle_apu_fuzz_double_speed`: the same programs after
`ld a,1 ; ldh (KEY1),a ; stop`, 30 frames, kept as `ds_seed<n>.gbc`).
Shrunk programs and first differences of every failing case at the start of
the round are in `apu/model/round4/`: `ss_cgb_*` (CPU CGB C, single speed,
300 seeds), `ss_dmg_*` (DMG, with `dmgcut.py`, which finds the first
differing machine cycle of the raw audio by appending a power-off and
bisecting its instant), `ds_cgb_*` (CPU CGB C, double speed, 100 seeds),
`e_agb_*` (CPU CGB E and AGB, with timing and value probes).

At the start of the round: single speed, 300 seeds: DMG 35, CPU CGB C 47,
CPU CGB E 1, AGB 1 differ; double speed, 100 seeds: CPU CGB C 37, CPU CGB
E 2, AGB 1 (double-speed seed 35, not seen in round 3's hand runs), DMG 0.

Probe tools added in `apu/model/round4/`: `edges.py` (every change of a
column on both sides, from a chosen write), `oedges.py` (shared ROM builder),
`nwin.py` (channel 4's output per machine cycle around a write), `nr43.py`
(an NR43 write at each machine cycle of a range after a trigger),
`nsim.py` / `nsim_core.py` (this tree's CPU CGB C noise channel in Python,
run from its state at the write under candidate write actions, matched
against the oracle's PCM34), `sel.py` (which counter bits make an NR43 write
clock, per select, from single-bit counter values: a second write back to
select 0 eight cycles later replays the LFSR), `sweeplast.py` (the last
write moved over a range), `recheck.py` (reruns a list of shrunk programs).
The noise state at a write was read from a temporary debug print in
`Noise::write_nr43`, removed at the end of the round.

| Behaviour | Rule (code) | Probes |
|---|---|---|
| The APU reset and the sweep | the reset arms the write-back and leaves the sweep timer seven clocks from its end, as a cleared up counter that ends at all ones (`Sweep::reset`); so after a power cycle with no trigger since, the 7th sweep clock is a tick at any non-zero pace, writing back the cleared latches' sum, the carry-in alone (1 when subtracting) | fuzz seed 168 on all four revisions: NR52 off/on, NR10 = `$CC`, NR14 = `$B4` plays period `$401`; a bisection of an NR13 write puts the write-back at the 28th sequencer event after power-on (the 7th stage-1 fall) for NR10 written before or after the 4th, at pace 2 and 4; NR13 = `$10` before it still gives `$401` (the latches, not the frequency plus 1); increase mode writes 0; a kill by overflow before the power cycle does not disarm it |
| DMG and CPU CGB C NR43 write clock: its shift | the clock writes bit 6 as 7-bit mode does whatever either value's width (round 3 had it only out of 7-bit mode); it equals the old port's 7-bit-step rule, which round 3 had narrowed: reproduces the oracle beyond the rows, a suspected port artefact | `$00` over `$00`, `$08` over `$00`, `$00` over `$08` at counter values `$3E7`-`$426` and `$49B`-`$4AE` on `cgb`, decoded by `nsim.py`: one shift with bit 6 written fits every write, a plain 15-bit shift fails half of them; fuzz seeds 7, 9, 123 and 41 others on `cgb`, 29 on `dmg` |
| DMG and CPU CGB C NR43 write clock: which counter bits | round 3's level mask confirmed for every select 0-13 at each single-bit counter value, plus one term: select 10 reads stage 11 too when the old value held 7-bit mode (`level_mask`); it equals a row of the old port's counter table that round 3 had dropped: reproduces the oracle beyond the rows, a suspected port artefact | `sel.py` over old values `$00`, `$08`, `$38`, `$78`, `$80`, `$C8`, `$F0`, `$F8` (r = 0), new selects 0-13 in both widths; fuzz seed 281 on `cgb` and `dmg`, 154, 198, 218 on `dmg` (each writes select 10 over a 7-bit value) |

| The volume counter at a rail | a 4-bit up/down counter that only the rail latch holds: one that reached a rail through an NRx2 write after its last arming steps across it, 0 down to 15, 15 up to 0 (`Envelope::step`; die sheet 20, channel 4's (DMG-CPU-Inside `20_CHANNEL4.png`), has a stop latch beside the counter, not a saturating count) | fuzz seed 233 on `dmg` (NR42 `$4D` then `$12` with the step pending); double-speed seed 35 on `cgbe` and `agb` (NR22 `$F1` then `$69`); no forced volume, step flag, timer or rail state at either write reproduces the oracle's audio, the wrap does; with it all 1200 single-speed cases agree |
| CPU CGB C, double speed: the noise lag | the one-cycle lag of selects above 0 is the trigger's: a trigger with a select above 0 counts one 2 MHz cycle later and the counts keep that phase whatever NR43 selects later; there is no per-shift delay (`Noise::trigger`) | `$10` → `$00`, `$00` → `$10`, `$10` → `$20`, `$20` → `$10`, `$10` → `$11` written at 64 consecutive cycles: the old per-shift delay differs at nearly all of them, the trigger's phase at none |
| DMG and CPU CGB C: the r-change reload | the reload after a write in a cycle that counted lands on the first cycle at phase 2 (mod 4) at least 4r + 1 cycles on, not 4r + 2: the same at the even phases single speed has, 4 cycles sooner from an odd phase (double speed) | `rdiv.py` (this tree's divider forced to each value, kept where its PCM34 equals the oracle's): r = 1-4 over r = 0, phases 1 and 3 give 4r + 1 and 4r + 3 |
| CPU CGB E: select 4 | the output an NR43 write compares reads stage 12 too under select 4, in both widths; no other select reads a stage 8 above it; the AGB's reads stage 4 alone (`Noise::write_select`); it equals a row of the old port's counter table that round 3 had dropped: reproduces the oracle beyond the rows, a suspected port artefact | `sel.py` on `cgbe` (old select 13, both widths) and `agb`; double-speed seed 50 on `cgbe` (`$56` over `$48` from counter `$1320` on) |

| CPU CGB C, double speed: the sweep's trigger | the sweep takes a double-speed trigger at the first 1 MHz edge 5 dots after its machine cycle, CPU CGB E's 3 (`ChannelUnits::restart_sweep`); the pulse's own start is unchanged | an overflowing restart (NR10 step 1 and 2, from off and running) triggered at 8 consecutive cycles: the oracle's kill comes 2 cycles after this tree's at every other one, the same instant for two triggers a cycle apart; 4 dots fits none, 5 all 16; fuzz double-speed seeds 25, 49, 83 |
| Double speed: the period reload | every revision takes an NR13 / NR14 period write in the tick's own machine cycle only; CPU CGB E took the next one too, CPU CGB C the next one (`reload_open`). The NRx4 step-back window keeps its widths: one 2 MHz cycle, the AGB none (`step_back_open`), which same-suite `channel_1_freq_change_timing-*` need in double speed | `winbat.py`: NR13 and NR14 written at each cycle from 4 before to 3 after a tick, single speed, double speed after a switch, and with the APU powered on in double speed, on `cgbe`, `agb`, `cgb`; fuzz double-speed seeds 103, 157, 193, 272 on `cgbe` |
| CPU CGB C, double speed: the PCM12 envelope-step mask | the mask's window is the read's machine cycle: a step made by a DIV write's clear at the end of the write's cycle is past by the next read (`Envelope::close_step_window`). Channel 2's read takes a running channel 4's step and old volume in place of its own, with `old >> 2 \| 1` for every old volume, 0 included (channel 2's own step from 0 keeps nothing, as round 3 found); channel 1 is masked only by its own step (`Apu::pcm12`) | a steady channel 2 beside a channel 4 envelope stepping up from 0 and down from 15 reads `F & 1` at old volumes 0-7 and `F & 3` at 8-15; channel 1 beside it and either pulse channel beside the other read their volumes; fuzz double-speed seeds 7, 80 (DIV write), 92, 99, 233 (channel 4), seed 80 at 300 seeds (channel 4 off: no mask) |
| The sweep write-back after a kill | armed by the restart and the APU reset and never disarmed: every tick with a non-zero step writes the sum wrapped to 11 bits, an overflow kill included; round 3's disarm by an overflow at a calculation and its latched-overflow gate are gone (`Sweep::tick`) | power cycle, NR10 = `$11`, a trigger at `$600` (the restart's calculation overflows, `$900`), NR10 = `$00` and a trigger at `$4xx` 20000 cycles later: the oracle plays `$480` (written `$100`, then `$180`), `$481` with NR10 turned subtracting first; a kill at a tick's calculation (`$500`) and the same without a power cycle likewise, on `cgbe`, `agb`, `cgb`; fuzz double-speed seed 295 on `cgbe`, `agb`, `cgb` (the write-back at an NR10 write over a timer at its end, `$600 + $300 + 1`) |

**State at the end** (2026-12-08): `oracle_apu_fuzz` and
`oracle_apu_fuzz_double_speed` at `SLOPGB_APU_FUZZ_SEEDS=300` agree on all
1200 cases each (DMG, CPU CGB C, CPU CGB E, AGB). `oracle_corpus`,
`oracle_fuzz`, `oracle_save_state`, `oracle_apu_state_runs_on` agree. The gbtr
battery passes (7199 rows plus the harness's demo rows), with
`golden_fingerprint` and the golden file unchanged; mooneye 94 functions;
core lib 1041 tests. The save-state layout (v43 on `rederive`) is kept: the
bytes of the removed CPU CGB C pending noise shift (round 3's double-speed
shift delay, now the trigger's count phase) and the latched sweep overflow
are written as 0 and read over.

**Open after round 4** (oracle differences no fuzz case reaches):

- CPU CGB C: an overflow kill, sweep ticks, then NR10 turned subtracting,
  no power cycle (`arm.py`'s third case: power-on state, NR10 = `$11`,
  NR12 = `$F0`, NR13 = `$FF`, NR14 = `$87`, then NR10 = `$CC`, NR12 = `$3C`,
  NR11 = `$C0`, NR14 = `$B4` 92000 cycles later): the channel's second edge
  differs (this tree 4652 cycles after the trigger, the oracle 5427); CPU CGB
  E and AGB agree. Likely the CPU CGB C NR10-write latch (`Sweep::write`'s
  `latch_period`) against the ungated write-back; not isolated.
- Which reload window an NRx3 / NRx4 write meets in single speed after a
  switch out of double speed (the 2 MHz edges then lie elsewhere in the
  machine cycle): not probed.
- A trigger with select 14 or 15 on CPU CGB C in double speed: whether it
  takes the one-cycle count lag (this tree: yes, as any select above 0).
- Whether channel 2's read takes channel 4's mask when channel 2 steps from
  0 in the same cycle (this tree: channel 4's mask wins).

### Round 5: PCM12's rise lag through a retrigger (specification)

Task C4 (a) of `docs/rederivation/attack-meta-prompt.md`, from the C3 ruling (a derivation). Behaviour only: the APU here is already the clean-room module, so there are no stubs. The user approved `STATE_VERSION` 44 for the new saved lag state on 2026-12-10.


**The rule this extends.** On CPU CGB C (`Model::Cgb`), PCM12 (FF76)
shows a pulse channel's rising digital output 4 dots late: a read whose
machine cycle ends less than 4 dots after the 2 MHz edge of the duty step
that raised the output reads that channel's nibble as 0; a fall shows at
once (docs/rederivation/apu.md: Analysis: task 3, "The mechanism", item 5;
the pulse table's P5; same-suite `channel_1_freq_change_timing-cgb0BC`,
single-speed row: a read in the rising step's machine cycle reads 0). The
tree implements that today, except for the clause below.

**The clause.** The lag is real time counted from that edge. An NRx4
trigger of the running channel inside the lag does not end it: the read
in the machine cycle after the trigger's write still reads that nibble as
0 when the read's cycle ends less than 4 dots after the edge, and the
first read 4 or more dots after the edge reads the output. Why: a trigger
of a running pulse channel changes neither its duty position nor its
output (Pan Docs `Audio_details.md`, "Pulse channels (CH1, CH2)": the
duty step counter cannot be reset except by turning the APU off; Pan Docs
`Audio.md`, "Triggering", its footnote on pulse channels: their phase
position is only ever reset by turning the APU off; apu.md P1′, the position kept, and
§Pulse channels, the output latch cleared only by the APU reset), so the
path from the output to PCM12 has nothing that sees the trigger.

**Where it shows.** Only in double speed. In single speed the machine
cycle after a write in the rising step's cycle ends at least 4 dots after
the step's edge, so no read falls inside the lag after such a write. In
double speed, with the trigger written in the machine cycle whose 2 MHz
edge is the rising step: the write's cycle reads 0 (as today), the next
machine cycle reads 0 (today it reads the output), the one after reads
the output. A trigger written one double-speed cycle after the step, or
later, is already past the lag's reads; one written a cycle before the
step drops the step (P1′). Both are unchanged. Channels 1 and 2 alike.

Rows: gambatte `speedchange{,2,3,5}*_ch1*duty0_pos6_to_pos7_timing*_2_cgb04c_outaudio1`
(12 ROMs under `test-roms/game-boy-test-roms-v7.0/gambatte/speedchange/`,
sources in `~/.cache/slopgb-test-rom-src/gambatte/test/hwtests/speedchange/`)
write their first loop retrigger (NR14 = `$80`, NR12 = `$C0` just before)
in the rising step's double-speed machine cycle. Their verdict is audio
and none reads a PCM register: the clause's instant on them is oracle
only (`oracle_irq_halt_stop` in `tests/oracle.rs` records PCM12 at every
M-cycle; the census does not see it).

**What does not change.** A trigger still ends every other effect of the
last duty step: a period write after the trigger, the NRx4 step-back and
the sweep write-back's reload behave exactly as now (none of them sees
the step that came before the trigger). A trigger from off still restarts
the output at 0 (no rise to lag). PCM34 and its channel 4 rule, CPU CGB E,
the AGB and the DMG family: unchanged. The pulse output itself, the raw
audio and NR52: unchanged (the clause is about the read only).

**Save states.** The lag must survive a save at any step boundary: a
state saved right after the trigger's instruction, loaded, reads 0 on the
next read as an unbroken run does. After a trigger, the version 43 stream
holds the same fields whether the trigger fell inside the lag or outside
it, so the round adds state: `STATE_VERSION` 44, as
crates/slopgb-core/CLAUDE.md says (append the new field, read it behind
`r.version() >= 44`; absent, a fresh machine's value: no lag running), a
row for 44 in `docs/ui-state/save-states-and-link.md`'s version table. Do
not touch `tests/savestate_fixtures/` or `regen.sh`: the version 43
fixture is made outside the sandbox after landing. If the state can be
carried without a new version, do that instead and say why in the plan.

**Evidence status.** The mechanism is the plan's (item 5, P5); the
clause's instant is oracle only. What would settle it on hardware: a
`channel_1_freq_change_timing-cgb0BC`-style kernel run on a CPU CGB C in
double speed whose second NR14 write triggers (`$87`), at each machine
cycle around the rising step, with PCM12 read in the next machine cycle.

**Unit tests** (in the APU's own test module, each failing before the
change):
- CPU CGB C, double speed, channel 1: a retrigger written in the machine
  cycle of the rising step; PCM12 reads 0 in the next machine cycle and
  the output in the one after.
- The same on channel 2 (high nibble).
- The same sequence in single speed: the read after the write shows the
  output (passes before and after; it pins that single speed is
  untouched).
- A save state taken right after the retrigger's write loads and reads 0
  on the next read, then the output.

### Implementation round 5

Implementation role, 2026-12-10 (`apu/pulse.rs`, `apu/state.rs`).

- **What the evidence measures.** Same-suite
  `channel_1_freq_change_timing-cgb0BC`'s single-speed row: a PCM12 read in
  the rising step's machine cycle reads 0 (P5). Pan Docs `Audio_details.md`
  "Pulse channels (CH1, CH2)" and `Audio.md` "Triggering" (its pulse
  footnote): a trigger resets neither the duty position nor, with it, the
  output the read sees. The 12 gambatte
  `speedchange{,2,3,5}*_ch1*duty0_pos6_to_pos7_timing*_2_cgb04c` sources
  retrigger (`ld a,80 ; ldff(14),a` after `ldff(12),a`) in the rise's
  double-speed machine cycle and judge by audio, so the read's instant on
  them is oracle only.
- **Verdict.** The clause holds: before the change all 12 differed from
  the oracle on `cgb` in one M-cycle record each, the cycle after the NR14
  write (PCM12 `$0C` here, `$00` the oracle's); after it they agree.
- **Change.** The lag is a real-time age: `Pulse::since_rise`, the 2 MHz
  cycles since a tick last raised the output latch, counted on every edge
  and cleared only by the APU reset; a trigger does not touch it.
  `Pulse::pcm_hiding_rise` reads 0 while it is at most 1, which is the
  old rule (the rising tick's `since_tick` at most 1) everywhere but after
  a trigger, where `since_tick` restarts. It replaces the "last tick raised
  the output" flag. The period reload, the NRx4 step-back and the sweep's
  reload still read `since_tick`, which the trigger still ends.
- **Oracle differences expected:** none. **Golden lines moved:** none
  (`fingerprint.txt` unchanged): no golden row reads PCM12 after a
  retrigger in a rise's double-speed cycle.
- **State.** `STATE_VERSION` 44: the pulse block drops the flag and
  appends `since_rise` after `loaded`. A v43 stream converts exactly but
  for a trigger inside the lag, which it cannot hold: the set flag gives
  `since_tick`, a clear one none.

### Save states

Implementation role, 2026-12-07; revised 2026-12-08. The channel block is
`STATE_VERSION` 43's (`apu/state.rs`; v44 changes one pulse field,
[round 5](#implementation-round-5)): the units' fields, the clock
(`clock`, `released`, `grid2`, `grid1`, `adjust`), the sampler's input and
last divider, and the sweep's die pieces. Every older block (v1-v42) is
converted (`read_old_channels`): first rewritten into the v31-v42 form as
§Frozen save-state layout says (v<31: a restart hold of 0 after each pulse's
start delay and a rise-history byte before the tag; v<22: a start delay of 0
and the noise realignment in place of four flags; v<18: a carried dot and
an edge tag of 0, the post-boot values of an oracle state saved at T = 0 on
every model), the edge tag's i8 offset read when the tag is not 0 (v18 on),
then mapped as below (`old_pulse`, `old_noise`, `old_sweep`,
`old_envelope`, `read_v31_channels`). The v31-v42 mapping was decoded from
the oracle's `--save-at` files alone: register writes of known values, then
about 8000 states saved at random instants of the sound ROMs and of register
fuzz programs, each set beside this tree's state at the same instant.

| v36 field | this tree |
|---|---|
| NRx2 as initial volume, direction, period; volume, period counter | `Envelope::reg`, `volume`, `timer` |
| the envelope's step flag; a rail raised at an arming that found the volume at its rail; the rail latch | `armed`; `railed` = either rail byte |
| a pulse channel's restart flag | `hold` = 2 (pulse only: the v36 noise channel has none, and neither has this tree's) |
| the pulse period counter `c` and its start delay `d` (`d - 1` cycles left, 0 when none) | `wait = d - 1`, `countdown = c + 1 - wait`; `c = $FFFF` is a counter the APU reset cleared (`triggered = false`) |
| duty position, output latch, the "silent until the first tick" flag | `position`, `high` = latch and not the flag |
| ticked since the trigger | `since_tick` = the cycles since the tick when the counter is within one cycle of its reload, else saturated; `loaded` = the period; `since_rise` = `since_tick` when the duty table at the previous position was low and the latch is high |
| noise NR43 as shift, width, divisor; counter, divider, trigger realignment, counted flag, DMG start wait, LFSR | the same fields of `Noise` |
| the 2 MHz count (stored with the noise channel) | `released` counted back from the last 2 MHz edge |
| the step the sequencer last took, its power-on window state (0, 1: saw the bit high, 2: between the two falls) | `events = step + 1`; `SawHigh` with 0 events, `Misread` with 1 |
| the DIV value the sequencer last sampled | `seen_high`, `input` (bit 12, 13 in double speed), `div` |
| the 1 MHz phase as a dot offset (0 or 2), the speed | `grid1` placed so that the 1 MHz phase is odd for offset 0, `double_speed` |
| trailer byte 9, the carried dot (power-on sets 1 in single speed, 0 in double; each leave subtracts 1) | `grid2`'s parity against a clock standing at a machine-cycle end: whether that end lies between two 2 MHz edges |
| the edge tag (0 none, 1 fall, 2 rise) and its offset | a fall is an event taken at load, a rise arms the envelopes; the offset is read and not used |

Not exact, and dropped or approximated:

- **The sweep.** NR10 and the shadow period carry over (as the shift
  register's copy); the timer restarts from the pace and a calculation in
  flight is dropped. A state saved inside a calculation may overflow at
  another instant.
- **The PCM12 rise hide** after a duty change between two ticks takes the
  new duty's previous bit (CPU CGB C only, one cycle after a tick).
- **The power-on window.** A state saved in the machine cycle right after
  the NR52 power-on write, before the sequencer's first sample, loads as
  settled: that sample's event is lost.
- **Round 3 state** (v43 block, not in the old ones): the sweep's
  write-back arming is taken from channel 1's "loaded by a trigger" flag and
  its latched overflow as clear; a noise shift waiting for the next 2 MHz
  edge (CPU CGB C, double speed) and an envelope step's PCM12 mask (the
  read's own machine cycle) are dropped.

Checked by `tests/oracle.rs` `oracle_save_state` (the corpus) and
`oracle_apu_state_runs_on` (200 instants in sound ROMs, all agree), by the
v1-v42 fixtures (`tests/savestate_migration.rs`), by
`apu/state_tests.rs` `every_v1_to_v30_fixture_reads_back_its_channel_block`
(each v1-v30 block consumed to its layout's length, the registers and wave
RAM reading what it holds) and
`a_pending_sequencer_edge_is_read_with_its_offset_and_taken_at_load` (a
fixture's tag patched to a pending fall, its offset inserted: the stream
after it still lines up and the fall acts).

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
| Restart hold (sweep), DMG 4 not 8, CPU CGB C and E 8 not 12 dots | `ch1_init_reset_sweep_counter_timing_{1..12}`; `channel_1_sweep_restart_2.gb` (E) | two-sided (W5) |
| Sweep calculation instant: `step` 1 MHz cycles after the tick or trigger, then one latch sample | die sheets 12, 13; `channel_1_sweep_restart.gb` rounds 6, 8, 9, `channel_1_sweep.gb` round 3, `channel_1_sweep_restart_2.gb` (E); `ch1_init_reset_sweep_counter_timing_nr52_{1..4}` (dmg08, cgb04c) | two-sided at steps 0 and 7 (W2, W4); between them die and oracle |
| NR10 written during a calculation: step 0 stops it, a new step does not change it | `channel_1_sweep_restart.gb` rounds 3 to 5, 7 to 9; die (`NO_SWEEP`, the counter's load) | pinned on E |
| V2 envelope pace 0 → non-zero: an extra step at the next even event | `channel_{1,2}_nrx2_speed_change` (CPU CGB E) | pinned on E |
| NRx2 write to a live channel | `channel_1_volume` 16-case table, `nrx2_glitch`, `channel_{1,2}_restart_nrx2_glitch` (CPU CGB E); gambatte lock writes (DMG, CPU CGB C, the `$08`-over-period-1 case only) | pinned on E; one case on DMG / C |
| Duty table, cleared output latch | `ch1_duty{0..3}_pattern_pos{0..8}`, `ch2_init_pos_*`; `channel_1_duty.gb`; die sheet 15 (a decode of the position) | pinned |
| P1 family: first tick P + 2 after a trigger from off (single speed, CPU CGB E); P + 1 after a retrigger of a running channel; P + 2 after a DAC-off stop, position frozen | `channel_{1,2}_delay`, `channel_{1,2}_duty_delay`, `channel_{1,2}_freq_change`, `restart`, `channel_{1,2}_stop_restart`, `channel_{1,2}_restart_nrx2_glitch`, `channel_2_volume.gb` | two-sided per table |
| Double-speed tick grid on 1 MHz anchored at power-on (CPU CGB E): 2(P + 2) DS cycles, +1 from an odd power-on distance | `channel_{1,2}_align`, `channel_{1,2}_align_cpu`, `_duty`, `channel_1_freq_change_timing-*` | pinned on E; CPU CGB C via Derived instants |
| P2 duty write affects ticks strictly after it | `channel_{1,2}_duty_delay`; gambatte `ch1_duty0_to_duty3_pos3_*` | pinned |
| P3, P4 period write: start delay fixed at the trigger; later ticks take the period written up to the tick's cycle | `channel_{1,2}_freq_change`, `freq_change_timing-*` | pinned; windows in dots per revision in [Analysis: task 3](#analysis-task-3) |
| P5 CPU CGB C PCM read of a changing channel 1, 2, 4 | `freq_change_timing-cgb0BC`; SameSuite README | one capture (the pulse rise); other forms oracle only |
| A DIV write does not move the pulse grid | the ROMs' `E0 04` encoding puts the write 3 cycles after the trigger, so `channel_{1,2}_stop_div`, `channel_{1,2}_volume_div`, `channel_1_sweep`, `channel_1_sweep_restart.gb` tick at P + 2 | pinned (the earlier P + 3 reading was a mis-timed kernel) |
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
| Sweep: a tick during the trigger's calculation, a stalled calculation resumed, the direction bit cleared at step 0, the double-speed instants, CPU CGB C in double speed, four uncharacterised random cases | no row; the first and third differ from the die ([Analysis: task 7](#analysis-task-7)) | a `channel_1_sweep_restart`-style kernel per case on CPU CGB E and C |
| Noise on DMG, CPU CGB C, AGB: the counter's phase against a trigger, the NR43 r-change cases, the DMG start delay | die structure only (DMG); tables only on CPU CGB E | the SameSuite channel 4 ROMs on CPU CGB C and AGB; for the DMG, an NR52 read after a trigger at each 512 kHz phase |
| Channel 4's restart hold (512 kHz synchroniser) and channel 1's | not measured | a channel 4 / channel 1 copy of `ch2_init_reset_env_counter_timing_*` |
| V2 and the NRx2 table on revisions other than E | `channel_{1,2}_nrx2_speed_change`, `channel_1_volume` are CPU CGB E | the ROMs on the other units |
| Power-on one increment before a fall | no row (Derived instants) | a `ch2_late_reset_nr52_*` rung one cycle earlier |
| The r = 1 case of N2 | one table, no mechanism | finer `channel_4_frequency_alignment.gb` rungs for r = 1 |
| A speed switch with the APU running | task 3 | (the 28 `speedchange*_ch2_nr52` rows may suffice once task 3 places the pause) |
| An NRx4 trigger in a tick's reload window keeps the tick's position step (a plain NRx4 write there steps it back) | oracle only; the `ch1_init_pos_*` rows retrigger there but read only the output level | an NR52 / PCM12 read of the position after such a retrigger, on any unit |
| CPU CGB E: a retrigger steps the duty position once when the period counter has reached `$400` and the new period has not (`Pulse::retrigger_shift`); a channel's first trigger after power-up takes it, one after an NR52 power cycle does not | oracle only (`ch2_init_pos_*` on CPU CGB E, `div_write_trigger*`; the same-suite `channel_{1,2}_restart` rows fit it): reproduces the oracle beyond the rows, a suspected port artefact | the `ch2_init_pos_*` rows on a CPU CGB E |
| The DMG noise counter runs from power-up, not from the boot ROM's NR52 write | oracle only (die sheet 20 has the reset alone stopping it) | a noise trigger before any NR52 write on a DMG, read through the output |
| An NRx2 write leaves the rail latch set; over a railed volume an old period of 0 clocks as a non-zero one (CPU CGB E, AGB, DMG) | oracle only: register fuzz with all I/O writes | a `channel_1_volume`-style table started from a volume stopped at 0 or 15 |
| Channel 4's restart takes the next envelope clock (no hold) | oracle only: the `ch2_init_reset_env_counter_timing` rows rewritten to channel 4 agree with the oracle on DMG, CPU CGB E and AGB only without it | as the "restart hold" row above |
| The envelope armed on the sequencer bit's rise and stepped at the next event | oracle only: the die reading (Q4) has the count and the step on two falls of the synchronised bit; the rows fit either | a `ch2_init_reset_env_counter_timing`-style rung half a sequencer period off |
| The noise channel's state: a 2 MHz countdown with a one-shot realignment, the counted flag, the DMG start wait and free-running divider, the per-revision first-count tables | oracle only: the die has a 3-bit divider on a 512 kHz stage; only CPU CGB E's tables pin instants | the same-suite channel 4 ROMs on the other revisions |
| The rail latch set by an arming that finds the volume at its rail | oracle only (probe, three revisions) | a `channel_1_volume`-style table from a volume stepped to 15 |
| Inside a switch's pause the sequencer follows the CPU's reset divider; a leave adds no event for the reset, and the bit select's move is no edge | oracle only: K10's counts hold either way; the in-pause envelope steps and the leave at each divider phase decide | a channel running through a switch, captured |
| A power-on that moves the 2 MHz grid samples one dot twice or skips one | oracle only, from the raw audio | none: the raw stream is this emulator's |
| CPU CGB C: an NR10 write while a calculation runs latches the adder; PCM34 hides a rising noise output; an NR43 write clocks the LFSR when r = 0 or the selected bit is high | oracle only (`channel_1_sweep_restart.gb` round 3, the channel 4 tables, on `cgb`) | the same-suite ROMs on a CPU CGB C |
| The round-3 rules: NR43 write clocks per revision (CPU CGB E's bit 6 / 7 term, the DMG and CPU CGB C level mask), CPU CGB C's double-speed noise first count and late shift, the sweep write-back's arming and latched overflow, CPU CGB C's double-speed PCM12 envelope-step mask | oracle only ([round 3](#implementation-round-3)) | `channel_4_freq_change`-style kernels with the NR43 write at single-bit counter values, a `channel_1_sweep`-style kernel reading the period after a kill, a `channel_1_volume`-style kernel reading PCM12 at each step in double speed, on each revision |
| The round-4 rules: the APU reset's sweep timer and armed write-back, the ungated write-back, the volume counter's wrap, the DMG and CPU CGB C NR43 clock's bit 6 and select-10 term, CPU CGB E's select-4 term, CPU CGB C's double-speed noise lag at the trigger and r-change reload, the double-speed period reload window, CPU CGB C's double-speed sweep trigger and PCM12 masks | oracle only ([round 4](#implementation-round-4)) | a `channel_1_sweep`-style kernel after a power cycle and after an overflow kill; a `channel_1_volume`-style kernel stepping a counter past a rail it reached by an NRx2 write; `channel_4_freq_change`-style kernels at single-bit counter values on each revision; `channel_1_freq_change_timing`-style kernels with NRx3 writes in double speed after a switch; PCM12 read at channel 4's steps on a CPU CGB C |
| The dot values of the grid's anchor, the capture threshold and the reload window on CPU CGB E / AGB; CPU CGB C's anchor write | bracketed to a machine cycle by captures, exact only in the oracle ([Analysis: task 3](#analysis-task-3), "Still open") | the `speedchange*_ch1_*` kernels read through PCM12 on a CPU CGB E; `channel_1_align_cpu` on a CPU CGB C |
| An NRx4 write that does not trigger, within one 2 MHz cycle of a pulse tick (the AGB none, `step_back_open`), and takes the period's high bits off 7 (the `$700` crossing) steps the duty position back (`Pulse::write_period`) | oracle only: same-suite `channel_1_freq_change_timing-*` pin PCM12 at their instants, not the position; reproduces the oracle beyond the rows, a suspected port artefact | the duty position read after such a write at each 2 MHz cycle around a tick, on each revision |
| CPU CGB C: a period write reaches a tick's reload only in the tick's own 2 MHz cycle (`reload_open`), up to 3 dots past the tick (`reload_dots`, K11) | oracle only: the captures bracket it to a machine cycle | `channel_1_freq_change_timing-cgb0BC` with NRx3 writes at each cycle around a tick, on a CPU CGB C |
| The single-speed sequencer lead: a fall of the sequencer bit is sampled from 3 dots before the end of the machine cycle at which the divider shows it (K9; `Apu::div_write` and the sampler in `Apu::tick`) | oracle only: the sequencer rows fit any lead of 1 to 4; 3 places a DIV write's sweep clock as the oracle does (W1) | a sweep kernel with a DIV write at each machine cycle around a sweep clock |
| The AGB's sweep restart hold: 6 dots after the trigger's capture edge, as on CPU CGB C and E (`SWEEP_HOLD_CGB`) | oracle only: W5's rows are dmg08, cgb04c and CPU CGB E | `ch1_init_reset_sweep_counter_timing_*` on an AGB |
| Where a speed switch's extra dots fall: entering, the pause's first double-speed cycle runs 2 dots long; leaving, the first cycle after the leave runs 1 short (`ENTER_EXTRA_DOTS`, `LEAVE_EXTRA_DOTS`) | oracle only: K1 and K2 fix the totals, not the place | the in-pause PCM12 of a channel running through a switch |
| Between the first two falls after a power-on that finds the sequencer bit high, the NRx4 extra length clock reads as if the next event would not clock the length counters (`PowerOnPhase::Misread`) | oracle only: no gambatte `sound` or same-suite row writes NRx4 in that window | a power cycle with the bit high, a fall and an NRx4 length enable |
| A sweep write-back at a tick's reload whose new period is already past leaves the counter one 2 MHz cycle to run (`Pulse::retarget`) | oracle only | a `channel_1_sweep`-style kernel whose write-back lands at a tick's reload |
| CPU CGB C: a trigger of a running pulse channel inside the PCM12 rise lag does not end it; the read in the next double-speed machine cycle still reads 0 (`Pulse::since_rise`, `Pulse::pcm_hiding_rise`) | oracle only: the 12 `speedchange{,2,3,5}*_ch1*duty0_pos6_to_pos7_timing*_2_cgb04c` rows retrigger there but judge by audio; the mechanism (item 5, P5, P1′, Pan Docs) fixes the direction, not the instant | a `channel_1_freq_change_timing-cgb0BC`-style kernel in double speed on a CPU CGB C whose second NR14 write triggers (`$87`), at each machine cycle around the rise, reading PCM12 in the next machine cycle |

### Test-ROM families

| Family | Rows | Predicted by this specification | Not predicted, and why |
|---|---|---|---|
| gambatte sequencer rows (`late_div_write*`, `div_write_reset*`, `late_reset_nr52*`, `init_reset_length*`, `reset_length*`, `init_env*`, `init_reset_env*`) | 130 (ROM × model) | all: 126 from the rules, 4 with Q5 (`sequencer_rows.tsv`) | none |
| gambatte `ch1_duty*_pattern*`, `ch2_init_pos_*` | 76 | all: duty table and latch | none |
| gambatte `ch1_init_pos_*` | 16 | | need channel 1's boot hand-off state (period, position, countdown left by the boot beep) |
| gambatte `ch1_duty0_pos6_to_pos7*`, `speedchange*_ch1_*` | 44 | all (`clock_tree_rungs.tsv`) | none |
| gambatte `ch1_duty0_to_duty3*` | 10 | | not run by task 3 (P2 with the placement above) |
| gambatte `speedchange*_ch2_nr52*` | 28 | all: the sequencer runs through the pause (K10) | none |
| gambatte `ch1_init_reset_sweep_counter_timing*` | 32 | all (W2, W5; the model equals the oracle on every machine cycle, NR52 only on dmg08) | none |
| gambatte `ch3_reset_*` (wave reads and writes) | 34 | out of this plan (`wave.rs` unchanged) | |
| SameSuite `div_*` | 5 ROMs | all (sequencer) | none |
| SameSuite `channel_{1,2}` pulse timing (`align*`, `delay`, `duty*`, `freq_change*`, `restart`, `channel_{1,2}_stop_restart`) | 19 ROMs | single-speed tables (P1, P1′, P1″, P2, P3) | none for `align*`, `delay`, `duty*`, `freq_change*`, `restart` (the model equals the oracle on every machine cycle, [Analysis: task 3](#analysis-task-3)); `stop_restart` not run |
| SameSuite `channel_{1,2}` envelope (`volume*`, `nrx2_*`, `channel_{1,2}_restart_nrx2_glitch`) | 10 ROMs | CPU CGB E from the case table, V2 and the sequencer | none |
| SameSuite `channel_{1,2}_stop_div` | 2 ROMs | all (there is no DIV-write grid delay) | none |
| SameSuite `channel_1_sweep*` | 3 ROMs | all on CPU CGB E ([Analysis: task 7](#analysis-task-7)) | CPU CGB D's `channel_1_sweep_restart_2` failure: no table |
| SameSuite `channel_4_*` | 12 ROMs | `delay`, `lfsr`, `lfsr15`, `lfsr_restart*`, `lfsr_15_7`, `lfsr_7_15`, `channel_4_volume_div.gb`, `channel_4_frequency_alignment.gb` and `channel_4_equivalent_frequencies.gb` through N1 and N2, `channel_4_freq_change.gb` rows 0 and 2 | `channel_4_freq_change.gb` rows 1, 3-7 (N4: rows, no mechanism), the r = 1 parity of N2 (rows, no mechanism) |
| SameSuite `channel_{1,2,4}_extra_length_clocking-cgb0B` | 3 ROMs | fail on every modelled revision, as the oracle does: their tables are CPU CGB 0 / B | |
| SameSuite on CPU CGB C, AGB | the oracle's split | | oracle only (above) |
| blargg `dmg_sound`, `cgb_sound` | 24 singles | 01-03, 07, 08, 11 (the unchanged length and register code with Q1-Q3); `dmg_sound` 04-06 (the sweep model equals the oracle's NR52 over their first 160 frames on dmg) | `cgb_sound` 04-06 not run; 09, 10, 12 out of plan (`wave.rs`) |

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
- Specification, "A DIV write moves the CGB pulse grid": withdrawn. The
  kernels' DIV write is the 3-cycle `ldh`; the tick is at P + 2.
- Specification, Q1 "after the divider's next increment": in dots the first
  sample is the first 2 MHz edge of the restarted grid, and in single speed
  the divider bit moves before the cycle end at which FF04 shows it (K9);
  the rows are the same.
- `gambatte_instants.tsv`: its `/T` values are one instruction late, and its
  D values after a `stop` ignore that the divider restarts at the pause's
  end; `clock_tree_rungs.tsv` carries the re-timed instants.
- Design, "A speed switch moves the CPU's M-cycle grid against the count; it
  does not move the APU": confirmed, with the lengths (65548, 131077 dots)
  and one addition: the sequencer too runs through the pause.
- Design, "Sweep as a timed adder … a busy timer started by the sequencer
  step or the trigger, and the result latch": the die has no busy timer. The
  delay is the shift counter (`step` 1 MHz cycles) and one latch sample; the
  "shadow" is the shift register's copy; the result is not stored but
  recomputed by a combinational adder whose carry-in is NR10's live
  direction bit ([Analysis: task 7](#analysis-task-7)).
- Evidence map, "Sweep lead on a DIV write … gap": not a separate rule. A DIV
  write's event is placed like a natural fall (W1).
- Evidence map, "NR10 forced negate on C; sweep reload timer 3 on C and
  older": neither was needed to reproduce the oracle on the cgb04c sweep
  rows; what was is a CGB-wide restart hold 4 dots longer than the DMG's
  (W5), two-sided on dmg08, cgb04c and CPU CGB E.
- Evidence map, "NR52 power-on grid re-anchor … pinned": the
  `late_reset_nr52_ds` rows are predicted by Q1 alone; no separate
  re-anchor is needed for them.

### Clean-room record

The work ran as separate sandboxed sessions, each with its own transcript:
- specification (0cdf40bf; sessions c44ccf69 and 9f47b79f with four reading
  subagents);
- the analysis of tasks 3 and 7 (9d51cc1c, session b9496496);
- implementation: round 1 (58f6dd67, session 3abe1b50), round 2 (a93f195b,
  session b8e32bea), round 3 (78746b65, session 2fc3852e) and round 4
  (46e8c440, session e44a3b6b with four subagents).

The transcripts show reads only inside the sessions' own clones and temp
directories, the evidence cache, the test-ROM sources and runs of the
oracle. Nothing was read from the quarantine, the main checkout, another
clone, another transcript or the web.

Every git-history call was denied and returned nothing: the startup
`git log` in rounds 1-3, a `git show HEAD:` in round 2, a `git diff` of
`floor-history.md` in rounds 2-4 and a `git branch -a; git diff HEAD --stat`
in round 4. The specification session ran `strings` once on the oracle
binary to list model names (c44ccf69:322). It saw only enum-like model
strings. Round 4 read one die sheet, `20_CHANNEL4.png`, from the evidence
cache.

The implementer's base kept the port's black-box tests (`apu/tests.rs`
harness, `tests/core.rs`, `tests/output.rs`, eight tests of
`tests/timing.rs`). These are project text with no upstream quote and assert
behaviour the oracle forces.

Round 1 decoded the oracle's v36 APU block field by field, from about 8000
states. It used the decoded block to convert old states and to observe the
oracle. Through that channel two structures entered:
- **The envelope** took the port's three-part state: a period counter, a
  flip-flop armed on the sequencer bit's rise that pre-empts the next count,
  and a rail check made at the arming. The specification's die reading has
  two falls.
- **The noise channel** took the port's timing state one for one: a 2 MHz
  countdown, a one-shot realignment added to the next reload, a "counted
  this cycle" flag and a DMG start wait of 6 cycles.

Rounds 2-4 decoded nothing new beyond a power-on trailer for the v1-v17
defaults.

The audit of rounds 1-3 (2026-12-08, at the round-3 tip) found no copied
expression, comment, upstream name or table layout against the replaced
channels, SameBoy `apu.c` or gambatte `sound*`:
- **Clock.** The clock is one dot count with grid instants. It keeps no
  remainder, deferred edge or re-anchor arithmetic.
- **Sweep.** The sweep is the die's shift counter, latch pair and adder. The
  port had nine countdowns.
- **Envelope.** The NRx2 rules are a direction inversion with a tick table
  on CPU CGB E and Pan Docs' rules on CPU CGB C.
- **Noise.** The noise first counts and NR43 re-time are grid rules whose
  values equal the port's trigger arithmetic. The NR43 level mask is the
  port's smear table inverted, found from single-bit counter probes.
- **Pulse.** The pulse retrigger shift (`$400`) and NRx4 step-back (`$700`)
  were fitted from boundary probes of the oracle. Both reproduce what the
  upstream source itself calls work-arounds.

All of these are labelled oracle only. Verdict PASS-WITH-CHANGES; the
changes were this record, the missing oracle-only rows, two comment fixes,
and a delta audit of round 4.

The delta audit of round 4 (2026-12-08) found no copied expression,
comment, identifier or table layout and no forbidden read. Three of its
rules re-create rows of the old port's tables that round 3 had dropped (the
select-10 term, CPU CGB E's select-4 term, bit 6 written in either width),
found by single-bit probes and marked above as suspected port artefacts; the
APU reset's sweep timer of 7 equals the port's value at pace 0, derived from
a bisection of the write-back instant. Verdict PASS-WITH-CHANGES: those
marks, a die-sheet citation narrowed to the sheet read, a save-state comment
kept to what the code does, and this record. The launch prompt should say
outright that history is denied, so the rounds stop retrying it.

Implementation round 5 (`c2710983`, a sandboxed session with no subagents):
its transcript shows reads only in its clone, its temp directory, the
oracle (run) and the `speedchange` ROM sources, and no git-history, diff or
checkout call. The audit (2026-12-10) found no copied expression: the
real-time hide equals the old port's behaviour, forced by the oracle and the
item-5 mechanism, in a different form (a per-channel rise age). Verdict
PASS-WITH-CHANGES: the oracle-only row for the retrigger rule and this
record.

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

### Frozen save-state layout, v1–v30 (for conversion)

Written by the parent's preparation role from the old writers, in this
specification's vocabulary. Integers little-endian; a bool is one byte (0/1).
The APU channel block sits right after the component's 1-byte CGB flag and
before the output stage (f64 + 6×u32; in v1–v2 the two output queues follow).
Order: bool power (NR52 bit 7), P (channel 1), P (channel 2), W, N, T. Sizes:
v1–17 159 bytes, v18–21 161, v22–30 162, v31–42 165; each one byte longer when
T's edge tag is not 0.

- L, length (5): u16 maximum (64; 256 for the wave channel), u16 steps left,
  bool enable (NRx4 bit 6).
- E, envelope (8): u8 NRx2 bits 7-4, bool bit 3 (increase), u8 bits 2-0, u8
  volume, u8 period counter, bool step flag (the next event steps the volume),
  bool pending rail (raised with the step flag when the volume is already at
  its direction's rail; the next step moves it into the latch instead of
  stepping), bool rail latch.
- P, pulse (40 bytes v1–21, 42 v22–30): +0 bool on (NR52 status), +1 bool DAC
  on, +2 u8 duty, +3 u16 period, +5 L, +10 E, +18 u16 2 MHz cycles to the next
  tick (including the start delay), +20 u8 duty position, +21 u8 output latch
  (0/1), +22 bool silent until the first tick, +23 bool ticked since the
  trigger, +24 bool the last 2 MHz cycle was a tick, +25 (v22–30 only) u16
  start delay left (already inside +18). Then the sweep, 15 bytes (present
  but unused for channel 2): +0 u8 pace, +1 bool direction, +2 u8 step,
  +3..+5 timer bytes, +6 u16 shadow period, +8..+14 calculation state. v31
  inserts one byte (envelope restart hold) between the start delay and the
  sweep.
- W, wave (37): the same layout in every version.
- N, noise (32 bytes v1–21, 29 v22–30): +0 bool on, +1 bool DAC on, +2 L, +7 E,
  +15 u8 NR43 bits 7-4, +16 bool NR43 bit 3, +17 u8 NR43 bits 2-0, +18 u16
  14-bit counter, +20 u16 2 MHz cycles to the counter's next count. v1–21
  continue: +22..+25 four bools (counter runs while off, DAC on at the last
  trigger, last trigger with the DAC off, counted since the trigger), +26 bool
  counted in the last 2 MHz cycle, +27 u8 2 MHz count since power-on, +28 u8
  DMG start wait, +29 u16 LFSR, +31 u8 LFSR output bit. v22–30 continue: +22
  u8 one-shot realignment, then +23..+28 hold what v1–21 hold at +26..+31.
- T, trailer: +0 NR50, +1 NR51, +2 mute mask, +3 u8 sequencer step last taken
  (0-7), +4 u8 power-on window (0 none; 1 powered on with the bit high, first
  fall pending; 2 between the two falls), +5 u8 dot phase in the 1 MHz cycle,
  +6 u16 DIV counter as last sampled, +8 bool double speed, +9 (v18+) u8
  carried dot (power-on sets 1 in single speed, 0 in double; each leave from
  double speed subtracts 1; the next machine cycle settles it mod 2; v18–30
  count it in CPU cycles: carry it verbatim). Then u8 edge tag (0 none, 1
  fall, 2 rise), followed by an i8 offset ONLY when the tag is not 0 (this
  also holds for v31–v42). v31 inserts the PCM12 rise history before the tag.

Conversion is exact relative to the oracle: rewrite an old block into the
v31–v42 form (v<31: insert hold = 0 after each pulse's start delay and a
rise-history byte before the tag; v<22: insert start delay = 0 at pulse +25
and replace noise +22..+25 with realignment = 0; v<18: append the fresh
carried dot and tag 0; confirm fill values against an oracle state saved at
T = 0 on each model), then run the v31–v42 converter, and apply a pending
edge at load before the next 2 MHz cycle's channel clocks. The v36 trailer
byte +9 is the speed-switch carried dot.
