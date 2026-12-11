# STAT interrupt engine: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: no (SameBoy `display.c`
`GB_STAT_update`, Expat). The old gambatte event engine is already gone; only
names, retired save-state slots and test comments remain, and
[inert-deletion.md](inert-deletion.md) removes them. Shared rules:
[README](README.md).

Paths are under `crates/slopgb-core/src/`.

## Status (2026-12-08): replaced

The clean-room module is merged on `rederive`; census identical, golden changed only on lines the user's decisions name. Its de-bias pass (4a1791ee, from `int-stat-debias`) is landed on `rederive` as bcb821cc (2026-12-11, B3): census identical (7199 rows, 0 differ); the golden's one moved line is `m0enable/lycdisable_ff45_ds_2_xout0` on `Cgb` (`0285199a1610657c` to `28ceffd1b2178f25`, item 1: its FF0F verdict read sees IF bit 1 not yet raised); the oracle differs on exactly 33 `oracle_stat_irq` cases (11 double-speed LYC ROMs on `cgb`, `cgbe`, `agb`, all item 1), exempt in `LYC_CADENCE_EXEMPT` (`tests/oracle/lyc_cadence.rs`), and on 3 `oracle_stat_irq_save_state` cases (the same item-1 ROM `lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2` on those models, the 13 loads of `DEPARTING_LOADS` depart, every other load matches). Every other oracle test passes. The CGB side of the DMG object hold (item 4) is not derived.

