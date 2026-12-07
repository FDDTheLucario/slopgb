# PPU pixel pipeline, objects and render-register writes: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes, for two small pieces**
(the prefill object fetch order and the mode-3 end anchors come from gambatte
`ppu.cpp`). Everything else ported here is from SameBoy `display.c` /
`sm83_cpu.c` (Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/ppu/`.

The pipeline's skeleton is this project's own: a seven-state fetcher at two
dots per read, an eight-pixel shift FIFO, a stall counter. What is ported is
*when each consumer samples its register* and a handful of rules.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Objects at X < 8 fetched during the prefill, freezing the fine-scroll hunt | `render.rs:286-291, 560-572, 598-618` | gambatte `LoadSprites`, `M3Start` | **gambatte**, derived |
| Mode-3 end anchors: HBlank-DMA lead at pixel 159, pipe end and palette unblock at 160 | `render/mode0.rs:94-133` | gambatte `xpos` 167/168, `cgbpAccessible` | **gambatte**, derived |
| CGB latches LCDC, SCX and (single speed) SCY on each fetch step's first dot | `render.rs:181-189`; `render/mode0.rs:366-427` | SameBoy `GB_FETCHER_GET_TILE_T1` and siblings | port |
| Fine scroll as a comparator hunt from mode-3 dot 5, with the miss wrapping by 8 | `render.rs:128-144, 538-559, 690-704` | SameBoy `render_pixel_if_possible` | port |
| BG map column `(SCX + position + 6 or 7) / 8` once the fine scroll has moved | `render/mode0.rs:603-636` | SameBoy, formula quoted | port |
| Object fetch: the 1+2+2+1 split of its six dots; plane reads 3 and 1 dots before the end, the address re-formed per plane | `render.rs:68-75, 206-211, 508-516`; `render/sprite.rs:259-288` | SameBoy `display.c:1998-2047` | derived |
| DMG LCDC.1 clear aborts a running object fetch; the aborted object stays fetched | `render.rs:201-205, 212-214, 517-525`; `render/mode0.rs:14-18, 69-92` | SameBoy `during_object_fetch` | port |
| DMG LCDC write's early dot (object size and enable a dot early; SGB and MGB arms) | `render/mode0.rs:27-67` | SameBoy `GB_CONFLICT_DMG_LCDC`, `GB_CONFLICT_SGB_LCDC` | port |
| Objects at X ≥ 168 never fetch; X = 0 matched before the discard | `render.rs:315-323, 657`; `render/sprite.rs:229-238` | SameBoy `x_for_object_match` | derived |
| IRQ latch separate from the visible mode on a WX = 166 line | `render/mode0.rs:183-200` | SameBoy two-latch split | derived |
| CGB write-to-pipeline delays: double speed 4 half-dots; single speed palettes 12, SCY/SCX 14 | `regs/stage.rs:195-201, 210-235`; `regs.rs:70-102` | SameBoy `GB_CONFLICT_*` classes, `pending_cycles - n` | derived |

Clean already: the fetcher states and FIFO, tile-data address and SCY
resampling, the tile-select glitch read, OAM scan selection and cap, the
alignment penalty, sprite mixing and priority, the mode-0 flip projection
(`render/mode0.rs:247-324`, row-cited throughout), the DMG write delays and
the CGB WX and LCDC delays in `regs/stage.rs`.

Live: all of it. Probed 2026-12-07: halving the CGB double-speed write
delay fails 15 census rows (README, probe table).

## Behaviour to preserve

Every pixel of every frame, the dot mode 3 ends on each line, and the
VRAM/OAM/palette lock edges that follow from it, under any mid-line register
write.

## Acceptance

The [gate](README.md#acceptance-gate): the golden's frame hash covers 9020
(ROM, model) runs. Specific: oracle differential with a per-line framebuffer
hash, the mode-3 end dot and the lock edges per line, over
`gambatte/{sprites (476), scx_during_m3 (177), scy (67), bgtiledata, bgtilemap,
dmgpalette_during_m3, m0enable (167), m2int_m0irq (72), m2int_m3stat,
cgbpal_m3, vram_m3, vramw_m3end, oam_access}`, the mealybug photos, the acid
tests, age `m3-*` and `stat-mode-*`, mooneye and wilbertpol
`intr_2_mode0_timing*`. Fuzzer: frames with random objects (0-40, X in
0..176), SCX, SCY, palettes and LCDC, and up to four writes to FF40-FF4B at
random dots; 20 000 frames per model, both speeds on CGB.
`tests/realtime_perf.rs` must not regress.

## Clean-room procedure

Allowed: Pan Docs `Rendering.md` (pixel FIFO, mode-3 length, the OBJ penalty
algorithm), `OAM.md`, `LCDC.md`; the mealybug write-up, sources and photos;
hwtests assembly of the directories above; gbmicrotest, age, mooneye and
wilbertpol sources; `docs/hardware-state/line-start-timeline.md`
"Render-register writes"; oracle runs. Forbidden: SameBoy `Core/display.c`,
`sm83_cpu.c`; `libgambatte/src/video/**`; the ported ranges listed above
(removed from the implementer's worktree; the clean ranges stay).

## Evidence map

| Behaviour | Hardware evidence | Status |
|---|---|---|
| Fine-scroll discard and its effect on mode-3 length | `scx_during_m3/*`; mooneye `hblank_ly_scx_timing-GS`; gbmicrotest `hblank_int_scx0-7` | pinned two-sided |
| Which SCX a mid-line write gives each tile (map column) | `scx_during_m3/scx_*c0` ladders, `scx_0360c0`, `scx_0761c0` | pinned |
| Sample dot of LCDC, SCX, SCY per fetch step on CGB | mealybug `m3_scx_*`, `m3_scy_change`, `m3_lcdc_*` photos (`_cgb_c`, `_cgb_d`); `scy/scy_during_m3*`; age `m3-bg-*` | pinned for the bits the photos show; the single-speed SCY/SCX total of 14 half-dots has no row at its site: **weak** |
| CGB double-speed delay (4 half-dots) | by probe: 15 `scx_during_m3/*/scx_during_m3_ds_*` rows fail at 2 half-dots | pinned; cite them at the code |
| CGB palette delay, and the later revisions being one pixel earlier | mealybug `m3_bgp_change`, `m3_obp0_change` (`_cgb_c` vs `_cgb_d`); age `m3-bg-bgp-ncm{BC,E}` | pinned |
| Object fetch total (6 dots) and the alignment penalty | mooneye `intr_2_mode0_timing_sprites`; `sprites/*` m3stat rows; Pan Docs | pinned |
| The split of the six dots; plane read dots | mealybug `m3_lcdc_obj_size_change{,_scx}` photos | pinned for object size; **gap** for the 1+2+2+1 split itself |
| DMG LCDC.1 clear aborting a fetch | `sprites/sprite_late_{enable,disable}_spx*`, `sprite_late_late_disable_spx*` (named only in a unit test) | pinned; cite at the code |
| DMG LCDC write early dot | mealybug `m3_lcdc_obj_size_change*_dmg_blob`, `m3_lcdc_bg_en_change_dmg_blob`, `m3_lcdc_obj_en_change{,_variant}` | pinned on DMG; **gap** for the SGB arm, the MGB exception and the LCD-off view |
| X ≥ 168 never fetches | wilbertpol `intr_2_mode0_timing_sprites` `_scx2/_scx3_nops` (named only in a unit test) | weak: cite after task 1 |
| X = 0 before the discard | age `stat-mode-sprites-dmgC-cgbBCE` (named only in a unit test) | weak: cite after task 1 |
| Prefill objects freeze the hunt | `scx_during_m3` `spx0`/`spx1` rows (named only in a unit test); mealybug `m3_scy_change` line 0 | weak: cite after task 1 |
| Mode-3 end, HBlank-DMA lead, palette unblock | `dma/hdma_start_*`, `cgbpal_m3/cgbpal_m3end*`, the `m0irq` and `m3stat` rows | pinned two-sided |
| Aborted object stays fetched; only the first object at a position is abortable | SameBoy only | **gap** |
| The trailing read after the OAM-bug "read during increase" pattern; the row-0 write glitch | see [small-items.md](small-items.md) | there |

## Design

A sampling schedule in place of ported instants.

- **One table**, `consumer × model × speed → (step, dot, write delay)`:
  for each thing the pipeline reads (map select, tile select, SCX for the
  column, SCX for the comparator, SCY, object enable, object size, palettes
  at the pop), the dot of its two-dot step on which it samples, and how many
  half-dots after the CPU's write commit the value is visible there. The
  derived timeline already has this shape for the DMG rows and the CGB LCDC
  and WX rows; this plan fills the remaining cells and removes the ported
  conflict-class constants. Each cell cites its bracketing rungs or photo
  columns, or is marked oracle-only.
- **Map column from position.** The fetcher's tile column is the pixel
  counter plus SCX at the sample dot, divided by eight; the "+6 or +7" is
  the sample dot's distance from the pixel counter's value, which the table
  gives. No separate formula.
- **Hunt.** The fine-scroll comparator is `(counter & 7) == (SCX & 7)`
  sampled each prefill dot until it matches; a prefill object fetch stalls
  the counter and therefore the comparator. That is one stall rule, not a
  gambatte ordering.
- **Object fetch.** Six dots, with the OAM read, low plane and high plane on
  dots fixed by the object-size photos. An abort is the enable sampled low
  on the dot the table gives.
- **Mode-3 end.** One event (the 160th pixel leaves the FIFO); the DMA
  lead, the palette unlock and the mode-0 flip are offsets from it on the
  line clock, each with its rows.

## Migration

1. Fuzzer, per-line observables, mutation census of the weak and gap rows.
2. Fill the schedule table cell by cell, each cell a small commit behind
   `SLOPGB_PIPELINE=port` that swaps one ported instant for the table's;
   the differential must be clean after each. Rules (hunt, abort, object
   dots, end anchors) follow the same way.
3. Save states: fields named after upstream latches (`t_lcdc`, `t_scx`,
   `t_scy`, `obj_abort*`, `irq_done`, the hunt indices) keep their meaning
   under new names where the mechanism is unchanged; the reader maps them
   one to one. A bump only if a field's meaning changes; the mode-3
   fixtures decide.

## Tasks

```xml
<plan goal="pixel pipeline sampling instants and object rules from mealybug photos and gambatte rows">
  <task id="1" model="opus" deps="none">
    <do>pipeline fuzzer; per-line framebuffer hash, mode-3 end dot and lock edges in the oracle trace; mutation census of every ported row of the table</do>
    <test>pipeline_fuzz_matches_oracle on the unmodified tree; pipeline_pin_census.tsv</test>
    <done>each ported instant has its moved rows or is marked unobserved</done>
  </task>
  <analysis id="2" model="fable" deps="1">
    <do>derive the sampling schedule: for each consumer, model and speed, bracket the sample dot and write delay from the mealybug photo columns and the scx/scy/palette during_m3 rungs</do>
    <done>the table, one citation per cell, oracle-only cells marked; the map-column rule stated from the table</done>
    <why>fable recommended: several hundred rungs across three suites onto one table; errors here are single-pixel</why>
  </analysis>
  <task id="3" model="opus" deps="2">
    <do>replace the CGB write delays in regs/stage.rs and the first-dot latches with the table</do>
    <test>schedule evidence test: each cell's rungs as (write dot) -> (first pixel showing the new value)</test>
    <done>differential clean on scx_during_m3, scy, dmgpalette_during_m3 and the mealybug photos</done>
  </task>
  <task id="4" model="opus" deps="2">
    <do>replace the hunt, the map-column formula and the prefill object stall</do>
    <test>scx ladder rungs and the spx0/spx1 rows as unit tests on the fetcher</test>
    <done>differential clean on scx_during_m3 and sprites</done>
  </task>
  <task id="5" model="opus" deps="2">
    <do>replace the object fetch dots, the X bounds and the DMG enable abort and early-dot rules</do>
    <test>object evidence table over m3_lcdc_obj_* photos, sprite_late_* rows and intr_2_mode0_timing_sprites</test>
    <done>differential clean on gambatte/sprites and the fuzzer; SGB/MGB arms asserted against the oracle and tagged</done>
  </task>
  <task id="6" model="opus" deps="3,4,5">
    <do>state the mode-3 end event and its three offsets on the line clock; remove the pixel-159/160 anchors and the two-latch special case if the offsets cover its rows</do>
    <test>hdma_start, cgbpal_m3end and m2int_wxA6 rungs</test>
    <done>differential clean on dma, cgbpal_m3, m0enable, m2int_m0irq</done>
  </task>
  <task id="7" model="opus" deps="6">
    <do>state translation if any field changed meaning; rename the upstream-named fields</do>
    <test>pipeline_state_from_v35_runs_on: oracle states at 500 seeded mode-3 instants</test>
    <done>savestate_migration passes</done>
  </task>
  <task id="8" model="sonnet" deps="7">
    <do>flip the default, delete the ported paths and the switch, rewrite upstream-quoting comments and tests; update docs/hardware-state/ppu-render.md</do>
    <test>the full gate; realtime_perf; the provenance check finds no upstream identifier under ppu/render or ppu/regs</test>
    <done>gate green</done>
  </task>
</plan>
```

8 steps: 1 fable (recommended), 6 opus, 1 sonnet. Critical path
1 → 2 → 3/4/5 → 6 → 7 → 8.

## Risks and size

- Pixel-exact over 9020 golden runs. The per-cell migration keeps each step
  small enough to bisect.
- Cells with no evidence (SGB and MGB LCDC arms, the aborted-object rule)
  stay oracle-only until a photo or row exists.
- Size: **L**. About 700 ported lines across six files, but replaced in
  place a cell at a time.
