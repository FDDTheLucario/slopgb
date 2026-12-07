# Plan: the failing cases hardware passes and SameBoy does not

Every row of [`floor-census.tsv`](floor-census.tsv) whose SameBoy verdict is
`FAIL` has a hardware-captured expectation (51 rows on 2026-12-06, after
workstreams D and F are lifted):

| provenance | rows |
|---|---|
| gambatte `cgb04c` / `dmg08` hex and audio captures | 24 |
| gambatte reference PNGs | 17 |
| mealybug hardware photos | 9 |
| age device-verified ladders | 1 |

So hardware passes all of them, with one correction found in workstream B:
twelve of the seventeen PNG rows are not captures of the model they are run
on (eight are gambatte's own frames for a `dmg08` console, four are CGB
pictures judged on the DMG). SameBoy is no oracle here and no reference
port exists. Each workstream derives the mechanism from the captures the way
[`line-start-timeline.md`](line-start-timeline.md) did: sibling ladders
(`_1`/`_2`/… differ by one NOP, `cmp -l`), `lcd_offset` / `_ds` / `scxN`
variants to refine brackets to the dot, our emulator as the CPU-side
instrument (`examples/probe_iotrace.rs`), and passing siblings as constraints.
No row-fitted laws; every instant cites the rows that bracket it; the default
census loses nothing; deleting a legacy compensation counts as progress.

## Status (2026-12-06)

| workstream | rows | outcome |
|---|---|---|
| A. APU event timing | 21 | all lifted |
| B. DMG BGP writes during mode 3 | 12 | none lifted, all exempt: the `2 + (dot & 1)` parity commit is replaced by a derived blend lag, and the references are not what a DMG shows (see below) |
| C. Render-register writes | 17 | 12 lifted, 5 classified |
| D. Line 0's dot before mode 2 on CPU CGB C | 4 | all lifted (DMG-cart boot hand-off 4 dots on) |
| E. The speed switch's TIMA edge on CPU CGB E | 1 | lifted (one reset instant, the divider carry cut) |
| F. DMG STAT / LYC writes | 4 | all lifted |

The floor census holds 3 rows, all hardware-pass rows SameBoy also fails;
the 4 asset defects and the 12 DMG palette ROMs whose reference is not what a
DMG shows are exempt ([`test-status.md`](test-status.md)). No failing row is
one SameBoy passes.

## Test ROM sources

Read a failing row's source before deriving from it: it says what the kernel
writes, when, and which rung reads what. Shallow clones live outside the repo
in `~/.cache/slopgb-test-rom-src/` (re-clone with `git clone --depth 1` if
missing):

| suite | clone | sources |
|---|---|---|
| gambatte hwtests | `gambatte/` (pokemon-speedrunning/gambatte-core; the original sinamas repo is private) | `test/hwtests/<dir>/<name>.asm`, named like the ROMs |
| age | `age-test-roms/` (c-sp/age-test-roms) | per-ROM `.asm` |
| mealybug | `mealybug-tearoom-tests/` (mattcurrie) | `src/*.s` |
| gbmicrotest | `gbmicrotest/` (aappleby) | `.s` per ROM |
| same-suite | `SameSuite/` (LIJI32) | `.asm` |
| mooneye | `mooneye-test-suite/` (Gekkio); also `test-roms-src/` in the repo | `.s` |
| wilbertpol | `mooneye-gb/` (wilbertpol fork) | `tests/` |

## Workstreams

### A. APU event timing (21 rows) — DONE 2026-12-06

