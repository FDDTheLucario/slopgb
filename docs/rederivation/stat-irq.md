# STAT interrupt engine: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: no (SameBoy `display.c`
`GB_STAT_update`, Expat). The old gambatte event engine is already gone; only
names, retired save-state slots and test comments remain, and
[inert-deletion.md](inert-deletion.md) removes them. Shared rules:
[README](README.md).

Paths are under `crates/slopgb-core/src/`.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| One STAT line: the selected mode source OR the LYC latch; IF on its 0→1 edge; a "no mode source" sentinel | stat_update.rs:4-93 | `GB_STAT_update`, stat_interrupt_line, `mode_for_interrupt == -1` | port |
| Per-dot driver: refresh the LYC latch, evaluate the line, raise IF | `ppu/stat_irq/reclock.rs:13-34, 56-65, 79`; `ppu/engine.rs:192-194` | `display.c:523` | port |
| The IRQ-facing mode by dot: OAM source on dots 0-3 of lines 1-143, none through the scan, line 0's carry, 3→0 at render end, none on the LCD-on line | ppu/stat_irq/reclock.rs:233-353; `ppu/mod.rs:434-445` | where `display.c` assigns `mode_for_interrupt` (fourteen line numbers cited) | port (reconstruction) |
| LYC source as a held latch | `ppu/mod.rs:456-462` | lyc_interrupt_line (name and latch shape; the instants are the line clock's) | port (shape) |
| Line 144's OAM pulse | ppu/stat_irq/reclock.rs:137-179 | `display.c:2160` | derived |
| FF0F read sees a window line's mode-0 rise two dots early | ppu/stat_irq/ff0f.rs:13-71; `interconnect/bus.rs:31-41` | "SameBoy-measured" | derived |
| Tests asserting against upstream | stat_update_tests.rs (8), `tests/gbtr` `kernel_pair_matches_sameboy_target` | `display.c` line numbers; a SameBoy target | to re-anchor |

Clean already: `ppu/stat_write.rs` (FF41/FF45/LCD on-off placed on the line,
row-cited), the staged CGB FF41 write (in the engine file of the table above), and every
instant that comes from `ppu/line_clock.rs`.

In the preparation base the staged CGB FF41 write went with the engine file
(it shared that file's state); `stat_write.rs` and `line_clock.rs` reach the
engine's enables, LYC latch, mode source and line level only through the
entry points of `ppu/stat_engine.rs`, which must be implemented so those two
files keep working unchanged.

Live: all of it. The FF0F read arm is live for exactly one ROM: with a raw
read only `gambatte/window/m2int_wxA5_m0irq_2` fails (executed by the code
review of 2026-12-07, code-review-433a06a0 in the main checkout's
target/scratch).

## Behaviour to preserve

The dot at which IF bit 1 sets, for every combination of enables, LYC, mode
and mid-line FF41/FF45/FF40 writes; which rises are blocked by a source
already holding the line high.

## Acceptance

The [gate](README.md#acceptance-gate). Specific: oracle differential on the
IF-set instants over `gambatte/{miscmstatirq (279), lycEnable (225), m1 (170),
m0enable (167), m2enable (120), ly0 (96), m2int_m0irq (72),
lcdirq_precedence (62), lyc153int_m2irq, lycm2int, m0int_*, lycint_*}`,
mooneye `acceptance/ppu/*`, wilbertpol `gpu/*`, the gbmicrotest `int_*`,
`stat_write_glitch_*` and `line_144_oam_int_*` files; `tests/game_quirks.rs`
(Mr. Do!, Road Rash, both Pinball kernels). Fuzzer: random FF41, FF45 and
FF40 writes at random dots with random SCX and objects; 20 000 frames per
model, both speeds.

## Clean-room procedure

Allowed: Pan Docs `STAT.md` (the single line, its rising edge, blocking),
`Interrupt_Sources.md`; the hwtests assembly of the directories above;
mooneye, wilbertpol and gbmicrotest sources;
`docs/hardware-state/line-start-timeline.md`; oracle runs. Forbidden:
SameBoy `Core/display.c`, `gb.h`; the text of the port files
named in the table's Where column and their tests.

## Evidence map

| Behaviour | Hardware evidence | Status |
|---|---|---|
| The sources are OR-ed and only a rising edge interrupts | Pan Docs `STAT.md`; mooneye `stat_irq_blocking`, `stat_lyc_onoff`; `tests/game_quirks.rs` Pinball LYC kernel | pinned |
| Rise instants of the OAM, LYC, mode-1 and VBlank sources | the derived timeline (`tests/line_clock.rs` rungs) | derived already |
| Mode-0 rise instant per SCX, objects, window | gbmicrotest `hblank_int_scx0-7`, `_if_b/c`; `m2int_m0irq*`; mooneye `intr_2_mode0_timing*` | pinned two-sided |
| Where the OAM source *falls* (it holds for the first dots of the line, not for all of mode 2) | `m2enable/late_enable_{1,2}` [dmg08] bracket the drop to `p (2, 6]`; no CGB row is named | **weak on CGB**: task 1 finds the rows in `m2enable/` and `miscmstatirq/` or marks it |
| Line 0: the mode-1 level carried, then the OAM source | `m1/m2m1irq_ifw_2`, `m2enable/late_enable_ly0_{1,2}`, `enable_display/enable_display_ly0_m2irq` | pinned |
| Line 144's OAM pulse, and no such pulse on lines 145-153 | mooneye `vblank_stat_intr-GS`/`-C`; gbmicrotest `line_144_oam_int_{b,d}` | pinned |
| No mode source on the LCD-on line | `enable_display/*` (184) | pinned |
| FF41 write glitch on DMG | gbmicrotest `stat_write_glitch_*`; Road Rash kernel | pinned (already clean) |
| The window line's mode-0 rise seen two dots early by an FF0F read | `window/m2int_wxA5_m0irq_{1,2}`, `m2int_wxA6_m0irq_{1,2}` | pinned by one failing row; the *mechanism* is missing |

## Design

Source levels as functions of the line clock, the way the FF41 read already
is.

- `stat_sources(line, dot, render_end) -> {oam, mode0, mode1, lyc}`: four
  levels, each an interval on the line with rise and fall instants that cite
  their rungs. The "no mode source" state is not a state: it is the part of
  the line where none of the three mode intervals is open.
- The line is `OR(enable_i AND source_i)`. The engine keeps one bit, the
  line's previous level, and sets IF when it goes 0→1 on a dot tick or on a
  register write that lands.
- FF41 and FF45 writes re-evaluate the line at their landing instant
  (already how `stat_write.rs` works).
- **The FF0F read arm goes away by placing the rise correctly.** The one ROM
  that needs it says the mode-0 source of a window line rises two dots
  before the instant the engine uses. The derivation places that rise on the
  line clock from the `wxA5`/`wxA6` pairs; if the placed rise passes both
  rungs of both pairs with a raw read, the read-side arm is deleted. If it
  does not, the arm stays, documented as a compensation with its one row.

## Migration

1. Fuzzer and IF-instant observables; mutation census for the OAM fall.
2. Specification of the four intervals per model and speed.
3. Implementation as pure functions in `ppu/line_clock.rs` plus a small
   driver, behind `SLOPGB_STATIRQ=port`; differential clean; default
   flipped; the switch deleted. The port itself is already removed in the
   preparation commit: `ppu/stat_engine.rs` holds only the entry points,
   with their contracts, and the two save-state holes.
4. Save states: the engine's portions of the PPU stream (the two
   `todo!("rederive: stat-irq state")` holes in `ppu/state.rs`) keep
   loading; the line's level bit maps exactly and anything recomputable
   from `(line, dot)` is skipped. One `STATE_VERSION` bump.

## Specification

Written 2026-12-07 by the specification role, from the evidence of
[Clean-room procedure](#clean-room-procedure) plus furrtek's DMG-CPU B die
schematics (`DMG-CPU-Inside/Schematics`, pages 2, 21, 28 and 29, read
directly), with the instants of `docs/hardware-state/line-start-timeline.md`
and replays against the oracle. Cell names (`SUKO`, `RUTU`, ...) are the
schematic's labels, quoted only to locate the evidence; they are not names
for code. Row tables: [stat-irq/](stat-irq/) (columns explained in
[How this was checked](#how-this-was-checked)).

### The mechanism

The STAT interrupt is one gate and one flip-flop.

- **The line.** Page 21: an and-or-invert cell (`SUKO`, then two inverters,
  INT\_STAT) forms the OR of four (enable, source) pairs. Nothing latches
  between the sources and the line: it is a level that follows its inputs.
- **The flag.** Page 2: IF bit 1 (`LALU`) is a flip-flop clocked by
  INT\_STAT with its D input tied high; an FF0F write and the CPU's
  acknowledge drive its asynchronous set and reset. The flag sets on a rising
  edge of the line and on nothing else, so a source that rises while another
  holds the line high sets nothing: the blocking of Pan Docs
  `Interrupt_Sources.md` needs no rule of its own. The VBlank flag (`LOPE`) is
  the same cell clocked by the vblank latch below: VBlank IF and the mode-1
  source rise together.
- **The sources are line-clock signals, not decodes of the FF41 mode bits.**
  The line clock (`TALU`) has a 4-dot period (it steps the line's 114-step
  counter). Two of its edges, 2 dots apart, carry every line-start event:
  - the *line-start pulse* (`RUTU`): a flip-flop on the first edge, high for
    one period (4 dots); it also steps the LY counter;
  - the *vblank latch* (`POPU`): takes "LY ≥ 144" on the rising edge of a copy
    of the pulse delayed by half a period (`NYPE`), so it changes 2 dots after
    the pulse rises, and only at the starts of lines 144 and 0.
- **OAM source** = line-start pulse AND NOT vblank latch (`TAPA`). It is not
  mode 2: a 4-dot pulse on lines 1..143, a 2-dot one on line 144 (the latch
  sets inside the pulse), none on 145..153, and on line 0 the pulse's second
  half (the latch clears inside it).
- **Mode-1 source** = the vblank latch.
- **Mode-0 source** = the pixel counter at its end value (`XUGU`: bits 0, 1, 2,
  5, 7, i.e. 167) with no object fetch pending (`FEPO`), AND NOT the vblank
  latch (`TARU`). It falls when the next line's start resets the pixel counter
  (`ATEJ`, derived from the line-start pulse in the OAM-scan logic, pages 28
  and 29) and, after line 143, when the vblank latch sets.
- **LYC source** = the LY/LYC comparator (`PALY`) registered on the line clock
  (`ROPO`, clocked by `TALU`): it changes at most once every 4 dots.
- **Enables**: four flip-flops loaded by an FF41 write (`RUGU`, `REFE`,
  `RUFO`, `ROXE`).

The CGB has no die schematic in the evidence; its rows fit the same structure
at the instants below, and the tables say where the two differ.

**Why this structure and not the others the rows allow.**

| Alternative | Rejected by |
|---|---|
| OAM source = mode 2, or "the first dots of mode 2" as a decoder state | The source ends 4 dots after it rises (constant 2) while FF41 reads mode 2 for about 80; line 144's 2-dot pulse and line 0's late one (constant 3) fall out of one 4-dot pulse gated by one latch that changes 2 dots into it, where a decoder needs a rule for each. |
| One "mode for interrupt" state selecting a single mode source | The die ORs four independent pairs. Overlapping sources are what the rows measure: the mode-0 source handing over to the LYC match (`miscmstatirq/lycstatwirq_trigger_m0_late_*`), the line-144 OAM pulse into mode 1 (`m1/m2m1irq_ifw_*`), mooneye `stat_irq_blocking`. |
| The line sampled once per dot, an edge detector on the sampled copy | Line 0's OAM rise is visible to a read on its own dot (`lcd_offset/offset2_lyc99int_m2irq_count_2`), a CGB FF41 disable landing on that dot still prevents it (`m2enable/disable_ly0_1` [cgb04c]), and one landing on the dot of a mode-0 rise does not (`m0enable/disable_2` [cgb04c]). No single sampling point inside a dot gives all three; a level, an edge-clocked flag and the in-dot order below do. |
| LYC compared on every dot | The die registers it on the line clock. The single-speed CGB rows need the 4-dot cadence (constant 9: 32 runs depart with a per-dot compare); every DMG write lands on the same phase of the cadence, so the DMG rows fit either. Double speed: [Oracle-only behaviours](#oracle-only-behaviours). |
| Line-0 and line-144 events as separate timers | One latch clocked 2 dots after the pulse gives line 0's OAM rise, line 144's mode-1 and VBlank rise, the 2-dot line-144 pulse and no pulse on 145..153, all on dot 2 (constant 3). |

### Coordinates and the order inside a dot

`d` is the timeline's PPU dot ("the same split, seen from the PPU"): `d = p −
2` in single speed and `d = p − 1` in double speed, `p` the timeline's sample
instant (`p = 0`: LY changes). An M-cycle whose sample is `p_s` sees dot
`d_s` and every event of that dot, but not its own write. Every source instant
below is the same dot at both speeds unless the table gives two values. On the
LCD-on line, `k` counts dots from the start of the enabling M-cycle (a read in
the M-cycle starting `k` dots after it sees dot `k`); line 1's dot 0 is
`k = 452` (the timeline's LCD-on table).

The events of one dot, in order. Changes in one step change the line once; it
is an edge only if the line was low before the step and high after it.

1. Line-clock edge: the OAM pulse's edges; at a line start the mode-0
   source's fall (single speed); the DMG LYC register.
2. The mode-0 rise.
3. The CGB LYC register.
4. An FF0F write landing.
5. The vblank edge (dot 2 of lines 0 and 144): the vblank latch and the OAM
   and mode-0 terms it gates, **in one step with** a single-speed CGB FF41
   write landing on this dot. On other dots that write lands here alone.
6. A double-speed CGB FF41 write landing.
7. The CPU's sample (reads; the dispatch and HALT checks of
   [interrupts-halt-stop](interrupts-halt-stop.md)).
8. The DMG FF41 write of the M-cycle whose sample is this dot.

An FF45 value is taken by the comparator from the start of its "seen" dot.

### Sources

| Source | Lines | Rises | Falls |
|---|---|---|---|
| OAM | 1..143 | dot 0, step 1 | dot 4, step 1 |
| OAM | 144 | dot 0, step 1 | dot 2, step 5 (vblank edge) |
| OAM | 0, not the LCD-on line | dot 2, step 5 (vblank edge) | dot 4, step 1 |
| OAM | 145..153; the LCD-on line | never | — |
| Mode 1 | 144..153 and 0 | line 144 dot 2, step 5 | line 0 dot 2, step 5 |
| Mode 0 | 0..143, no objects or window on the line | `254 + SCX mod 8`, step 2 | single speed: next line dot 2, step 1; double speed: next line dot 1; line 143: line 144's vblank edge |
| Mode 0 | the LCD-on line | `k = 252 + SCX mod 8` | line 1 as above |
| Mode 0 | lines with objects or a window | the pixel pipeline's end instant, an input from [ppu-pipeline](ppu-pipeline.md) / [ppu-window](ppu-window.md) | as above |
| LYC | every line | the register, below | the register |

`SCX mod 8` is the fine scroll the line's pixel pipeline uses.

**The LYC register** takes `LY' == LYC'` on dots `d ≡ 2 (mod 4)`
(single speed, both models; step 1 on DMG, step 3 on CGB):

- `LY'` is line `L` from dot 2 of line `L` (the register on the previous
  line's dot 454 still sees that line). Line 153: 153 at its dots 2 and 6, 0
  from dot 10. The LCD-on line: 0 throughout.
- `LYC'` takes an FF45 write from its "seen" dot: DMG `d_s + 1` (the write
  lands after the sample; the register's next dot is `d_s + 2`); CGB single
  speed `d_s + 3`; CGB double speed `d_s + 2`. With the LCD off FF45 does not
  reach it.
- Double speed (oracle only, below): the register takes the compare on every
  dot except dots 455, 0 and 1 of every line (the ending line's result is held
  to dot 2) and dots 7, 8 and 9 of line 153 (153 seen to dot 6, 0 from
  dot 10).

### Writes

- **FF41, DMG**: lands on `d_s`, step 8. For an instant before the value lands
  all four enables are set: if the line was low with the old enables and any
  source is up, the flag sets; leaving that instant never raises it (Pan Docs
  `STAT.md`, "Spurious STAT interrupts", which calls it one M-cycle; the rows
  allow less than a dot, constant 15).
- **FF41, CGB**: single speed on `d_s + 2`, step 5; double speed on
  `d_s + 1`, step 6. No all-enabled instant.
- **FF0F** (owned by [interrupts-halt-stop](interrupts-halt-stop.md); stated
  for the interface): lands on `d_s + 1`, step 4, on DMG and CGB at both
  speeds. A clear there removes a rise of dot `d_s + 1` and not one of
  `d_s + 2`.
- **LCD off** (FF40 bit 7 cleared): the OAM, mode-1 and mode-0 sources drop;
  the LYC register keeps its value (the line clock stops), taken as FF41 bit 2
  reads when the LCD goes off; FF41 writes change the line at once, with the
  edge and all-enabled rules above.
- **LCD on**: the enabling M-cycle compares LYC with 0, a rise only from "no
  match"; through the LCD-on line the register compares against 0 on the same
  cadence (dots `k ≡ 2 (mod 4)`); no OAM pulse; mode 0 at `k = 252 + SCX mod 8`.

**State a save state carries** (guidance for Migration step 4): the four
enables, the LYC register's bit, `LYC'` with an FF45 value not yet seen,
and a CGB FF41 value not yet landed. The line's level is a function of these
and the line clock; storing it as one bit, as the plan says, is equivalent.

### Constants

"Lands `n`" is the dot a write takes effect on and "seen `n`" the dot the LYC
register can first take an FF45 value, both computed from the write's sample
by [Writes](#writes); every row's samples and landing dots are in
[stat-irq/rungs.tsv](stat-irq/rungs.tsv). Rows are gambatte `hwtests` unless
named, `[dmg08]` / `[cgb04c]` the capture, `out` its value. The census column
counts the runs whose IF bit 1 departs from the oracle before the print
routine when the constant moves (`−` / `+` one dot, or the named change;
[stat-irq/constant_census.tsv](stat-irq/constant_census.tsv) lists them).

| # | Constant | Value | Below (the old side holds) | Above (the new side holds) | Census | Status |
|---|---|---|---|---|---|---|
| 1 | OAM pulse rise, lines 1..144 | dot 0 | read at dot −1 clear: `lcd_offset/offset1_lyc99int_m2irq_count_1` (`p = 1`, lines 1..152), `offset1_lyc99int_m2irq_count_ds_1` (`p = 0`) | read at dot 0 set: `m2int_m2irq/m2int_m2irq_2` [dmg08, cgb04c] (`p = 2`), `m2int_m2irq_ds_2` (`p = 1`) | −: 13, +: 342 | two-sided, both speeds |
| 2 | OAM pulse fall, lines 1..143 (pulse 4 dots) | dot 4 | an OAM enable landing 3 fires: `m2enable/late_enable_lcdoffset3_1`, `late_enable_ds_1` | landing 4 does not: `late_enable_lcdoffset2_2`, `late_enable_ds_lcdoffset1_2`; DMG `late_enable_{1,2}` (landing 0 fires, 4 does not) | −: 4, +: 17 | two-sided, both speeds; DMG `(0, 4]` |
| 3 | The vblank edge: line 144 (OAM pulse ends, mode 1 and VBlank rise, line 143's mode 0 ends) and line 0 (mode 1 ends, OAM pulse rises) | dot 2, step 5 | line 144, landing 1 still meets the OAM pulse / mode 0: `m1/ly143_late_m2enable_ds_1`, `ly143_late_m0enable_ds_1`, `ly143_late_m0enable_lcdoffset1_1`; line 0, landing 1 still meets mode 1: `m1/m1irq_late_enable_lcdoffset1_1`, `m1irq_late_enable_ds_1`; reads at dot 1: `lcd_offset/offset3_lyc99int_m2irq_count_1` (line-0 OAM clear), `offset3_lyc99int_m2irq_count_2` (line 144: OAM set, VBlank clear) | landing 2 does not: `ly143_late_m2enable_ds_lcdoffset1_2`, `ly143_late_m{0,2}enable_2` [cgb04c], `m1irq_late_enable_2` [cgb04c], `m1irq_late_enable_ds_lcdoffset1_2`; reads at dot 2 set: `offset2_lyc99int_m2irq_count_2`, `ly0/lycint152_m2irq_ds_2`, `m1/lycint143_m1irq_ds_2` | line 0 −: 18, +: 20; line 144 −: 37, +: 21; mode 1 ending a step earlier than the OAM rise: 12 (`lcdirq_precedence/m2irq_ly00_lcdstat30` [both], `m2enable/late_m1disable_ly0_{2,3}`) | two-sided, both speeds |
| 4 | Line-0 OAM pulse fall | dot 4 | landing 3 fires: `m2enable/late_enable_ly0_ds_1` | landing 4 does not: `late_enable_ly0_ds_lcdoffset1_2`, `late_enable_ly0_lcdoffset2_2`; DMG `late_enable_ly0_2` | −: 2, +: 6 | two-sided in double speed; `(0, 4]` in single speed |
| 5 | A single-speed CGB FF41 write landing on the vblank edge is one step with it | step 5 | landing before the edge, `m2enable/late_m1disable_ly0_2` [cgb04c] (`out0`, STAT `30` → `20`) and `m1/m1irq_late_enable_2` [cgb04c] would raise the flag | landing after it, `m2enable/disable_ly0_1` [cgb04c] (`out0`, STAT `20` → `00`) would | before: 10, after: 4 | two-sided |
| 6 | A double-speed CGB FF41 write lands after the vblank edge | step 6 | in one step with it, `miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2` (`outE2`, STAT `10` → `50` landing 2, LYC 0 matched) would read `E0` | — | one step: 1 | one-sided, one row |
| 7 | Mode-0 rise, bare line | `254 + SCX mod 8`, step 2 | SCX 0: an FF41 disable landing 250 prevents it, `m0enable/disable_1` [cgb04c]; SCX 1: landing 254 prevents it, `disable_scx1_1` [cgb04c]; SCX 4: an FF0F clear landing 257 leaves it, `m2int_m0irq/m2int_m0irq_scx4_ifw_1` [dmg08, cgb04c] | SCX 0: landing 254 is too late, `m0enable/disable_2` [cgb04c] `out2`; SCX 3: the clear landing 257 removes it, `m2int_m0irq_scx3_ifw_2` [dmg08, cgb04c]; double speed `m0enable/disable_ds_{1,2}` (landing 253 / 255), `m2int_m0irq_scx{3,4}_ifw_ds_*`; the timeline's D1 ladder | −: 123, +: 138 | two-sided, both models and speeds |
| 8 | Mode-0 fall at the next line's start | single speed dot 2, step 1 (before the LYC register); double speed dot 1 | single: landing 1 fires, `m0enable/late_enable_lcdoffset1_1`; double: landing 0 fires, `late_enable_ds_lcdoffset1_1` | single: landing 2 does not, `late_enable_2` [cgb04c]; double: landing 1 does not, `late_enable_ds_2`, `miscmstatirq/lycstatwirq_trigger_m0_late_ly44_lyc44_08_40_ds_3` (`outE2`); after the LYC register the next line's match would not be an edge: `lcdirq_precedence/lycirq_ly44_lcdstat48` [both], `miscmstatirq/lycwirq_trigger_m0_late_ly44_lyc45_*`, `m0enable/enable_before_lycint_*` | single −: 1, +: 66, after the register: 64; double −: 1, +: 2 | two-sided, both speeds; the single-speed lower side and the double-speed lower side are one row each |
| 9 | LYC register phase and cadence (single speed) | dots `≡ 2 (mod 4)`; the line's own compare on dot 2 | on dots `≡ 1`: 1318 runs depart, among them every `lcd_offset/offset{1,2,3}_lyc*` row (the LYC dispatch on four grids, the timeline's "LYC interrupt rise" table) and `lycint_lycirq/lycint_lycirq_{1,2}` | on dots `≡ 3`: 218 depart; on every dot: 32, e.g. `lycEnable/late_ff45_enable_1`, `ff45_enable_weirdpoint_{3,4}`, `lyc0_ff45_enable_weirdpoint_{3,4}` [cgb04c] | −: 1318, +: 218, every dot: 32 | two-sided |
| 10 | FF45 seen | DMG `d_s + 1`; CGB `d_s + 3`, double speed `d_s + 2` | one dot earlier departs: `lycEnable/ff45_enable_weirdpoint_{2,3,4}`, `late_ff45_enable_{1,2}`, `lycEnable/late_ff45_enable_after_m2int` [cgb04c]; double speed `ff45_enable_weirdpoint_ds_lcdoffset1_{2,4}`, `late_ff45_enable_ds_lcdoffset1_2` | one dot later departs: `ff45_enable_weirdpoint_lcdoffset1_{1,2,3}`, `late_ff45_enable_lcdoffset1_1`, `lyc153_late_ff45_enable_lcdoffset1_1`; double speed `ff45_disable_ds_1`, `ff45_enable_weirdpoint_ds_{1,3}` | single −: 36, +: 7; double −: 5, +: 27 | two-sided on CGB; the DMG value fits constant 9's cadence at either `d_s + 1` or `d_s + 2` |
| 11 | LYC register against a mode-0 rise on the same dot | DMG register first; CGB mode 0 first | DMG: `m0enable/lycdisable_ff45_3` [dmg08] (`out2`: LYC `FF` taken on the SCX-0 rise's dot leaves a gap) | CGB: `m0enable/lycdisable_ff45_2` [cgb04c] (`out0`: the same dot leaves none) | 1 each | one row each side |
| 12 | Line 153: the comparator sees 153 to dot 6, 0 from dot 10 | dots 6 / 10 | 153 at 6: `lycEnable/lyc153_late_ff45_enable_4` [dmg08] (`outE2`), `lyc153_late_ff45_enable_3` [cgb04c], `lyc153_late_ff45_enable_lcdoffset1_1`; an established match still up at 9: `lyc153_late_ff41_enable_lcdoffset1_1`, `_ds_1`, DMG `lyc153_late_ff41_enable_2` (landing 8) | not 153 from 10: `lyc153_late_ff45_enable_5`, `lyc153_late_ff45_enable_4` [cgb04c] (`outE0`), `lyc153_late_ff41_enable_2` [cgb04c] (landing 10); 0 from 10: `lycEnable/lyc0_ff45_disable_{1,2,3}` (DMG `E0 E0 E2`, CGB `E0 E2 E2`), `lyc0_ff45_disable_ds_{1,2}`; `ly0/lycint152_lyc0irq_*`, gbmicrotest `line_153_lyc0_*` | none at 6: 5; 0 from 6: 54; 0 from 14: 52 | two-sided, both models |
| 13 | FF41 write landing | DMG `d_s` (step 8); CGB `d_s + 2` (step 5), double speed `d_s + 1` (step 6) | one dot earlier departs: CGB `m0enable/disable_2`, `late_enable_2`, `lycEnable/lyc153_late_ff41_enable_2` [cgb04c]; double speed `m0enable/late_enable_ds_2`, `m1/ly143_late_m{0,2}enable_ds_lcdoffset1_2` | one dot later departs: DMG `m0enable/disable_scx{3,7}_2`, `lycdisable_ff41_scx3_2` [dmg08], `miscmstatirq/m0statwirq_scx3_1`; CGB `m0enable/disable_scx1_1`, `late_enable_lcdoffset1_1`, `m2enable/disable_ly0_1` [cgb04c]; double speed `m0enable/disable_ds_1`, `m1/ly143_late_m0enable_ds_1` | DMG +: 4; CGB −: 29, +: 13; double −: 12, +: 33 | two-sided (DMG: the later side; earlier than its own sample is not a write) |
| 14 | FF0F write landing (interface) | `d_s + 1`, step 4, all models and speeds | one dot earlier departs: `m2int_m0irq/m2int_m0irq_scx3_ifw_{2,4}` [dmg08, cgb04c], `m2int_m0irq_scx3_ifw_ds_2` | one later: `m2int_m0irq_scx4_ifw_{1,3}`, `ly0/lycint152_lyc{0,153}irq_ifw_1` [dmg08, cgb04c], gbmicrotest `lyc1_int_if_edge_c`, double speed `m1/m2m1irq_ifw_ds_1`, `m2int_m0irq_scx4_ifw_ds_1` | DMG −: 2, +: 8; CGB −: 2, +: 6; double −: 1, +: 5 | two-sided |
| 15 | DMG FF41 all-enabled instant, shorter than a dot | an instant | without it 362 runs depart: gbmicrotest `stat_write_glitch_*`, `m2enable/disable_ly0_1` [dmg08] (`out2`), `lycEnable/lcdoff_lycirqen_4` [dmg08] (`outE2`, `E0` on cgb04c), `enable_display/*` [dmg08] | held one dot: `m0enable/lycdisable_ff41_scx3_2` [dmg08] departs; one M-cycle (Pan Docs' wording): 19, e.g. `m2enable/late_m1disable_ly0_2`, `lycEnable/lyc153_late_m1disable_2` [dmg08] | off: 362; 1 dot: 1; 4 dots: 19 | two-sided |
| 16 | LCD-on line mode-0 rise | `k = 252 + SCX mod 8` | one dot earlier departs 14 runs: `enable_display/ly0_m0irq_scx1_1`, `frame0_m0irq_count_scx3_ds_*` | one later departs 17 before the print (and 64 after): `enable_display/ly0_m0irq_scx0_2`, `frame0_m0irq_count_scx2_ds_*`; gbmicrotest `int_hblank_{incs,nops}_scxN` (dispatch at `k` = 252 / 256 / 260) | −: 14, +: 17 | two-sided |
| 17 | LCD off freezes the LYC register; LCD on compares with 0 | — | `lycEnable/lcdoff_lycirqen_{1,2,3}`; `enable_display/lcdcenable_lyc0irq_{1,2}`; mooneye `stat_lyc_onoff` | gbmicrotest `lcdon_to_lyc{1,2,3}_int`, `lyc_int_halt_{a,b}` | not perturbed | pinned by the rows, checked in the base run |

### Evidence table

| Behaviour | Evidence | Status |
|---|---|---|
| One line: OR of four (enable AND source) pairs; IF bit 1 on its rising edge only; a source rising under a high line sets nothing | DMG-CPU B pages 21 (`SUKO` → INT\_STAT) and 2 (`LALU` clocked by INT\_STAT); Pan Docs `Interrupt_Sources.md`, "STAT blocking"; mooneye `acceptance/ppu/stat_irq_blocking` (header: pass DMG ABC, MGB, CGB, AGB, AGS); `m1/m2m1irq_ifw_*` | pinned (die and rows) |
| OAM source = 4-dot line-start pulse gated by the vblank latch | die page 21 (`RUTU`, `TAPA`, `TOLU`); constants 1, 2 | pinned two-sided |
| Line 144: 2-dot OAM pulse ending on the vblank edge; mode 1 and VBlank IF on that edge; no OAM pulse on 145..153 | die (`POPU` clocked by `NYPE`; `LOPE` clocked by the latch); constant 3; mooneye `vblank_stat_intr-GS`, `misc/ppu/vblank_stat_intr-C`; gbmicrotest `line_144_oam_int_{a..d}` | pinned two-sided |
| Line 0: mode 1 ends and the OAM pulse's second half starts on the vblank edge, as one change | constants 3, 4, 5; `m2enable/disable_by_m1enable_ly0_*`, `late_m1disable_ly0_*` | pinned two-sided |
| Mode-0 rise on a bare line, `254 + SCX mod 8` | constant 7 | pinned two-sided |
| Mode-0 source falls at the next line's start, before the LYC register; one dot earlier in double speed | constant 8 | pinned two-sided |
| LYC source registered every 4 dots in single speed | die (`ROPO` on `TALU`); constants 9, 10 | pinned two-sided on CGB; DMG rows fit any cadence |
| LYC register against a mode-0 rise on one dot: DMG register first, CGB mode 0 first | constant 11 | pinned, one row each side |
| Line 153's comparator: 153 to dot 6, 0 from dot 10 | constant 12; the timeline's line-153 table | pinned two-sided |
| FF41 landing: DMG on the sample's dot, CGB two dots on (one in double speed); single speed in one step with the vblank edge, double speed after it | constants 5, 6, 13; the timeline's D3 | pinned two-sided; the double-speed order one-sided (one row) |
| FF0F landing one dot after the sample's dot (interface) | constant 14 | pinned two-sided |
| DMG FF41 write: all enables set for less than a dot | constant 15; Pan Docs `STAT.md`; `tests/game_quirks.rs` Road Rash kernel (not run in this session) | pinned two-sided |
| LCD on / off | constants 16, 17 | pinned |
| Mode-0 rise on object and window lines | the pixel pipeline's instant | an input; the window line's FF0F read arm is task 3 (fable recommended, open) |
| Double-speed LYC register on every dot | the oracle | oracle only |
| MGB, SGB, SGB2, DMG 0 = DMG rules; CPU CGB E and AGB = CPU CGB C rules | [Models](#models) | DMG family and CGB E/AGB at M-cycle resolution from rows; below that oracle only |

### Oracle-only behaviours

| Behaviour | What the oracle does | Why no row fixes it | What would settle it |
|---|---|---|---|
| Double-speed LYC register | takes the compare on every dot, with the holds of [Sources](#sources) | the 4-dot cadence (the die's, and single speed's) meets every double-speed row as well: with it 10 runs depart from the oracle (`lycEnable/ff45_enable_weirdpoint_ds_4`, `lyc153_late_ff45_enable_ds_4`, `lycwirq_trigger_ly00_stat50_ds_2`, `miscmstatirq/lycwirq_trigger_m0_late_ly44_lyc45_ds_4`, ...), each by one dot on one M-cycle and none at a verdict read | a CGB ROM in double speed that writes a matching LYC seen on a dot `≡ 0 (mod 4)` and reads FF0F on the next two M-cycles: the cadence sets the flag one M-cycle later than the oracle |
| The LYC value LCD off freezes, in the first dots of a line | FF41 bit 2 as it reads at that instant | no row switches the LCD off there (the timeline's "Not derived in this pass") | a ROM switching the LCD off on dots 0..2 of a line with LYC = the ending line, then writing STAT = `40` |
| DMG 0 | the DMG rules | mooneye `stat_irq_blocking`'s header records a fail on DMG 0; no DMG 0 capture says how | a DMG 0 trace of `stat_irq_blocking` |
| Sub-M-cycle instants on CPU CGB E and the AGB | the CPU CGB C rules | only aligned-grid captures exist for those revisions (the timeline's "CGB E and the AGB") | shifted-grid (`lcd_offset`-style) captures on a CPU CGB E |

### Models

The oracle's STAT engine has no per-revision term: MGB, SGB, SGB2 and DMG 0
follow the DMG rules, CPU CGB E and the AGB the CPU CGB C rules. Checked by
replaying the specification over 3352 runs of the gambatte families above on
those models and 350 mooneye `acceptance/ppu` and wilbertpol `gpu` runs
([stat-irq/family_check.tsv](stat-irq/family_check.tsv)): every M-cycle
agrees except the window-and-object row below.

### Test-ROM families

Every named family's runs, replayed (the departures column of
[stat-irq/family_check.tsv](stat-irq/family_check.tsv)). "Predicts" means the
IF bit 1 the specification gives equals the oracle's on every M-cycle of the
run, and the oracle passes the row.

| Family | ROM × model runs (dmg, cgb) | Predicted | Not predicted |
|---|---|---|---|
| `gambatte/miscmstatirq` | 279 | all | — |
| `gambatte/lycEnable` | 225 | all | — |
| `gambatte/m1` | 170 | all | — |
| `gambatte/m0enable` | 167 | 166 | `enable_wxA6_2x_spxA7_ds_1` [cgb04c]: a WX 166 window and objects at X 167 move the mode-0 rise, which the replay takes from the bare-line rule; the instant is the pixel pipeline's (input), not this mechanism's |
| `gambatte/m2enable` | 120 | all | — |
| `gambatte/ly0` | 96 | all | — |
| `gambatte/m2int_m0irq` | 72 | all | — |
| `gambatte/lcdirq_precedence` | 62 | all | — |
| `gambatte/lyc153int_m2irq` | 16 | all | — |
| `gambatte/lycm2int` | 18 | all | — |
| `gambatte/m0int_*` (`m0irq`, `m0stat`, `m3stat`) | 22 | all | — |
| `gambatte/lycint_*` (`ly`, `lycflag`, `lycirq`, `m0stat`) | 28 | all | — |
| `gambatte/lyc0int_m0irq` | 6 | all | — |
| also: `gambatte/enable_display`, `lcd_offset`, `m2int_{m0stat,m2irq,m2stat,m3stat}` | 184, 62, 38 | all | — |
| mooneye `acceptance/ppu/*` | 24 | all | — |
| wilbertpol `acceptance/gpu/*` | 116 | all | — |
| gbmicrotest `int_*` | 45 | all | — |
| gbmicrotest `stat_write_glitch_*` | 15 | all | — |
| gbmicrotest `line_144_oam_int_*` | 4 | all | — |
| gbmicrotest `lcdon_*`, `*_if_*`, `lyc*`, `oam_int*`, `vblank2*`, `hblank_int*` | 148 | all | — |
| `tests/game_quirks.rs` (Mr. Do!, Road Rash, both Pinball kernels) | — | not checked | the kernels live under `crates/` and the game ROMs are not in the bundles; outside this role's reads |

The window line's FF0F read arm (`window/m2int_wxA5_m0irq_2`) is outside
these families and is task 3.

### How this was checked

A replay of this specification over the oracle's per-M-cycle trace
(`obs_trace --dump`), written in the specification session's scratch
directory (`target/specscratch/`, not part of the tree). For each run it
places every M-cycle on the PPU dot its sample sees (from the LY transitions
and the grid named by the ROM, or from the LCD-enable write), feeds the run's
FF40, FF41, FF43, FF45 and FF0F writes through [Writes](#writes), takes the
CPU's acknowledges from the trace, simulates the sources dot by dot with the
in-dot order above, and compares the predicted IF bit 1 with the oracle's on
every M-cycle. The mode-0 rise is the bare-line rule, so lines with objects
or a window are not checked. 1917 runs on DMG and CPU CGB C, about 118
million M-cycles; 1 departs, the row above.

- [stat-irq/family_check.tsv](stat-irq/family_check.tsv): per ROM × model,
  the M-cycles compared, the departures, and the first departure (scope:
  the whole trace, or to the gambatte print routine for the other models).
- [stat-irq/rungs.tsv](stat-irq/rungs.tsv): per gambatte row of the named
  families, the expected value, the last FF41 / FF45 / FF0F writes before the
  verdict read with their sample `p` (past 455 is the next line's
  `p − 456`; `ds` marks double speed) and landing or seen dot, and the verdict
  read.
- [stat-irq/constant_census.tsv](stat-irq/constant_census.tsv): per
  perturbation of a constant, the runs whose IF bit 1 departs from the oracle
  before the print routine, and those departing only after it. A departure
  is not always a verdict change: it is a change an FF0F read or a dispatch
  could see, which the oracle differential (G8) would flag.
- ROM paths are relative to `test-roms/game-boy-test-roms-v7.0/`.

## Tasks

```xml
<plan goal="STAT interrupt line as OR of four source intervals on the derived line clock">
  <task id="1" model="opus" deps="none">
    <do>STAT fuzzer; IF bit 1 set instants in the oracle trace; mutation census of the OAM-source fall and the line-144 pulse</do>
    <test>stat_fuzz_matches_oracle on the unmodified tree; stat_pin_census.tsv</test>
    <done>the CGB rows that bracket the OAM fall are named, or the fall is marked oracle-only on CGB</done>
  </task>
  <analysis id="2" model="opus" deps="1">
    <do>write the four source intervals per model and speed from the line clock and the m2enable, m1, m0enable, lycEnable and miscmstatirq rungs</do>
    <done>specification table: rise and fall of each source with its bracketing rows</done>
    <why>most instants are already derived; this assembles them and adds the falls</why>
  </analysis>
  <analysis id="3" model="fable" deps="2">
    <do>derive the mode-0 rise on window lines from the wxA5/wxA6 m0irq pairs and decide whether the FF0F read arm is still needed</do>
    <done>the rise instant with its four rungs, and a keep-or-delete verdict for the read arm backed by a census run</done>
    <why>fable recommended: the review calls this arm row-fitted; replacing it needs the mechanism, not a second fit</why>
  </analysis>
  <task id="4" model="opus" deps="2">
    <do>implement stat_sources and the one-bit edge driver</do>
    <test>stat evidence table: each source's rise and fall rungs; blocking cases from stat_irq_blocking and the Pinball kernel</test>
    <done>differential clean on the corpus with the FF0F arm still in place</done>
  </task>
  <task id="5" model="opus" deps="3,4">
    <do>apply the window-line rise and remove the FF0F read arm if the verdict allows</do>
    <test>m2int_wxA5/wxA6_m0irq_{1,2} pass with a raw FF0F read</test>
    <done>census identical</done>
  </task>
  <task id="6" model="sonnet" deps="5">
    <do>state translation and STATE_VERSION bump; flip the default; delete the switch; re-anchor the removed port tests (see the preparation commit message) and kernel_pair_matches_sameboy_target on rows; update docs/hardware-state/ppu-timing.md</do>
    <test>the full gate; savestate_migration with the new fixture; the provenance check finds no upstream identifier under ppu/stat_irq</test>
    <done>gate green</done>
  </task>
</plan>
```

6 steps: 1 fable (recommended), 4 opus, 1 sonnet. Critical path
1 → 2 → 4 → 5 → 6.

## Risks and size

- The engine and the halt sampler share instants.
  [interrupts-halt-stop.md](interrupts-halt-stop.md) lands first (it gates
  the relicense) and defines the set-instant interface; this plan then
  changes only who computes the PPU's instants.
- Size: **M**. About 450 lines of port, most of it comment (removed in the
  preparation commit).
