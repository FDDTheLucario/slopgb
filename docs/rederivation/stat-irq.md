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