All 21 rows pass; the derived instants and their evidence are in
[`apu.md`](apu.md) ("Derived instants: power-on and trigger restart", "…: the
pulse step clock"). The rules ride the derived line clock, so the legacy
census is unchanged. Open: CPU CGB C's power-off anchor of the 1 MHz phase is
inferred across two suites, not captured in one kernel (a CPU CGB C run of
same-suite `channel_1_align_cpu` would settle it).

| rows | what differs |
|---|---|
| `speedchange/speedchange{,2,3}{,_nop}_ch1_duty0_pos6_to_pos7_timing{,_nop}{,_ds}_2`, `speedchange_ch1_nr4init_duty0_pos6_to_pos7_timing_2` [Cgb] (11) | ch1 duty step position across a speed switch: we output constant, hardware sound |
| `sound/ch1_duty0_pos6_to_pos7_timing_ds_6` [Cgb] | the same step in double speed |
| `sound/ch1_init_reset_sweep_counter_timing_{4,10}`, `ch2_init_reset_env_counter_timing_{5,7,11,15}` | the sweep / envelope counter reset against a trigger write |
| `sound/ch2_late_reset_nr52_2b` [Cgb, Dmg], `ch2_late_reset_nr52_ds_2b` [Cgb] | an NR52 power-off write against ch2's state |

Derive, from the passing siblings of each ladder (`_1`, `_3`, … and the
`same-suite` APU ROMs, which all pass), the instants of: the duty-step clock
relative to the CPU write sample; the DIV-APU frame-sequencer event relative
to DIV across a speed switch's pause (the APU keeps or loses a clock during
STOP — `apu.set_double_speed_lag`); the sweep/envelope reload on trigger; the
NR52 power-off edge. Start with `ch2_late_reset_nr52` (one write, hex verdict,
both models) as the anchor, then the counter resets, then the switch rows.
Independent of every other workstream.

### B. DMG BGP / palette write during mode 3 (12 rows)

| rows | what differs |
|---|---|
| `dmgpalette_during_m3/dmgpalette_during_m3_{3,4,5}`, `_scx1_4`, `scx3/dmgpalette_during_m3_{4,5}` [Dmg] | the pixel a BGP write first colours (1 px or one column off) |
| `dmgpalette_during_m3/lycint_dmgpalette_during_m3_{3,4}` [Dmg] | same, LYC-anchored |
| `halt/lycint_dmgpalette_during_m3_{1..4}` [Dmg] | same, after a HALT wake on DMG |

Derive the DMG BGP write → pixel instant against the pixel pipe (which pixel
is the first to use the new value, per SCX phase), from the gambatte PNG
ladders plus mealybug `m3_bgp_change{,_sprites}` and age `m3-bg-bgp`. Today's
rule (`2 + (dot & 1)` in `stage_write`, the EVEN-grid commit) is a fitted
term — replace it. The `halt/` rows then also need the DMG HALT-wake rule
(D2 table) to land the stream on the right rung. **In flight:** the agent on
age `m3-bg-bgp` [Dmg, CgbE] derives the same instant; start B from its
result.

**Status (2026-12-06): the rule is derived; none of the 12 references is
what a DMG shows, and the 12 ROMs are exempt from the matrix**
(`tests/gbtr/gambatte/dmg_palette.rs`). The rule and its evidence are in
[`line-start-timeline.md`](line-start-timeline.md), "Palette writes on the
DMG". The register reads `old | new` on the dot the write is sampled on and
the written value from the next, the dot an LCDC write lands on
(`line_clock::dmg_palette_blend_lag`): read off the mealybug `m3_bgp_change`
DMG-blob photograph (pulses to a darker shade thirteen pixels, to a lighter
one eleven) and matched on all 72 lines of age `m3-bg-bgp-dmgC.png`. The
first pixel is latched after the write of its own dot, which is one rule
for a palette and for LCDC.0 (`Ppu::first_pixel_latch`). The
`2 + (dot & 1)` stage is deleted on both clocks: its parity term never
fired, a DMG write M-cycle always starting on an even dot.

| rows | outcome |
|---|---|
| `dmgpalette_during_m3/dmgpalette_during_m3_{3,4,5}`, `_scx1_4`, `scx3/dmgpalette_during_m3_{4,5}`, `lycint_dmgpalette_during_m3_{3,4}` [Dmg] | exempt: the reference is not a capture and two device sources contradict it. Each differs from the rule by the blend pixel of its `$FF` → `$00` write and by nothing else. A `_dmg08.png` is a picture gambatte draws (one PNG writer for all 133 and the 198 `_cgb04c.png`, one commit), the exact negative of the 2006 `_gba.png`, and gambatte moves a DMG palette at one instant. The mealybug photograph and age `m3-bg-bgp-dmgC.png` line 8 (a DMG-CPU-08 board, as gambatte's) have the same instruction on the same dot with the same colour-0 bits, and both keep x 1 dark. The test holds each frame to its `_dmg08.png` plus the blend pixel |
| `halt/lycint_dmgpalette_during_m3_{1..4}` [Dmg] | exempt: no DMG reference exists. Upstream's runner has no case for these ROMs; the untagged 2006 `.png` the harness fell back to is a CGB picture, which `Model::Cgb` reproduces pixel for pixel: the CGB HALT wake (one M-cycle after the running dispatch, where D2 puts the DMG's on it) and CPU CGB C's palette instant. The test holds `Model::Cgb` to the `.png` and `Model::Dmg` to the stripe its own write dots give |