Final pass (2026-12-11, [final-debias.md](final-debias.md)): the mode-0 source's drop dot and `m0_unflip` are measured (no row moves) and marked oracle only in the code; no behaviour change.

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
target/scratch). The arm is deleted since (task 5, [Implementation
status](#implementation-status)).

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
  latch (`TARU`). The flag still sets on the dot the counter reaches 167 when
  objects are matched there, and on the CGB the level stays up through the
  fetches that follow ([Analysis: task 3](#analysis-task-3)). It falls when the next line's start resets the pixel counter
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
| Mode 0 | lines with objects or a window | the dot the pixel counter reaches its end value: [Analysis: task 3](#analysis-task-3), "The rise by line class" (a started window: `260 + SCX mod 8`; objects on X = 167 and the DMG's WX = 166: the bare dot). Not the end of mode 3 | as above |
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
| Mode-0 rise on object and window lines | [Analysis: task 3](#analysis-task-3): the die's stall and the `window/m2int_wxA{5,6}_m0irq_{1,2}` pairs | derived on lines where a window started (inside a four-dot two-sided bracket); bracketed on CGB WX = 166; the FF0F read arm is not needed by any row |
| Double-speed LYC register on every dot | the oracle | oracle only; replaced by the 4-dot cadence ([De-bias](#de-bias-rom-source-analysis), item 1) |
| MGB, SGB, SGB2, DMG 0 = DMG rules; CPU CGB E and AGB = CPU CGB C rules | [Models](#models) | DMG family and CGB E/AGB at M-cycle resolution from rows; below that oracle only |

### Oracle-only behaviours

| Behaviour | What the oracle does | Why no row fixes it | What would settle it |
|---|---|---|---|
| Double-speed LYC register (this tree: the 4-dot cadence, [De-bias](#de-bias-rom-source-analysis) item 1) | takes the compare on every dot, with the holds of [Sources](#sources) | the 4-dot cadence (the die's, and single speed's) meets every double-speed row as well: with it 11 runs depart from the oracle (`lycEnable/ff45_enable_weirdpoint_ds_4`, `lyc153_late_ff45_enable_ds_4`, `lycwirq_trigger_ly00_stat50_ds_2`, `miscmstatirq/lycwirq_trigger_m0_late_ly44_lyc45_ds_4`, ...), one or two M-cycles later, before a verdict read that agrees, except `lycdisable_ff45_ds_2_xout0`, whose verdict read takes `E0` | a CGB ROM in double speed that writes a matching LYC seen on a dot `≡ 0 (mod 4)` and reads FF0F on the next two M-cycles: the cadence sets the flag one M-cycle later than the oracle |
| The LYC value LCD off freezes, in the first dots of a line (this tree: the register's own, De-bias item 2) | FF41 bit 2 as it reads at that instant | no row switches the LCD off there (the timeline's "Not derived in this pass") | a ROM switching the LCD off on dots 0..2 of a line with LYC = the ending line, then writing STAT = `40` |
| DMG 0 | the DMG rules | mooneye `stat_irq_blocking`'s header records a fail on DMG 0; no DMG 0 capture says how | a DMG 0 trace of `stat_irq_blocking` |
| The mode-0 rise on window lines (one dot late, with the FF0F look-ahead; this tree no longer follows it, task 5 in [Implementation status](#implementation-status)), the CGB WX = 166 rise, the DMG level during the fetch of objects on X = 167 (this tree follows neither: De-bias items 3, 4) | [Analysis: task 3](#analysis-task-3), "Oracle only, and what would settle it" | — | there |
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
| `gambatte/m0enable` | 167 | 166 with the bare-line rule; all with the oracle's CGB WX = 166 rise | `enable_wxA6_2x_spxA7_ds_1` [cgb04c]: the oracle's rise on a CGB WX 166 line is two dots after the bare line's (oracle only; the capture allows both): [Analysis: task 3](#analysis-task-3) |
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
these families: [Analysis: task 3](#analysis-task-3).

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

### Analysis: task 3

Written 2026-12-07 by a second specification session (task 3 only). Evidence
read: die pages 21 (`XUGU`, `WODU`, `TARU`, `VOGA`, `XYMU`), 24 (`TYFA`,
`VYBO`, `SOCY`, `POKY`, `PORY`, `NYKA`, the pixel clock) and 27 (`NUKO`,
`PYCO`, `NUNU`, `PYNU`, `NOPA`, `NUNY`, `RYDY`, the fetch counter) as images,
the text layer of pages 29 and 31, the gambatte `window/`, `m0enable/` and
`sprites/` sources, the timeline, and oracle runs. Coordinates as in
[Coordinates](#coordinates-and-the-order-inside-a-dot): `p` the sample
instant, `d = p − 2` (single speed) or `p − 1` (double speed), `s = SCX mod 8`.
Row tables: [stat-irq/window_rungs.tsv](stat-irq/window_rungs.tsv),
[stat-irq/window_oracle_probe.tsv](stat-irq/window_oracle_probe.tsv),
[stat-irq/window_m0_census.tsv](stat-irq/window_m0_census.tsv).

**Result in one paragraph.** The mode-0 source is the pixel counter reaching
its end value, not the end of mode 3. A window that starts on the line stalls
the counter for the six dots of its first tile fetch, so the rise is six dots
after the bare line's: dot `260 + s`, the dot after FF41 starts reading mode 0,
the same relation as on a bare line. With the rise there a plain FF0F read
gives all sixteen capture rows that observe a window line's mode-0 flag, on
both models, and no other row observes one: **the read arm is not needed by
any row**. It exists because the oracle's rise on a window line is one dot
late (dot `261 + s`), which `window/m2int_wxA5_m0irq_2` refutes; the arm looks
two dots ahead and so shows reads dot `259 + s`. Removing it means moving the
rise one dot earlier for every observer, and that changes one golden line that
no hardware reference backs (`mealybug-tearoom-tests/ppu/win_without_bg.gb`
[Cgb]) and the oracle differential on window lines: see
[Verdict](#verdict-on-the-ff0f-read-arm).

#### The mechanism on the die

All on DMG-CPU B; the dot clock is `CLK2`, a rising edge per dot.

1. **The pixel clock** (page 24): `TYFA` = `SOCY` AND `POKY` AND `VYBO`, with
   `VYBO` = NOR(`FEPO`, `WODU`, `MYVO`) and `MYVO` = NOT `CLK2`. It pulses on
   each `CLK2` rise unless an object matches the counter (`FEPO`), the line
   has ended (`WODU`), the line's first tile is not fetched (`POKY`), or a
   window's first tile is being fetched (`SOCY` = `SYLO` = NOT `RYDY`). It
   steps the pixel counter (page 21, `XEHO`..`SYBE`).
2. **The mode-0 source** (page 21): `WODU` = (`XUGU`: counter = 167) AND NOT
   `FEPO`; INT\_HBL = `WODU` AND NOT vblank. Combinational: nothing registers
   it before the line (`SUKO`) and the flag's clock.
3. **The end of mode 3** (page 21): `VOGA` takes `WODU` on the next `CLK2`
   rise and resets the rendering latch `XYMU`, from which FF41's mode bits
   are formed (`SADU`, `XATY`). The mode flips exactly one dot after `WODU` is
   up at a clock edge. So on every line that ends with nothing matched on
   X = 167 **the rise and the FF41 flip move together**: a row that pins the
   flip on a line class pins the rise.
4. **The window start** (page 27): the WX comparator output `NUKO` is taken by
   `PYCO` on the pixel clock (`ROCO`), i.e. on the edge that steps the counter
   from WX to WX + 1; `NUNU` takes `PYCO` half a dot later (`MEHE` = NOT
   `CLK2`) and sets the window latch `PYNU`; `NUNY` = `PYNU` AND NOT `NOPA`
   is a one-dot pulse that sets `RYDY` and, through `MOSU` and `NYXU`, resets
   the fetch counter (`LAXU`, `MESU`, `NYVA`). `RYDY` stops the pixel clock
   from the next `CLK2` rise. The fetch counter steps on `CLK2` falls
   (`LEBO`) and stops at 5 (`MOCE`); `NYKA` takes that on the next rise,
   `PORY` half a dot later, and `PORY` clears `RYDY`. Counting from the edge
   `E` that steps the counter to WX + 1: `RYDY` sets at `E + ½`, the fetch
   counter is released at `E + 1`, reaches 5 at `E + 5½`, `NYKA` at `E + 6`,
   `PORY` and the release of the pixel clock at `E + 6½`, and the counter
   steps to WX + 2 at `E + 7` where a bare line steps it at `E + 1`. **The
   stall is six dots**, whatever WX is, as long as the counter still has a
   step to make after WX + 1. The count assumes each flip-flop takes its
   input on the rising edge of the net drawn at its clock pin; the rows pin
   the six independently (the FF41 flip, next table), so the die is needed
   only for item 3.
5. **WX = 166 on the DMG**: the edge that would start the stall is the one
   that takes the counter to 167. `WODU` rises on that edge, `NUNU` sets the
   window latch half a dot later, and `VOGA` ends the line on the next edge:
   the line is a bare line for the rise and for FF41. (The latch left set is
   [ppu-window](ppu-window.md)'s concern.)
6. **An object on X = 167**: the matcher (pages 29 and 31: an XOR per bit, a
   NOR4 per nibble, a NAND3 per object with the enable, the collecting gates
   and the OR into `FEPO`, then `XENA`) is a longer path from the counter's
   bit 0 than `XUGU`, `XANO` into `WODU`'s AND. `WODU` is high for the
   difference, and the flag is edge-clocked (page 2, `LALU`), so the flag sets
   on the dot the counter reaches 167 while `VOGA` never sees `WODU` high and
   mode 3 goes on through the object fetches. This is an inference: page 21
   gates `WODU` with `FEPO`, the rows below set the flag regardless, and a
   pulse is the only path the die offers. It is a second witness, beside the
   in-dot order of [Coordinates](#coordinates-and-the-order-inside-a-dot),
   that the line is an unregistered level.

The CGB has no schematic in the evidence. Its rows give the same rise on
every line class below, and two differences in what follows the rise (the
WX = 166 window does start; the source stays up through fetches that follow
the rise).

#### The rise by line class

Rise = the dot the pixel counter reaches 167. `F` is the dot from which FF41
reads mode 0 (single speed `253 + s` on a bare line, double speed `254 + s`;
the timeline's `p (254, 255] + s`).

| Line | Rise (dot) | FF41 mode 0 from | Pinned by | Status |
|---|---|---|---|---|
| bare | `254 + s` | `F` | constant 7 | two-sided |
| a window started on the line, WX ≤ 165 (WX 0..7 included) | `260 + s` | `F + 6` | flip: `window/m2int_wx0{3,7}_scx2_m3stat_1` (read at `p = 262`: mode 3, so the shift is ≥ 6) and `m2int_wx0{3,7}_scx5_m3stat_2` (`p = 266`: mode 0, ≤ 6), both captures. Rise: `window/m2int_wxA5_m0irq_1` (FF0F at `p = 258`, dot 256: clear) and `m2int_wxA5_m0irq_2` (`p = 262`, dot 260: set) bracket it to dots 257..260; item 3 ties it to the flip, which puts it on 260 | derived (die) inside a two-sided bracket of four dots; the bracket's upper side is one row |
| DMG, WX = 166 | `254 + s` (bare) | `F` (bare) | `m2int_wxA6_m0irq_{1,2}`, `m2int_wxA6_m0irq2_{1,2}` [dmg08] (`p = 254` clear, 258 set); flip `m2int_wxA6_m3stat_{1,2}`, `m2int_wxA6_scx{2,3,5}_m3stat_*` [dmg08] | two-sided at M-cycle resolution; the dot from item 5 |
| CGB, WX = 166 | `254 + s` | `F + 6` | rise: the same four rows [cgb04c] (dots 253..256 at SCX 0); flip: `m2int_wxA6_m3stat_{2,3}`, `m2int_wxA6_scx{2,3}_m3stat_{3,4}`, `m2int_wxA6_scx5_m3stat_{2,3}`, `m2int_wxA6_m3stat_ds_{1,2}`, `m2int_wxA6_scx5_m3stat_ds_{1,2}` [cgb04c] (exactly + 6) | the rise is bracketed to bare − 1..+ 2; + 0 is the structural value (the counter is not held before 167: the flag rises at least three dots before FF41 leaves mode 3, where on a bare line it rises one dot after); the oracle uses + 2, [oracle only](#oracle-only-behaviours) |
| objects on X = 167 (any number), with or without the lines above | as the line without them | later by their fetches | `sprites/10spritesPrLine_10xposA7_m0irq_{1,2}` (`p = 254` clear, 258 set) against `10spritesPrLine_10xposA7_m3stat_{1,2}` (mode 3 at 306, mode 0 at 310); `window/m2int_wxA6_spxA7_m0irq_{1,2}` against `m2int_wxA6_spxA7_m3stat_*`; both captures | two-sided at M-cycle resolution |
| objects on X ≤ 166 | with the flip (`F' + 1`) | `F'` | `sprites/10spritesPrLine_10xposA6_m0irq_{1,2}` (`p = 306` clear, 310 set) | two-sided at M-cycle resolution; item 3 |

In double speed the same dots hold (the rise is in the timeline's "interrupt"
class: one dot earlier in `p`). No double-speed capture reads the flag on a
WX ≤ 165 line; the value there is the single-speed one by the bare line's rule.

**The level after the rise.** On the CGB the source is up from the rise
through whatever is fetched after it: `m0enable/enable_wxA6_2x_spxA7_{1,2}`
[cgb04c] write STAT = `08` landing on dot 254 (step 5, after the rise of
step 2) and on dot 258, and read the flag set at `p = 266` and 270, while the
same line with one object instead of two still reads mode 3 at `p = 270`
(`m2int_wxA6_spxA7_m3stat_4` [cgb04c]). A source that only pulsed on the
rise, or one gated by the object match, would leave row `_2` clear. On the
DMG die the level is down during the object fetches (item 6) and comes up
when they end, about dot 266 for two objects (six dots each:
`m2int_wxA6_spxA7_m3stat_{1,2}` [dmg08]); `enable_wxA6_2x_spxA7_{2,3,4}`
[dmg08] land on dots 256, 260, 264 and read at dots 268, 272, 276, after
that, so the DMG rows fit both a gated and an ungated level. The oracle
holds the level up on both models (below): on the DMG that is oracle only.

#### What the oracle does

Placed to the dot with a probe ROM (LCD on with the line class under test,
STAT = `08`, IE = 0, a loop of one line clearing FF0F once and reading it
every third M-cycle; eight SCX values move the line's end across the sample
grid) and with SCX-patched copies of `m2int_wxA5_m0irq_1`:
[stat-irq/window_oracle_probe.tsv](stat-irq/window_oracle_probe.tsv).

| Line | Oracle: raw IF rise (dot) | Oracle: FF41 mode 0 from | Against the table above |
|---|---|---|---|
| bare, both models and speeds | `254 + s` | `F` | same |
| window started on the line, WX ≤ 165, both models and speeds | `261 + s` | `F + 6` | the rise is **one dot late**; `m2int_wxA5_m0irq_2` needs dot ≤ 260 |
| the same line, a single-speed CPU read of FF0F | sees the rise from dot `259 + s` (the raw IF of that M-cycle is still clear) | — | the read arm: a two-dot look-ahead; inside the bracket, one dot early against the die. Not applied when an object on X = 167 follows the window (WX `A5` with one such object: no read differs from the raw IF), nor in double speed |
| DMG, WX = 166 | `254 + s` | `F` | same |
| CGB, WX = 166, both speeds | `256 + s` | `F + 6` | inside the bracket, + 2 where the structure gives + 0 |
| objects on X = 167 | as the line without them | later | same |
| level during fetches after the rise | up, both models | — | CGB: the rows; DMG: oracle only |

The HALT wake and the dispatch use the raw rise: on a WX ≤ 165 line at SCX 0
the oracle's DMG wakes for the dispatch sample `p = 266` and its CGB for 270
(`win_without_bg`, line `$80`; on that ROM's bare line `$10`: 258 and 262).

`m0enable/enable_wxA6_2x_spxA7_ds_1` [cgb04c], the row the specification could
not replay: STAT = `08` is written at `p = 253` and the oracle's raw IF is
clear at `p = 255` and set at 257. That is the CGB WX = 166 rise of this
table (dot `256`, `p = 257`), two dots after the bare-line rule the replay
used. The capture only says the flag is set at `p = 259`; + 0 and + 2 both
give it, as do all eight `enable_wxA6_2x_spxA7_*` rows (every one expects `2`).

#### Verdict on the FF0F read arm

- **Rows.** With the rise of [The rise by line class](#the-rise-by-line-class)
  a plain FF0F read returns the captured value in all sixteen rows that
  observe a window line's mode-0 flag (`window/m2int_wxA5_m0irq_{1,2}`,
  `m2int_wxA6_m0irq_{1,2}`, `m2int_wxA6_m0irq2_{1,2}`,
  `m2int_wxA6_spxA7_m0irq_{1,2}`, `m0enable/enable_wxA6_2x_spxA7_{1..4}`,
  `enable_wxA6_2x_spxA7_ds_{1..4}`), on DMG and CGB:
  [stat-irq/window_rungs.tsv](stat-irq/window_rungs.tsv). The one that fails
  without the arm today, `m2int_wxA5_m0irq_2`, reads at `p = 262`, which sees
  dot 260.
- **No other row is touched.** Census of observers
  ([stat-irq/window_m0_census.tsv](stat-irq/window_m0_census.tsv)): the
  gambatte sources hold exactly those sixteen files with both an LCDC value
  that enables the window and an FF41 value with bit 3; a run of every ROM
  of the bundle through the oracle (4510 files on DMG and CPU CGB C, 9020
  runs of 12 frames), following the CPU's FF40 / FF41 / FF4A / FF4B writes,
  finds the window and FF41 bit 3 on together in those sixteen and in two
  more: mealybug `ppu/win_without_bg.gb` and
  `scribbltests/fairylake/fairylake.gb`. Neither of the two is a census row
  (no reference for the first, exempt for the second); both are golden
  lines.
- **What moves.** Both ROMs wait for the flag in HALT on a WX ≤ 165 line at
  SCX 0. With the rise on dot 260 instead of 261 the DMG wake is unchanged
  (the timeline's D2: awake iff the flag stood two dots before the dispatch
  sample; 266 either way) and the CGB wake is one M-cycle earlier (four dots
  before the sample: 266 instead of 270).
  - `win_without_bg` [Cgb] counts M-cycles from that wake to the next line's
    LYC dispatch and prints the count: it prints one more, so **its golden
    line changes**. Nothing says what a CGB prints (the suite ships no
    reference for this ROM).
  - `fairylake` [Cgb]: the handler's writes on line 105 move four dots
    earlier. A copy of the ROM with that handler path one M-cycle shorter
    (the two branches after `and $08` swapped; same writes) gives the same
    framebuffer hash as the original on every one of 40 frames in the oracle,
    on both models: its golden line should not change.
  - The oracle differential (G8): raw IF one dot earlier on every WX ≤ 165
    line with FF41 bit 3 set, at both speeds; it shows wherever a sample
    falls on that dot.
- **Verdict: delete the arm, with the rise moved to dot `260 + s`** for every
  observer (reads, dispatch, HALT wake). Reasons: the arm gives FF0F reads a
  different flag from the one the dispatch samples, and the die has one
  flip-flop (the timeline's D1 measures the two on the same instant); the
  instant it compensates for is refuted by a capture on both models; the die
  gives the instant that needs no compensation. The census rows (G2) stay
  identical. The golden (G3) changes in one line and G8 diverges on window
  lines, both against oracle-only behaviour: by the gate's own rule that is a
  finding to decide separately, not something task 5 can absorb.
- **If the gate is held as written** (G3 and G8 byte-identical), the arm stays
  as a documented compensation: the rise input is one dot late on lines where
  a window started, reads look two dots ahead, and the only evidence is
  `m2int_wxA5_m0irq_2`. No mechanism reproduces the oracle here; this option
  is parity, not hardware.
- **Where the dot comes from.** The engine takes the mode-0 instant from the
  pixel pipeline (`m0_src`). The six-dot stall is the window plan's constant,
  not this one's: the correct fix is that input arriving on dot `260 + s`
  ([ppu-window](ppu-window.md) / [ppu-pipeline](ppu-pipeline.md): the dot the
  pixel position reaches the line's end). Until then the engine may take the
  rise from FF41's flip as a bare line does (the dot after it in single
  speed, its own dot in double speed) on lines with nothing matched on
  X = 167 and no CGB WX = 166 window, which is item 3 and needs no window
  knowledge.

#### Corrections to the specification above

| Where | Was | Is |
|---|---|---|
| [Sources](#sources), "Mode 0, lines with objects or a window" | the pixel pipeline's end instant | the dot the pixel counter reaches 167, per [The rise by line class](#the-rise-by-line-class); it is not the end of mode 3 on lines with objects on X = 167 or a CGB WX = 166 window |
| [The mechanism](#the-mechanism), "Mode-0 source ... with no object fetch pending" | a level gated by the object match | the die's gate, but the flag sets on the counter reaching 167 with objects matched there (item 6), and on the CGB the level is up through the fetches that follow (`enable_wxA6_2x_spxA7_{1,2}` [cgb04c]) |
| [Test-ROM families](#test-rom-families), `enable_wxA6_2x_spxA7_ds_1` | not predicted | predicted with the oracle's CGB WX = 166 rise (dot `256 + s`): raw IF clear at `p = 255`, set at 257 (`obs_trace` dump of the row, [stat-irq/window_rungs.tsv](stat-irq/window_rungs.tsv)) |
| [Evidence table](#evidence-table), "Mode-0 rise on object and window lines" | an input; task 3 open | derived on WX ≤ 165 lines (die, inside a four-dot two-sided bracket); bracketed three dots wide on CGB WX = 166; bare-line dot with objects on X = 167 |

No other statement of the specification is contradicted: the in-dot order,
the bare-line rise and every write landing were used as written.

#### Oracle only, and what would settle it

| Behaviour | The oracle | Evidence allows | Settled by |
|---|---|---|---|
| rise on a WX ≤ 165 line as the dispatch and HALT see it | dot `261 + s` | dots 257..260 at SCX 0 (`m2int_wxA5_m0irq_{1,2}`); the die: 260 | refuted for reads already. For the dispatch: rows that dispatch on the flag of a WX `A5` line (the `m0int_m0stat_*` kernel with a window) at SCX 0..3; a CGB photograph of `win_without_bg` (its second number: `inc` count from the window line's wake) |
| the dot inside the bracket on a WX ≤ 165 line | reads: `259 + s` | 257..260 | the `m2int_wxA5_m0irq_{1,2}` pair at SCX 1, 2, 3 (the rise at `260 + s` reads clear at `p = 262` from SCX 1 on; at `259 + s` from SCX 2 on) |
| CGB WX = 166 rise (this tree: the bare line's dot, [De-bias](#de-bias-rom-source-analysis) item 3) | dot `256 + s` | 253..256 at SCX 0; the structure: 254 | `m2int_wxA6_m0irq_{1,2}` at SCX 1, 2, 3 on a CGB (set at `p = 258` up to SCX 2 if + 0, at SCX 0 only if + 2), or the pair on the `lcd_offset` grids |
| DMG: the level during the fetch of objects on X = 167 (this tree: down, De-bias item 4) | up | up, or down until the fetches end (the die's gate) | the `enable_wxA6_2x_spxA7_*` kernel with ten objects on X 167 on a DMG, STAT = `08` written at `p = 262..286`, FF0F read 12 dots later: `E2` if up, `E0` if gated |
| double-speed rise on a WX ≤ 165 line | dot `261 + s` | no row | `m2int_wxA5_m0irq_ds_{1,2}` (does not exist) |

#### How this was checked

Scratch tools in `target/specscratch/t3/` (Python, not part of the tree), all
driving `~/.cache/slopgb-oracle/obs_trace <rom> <model> <n> --dump <frame>`:

- A row tabulator: for a gambatte row, the handler's M-cycles from the
  vector fetch, each placed on its sample `p` from the next LY change (the
  first sample showing the new LY is `p = 2`, 1 in double speed), the verdict
  read, the oracle's raw IF and FF41 on that M-cycle and the value the CPU
  read. Output: [stat-irq/window_rungs.tsv](stat-irq/window_rungs.tsv)
  (132 runs).
- Two probes: `m2int_wxA5_m0irq_1` with WX, SCX and LCDC patched, and a probe
  ROM built from bytes (LCD on with the line class, STAT = `08`, IE = 0, one
  loop per line that clears FF0F and reads it every third M-cycle; a variant
  writes STAT = `08` late in the line). Per SCX 0..7: the first sample with
  raw IF bit 1, the first with FF41 mode 0, and the reads whose value differs
  from the raw IF. One linear law in `s` fits each column where the table
  gives a dot. Output:
  [stat-irq/window_oracle_probe.tsv](stat-irq/window_oracle_probe.tsv).
- The census: a scan of the gambatte sources for LCDC and FF41 values, and
  the oracle run of every ROM described above. Output:
  [stat-irq/window_m0_census.tsv](stat-irq/window_m0_census.tsv). The two
  ROMs it adds were then traced line by line (the wake's dispatch sample on
  the bare and the window line; fairylake's handler and the patched copy).
- Not run: any code of this tree (the engine is absent), so the golden and
  census consequences above are predictions from the oracle's traces and the
  timeline's D2, not runs of a changed build. `tests/game_quirks.rs` is
  outside this role's reads: whether its kernels put a mode-0 flag on a
  window line is unchecked.

## Implementation status

Implementation role, 2026-12-07 (tasks 1, 4 and the state part of 6;
uncommitted in the clone for the parent to review).

**What is built.** `ppu/stat_engine.rs` implements [The
mechanism](#the-mechanism): the line-start pulse (dots 0-3, none on the
LCD-on line), the vblank latch (changing on dot 2 of lines 144 and 0),
OAM = pulse AND NOT latch, mode 1 = latch, mode 0 = the render's IRQ-side
end (`irq_done`) held to the next line's dot 2 (dot 1 in double speed) and
cut by the vblank edge, and the LYC register (dots `2 mod 4` in single
speed on both models, every dot in double speed, holding where
`Ppu::derived_lyc_compare` holds; the 4-dot cadence at both speeds since
[De-bias](#de-bias-rom-source-analysis)). The engine keeps the enables, a CGB
write on its way, the LYC register, the mode-0 source and the line's level;
`Ppu::stat_dot_events` runs the dot's steps in the specified order and
sets IF bit 1 on a 0→1 change of the level. `ppu/stat_write.rs` lands
writes through `Ppu::land_stat_enables` (DMG: the all-enabled instant) and
`Ppu::stage_stat_write`; the single mode-source selector, its line-start
tail patches and the line-144 compare/bridge helpers are gone from
`stat_write.rs` and `line_clock.rs`.

**Choices the rows leave open** (each checked against the oracle):

- DMG's LYC register takes on the 4-dot cadence like the CGB's (the die's
  `ROPO` on `TALU`), so a DMG FF45 write is taken one dot after it is seen
  rather than on that dot. Every IF value per M-cycle is unchanged (the
  differential below); two unit tests that pinned the dot changed (G6).
- The halt tag `stat_halt_late` marks any rise of the line-start pulse
  (dot 0, the M-cycle's second half), line 144 included on every model; the
  interconnect reads it on the DMG family only.
  Merged onto `rederive`, the rederived interrupts take no halt tag from
  the PPU (`docs/rederivation/interrupts-halt-stop.md`): the engine sets
  none, and HALT's entry peek (`Ppu::m0_irq_rise_within`) reads its enables
  and level.
- The FF0F read arm stayed in this pass as a compensation with its row;
  task 5 below deleted it.

**Save states.** `STATE_VERSION` 42 (38 in the session; renumbered when
merged onto `rederive`, where 38 is the pixel pipeline's layout, then again
when v39-v41 went to the VRAM DMA, interrupt and window layouts): the
enables and the write on its way after `stat_en`; the level, the LYC
register and the mode-0 source after `m0_src`. Older streams (v36-v41 the
v36-v37 form): [Save-state fixes](#save-state-fixes-audit-s1-s3). Recorded
in `docs/ui-state/save-states-and-link.md`. The v37 to v41 fixtures are
`regen.sh`'s `cd4beeb4`, `92718864`, `340ab322`, `3da35975` and `e7716774`
lines (the v38 fixtures are byte for byte the ones `200f0d3b` writes).

#### Save-state fixes (audit S1-S3)

Implementation role, 2026-12-08, written against `STATE_VERSION` 38;
renumbered on merge (layout 39, then 42; v36-v41 the old form). The two holes as
read now, by version (bytes; `opt(n)` is a tag byte and, when set, an
`n`-byte payload):

| Versions | After `stat_en` | After `m0_src` |
|---|---|---|
| 42 | enables; write `opt(1)` | level, LYC register, mode-0 source |
| 36-41 | enables; write `opt(1 + 1)`; mode | mode, level (dropped), LYC register |
| 29-35 | enables; write `opt(1 + 4)`; line-153 write `opt(2)`; mode; drop marker `opt(3)`; 7 | 2; level (dropped); LYC register, kept with the LCD off |
| 6-28 | as 29-35 | 4, dropped |
| 5 | as 29-35 | 6, dropped |
| 2-4 | enables; write `opt(1 + 4)`; mode; drop marker `opt(3)`; 7 | 6, dropped |
| 1 | — | — |

Sources: the v2-v35 field order is the audit's statement (a write `(tag,
value)` and four retired bytes, from v5 an optional slot, one byte, an
optional slot, seven bytes); the widths are fixed by every v2-v35 fixture
(hole lengths 11 / 12 and 6 / 4 with every tag clear, byte 0 = `40`, the
fixture ROM's STAT); reading the four retired bytes as the write's payload
is the only reading under which the audit's widths add up to those lengths,
and v36's `opt(1 + 1)` is that payload with three bytes retired. The two
optional slots' payloads are [Frozen save-state layouts](#frozen-save-state-layouts-old-versions)'s
`opt<2>` and `opt<3>`; [Old slots set](#old-slots-set-the-line-153-write-and-the-drop-marker)
reads them.

- **S1** (`Ppu::read_stat_enables_state`): v2-v35 keep a CGB write on its
  way, landing on the next dot as v36's does, and with it the stored
  enables (the field v36-v41 keep, "the STAT engine's enable view" from v2
  in `docs/ui-state/save-states-and-link.md`); with `stat_en` there the
  write would land on enables that already hold it. With nothing on its way
  every version below 42 takes `stat_en`: here the enables differ from
  `stat_en` only while a CGB write is on its way, so a stored view that
  differs otherwise would never be corrected. Tests:
  `stat_engine_tests::a_v2_to_v35_write_on_its_way_is_read` (v4, v5, v35;
  before the fix 5 bytes were left over) and the view byte `00` of the next
  test.
- **S2** (`Ppu::read_stat_line_state`): v29-v35 saved with the LCD off keep
  the LYC register from the hole's fourth byte; FF41 bit 2 and the LCD-on
  edge read it. With the LCD on, v1-v35 still take FF41's flag; v1-v28 with
  it off keep the `cmp` conversion. Test:
  `a_v29_to_v35_lcd_off_state_keeps_its_lyc_register`.
- **S3** (`Ppu::stat_state_from_older`): the level is derived from the
  sources and the enables for every version below 42. Tests:
  `a_v36_level_is_derived_so_loading_raises_nothing` (lines 5 dots 0-1 with
  HBlank alone, line 144 dot 0 with OAM alone, v36-v41) and
  `tests/oracle.rs` `oracle_stat_irq_save_state_line_start`
  (`m0int_m0irq_{1,2}`, the oracle's states saved 98-106 M-cycles after the
  FF41 write, across the line 0 to 1 change): identical on all eight models;
  with the stored level kept it departs on all sixteen runs at the first
  instant (end of line 0, HBlank alone).
- `tests/savestate_migration.rs` `stat_engine_fixtures_load_as_their_old_builds_did`
  (rewritten on merge: the session's version assumed fixture names
  `v<NN>-<model>-<point>`) consumes `tests/savestate_fixtures/stat/`
  (`<build>-<scenario>.slz` and `.txt`, the scenarios in its `fixture.rs`)
  with the README's checks: the load and its version, the registers a
  misread span shifts and FF41 bits 2-6, and each continuation line this
  engine's own run of the scenario reproduces (the others are reported:
  every line of `v18-ff41_pending`, the `end50000` line of the later
  `ff41_pending`). It requires at least one fixture.
- `stat_update_tick` is now `Ppu::stat_dot_events`.

Results (2026-12-08, default profile, `SLOPGB_REQUIRE_ROMS=1`): core lib
1106 pass; mooneye 94; gbtr 232 pass, 2 ignored, golden included, census
7199 rows pass (+5 demo); the `tests/` files `fuzz.rs`, `game_quirks.rs`,
`integration.rs`, `line_clock.rs`, `source_size.rs`, `bootrom.rs`,
`mbc6.rs`, `sgb_bootrom.rs`, `audio_input_smoke.rs` pass;
`tests/savestate_migration.rs` 7 of 8 (the v37 fixture, open above). Oracle: `oracle_save_state`, `oracle_oam_dma_save_state`,
`oracle_stat_irq_save_state` (by `SLOPGB_ORACLE_FILTER` shard) and
`oracle_stat_irq_save_state_line_start` identical; the other oracle tests
were not rerun (the change is load-only: `Ppu::read_state` is the one
caller). Fails not from this change: `provenance_allowlist_is_exact` (the
untracked `.claude/settings.local.json`, the read-denied
`floor-history.md`), `tests/realtime_perf.rs` (17-18 ms a frame at a host load
average of 60-140), the frontend's recovery save-state test (power-on WRAM
`F1` from the developer's `slopgb.conf`; frontend otherwise 793 pass).
clippy `-D warnings` and fmt clean. Not run: `doc_symbols` (read-denied
doc), `/rust-diff-review` (`git diff` denied).

Merged onto `rederive-int/stat-irq` (2026-12-08, default profile,
`SLOPGB_REQUIRE_ROMS=1`): core lib 1142 pass; `tests/savestate_migration.rs` 8 of 8
(29 `stat/` fixtures); `doc_symbols`, `provenance`, `source_size` pass;
gbtr 232 pass, 2 ignored, its census (7199 rows, demo excluded) identical
to the merge base's; clippy `-D warnings` and fmt clean.

The two optional slots, rejected when set in this pass, are read since:
[Old slots set](#old-slots-set-the-line-153-write-and-the-drop-marker).
The `stat/` fixtures and the v37 fixture were added on merge.

**Tests rewritten (G6).**

| Test | Change | Now covered by |
|---|---|---|
| stat_write_tests: a_dmg_lyc_write_is_seen_by_the_next_dots_compare | renamed `a_dmg_lyc_write_is_taken_on_the_registers_next_dot`: IF on dot 102, not 101 | itself; `stat_engine_tests::the_dmg_register_takes_lyc_before_the_mode_0_rise_the_cgb_after` |
| `mod_tests/cgb.rs::cgb_lyc_write_irq_is_one_mcycle_late` | DMG half: IF within two dots of the write, not one | itself |
| mod_tests/stat_oam.rs: vblank_oam_pulse_144_entry_cgb_flag_on_not_halt_late | renamed `vblank_oam_pulse_144_entry_cgb`; the CGB halt-tag assertion dropped (no reader: the interconnect masks every CGB rise) | the pulse assertion, kept |
| line_clock_tests: a_late_mode_0_enable_meets_the_ending_hblank_up_to_p_4, the tail half of `double_speed_writes_land_half_a_cycle_on` | removed with the mode-0 tail helper of `line_clock.rs` | `stat_engine_tests::the_mode_0_source_holds_into_the_next_line` |
| `state_tests::the_current_block_round_trips` | reads at the current version, not 36 | itself; `stat_engine_tests::the_engine_round_trips`, `a_v36_write_on_its_way_lands_on_the_next_dot` |

New: `ppu/stat_engine_tests.rs` (constants 2, 3, 5, 6, 8, 11, the
double-speed register, the v36 decoding, the round trip);
`tests/oracle.rs` `oracle_stat_irq` (this plan's corpus),
`oracle_stat_fuzz` (random LCDC/STAT/SCX/LYC/WY/WX/IF writes over random
objects, IE = VBlank | STAT so every rise dispatches, odd seeds in double
speed; it catches the mode-0 fall moved by one dot: 8 of 16 cases) and
`oracle_stat_irq_save_state`.

**Results** (2026-12-07, default profile, `SLOPGB_REQUIRE_ROMS=1`):

- core lib 1103 pass; mooneye 94 pass; gbtr 232 pass, 2 ignored, golden
  included; census 7199 rows pass (+5 demo), none baselined.
- Oracle: `oracle_corpus`, `oracle_fuzz`, `oracle_save_state`,
  `oracle_oam_dma_save_state`, `oracle_stat_irq_save_state` identical;
  `oracle_stat_irq` identical on every shard (all families above, mooneye
  `acceptance/ppu`, wilbertpol `acceptance/gpu`, the gbmicrotest files);
  `oracle_stat_fuzz` seeds 0-95 identical except 33, where this tree and
  the oracle both panic on DMG models (`render/mode0.rs`, `160 - lx`
  overflowing in the flip projection: a pipeline fault, outside this plan).
- clippy `-D warnings` and fmt clean; frontend 793 pass, 1 fails on the
  developer's own `slopgb.conf` (uninited WRAM; the recovery save-state test),
  not on this change.
- Not run here: `doc_symbols` (a read-denied doc), the provenance
  exactness (the untracked settings file and the read-denied
  `floor-history.md`), `/rust-diff-review` (git is denied).

### Frozen save-state layouts (old versions)

Parent-side record (2026-12-08), read off the writers of the last commit of
each version (`docs/ui-state/save-states-and-link.md` § Format versions; v2's
BGB-UI-line variant has v1's layout; v38-v41 (`92718864`, `340ab322`,
`3da35975`, `e7716774`) write these spans as v37 does). This plan's state sits in four places of the PPU block of an
older stream: span A right after the enables byte
(FF41 bits 3-6) and before SCY; the comparator byte after the frame-skip
flag (v1-v35); span B right after the mode-0 source flag and before the
mode-0 halt flag; the FF45 write on its way, an `opt<u8 u8>` after the
retired FF45 event bytes. Encodings: `u8`; `bool` one byte, 0 or 1; `u16`
little-endian; `opt<…>` a tag byte, 0 (absent, nothing follows) or 1
followed by the payload. The v42 state named below: the four enables, the
FF41 value on its way, the LYC register, the mode-0 source, the line's level
and `LYC'` (the FF45 value not yet seen).

**Span A** (after the enables byte):

| Versions | Bytes | Layout |
|---|---|---|
| v1 | 0 | nothing |
| v2-v4 | 11 + 0/5/3 | `u8` the engine's enables; `opt<5>` the FF41 write on its way: `u8` the value it lands first (v2-v25: the mode-source bits new, the LYC enable old; from v26 the written value), `u8` the final value, `bool` the line level before the write, `u8` the selected mode source at the write, `u8` dots elapsed since the write; `u8` the previous dot's selected mode source; `opt<3>` `u8` line, `u16` dot of the last double-speed write that dropped the LYC enable; `u8` dots left of an FF0F-race squash of a STAT rise; `u8`, `u8` a PPU-side acknowledge mask and window (never set); `u8` line-0 OAM pulse age; `u8` + `u16` a mode-0 read-shadow age and dot |
| v5-v35 | 12 + 0-10 | as v2-v4 with, right after the write on its way, `opt<2>` a DMG write on line 153 landing two half-dots late: `u8` value, `u8` half-dots left. The last v35 writer writes that write and the drop marker absent, the squash and shadow bytes 0, and the final value equal to the first |
| v36-v41 | 3 or 5 | `u8` the engine's enables; `opt<2>` the FF41 write on its way: `u8` the written value, `u8` dots elapsed (0 at every instruction boundary); `u8` the previous dot's selected mode source |

The three options make span A's length depend on its content: a reader walks
the tags, it never skips a fixed count. Only the derived line clock (the
default from v26) wrote a write on its way with the first value equal to the
final one; v2-v25 streams came from the earlier clock, which also wrote the
line-153 DMG write and the drop marker (CGB double speed). In v2-v5 the earlier
clock staged a CGB write only with span B's first clock-mode flag set (off
by default: the fixture generator found no write on its way in a v4
build's 2 000 000 steps); from v6 every single-speed CGB write with the LCD on is on its way
at the end of its M-cycle.

**Span B** (after the mode-0 source flag):

| Versions | Layout |
|---|---|
| v1 | `bool` a retired mode-0 dot flag (the line level and comparator sit after the frame-skip flag) |
| v2-v4 | `bool` retired mode-0 dot flag; `u8` the selected mode source; `bool` its previous-dot copy; `bool` the line level; `bool` the LYC latch; `bool` ×2 clock-mode flags |
| v5 | as v2-v4, the two flags a clock-mode flag and the eager-value flag |
| v6-v35 | the first five of v2-v4 (5 bytes) |
| v36-v41 | `u8` the selected mode source; `bool` the line level; `bool` the LYC latch |

**The comparator byte** (v1-v35, a `bool` after the frame-skip flag, then a
retired line-level byte): the LY = LYC comparator; with the LCD off in
v1-v28 it holds the stopped comparator (the latch and the level were held
low). From v29 the latch and the level of span B hold the stopped
comparator; the last v35 writer writes the comparator byte 0.

**The FF45 write on its way** (every version): v26-v41 (derived clock):
`(value, dots)` until it lands as FF45 (a CGB write with the LCD on). v1-v25:
FF45 already holds `value`; the dots delayed an event copy of the earlier
engine only.

What the v42 reader sets:

| v42 state | v36-v41 | v29-v35 | v26-v28 | v2-v25 | v1 |
|---|---|---|---|---|---|
| enables | A byte 0 | A byte 0 | A byte 0 | A byte 0, or the line-153 DMG write's value when present (a DMG write lands at once here) | the FF41 byte |
| FF41 value on its way | A's option present: its value | present: the first value | present: the first value | present: the final value (the earlier clock's split landing has no exact match) | none |
| LYC register | B's latch | LCD on: derived from line, dot, LY, LYC; LCD off: B's latch | LCD on: derived; LCD off: the comparator byte | as v26-v28 | as v26-v28 |
| mode-0 source | derived from line, dot and the render's interrupt-side flag | same | same | same | same |
| line level | derived: the sources AND the enables | same | same | same | same |
| `LYC'` | the FF45 write on its way | same | same | same (lands the value FF45 already holds) | same |

Everything else in the spans is the earlier engines' and is skipped. The
line level is never taken from the stream: the stored one is the earlier
engine's single selected source. On dots 0-1 of lines 1-143 with only the
mode-0 enable it reads 0 (that engine had switched to the OAM source) while
the mode-0 source of this engine still holds until dot 2; a reader that
keeps the 0 raises a STAT flag on the next dot that neither engine raised.

The branch's reader (`ppu/stat_engine.rs`, `read_stat_enables_state`,
`read_stat_line_state`) as committed: (1) skips span A as a fixed 11 / 12
bytes for v2-v4 / v5-v35, so any option present (5, 2 or 3 more bytes)
shifts every later PPU field; (2) for v2-v35 takes the enables from the
FF41 byte and drops a write on its way; (3) for v29-v35 with the LCD off
drops the LYC latch, so FF41 bit 2 and the LYC source read the fresh
machine's comparator; (4) for v36-v37 reads the line level instead of
deriving it. Fixtures: `crates/slopgb-core/tests/savestate_fixtures/stat/`
(its README lists them and what a loader test checks). Loaded by that
reader, `ff41_pending` fails to load for v18-v35 (1, 2), `lcdoff_nomatch`
(DMG) and `lcdoff_match_cgb` diverge for v30 and v35 (3; the fresh
comparator is set on DMG and clear on CGB), `hblank_ds` diverges for v36 and
v37 (4). Run natively on that branch the `lcdoff` and `hblank_ds` scenarios
match the old builds' lines, so those divergences are the reader's.

### Task 5: the window line's rise, the FF0F read arm deleted

Implementation role, 2026-12-08, on the user's decision to move the rise of
[Analysis: task 3](#analysis-task-3) for every observer and delete the arm
(uncommitted in the clone for the parent to review).

**What changed.**

- `Ppu::rise_projection` (`ppu/render/mode0.rs`): the dots left to the mode-0
  interrupt's rise, which `Ppu::m0_flip_events` turns into `irq_done`. It is
  the flip projection without objects on X 167, as before, and now without
  the window terms in its lead: `win_stalled` and `win_aborted` shorten the
  visible flip's lead, not the interrupt's. Why both: the rise is the pixel
  counter's end and FF41's mode flip follows it (die item 3), so the rise
  keeps FF41's relation to the pipe end, and FF41's mode-0 read
  (`Ppu::m3_over`) has no window term; this is the verdict's "take the rise
  from FF41's flip as a bare line does", with no predicate per line class.
  On a line where the window started the rise moves from dot `261 + s` to
  `260 + s` at both speeds, six dots after the bare line's. On a DMG line
  whose started window an LCDC.5 clear aborted (`win_aborted` with
  `win_stalled` still set) it moves two dots earlier than the oracle's, by
  the same relation: no row reads the flag on such a line (the census below
  is unchanged), so that instant is derived from the structure, not pinned.
  The flip, FF41, the locks and every other line class are unchanged. IF,
  the dispatch and the HALT wake take the rise from `irq_done`, so all of
  them see the new dot.
- `Ppu::stat_m0_rise_within` (the HALT-entry peek, `ppu/stat_irq.rs`; DMG
  and single-speed CGB) keys on `rise_projection` instead of the visible
  flip. That also reaches the lines where the rise already preceded the
  flip: objects on X 167 (six dots or more) and the CGB WX = 166 latch. No
  census row, golden line or oracle case moved with it.
  `Ppu::m0_stat_flip_reached` (the halt wake's HBlank-DMA re-evaluation)
  still keys on the flip: it places the HBlank, not the interrupt.
- Deleted: `Ppu::ff0f_stat_peek` and the FF0F read's OR in
  `interconnect/bus.rs`. An FF0F read returns IF as it stands.
- Added: `GameBoy::ppu_window_started` (`lib/debug.rs`, read-only; it reads
  `Ppu::window_started`), used by the oracle exemption below.
- Unchanged: the CGB WX = 166 rise (`Ppu::wx166_irq_latch`, dot `256 + s`,
  oracle only), and the `fetched` term (objects already fetched lengthen
  both leads by a dot; the sprite IRQ grids hold it).

**Golden (G3).** One line changed and was recaptured:
`mealybug-tearoom-tests/ppu/win_without_bg.gb [Cgb]`, framebuffer
`2efc02e7535ece18` → `991cb0615c874949`, audio `b6b0632d997517d6`
unchanged: its CGB HALT wake on the window line is one M-cycle earlier, as
the verdict predicted. `scribbltests/fairylake/fairylake.gb` [Cgb] and the
other 9018 lines are unchanged.

**Oracle differential (G8): the exemption.** `tests/oracle.rs`
(`compare_frames`, `window_rise`). On the first differing frame both dumps are
walked step by step, each step's M-cycles before its CPU state. A record is
exempt when it is this rise: IF differs only in bit 1, set here and clear in
the oracle, which sets it on its next record; FF41 bit 3 (the mode-0 source)
is enabled; LY ≤ 143; an FF0F read in that M-cycle differs only in that bit;
and the window started on that line (`GameBoy::ppu_window_started` at the end
of the record's step, still on that LY: one in-process run per frame; an
aborted DMG window counts, its rise being two dots ahead of the oracle's). A
frame whose only differences are exempt records (and so its M-cycle hash) is
passed over and the comparison goes on. A case whose CPU then takes another
path (a dispatch, a HALT wake or an FF0F read that saw the earlier rise) is
compared up to that rise and not past it. Every other difference fails as
before. The window-line rise is exact (B5): `window::RISE_EXEMPT` lists each case with its count of distinct exempt rise steps, and a case that passes over another count fails. The save-state comparisons skip nothing (B5): a load right after an FF0F write, or an FF41 write on a CGB in single speed, is compared by `write_commit::write_commit_load`. The oracle's v36 state has no field for the PPU dot such a write owes (this tree's carries it since v40), so the import runs one dot ahead until the ROM's next LCD-off; `write_commit::WRITE_COMMIT_LOADS` lists per case the 102 loads that differ (81 move `steps`, `mc`, `hram`, `io`; the 21 of `m2enable/disable_ly0_1` on the CGB family also `vram`, `fb`, `lines`, because the dot moves line 0's mode-2 rise before the disable write and the ROM prints 2 for 0). The signature: this tree's own run saved at the instant traces like the oracle, its state round-trips exactly, its owed-dot byte is set, and the import matches once this tree's `lead_steps` / `lead_rose` bytes are copied in.

| Test | Result |
|---|---|
| `oracle_stat_irq` (1377 ROMs × 8 models) | identical but `window/m2int_wxA5_m0irq_{1,2}` on all 8 models: exempt, nothing else differs (the FF0F reads already agreed: the arm returned the bit on the same reads) |
| `oracle_stat_fuzz` (seeds 0-7) | 8 of 64 cases identical (seed 0 on the DMG family, seed 7 on the CGB family); 56 exempt, each with the CPU seeing the rise (IE has STAT, so the dispatch moves), compared to frame 0..9 of 60 (before the resync: [The STAT fuzz resynchronised](#the-stat-fuzz-resynchronised)) |
| `oracle_corpus`, `oracle_fuzz`, `oracle_save_state`, `oracle_oam_dma` (451 ROMs), `oracle_oam_dma_save_state`, `oracle_oam_dma_fuzz`, `oracle_stat_irq_save_state`, `small_items::{oracle_small_items_corpus, oracle_serial_fuzz, oracle_oam_bug_fuzz}` | identical, no exemption used |

The STAT fuzzer compared 56 of its 64 cases only up to the first window-line
rise the CPU saw; it is resynchronised since and compares every frame:
[The STAT fuzz resynchronised](#the-stat-fuzz-resynchronised).

**Tests (G6).**

| Test | Change | Now covered by |
|---|---|---|
| `stat_engine_tests::an_ff0f_read_sees_a_rise_a_window_cut_lead_delays` | removed with `ff0f_stat_peek` | `stat_engine_tests::a_window_start_delays_the_mode_0_rise_by_its_six_dot_stall` (dot `260 + s` for WX 7, `50`, `A5` at SCX 0-7, `254 + s` on the bare line, DMG and CGB, both speeds), `stat_engine_tests::the_window_terms_shorten_the_flips_lead_not_the_rises` (the rule on a started and an aborted window); gbtr `window_m0irq_rows_pass_with_a_plain_ff0f_read` |
| gbtr `eager_window_m0irq_deliver_passes` | replaced by `window_m0irq_rows_pass_with_a_plain_ff0f_read`: the verdict's sixteen rows on every planned model (it held four targets and three guards) | itself; the two non-window guards (`m2int_m0irq/m2int_m0irq_1`, `m2int_m0irq_scx2_1`) by the census (`gambatte_matrix`) |
| gbtr `eager_ff0f_read_peek_passes` | renamed `eager_ff0f_read_passes`, its doc no longer names the arm; same rows | itself |

Red first: the new unit test failed on the unchanged tree (WX 7, DMG, SCX 0:
261, not 260); with the window-start term put back into the rise's lead, the
new gbtr test fails at `window/m2int_wxA5_m0irq_2` [Dmg] (`want 2`, the top
tile row reads `00000000000000000000`).

**Results** (2026-12-08, default profile, `SLOPGB_REQUIRE_ROMS=1`, target
dir `target/ff0f`):

- core lib 1140 pass; every core test target but `doc_symbols` passes except
  `provenance_allowlist_is_exact`, which fails only on this clone's sandbox
  (an untracked `.claude/settings.local.json` placeholder and the read-denied
  `floor-history.md`), as in the pass before; gbtr 232 pass, 2 ignored, the
  golden included after the recapture; mooneye 94 pass; census 7199 rows
  pass (+5 demo), none baselined, identical between the runs before and
  after the window-abort rule.
- Oracle: every test above, with `obs_trace` from `~/.cache/slopgb-oracle/`.
  The corpora ran per ROM through the built test binary
  (`SLOPGB_ORACLE_FILTER=<path>`, `xargs -P 20`) to stay under the session's
  10-minute command limit.
- clippy `--all-targets -D warnings` and fmt clean; frontend 793 pass, 1
  fails (`recovery_save_state_restores_a_crashed_session_and_clears_on_clean_quit`:
  WRAM reads 241 after a clean quit, from the developer's own RAM-init
  setting), as in the pass before.
- Not run here: `doc_symbols` (a read-denied doc; the four removed names
  these docs cite are in `tests/doc_symbols.allow`), `/rust-diff-review`
  (git is denied).

### Old slots set: the line-153 write and the drop marker

Implementation role, 2026-12-08 (uncommitted in the clone). Span A of a
v2-v35 stream ([Frozen save-state layouts](#frozen-save-state-layouts-old-versions))
is now walked tag by tag; `Ppu::read_stat_enables_state` rejects nothing.

- **`opt<2>`, a DMG write on line 153 on its way** (v5-v35; value, half-dots
  left). A DMG FF41 write lands on its own sample in this engine, so the
  write lands at load: `stat_en` and the enables take its value (bits 3-6),
  and the half-dot delay is dropped. No all-enabled instant is replayed: the
  rest of the PPU, which says what is up, is read after this slot, and the
  line's level is derived from the sources and the new enables
  (`Ppu::stat_state_from_older`).
- **`opt<3>`, the double-speed drop marker** (v2-v35; line, dot of the last
  double-speed write that dropped the LYC enable): dropped. It records where
  a past write was; this engine's line is a function of the enables, a
  write on its way and the sources, none of which it changes.
- **The write on its way** (`opt<5>`): v2-v25, whose earlier clock landed the
  mode-source bits first and the LYC enable with the final value, now give
  it the final value (one landing here); v26-v35 keep the first, which that
  clock stored equal to the final one.

Tests: `stat_engine_tests::a_line_153_dmg_write_lands_and_the_drop_marker_is_dropped`
(v35, v18, v5 with both slots set, v4 with the marker: the enables and FF41
read `48`), `a_v2_to_v25_write_on_its_way_lands_its_final_value` (v18: final;
v30: first); `tests/savestate_migration.rs`
`a_v5_to_v35_stream_with_its_optional_slots_set_loads_and_lines_up`: five
`stat/` fixtures (v18, v27, v30, v35 ×2) with the tags patched in at 24 and
22 bytes before the palette RAM. With the marker set the loaded machine's
`save_state` is byte-identical to the unpatched fixture's; with the line-153
write holding FF41's own enables it is identical too, and with another value
FF41 reads it while FF40, FF42-FF4B line up. Red first: `Truncated` on both
slots, and v18 landed `08` where its final value was `48`.

### The STAT fuzz resynchronised

Implementation role, 2026-12-08 (uncommitted in the clone). `tests/oracle.rs`
`compare_frames` no longer stops at a window-line rise the CPU saw
(`Rise::Diverged`). It resumes from the oracle's state at that instant: the
end of the exempt record's step, or of the first later step that writes
neither FF0F nor FF41 (`resume_after`; their write-commit borrow is not in a
save state), saved by `obs_trace --save-at`, loaded here, and compared with
the oracle tracing on from the same instant; again at each later such rise,
to the case's last frame (`compare_stretch`). Every test that uses
`compare_frames` gets it; only the STAT fuzz has such rises.

- **Dumps after a save.** `obs_trace` refuses `--dump` with `--save-at`.
  Saving does not change its run, so a stretch's frame is cut out of dumps
  of the run without a save: the steps ending inside that frame's T-cycles,
  from every frame of that run the range overlaps (`Saved::dump`, the last
  two kept in `Dumps`).
- **Cost.** The oracle cannot load a state, so each resync replays the
  oracle from power-on to the instant. A stretch from a saved state first
  looks one frame ahead (where rises are dense the next one is there), one
  local run gives its frame line, its dump and each step's window flag
  (`trace::trace_with`), and the fuzz's cases run on
  `SLOPGB_ORACLE_JOBS` threads (`check_all`). Seed 5 needs about
  1 810 resyncs on each DMG-family model and 4 350 on each CGB-family one,
  about 3.7 CPU-hours in all here (at a host load average of 30-200); the
  other seven seeds take about a minute together. `SLOPGB_ORACLE_MODEL=<name>` keeps one model and
  `SLOPGB_STAT_FUZZ_FROM=<T-cycle>` starts each case from the oracle's state
  there, so a long case can run in pieces.
- **A second exempt shape.** Resynced, seed 2's DMG family reached a line
  where the oracle's rise comes ahead of this tree's: line 115, WX `4F`, the
  window starts at dot 176, WX is written `CA` at dot 200; the oracle raises
  IF bit 1 at the bare line's dot, ahead of its own FF41 flip (which still
  waits out the stall), and this tree keeps the rise one dot after the flip,
  the stall running its six dots whatever WX does next
  ([The mechanism on the die](#the-mechanism-on-the-die), items 3 and 4).
  It is the same decision as task 5's (the rise follows the pixel counter,
  not the oracle's window terms), so `exempt_record` takes it: IF set in the
  oracle and clear here, set here within the next three records (six dots,
  two to a record in double speed), with the other conditions as before.
  The same two records differ with the oracle's state loaded at 563 636 and
  at three later instants up to 60 dots before the rise, so it is not a
  load artefact. Seed 2 is where it first failed; whether other seeds pass
  through it was not counted.

Coverage (frames compared per case of 60; "before": to the first rise the
CPU saw):

| Seed | DMG family (5 models) | CGB family (3 models) |
|---|---|---|
| 0 | 60 → 60, no exempt rise | 1 → 60, 3 resyncs |
| 1 | 0 → 60, 16 resyncs (one is the exempt instant 600 312) | 1 → 60, 34 (one is the exempt instant 76 966) |
| 2 | 2 → 60, 48 | 2 → 60, 21 |
| 3 | 6 → 60, 26 (one is the exempt instant 436 816) | 4 → 60, 4 |
| 4 | 9 → 60, 1 | 9 → 60, 1 |
| 5 | 5 → 60, about 1 810 | 4 → 60, about 4 350 |
| 6 | 3 → 60, 1 | 3 → 60, 2 |
| 7 | 3 → 60, 1 | 60 → 60, 1 resync (the exempt instant 143 736: line 138, double speed, an LCDC.5 clear inside the drawing window) |

The steps ending at 600 312 and 436 816 (DMG family, seeds 1 and 3) and at
76 966 and 143 736 (CGB family, seeds 1 and 7) follow the 2026-12-08 window
decision ([ppu-window.md](ppu-window.md), "Decision (2026-12-08)"): the
comparison resumes there from the oracle's state, and
`STAT_FUZZ_WINDOW_EXEMPT` fails a listed instant that stops differing. (With
the window de-bias landed, 76 966 matches the oracle: [ppu-window.md](ppu-window.md),
"Oracle exemptions on the STAT engine".)

In all, 692 of 3 840 case-frames before, 3 840 after (the four exempt instants resynchronised). Seeds 0-4, 6 and 7 ran
as one test process each (`SLOPGB_STAT_FUZZ_FIRST`); seed 5 ran per model in
pieces of 0.1-0.2 M T-cycles (from the oracle's frame boundaries and the
resync instants of earlier pieces), each piece run until it passed the next
piece's start; no piece differed.

Results (2026-12-08, default profile, `SLOPGB_REQUIRE_ROMS=1`, target dir
`target/statimpl`): core lib 1145 pass; gbtr 232 pass, 2 ignored, golden
included, census 7199 rows pass (+5 demo), none baselined; mooneye 94;
`savestate_migration` 9; every other core test target passes but
`provenance_allowlist_is_exact` (this clone's sandbox, as before). Oracle:
`oracle_stat_fuzz` seeds 0-7 as above; `oracle_stat_irq` (1377 ROMs) and
`oracle_oam_dma` (451 ROMs) one process per ROM, all pass;
`oracle_corpus`, `oracle_fuzz`, `oracle_save_state`,
`oracle_oam_dma_save_state`, `oracle_oam_dma_fuzz`,
`oracle_stat_irq_save_state` (per ROM), `oracle_stat_irq_save_state_line_start`
and the three `small_items` tests pass. clippy `--all-targets -D warnings`
and fmt clean; frontend 793 pass, 1 fails as before (the developer's
RAM-init setting). Not run: `doc_symbols` (read-denied doc),
`/rust-diff-review` (git is denied).

### Clean-room record

Specification (e20b77a5), the Fable task-3 analysis (2135ddf5) and the implementation (100c697c) ran as separate sandboxed sessions with no access to the ported engine, its history or any emulator source tree. Their transcripts show reads of the plan, Pan Docs, the DMG-CPU B schematics, the gambatte `hwtests`, gbmicrotest, mooneye and mealybug sources and oracle runs only. The first specification sessions ran on the preparation before its rebase onto the comment scrub (c4675b8f); in the files they read, the scrub changes two upstream names unrelated to STAT. The implementer's base (92c9bad0) kept no line the scrub removed, but it did keep the port's single-source shape at the boundary: a "mode source" argument with a `0xFF` none value, the `stat_write.rs` and `line_clock.rs` helpers built on it, and three STAT tests asserting the port's dots. The session deleted the helpers, built the specification's four sources and rewrote those tests (G6). It rebuilt the FF0F read arm from the oracle's behaviour as a documented compensation, with its own gates rather than the port's. The audit (2026-12-08) found no copied expression against the port, SameBoy's `GB_STAT_update` or STAT write conflicts, or gambatte's LYC and mode-0 interrupt code: the line is an OR over four line-clock sources with a fixed in-dot order, where the port selected one mode source per dot and poked line 144's pulse into IF. Two choices depart from the oracle below its observable resolution: the DMG LYC register on the 4-dot cadence of the die (an FF45 write taken one dot later, inside its own M-cycle) and the halt tag on every line-start pulse rise (read on the DMG family only). Verdict PASS-WITH-CHANGES, the changes being the v2-v37 save-state readers (variable-width v2-v35 slots, the v29-v35 LCD-off LYC register, the line level re-derived for v36-v37), the v37 fixture and this record. The FF0F read arm is removed by the follow-up that moves the window-line mode-0 rise to dot `260 + SCX mod 8`. The S1-S3 old-save readers (`4e8e0390`), the window-line rise with the FF0F read arm removed (`dd845d78`), and the old-save option slots with the resynchronised STAT fuzz (`4cfb24e9`) landed after this record, on this branch.

### De-bias: ROM-source analysis

Implementation role, 2026-12-08 (uncommitted in the clone). Each oracle-only
item of this plan was switched to the alternative the hardware structure
gives, in a scratch copy, and the gbtr census run (`SLOPGB_REQUIRE_ROMS=1
SLOPGB_GBTR_CENSUS=<file> cargo test -p slopgb-core --test gbtr`, default
profile) against an unmodified run of the same tree (7199 rows pass, the 5
`demo` rows as designed). The ROM sources were then read for the rows that
bear on each item (gambatte `hwtests` asm; the `p` and `seen` columns of
[stat-irq/rungs.tsv](stat-irq/rungs.tsv) and
[stat-irq/window_rungs.tsv](stat-irq/window_rungs.tsv)). Die evidence is
DMG-CPU B page 21 read as an image this session. Gambatte file names
`_dmg08` / `_cgb04c` are captures on a DMG-CPU-08 and a CPU CGB C; an `x`
before a result word (`_xout0`) is an expectation no capture backs (the
harness exempts those ROMs, `tests/gbtr/gambatte.rs` `EXEMPT`).

| # | Item | Census rows that change | Golden | Verdict | Change |
|---|---|---|---|---|---|
| 1 | Double-speed LYC register on every dot | none | 1 line: `m0enable/lycdisable_ff45_ds_2_xout0` [Cgb] now prints `0`, its file name's value | artefact | 4-dot cadence at both speeds |
| 2 | LCD off freezes FF41 bit 2's flag as the LYC register | none | unchanged | artefact | the register keeps its own value |
| 3 | CGB WX = 166 mode-0 rise one dot after the bare line's | none | unchanged | artefact | the bare line's dot; the latch is gone |
| 4 | DMG mode-0 level held up through the fetch of objects on X = 167 | none | unchanged | artefact | low from the dot after the rise to the end of the fetches |
| 5 | DMG 0 follows the DMG rules | — (no term to switch) | — | undecided | none |
| 6 | CPU CGB E and AGB follow the CPU CGB C rules below an M-cycle | — (no term to switch) | — | undecided | none |
| — | Window-line rise (`260 + s`, reads, dispatch, HALT, double speed) | — | — | decided by task 5, not reopened | — |

**1. The double-speed LYC register.** The old engine took `LY == LYC` on
every double-speed dot (holding on dots 455, 0, 1 and 153's 7-9), against the
single-speed 4-dot cadence of constant 9. *Rows.* The double-speed LYC
interrupt rows (`lycEnable/ff45_enable_weirdpoint_ds{,_lcdoffset1}_{1-4}`,
`lyc153_late_ff45_enable_ds_{1-6}`, `_ds_lcdoffset1_{1,2}`,
`lycwirq_trigger_ly00_stat50_ds{,_lcdoffset1}_{1,2}`, `ff45_disable_ds_{1,2}`,
`late_ff45_enable_ds{,_lcdoffset1}_{1,2}`, `lyc0_ff45_disable_ds_{1,2}`,
`miscmstatirq/lycwirq_trigger_m0_late_ly44_lyc45_ds_{1-4}`, all cgb04c) each
write FF45 once on a 2-dot grid and read FF0F once, 2 to 28 dots later. The
plain and `lcdoffset1` sets interleave, so the write instants resolve to the
dot (no IRQ for `seen` 455-2 of the weirdpoint pair, 456-2 for line 153), but
every boundary falls where a register taken on dots `2 mod 4` and one taken
every dot agree: the census does not move. The one ROM that separates them is
`m0enable/lycdisable_ff45_ds_2_xout0`: LYC = LY + 1 matched, STAT = `48`, IF
cleared, LYC = `FF` written one double-speed M-cycle after
`lycdisable_ff45_ds_1_cgb04c_out2` (`seen` 250 → 252), FF0F read at `p = 295`.
On every dot the register drops at 252 and the SCX-0 mode-0 rise at 254 is an
edge (`2`); on the cadence it drops on 254, after the CGB mode-0 rise
(constant 11), and the line never falls (`0`, the ROM's expectation). Its
neighbours with a capture fit both: `scx1_ds_1` (`seen` 254, rise 255: `2`),
`scx1_ds_2` (`seen` 256: `0`). *How the port got there.* A per-dot compare
with those holds is the double-speed FF41 flag's shape
(`ly0/lycint152_lyc153flag_ds_{3,4}`, `LYC153_FLAG_END_DOT_DS`); used for the
interrupt it meets every captured double-speed row, and no captured row
asked for the cadence. *Hardware.* The register (`ROPO`) is clocked by the
line clock `TALU` (page 21), a PPU signal that CPU double speed does not
change; the single-speed CGB rows already show the 4-dot cadence on the CGB
(constant 9; `m0enable/lycdisable_ff45_{2,3}` [cgb04c] `out0` need it). The
same cadence at both speeds is the structure, and it gives the one
double-speed expectation that tells them apart. *Change.* `Ppu::take_lyc`
takes the compare on dots `2 mod 4` at both speeds. Golden: that ROM's
[Cgb] line, `0285199a1610657c` (`2`) → `28ceffd1b2178f25` (`0`). Oracle (G8):
departs where a double-speed register change falls between two dots `2 mod
4` and a sample sees it (the specification's 11 runs of the Oracle-only
table, each one or two M-cycles later, before a verdict read that agrees, except `lycdisable_ff45_ds_2_xout0`, whose verdict read takes `E0`).

**2. The value LCD off freezes.** The old engine set the LYC register to
FF41 bit 2's per-dot flag at the LCD-off write. *Rows.* `lycEnable/lcdoff_lycirqen_{1-4}`
(DMG/CGB: LCD off a few dots into line 146 after the LYC = `92` wake;
`E2`/`E0` as the retained match meets STAT = `40`), `enable_display/disable_display_regs_{1-3}`
(LCD off when LY first reads `92`; FF41 `E4` / `E0`) and mooneye
`stat_lyc_onoff` (off a few dots into line 144) all switch the LCD off where
the flag and the register agree (more than 4 dots into a line, no FF45 write
in the 4 dots before); census unchanged. *How the port got there.* Those rows
read FF41 bit 2 after the switch, so the flag as FF41 shows it is the
observable to keep. *Hardware.* Page 21: FF41 bit 2 is driven (tribuffer
`SEGO`, through `RUPO`) from `ROPO`'s output, the flip-flop that also feeds
the LYC pair of the line (`SUKO` A0/B0); `ROPO` is clocked by `TALU`, which
stops with the LCD, and is reset only by the line its neighbours, the FF41
enable flip-flops, share. With the clock stopped it holds what it last took.
The two differ on dots 0-1 of a line (the flag has left the ending line, the
register still holds it) and in the 1-3 dots before the register takes a new
FF45 value. *Change.* `Ppu::write_lcdc` keeps the register's value
(`Ppu::lyc_latch`). Oracle (G8): departs only for an LCD-off in those dots.

**3. The CGB WX = 166 rise.** The old engine raised the mode-0 interrupt
through a latch at the last pixel position, one dot after the bare line's
dot. *Rows.* `window/m2int_wxA6_m0irq{,2}_{1,2}`,
`m2int_wxA6_spxA7_m0irq_{1,2}` [dmg08, cgb04c]: STAT = `08` early, FF0F read
at `p = 254` (`0`) and 258 (`2`), the rise in dots 253-256;
`m2int_wxA6{,_scx2,_scx3,_scx5}_m3stat_*`, `_ds_*` [cgb04c]: FF41 mode 0
from the bare dot + 6 (the CGB does start this window);
`m0enable/enable_wxA6_2x_spxA7_{1-4}`, `_ds_{1-4}`: STAT = `08` landing on
dots 250-262 and FF0F read 12 dots on, `2` in all eight, no edge bracketed.
Census unchanged. *How the port got there.* A latch placed inside the
four-dot bracket. *Hardware.* The rise is the pixel counter reaching its end
value ([The mechanism on the die](#the-mechanism-on-the-die), items 1-4);
a window's stall starts on the edge after the WX match, which for WX = 166 is
the edge that took the counter to the end, so it cannot delay the rise. That
is how objects on X = 167 are already treated (the interrupt projection
leaves out fetches matched on the last position). *Change.* The interrupt
projection leaves out a window start on the last position
(`Ppu::window_draws_nothing`), and `Ppu::wx166_irq_latch` is deleted: the
rise is the bare line's dot at both speeds. Oracle (G8): IF one dot earlier
on CGB lines with WX = 166 and FF41 bit 3 set.

**4. The DMG level during the fetch of objects on X = 167.** *Rows.*
`sprites/10spritesPrLine_10xposA7_m0irq_{1,2}` [dmg08]: nine objects on
X = 167, FF0F `0` at `p = 254` and `2` at 258 while FF41 reads mode 3 to 306
(`_m3stat_{1,2}`): the flag sets when the counter reaches its end, before
the fetches. `m0enable/enable_wxA6_2x_spxA7_{1-4}` [dmg08] (one object on
X = 167; the second OAM entry is off screen): STAT = `08` lands on dots 250,
254, 258, 262 and FF0F is read on 264-276, after the fetch; a DMG FF41 write
sets the flag whenever a source is up (constant 15), and the level comes
back up when the fetch ends, so `2` either way. Census unchanged. *How the
port got there.* The rule "the interrupt does not wait for objects at X 167"
set the level at the rise and nothing took it down. *Hardware.* Page 21:
`WODU` = (counter at its end, `XUGU`/`XANO`) AND NOT `FEPO` (an object
matched at the counter), and the HBlank source `TARU` = `WODU` AND NOT vblank:
while the matched objects wait for their fetch the source is low; the flag
the rows see set at the counter's end is the edge before `FEPO` settles
(item 6 of the die section). *Change.* On the DMG family the mode-0 source
reads low from the rise's own dot (after its edge) until the visible flip on
a line with objects on X = 167; at the flip it rises again, an edge if the
line was low. The CGB side is not derived: it keeps the source up, as
before. `m0enable/enable_wxA6_2x_spxA7_{1,2}` and `_ds_{2,3,4}` [cgb04c] land
STAT = `08` after the rise and read the flag set while FF41 still reads mode
3, and the die (a DMG's) does not show why the CGB differs. Oracle (G8): IF
differs only where the CPU clears IF or
enables the source between the rise and the end of those fetches.

**5. DMG 0** and **6. CPU CGB E / AGB.** No term to switch: the engine has no
per-revision rule, and nothing on the die (a DMG-CPU B) or in the captures
(aligned-grid only for those revisions) says how they differ. Mooneye
`stat_irq_blocking`'s header records a fail on DMG 0 without saying how.
Left as is.

**Where the code is.** Item 1: `Ppu::take_lyc` (`ppu/stat_engine.rs`).
Item 2: `Ppu::write_lcdc` (`ppu/regs.rs`); `Ppu::derived_lcd_off_match` now
serves only the pre-v36 save-state conversion. Item 3: `Ppu::projection`
(`ppu/render/mode0.rs`) leaves the window-start term out of the interrupt's
view when `Ppu::window_draws_nothing`; `Ppu::wx166_irq_latch` and its call
in `Ppu::m0_flip_events` are deleted. Item 4: `Ppu::mode0_held_by_objects`
gates the HBlank source in `Ppu::stat_sources`; step 2 of
`Ppu::stat_dot_events` evaluates the line once with the source up before the
gate (the flag sets on the counter's arrival). No state is added: the gate is
a function of the render's object list and the visible flip, so the save
state is unchanged. The re-rise at the end of the fetches is seen by the
first evaluation of the flip's dot (step 1), not step 2; no row orders it
against a DMG LYC register change on the same dot.

**Tests (G6).** Red first: each new test failed on the unchanged tree.

| Test | Change | Now covered by |
|---|---|---|
| `stat_engine_tests::the_double_speed_register_takes_lyc_on_every_dot` | replaced | `the_double_speed_register_keeps_the_line_clocks_cadence` (seen 103 → taken 106; `lycdisable_ff45_ds_{1,2}`'s gap / no gap) |
| `render_tests/pipeline.rs` `wx166_latch_waits_for_the_last_pixel_position` | removed with the latch | `stat_engine_tests::a_window_on_the_last_position_leaves_the_rise_on_the_bare_dot` (WX `A6`, both models and speeds, SCX 0-7: `254 + s`; CGB was `255 + s`) |
| `mod_tests/stat_lyc.rs` `lyc_flag_frozen_while_lcd_off`, `lyc_no_edge_when_comparison_unchanged_across_off_on` | the LCD goes off 8 dots after the FF45 write instead of 1 (no CPU makes two writes less than 8 dots apart on a DMG; the register takes a DMG value within 4) | themselves; mooneye `stat_lyc_onoff` (16 dots apart, all 8 models) |
| new | `stat_engine_tests::lcd_off_keeps_the_lyc_registers_own_value` (line 6 dot 1, LYC 5: FF41 bit 2 `0` before, `1` after LCD off; DMG and CGB) and `objects_on_the_last_position_hold_the_dmg_mode_0_source_down` (two objects on X 167: the edge on dot 254 on both models, then DMG low until the flip and an edge there, CGB high throughout) | — |

**Golden (G3).** One line, item 1:
`gambatte/m0enable/lycdisable_ff45_ds_2_xout0.gbc [Cgb]`, framebuffer
`0285199a1610657c` → `28ceffd1b2178f25` (the digit `2` → `0`, the file name's
`xout0`), audio unchanged. The other 9019 lines are unchanged.

**Oracle differential (G8).** Against a base copy of this tree (the same
tree without the four changes), case by case:

| Test | Base | This change |
|---|---|---|
| `oracle_stat_irq` (1377 ROMs × 8 models, one process per ROM) | departs on DMG 0 in every ROM (VRAM at frame 0: the merged base, not this plan) | the same, plus 11 ROMs on CGB, CGB E and AGB, all item 1: `lycEnable/ff45_enable_weirdpoint_ds_4`, `ff45_enable_weirdpoint_ds_lcdoffset1_4`, `late_ff45_enable_ds_lcdoffset1_1`, `lyc153_late_ff45_enable_ds_4`, `lyc153_late_ff45_enable_ds_lcdoffset1_1`, `lycwirq_trigger_ly00_stat50_ds_2`, `lycwirq_trigger_ly00_stat50_ds_lcdoffset1_2`, `miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_{1,2}`, `lycwirq_trigger_m0_late_ly44_lyc45_ds_4`, `m0enable/lycdisable_ff45_ds_2_xout0` (IF bit 1 rises one or two M-cycles later, before the verdict read, which agrees; on `lycdisable_ff45_ds_2_xout0` it does not rise before the read, which takes `E0` where the oracle's takes `E2`, the golden's one moved line). These 33 cases are exempt in `oracle_stat_irq` (`LYC_CADENCE_EXEMPT` in `tests/oracle/lyc_cadence.rs`): each must still depart, and only in IF bit 1 up to that read. `oracle_stat_irq_save_state` loads one of them, `lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2`: from the 13 loads `DEPARTING_LOADS` lists (STAT writes 0 and 1 at each of the offsets 0, 1, 2, 3, 57 and 114 M-cycles, write 2 at 0; CGB family) it must depart, in two lines and only so; every other load must match (G8) |
| the same, `window/m2int_wxA6*` and `m0enable/enable_wxA6*` with the window-rise exemption off | as above | plus `m0enable/enable_wxA6_2x_spxA7_ds_1` on the CGB family (item 3: IF one record early, the row the specification could not replay); with the exemption on it is passed over |
| `oracle_fuzz`, `oracle_window` | 8 and 292 cases depart (DMG 0 at frame 0, and the window plan's) | identical to base |
| `oracle_save_state`, `oracle_stat_irq_save_state_line_start` | — | pass |
| `oracle_stat_fuzz`, seeds 0-7, one program each | seeds 1, 3, 7 depart after a resync or in FF41's mode bits (C3 against C0), on DMG 0 everywhere | identical to base on seeds 1, 3, 7; seeds 0, 2, 4, 6 pass on the seven other models; seed 5 not finished in 9 minutes |

Not run: `oracle_corpus` and `oracle_irq_halt_stop` (past 9 minutes at a host
load average of 30-45), `oracle_stat_irq_save_state`, the OAM DMA, IRQ and
SGB differentials. Item 2 and item 4 moved no oracle case run here.

**Repairs to the merged tree.** The session's base (`4cfb24e9`) did not
build, and the session repaired it (a stray brace in `ppu/stat_write.rs`, the
retired halt tags, the engine's layout keyed on v42, a window save-state test
field). `rederive`'s own merge (`0b3e8005`, `51cf8744`) had made the same
repairs, so this change landed on `rederive` with that merge's version of each
and only the de-bias hunks above. `m0_rise`, the deleted latch and its two
tests are in `tests/doc_symbols.allow` with the other removed names.

**Results** (2026-12-08, default profile, `SLOPGB_REQUIRE_ROMS=1`, target dir
`target/debias`): core lib 1189 pass; gbtr 232 pass, 2 ignored, golden
included; census 7199 rows pass (+5 `demo`), identical to the base run;
mooneye 94; the fuzz, game_quirks, integration, line_clock, bootrom, mbc6,
savestate_window, sgb_bootrom, source_size and audio_input_smoke targets and
the non-ignored `oracle` tests pass;
`savestate_migration` 9 of 10 (a v41 fixture, which `rederive` has);
`provenance_allowlist_is_exact` fails on this clone's sandbox only (the
`.claude/settings.local.json` placeholder, the read-denied
`floor-history.md`). clippy `--all-targets -D warnings` and fmt clean.
Frontend 793 pass, 1 fails as before (the developer's RAM-init setting). Not
run: `doc_symbols` (read-denied doc; the removed names are added to
`tests/doc_symbols.allow`), realtime_perf, `/rust-diff-review` (git diff is
denied).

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
