# Plan: the failing cases hardware passes and SameBoy does not

Every row of [`floor-census.tsv`](floor-census.tsv) whose SameBoy verdict is
`FAIL` has a hardware-captured expectation (60 rows on 2026-12-06):

| provenance | rows |
|---|---|
| gambatte `cgb04c` / `dmg08` hex and audio captures | 30 |
| gambatte reference PNGs | 17 |
| mealybug hardware photos | 9 |
| age device-verified ladders | 4 |

So hardware passes all of them; SameBoy is no oracle here and no reference
port exists. Each workstream derives the mechanism from the captures the way
[`line-start-timeline.md`](line-start-timeline.md) did: sibling ladders
(`_1`/`_2`/… differ by one NOP, `cmp -l`), `lcd_offset` / `_ds` / `scxN`
variants to refine brackets to the dot, our emulator as the CPU-side
instrument (`examples/probe_iotrace.rs`), and passing siblings as constraints.
No row-fitted laws; every instant cites the rows that bracket it; the default
census loses nothing; deleting a legacy compensation counts as progress.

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

### A. APU event timing (21 rows)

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

### D. Line 0's dot before mode 2 on CPU CGB C (4 rows)

`ly0/lycint152_ly0stat_2`, `enable_display/frame1_m2stat_count_1`, age
`stat-mode-dmgC-cgbBC`, `stat-mode-ncmBC` [Cgb] read mode 0 there; mooneye
`stat_irq_blocking` [Cgb] (verified on CPU CGB C) polls that dot and must not
see mode 0. The lead (see the timeline's consistency section): mooneye runs a
DMG cart in non-CGB mode and never re-enables the LCD, so the poll's dot is
set by the boot hand-off LCD phase of a DMG cart on a CGB, which is derived
from the CGB-cart start state, not measured. Derive that hand-off phase from
captures that observe it without an LCD re-enable (age `*-ncm*` ROMs,
mooneye `boot_*` in non-CGB mode, any gambatte `dmg08_cgb04c` row run from
boot), then set line 0's dot to mode 0 on CPU CGB C. Pass condition: the four
rows pass and `stat_irq_blocking` [Cgb] still passes. Touches the boot model
(`model.rs`, `interconnect/boot.rs`): golden moves; recapture and explain
every line.

### E. The speed switch's TIMA edge on CPU CGB E (1 row)

age `speed-switch/spsw-tima-cgbE` [CgbE]. (`spsw-interrupts-cgb{BC,E}`, the
switch with an interrupt pending, are lifted: the DIV reset lands one / two
M-cycles after the `stop` fetch on CPU CGB E / B-C.)

`spsw-tima-cgbE` needs the switching STOP one M-cycle later than
`spsw-tima-cgbBC` for the reset's immediate TIMA increment at 65 kHz
(`DELAY 7` against `6`) and 16 kHz (`15` against `14`), while its 262 kHz and
4 kHz rungs match B/C. A per-tap, per-revision switch on
`Timer::stop_div_presample` reproduces it and was **rejected as a fitted law**:
it restates the ladder without a mechanism. The existing `TAC 00` exclusion in
that function is the same kind of fit. Derive instead, from gbctr's timer
circuit (the TIMA increment is a falling edge of `DIV bit & TAC enable`
through a mux of the selected bit) and the age sources
(`speed-switch/spsw-tima.inc`, `spsw-div`), WHEN within the switch the DIV
reset and the selected-bit edge happen on each revision, such that all four
taps fall out of one reset instant plus the edge detector. Pass: the row
passes, `stop_div_presample`'s per-tap guards are gone (or each is explained),
and the gambatte `speedchange*tima*` rows still pass.

### F. DMG STAT / LYC writes (4 rows)

`lycEnable/lcdoff_lycirqen_4` [Dmg], `m0enable/lycdisable_ff41_scx3_2` [Dmg],
`miscmstatirq/lycstatwirq_trigger_m0_late_ly44_lyc44_08_40_4` [Dmg],
`lycEnable/lyc_ff45_trigger_delay_2` [Cgb]. **In flight:** the write-rules /
LCD-off comparator agent owns these; nothing to start until it reports.

## Order

1. A (independent, largest) and C (render; reuses the derived cut-offs) in
   parallel.
2. B after the BGP agent reports; D after or beside C (separate subsystem).
3. E and F fold into the in-flight agents' follow-ups.

Each workstream ends with: its rows lifted from the baselines, the
`floor-census.tsv` regenerated, the derived rules and their evidence written
to the matching `docs/hardware-state/` file, and every legacy term it
replaced deleted or gated.

## Tasks

```xml
<plan goal="lift the hardware-pass rows SameBoy fails">
  <analysis id="A0" model="fable" deps="none">
    <do>derive the APU duty-step, frame-sequencer, counter-reload and NR52 instants from the passing sibling ladders</do>
    <done>instants + evidence table in docs/hardware-state/apu.md; unit tests named per instant</done>
    <why>evidence derivation across ladders: the user's derivation passes run on the Fable model</why>
  </analysis>
  <task id="A1" model="fable" deps="A0">
    <do>apply the NR52 power-off edge</do>
    <test>sound/ch2_late_reset_nr52_2b [Cgb, Dmg] and _ds_2b expect out0; a unit test pins the edge against the write sample</test>
    <done>three rows pass, census loses nothing</done>
    <why>timing change in a shared clock path</why>
  </task>
  <task id="A2" model="fable" deps="A0">
    <do>apply the sweep / envelope counter reload on trigger</do>
    <test>ch1_init_reset_sweep_counter_timing_{4,10}, ch2_init_reset_env_counter_timing_{5,7,11,15} produce the captured sound/silence</test>
    <done>six rows pass</done>
    <why>timing change in a shared clock path</why>
  </task>
  <task id="A3" model="fable" deps="A0">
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
  <task id="D1" model="fable" deps="none">
    <do>derive the boot hand-off LCD phase of a DMG cart on a CGB, then read mode 0 on line 0's dot before mode 2 on CPU CGB C</do>
    <test>ly0/lycint152_ly0stat_2, enable_display/frame1_m2stat_count_1, age stat-mode-dmgC-cgbBC, stat-mode-ncmBC pass AND mooneye stat_irq_blocking [Cgb] still passes</test>
    <done>four rows pass; golden recaptured with every changed line explained</done>
    <why>boot-state derivation that moves golden</why>
  </task>
  <task id="E1" model="fable" deps="none">
    <do>derive the switch's DIV reset instant against the timer's selected-bit falling-edge detector per revision, replacing stop_div_presample's per-tap guards</do>
    <test>age spsw-tima-cgbE [CgbE] and spsw-tima-cgbBC [Cgb] pass with one reset instant + the edge detector; gambatte speedchange*tima* still pass</test>
    <done>one row lifted; no per-tap or per-revision guard left without a mechanism</done>
    <why>timer-circuit derivation; a per-tap switch was already rejected as a fit</why>
  </task>
</plan>
```

10 tasks + 2 analyses, all on the Fable model per the user's standing
choice for derivation work. Critical path: C0 → C1/C2 → C3, with B1 after C0
and the in-flight BGP result; A0 → A1-A3 and D1 run beside it.