Still open: the CPU of gambatte's DMG-CPU-08 console is not recorded, and
no source has a palette write on a CPU A or B. A photograph of
`dmgpalette_during_m3_4` on a CPU B says whether the blend is every DMG's.

### C. Render-register writes on single speed and with objects (14 rows)

| rows | what differs |
|---|---|
| mealybug `m3_lcdc_bg_en_change` [Dmg], `m3_lcdc_win_en_change_multiple_wx` [Dmg] | LCDC.0 / LCDC.5 mid-line on DMG |
| mealybug `m3_lcdc_obj_size_change{,_scx}` [Dmg, Cgb] | LCDC.2 mid-line, single speed |
| mealybug `m3_lcdc_tile_sel_change{,2}`, `m3_lcdc_tile_sel_win_change{,2}` [Cgb] | LCDC.4 mid-line on CGB (BG and window) |
| `bgtiledata/bgtiledata_spx08_ds_4` [Cgb] | LCDC.4 around an object fetch |
| `scx_during_m3/scx_during_m3_spx2{,_ds}`, `scx_attrib_during_m3_spx2_ds` [Cgb] | pixel 0's colour on an object line after an SCX write |
| `scx_during_m3/old/offset_3/scx_during_m3_ds_3` [Cgb] | the map column changes at x = 141, ours at 144 |
| `window/late_disable_late_scx03_wx0f_2` [Cgb] | the cost of an LCDC.5 clear after the window start is decided (bracketed to 1-3 dots, `DECIDED_START_COST`) |
| `sprites/10spritesPrLine_10xposA7_m0irq_2` [Dmg, Cgb] | ten objects at X = 167 against the mode-0 interrupt |

Extend the "Render-register writes" table of `line-start-timeline.md`
(double-speed SCY / WX / LCDC.2 / LCDC.5 cut-offs `θ`, intersected with the
single-speed ladders) to every LCDC bit and to object lines: for each
register bit, the fetcher step that samples it (tile number, data low, data
high, object fetch), measured in `p`. The mealybug photos give per-pixel
evidence on both models; the gambatte hex rows bracket the instants. Replace
the fixed render-write staging delays (`RENDER_LCDC_DELAY{,_CGB}` in
`ppu/regs/stage.rs`) with one sampled-at-fetch-step rule. Do the LCDC.2 /
LCDC.4 single-speed rows first (the double-speed cut-offs are already
derived), then object lines, then the window-start cost.

**Status (2026-12-06): 12 of 17 cases lifted, the rest classified.** The
rules and their photo / hex evidence are in
[`line-start-timeline.md`](line-start-timeline.md), "Render-register
writes" ("Every LCDC bit, and object lines"); `RENDER_LCDC_DELAY{,_CGB}` are
gone (`line_clock::lcdc_pipe_lag`, one landing dot per model, each consumer
reading at its own step).

| rows | outcome |
|---|---|
| mealybug `m3_lcdc_bg_en_change` [Dmg], `m3_lcdc_obj_size_change{,_scx}` [Dmg], `_scx` [Cgb], `m3_lcdc_tile_sel_change{,2}`, `m3_lcdc_tile_sel_win_change{,2}` [Cgb] | lifted (8) |
| `bgtiledata/bgtiledata_spx08_ds_4` [Cgb] | lifted: the write lands on a tile-data read |
| `sprites/10spritesPrLine_10xposA7_m0irq_2` [Dmg, Cgb] | lifted: objects at X 167 hold the mode, not the mode-0 interrupt |
| `window/late_disable_late_scx03_wx0f_2` [Cgb] | lifted: a clear sampled up to four dots past the stop cut-off calls the decided start off. `DECIDED_START_COST` stays bracketed to 1-3 dots (2 charged): every rung that reads such a line is one of the two samples that bracket it |
| mealybug `m3_lcdc_win_en_change_multiple_wx` [Dmg] | lifted: the DMG window logic takes LCDC.5 on the pipeline's landing dot, half a dot behind its own latches ([`line-start-timeline.md`](line-start-timeline.md), "The DMG window start") |
| `scx_during_m3/scx_during_m3_spx2{,_ds}`, `scx_attrib_during_m3_spx2_ds` [Cgb] | lifted, not timing: pixel 0 is OBJ palette 0 colour 2, which the ROM never writes. The capture's `$4261` is bytes 4-5 of gambatte's power-on OBJ palette RAM dump (`cgbObjpDump`). Power-on palette cells are per unit and the power-on RAM model draws another unit's word (`$0462` at the pinned seed), so the gambatte suite starts CGB carts on the reference unit's image ([`power-on-ram.md`](power-on-ram.md); [`ppu-render.md`](ppu-render.md), "The residue is known") |
| `scx_during_m3/old/offset_3/scx_during_m3_ds_3` [Cgb] | out of the matrix: its untagged picture is a 2007 drawing, superseded by the `_cgb04c` capture of the same kernel (`scx_0360c0/scx_during_m3_ds_3`, passes); `SUPERSEDED_BARE_PNG` in `tests/gbtr/gambatte.rs` |

