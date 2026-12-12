# PPU pixel pipeline, objects and render-register writes: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes, for two small pieces**
(the prefill object fetch order and the mode-3 end anchors come from gambatte
`ppu.cpp`). Everything else ported here is from SameBoy `display.c` /
`sm83_cpu.c` (Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/ppu/`.

The pipeline's skeleton is this project's own: a seven-state fetcher at two
dots per read, an eight-pixel shift FIFO, a stall counter. What is ported is
*when each consumer samples its register* and a handful of rules.

## Status (2026-12-08): replaced

The clean-room module is merged on `rederive`; census identical, golden changed only on lines the user's decisions name. Its de-bias pass is merged.

Final pass (2026-12-11, [final-debias.md](final-debias.md)): every write-staging total is bracketed a dot either way by census rows and cited in `ppu/regs/stage.rs` and `Ppu::cgb_pipeline_write_debt`; the double-speed SCX stage arm and SCY's dot-parity term, which no input can reach with an effect, are deleted. The mode-0 lead's object term is decided against the oracle by die sheet 21 and not landed (66 oracle cases need exemptions). Census identical, golden untouched.

Second pass (2026-12-12, [final-debias.md](final-debias.md#second-pass)): the object term is removed (`lead = 2 - ds` on every line); the 66 oracle cases are exempt exactly in `tests/oracle/object_lead.rs`. Census identical, golden untouched.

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
3. Save states: the pipeline's portion of the render block
   (`Render::write_pipeline_state` / `read_pipeline_state`) keeps loading
   every older version; a field that keeps its meaning under a new name is
   mapped one to one. A bump only if a field's meaning changes; the mode-3
   fixtures decide.

## Specification

Written 2026-12-07 by the specification role, from Pan Docs (`Rendering.md`,
`pixel_fifo.md`, `OAM.md`, `Window.md`), furrtek's DMG-CPU-B die schematics,
test-ROM sources and expected values, `docs/hardware-state/line-start-timeline.md`
and oracle traces. No emulator source and none of the ported code was read.
Task 2 (the full consumer × model × speed sampling schedule) was done by a
later session: [Analysis: task 2](#analysis-task-2). Row tables: [`ppu-pipeline/`](ppu-pipeline/).

### Conventions

- `p`: the line clock of `line-start-timeline.md`. `p = 0` is the LY change;
  each CPU access M-cycle has one sample instant `p` (single speed, aligned
  grid: `p ≡ 2 mod 4`; double speed: odd `p`). Every instant below is a `p`, at
  both speeds.
- `H`: the X counter (pixel position). Visible pixel `x = H - 8`; the LCD
  takes `H` 8 to 167.
- `s`: SCX & 7 as the fine-scroll compare takes it.
- `E`: the instant `H` reaches 167, the 160th visible pixel popping. Bare line:
  `E = 256 + s` (pixel `x` pops on `97 + x + s`, the timeline's palette
  ladders; the mode-0 STAT reading at `(254, 255] + s` is `E - 1`).
- `E_irq`, `E_mode`: the end as the interrupt source and as the visible mode
  (STAT, VRAM/OAM unlock) see it; equal except as M9 says.
- A rung `k` → `p` uses the timeline's "Rung → p" table, `k` read off an
  oracle dump (`obs_trace <rom> <model> <n> --dump <f>`: dots from the
  interrupt vector's fetch M-cycle to the access M-cycle). Only CPU instants
  are taken from the oracle; every value compared is the ROM's expected value.

### Structure in the netlist

Cell names are the labels of the schematic pages
(`~/.cache/slopgb-evidence/DMG-CPU-Inside/Schematics/<page>_*.png`).

| block | cells (page) | what it does |
|---|---|---|
| X counter | `XEHO`..`SYBE` (21), reset `TADY`, clock `CLKPIPE` = `SACU` (24) | 8-bit synchronous pixel position `H` |
| shifter clock | `TYFA` = `POKY` · ¬`TOMU` · `VYBO`; `VYBO` = NOR(`FEPO`, `WODU`, clock) (24) | stops while any object matches (`FEPO`), at the line end (`WODU`), before the prefill is done (`POKY`) and during a window restart (`TOMU`) |
| X counter clock | `SACU` = shifter clock gated by `ROXY` (24) | `H` does not move while the fine-scroll gate is set |
| BG fetch counter | `LAXU`/`MESU`/`NYVA`, done `LYRY`, held at step 5 by `MOCE`, restart `NYXU` = NOR(`AVAP`, `MOSU`, `TEVO`) (27) | one 3-bit counter per tile, restarted at mode-3 start, window start and every shifter load |
| BG address | adders `ATAD`..`ACUL` (H + SCX → map column `MA0-4`), `FAFO`..`EJOK` (LY + SCY → row and fine row), map select `AMUV` = LCDC.3 (26) | combinational: column and row are whatever `H`, SCX, LY and SCY hold at the read |
| prefill | `NYKA` → `PORY` → `PYGO` → `POKY` from `LYRY` (24); first load `SUVU` → `TAVE` (27) | the first fetch is loaded, the fetcher restarts, the shifter clock starts a fixed delay after the first fetch is done |
| fine scroll | pixel-in-tile counter `RYKU`/`ROGA`/`RUBU` (held at 7 by `ROZE`, cleared by `PASO` on each load); `SUHA`/`SYBY`/`SOZU` compare it with SCX bits 0-2 (the register, live); `RONE` → flops `PUXA`, `NYZE` → pulse `POVA` clears the gate latch `ROXY` (27) | the hunt |
| shifter load | `PANY` → `RYFA` → `SEKO` → `TEVO` (27) | loads the shifter when the pixel-in-tile counter reaches 7 |
| object fetch | request `TEKY` = `FEPO` · `LYRY` · ¬window · …, start `SOBU`/`SUDA` → `SECA` (27); counter `TOXE`/`TULY`/`TESE` held at 5 by `TAME`, plane strobes `TOPU` (on `TULY`) and `RACA` (on `VONU`), done `WUTY` (29) | six steps, started only once the BG fetch is done |
| line end | `XUGU` = NAND(H0, H1, H2, H5, H7) (`H` = 167); `WODU` = ¬`FEPO` · (`H` = 167); `INT_HBL` = `TARU`(`WODU`); `VOGA` (flop, D = `WODU`) → `WEGO` resets the mode-3 latch `XYMU` (21) | interrupt off the decode, mode flag one clocked stage later |
| LCD clock | `WUSA` set at `H` = 9 (`XAJO`), `TOBA`/`SEMU` → `CP` (21) | the LCD clocks pixels from the shifter only from `H` 8 on |

The CGB has no published netlist. Every CGB row below fits the same structure
with the CGB's own write landing (M10), so the structure is taken as common;
the CGB-only behaviours are LCDC.1 (M6) and the WX = 166 start (M9).

### Mechanism

**M1. Line counters.** `H` is cleared at the line start and counts shifter
clocks once the hunt (M4) is over. On a bare line `H = 0` at `p = 89 + s` and
`H = 167` at `E = 256 + s`.

**M2. BG fetch.** Six dots per tile: tile-number read, low-plane read,
high-plane read, two dots each; the counter then holds ("done") until the
next load restarts it. The fetcher restarts at mode-3 start, at a window
start and at every shifter load, so a tile's fetch runs while the previous
tile shifts out and is done 5 shifter dots after the load. Addresses are
combinational, sampled by the read that uses them: map column
`((H + SCX) >> 3) & 31` and row `((LY + SCY) >> 3)` with LCDC.3 at the
tile-number read (CGB: attributes there too), fine row `(LY + SCY) & 7` and
LCDC.4 at each plane read. `H` at a tile-number read lies inside the tile then
shifting out; the column it gives is the next tile's because the line's first
tile is a duplicate (M3). The port's "+6 or +7" is the distance from `H` at
that read to the tile start, not a separate formula; SCX's low bits carry
into the column. `H` there is one more than the fetched tile's first pixel
position on the DMG and equal to it on the CGB
([Analysis: task 2](#analysis-task-2), "The map column").

**M3. Prefill.** Mode 3 starts by fetching at `H = 0` (column `SCX >> 3`),
loads that tile, restarts the fetcher and starts the shifter clock. That
first tile shifts out under `H` 0-7 (after the hunt has dropped `s` of its
pixels) and is never displayed; the second fetch, made with `H` in 0-7, reads
the same column and is the one shown at `x` 0-7.

**M4. Fine-scroll hunt.** From the first load the pixel-in-tile counter counts
shifter clocks (0 to 7, holding at 7, cleared at each load). While the
line-start gate is set the counter is compared with the live SCX bits 0-2; a
match, through two flops, clears the gate and `H` starts. Until then the
shifter discards pixels and `H` holds at 0. If SCX changes so that the counter
passes its value, the counter reaches 7, the next tile loads, the counter
restarts at 0 and the hunt goes on: 8 dots per miss. The value matched sets
the phase of the line's tile periods (M5).

**M5. Objects.** The ten objects the OAM scan keeps (clean code: scan order,
first ten covering the line) are compared with `H`. Any match stops the
shifter clock, and with it `H` and the pixel-in-tile counter. An object fetch
starts when the BG fetch is done and no window start is pending, takes six
dots (OAM read, low plane, high plane), and at its end clears that store
entry; the next object at the same `H` then matches, and when none is left
the shifter resumes. The stall of one object is `w + 6`, with
`w = max(0, 5 - d)` for the first object matched in a tile period and 0 for
later ones in it; `d` is the object's position in the shifter's tile period:
`(X + s) mod 8` on the BG, `(X - c_w) mod 8` after a window start at
`H = c_w` (M8). This is Pan Docs' "OBJ penalty algorithm" as a consequence
of the counters, not a table.

**M6. LCDC.1.** DMG: LCDC.1 gates the comparators' output. A clear landing
while an object is matched ends the stall on the landing dot (`stall =
landing - match`, capped at `w + 6`); a set landing after `H` passed `X`
matches nothing. The landing is the write's own sample instant (M10: one dot
before the DMG's other consumers). CGB: LCDC.1 is not in the fetch path; it
hides object pixels only.

**M7. Edges of the X range.** `X = 0`: `H` is 0 from mode-3 start through the
hunt, so the object matches before the hunt, while the second prefill fetch
runs: `w = 5` whatever `s`, stall 11, hunt after. `X = 1..7`: matched after
the hunt like any object, `d = (X + s) mod 8`. `X ≥ 168`: `H` never gets
there; never fetched (still counted by the scan). `X = 167`: M9.

**M8. Window start** (ppu-window's event; used here because object rows sit on
window lines). A window starting at `H = c_w = WX + 1` stops the shifter 6
dots while the first window tile is fetched; tile periods restart at `c_w`.

**M9. Line end.** On `H` reaching 167 the decode raises the hblank request.
The mode-0 interrupt source takes it directly: `E_irq` = the instant `H`
reaches 167, whatever is matched there. The mode flag is a clocked copy of
"`H` = 167 and no object match", so it also waits for every object matched on
167 and, on CGB only, for a window starting on 167 (WX = 166):
`E_mode = E_irq + (stalls on 167)`. A DMG starts no window on 167 (its
WX = 166 effect is the next line's, Pan Docs `Window.md`; ppu-window).
Why the interrupt does not wait for a match on 167 is not in the schematic,
which has no delays: the match goes through the store's comparators and a
ten-input OR, the decode through one gate pair, and the flag is set by the
edge. The rows pin the behaviour; the reason is a hypothesis.

| after the end | single speed | double speed |
|---|---|---|
| STAT reads mode 0 | sample `p ≥ E_mode - 1` | same |
| IF bit 1 seen by a read sampling at `p` | `p ≥ E_irq` | `p ≥ E_irq - 1` |
| VRAM and OAM reads and writes reach memory | sampled at `p ≥ E_mode - 1` | same |
| CGB palette reads and writes reach memory | `p ≥ E + 3` | `p ≥ E + 1` |
| CGB HBlank DMA's first block runs ahead of a CPU M-cycle sampling at `p` | `p ≥ E + 5` | `p ≥ E + 2` |

The interrupt rows are the timeline's (`(255, 256] + s`, `(254, 255] + s`);
the last row is what the CPU sees, and how the transfer takes the bus is
[vram-dma](vram-dma.md)'s.

**M10. Write landing.** A register write sampled at `p` is seen by a pipeline
consumer from its landing on; each consumer samples on its own step. The
cut-offs (a write sampled before `θ` reaches the consumer, at or after it
does not; `n` the tile index from the tile at `x` 0-7, `P` the object-fetch
dots ahead of it, `e` the dot the pipe pops again after an object fetch, `d`
the dot a pixel pops on, `m` the match instant of M6):

| register → consumer | DMG | CGB (CPU CGB C) single speed | CGB double speed | source |
|---|---|---|---|---|
| SCY → map read of tile `n` | — | `(87, 88] + 8n` | same `p` | timeline (`scy/scy_during_m3_*`) |
| SCY → low / high plane read | — | `θ + 2` / `θ + 4` | same | timeline |
| LCDC.3 → map read | `(89, 90] + 8n + P` | `(87, 88] + 8n + P` | — | timeline (mealybug `m3_lcdc_bg_map_change`) |
| LCDC.4 → low / high plane | `(91, 92] + 8n + P`, high `+2` | `(89, 90] + 8n + P`, high `+2` | — | timeline (mealybug `m3_lcdc_tile_sel_change`) |
| LCDC.2 → object low / high plane | by `e - 3` / `e - 1` | by `e - 6` / `e - 4` | — | timeline (mealybug `m3_lcdc_obj_size_change*`) |
| LCDC.2 → scan height compare, entry `n` | one dot later than CGB: 16→8 by `4 + 2n`, 8→16 by `5 + 2n` | 16→8 `(3, 4] + 2n`, 8→16 `(4, 5] + 2n` | same `p` | timeline; `render_write_rows.tsv` |
| LCDC.1 → object match | landing = sample: `(-1, 0]` after `p` | not a consumer | not a consumer | `obj_enable_rows.tsv` |
| LCDC.0 → pixel popping on `d` | by `d - 1`; pixel 0 by `d` | by `d - 2` | — | timeline (mealybug `m3_lcdc_bg_en_change*`) |
| BGP/OBP → pixel popping on `d` | sampled on `d`: the OR of old and new; by `d - 1`: new; pixel 0 latched after the write of its own dot | new from the pixel popping on `p + 1`, no blend | — | timeline (mealybug, age `m3-bg-bgp`) |
| SCX → hunt compare of value 0 | reaches if sampled by 86, not by 90 | same | by 87, not by 89 | `sprites/late_scx4*`, `render_write_rows.tsv` |
| SCX → map column of the fetch after load `R` | by `R` | by `R - 2` | same `p` | [Analysis: task 2](#analysis-task-2) (`scx_during_m3/*`, mealybug `m3_scx_high_5_bits`) |

Read as landings (corrected by [Analysis: task 2](#analysis-task-2), which
has the full schedule): a DMG write lands on the dot after its sample and a
CGB write two dots after it, at both speeds, so a cut-off is one `p` at both
speeds. The DMG's object-match gate and first pixel act on the write's own
dot; its object planes do not land early, their latches close a dot later
in the step than the BG's. The CGB takes each fetch address on its step's
first dot. CPU CGB D/E and the AGB take palettes one pixel earlier than CPU
CGB C (timeline, "CGB E and the AGB").

### Why this structure

| alternative the rows also allow | why the specification does not take it |
|---|---|
| a per-object penalty table (Pan Docs' algorithm as stated) | same numbers on every row checked; the counter stall needs no exception for `X = 0` or `X ≥ 168`, covers objects behind a window start and mid-fetch LCDC.1 writes with the same counters, and is the netlist's |
| a discard count fixed at the line start | cannot give the 8-dot miss, nor `late_scx4*` (SCX written after mode 3 started changes the length both ways, the object variant inverting the outcome through the tile-period phase) |
| a separate BG column counter | the netlist forms the column in an adder from `H` and SCX at the read |
| two independent latches for the interrupt and the mode | the netlist has one decode and one flop behind it; same rows |
| a DMG fetch-abort state machine | one gate on the comparators, with one landing instant, gives both the late clears and the late sets |

### Constants

| constant | value | lower-side row | upper-side row | status |
|---|---|---|---|---|
| bare-line end `E` | `256 + s` | `m2int_m3stat_1` (`p` 254: mode 3) | `m2int_m3stat_2` (258: mode 0); `lcd_offset/offset3_lyc99int_m0stat_count_scx0_2` (255: 0) against `_scx1_1` (255: 3) | two-sided (timeline) |
| `H = 0` | `p = 89 + s` (= `E - 167`) | dmgpalette ladders, `x = p - 97 - SCX` | same | two-sided (timeline) |
| BG fetch done after a load | 5 dots (`w = max(0, 5 - d)`) | mooneye `intr_2_mode0_timing_sprites`, one object at X 3: 2 extra M-cycles (4 dots would give stall 7, 1 M-cycle) | same, X 4: 1 extra M-cycle (6 dots would give stall 8, 2) | two-sided; `10spritesprline_1xposa{0..7}_m3stat_ds_{1,2}` agree at 2 dots |
| object fetch | 6 dots | mooneye ten objects at X 7: 15 extra M-cycles (5 dots would give 12) | ten at X 0: 16 (7 dots would give 18) | two-sided |
| `X = 0` wait | 5 (stall 11) | mooneye `N` objects at X 0, `N` = 4, 6, 8 (`w > 3`) | `N` = 1, 3, 5, 7, 9 (`w ≤ 5`) | two-sided at `w ∈ {4, 5}`; 5 is the fetch-done law of M2 (the second prefill fetch) and Pan Docs' 11 |
| `X ≥ 168` | no match | mooneye ten at X 168, 169 (0 extra) | `10spritesPrLine_1xposA8_m3stat_{1,2}` (X 168 not fetched) | two-sided |
| `X = 167`: interrupt not held | `E_irq` = bare | `10spritesPrLine_10xposA7_m0irq_1` (254: clear) | `_2` (258: set), with `_m3stat_{1,2}` holding the mode to (306, 310] | two-sided |
| CGB window start on 167 (WX = 166) | 6 dots on `E_mode` only | `window/m2int_wxA6_scx2_m3stat_3` [cgb04c] (262: mode 3 where the bare line reads 0 from 257: > 5) | `m2int_wxA6_m3stat_ds_2` (261: mode 0, bare 255: ≤ 6), `_scx5_m3stat_3` (266: 0) | two-sided: the six ladders (SCX 0, 2, 3, 5; SCX 0 and 5 double speed) intersect in `(5, 6]` |
| DMG, WX = 166 | no stall | `m2int_wxA6_m3stat_2` [dmg08] (258: mode 0) | — | one-sided (no row asks for a shorter line) |
| VRAM/OAM unlock | `E_mode - 1` | `vram_m3/postread_1` (`E - 2`: blocked), `window/m2int_wxA6_vrambusyread_2` [cgb04c] (`E_irq + 2`, `E_mode - 4`: blocked) | `vram_m3/postread_scx3_2` (`E - 1`: open) | two-sided, both models, both speeds, reads and writes (`access_unlock_rows.tsv`) |
| CGB palette unlock, single speed | `E + 3` | `cgbpal_m3/cgbpal_m3end_1` (`E + 2`: blocked) | `cgbpal_m3end_scx3_2` (`E + 3`: open) | two-sided |
| CGB palette unlock, double speed | `E + 1` | `cgbpal_m3end_scx5_ds_1` (`E`: blocked) | `cgbpal_m3end_ds_2` (`E + 1`: open) | two-sided |
| HBlank DMA ahead of the CPU, single speed | `E + 5` | `dma/hdma_start_scx2_1` (`E + 4`: not ahead) | `hdma_start_scx5_2` (`E + 5`: ahead) | two-sided (`hdma_start_rows.tsv`) |
| HBlank DMA, double speed | `E + 2` | `hdma_start_ds_1` (`E + 1`) | `hdma_start_scx5_ds_2` (`E + 2`) | two-sided |
| DMG LCDC.1 landing | `(-1, 0]` after the sample | `sprite_late_disable_spx19_2` (clear at 118, X 25: stall ≥ 4), `sprite_late_enable_spx18_2` (set at 114, X 24: no match) | `sprite_late_disable_spx1A_1` (clear at 118, X 26: stall ≤ 3), `sprite_late_enable_spx1A_1` (set at 114, X 26: fetched) | two-sided |
| hunt compare of value 0 (SCX) | `θ ∈ (87, 89]` | `sprites/late_scx4_ds_1` (87: reaches) | `late_scx4_ds_2` (89: does not) | two-sided at 2 dots; single speed 86 / 90 on both models |

### Evidence

| behaviour | evidence | status |
|---|---|---|
| Mode-3 end from object positions, counts, overlaps, SCX (M5, M7) | `mode3_end_rows.tsv`: gambatte `sprites` 381 (ROM, model) rows, `m2int_m3stat` 38, `m2int_m0irq` 32, `m0enable` 6, `window/m2int_wxA6*` 58; `mooneye_sprite_cases.tsv`: 105 cases of `intr_2_mode0_timing_sprites` | pinned two-sided (2 dots double speed, 4 single, 1 by combining SCX ladders) |
| Objects on window lines (M8 with M5) | `sprites/10spritesPrLine_wx{0..7}_m3stat_ds_*`, `9pos8_wx*`, `1pos8_8pos9_wx08_*` | pinned (window stall is ppu-window's constant) |
| Interrupt vs visible mode at the end (M9) | `10spritesPrLine_10xpos{A6,A7}_m{0irq,3stat}_*`, `window/m2int_wxA6*`, `m0enable/enable_wxA6_2x_spxA7_*` | pinned two-sided |
| Access unlocks after the end | `access_unlock_rows.tsv` (175 rows: 162 of `vram_m3`, `oam_access`, `cgbpal_m3`, `vramw_m3end`, 13 of `window/m2int_wxA6_*busyread`) | pinned two-sided |
| HBlank DMA lead | `hdma_start_rows.tsv` (14 rows) | pinned two-sided; the bus side is vram-dma's |
| DMG LCDC.1 abort and late enable (M6) | `obj_enable_rows.tsv` (25 rows, `dmg08`) | pinned two-sided |
| CGB LCDC.1 ignored by the fetch | `sprites/late_disable_ds_1`, `sprites/enable/late_disable_ds_{3,4}` (`render_write_rows.tsv`), timeline | pinned |
| Scan height compare | `render_write_rows.tsv` (`late_sizechange*`, 64 rows, both models) | pinned two-sided |
| Hunt compares the live SCX (M4) | `late_scx4*`, `10spritesPrLine_late_scx4_ds_*` (inverse outcome: the matched value sets the object grid), timeline `m2int_m3stat/scx/late_scx4_ds` | pinned at value 0 |
| `X = 0` before the hunt, `X = 1..7` after | mooneye `X = 0` cases; `1spritesPrLine_xpos01{,_scx4}_m3stat_*`, `xpos07`, `xpos09_scx4`, `scx1_offset7` | pinned (SCX ≠ 0 with `X = 0`: one-sided, see below) |
| Render-register cut-offs (M10) | timeline "Render-register writes" (scy, mealybug photos, age, dmgpalette, late_sizechange) | as the timeline gives them; not re-derived here |
| Map column adder (M2) | netlist page 26 | structure only; the SCX cut-off is open |

### Open cells and oracle-only behaviours

| behaviour | why open | what would settle it |
|---|---|---|
| SCX → map column cut-off, all models and speeds; the 8-dot miss; hunt compares of values 1-7 | done: [Analysis: task 2](#analysis-task-2). Left: the DMG hunt cut-off between two dots | the capture named there |
| CGB double-speed cut-offs for LCDC.0, LCDC.2 planes, LCDC.3/4, palettes; DMG SCY | done: LCDC.3/4, SCX, SCY and DMG SCY two-sided; palettes not reachable. Left: LCDC.0, LCDC.1 at the pixel and LCDC.2 planes in double speed, **oracle only** (the single-speed `p`) | a CGB-mode mealybug-style double-speed photo |
| `X = 0` with SCX ≠ 0 at 1-dot resolution; `w = 5` against 4 | mooneye is SCX 0 and 4-dot; gambatte has no 2-dot `X = 0` ladder | a `_ds` m3stat pair with one object at X 0, SCX 0..7 |
| Aborted object stays fetched (store entry cleared by an aborted fetch); only the first object at a position abortable | no row (port: SameBoy only) | **oracle only**: a DMG ROM clearing and re-setting LCDC.1 inside one object's fetch, mode-3 length read back |
| The split of the six object-fetch dots (OAM read first) | only the plane cut-offs (`e - 3` / `e - 1` DMG, `e - 6` / `e - 4` CGB) are pinned | **oracle only** for the OAM-read dot; an OAM-entry write mid-fetch ROM |
| SGB and MGB LCDC write arms | no capture (README Open evidence) | **oracle only**: mealybug `m3_lcdc_*` photos on those models |
| Palette unlock and HDMA lead relative to `E_mode` or `E_irq` | every row has `E_mode = E_irq` | **oracle only**: `cgbpal_m3end` / `hdma_start` on an X 167 or WX 166 line |
| CGB OBP blend / pixel-0 latch for object palettes | timeline: no capture has an object-palette bit falling on pixel 0 | mealybug `m3_obp0_change` read at pixel 0 |

### Families the plan names

| family | rows | predicted | not predicted, or not checked here |
|---|---|---|---|
| gambatte `sprites` (420 ROMs) | 381 + 64 + 25 (ROM, model) rows in the three tables | all | 6 rows read mode 2 (line clock, not this plan) |
| gambatte `scx_during_m3` | images | all 135 tagged pictures, pixel for pixel (Analysis: task 2); the 35 `old/**` ROMs equal the oracle | `scx_m3_extend_{1,2}` are under "The hunt"; the `_ds` pair not checked |
| gambatte `scy`, `bgtiledata`, `bgtilemap` | images | all 141 pictures, pixel for pixel (Analysis: task 2) | their `_dmg08.png` pictures are emulator-drawn, not captures (timeline, "The `dmg08` palette references draw no blend") |
| gambatte `dmgpalette_during_m3` | images | the timeline's blend rule (17 `_dmg08.png` match only without the blend; 8 rows judged out of the matrix there) | not re-checked here |
| gambatte `m0enable` | 167 | 6 directly; 161 need the STAT write, acknowledge and held-line rules (timeline D3-D5), with `E` bare | the 161 not checked here: stat-irq's |
| gambatte `m2int_m0irq` | 72 | 32 | 28 `_ifw`/`_ei`/`_reti` and IF-write rows (D3, interrupts-halt-stop), 12 mode-2 reads |
| gambatte `m2int_m3stat` | 44 | all (38 + 6 `late_scx4`) | — |
| gambatte `cgbpal_m3`, `vram_m3`, `vramw_m3end`, `oam_access` | 162 end-side | all | start-side rows (`preread`, `prewrite`, `midread`, `midwrite`, `*_m3start`, `lcdoffset`): the line clock's mode-3 start lock, not checked here |
| gambatte `dma/hdma_start` | 14 | all | — |
| gambatte `window/m2int_wxA6*` | 58 + 13 | all | — |
| mealybug photos, cgb-acid2, dmg-acid2 | images | the 31 mealybug `_cgb_c` / `_dmg_blob` pictures without a window, pixel for pixel (Analysis: task 2) | the window ROMs (ppu-window), the acid tests |
| age `m3-*`, `stat-mode-*` | images / hex | timeline ("CGB E and the AGB") | not re-checked here |
| mooneye `intr_2_mode0_timing_sprites` | 105 cases | all | — |
| wilbertpol `intr_2_mode0_timing_sprites{,_scx1..4}_nops` | hex | — | not checked here; the `X ≥ 168` and SCX cases should follow M5 and M7 |
| gbmicrotest `hblank_int_scx0-7` | hex | timeline D1 | not re-checked here |

No checked row contradicts the mechanism. Those row tables were generated by
scripts of the first specification session, which were not kept; the
`sampling_*` tables of the analysis below have their tooling beside them.

### Analysis: task 2

Written 2026-12-07 by a specification session (Fable), from the evidence of
the section above. No emulator source and none of the ported code was read.
Row tables: [`sampling_rows.tsv`](ppu-pipeline/sampling_rows.tsv),
[`sampling_brackets.tsv`](ppu-pipeline/sampling_brackets.tsv),
[`sampling_oracle_probes.tsv`](ppu-pipeline/sampling_oracle_probes.tsv).
Tooling: [`ppu-pipeline/schedule-model/`](ppu-pipeline/schedule-model/README.md).

#### Method

`schedule-model/model.py` is a per-dot model of one line built from the
netlist blocks of "Structure in the netlist": the fetch counter restarted by
every shifter load, the X counter `H` held by the fine-scroll gate, the map
column taken from the adder `H + SCX`, objects stopping the shifter clock.
It draws a ROM's frame from the ROM's own VRAM, OAM and register writes; the
write instants `p` are read off oracle dumps (CPU side only) and the frame is
compared with the ROM's reference picture, all 144 lines, pixel for pixel.

Each register → consumer path has one free offset `D`: a write sampled at `p`
is seen by a consumer acting on dot `d` iff `p + D ≤ d`. A cell is
**two-sided** when the picture rows exclude both `D - 1` and `D + 1` with
every other offset at its schedule value (`sampling_brackets.tsv` names the
rows). Where no picture row reaches a cell, the model is compared with the
oracle's own frame through `obs_trace`'s per-line hashes on hand-built probe
ROMs (`sampling_oracle_probes.tsv`); such a cell is marked **oracle only**.

Rows drawn exactly by one schedule per model: 307 pictures (gambatte
`scx_during_m3` 135, `scy` 67, `bgtilemap` 40, `bgtiledata` 34; mealybug 31:
18 `_cgb_c`, 13 `_dmg_blob`), 111 DMG, 116 CGB single speed, 80 CGB double
speed. The 35 untagged `scx_during_m3/old/**` ROMs equal the oracle's frame
(their pictures are not in the matrix).

#### The mechanism

One landing per model, and each consumer on its own dot of its own step.

1. **A write lands once.** A register write sampled at `p` holds from dot
   `p + 1` on the DMG and from dot `p + 2` on the CGB, at both speeds. The
   CGB's BGP / OBP land a dot sooner (`p + 1`; CPU CGB D, E and the AGB
   `p + 0`). Every cut-off is therefore one `p` at both speeds.
2. **A fetch step is two dots.** With `R` the dot of a shifter load (which
   restarts the BG fetch counter; `R` = 81 at mode-3 start, then 89, 97, …
   on a bare line, each later by the stalls before it), the tile-number,
   low-plane and high-plane steps are `[R, R+1]`, `[R+2, R+3]`, `[R+4, R+5]`.
   With `S` an object fetch's first dot (its match dot plus the wait `w` of
   M5), its steps are `[S, S+1]`, `[S+2, S+3]`, `[S+4, S+5]` and the pipe
   pops again on `e = S + 6`.
3. **The DMG reads through a live address.** What a step fetches is decided
   on the dot its data latch closes: the second dot of a BG step (`R+1`,
   `R+3`, `R+5`) and the dot after an object plane step (`S+4`, `S+6`).
   Netlist: the BG strobe `MYSO` is `LAXU` (counter bit 0, clocked by
   `LEBO`) and not its half-dot-late copy `LYZU`, so `LABU` (tile number,
   again on the high plane) and `LOMA` (low plane) pulse as the counter
   enters states 1, 5 and 3 (page 27, 32); the object strobes `TOPU` =
   `TULY` · `SYCU` and `RACA` = `VONU` · `SYCU` are levels held through
   states 2-3 and 4-5 that fall at the step's end (page 29). The addresses
   (adders page 26, LCDC.3 `AMUV`, LCDC.4 and LCDC.2 in the address path)
   are combinational.
4. **The CGB takes the address on the step's first dot** (`R`, `R+2`, `R+4`;
   `S+2`, `S+4`) and the byte a dot later. No netlist; it is what every row
   gives, and it is why an LCDC.4 change landing on the second dot is
   caught in the read there (timeline) and nowhere on the DMG.
5. **Pixel-clock consumers act on the pixel's own dot `d`**: the LCDC.0 and
   LCDC.1 gates and the palettes at the pop, the fine-scroll compare (its
   result is clocked by the pixel clock, `PUXA` on `ROXO`), and on the DMG
   the object-match gate (LCDC.1 into `AROR`, combinational on the clock
   gate `VYBO`: it acts on the dot of its own sample).

#### The schedule

A write reaches the consumer iff sampled at `p ≤` the cut-off. `d`: the dot
the pixel pops on (`97 + x + s` on a bare line). `m`: the dot the hunt
matches on (`89 + s` bare). Status: **2** two-sided at one dot, **(2)**
two-sided at two dots (both values draw every row), **1** one-sided, **O**
oracle only; the rows are in `sampling_brackets.tsv`.

| register → consumer | acts on (DMG) | DMG cut-off | acts on (CGB) | CGB cut-off, both speeds | DMG | CGB ss | CGB ds |
|---|---|---|---|---|---|---|---|
| SCX bits 0-2 → hunt compare of value `v` | `89 + v` | `87 + v` | `89 + v` | `87 + v` | (2): `88 + v` too; O for the choice | (2), 2 by the double-speed rows | 2 |
| SCX → map column of the fetch after load `R` | `R + 1` | `R` | `R` | `R - 2` | 2 | 2 | 2 |
| SCY → map row | `R + 1` | `R` | `R` | `R - 2` | 2 | 2 | 2 |
| LCDC.3 → map select | `R + 1` | `R` | `R` | `R - 2` | 2 | 2 | 2 |
| SCY → fine row, low / high plane | `R + 3` / `R + 5` | `R + 2` / `R + 4` | `R + 2` / `R + 4` | `R` / `R + 2` | 2 / 2 | 2 / 2 | 2 / (2): `R + 3` too |
| LCDC.4 → low / high plane | `R + 3` / `R + 5` | `R + 2` / `R + 4` | `R + 2` / `R + 4`; a change landing on `R + 3` / `R + 5` is caught in the read | `R` / `R + 2` | 2 / 2 | 2 / 2 | 2 / 2 |
| LCDC.2 → object low / high plane | `S + 4` / `S + 6` | `S + 3` / `S + 5` | `S + 2` / `S + 4` | `S` / `S + 2` | (2): low `S + 2` too / 2 | 2 / (2): high `S + 3` too | O |
| LCDC.1 → object match (DMG only) | `d` | `d` | — | — | 2 | — | — |
| LCDC.1 → object pixel shown | `d` | `d - 1`; pixel 0: `d` | `d` | `d - 2` | 2 | 2 | O |
| LCDC.0 → BG pixel (DMG, compatibility mode) / priority (CGB mode) | `d` | `d - 1`; pixel 0: `d` | `d` | `d - 2` | 2 | 2 (compatibility mode); O (CGB mode) | O |
| BGP → pixel | `d` | `d - 1` new; `d`: old OR new; pixel 0: `d` new | `d` | `d - 1` (CPU CGB C), `d` (D, E, AGB); no OR | 2 | 2 | not reachable |
| OBP0 → pixel | `d` | as BGP, no pixel-0 capture | `d` | as BGP | the OR dot 2; the new value's dot not bracketed (`m3_obp0_change` only raises bits) | 2 | not reachable |

"Not reachable": BGP and OBP colour nothing in CGB mode, the CGB palette RAM
is locked in mode 3, and compatibility mode has no double speed. LCDC.2 →
OAM-scan height compare, LCDC.5 and WX are the timeline's rows, unchanged
(M10 and [ppu-window](ppu-window.md)).

On a bare line `R = 89 + 8n` for the tile shown at `x` 0-7 + 8`n`, so the
tile-number cut-off is `(89, 90] + 8n` on the DMG and `(87, 88] + 8n` on the
CGB: the timeline's LCDC.3 and SCY rows. Object rows: `(e - 3) / (e - 1)`
and `(e - 6) / (e - 4)`, the timeline's.

#### The map column

`column = ((H + SCX) >> 3) & 31`, the adder of page 26 read on the
tile-number step's dot: `H` is the X counter there (0 while the gate is
set, `dot - m` after, not moving through a stall) and SCX the landed
register, all eight bits. Unstalled, with `x0 = R - m` the screen position
of the fetched tile's first pixel:

| | `H` on the step's dot | column |
|---|---|---|
| DMG (second dot, `R + 1`) | `x0 + 1` | `(x0 + 1 + SCX) >> 3` |
| CGB (first dot, `R`) | `x0` | `(x0 + SCX) >> 3` |

`x0 ≡ -s (mod 8)` with `s` the value the hunt matched, so with the fine bits
unchanged both give the tile's own column. Written to `s'` after the hunt, the
CGB repeats a column whenever `s' < s`; the DMG only when `s' < s - 1`, and
skips one when `s' = 7`, `s = 0`. Rows: `scx_during_m3/scx2_scx1_during_m3_1`
and `scx1_scx0_during_m3_1` (`s' = s - 1`: the two models' pictures differ),
`scx2_scx0_during_m3_1` (`s - 2`: both repeat), the `scx_0761c0`, `scx_0360c0`
and `scx_0063c0` ladders, mealybug `m3_scx_high_5_bits` (SCX = LY, every
`s'`, objects moving `R` a dot a band). One dot either way is excluded on
each model and speed. No separate "+6 or +7": the port's two constants are
these two `H`.

#### The hunt

The pixel-in-tile counter is `(dot - 89) & 7` from the first load on, moving
with the shifter clock (an X = 0 object's 11-dot stall moves every compare by
11); the compare of value `v` takes SCX bits 0-2 as landed, and a miss costs
the rest of the eight dots (`scx_0360c0`, `scx_0367c0`, `scx_0761c0`:
values 3 → 0, 3 → 7, 7 → 1 written across the compare, both speeds). The
match dot `m` gives `H = dot - m`, the pixel positions and the end
`E = m + 167`. The hex pair `scx_during_m3/scx_m3_extend_{1,2}` [dmg08,
cgb04c] reads the miss as a length: SCX 7 → 5 sampled at `p` = 94 reaches
the value-7 compare on dot 96, the value-5 compare of the next round matches
on 102, `E` = 269, and FF41 reads mode 3 at 266 and mode 0 at 270 (a
write that came too late would end the line on 263).

Double speed pins the CGB cut-off at `87 + v` from both sides
(`scx_0360c0/scx_during_m3_ds_{2,3}`, `scx_0063c0/scx_during_m3_ds_{1,2}`).
Single-speed writes sit four dots apart and the rows leave `87 + v` and
`88 + v` on both models (0 and 3 excluded: `scx_0761c0/scx_during_m3_{2,3}`,
`scx_0360c0/scx_during_m3_{2,3}`). The oracle takes `87 + v` on both
(probe: eight X = 0 objects, SCX 3 → 0 sampled at `p` = 102 against the
value-3 compare on dot 103). For the CGB that is the double-speed value.
**For the DMG it is oracle only**, and the structure reads the other way:
the DMG's landing is a dot ahead of the CGB's on every other pixel-clock
consumer (LCDC.0, LCDC.1), which would put its cut-off at `88 + v`. A
`dmg08` capture settles it: the `sprites/late_scx4_{1,2}` pair with one
object at X = 0 (its stall puts the compare on the other parity), or with
SCX 3 → 0 as in the probe.

#### What moved

| cell (specification's Open table) | before | now |
|---|---|---|
| SCX → map column, all models and speeds | open | two-sided at one dot on DMG, CGB single and double speed |
| the 8-dot miss | open | derived (three ladders, both speeds) |
| hunt compares of values 1-7 | value 0 only | values 0, 1, 3, 7 exercised; CGB two-sided at one dot; DMG at two |
| CGB double speed, LCDC.3 and LCDC.4 | no row | two-sided at one dot (`bgtilemap_spx0{8,9}_ds_*`, `bgtiledata_spx0{8,9}_ds_*`) |
| CGB double speed, SCX and SCY | "delay 4 → 2 half-dots fails 15 rows" | two-sided at one dot (SCY high plane at two) |
| DMG SCY | no row | two-sided at one dot (`scy/*` `dmg08`, mealybug `m3_scy_change`) |
| CGB single speed SCY / SCX ("14 half-dots, no row at its site") | weak | two-sided at one dot: the object rows `scy_during_m3_spx0{8,9}_*`, `scx_during_m3_spx{0,1}` move the fetch by an odd dot |
| object plane read dots | "pinned for object size; gap for the split" | planes two-sided as above; the OAM-read dot is still open |
| CGB double speed, LCDC.0, LCDC.1 (pixel), LCDC.2 (planes) | no row | **oracle only**: the single-speed `p` (probes) |
| CGB double speed, palettes | open | not reachable |

#### Other models (oracle only)

`sampling_oracle_probes.tsv`, the thirteen mealybug ROMs without a window:

| oracle model | schedule that equals it on all thirteen |
|---|---|
| `dmg` | DMG |
| `mgb` | DMG, without the first-pixel rule for LCDC.1 (LCDC.0 and BGP keep it) |
| `sgb` | as `mgb`, and the object planes' cut-offs one dot earlier (`S + 2` / `S + 4`) |
| `cgb` | CGB |
| `cgbe`, `agb` | CGB with BGP / OBP landing on `p + 0` |

The `mgb` and `sgb` differences have no capture (the Open evidence row "SGB
and MGB LCDC write arms"). The CPU CGB D pictures (`_cgb_d.png`, parked in
the harness) are drawn by the `p + 0` palette schedule for twelve of the
thirteen ROMs; `m3_scy_change_cgb_d.png` differs from the CPU CGB C picture
in 6217 pixels and is not a one-dot difference.

#### Corrections to the specification above

Numbers are unchanged; three readings are.

- **M10, "Read as landings".** A CGB write does not land a dot sooner in
  double speed with the fetch a dot earlier: it lands on `p + 2` at both
  speeds and the pipeline sits on the same `p`. Decided by the probes
  (LCDC.1, LCDC.0 and LCDC.2 cut-offs equal at both speeds) and by every
  `_ds` row having the single-speed cut-off.
- **M10, the DMG's object planes** do not see a write a dot early. The DMG
  landing is `p + 1` for them too; their latches close a dot later in the
  step than the BG's (the netlist's level strobes). Same cut-offs
  (`e - 3` / `e - 1`).
- **M2.** "`H` at a tile-number read lies inside the tile then shifting
  out" is now a number: `x0 + 1` on the DMG, `x0` on the CGB (above). The
  two models differ in what a fine-scroll write after the hunt does.

The DMG first pixel takes LCDC.1 like LCDC.0 on the blob (mealybug
`m3_lcdc_obj_en_change{,_variant}` lines 17 and 22, an X = 2 object under a
clear sampled on pixel 0's dot); M10's table had it for LCDC.0 and BGP only.

#### Evidence classes

- `_cgb04c.png`, `_cgb_c.png`: captures (timeline) and photographs.
- `_dmg08.png`: drawn by the suite author's emulator, not captures
  (timeline, "The `dmg08` palette references draw no blend").
- `_dmg_blob.png`: screenshots of the mealybug author's emulator (README:
  "which I believe to be correct"), with photographs of the console beside
  them. There is a DMG-blob photograph of every ROM used here except
  `m3_scx_high_5_bits` and `m3_scy_change`; the timeline read several of
  them directly.

So the DMG's LCDC.0-4, palette and hunt-value-0 cells have a photograph
behind them, and the DMG's SCX-column, `H` and SCY cells rest on pictures
no DMG photograph backs. DMG-blob photographs of `m3_scx_high_5_bits` and
`m3_scy_change` would close that.

#### Still open

| behaviour | state | what would settle it |
|---|---|---|
| DMG hunt cut-off, `87 + v` or `88 + v` | settled: `87 + v`, by hex captures ([De-bias](#de-bias-rom-source-analysis), item 1) | — |
| CGB double speed LCDC.0, LCDC.1 (pixel), LCDC.2 (planes) | oracle only; CGB-mode LCDC.0 at single speed is two-sided ([De-bias](#de-bias-rom-source-analysis), item 2) | a CGB-mode build of mealybug `m3_lcdc_obj_en_change`, `m3_lcdc_obj_size_change` and a priority variant of `m3_lcdc_bg_en_change`, at both speeds, photographed |
| MGB and SGB arms | no capture; they now take the DMG's rules ([De-bias](#de-bias-rom-source-analysis), items 3-4) | mealybug `m3_lcdc_obj_en_change` and `m3_lcdc_obj_size_change` photographed on those models |
| DMG object low-plane latch, `S + 3` or `S + 4`; CGB object high-plane address, `S + 4` or `S + 5`; CGB double speed SCY high plane, `R + 2` or `R + 3` | two-sided at two dots; the netlist (DMG) and the step pattern (CGB) choose | an object-size / SCY write one dot off the ones captured |
| the OAM-read dot of an object fetch; the aborted-object rule | OAM-read dot undecided; aborted object stays fetched pinned, any object of a group aborts ([De-bias](#de-bias-rom-source-analysis), items 6-7) | as the Open table above |
| LCDC.2 → OAM-scan compare, `gambatte/dmgpalette_during_m3`, window rows | not re-bracketed with this model | the timeline's rows stand |
| `m3_scy_change_cgb_d.png` | not reproduced by any schedule tried | whether the picture is of the same ROM build |

## Implementation (2026-12-07)

Written by the implementation role into the preparation branch's entry
points (`crates/slopgb-core/src/ppu/render/pipeline.rs`, with
`pipeline/objects.rs` and `pipeline/state.rs`), from the specification above
and oracle runs. Where the specification left a cell open, the cell was
fixed against the gbtr references and the oracle, and is listed here.

| item | as implemented | pinned by |
|---|---|---|
| Fine-scroll comparator (M4) | compares the pixel-in-tile count with the live `SCX & 7` from mode-3 dot 5 (stalled dots counted), one compare per unstalled prefill dot, then one per dropped pixel; a match in the prefill drops `SCX & 7` pixels, a later one the rest of the tile period (7) | `sprites/late_scx4*`; `enable_display/ly0_late_scx7_m3stat_*` (the LCD-on line's compare of `k` on its dot `83 + k`); `scx_during_m3/scx_0360c0/scx_during_m3_ds_{2,3}` [cgb04c] (the tile-period miss: 6 and 8 both move them) |
| X counter before the first pixel | 0 until the match, then the count since it; objects at X 0-7 match it (X 0 on the comparator's first dot) | age `stat-mode-sprites`, mooneye X 0 cases, `1spritesPrLine_xpos01*` |
| Map column (M2) | SCX's tile plus the column counter until a mid-line write moves `SCX & 7`; after it, `(H + SCX) >> 3` with `H` the X counter (CGB on the step's first dot, DMG on the read) | `scx_during_m3/*` [dmg08, cgb04c] |
| Register samples before the first pixel (task 2's cell, partly) | CGB: the line's first tile takes SCX and SCY (map and planes) from two fetcher advances back; DMG: every map read before the first pixel takes them from three back (two dots before its step's first) | `scy/scy_during_m3_{2,3}`, `_ds_{2,3}`; `scx_0060c0/scx_during_m3{,_ds}_{2,3}`; `scx_0363c0/scx_during_m3_{4,5}` [dmg08]; mealybug `m3_scy_change_cgb_c.png` |
| CGB double-speed SCY | latched on the step's first dot, as in single speed | `scy/scy_during_m3_spx08_ds_{1..4}` [cgb04c] |
| DMG LCDC.1 clear | stops the first object's fetch on either landing dot of the write | `sprite_late_disable_spx*`, `sprite_late_late_disable_spx*` [dmg08] |
| WX 166 interrupt latch (M9) | rises once `lx` reaches 159 | `window/m2int_wxA6_m0irq*` (a DMG line carrying the previous line's WX 166 start keeps its own interrupt) |
| CGB write totals | single speed palettes 12 half-dots from the stage (10 on CPU CGB E / AGB), SCY/SCX 14; double speed 8 | unit tests `cgb_render_registers_land_on_their_write_instants`, `later_cgb_revisions_show_a_palette_write_one_dot_earlier`, `ds_scx_lands_on_its_write_instant`; double speed at 6 moves 16 golden `_ds` runs |

Oracle only as first implemented (both removed by
[De-bias: ROM-source analysis](#de-bias-rom-source-analysis), items 4 and 5):

- DMG, MGB, DMG0: an LCDC.1 clear landing on the third dot of the fetch
  proper lets that dot run; the SGB resumes at once
  (`sprites/late_disable_group_image_{8,9}`).
- SGB: the object planes take LCDC.2 with the rest of the write, not a dot
  ahead (mealybug `m3_lcdc_obj_size_change{,_scx}` on an SGB).

Save states: v38 writes the pipeline's fields as one portion after the
render block (built as v37; renumbered on the merge, where v37 is OAM DMA's
layout). Up to v37 they sat inside it (after `pos_dot`, after `t_hi`,
after `fetched`, and one byte before `wx_match_dot`), found by diffing this
build's and the oracle's states at the same instant and confirmed by every
fixture's exact length and summary. Conversion rules:
docs/ui-state/save-states-and-link.md.


### Fix: scroll writes across the line's first tile (2026-12-08)

A packet fuzzer found nine ROMs (`~/.cache/slopgb-evidence/fuzz-repro/ppu-scroll/`)
whose picture differed from the oracle on the one line where an SCY or SCX
write is sampled at `p` = 94 (STAT mode 3): all nine on `dmg`, and on
`sgb`/`sgb2` five in the frame and four only in the SGB view. No gbtr row has
that instant. The fetcher's second prefill fetch (the line's first displayed
tile) runs two dots after the hardware's (M3: steps from `R` = 89), and three
of its inputs did not follow that; a fourth case is a fetch made during a
missed hunt.

| rule | before | now | pinned by |
|---|---|---|---|
| DMG: the first tile's plane reads take SCY from the same three advances back as its map read | live SCY | as the map read | oracle only: `sgb_fuzz_{7877,12399,16292,18890,23374,26777,31321}`. SCY written at 94 lands after the high read (cut-off `R + 4` = 93); the live value gave the high plane the new fine row |
| The first tile's map column takes `H` = 0 (the CGB reads it on `R` = 89, where `H` is 0 for every `s`; the DMG on 90, where `H` is 1 only for `s` = 0, which carries nothing into the column) | `H` as this fetcher's late step saw it, once the hunt had matched | `(0 + SCX) >> 3` | oracle only: probes `scx_0761c0/scx_during_m3_{2,3}` patched to `$62` (below) |
| A fetch made while the hunt has not matched takes `H` = 0 (M4: the gate holds `H`; M2: the adder) | the column counter, `(SCX >> 3) + fetch_x` | `(0 + SCX) >> 3` | oracle only: `sgb_fuzz_{22826,30474}` (SCX `$FE` → `$9D` at 94 misses the value-6 compare and matches 5 on dot 102, after the next fetch's read on 98); probes below |

Probes: `scx_during_m3/scx_0761c0/*` with the handler's `$61` patched to
`$62`-`$66` (byte `$1002`), so that a miss re-matches after the third fetch's
read: 100 (ROM, model) runs, the six single-speed ROMs on `dmg` and `cgb`, the
eight double-speed ones on `cgb`. 26 differed from the oracle before, 10 now,
all of them the open case below. Gambatte's own miss rungs (`scx_0360c0`,
`scx_0761c0`: values 0 and 1) re-match on or before that read, so no row
reached either `H` = 0 rule. Unit tests: `dmg_first_tile_planes_take_scy_with_its_map_read`,
`dmg_first_tile_column_takes_h_zero`, `fetch_during_a_missed_hunt_reads_scx_own_tile`
(`crates/slopgb-core/src/ppu/render_tests/pipeline.rs`).

Still open (pre-existing, no row): CGB double speed, an SCX write landing on
the dot after the hunt matched value 7 (`scx_0761c0/scx_during_m3_ds_6`
patched to `$62`-`$66`, lines 1-143; `_ds_5` the same on line 0). The oracle
draws one picture for `$61` and another for all of `$62`-`$66`; the adder
(`H` = 1 at the next read) gives the same column for all six, and no uniform
column offset (`H` + 0..7) draws the oracle's line. A double-speed
`scx_0761c0` capture with `$62` would settle it.

**Oracle only, added by the audit (2026-12-08):** the DMG third-fetch-dot
LCDC.1 rule is a predicate chosen against the oracle, with no mechanism,
until a capture settles it; only the first object at a position aborts, and
the aborted object stays fetched; the MGB is excluded from the pixel-0
LCDC.1 rule; the DMG hunt cut-off dot. Each is decided under
[De-bias: ROM-source analysis](#de-bias-rom-source-analysis).

### Clean-room record

Specification (37e2fb30, two Opus sessions; task-2 analysis 9dde3027, Fable) and implementation (7ef9eeae) ran as separate sandboxed sessions with no access to the ported pipeline, its history or any emulator source tree; their transcripts read nothing outside their clones but the evidence caches and the oracle binary. The implementer's base (987ef223, the preparation rebased onto the comment scrub) carried 23 lines the scrub had removed: allowlist attributions, two SameBoy conflict-class names in `doc_symbols.allow` (the session deleted them) and three comment fragments without upstream text. It also held the plan's inventory of the ported constants, kept tests holding the port's landing instants, the save-state table's description of the old fields, and a SameBoy window-match expression in kept window comments (ppu-window's to scrub). None reached the code. The audit (2026-12-08) found no copied expression or name against the replaced pipeline, SameBoy or gambatte: the hunt, the X counter, the register samples, the map-column adder and the object fetch queue differ in state and structure. The end anchors in `advance_lx`, the CGB write totals, the plane-read dots, the hunt's first dot and the miss discard equal the port's because the boundary contract or kept tests fix them, and each cites its rows. The v1-v37 reader takes the port's four positions and version gates byte for byte. Verdict PASS-WITH-CHANGES, the changes being this record, oracle-only tags on the first-object abort rule, the MGB first-pixel exception and the DMG hunt cut-off, and stating that the DMG third-dot abort rule is a predicate fitted to the oracle, with no mechanism, until a capture settles it.

### De-bias: ROM-source analysis

Written 2026-12-08 by an implementation session, from the test-ROM sources
(`~/.cache/slopgb-test-rom-src/`), the ROM bundle's references, Pan Docs
and the census; no emulator source was read. Method, per oracle-only item:
switch the behaviour off or move it one dot in a scratch copy, run the gbtr
census and the golden capture, read the source of every row that moves, and
keep the code unless a mechanism with evidence behind it differs and still
passes every row.

Each mutation was an environment switch in the scratch copy, one per model
group, so a run could carry mutations on disjoint models and its moved rows
are attributed by the row's model (`[Dmg]`, `[Cgb]`, …). The hunt mutations
were checked to move the cut-off by exactly one dot (a probe writing SCX
3 → 0 through `stage_write` and `tick_half` on successive dots: the last
write reaching the value-3 compare moved by one). Baseline: 7204 census
lines (7199 rows pass, plus the five harness self-test rows); the golden
has `[Dmg]` and `[Cgb]` runs only, so an MGB- or SGB-only change shows in
the census alone (162 `[Mgb]`, 161 `[Sgb]`, 159 `[Sgb2]` rows).

| # | item | rows that move | what the ROM source measures | how the port got there | verdict | change |
|---|---|---|---|---|---|---|
| 1 | DMG hunt cut-off `87 + v` (Analysis: task 2 read the structure as `88 + v`) | one dot later (`88 + v`): `scx_during_m3/scx_m3_extend_1_dmg08_cgb04c_out3`, `enable_display/ly0_late_scx7_m3stat_scx3_2_dmg08_cgb04c_out84`, `scx_during_m3/scx_0761c0/scx_during_m3_{2,3}` (`dmg08` pictures) [Dmg]. One dot earlier (`86 + v`): `enable_display/ly0_late_scx7_m3stat_scx0_2_dmg08_out87_cgb04c_out84` [Dmg]. Golden also moves `gbmicrotest/ppu_scx_vs_bgp` [Dmg] (both ways; no pass/fail row) | `scx_m3_extend_{1,2}`: the mode-2 handler sets SCX 7, writes SCX 5 eight NOPs later and reads FF41 at `@1034` / `@1035`; both consoles print 3 then 0, so the 5 misses the value-5 compare and reaches the value-7 one (the miss lengthens the line). `ly0_late_scx7_m3stat_scx{0,1,3}_{1,2,3}`: LCD on (`$11` → `$91`), SCX 7 written at `@170`/`@171`/`@172` (one M-cycle apart) over SCX 0, 1 or 3, FF41 read at `@19c`/`@19d`: `$87` when the write reached the compare of the starting value, `$84` when not. `scx0_2` is the one ROM whose two consoles differ (dmg08 `$87`, cgb04c `$84`) | the line's compare dot and the DMG write's landing as the port staged them | **hardware**: one dot wide on the LCD-on line (`scx0_2` below, `scx3_2` above), and from above on ordinary lines (`scx_m3_extend_1`); every one a hex capture. The structural `88 + v` of task 2 is refuted | none |
| 2 | CGB double speed LCDC.0, LCDC.1 at the pixel, LCDC.2 at the object planes; CGB-mode LCDC.0 at either speed | those bits read a dot later, or a dot earlier, than the landing (`Model::Cgb`): `bgen/bgoff_bgon_sprite_below_window` [Cgb] both ways (23 and 16 pixels at x 146-148), nothing else; no `_ds` row moves | a CGB-mode ROM (header `$C0`), single speed: two objects with the OAM priority bit set (X `$96`, `$98`) over a window (WX `$0F`, WY `$18`); the mode-2 handler clears LCDC.0 (`$F7` → `$F6`) after twelve NOPs and sets it again at `@102E`, so the objects show over the window between the two landings; `_cgb04c.png` is a capture | one LCDC landing per speed, taken by every consumer | CGB-mode LCDC.0, single speed: **hardware**, two-sided (no longer oracle only). Double speed, bits 0-2: **undecided** by ROMs; the register has one write latch and its bits 3-4 are two-sided in double speed (`bgtilemap`/`bgtiledata` `_ds` rows), so bits 0-2 keep the same landing | none |
| 3 | the MGB (and the SGB) without the pixel-0 LCDC.1 clear | the rule on `Mgb`, `Sgb`, `Sgb2`: none | mealybug `m3_lcdc_obj_en_change{,_variant}` (an LCDC.1 clear under an X 2 object, landing on pixel 0's dot): its README has expected screenshots for DMG, CPU CGB C and CPU CGB D only; no MGB or SGB capture of any pixel-0 rule exists | a model split in this one arm; the same oracle gives the MGB and the SGB the DMG's pixel-0 LCDC.0 and BGP rules | **artefact** | the rule on every DMG-family model (`dmg_lcdc_write_conflict`) |
| 4 | the SGB's object planes take LCDC.2 with the rest of the write | the DMG's early plane dot on `Sgb`, `Sgb2`: none | mealybug `m3_lcdc_obj_size_change{,_scx}`: DMG-blob and CPU CGB C photographs; nothing on an SGB | a model split with no capture | **artefact**: Pan Docs ("Specifications") gives the SGB the Game Boy's PPU, and the timeline already has the MGB and the SGB take the DMG's rules | the SGB takes LCDC.2 as the DMG does |
| 5 | DMG, MGB, DMG0: a clear landing on the third dot of the fetch proper lets that dot run; the SGB resumes at once | rule off on `Dmg`: no census row; golden `sprites/late_disable_group_image_{8,9}` [Dmg] only. Rule on `Sgb`: none | `late_disable_group_image_{1..9}`: OAM entries 38 and 39 at Y 16, X 8 and 12; the mode-2 handler writes LCDC `$95` (LCDC.1 clear) then `$97`, two M-cycles apart, after 15 NOPs, one NOP more per ROM, sliding the clear across the two fetches. No expected output: no tag in the name, no picture in the bundle or the source tree; the harness lists them as "Manual sprite-inspection ROMs: no tag, no reference image" (`tests/gbtr/gambatte.rs`) | the oracle's own frames of `_8` and `_9` | **artefact** | every model resumes on the landing dot: LCDC.1 gates the comparators that stop the shifter clock (M6). Golden: those two lines change |
| 6 | only the first object matched at a position aborts; the aborted object stays fetched | any object of the group aborts (`Dmg`): none, golden none. The aborted group un-fetched (`Dmg`): `sprites/sprite_late_disable_spx1A_1_dmg08_out0`, `sprite_late_late_disable_spx1A_1_dmg08_out0` [Dmg], mealybug `m3_lcdc_obj_en_change_variant` [Dmg] | `sprite_late_disable_spx1A_1`: one object at X 26 (a 3-dot alignment wait), LCDC.1 cleared at `p` = 118, landing on its fetch's first dot; FF41 at 258 reads mode 0, so the line paid at most 3 dots. Un-fetched, the object matches again on the dot between the comparators' landing and the pipeline view's, and the line grows | first-only: the abort was written against the first entry of the fetch queue | stays fetched: **hardware** (the gate is low from the landing on, so nothing matches again; three rows). First-only: **artefact**: one gate holds every comparator | a clear cancels whichever object of the group is fetching and drops the rest of the group |
| 7 | the OAM-read dot of an object fetch (tile number and attributes are taken at the scan) | tile and attributes read from OAM at the fetch, every model: none, golden none | no ROM changes OAM between the scan and the fetch with objects on screen: the CPU is locked out of OAM in modes 2-3, and the `oamdma` ROMs that run a DMA in mode 3 read values back | the scan copy was the implementation's choice | **undecided**. Pan Docs ("Object Fetch Canceling": "fetching an object from OAM") reads OAM in the fetch; what that read returns while a DMA owns OAM is [oam-dma](oam-dma.md)'s open question | none. Settle: an OAM DMA started in mode 3 over a line with objects, photographed |
| 8 | palette unlock and HBlank-DMA lead against `E_mode` / `E_irq` (code: palette at `E_mode`, DMA at `E_irq`) | the DMA lead waits for a match at `H` 167 or a WX 166 start (`Cgb`): none. The palettes open at the decode (`Cgb`): none. Golden none | `dma/hdma_start_*` and `cgbpal_m3/cgbpal_m3end*`: every one on a line with `E_mode = E_irq` | the lead was anchored on pixel 159, the unlock on pixel 160 | **undecided**. The palette at `E_mode` agrees with Pan Docs ("CGB Palette Access": restored on entering mode 0). For the DMA, Pan Docs' "during each HBlank" and the object or window fetch holding VRAM until `E_mode - 1` both point at `E_mode`, but no row decides | none. Settle: `hdma_start` / `cgbpal_m3end` on an X 167 or WX 166 line |
| 9 | CPU CGB D/E and AGB palettes land on `p + 0` | at CPU CGB C's instant (`CgbE`, `Agb`): age `m3-bg-bgp` [CgbE] (104 pixels of `m3-bg-bgp-ncmE.png`) | BGP pulses written at `p` = 86..118 under SCX 0..7, one reference per revision (`-ncmBC`, `-ncmE`) | the age references | **hardware** for CPU CGB E; the AGB has no row and follows CPU CGB E (`Ppu::later_revision`) | none |
| 10 | OBP0/OBP1 kept the blend on pixel 0, and an LCDC.1 set did not reach pixel 0 (the pixel-0 latch was BGP's and LCDC.0's) | OBP and LCDC.1 (both ways) through the pixel-0 latch, DMG family: none, golden none | no capture has an object-palette bit or an LCDC.1 set falling on pixel 0 (timeline, "The first pixel is latched past the write") | per-register rules, each added where a row asked | **artefact**: the latch is the pixel's (it leaves the pipe after the write of its own dot), so it takes every input of the pixel | `Ppu::mixer_palette` and `Ppu::mixer_lcdc` latch all of them |

Not items here: the two-dot choices of the plane latches and the CGB
double-speed SCY high plane (Still open, above) are chosen by the netlist
and the step pattern, not the oracle; `m3_scy_change_cgb_d.png` is a
picture no schedule draws, not a behaviour.

Pan Docs ("Object Fetch Canceling") describes another cancel structure:
chances only after given fetch steps, the last one after the low-plane
address. The `sprite_late_*` rows sit on a four-dot grid and do not separate
it from M6 (a clear on the fetch's sixth dot pays five dots under M6 and
six under Pan Docs); M6 is kept because it is the netlist's gate.

After the changes: `SLOPGB_REQUIRE_ROMS=1 cargo test -p slopgb-core --test
gbtr` with the census identical to the baseline (7204 lines, no diff); the
golden moves on `sprites/late_disable_group_image_{8,9}.gb [Dmg]` only
(no reference: item 5), and `fingerprint.txt` carries those two lines. The
oracle differential is identical on `oracle_corpus`, `oracle_fuzz` and
`oracle_save_state`, which do not reach the changed rules. It differs on
the two ROMs above, and would wherever items 3-6 and 10 changed a rule:
LCDC.1 or LCDC.2 writes during an object fetch or on pixel 0 on the MGB,
the SGB and the DMG0, a clear on the third fetch dot or during a later
object of a group, an OBP write or LCDC.1 set landing on pixel 0. Unit tests:
`obj_clear_resumes_on_the_dot_it_lands_on_every_fetch_dot`,
`obj_clear_cancels_whichever_object_of_the_group_is_fetching`,
`dmg_first_pixel_sees_an_obj_enable_set_a_dot_ahead`,
`dmg_first_pixel_takes_obp_past_its_dot_write` (it replaces the test that
held OBP's blend on pixel 0), and the MGB and SGB rows of
`dmg_obj_clear_gates_pixels_at_the_pop_and_reaches_pixel_0_a_dot_early` and
`dmg_object_planes_see_lcdc2_a_dot_before_the_mixer_does`. Removed: the
test holding the third-dot rule (item 5); the first of the new tests covers
its dots.

Commands (default profile, `--offline`, `SLOPGB_REQUIRE_ROMS=1`): the gbtr
census per module (`cargo test -p slopgb-core --test gbtr <module>::` with
`SLOPGB_GBTR_CENSUS`), the mutated runs with `SLOPGB_GOLDEN=capture` in the
scratch copy and the fingerprint diffed against the tree's; the oracle
cases `oracle_corpus`, `oracle_fuzz`, `oracle_save_state` with
`SLOPGB_ORACLE=~/.cache/slopgb-oracle/obs_trace`; the rest of
`cargo test -p slopgb-core`; `cargo clippy --workspace --all-targets -- -D
warnings`; `cargo fmt --all -- --check`. Two failures are this clone's
environment, not the change: `provenance_allowlist_is_exact` (the session's
local Claude settings file names gambatte, and the read-denied
`docs/hardware-state/floor-history.md` reads as missing), and the frontend's
`recovery_save_state_restores_a_crashed_session_and_clears_on_clean_quit`
(a fresh machine's `$C000` reads 241; it fails the same way on the tree
before the change).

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
