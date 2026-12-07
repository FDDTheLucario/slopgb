# PPU window machine: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (the WX comparator,
the WX = 166 carry-over, the window line counter and the abort re-anchor are
from gambatte `ppu.cpp`). The WY latch and the activation gate are from
SameBoy `display.c` (Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/ppu/`. Lands with or after
[ppu-pipeline.md](ppu-pipeline.md): both rewrite parts of the same fetcher.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Per-dot WX compare, the prefill match at `WX + 6`, LCDC.0 not gating the window | `render/window.rs:14-45, 63-67`; `render.rs:116-127, 282-285` | gambatte `plotPixel` (`wx == xpos`), `lcdcWinEn` | **gambatte**, derived |
| WX = 166 on DMG: the match draws nothing in-line and a start request is carried to the next line; row bookkeeping | `render/window.rs:117-145, 208-223, 267-276`; `render.rs:466-496`; `mod.rs:542-547` | `plotPixel`, `handleWinDrawStartReq`, `M3Start::f0/f1`, `win_draw_start(ed)` | **gambatte**, port |
| Window line counter: starts at `0xFF`, incremented at activation | `mod.rs:537-541`; `line_setup.rs:17-21`; `engine.rs:74, 174-176`; `render/window.rs:202-207` | `winYPos`, `M2_Ly0::f0` | **gambatte**, port (field) |
| After a mid-line disable the next BG column is `(SCX + x + 1 - cgb) >> 3` | `render/window.rs:341-350, 594-606` | `setLcdc` + `Tile::f0` | **gambatte**, port |
| Frame-sticky WY latch: set when LY = WY with LCDC.5 on, cleared at the frame top | `engine.rs:230-244, 333-339`; `mod.rs:507-518`; `line_setup.rs:22-28` | SameBoy `wy_check` | port |
| Activation needs the latch; CGB reads the architectural LCDC.5 | `render/window.rs:46-48, 97-105` | SameBoy `check_window` | port |
| A match that failed only on WY stays live until a later instant; a WX ≤ 7 activation lags by the locked fine scroll | `render/window.rs:71-96`; `render.rs:259-268`; `engine.rs:253-277` | SameBoy activation instant ("dual-traced") | derived |
| The BG discard carried into a WX ≤ 7 window ("263 + SCX&7") | `render/window.rs:244-258` | SameBoy | derived |
| A clear past a fetch's first dot leaves that tile window; the window ends on the next fetch's first dot | `render.rs:170-174`; `render/mode0.rs:361-365`; `render/window.rs:545-551, 587-593` | SameBoy `GB_FETCHER_GET_TILE_T1` | port |
| LCDC.5 clear ignored on an unarmed window; the pre-draw abort note; the `unstarted` arm | `render/window.rs:356-368, 399-401, 565-580` | SameBoy `display.c` | cross-check / derived |

Clean already (rows only): the WY compare cadence and write lags
(`line_clock.rs:164-187, 239-245`), the 6-dot fetcher restart and `7 - WX`
cut, the reactivation zero pixel, the DMG LCDC.5 pipeline view. The
late-write arms in `render/window.rs:8-11, 49-62, 159-200, 369-467` are also
row-cited with no upstream; they are fitted per row family and this plan
replaces them only where the derived mechanism covers their rows.

Live: all of it.

## Behaviour to preserve

Which pixels of every line come from the window and from which window row;
the length of mode 3 on a line with a window (it feeds the mode-0 instant);
the same under mid-line writes to LCDC, WX, WY and SCX.

## Acceptance

The [gate](README.md#acceptance-gate). Specific: oracle differential with a
per-line framebuffer hash and the mode-0 instant per line, over
`gambatte/window` (478 rows), the mealybug `m3_window_*`, `m3_wx_*`,
`m3_lcdc_win_*` photos, `dmg-acid2`, `cgb-acid2`, `cgb-acid-hell`, age
`stat-mode-window`; `tests/game_quirks.rs`
`warriors_status_bar_split_and_unarmed_window`. Fuzzer: frames with random
WX/WY/LCDC.5/SCX and one to three writes to those registers at random dots
of random lines; 20 000 frames per model, both speeds on CGB.

## Clean-room procedure

Allowed: Pan Docs `Scrolling.md` (window), `Rendering.md`, `LCDC.md`; the
mealybug PPU write-up and photos; hwtests assembly under
`test/hwtests/window/`; `docs/hardware-state/line-start-timeline.md`
"Render-register writes"; oracle runs. Forbidden: `libgambatte/src/video/**`,
SameBoy `Core/display.c`; the text of `render/window.rs`, the window parts of
`render.rs`, `engine.rs:230-277` and `docs/hardware-state/ppu-window-wy.md`
(it narrates the port).

## Evidence map

Rows are under `gambatte/window/` unless prefixed.

| Behaviour | Hardware evidence | Status |
|---|---|---|
| WY condition is latched for the frame | Pan Docs (window, "WY condition"); `late_wy*`, `arg/late_wy_*`, `late_disable_*`; `dmg-acid2` | pinned |
| When the WY compare happens and a WY write reaches it | `late_wy_10to0_ly1`, `late_wy_FFto1_ly2`, `late_wy_{1,2}toFF`, `late_enable_afterVblank_{1,2,3}` | derived already |
| WX match position, including WX < 7 and the prefill | mealybug `m3_window_timing{,_wx_0}`, `m3_wx_{4,5,6}_change`; `m2int_wx{03,07}_scx5_m3stat` | pinned |
| Activation instant relative to the match under a locked fine scroll | `arg/late_wy_FFto2_ly2{,_scx2,_scx3,_scx5}{,_ds}`, `late_scx_late_wy_FFto4_ly4_wx{00,20}_*` | pinned two-sided |
| WX = 166: nothing drawn in-line, the next line starts in the window | `on_screen/wxA6_wy00`, `wxA6_weoff_at_xposA6`, `wxA6_wy01_weoff_ly02_weon_ly60`, `wxA6_late_we_reenable_{1,2,3}`, `m2int_wxA6_scx{2,3}_m3stat_{1,2}` | pinned |
| Line counter advances only on lines the window started | `dmg-acid2`, `cgb-acid2`; mealybug `m3_lcdc_win_en_change_multiple` | pinned |
| Mid-line disable: where the window ends, what the next BG column is | `late_disable_*` (all SCX/WX variants), `on_screen/wx17_weoff_wxA5_weon`; mealybug `m3_lcdc_win_en_change_multiple{,_wx}`; `cgb-acid-hell` line 71 | pinned |
| Mid-line re-enable and WX rewrite | `late_reenable*`, `late_wx{,_scx2,_scx3,_scx5}{,_ds}_{1,2}` | pinned |
| LCDC.0 clear does not stop the window machine | a unit test citing gambatte source only | **gap**: find a row (dmg-acid2's BG-off band is a candidate) or record it |
| CGB activation reads LCDC.5 without the pipeline lag | no row found | **gap** |
| WX = 166 re-arm while the window is already drawing | gambatte source only | **gap** |
| SCX hunt still running on a WX = 166 carry-over line | gambatte source only | **gap** |
| Discard carried into a WX ≤ 7 window | named only in a unit test (`m2int_wx{03,07}_scx5_m3stat`) | weak: cite at the code after task 1 |

## Design

Three hardware elements, each documented in Pan Docs, and nothing else:

- **WY latch.** A flip-flop set at the line clock's compare instants when
  `LY == WY` and LCDC.5 is on, cleared at the frame's start.
- **WX comparator.** Equality between the pixel counter and WX, evaluated
  every dot of mode 3 including the eight-pixel prefill. Its output is a
  level; the window starts on the dot the three conditions (latch, enable,
  comparator) are first all true, which covers the "match that waited for
  WY" case without a deadline field.
- **Window fetch mode.** On start the fetcher restarts on the window map
  (the measured restart cost), the line counter increments, and pixels
  already discarded for the fine scroll are accounted against the window's
  first tile. On a disable the fetch in progress completes from the window
  and the next one reads the BG map at the column the output position gives.

WX = 166 is the comparator going true on the last counter value: the start
is requested when the line has no dots left to act on it. The derivation
task decides, from the `wxA6` rows, whether the pending request simply
persists into the next line's mode 3 (one flip-flop that survives the line
boundary) and that alone gives the row bookkeeping; the gambatte-shaped
three-field state is not carried over.

The per-row-family arms that the derived mechanism does not reproduce stay,
with their rows, and are listed at the end of the specification.

## Migration

1. Fuzzer, per-line observables in the oracle trace, mutation census of the
   four gaps.
2. Specification; implementation in a new module behind `SLOPGB_WINDOW=port`;
   differential clean; default flipped; ported paths deleted.
3. Save states: the window machine's fields (the preparation commit
   removed them; `write_window_state` / `read_window_state` in
   `ppu/render/window.rs` are the hole) map onto the latch, the request flip-flop
   and the line counter. The save-state fixtures are taken in mode 3 of line 60, so a
   wrong mapping fails `tests/savestate_migration.rs` directly; the cross-version
   check adds lines with a window. One `STATE_VERSION` bump, shared with
   ppu-pipeline if they land together.

## Specification

Written in the specification role (2026-12-07) from: furrtek's DMG-CPU B die
schematics (`DMG-CPU-Inside`, sheets 21 VIDEO CONTROL, 24 LCD CONTROL and 27
WINDOW MAP LOOKUP, read as images; cell names below are the schematic's), Pan
Docs (Window.md, `Rendering.md`, pixel_fifo.md, `LCDC.md`), the
`test/hwtests/window/` sources and references, the mealybug sources, and
`docs/hardware-state/line-start-timeline.md` (conventions, D5, "Render-register
writes"). Every gambatte `window/` row is placed on the line clock in
[ppu-window/gambatte-window-rows.tsv](ppu-window/gambatte-window-rows.tsv)
(478 rows) with the rule that predicts it. The Design section above was read
as a hypothesis; where this section differs, this section is the result.

### Conventions

- `p`: the line clock of line-start-timeline.md (dots after the LY change; a
  write's `p` is its M-cycle's sample instant). `s` = SCX & 7 as the line's
  fine-scroll discard used it, `w` = WX.
- **Landing dot `L`** of a write sampled at `p` (D5 and the render-register
  table of line-start-timeline.md): DMG `p + 1` for WX and WY (an LCDC write
  lands half a dot after the pixel of dot `p` pops, between `p` and `p + 1`);
  CGB single speed `p + 2`; CGB double speed `p + 1`.
- **Match dot `m`**: the dot on which the pixel counter holds `w`.
  `m = 89 + s + w` for `w` = 1..166 in single speed, one dot less in double
  speed (mode 3 is one dot earlier in `p` there). For `w` = 0 the counter
  holds 0 from the line start to the end of the fine-scroll discard, so the
  match is high until `m = 89 + s`. **Start dot `T = m + 1`**: on a bare line
  pixel `w - 7` pops on `T` (pixel `x` pops on `97 + s + x`), the DMG
  photograph analysis of line-start-timeline.md ("The DMG window start").
- Rungs: each kernel access was placed from an oracle dump (`obs_trace <rom>
  <model> 5 --dump <frame>`): the dump's per-step T-cycle counter (dots at both
  speeds) gives every M-cycle record its start dot, and `p` = start dot +
  `c` mod 456 with `c` fixed per model and speed by two rungs whose `p` the
  timeline gives (`late_reenable_1` set at 94, `late_reenable_ds_1` at 93),
  re-anchored after an LCD enable. The `lcdoffset1` rows are moved one dot
  onto their grid (`p ≡ 1 mod 4` single speed, even double speed), which the
  counter does not follow across the two STOPs. 427 of the 440 hex rows'
  result reads recovered this way equal the value in the file name; the 13
  others read OAM or VRAM, not a register.

### Mechanism

Seven elements. 1-5 are the DMG netlist (sheet 27 unless noted); the CGB has
no die schematic here and its differences (6) are fixed by rows only.

1. **WY latch.** An 8-bit comparator LY == WY is ANDed with LCDC.5 (NAND
   PALO/PAFU, inputs FF4A_D0-7, V0-7, FF40_D5) and sampled into a flip-flop
   (SARY, clock TALU). Its output sets a set/reset latch (REJO) that the
   VBlank interrupt line or a video reset clears (REPU = INT_VBL or
   RESET_VIDEO2). The samples are every fourth dot (the rows' cadence; TALU's
   period was not traced on sheet 21): single speed in the dot
   `(c - 1, c]` with `c ≡ 0 mod 4`, double speed `c ≡ 3 mod 4`. The sample at
   `p = 0` (single speed) still compares the ending line's LY. A write is
   seen by the samples from DMG `p + 1`, CGB `p + 3` (single) / `p + 2`
   (double): the LYC comparator's cadence and lags (D5), which the WY rows
   reproduce. The latch stays set for the rest of the frame; nothing else
   clears it.
2. **Pixel counter and WX comparator.** The X counter H (sheet 21, XEHO..SYBE)
   is cleared at the line start and counts the pipe clock CLKPIPE, which is
   the pixel clock gated off while the fine-scroll discard runs (sheet 24:
   SACU = NOR(SEGU, ROXY); ROXY is set outside mode 3 and cleared when the
   fine counter reaches SCX & 7). The line ends when H reaches 167. An 8-bit
   equality H == WX is ANDed with the WY latch (NAND PUKY/NOGY, inverter
   NUKO). LCDC.5 is not an input. WX 167-255 never match on a drawn line.
3. **Request flip-flop.** The comparator output is sampled by a flip-flop
   (PYCO) clocked by the inverted pixel clock (ROCO = not SEGU), then retimed
   half a dot later on the dot clock (NUNU, clock not CLK2). Only a video
   reset clears PYCO. The pixel clock (SEGU, sheet 24) runs only in mode 3
   after the line's first fetch, and stops for an object fetch, for the
   window restart (below) and at H = 167. Consequences, each pinned by rows:
   - a match is acted on only at pixel-clock samples, so a WY latch that sets
     while H still equals WX starts the window (the WX = 0 match lasts through
     the whole discard: `late_wy_FFto2_ly2_wx00_{1,2,3}`, `late_scx_late_wy_FFto4_ly4_wx00_{1,2,3}`);
   - with WX = 165 the next sample (H = 166) clears the request
     (`on_screen/wxA5_weoff_at_xposA5`);
   - with WX = 166 the match is the line's last sample: the pixel clock stops
     with the request held, and it survives HBlank, the line end and VBlank
     until the next line's first pixel sample (the DMG "WX = 166" behaviour;
     the Design section's "pending request that persists" is this flip-flop).
4. **Window-mode latch and the restart.** A set/reset latch (PYNU) is set by
   the retimed request and held clear while XOFO = NAND(LCDC.5, not ATEJ, not
   reset) is high, i.e. while LCDC.5 is clear, during the line-start pulse
   ATEJ, and on reset. Its rising edge, against a copy one dot later (NOPA,
   NUNY = PYNU and not NOPA), is a one-dot start pulse that resets the BG
   fetcher (MOSU into NYXU) and sets a stall latch (PUKU/RYDY) that stops the
   pixel clock (through SYLO into TYFA) until the restarted fetch reports done
   (PORY). The stall is the 6-dot restart of Pan Docs ("Rendering.md"). When
   the stall ends the fetched window tile is loaded (SUZU into TEVO). A
   window-mode latch that is already set gives no pulse: a second match inside
   a drawn window restarts nothing. The BG tile-load trigger (RYFA) is
   inhibited for the dot the comparator matches (PANY = NOR(match, fine count
   not 7)), so a match on a tile's last pixel delays that load by one pixel;
   off a tile boundary nothing shows (`on_screen/wx17_wxA5`).
5. **Window counters.** The column counter (WYKA..XOLO) counts tile loads in
   window mode (VETU = TEVO and PORE) and is cleared by XOFO, so every start
   fetches window column 0. The row counter (VYNO..TEKE, 8 bits: fine row and
   map row) is clocked by the window-mode latch falling (WAZY) and cleared in
   VBlank (REPU into SYNY): it advances once per window-mode episode, however
   the episode ends (line start, LCDC.5 clear) and however short it was. The
   row a start fetches is the counter's value. An increment at each start
   from a counter preset to -1 is observably the same; the netlist's form is
   specified because it is the structure.
6. **CGB differences** (rows only; no CGB die schematic in the evidence):
   - LCDC.5 must have landed by `m` for a start (the set rule below); a DMG
     set may land as late as `T`. The CGB start is decided with the match.
   - A clear landing at `L` ends a started restart: the line is
     `min(L - T, 6)` dots longer than bare (0 for `L ≤ T`). On the DMG the
     stall latch ignores LCDC.5 and a started restart always costs 6.
   - No WX = 166 carry-over: the start happens at the line end and draws
     pixel 159 from window column 0 (`on_screen/wxA6_*_cgb04c`, one pixel at
     x 159), lengthens mode 3 by 6 (STAT, OAM and VRAM locks:
     `m2int_wxA6_m3stat_{1,2,3}`, `m2int_wxA6_{oam,vram}busyread`) but not the mode-0
     interrupt (`m2int_wxA6_m0irq{,2}` [cgb04c]: flag at the bare-line instant).
   - Line 0's first WY sample (`p` = 4 single speed, 3 double speed) does not
     set the latch (`late_wy_1`, `late_wy_ds_1`, `late_wy_lcdoffset1_1`
     [cgb04c]); the DMG's does (`late_wy_2` [dmg08] needs it). The latch's
     VBlank clear reaches past that sample on the CGB only.
   - An LCDC.5 clear does not clear the WY latch:
     `on_screen/wxA6_wy01_weoff_ly02_weon_ly60_cgb04c` shows the window again
     from LY 96 with WY = 1 (row 8 on line 103), against Pan Docs
     (Window.md, the GBC note), which this capture overrides for CPU CGB C.
7. **LCDC.0 is not an input** to any window element on the DMG (sheet 27
   takes FF40_D5 and FF40_D6 only): BG-off blanks pixels in the mixer and the
   window machine runs on.

Why this structure. The Design section's start rule ("the dot the three
levels are first all true") is a level rule and cannot hold a WX = 166 request
across the line end, nor drop a WX = 165 one at the next pixel: both pictures
need a request stored between pixel-clock samples. The "match that waited for
WY" needs no deadline: the comparator is a level and the WX = 0 level lasts
through the discard because CLKPIPE, not the pixel clock, advances H. The
per-start row bookkeeping and the WX = 166 line-0 window both fall out of
elements 3-5 with no field beyond the flip-flop, the latch and the counter.
For the CGB clear, line-start-timeline.md has "called off, one to three dots
over bare" below `T + 5` and "drawn" from it; the single law
`min(L - T, 6)` fits every one of its rows and also the WX = 7 rows it left
out (`late_disable_scx2_1`, `late_disable_scx5_ds_1` [cgb04c], where `L = T +
5` reads one line shorter than drawn).

### Rules and constants

| # | Rule | In time (row, model, `p`) | Too late (row, model, `p`) | Status |
|---|---|---|---|---|
| C1 | WX write reaches the match iff `L ≤ m` | DMG `late_wx_scx3_2` 98 (`L` 99 = `m`); CGB `late_wx_wx03_1` 90 (92 = `m`), `late_wx_wx0f_1` 102 (104); DS `late_wx_scx5_ds_1` 99 (100 = `m`) | DMG `late_wx_scx2_2` 98 (99 = `m + 1`); CGB `late_wx_scx3_2` 98 (100 = `m + 1`); DS `late_wx_ds_2` 95 (96 = `m + 1`) | two-sided |
| C2 | WY latch sample at `c` starts the line's window iff `c ≤ m` | CGB `late_wy_FFto2_ly2_1` 90 (`c` 96 = `m`); DMG `late_wy_FFto2_ly2_2` 94 (96 = `m`); DS `late_wy_FFto2_ly2_ds_1` 93 (95 = `m`) | CGB `late_wy_FFto2_ly2_scx3_2` 94 (100 = `m + 1`); DMG `late_wy_FFto2_ly2_scx3_3` 98 (100 = `m + 1`); DS `late_wy_FFto2_ly2_ds_2` 95 (99) | two-sided |
| C3 | WY sample at `p = 0` compares the ending line's LY | DMG `late_wy_FFto0_ly2_2` 0:454; CGB `late_wy_FFto0_ly2_1` 0:450 | DMG `_3` 1:2; CGB `_2` 0:454 | two-sided |
| C4 | LCDC.5 gates the WY sample with WY's lags | `arg/late_enable_afterVblank_3` 1:450 [both], `_4` 1:454 [dmg08] | `_4` [cgb04c], `_5` 2:2 [both] | two-sided |
| C5 | WX = 0 match lasts to `89 + s` | `late_scx_late_wy_FFto4_ly4_wx00_2` [dmg08] 90 (`c` 92 ≤ 93) | `_3` [dmg08] 94 (96); `late_wy_FFto2_ly2_wx00_3` [dmg08] 90 (92 > 89) | two-sided |
| C6 | DMG LCDC.5 set starts the window iff `p ≤ T` | `late_reenable_scx5_2` [dmg08] 102 = `T` | `late_reenable_wx0f_2` [dmg08] 106 = `T + 1` | two-sided |
| C7 | CGB LCDC.5 set starts it iff `L ≤ m` | `late_reenable_1` 94 (96 = `m`); DS `late_reenable_scx5_ds_1` 99 (100 = `m`) | `late_reenable_scx3_2` 98 (100 = `m + 1`); DS `late_reenable_ds_2` 95 (96) | two-sided |
| C8 | DMG LCDC.5 clear: bare iff `p ≤ T - 1`; from `p = T` the restart runs (+6) | `late_disable_early_scx03_wx12_2` 110 = `T - 1` (bare) | `late_disable_early_scx03_wx11_2` 110 = `T` (+6), `late_disable_scx5_1` 102 = `T` | two-sided |
| C9 | CGB LCDC.5 clear: line `+ min(L - T, 6)` | `L = T`: +0, `late_disable_early_scx03_wx0f_1` (A0 at 258); `L = T + 5`: ≤ 5, `late_disable_scx2_1` (A0 at 262) | `L = T + 1`: ≥ 1, `late_disable_early_scx03_wx12_2` (A3 at 258); `L = T + 5`: ≥ 5, `late_disable_late_scx03_wx12_2` (A3 at 262) | two-sided at both ends; values between bracketed by every other CGB clear row |
| C10 | Restart length 6 | `m2int_wx07_m3stat_ds_1` (mode 3 at 259) | `_ds_2` (mode 0 at 261): bare 255 + 5..6 | 5 or 6 from rows, 6 from Pan Docs and the DMG photograph |
| C11 | DMG carried request cleared by the line's first pixel sample | `on_screen/wxA6_late_we_reenable_3` lines 17-143, set at 86 | the same picture, line 0, set at 88 | two-sided (one picture) |
| C12 | CGB line 0: first WY sample inert | `late_wy_2` [cgb04c] 0:6 (sample at 8 latches) | `late_wy_1` [cgb04c] 0:2 (the sample at 4 would have latched WY 0) | two-sided |

Derived offsets used above: `m` and `T` (Conventions), the landing lags and
the WY cadence (line-start-timeline.md D5, its render-register table, and
`line_clock.rs`, already clean).

### Evidence table

| Behaviour | Evidence | Status |
|---|---|---|
| WY latch: frame-sticky, sampled every fourth dot, gated by LCDC.5 | netlist sheet 27 (SARY, REJO, PALO); Pan Docs "Y condition"; C2-C4; `arg/late_wy_*`, `late_wy_*` (104 rows) | pinned two-sided |
| WX comparator and the match dot | netlist (PUKY/NOGY, H counter sheet 21); C1, C5; `late_wx*` (38 rows) | pinned two-sided |
| The WX = 0 match through the discard; Pan Docs "WX = 0 shifted by SCX & 7" | netlist sheet 24 (CLKPIPE gated by ROXY); C5; `m2int_wx00_m3stat_{1,2}`, `m2int_wx03_*` | pinned (start); the window's pixel offset: mealybug `m3_window_timing_wx_0`, not checked here |
| Restart: 6-dot stall, fetcher reset, window column 0 | netlist (NUNY, RYDY, PORY, XACO); C10; the 98 `m2int_*_m3stat` rows without objects | pinned to 5..6 by rows |
| DMG LCDC.5 set and clear against `T` | C6, C8; line-start-timeline.md DMG photograph table (`m3_lcdc_win_en_change_multiple_wx`, blob and CPU B) | pinned two-sided |
| CGB LCDC.5 set and clear | C7, C9; the 74 CGB `late_disable*`, `late_reenable*`, `late_scx_late_disable`, `reenable_ds` rows | pinned two-sided |
| Window ends at a tile boundary after a clear in a drawn window | `on_screen/wx17_weoff_wxA5_weon` (DMG x 104, CGB x 112); `on_screen/weon_wx18_weoff_weon_wx80`; timeline LCDC.5 row ("on the tile-number read's cut-off") | pinned (pictures) |
| DMG WX = 166 carry-over, line 0 from line 143, column 1 at x 0 | netlist (PYCO clocked by the pixel clock only); `on_screen/wxA6_*` [dmg08] (14 pictures); `m2int_wxA6_*` [dmg08] (line ends bare) | pinned |
| Carried request survives an LCDC.5 clear and starts an HBlank episode | `on_screen/wxA6_weoff_at_xposA6_dmg08` (two rows a line from line 17) | pinned |
| Carried request runs the fine-scroll discard on the window | `on_screen/wxA6_scx7_dmg08` (x 0 is column 1 pixel 7) | pinned (plan gap "SCX hunt on a carry-over line": closed) |
| Request re-armed by each line's match while the window is drawing | `on_screen/wxA6_wy00`, `wxA6_3`, `on_screen/wxA6_wy01` [dmg08] (window on every line, one row a line) | pinned (plan gap "WX = 166 re-arm": closed) |
| WX = 165 request dropped by the next sample | `on_screen/wxA5_weoff_at_xposA5` [both] | pinned |
| Row counter: one step per episode, cleared in VBlank | netlist (WAZY, SYNY); `on_screen/weon_wx18_weoff_weon_wx80` (2 rows a line); `wxA6_3` (rows 2-7 on lines 73-78); `wxA6_wy01_weoff_ly02_weon_ly60_dmg08` (row 3 at LY 96); mealybug m2_win_en_toggle (author's statement; not checked here) | pinned |
| CGB WX = 166: pixel 159, +6 mode 3, interrupt not delayed | element 6 rows | pinned |
| CGB: WY latch survives LCDC.5 clear | `wxA6_wy01_weoff_ly02_weon_ly60_cgb04c` | pinned (one picture; contradicts Pan Docs) |
| CGB line-0 first WY sample inert | C12 | pinned two-sided |
| CGB activation reads LCDC.5 at the match | C7 | pinned (plan gap "CGB activation reads LCDC.5 without the lag": closed by C7) |
| LCDC.0 does not stop the window machine | netlist sheet 27 (no FF40_D0 input) | DMG: netlist only, no row found; CGB: oracle only |
| Match on a tile's last pixel holds the BG load a pixel | netlist (PANY into RYFA); line-start-timeline.md photograph lines 15, 39; Pan Docs pixel_fifo.md | DMG pinned (photograph); CGB oracle only |
| Discard carried into a WX ≤ 7 window | `m2int_wx03_scx{2,3,5}` (mode-3 length to 4 dots) | weak: pixel offset unchecked here |

### Oracle-only behaviours

| Behaviour | What would settle it |
|---|---|
| The row drawn on line 0 when a DMG request carries from line 143 (row 0 or 1: the counter's VBlank clear against line 0's ATEJ) | a WX = 166 picture whose window tiles have eight different rows (every wxA6 tile is uniform) |
| WY = 144..153: whether a latch set in VBlank survives to line 0 (REJO's clear is INT_VBL; level or pulse is not legible on sheet 21) | a ROM with WY = 150, WX = 7, photographed |
| CGB: window pixels for a clear landing at `T + 5` (the line is +5; the rows read only mode 3 length) | a mealybug-style CGB photograph scanning the clear across `T + 1 .. T + 6` |
| CGB: a WX re-match on a tile's last pixel inside a drawn window | mealybug `m3_wx_4_change` / `_5` / `_6` CGB photographs, read against element 4 (not done here) |
| LCDC.0 on the CGB window machine; LCDC.0 clear with the DMG window active (a row rather than the netlist) | dmg-acid2's BG-off band read against element 7; a CGB ROM toggling LCDC.0 across a window start |
| LCD off/on mid-window: every element reset (RESET_VIDEO on PYCO, NUNU, XOFO, REJO, counters) | an LCD-toggle ROM with the window active |
| Objects on a window start or a carried-request line (`late_disable_spx10_wx0f_{1,2}`, `m2int_wxA6_spxA7_*`): the object cost belongs to [ppu-pipeline](ppu-pipeline.md) | that plan's object rules; the 16 rows are listed `not modelled` in the TSV |

### Row families

| Family | Predicted | Not predicted |
|---|---|---|
| gambatte `window/` hex rows (`arg/`, `late_*`, `m2int_*`) | 411 of 411 mode or IF reads, by the encoded rules (TSV column `agrees`) | none; 13 OAM/VRAM reads consistent with element 6; 16 rows with objects not modelled |
| gambatte `window/on_screen/` (38 rows) | all, by hand (TSV notes) | none |
| mealybug `m3_lcdc_win_en_change_multiple_wx` (DMG) | every line in the line-start-timeline.md table (C6, C8, element 4) | the blob/CPU B split at `p = T` is a model split, kept as the blob |
| mealybug `m3_window_timing{,_wx_0}`, `m3_wx_{4,5,6}_change{,_sprites}`, `m3_lcdc_win_en_change_multiple`, m2_win_en_toggle, `m3_lcdc_win_map_change*`, `m3_lcdc_tile_sel_win_change*`, `win_without_bg` | not checked in this session | open: each needs its photograph read as the timeline did for `_wx` |
| `dmg-acid2`, `cgb-acid2`, `cgb-acid-hell`, age `stat-mode-window`, `tests/game_quirks.rs` Warriors | not checked in this session | open; the oracle differential covers them |

## Tasks

```xml
<plan goal="window as WY latch + WX comparator + fetch mode, derived from the window rows and mealybug photos">
  <task id="1" model="opus" deps="none">
    <do>window fuzzer; per-line framebuffer hash and mode-0 instant in the oracle trace; mutation census of the four gap behaviours</do>
    <test>window_fuzz_matches_oracle on the unmodified tree; window_pin_census.tsv</test>
    <done>each gap has rows or is marked unobserved</done>
  </task>
  <analysis id="2" model="fable" deps="1">
    <do>derive the start rule (three levels, first dot all true), the WX=166 persistence and the disable rule from the late_wy, wxA6, late_disable and late_reenable rungs placed on the line clock</do>
    <done>specification; a list of today's per-row arms the mechanism subsumes and of those it does not</done>
    <why>fable recommended: the window has the densest set of fitted arms; the task is to find which collapse</why>
  </analysis>
  <task id="3" model="opus" deps="2">
    <do>implement the WY latch and WX comparator start rule</do>
    <test>window evidence table: late_wy and m3_window_timing rungs as (write dot) -> (window starts on line / at column)</test>
    <done>differential clean on rows with no mid-line disable and WX != 166</done>
  </task>
  <task id="4" model="opus" deps="3">
    <do>implement the WX=166 request and the line counter</do>
    <test>wxA6 rows and the acid2 window band as unit tests</test>
    <done>differential clean on on_screen/ and the acid tests</done>
  </task>
  <task id="5" model="opus" deps="3">
    <do>implement mid-line disable, re-enable and WX rewrite on the derived start rule; keep only the arms the specification lists as not subsumed</do>
    <test>late_disable, late_reenable and late_wx rungs; the Warriors kernel</test>
    <done>differential clean on gambatte/window and the fuzzer</done>
  </task>
  <task id="6" model="opus" deps="4,5">
    <do>v35 state translation for the window fields</do>
    <test>window_state_from_v35_runs_on: oracle states saved in mode 3 on window lines load and stay identical for 30 frames</test>
    <done>savestate_migration passes with the new fixture</done>
  </task>
  <task id="7" model="sonnet" deps="6">
    <do>flip the default, delete the ported paths and the switch, rewrite upstream-quoting comments and tests; replace docs/hardware-state/ppu-window-wy.md with the derived description</do>
    <test>the full gate; the provenance check finds no upstream identifier under ppu/render/window.rs or the window parts of ppu/</test>
    <done>gate green</done>
  </task>
</plan>
```

7 steps: 1 fable (recommended), 5 opus, 1 sonnet. Critical path
1 → 2 → 3 → 5 → 6 → 7.

## Risks and size

- The port's narration (`docs/hardware-state/ppu-window-wy.md`, a stub in
  the preparation commit) documented several retracted "collapses" of these
  arms. The differential stops a false collapse; expect
  the result to keep some per-family arms.
- Mode-3 length couples this plan to the mode-0 flip in ppu-pipeline.
- Size: **L**. `render/window.rs` is 657 lines, about 200 of them ported.