### D. Line 0's dot before mode 2 on CPU CGB C (4 rows) — done

`ly0/lycint152_ly0stat_2`, `enable_display/frame1_m2stat_count_1`, age
`stat-mode-dmgC-cgbBC`, `stat-mode-ncmBC` [Cgb] read mode 0 there and pass;
mooneye `stat_irq_blocking` [Cgb] still passes. Two findings:

- The end of line 0's mode 1 is an LY-class event (`p (1, 2]` at both
  speeds), so single-speed CPU CGB C has one dot of mode 0 before mode 2
  and double speed, CPU CGB E and the AGB have none
  (`line_clock::line_start_mode`; [`line-start-timeline.md`](line-start-timeline.md),
  "CGB E and the AGB").
- The mooneye row was never in conflict. The CGB boot ROM hands a DMG cart
  off on line 148 dot 352, four dots after the position the table had built
  from the CGB-cart one and the DIV difference of two captures with
  different headers; from there the row's mode-0 poll samples line 0 at
  `p = 6`. The AGS readings in the gbmicrotest sources (a DMG cart, the LCD
  never switched off) pin the AGB's position to the M-cycle, four dots on
  in the same way, and the boot ROMs run from power-on reproduce them and
  the three other captured hand-off values
  ([`ppu-timing.md`](ppu-timing.md#post-boot-lcd-phase)).

### E. The speed switch's TIMA edge on CPU CGB E (lifted)

age `speed-switch/spsw-tima-cgbE` [CgbE] passes. The switch's DIV reset has
one instant on CPU CGB B, C and E, with or without an interrupt pending: the
divider's step at the end of the second M-cycle after the `stop` fetch. The
divider is a ripple counter, and the reset overtakes that step's carry: a tap
the step raises is seen only as far up as the carry has come — past the
16 kHz stage on B/C, past the 262 kHz stage on E. That is all four taps on
both revisions, the timer's former `TAC 00` exclusion included (it is B/C's
4 kHz tap above the carry). With an interrupt pending CPU CGB E's
handler starts one M-cycle later against the same reset. Rows and the open
ends: [`cpu-interrupts.md`](cpu-interrupts.md), "The switch's DIV reset".

A lead for A3 and a deletion from the same derivation: the pause is 2^17
new-speed T-cycles from that reset, so entering double speed it holds one
double-speed M-cycle more than `Interconnect::stop_impl`'s 0x7FFF after its
internal cycle. Three terms each stand in for that M-cycle today: the timer's
reset applied one M-cycle ahead (`Timer::stop_div_reset_next_cycle`),
`Ppu::derived_switch_hd`'s +4 half-dots, and `Apu::set_double_speed_lag`'s
extra 2 MHz granule. A pause counted from the reset retires all three;
leaving, the same count is one dot off the line clock's (the held dot).

### F. DMG STAT / LYC writes (4 rows)

`lycEnable/lcdoff_lycirqen_4` [Dmg], `m0enable/lycdisable_ff41_scx3_2` [Dmg],
`miscmstatirq/lycstatwirq_trigger_m0_late_ly44_lyc44_08_40_4` [Dmg],
`lycEnable/lyc_ff45_trigger_delay_2` [Cgb]. **In flight:** the write-rules /
LCD-off comparator agent owns these; nothing to start until it reports.

## Order

1. A (independent, largest) and C (render; reuses the derived cut-offs) in
   parallel.
2. B after the BGP agent reports. D and E are done.
3. F is done (the write-rules agent).

Each workstream ends with: its rows lifted from the baselines, the
`floor-census.tsv` regenerated, the derived rules and their evidence written
to the matching `docs/hardware-state/` file, and every legacy term it
replaced deleted or gated.

## Tasks

```xml
<plan goal="lift the hardware-pass rows SameBoy fails">
  <analysis id="A0" model="fable" deps="none" status="done">
    <do>derive the APU duty-step, frame-sequencer, counter-reload and NR52 instants from the passing sibling ladders</do>
    <done>instants + evidence table in docs/hardware-state/apu.md; unit tests named per instant</done>
    <why>evidence derivation across ladders: the user's derivation passes run on the Fable model</why>
  </analysis>
  <task id="A1" model="fable" deps="A0" status="done">
    <do>apply the NR52 power-off edge</do>
    <test>sound/ch2_late_reset_nr52_2b [Cgb, Dmg] and _ds_2b expect out0; a unit test pins the edge against the write sample</test>
    <done>three rows pass, census loses nothing</done>
    <why>timing change in a shared clock path</why>
  </task>
  <task id="A2" model="fable" deps="A0" status="done">
    <do>apply the sweep / envelope counter reload on trigger</do>
    <test>ch1_init_reset_sweep_counter_timing_{4,10}, ch2_init_reset_env_counter_timing_{5,7,11,15} produce the captured sound/silence</test>
    <done>six rows pass</done>
    <why>timing change in a shared clock path</why>
  </task>
  <task id="A3" model="fable" deps="A0" status="done">
    <do>apply the duty-step and frame-sequencer clock across a speed switch</do>
    <test>the 11 speedchange ch1 duty rows and sound/ch1_duty0_pos6_to_pos7_timing_ds_6 produce sound</test>
    <done>twelve rows pass</done>
    <why>speed-switch clocking, coupled to the CPU grid</why>
  </task>
  <analysis id="C0" model="fable" deps="none">
    <do>derive each LCDC bit's and SCX's fetch-step sampling instant at single speed and on object lines</do>
    <done>the Render-register writes table covers LCDC.0/.1/.2/.4/.5 and SCX on object lines, both speeds</done>
    <why>per-pixel derivation from photos and hex ladders</why>
  </analysis>
  <task id="C1" model="fable" deps="C0">
    <do>sample LCDC.2 / LCDC.4 at the derived fetch steps at single speed</do>
    <test>mealybug m3_lcdc_obj_size_change{,_scx}, m3_lcdc_tile_sel_{,win_}change{,2}, bgtiledata_spx08_ds_4 match their photos/PNGs</test>
    <done>those rows pass; the fixed RENDER_LCDC_DELAY staging they replace is gone</done>
    <why>render pipeline change</why>
  </task>
  <task id="C2" model="fable" deps="C0">
    <do>apply LCDC.0 / LCDC.5 and multiple-WX on DMG, and SCX on object lines</do>
    <test>m3_lcdc_bg_en_change, m3_lcdc_win_en_change_multiple_wx, scx_during_m3_spx2{,_ds}, scx_attrib_during_m3_spx2_ds, scx_during_m3/old/offset_3/_ds_3 match</test>
    <done>those rows pass</done>
    <why>render pipeline change</why>
  </task>
  <task id="C3" model="fable" deps="C1,C2">
    <do>resolve the decided-start LCDC.5 cost and ten objects at X=167</do>
    <test>window/late_disable_late_scx03_wx0f_2 [Cgb], sprites/10spritesPrLine_10xposA7_m0irq_2 [Dmg, Cgb] read their captured hex</test>
    <done>three rows pass</done>
    <why>bracketed but unresolved instants</why>
  </task>
  <task id="B1" model="fable" deps="C0">
    <do>replace the DMG palette EVEN-grid commit with the derived BGP write-to-pixel instant</do>
    <test>the 8 dmgpalette_during_m3 rows and 4 halt/lycint_dmgpalette_during_m3 rows match their PNGs</test>
    <done>twelve rows pass; the 2+(dot&amp;1) term is deleted</done>
    <why>render pipeline change, depends on the in-flight BGP derivation</why>
  </task>
  </task>
</plan>
```

9 tasks + 2 analyses, all on the Fable model per the user's standing
choice for derivation work. Critical path: C0 → C1/C2 → C3, with B1 after C0
and the in-flight BGP result; A0 → A1-A3 run beside it. D1 is done.
