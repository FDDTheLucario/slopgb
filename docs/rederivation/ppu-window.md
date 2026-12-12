# PPU window machine: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (the WX comparator,
the WX = 166 carry-over, the window line counter and the abort re-anchor are
from gambatte `ppu.cpp`). The WY latch and the activation gate are from
SameBoy `display.c` (Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/ppu/`. Lands with or after
[ppu-pipeline.md](ppu-pipeline.md): both rewrite parts of the same fetcher.

## Status (2026-12-08): replaced

The clean-room module is merged on `rederive`; census identical, golden changed only on lines the user's decisions name. Its de-bias pass (f9750bd1, from `rederive-debias/ppu-window`) is landed on `rederive` as 524f0bf5 (2026-12-11, B4), on top of the STAT de-bias: D2 stands there (the D2 paragraph below); the golden moves three `[Cgb]` lines, `ppu_win_vs_wx` and `m3_lcdc_win_en_change_multiple_wx` (D6) and `ppu_wx_early` (D3), `win_without_bg` having moved to the same hash with the STAT engine's task 5; D2's `oracle_window` cases are the window-line rise's, now an exact list (`RISE_EXEMPT`, B5: 83 cases, each with its count of rise steps; see "Oracle exemptions on the STAT engine (B4.3)") (`window_rise`), so the D6 cases alone are exempt (`WINDOW_D6_EXEMPT`), and `WINDOW_D6_EXEMPT`, `FUZZ_DECISION_EXEMPT` (D4) and the D4 instants of `STAT_FUZZ_WINDOW_EXEMPT` each carry a signature check ("Oracle exemptions on the STAT engine" below). The module audit's comment and citation follow-ups are open.

Second final pass (2026-12-12, [final-debias.md](final-debias.md#inventory-rows-measured-in-this-pass)): WIN-12 (CGB), WIN-13, WIN-19, WIN-20, WIN-21 measured by mutation and their comments re-sourced to the rows; WIN-5 and the DMG arm of WIN-12 marked oracle only. Comments only; the window lines that also fetch an object now rise on the oracle's dot (PIPE-10), so `RISE_EXEMPT` lost 20 STAT-fuzz cases.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Per-dot WX compare, the prefill match at `WX + 6`, LCDC.0 not gating the window | `render/window.rs:14-45, 63-67`; `render.rs:116-127, 282-285` | gambatte `plotPixel` (`wx == xpos`), `lcdcWinEn` | **gambatte**, derived |
| WX = 166 on DMG: the match draws nothing in-line and a start request is carried to the next line; row bookkeeping | `render/window.rs:117-145, 208-223, 267-276`; `render.rs:466-496`; `mod.rs:542-547` | `plotPixel`, `handleWinDrawStartReq`, `M3Start::f0/f1`, `win_draw_start(ed)` | **gambatte**, port |
| Window line counter: preset in vblank, stepped at activation | `mod.rs:537-541`; `line_setup.rs:17-21`; `engine.rs:74, 174-176`; `render/window.rs:202-207` | `winYPos`, `M2_Ly0::f0` | **gambatte**, port (field) |
| After a mid-line disable, the BG tile column the fetch resumes at (expression withheld: re-derive from rows and the oracle) | `render/window.rs:341-350, 594-606` | `setLcdc` + `Tile::f0` | **gambatte**, port |
| Frame-sticky WY latch: set when LY = WY with LCDC.5 on, cleared at the frame top | `engine.rs:230-244, 333-339`; `mod.rs:507-518`; `line_setup.rs:22-28` | SameBoy `wy_check` | port |
| Activation needs the latch; CGB reads the architectural LCDC.5 | `render/window.rs:46-48, 97-105` | SameBoy `check_window` | port |
| A match that failed only on WY stays live until a later instant; a WX ≤ 7 activation lags by the locked fine scroll | `render/window.rs:71-96`; `render.rs:259-268`; `engine.rs:253-277` | SameBoy activation instant ("dual-traced") | derived |
| The BG discard carried into a WX ≤ 7 window | `render/window.rs:244-258` | SameBoy | derived |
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
  table of line-start-timeline.md): DMG `p + 1` for WX, WY and LCDC (the
  pixel-clock edge that ends dot `p`; Analysis: task 2 replaces the earlier
  half-dot placement of LCDC); CGB single speed `p + 2`; CGB double speed
  `p + 1`, both in the dot's second half.
- **Match dot `m`**: the dot on which the pixel counter holds `w`.
  `m = 89 + s + w` for `w` = 1..166 in single speed, one dot less in double
  speed (mode 3 is one dot earlier in `p` there). For `w` = 0 the counter
  holds 0 from the line start to the end of the fine-scroll discard, so the
  match is high until `m = 89 + s`; the start itself is on dot 90 when the
  WY latch is already set (Analysis: task 2, "The start rule"). **Start dot
  `T = m + 1`** for `w` ≥ 1: on a bare line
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
   RESET_VIDEO2). The samples are every fourth dot (the rows' cadence, and
   TALU's period as traced in Analysis: task 2): single speed in the dot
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
   - An LCDC.5 clear does not clear the WY latch (not a difference: the
     DMG's has no such input either, and its picture shows the same):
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
| C10 | Restart length 6 | `m2int_wx07_m3stat_ds_1` (mode 3 at 259); mealybug `m3_window_timing` line 9 [DMG], line 10 [CPU CGB C]: ≥ 6 | `_ds_2` (mode 0 at 261): bare 255 + 5..6; the same mealybug lines: ≤ 6 | two-sided (Analysis: task 2) |
| C11 | DMG carried request cleared by the line's first pixel sample (netlist: `R_90`, seen by the latch until `F_90`) | `on_screen/wxA6_late_we_reenable_3` lines 17-143, set at 86 | the same picture, line 0, set at 90 (line 0's handler is four dots late); `_4`, set at 90 | two-sided |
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
| CGB LCDC.5 set and clear | C7, C9; the 74 CGB `late_disable*`, `late_reenable*`, `late_scx_late_disable_0` to _2 (window/), `reenable_ds` rows | pinned two-sided |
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
| CGB: window pixels for a clear landing at `T + 5` (the line is +5; the rows read only mode 3 length) | a mealybug-style CGB photograph scanning the clear across `T + 1 .. T + 6` |
| CGB: a WX re-match on a tile's last pixel inside a drawn window | mealybug `m3_wx_4_change` / `_5` / `_6` CGB photographs, read against element 4 (not done here) |
| LCDC.0 on the CGB window machine; LCDC.0 clear with the DMG window active (a row rather than the netlist) | dmg-acid2's BG-off band read against element 7; a CGB ROM toggling LCDC.0 across a window start |
| LCD off/on mid-window: every element reset (RESET_VIDEO on PYCO, NUNU, XOFO, REJO, counters): netlist only, the oracle not probed | an LCD-toggle ROM with the window active |
| The four netlist-against-oracle cases of Analysis: task 2 | the captures named there |
| Objects on a window start or a carried-request line (`late_disable_spx10_wx0f_{1,2}`, `m2int_wxA6_spxA7_*`): the object cost belongs to [ppu-pipeline](ppu-pipeline.md) | that plan's object rules; the 16 rows are listed `not modelled` in the TSV |

Status after the ROM-source analysis ([De-bias](#de-bias-rom-source-analysis)):
the first row follows the CGB call-off rule (D6), the second is pinned by
`m3_wx_4_change_sprites` [Cgb] and `cgb-acid2` (D7), the third by age
`stat-mode-window` (D11, CGB mode itself not mutated), the fourth is the
netlist's with no row (D12); of the fifth, D14-D16; the sixth stays the
pipeline's.

### Row families

| Family | Predicted | Not predicted |
|---|---|---|
| gambatte `window/` hex rows (`arg/`, `late_*`, `m2int_*`) | 411 of 411 mode or IF reads, by the encoded rules (TSV column `agrees`) | none; 13 OAM/VRAM reads consistent with element 6; 16 rows with objects not modelled |
| gambatte `window/on_screen/` (38 rows) | all, by hand (TSV notes) | none |
| mealybug `m3_lcdc_win_en_change_multiple_wx` (DMG) | every line in the line-start-timeline.md table (C6, C8, element 4) | the blob/CPU B split at `p = T` is a model split, kept as the blob |
| mealybug `m3_window_timing{,_wx_0}`, `m3_wx_{4,5,6}_change{,_sprites}`, `m3_lcdc_win_en_change_multiple`, m2_win_en_toggle, `m3_lcdc_win_map_change*`, `m3_lcdc_tile_sel_win_change*`, `win_without_bg` | not checked in this session | open: each needs its photograph read as the timeline did for `_wx` |
| `dmg-acid2`, `cgb-acid2`, `cgb-acid-hell`, age `stat-mode-window`, `tests/game_quirks.rs` Warriors | not checked in this session | open; the oracle differential covers them |

### Analysis: task 2

Specification role, second session (2026-12-07). Read here: sheets 1, 21, 24,
27, 28 and 29 of the DMG-CPU B die schematics as images (cell names are the
sheets'), the mealybug `m3_window_timing{,_wx_0}` sources and references, the
gambatte `window/on_screen` pictures, the row table, and oracle runs on the
gambatte ROMs and on probe ROMs built for this task
([ppu-window/task2_probes.py](ppu-window/task2_probes.py), results in
[ppu-window/task2-probes.tsv](ppu-window/task2-probes.tsv)). Where this
section and the sections above differ, this one is the result; the
differences are listed under "Corrections".

**Result.** The start is not one three-input level rule; it is two stages.

1. *Stage 1, the request.* A flip-flop samples `comparator AND WY latch` on
   pixel-clock edges and on nothing else. It keeps its value for as long as
   the pixel clock is stopped: one dot on a running line, the whole restart
   during a window start, and HBlank, the line start and VBlank after a
   WX = 166 match.
2. *Stage 2, window mode.* A set/reset latch is set by the request (retimed
   half a dot later) and held clear while LCDC.5 is low or the line-start
   pulse is high. "The first instant both are true" holds for this stage
   alone; it is the DMG LCDC.5 set rule and the WX = 166 behaviour at once.

The DMG rules C1, C2, C5, C6, C8 and C11 follow from that chain and **one**
number taken from the rows: a DMG write sampled at `p` lands on the
pixel-clock edge that ends dot `p`, for WX, WY and LCDC alike. The CGB rules
C1, C2, C4, C7 and C9 follow from the same chain with two structural
differences (LCDC.5 is a term of the request; the restart ends when window
mode ends) and its own landing instant.

#### Netlist readings

Edges: `R_d` is the dot clock's rising edge (CLK2, the edge the pixel clock
takes) at the start of dot `d`, and `F_d` its falling edge half a dot later.
CLK1 is CLK2 inverted (sheet 1: ZEME, ALET). Clock polarities are as drawn;
the README warns some are unverified, so every half-dot placement below is
checked against a row where one exists.

| What | Read from | Consequence |
|---|---|---|
| The `OR_2` symbols PYNU, REJO, POKY (sheet 24), ROXY and XYMU (sheet 21) are set/reset latches | as plain ORs PYNU and POKY would be high outside rendering and with LCDC.5 clear; every one has a set and a reset net on its two inputs | PYNU: set NUNU, reset XOFO. REJO: set SARY, reset REPU |
| TALU has a 4-dot period on `F` edges | sheet 29: WUVU toggles on XOTA = CLK1, VENA on WUVU's inverted output; sheet 21: TALU = VENA | SARY (sheet 27, WY compare) and ROPO (sheet 21, LYC flag) share the clock: the WY samples are the LYC comparator's, as the rows had it |
| INT_VBL is a level | sheet 21: POPU (D = XYVO = V4 and V7, clock NYPE) through PARU. NYPE is RUTU (the line-end flip-flop, clocked on TALU falling) resampled on TALU rising | REJO and the row counter (SYNY) are held clear from line 144 to the first TALU rising edge of line 0, the edge of line 0's first WY sample |
| ATEJ is a one-dot pulse ending on that same TALU edge | sheet 28: ATEJ = CATU and not ANEL; CATU clocks on XUPY rising with RUTU high, ANEL on XUPY falling. With RUTU's rise at `t` = 0: ATEJ over `[1, 2)`, INT_VBL falls at 2 | line 0's line-start pulse ends window mode while the row counter is still held clear |
| PYCO: D = NUKO (comparator and REJO), clock ROCO = not SEGU = TYFA, reset by video reset only | sheets 27, 24: TYFA = AND(SOCY, POKY, VYBO); SOCY = not the restart latch RYDY, POKY = the line's first fetch done, VYBO = NOR(FEPO, WODU, not CLK2) | the request moves on `R` edges, only in mode 3 after the first fetch, and not during the restart, an object fetch (FEPO) or after H = 167 (WODU) |
| NUNU: D = PYCO, clock MEHE = not CLK2 | sheet 27 | the request reaches the mode latch on the `F` edge after its sample |
| NOPA: D = PYNU, clock CLK2; NUNY = PYNU and not NOPA | sheet 27 | the start pulse lasts from PYNU's rise to the next `R` edge: half a dot on a normal start, not a dot |
| RYDY = NOR(PUKU, PORY, reset); PUKU = NOR(NUNY, RYDY) | sheet 27 | the restart latch is set by the pulse and cleared only by the restarted fetch's done flag or a reset: LCDC.5 is not an input |
| PASO = NOR(TEVO, not XYMU) clears the fine counter RYKU/ROGA/RUBU; ROXY (the discard) is cleared only by POVA, the fine counter reaching SCX & 7 | sheet 27 | a tile load during the discard starts the discard over: the WX = 0 rule below |
| H counts CLKPIPE = TYFA and not ROXY; with SCX & 7 = `s` the first pixel-clock edge is `R_90` and H is 1 from `R_(90+s)` | sheet 24 (SACU), sheet 21; the dot numbers from C1 | the comparator's H = 0 is sampled on `s + 1` edges, `R_90 .. R_(90+s)` |
| the BG fetcher's step counter (LAXU, clock LEBO = NAND(CLK2, MOCE)) is reset by NYXU = NOR(AVAP, MOSU, TEVO) and steps on `F` edges; NAFY = NOR(MOSU, not XYMU) clears the done flags NYKA and PORY | sheets 27, 24 | a start pulse restarts whatever fetch is running, the line's first one included |

#### Placement on the line clock

Gauge: a DMG write sampled at `p` lands on `R_(p+1)`; flip-flops clocked on
that edge still take the old value. This is the only fitted number. It is
the specification's `L = p + 1` for WX and WY, and it replaces "an LCDC write
lands half a dot after the pixel of dot `p` pops": with the latch level-set,
a half-dot landing makes the set at `p = T` and the clear at `p = T` two
coincidences with NUNU's edges, and cannot delay a start by a pixel. On
`R_(p+1)` there is one coincidence, a set landing on the pixel-clock edge
`R_(T+1)`, and it is the one the two consoles of
`m3_lcdc_win_en_change_multiple_wx` disagree on (one more pixel on the blob,
none on the CPU B: line-start-timeline.md, lines 16 and 44).

With `T = 90 + s + w` for `w` ≥ 1 (the specification's `T = m + 1`):

| Instant | Event (DMG) |
|---|---|
| `F_c`, `c` ≡ 0 mod 4 | WY sample: SARY takes `LY == WY and LCDC.5` as landed by `R_c`; REJO follows at once. The sample at `c` = 0 still compares the ending line's LY (it changes two dots later in this gauge) |
| `R_(T-1)` | H becomes `w`: the comparator is true during dot `T - 1` (`m`) |
| `R_T` | pixel clock: H becomes `w + 1`; PYCO takes `H == WX and REJO` as it stood before the edge |
| `F_T` | NUNU = 1. PYNU sets if LCDC.5 is high and stays clear if not. If set: start pulse to `R_(T+1)`, fetcher reset, RYDY set |
| `R_(T+1) .. R_(T+6)` | no pixel clock (the restart); PYCO and NUNU keep their 1 |
| `F_(T+1)` | the restarted fetch takes its tile number (window map if PYNU is still set, BG map if not) |
| `R_(T+7)` | pixel clock again: the window's first pixel; PYCO resamples (0 unless WX was rewritten to the new H) |
| no start: `R_(T+1)`, `F_(T+1)` | PYCO resamples to 0; NUNU falls. The request was visible to the latch over `[F_T, F_(T+1))` |

Each rule of the specification as a consequence (rows as in C1-C12; `L` =
`p + 1`):

| Rule | From the table | In time | Too late |
|---|---|---|---|
| C1 WX | landed before the sample at `R_T`: `L ≤ T - 1` | `late_wx_scx3_2` [dmg08] 98 | `late_wx_scx2_2` [dmg08] 98 |
| C2 WY sample | REJO set at `F_c` before `R_T`: `c ≤ T - 1` | `late_wy_FFto2_ly2_2` [dmg08] (c 96) | `late_wy_FFto2_ly2_scx3_3` [dmg08] (c 100) |
| WY write lag | landed by `F_c`: `p + 1 ≤ c` | every `late_wy` row (the DMG grid has `p` ≡ 2, so `p + 1 = c` is never reached) | |
| C5 WX = 0 | REJO set before one of `R_90 .. R_(90+s)`: `c ≤ 89 + s` | `late_scx_late_wy_FFto4_ly4_wx00_2` [dmg08] (c 92, `s` 4) | `late_wy_FFto2_ly2_wx00_3` [dmg08] (c 92, `s` 0) |
| C6 set | landed before NUNU falls at `F_(T+1)`: `p ≤ T` | `late_reenable_scx5_2` [dmg08] 102 | `late_reenable_wx0f_2` [dmg08] 106 |
| C8 clear | landed before NUNU rises at `F_T`: `p ≤ T - 1` gives a bare line; later the pulse has fired and RYDY runs its six dots whatever LCDC.5 does | `late_disable_early_scx03_wx12_2` [dmg08] 110 | `late_disable_early_scx03_wx11_2` [dmg08] 110 |
| photo lines 8, 36 / 7, 35 | a clear at `p = T` lands on `R_(T+1)`, before the tile-number step at `F_(T+1)`: BG tile, line still six longer. At `p = T + 1` it lands after: one window tile | timeline table | |
| C11 carried request | the request of a WX = 166 line is resampled on the next line's first pixel-clock edge `R_90`; NUNU falls at `F_90` | set at 86: `wxA6_late_we_reenable_3` lines 1-143, `_2` line 0 | set at 90: `_3` line 0, `_4` lines 1-143 |
| C12 (DMG half) | INT_VBL falls on the TALU edge of line 0's sample at `c` = 4, one flip-flop (POPU behind NYPE) after SARY takes that sample: the sample can set the latch, and a match SARY held from line 153 (LY reads 0 there) cannot once the sample has dropped it | sets: `late_wy_2` [dmg08] (WY 0 until 0:6) | does not: `late_wy_1` [dmg08] (WY `FF` from 0:2) |

#### The start rule

- *Stage 1 is sampled, not a level.* A comparator match that no pixel-clock
  edge samples does nothing; one that an edge samples lasts until the next
  edge. This is why a WY latch that sets while H still equals WX starts the
  window (C2, C5) and why nothing is needed to "expire" a match.
- *Stage 2 is a level.* PYNU sets on the first instant NUNU and LCDC.5 are
  both high and ATEJ is low. On a running line NUNU is high for one dot, so
  the DMG set cut-off is `p ≤ T`. Wherever the pixel clock is stopped it is
  high for longer (next section).
- *One start per episode.* The pulse is PYNU's rising edge. A second match
  while PYNU is set restarts nothing.
- *WX = 0.* The comparator's H = 0 is sampled on every pixel-clock edge of
  the discard. With the WY latch already set the request is taken on the
  first one, `R_90`, for every `s`: the start dot is 90, not `90 + s` (Pan
  Docs, Window.md: "switched to before the initial fine scroll
  adjustment"). The restart's tile load clears the fine counter while the
  discard is still open, so the discard starts over on the window: `s` more
  pixels dropped, after the one already dropped on `R_90`. Mode 3 is 6 dots
  over the bare line of the same SCX for `s` = 0 and 7 for `s` ≥ 1. Pixel 0
  shows window pixel 7 for `s` = 0 and `8 + s` (column 1's pixel `s`) for
  `s` ≥ 1: column 0 is not seen at all then. Pinned by mealybug
  `m3_window_timing_wx_0` (the palette edge of lines with `s` = 0..7 at x =
  11, 9, 8, 7, 6, 5, 4, 3 in the DMG-blob and CPU CGB D references, one more
  on CPU CGB C: two pixels between `s` = 0 and 1, one a step after); the
  oracle agrees on the length and on the pixel modulo 8 (probe rows
  `mode0-record`, `wx0-pixel`). WX 1..7 have no such term (the discard has
  ended before H can be 1): `m2int_wx03_scx{2,3,5}_m3stat` and `mode0-record`
  WX 7. Pan Docs' pixel_fifo.md sentence ("mode 3 is shortened by 1 dot")
  names no base and is not used.
- *Restart length 6, two-sided.* Mealybug `m3_window_timing` (WX = LY, BGP
  written on a fixed dot): the palette edge is at x 3 for WX ≤ 10, at
  `WX - 7` for WX 11..16 and at 9 from 17 (DMG references; 4 / 10 on CPU CGB
  C). With pixel `x` popping on `97 + x` before the start and `97 + x + n`
  after, the line WX = 9 of the DMG reference needs both `n ≤ 6` (pixel 2
  still the old palette) and `n ≥ 6` (pixel 3 the new one), and the line
  WX = 10 of the CPU CGB C reference the same. C10 is no longer "5 or 6".

#### WX = 166 persistence and the row counter

On the DMG the pixel clock's last edge of a line is the one that makes H
167 (WODU closes VYBO); it is also the edge that samples a WX = 166 match.
The request is then held with nothing to clear it:

- LCDC.5 high: PYNU sets at once and stays set through HBlank (an episode
  that draws nothing; RYDY is set and waits). The next line's ATEJ ends the
  episode, the row counter steps (WAZY), and when ATEJ falls PYNU sets
  again, before mode 3: the line's first fetch is a window fetch, column 0
  goes into the eight unseen pixels and column 1 is at x 0. The fine-scroll
  discard runs on it as on any line (`wxA6_scx7`, probe row `wxA6-rows` SCX
  3). The first fetch's done flag clears RYDY and nothing is restarted, so
  the line is bare length (`m2int_wxA6_m3stat_2` [dmg08]).
- The first pixel-clock edge `R_90` resamples the request to 0. Window mode
  stays set to the line's end. The line's own H = 166 match renews the
  request if the WY latch is set. The latch is not an input of a request
  already held: line 0 shows the window with WY = 1 and line 1 does not
  (`on_screen/wxA6_wy01` [dmg08]; with WY = 143 line 0 is the frame's only
  window line, `on_screen/wxA6_wy8F` [dmg08]).
- LCDC.5 low at the match: the request waits. A set before `F_90` of the
  next line starts an episode wherever it lands: in HBlank
  (`wxA6_weoff_at_xposA6` [dmg08]), in mode 2, or inside the first fetch,
  which the start pulse restarts as a window fetch (`wxA6_late_we_reenable_3`,
  set landing on `R_87`).
- Through VBlank there is no ATEJ (CATU needs LY < 144) and no pixel clock:
  a request of line 143 holds PYNU set until line 0's ATEJ. The row counter
  is held clear until one dot after that pulse begins, so **line 0 shows row
  0** and line 1 row 1 (netlist: the ATEJ and INT_VBL rows above; the oracle
  agrees, probe row `wxA6-rows` WY = 0).

Row counter: one step on every fall of PYNU (line start, LCDC.5 clear),
none while INT_VBL is high. The oracle counts differently when a clear
falls outside mode 3; no picture tells the two apart ("Netlist against the
oracle" below). Checked on the two-step pictures: in
`wxA6_late_we_reenable_1` [dmg08] (clear at 42, set at 78; line 0 at 46 and
82) the counter is 1 after line 0's clear, 2 after ATEJ of line 1, 3 and 4
on line 17 (ATEJ, clear), so line 17 draws row 4, line 18 row 6 and line 19
row 8: a first band of two lines, as in the picture. In `_3` line 0's set
(at 90) comes after `F_90`, there is no line-0 episode, line 17 draws row 3
and the first band has three lines, as in the picture.

CGB: no carried request and a window pixel at x 159 (specification, element
6). Read against the chain: the CGB's last pixel is clocked out after the
restart, and that edge resamples the request, where the DMG's clock has
already stopped. Rows only.

#### The disable rule

DMG. LCDC.5 low holds PYNU clear and does nothing else.

| Clear lands | Effect |
|---|---|
| before `F_T` (`p ≤ T - 1`) | no start. The request is dropped by the next pixel-clock edge; a set by `p = T` still catches it (C6) |
| in `(F_T, F_(T+1))` (`p = T`) | the pulse has fired: six-dot restart, BG tile fetched, row counter stepped once (the episode ended) |
| later in the restart or the window | the fetch whose tile number is already taken stays a window tile; the next tile-number step reads the BG map (timeline, LCDC.5 row: the cut-off is LCDC.3's, `p ≤ 89 + 8n + P`). Row counter stepped once |
| while PYNU is clear | nothing: no edge, no step |

A set after a clear starts a new episode only through a new request (a WX
match sampled with the latch set) or a held one. The pixel counter does not
move with LCDC.5 (timeline, lines 2-7).

CGB (rows only). Landing instant: a write sampled at `p` lands in the second
half of dot `p + 2` in single speed and `p + 1` in double speed, after that
dot's `F` events and before the next `R` edge. That one placement gives the
WY lag (a sample at `c` sees `L ≤ c - 1`, the specification's `p + 3` /
`p + 2`), C1 (`L ≤ m`), C4 and both LCDC.5 rules:

| Difference from the DMG chain | Rule it gives | Rows |
|---|---|---|
| LCDC.5 is a term of the sampled request (or clears the request flip-flop) | a set must have landed before `R_T`: `L ≤ T - 1` (C7). A request cannot wait for LCDC.5: no late set, no carried request | `late_reenable_1` 94, `late_reenable_scx3_2` 98; `wxA6_weoff_at_xposA6` [cgb04c] |
| the restart ends when window mode ends | a clear landing in dot `L` frees the pixel clock from `R_(L+1)`: the line is `min(L - T, 6)` longer, 0 for `L ≤ T` (C9) | `late_disable_early_scx03_wx0f_1` (+0), `..._wx12_2` (+1), `late_disable_scx2_1` (+5), `late_disable_late_scx03_wx12_2` (≥ 5) |
| the VBlank clear of the WY latch is released between line 0's samples at 4 and 8 | C12 | `late_wy_{1,2}` [cgb04c] |
| the line end waits for a restart begun on H = 167 | WX = 166: +6 of mode 3, pixel 159 from the window, the request resampled | element 6's rows |

#### For the implementation: order inside a dot

A whole-dot model reproduces the above with two stored bits for the request
(the flip-flop, and its copy half a dot later) and this order in dot `d`:

1. pixel-clock edge, if the clock runs: H steps; request ← `H_before == WX
   and WY latch` (CGB: `and LCDC.5`);
2. DMG writes sampled at `p = d - 1` land;
3. WY sample on its dots; request copy ← request; fetcher step;
4. CGB writes sampled at `p = d - 2` (single speed) or `d - 1` (double) land.
   In double speed every dot number of the chain is one less in `p`
   (Conventions: `m`).

Window mode is a level, re-evaluated after steps 2, 3 and 4 and at both
edges of the line-start pulse: set when the request copy and LCDC.5 are
high and the pulse is low, cleared when LCDC.5 is low or the pulse is high.
A rise starts the restart (no pixel clock from the next dot, six dots on
the DMG, until the fall on the CGB if that is sooner). A fall steps the row
counter unless the VBlank hold is on (released in step 3 of line 0's first
WY sample dot, after the sample).

The DMG late set is the rise in step 2 of dot `T + 1`: the copy still holds
the request step 1 has just cleared. The pixel-clock edge of that dot has
run on `Model::Dmg` (the blob: one more pixel before the restart) and not on
a CPU B. Besides these two bits the machine stores the mode latch, the WY
latch, the restart flag and the row counter, and nothing per line.

#### Corrections to the sections above

| Where | Was | Is | Decided by |
|---|---|---|---|
| Conventions, `w` = 0; C5 | start dot `T = 90 + s` | start dot 90 for every `s` when the WY latch is already set; the match is sampled on `R_90 .. R_(90+s)` and a late latch is caught up to `c = 89 + s` (C5 unchanged); the discard restarts on the window (+7 for `s` ≥ 1) | sheet 27 (PASO); mealybug `m3_window_timing_wx_0`; oracle: `mode0-record` WX = 0 gives a mode-0 record at 266 for `s` = 1 where bare + 6 gives 262, and `wx0-pixel` gives offsets 7, 1, 2, .. 7 |
| Conventions, landing dot | an LCDC write lands half a dot after the pixel of dot `p`, WX and WY at `p + 1` | all three land on `R_(p+1)` | the photograph's one-pixel split at `p = T`; C6 and C8 with no coincidence left |
| C10 | 5 or 6 from rows | 6, two-sided | mealybug `m3_window_timing`, WX 9 and 10 |
| C11 | line 0's set at 88; cleared in (86, 88] | line 0's handler is one M-cycle (four dots) late in single speed: its writes are at 46 and 90. In time 86, too late 90; the netlist puts the clear at `F_90` | oracle dump of `wxA6_late_we_reenable_3` [dmg]: FF40 writes at `p` = 46 / 90 on LY 0 and 42 / 86 on LY 1..143. The same dump for `_1`, `_2` and `_4`: 82, 86, 94. The row table's "line 0 at 80 / 84 / 88" notes are corrected |
| Mechanism 1 | TALU's period not traced | traced: four dots, `F` edges, shared with the LYC flag | sheets 29, 21 |
| Mechanism 4 | the start pulse is one dot | half a dot (NUNU on `F`, NOPA on `R`); the six-dot restart is RYDY's, unchanged | sheet 27; not observable |
| Mechanism 6, last bullet | "an LCDC.5 clear does not clear the WY latch" listed as a CGB difference | common to both: REJO has no LCDC.5 input, and both pictures of `wxA6_wy01_weoff_ly02_weon_ly60` show the window again at LY 96. Pan Docs' GBC note is contradicted for CPU CGB C by that picture | sheet 27; the two pictures |
| Design | "the dot the three conditions are first all true" | two stages; the level rule holds for (request, LCDC.5) only, and on the CGB LCDC.5 is sampled with the request, so nothing is left for a level to catch | this section |

#### Oracle only → derived

| Behaviour | Now | By |
|---|---|---|
| The row drawn on line 0 after a carry from line 143 | row 0 | ATEJ over `[1, 2)` against INT_VBL falling at 2 (sheets 28, 21); the oracle agrees |
| WY = 144..153 | no window: REJO is held clear by the INT_VBL level through line 153 (also while LY reads 0 there) and SARY is false on line 0 | sheet 21 (POPU); the oracle agrees (`wy-vblank`) |
| LCD off / on mid-window | every element has the video reset on its clear input (PYCO, NUNU, NOPA, SARY, RYDY; XOFO for PYNU and the column counter; REPU for REJO and the row counter) | sheet 27. No row; the oracle was not probed |

#### Netlist against the oracle, no row

The gate keeps the oracle's behaviour; these are entered for a capture, and
the implementation marks each "oracle only" where it follows the oracle.

| Case | Netlist | Oracle (probe row) | What would settle it |
|---|---|---|---|
| DMG, an object on the pixel after a WX match, LCDC.5 set during its fetch | FEPO stops the pixel clock, the request is held, the late set starts the window | no window from `p = T + 1` (`late-set`, object X 16; X 17 and 18 the same by hand) | `late_reenable_wx0f_{1,2}` rungs with an object at OAM X 16 on a DMG |
| DMG, LCDC.5 set landing inside the first fetch of a carry line (`wxA6_late_we_reenable_3`) | the start pulse restarts the fetch: mode 3 four dots longer (the set lands on `R_87`, the fetch began at `F_83`) | bare length (`wxA6-row-count`, clear at 54, set at 86: the window is drawn and the mode-0 record stays at 258 with SCX 3) | that ROM at SCX 3 with a STAT read at 258 / 262 |
| DMG row counter, a clear outside mode 3 | every fall of window mode steps it: a mode-2 clear on a carry line (window mode set since the line-start pulse), and an HBlank clear after a WX = 166 match with LCDC.5 high | no step for either. A mode-2 clear is counted only when a set re-arms the line in time (then at the set); an HBlank clear and set after the match change nothing. `wxA6-row-count`: clear 54 / set 90 shows row 2 on line 2 (netlist 3); clear 302 / set 338 row 2 (netlist 3); clear 54 / set 86, and every clear inside mode 3, agree with the netlist. Every picture is the same under both (the first band of `wxA6_late_we_reenable_3` is rows 3, 5, 7 or 2, 4, 6) | a WX = 166 picture over a window tile with eight different rows: `wxA6_late_we_reenable_3` (line 17 shows row 3 or 2), or one with LCDC.5 cleared and set in HBlank |
| DMG, an object at OAM X = WX + 1 after a match that starts nothing (WY latch set, LCDC.5 clear) | the object is fetched as on any line | the object costs no mode-3 time (`object-after-match`: 258 against 266); CGB 266. `late_disable_spx10_wx0f_1` reads mode 0 at 266 either way | a rung at 262. The arm belongs to [ppu-pipeline](ppu-pipeline.md) ("the aborted-object rule") |
| DMG, LCDC.5 cleared and set again inside one restart | a second pulse: the fetch restarts again, the row counter has stepped | not reachable: two writes to FF40 are at least eight dots apart and the restart is six | none needed |

#### Still open

- The CGB differences are behavioural fits to rows; no CGB netlist is in the
  evidence. The two structural statements above are the smallest change to
  the DMG chain that gives C7, C9 and the WX = 166 rows.
- WX = 0 with a WY latch that sets mid-discard (`late_scx_late_wy_FFto4_ly4_wx00_*`):
  the rows read only that the window starts; the netlist restarts the
  discard from the start dot. Not probed.
- The mealybug staircases were read from `expected/` PNGs (DMG-blob, CPU CGB
  C, CPU CGB D); the photographs were not re-measured here.
- Window pixels for a CGB clear at `L = T + 1 .. T + 5`; a WX re-match on a
  tile's last pixel on the CGB; LCDC.0 on the CGB: unchanged from the
  oracle-only table.
- After a mid-line clear, the BG column the next fetch reads (the ported column): not analysed; it is the fetch address at the
  tile-number step and belongs with the fetcher in ppu-pipeline.

#### Ported arms against the derived mechanism

The ported text is not readable in this role; this maps the plan's "What is
ported today" table.

| Ported mechanism | Status |
|---|---|
| Per-dot WX compare, the prefill match | subsumed: the comparator on H, sampled per pixel-clock edge |
| WX = 166 three-field carry and its row bookkeeping | subsumed: the held request and the per-episode counter (DMG); the CGB end-of-line start stays a row-fitted rule |
| Line counter starting at `0xFF`, incremented at activation | the netlist's form is the step on each episode's end. The oracle agrees with it on every picture and on clears inside mode 3, and not on clears outside mode 3 (above); the implementation counts as the netlist there (De-bias D16) |
| WY latch, activation gate, CGB's unlagged LCDC.5 | subsumed: REJO; C7 as the CGB request term |
| "A match that failed only on WY stays live"; "a WX ≤ 7 activation lags by the locked fine scroll" | subsumed: the sampled request needs no deadline; the lag is WX = 0's discard, and only WX = 0's |
| The discard carried into a WX ≤ 7 window | subsumed for WX = 0 (the restarted discard); no term for WX 1..7 |
| A clear past a fetch's first dot leaves that tile window | subsumed: the tile-number step |
| Next BG column after a disable | not analysed (above) |
| LCDC.5 clear ignored on an unarmed window; the pre-draw abort note; the `unstarted` arm | not mapped: named only by their code. The mechanism has "a clear while window mode is clear does nothing" and the three clear cases of the table above; an arm doing more needs its row |
| The object arms (`late_disable_spx10_wx0f_{1,2}`, `m2int_wxA6_spxA7_*`) | not subsumed: ppu-pipeline |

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

## Implementation status

Implementation role, 2026-12-07. Code: `ppu/render/window.rs` (entry points
and state), `ppu/render/window/machine.rs` (the latch episodes, request
clocking, start and restart, pixel-counter edges), `ppu/render/window/state.rs`
(save state). Elements 1-6 of the Specification are implemented on the
pipeline's entry points; the pipeline itself is unchanged.

**Engine mapping.** The pixel counter `H` counts pixel-clock edges: every
pipeline dot that is not stalled, from `pos_dot` 5 (the bare line's
fine-scroll walk start), held at 0 until the walk's match, not counted during
a window restart. The request flip-flop takes `H == WX` with the window-Y
latch as seen two dots after its compare (`WY_LATCH_LAG`); it is clocked on
the next pipeline dot, so the start lands on `T = m + 1`. A start empties the
pipe and restarts the fetcher on window column 0; the pipe pops again when
that fetch loads (6 dots); the window pixels the pipe still owes before
output position 0 (`8 - H`) are dropped. The row counter steps when the
window-mode latch rises.

**Where the rows or the oracle overrode the Specification** (each cited at
its code):

| Specification | Implemented | Evidence |
|---|---|---|
| Row counter steps when the latch falls (element 5) | steps when it rises, preset to -1 in VBlank | `on_screen/wx17_weoff_wxA5_weon` [cgb04c] line 103: the fetch under way when a clear ends the episode reads the episode's row |
| VBlank row clear vs line 0 (oracle-only item 1) | the clear reaches past line 0's line start | `on_screen/wxA6_wy00` [dmg08]: row 0 on line 0 |
| First pixel sample at dot 86/87 (C11) | at the walk start, `pos_dot` 5 | WX = 0 grid (`obj_alignment_follows_a_left_edge_window_grid`); `wxA6_late_we_reenable_3` still passes |
| Restart stalls the pipeline | the pipe empties and the other counters run on (`pos_dot = mode3_dot`, a prefill object fetched during the restart) | oracle v36 states; probe grid WX 0-7 x object X 0-7 |
| CGB compares WX at the match (C1) | at single speed, for every WX (was WX 0-7 only: De-bias D3) | `late_wx*` rows |
| WX = 0 (C5) | the start comes on the dot its request rises (the walk's second dot, or the dot the latch is seen); window pixel `7 + SCX&7 + (SCX&7 > 0)` at x 0, object alignment on window pixel 7's grid | mealybug `m3_window_timing_wx_0` photographs; gbmicrotest `win0_scx3_*` picture (oracle compared); `late_scx_late_wy_FFto4_ly4_wx00_*` |
| Tile-load hold DMG only | both models; a CGB's request carries LCDC.5, so it holds only inside a drawing window (De-bias D7, D13) | mealybug `m3_wx_4_change_sprites` [Cgb]; `cgb-acid2` |
| (none) flip lead on a window line | the bare line's (was one dot shorter, two after a clear past the first load: De-bias D2) | sheet 21 |
| CGB WY lag on the compare only | FF4A itself takes a CGB write after the lag | oracle (debugger snapshot at the write's M-cycle end) |

`window_y_latched` (the SCX commit debt of `stage_write_dots`) answers the
window-mode latch, not the frame latch: an SCX write on an armed line that
has no window yet commits after the fine-scroll lock
(`late_scx_late_disable_0` [dmg08]).

**Save states.** `STATE_VERSION` 38; see `docs/ui-state/save-states-and-link.md`
(v38 row and the migration row). The v1-v37 window bytes sit at five places,
recovered from the fixtures and oracle `--save-at` files (`earlier_layout`,
`EARLIER_TAIL`): a head after `pal_open_dot`, a two-byte tail after `ds`
(the oracle's double-speed states set the byte between them), and three
places in the render block.

**Checks** (2026-12-07, this tree): `cargo test -p slopgb-core --lib` 1097
pass; gbtr 231 of 232 pass (gambatte `window/` 478/478, the mealybug and
acid matrices), `golden_fingerprint` drifting on the two CGB rows below that
have no CGB reference (`m3_lcdc_win_en_change_multiple_wx`,
`m3_wx_6_change`); `oracle_corpus`, `oracle_fuzz`, `oracle_save_state`,
`oracle_oam_dma` (run per ROM), `oracle_oam_dma_fuzz` and
`oracle_oam_dma_save_state` report no divergence. `oracle_window` (added
here: gambatte `window/`, mealybug window ROMs, acid tests, age
`stat-mode-window`, all models) reports 55 divergent cases in 13 ROMs,
listed below.

**Open: oracle divergences** (every one passes its gbtr row or reference):

| ROMs | What the oracle does that this does not |
|---|---|
| `late_disable_scx5_0` [dmg], `late_scx_late_disable_{1,2}` [dmg] | an LCDC.5 clear that cancels an armed start gives back the fine-scroll pixels already dropped: the line ends `256 + (discard left)` and `lx` jumps ahead (probe: WX 15 under SCX 5, clear at `p` 102, line 256 against 261) |
| `late_disable_ds_1`, `late_disable_scx5_ds_1`, `late_enable_ly0_ds_2`, `late_reenable_ds_2` [cgb] | double-speed call-off length: the oracle's line is shorter than `min(L - T, 6)` (e.g. `late_disable_ds_1`: bare 256 against 260) |
| `late_disable_scx{2,3}_1`, `late_reenable_scx3_2` [cgb] | single-speed call-off with a fine scroll |
| mealybug `m3_lcdc_win_en_change_multiple_wx` (all), `m3_wx_4_change_sprites` (all), `m3_wx_6_change` [cgb] | per-line differences not yet located |

The golden fingerprint drifts on the cases above that it covers.

### Frozen save-state layouts (old versions)

Parent-side record (2026-12-08), read off the writers of the last commit of
each version (`docs/ui-state/save-states-and-link.md` § Format versions; v2's
BGB-UI-line variant has v1's layout) and checked by walking every fixture of
`crates/slopgb-core/tests/savestate_fixtures/window/` to the frame buffer
that follows the render block. Encodings: `u8`; `bool` one byte, 0 or 1;
`u16` little-endian. The window bytes of an old stream sit at five places:
the PPU block's head and tail, and three places in the render block.

**PPU block.** The head follows the open-palette dot (`u16`, from v2; in v1
the HBlank-DMA lead flag); the tail follows the double-speed flag:

| Versions | Head | Between head and double-speed flag | Tail |
|---|---|---|---|
| v1 | 3: `bool` sampled WY latch, `u8` lagged WY copy, `u8` dots until the copy catches up | `bool` retired speed-staging flag | `u8` row counter, `bool` carried request |
| v2-v13 | 7: as v1, then `bool` lagged-compare latch, `u8` its line, `u16` its dot | 5 retired STOP bytes, `bool` immediate-compare latch, `bool` cross-line latch, `u8` + `u16` retired VRAM-write line / dot, the staging flag | as v1 |
| v14-v15 | 2: `bool` WY latch, `u8` pending compare | 5 STOP bytes, 3 VRAM-write bytes, the staging flag | as v1 |
| v16-v35 | 4: `bool` WY latch, `u16` the dot it set on, `u8` pending compare (v25 on: the CGB lag) | as v14-v15 | as v1 |
| v36-v37 | 4: as v16-v35 | nothing | as v1 |
| v38-v40 | 4: as v16-v35 | nothing | as v1 |

**Render block.** After the tile column counter (`u8`), before the prefill
position (`u8`), after it:

| Versions | After the column | Before the prefill position | After it |
|---|---|---|---|
| v1 | 1: `bool` window fetch flag | 4: `bool` line-activation flag, `bool` restart flag, `bool` call-off flag, `bool` comparator on the previous dot | 0 |
| v2-v13 | 1 | 15: the activation, restart and call-off flags, `bool` pre-draw abort, `u16` its dot (retired), `u16` LCDC.5 re-enable dot, `u16` LCDC.5 enable dot (retired), `u16` WX write dot, `u16` SCX write dot, `bool` comparator on the previous dot | 3: `u16` WX match dot, `u8` its SCX |
| v14 | 1 | 15 | 5: v2-v13's, then `u16` WY-catch deadline |
| v15-v24 | 1 | 16: v14's with `bool` LCDC.5-cleared-on-this-line after the re-enable dot | 5 |
| v25-v35 | 2: then `bool` window-end flag | 16 | 5 |
| v36-v37 | 2 | 12: v15-v35's without the two retired `u16` | 4: `u16` WX match dot, `u16` WY-catch deadline |
| v38-v40 | 2 | 12 | 4, right after the 12: the prefill position is in the pipeline's portion at the block's end |

Meanings, and what the v41 reader sets (the window layout was v38 on the
branch and is v41 since the merge; anything not named keeps the fresh
machine's value, as the branch's reader did for the whole window then):

| Field | Meaning | v41 |
|---|---|---|
| WY latch (v14-v40) | the frame's window-Y latch (element 1), set by a compare that saw LY = WY with LCDC.5 on, cleared for the next frame | the latch = byte |
| its dot (v16-v40) | the dot of the line the latch set on. From late v25 (the derived clock, default from v26) it reads 0 for a latch set on an earlier line; v16-v25 keep the dot of whatever line set it | the latch's line = the current line; its dot: v26-v40 the byte; v16-v25 the byte when it is not past the current dot, else 0; v14-v15 0 (an earlier line). A 0 dot is seen from dot 2, before any start can use it |
| sampled latch (v1-v13) | the window-Y condition sampled at three points a line (line 0 dot 2, dots 450 / 454 against this LY and the next), plus a live match against the lagged WY copy | the latch = sampled latch OR (v2-v13) the immediate-compare latch; its dot 0. Not exact: the old sample points are not the 4-dot compare cadence, so a state taken between a matching compare and the old engine's next sample differs by that line |
| immediate-compare latch (v2-v13) | sticky, set on the first dot LCDC.5 is on with WY = LY (WY as written), cleared at line 0 | used for the latch, above |
| lagged WY copy, catch-up dots, lagged-compare latch and its line / dot, cross-line latch (v1-v13) | the earlier engine's WY-write lag and its shadow latches | nothing |
| pending compare (v14-v24, and a v25 byte below `0x40`) | half-dots until the extra compare a WY or LCDC write scheduled | nothing (the 4-dot cadence compares again within 8 half-dots) |
| CGB lag (v25-v40: a byte with bit 7 or 6 set) | bit 7: a CGB WY write on its way to the compare, bit 6: an LCDC.5 enable on its way; bits 0-5 the half-dots left. The written WY is the render copy's WY byte (the PPU's own WY byte still holds the old value) | bit 7: the WY write due = (render-copy WY, bits 0-5); bit 6: the LCDC.5 change due = (on, bits 0-5) with the compare's LCDC.5 off; neither: the compare's LCDC.5 = LCDC bit 5 |
| row counter (v1-v40) | the window row counter (element 5): `0xFF` from the frame top, stepped at each window start | the row = byte |
| carried request (v1-v40) | DMG: a WX = 166 match's start request carried past the line end (element 3); the next line's mode 3 starts in the window, the row stepped then | the request = byte. Saved after the line start and before mode 3 (the line's dot below 80), the v41 machine's line start already set the window-mode latch and stepped the row: the latch = set, the row = row byte + 1. Saved in the HBlank after the match: the request alone |
| window fetch flag | the fetch in progress reads the window map and row | the fetch-reads-window flag = byte |
| window-end flag (v25-v40) | an LCDC.5 clear reached a window fetch past its first dot: that fetch still draws the window, the next one reads the background | the fetch-returns-to-background flag = byte |
| line-activation flag | the window started on this line (cleared at the line wrap) | with the fetch flag set, mode 3 inside a window: the episode (window-mode latch, started flag) = byte. Its output position, mode-3 dot, tile grid and the pixel counter are in no old stream (for WX ≥ 7 they follow from WX: output position WX − 7, grid 7 − WX); not verified, see below |
| SCX write dot (v2-v40) | the dot of a mid-mode-3 SCX write that moved `SCX & 7`; the pipeline's from v38 (`Render::scx_write_dot`) | `scx_write_dot` = the `u16` |
| restart flag, call-off flag, pre-draw abort and its dot, re-enable / enable / WX write dots, LCDC.5-cleared-on-this-line, comparator on the previous dot, WX match dot and its SCX, WY-catch deadline | per-line bookkeeping of the earlier engine, all cleared at the next line start | nothing (one line's mode-3 length and pixels can differ when the state is taken inside mode 3 after such a write) |

**The branch's reader against this** (`ppu/render/window/state.rs`): the byte
counts at all five places match the table for every version. It converts
only v36-v37 (latch, its dot, the row). For v14-v35 it drops the latch, its
dot and the row (the window disappears until the next frame and the rows
restart from `0xFF`); for every version it drops the carried request (the
tail's second byte, "a byte this machine has no use for"), the CGB lag (a WY
write in flight never reaches the compare: the PPU's WY stays the old value
until the program writes WY again), and the in-window mode-3 state.

**Checked** (2026-12-08) by loading every fixture of
`crates/slopgb-core/tests/savestate_fixtures/window/` into this branch's
build, and into a scratch copy of it whose reader applies the v41 column
above for the latch, its dot, the row, the carried request and the CGB lag
(the copy is not kept): with the rules, every v26-v37 `wy_latched*`,
`wx166_*` and `wy_lag_cgb` fixture continues as the old build did, and so
does `v24-wy_latched`; the branch as it is fails all of them except
v36-v37's `wy_latched*`. The `*-win_mode3*` fixtures still fail on the
in-window line (steps 64-512 and the first frame after the load) with those
rules, so the in-window episode needs a conversion of its own, to be checked
against them. v1-v15 and the other v16-v24 fixtures are not a check of the
window bytes: the current engine run natively already differs from those
builds, or the stream lacks fields later versions added.

Fixtures: `crates/slopgb-core/tests/savestate_fixtures/window/` (its README
lists them, what each pins, and what a loader test checks).

## Fix session (2026-12-08)

Implementation role. Probe tool: [ppu-window/fix_probes.py](ppu-window/fix_probes.py)
(`perline`: every line runs one STAT mode-2 handler from a NOP sled, SCX and WX
from per-line tables, LCDC.5 cleared at a fixed `p`; the BG map holds a
different tile in each column; the oracle's and this tree's per-line hashes are
compared under a scanned candidate).

| Item | Status | Rule and evidence |
|---|---|---|
| 0, BG column after a mid-line window end | done | the fetch reads the BG tile under the output position its first pixel takes: `(SCX & 7 + lx + queued + lag) >> 3` tiles past `SCX >> 3`, `queued` the pixels still in the pipe (0 when the clear cut the restart), `lag` 1 on the DMG family and 0 on the CGB (the one-dot offset `bg_map_col`'s position form carries, anchors 7 / 6). Structure: sheet 26, the BG map X address is H + SCX (adder ATAD..ACUL into MA0-4). Oracle only: `perline` at `p` 98-182 (DMG, CGB) and 150/166 (CGB double speed), SCX 0-15 x WX 8-40: every line the column decides matches the oracle at offset 0 and no other offset fits all lines. No gbtr row, mealybug or acid reference and no golden line moves under a whole-tile offset (checked at -8, -1, +1, +8). Unit test `bg_after_a_window_clear_reads_the_tile_under_its_first_pixel` |
| A, CGB LCDC.5 change reaching later lines | done | the last LCDC.5 change's dot is cleared at each line start (`window_start_line`), so no later line's start compares against it. `late_reenable_scx3_2`, `late_reenable_ds_2`, `late_enable_ly0_ds_2` [cgb, cgbe, agb] now match the oracle (oracle_window 55 → 46 cases). Unit test `a_late_lcdc5_set_does_not_reach_later_lines` (failed on the CGB with the set from dot 92 before the fix) |
| F, save states v1-v37 | done for the instants below | conversions per the parent's layout record ([Frozen save-state layouts](#frozen-save-state-layouts-old-versions)), listed in `docs/ui-state/save-states-and-link.md` (the earlier-window row). Checked: `tests/savestate_window.rs` (new) loads every fixture of `tests/savestate_fixtures/window/` and asserts the continuation from v16 wherever this engine run natively matches the old build: 37 of 59 pass, 0 fail, 22 unchecked (v1-v15, and four v24 scenarios this engine runs differently natively); and the oracle's own v36 states (`fix_probes.py` `save_compare`, swept every 13 or 37 dots over WX 0-166 windows, SCX 0-7, DMG WX = 166 carry lines, both models: 0 differing instants, before 23/50, 50/50, 19/50, 18/50), except one DMG instant inside SCX 6 mode 3 whose save line differs because the pipeline's locked fine scroll was then in no stream. `oracle_save_state` passes. Unit tests `a_v36_mode3_window_state_keeps_the_window_drawing`, `a_v36_held_wx166_request_sets_window_mode_from_the_line_start` |
| G, doc names | done | `ppu-render.md` and `power-on-ram.md` now cite `Ppu::obj_fetch_enabled`, `Ppu::render_step` and `Ppu::flip_projection` |
| B, CGB clear calling off a WX 7 restart (12 cases) | open | oracle-only artifact, finding 3 below; the grids are in `fix_probes.py m0` (CGB, WX 1-14, SCX 0-7, clear `p` 90-118). Needs the oracle's call-off law, not found |
| C, DMG clear before `T` (5 cases) | open | finding 4 |
| D, DMG late SCX on a window line (10 cases) | open | finding 7: the oracle pays the late fine scroll at any window start, clear or not |
| E, mealybug (19 cases, two CGB golden lines) | open | `m3_lcdc_win_en_change_multiple_wx` [CGB] lines 1-4: finding 3 at SCX 0; its DMG lines 1-15: WX 1-15 under the same family (not separated); `m3_wx_6_change` [CGB]: finding 2; `m3_wx_4_change_sprites`: finding 6. The "object fetched during the restart" choice is not involved (objects here are X >= 8) |

Gate state at the end of the session (this tree, default profile): `cargo test -p
slopgb-core --lib` 1101 pass; gbtr 231 of 232 functions pass, census 7202 pass + the
harness's demo rows, `golden_fingerprint` drifting only on the two CGB lines of E (as
before the session); mooneye 94/94; `tests/savestate_window.rs` passes; `savestate_migration` 6/7 (`fixtures_cover_every_older_version`:
no v37 fixture, which needs a build of the v37 tree, outside this role); oracle:
`oracle_window` 46 cases (27 gambatte: B, C, D; 19 mealybug: E), `oracle_corpus`,
`oracle_fuzz`, `oracle_save_state`, `oracle_oam_dma_fuzz`, `oracle_oam_dma_save_state`
pass, `oracle_oam_dma` not run (over ten minutes in one piece); `cargo test -p slopgb
--bins` passes with an empty config home (with the user's `~/.config/slopgb/slopgb.conf`
one recovery test reads WRAM 241 for 0); `provenance_allowlist_is_exact` fails only on
the session's `.claude/settings.local.json` and the read-denied `floor-history.md`;
clippy `-D warnings` and fmt clean.

### Findings: oracle behaviour contrary to the netlist (2026-12-08)

Probed with `fix_probes.py` (`m0`, `m0w`, `obj`, `perline`); none of these is pinned by a
gbtr row (every row passes both ways). Each one contradicts the Specification's
reading of the netlist or Pan Docs; reproducing them means adopting the port's
structure. They are the root of items B, C and the two CGB golden lines of E.

1. **WX 1-7 under a fine scroll, the window's pixels.** With no mid-line write, the oracle
   shows window pixel `SCX & 7` at x 0 for WX 7 (an extra `SCX & 7` window pixels dropped:
   `perline` at `p` 302, offset `k = SCX & 7` on every WX 7 line, DMG and CGB). Netlist
   (sheet 24: CLKPIPE gated while ROXY runs) and Pan Docs Window.md ("the counter ...
   also increments 7 times before the first pixel ... covers pixels discarded during the
   initial fine scroll"; only WX = 0 is "shifted left by SCX % 8") give no shift. No
   photographed ROM has WX 1-7 under SCX & 7 != 0 (mealybug: only `m3_window_timing_wx_0`
   sets SCX).
2. **WX 1-7, the start decision instant.** Writing WX from `w` (1-7) to $FF at `p`: the
   oracle's window survives iff the write lands after `D = 89 + w + (SCX & 7 >= 3 ? 3 : 0)`
   (DMG, `L = p + 1`) and `D = 90 + w + (SCX & 7 >= 5 ? 3 : 0)` (CGB single speed, `L = p + 2`):
   a step in SCX, not the netlist's `89 + (SCX & 7) + w` (`m0w` `4B:FF:86..106`, WX 1-8, SCX 0-7;
   the bands fit exactly under `D = A + w + g(SCX & 7)`). This is what `m3_wx_6_change` [CGB]
   (golden drift) hits: WX 6 rewritten to 4 at `p` 94 on line 4.
3. **CGB LCDC.5 clear inside a WX 1-7 restart.** The oracle's line can end up to 8 dots
   *before* the bare line (`m0` grid, WX 1-7 x SCX 0-7 x clear `p` 90-118: e.g. SCX 1,
   WX 1, clear landing at 96: mode 0 by record 248 against bare 254), and whether the
   restart is called off depends on WX and SCX, not on `L - T` (SCX 3 at `L - T` = 4 called
   off, SCX 7 at `L - T` = 4 drawn). Items B and E (`m3_lcdc_win_en_change_multiple_wx`
   [CGB] lines 1-4, SCX 0: oracle mode 0 by 256 where `min(L - T, 6)` gives 260) are this.
4. **DMG LCDC.5 clear before the start on an armed line.** The oracle ends the line as if
   the fine scroll had not been paid, for any WX and any clear `p` in mode 3 before `T`
   (WX 40, clear at `p` 90: mode 0 by 256 against bare 257-260 for SCX 4-7), and the picture
   moves (`perline`: every SCX >= 1 line). The netlist's LCDC.5 only holds PYNU clear.
   Item C is this.
5. **CGB WX 8-9 with LCDC.5 cleared before the match** lengthens the line by about two dots in
   the oracle (SCX 2, 3, 6, 7 show it on the 4-dot grid) with no window drawn.
6. **Objects after a mid-window WX rewrite** (`m3_wx_4_change_sprites`, all models, 32 dots):
   the oracle charges each later object the BG grid's alignment (5 dots at x = 8k) instead
   of the window tile's (Pan Docs Rendering.md, OBJ penalty step 1: "the tile (background
   or window) ... affected by ... the window"), but only once WX was rewritten inside the
   drawing window (`obj` probe: no rewrite, or a rewrite before the start, matches the
   oracle with the window grid; a rewrite at `p` 98 into a WX 4 window does not, even for
   an object left of the new WX).

   **The same charge after an LCDC.5 clear inside a drawing window** (second fix session,
   2026-12-08). A clear that lands inside a window already drawing (WX 1-166, started well
   before the clear, past its six-dot restart), on a line with objects fetched after the
   clear: the oracle charges those objects the BG grid's alignment (`Ppu::bg_penalty_pos`,
   the SCX grid); this tree keeps the window tile's (`Ppu::window_penalty_pos`, the grid the
   start set), so its line length does not move with the clear (the same as with the window
   left on), while the oracle's moves by -4 to +6 dots with SCX & 7, WX and the object's X.
   Every model, both speeds. With no objects after the clear, or no clear, the two agree.

   - *The oracle's charge.* A scratch build (not kept) whose `window_penalty_pos` answers
     `None` once the window-mode latch has fallen matches the oracle on the repro
     (`fix_probes.py obj <model> <speed> 8,32 60,97,60,97,60,97,60,97,60,97 40:D3:170`: 0
     differing lines on DMG single speed and CGB double speed, against this tree's 26 and 65
     per WX), and `oracle_stat_fuzz` seed 7 then passes on every model (this tree: cgb, cgbe,
     agb differ from frame 2).
   - *Grids* (WX 8 and up, away from findings 1-3; `obj`, WX 8, 9, 13, 16, 32, 57, 90 ×
     SCX & 7 0-7 by line × one object per eight-line band at OAM X 60, 77, 85, 97, 104,
     111, 120, 133, 150, 163; LCDC.5 cleared
     at `p`, set again in HBlank). Lines differing from the oracle, out of 79 per WX, this
     tree / the scratch build. The control (`40:F3:p`, the same write without the clear)
     differs on no line anywhere. mgb's counts are dmg's; sgb differs a few lines more
     both ways (`p` 130 WX 8: 40 / 0; `p` 210 WX 8: 16 / 4); cgbe and agb are cgb's.

     | Model, speed | `p` | WX 8 | 9 | 13 | 16 | 32 | 57 | 90 |
     |---|---|---|---|---|---|---|---|---|
     | dmg | 130 | 34/0 | 38/0 | 43/0 | 34/0 | 39/7 | 70/70 | 70/70 |
     | dmg | 170 | 32/0 | 32/0 | 38/3 | 32/0 | 32/0 | 32/0 | 70/70 |
     | dmg | 210 | 9/1 | 16/1 | 21/0 | 9/1 | 9/1 | 16/1 | 19/1 |
     | cgb single | 130 | 36/0 | 39/0 | 46/0 | 36/0 | 32/0 | 0/0 | 0/0 |
     | cgb single | 170 | 31/1 | 34/1 | 38/4 | 31/1 | 31/1 | 34/1 | 0/0 |
     | cgb single | 210 | 9/4 | 12/3 | 20/1 | 9/4 | 9/4 | 12/3 | 14/3 |
     | cgb double | 130 | 53/0 | 52/0 | 33/0 | 23/0 | 0/0 | 0/0 | 0/0 |
     | cgb double | 170 | 53/0 | 52/0 | 50/0 | 53/0 | 53/0 | 17/0 | 0/0 |
     | cgb double | 210 | 30/6 | 31/3 | 36/1 | 30/6 | 30/6 | 31/3 | 35/2 |

     The 70-line DMG cells are clears before the start (finding 4), alike under both, and
     with the scratch build's `p` 130 WX 32 cell (objects at X 133) the only ones whose
     pictures differ. The scratch build's few remaining lines are objects fetched near the
     clear (DMG and CGB single speed: OAM X 77 under the clear at 170, X 111-120 under the
     clear at 210, within a few dots of its landing; CGB double speed: X 97-104 under the
     clear at 210): there the oracle switches grids at another instant, not located here.
     The scratch build also leaves the gbtr census (7202 pass plus the harness's two demo
     rows) and `golden_fingerprint` unchanged: no row and no golden line separates the two
     charges.
   - *Why this tree's charge is the hardware's.* Netlist (DMG-CPU B, sheet 27; TOMU on sheet
     24): an object fetch starts on TEKY = FEPO and not TOMU and LYRY and not TAKA. LYRY is
     not MOCE: the BG fetcher's step counter (LAXU, MESU, NYVA, clocked through LEBO =
     NAND(CLK2, MOCE)) has reached its last step. TOMU is not SYLO, i.e. RYDY, the window
     restart. The step counter is reset only by NYXU = NOR(AVAP, MOSU, TEVO): the line start,
     the window-start pulse (MOSU from NUNY = PYNU and not NOPA, PYNU's rise only) and a tile
     load. TEVO's normal trigger is the fine counter (RYKU, ROGA, RUBU) reaching 7 (ROZE,
     through PANY, RYFA and SEKO), and that counter is cleared only by PASO = NOR(TEVO, not
     XYMU). LCDC.5 enters only through XOFO, into PYNU's reset and, through XACO, the window
     column counter's clear: neither touches the step counter or the fine counter. A clear
     inside a drawing window leaves the fetcher on the cadence the window start set, a tile
     load every eight pixel clocks from the window's first tile; the next tile-number step
     reads the BG map on that cadence, and an object waits for the rest of the fetch begun at
     the last load: the window tile's alignment. The pictures agree: on every line of the
     grids outside the finding-4 cells the oracle's line hash equals this tree's, whose
     fetcher loads the BG tiles after the clear whole and on the window's grid (item 0 of the
     Fix session), so the oracle draws them there too. Pan Docs' step 1 ("the tile
     (background or window) that The Pixel is within") applied to the tile as both draw it
     gives the window grid. The oracle measures the wait on the SCX grid while drawing on the
     window's: no single fetcher cadence gives both. CGB: no die schematic and no row; none
     of element 6's row-forced differences touches the fetcher's cadence, so the DMG chain
     stands.
   - *Rows checked* (test-ROM sources; none clears LCDC.5 inside a drawing window with an
     object fetched after the clear): gambatte `window/late_disable_spx10_wx0f_{1,2}` (the
     only window rows with a clear and an object: one object at OAM X 16, the window's
     first pixel under WX 15; the clear sampled at 102 / 106 against the start at 105, on
     the start, not inside a drawing window); every other `window/late_disable*`,
     `late_reenable*`, `late_wx*`, `on_screen/*` (OBJ off or OAM empty); `m2int_*spx*` and
     `m0enable/enable_wxA6_2x_spxA7*` (no LCDC.5 clear); `sprites/`, `bgen/` (no LCDC.5
     write in mode 3). Mealybug `m3_lcdc_win_en_change_multiple{,_wx}` (a clear inside a
     drawing window, but OAM all `$FF` / OBJ off), `m3_lcdc_win_map_change*`,
     `m3_lcdc_tile_sel_win_change*` (LCDC.6 / LCDC.4), m2_win_en_toggle,
     `m3_window_timing*`, `m3_wx_{4,5,6}_change`, `win_without_bg`; `m3_wx_4_change_sprites`
     is this finding's WX-rewrite case (no LCDC.5 clear). gbmicrotest `ppu_win_vs_wx` clears
     LCDC.5 on every line with OBJ on and OAM never written, but has no verdict
     (`TESTBENCHES` in `tests/gbtr/gbmicrotest.rs`) and no reference picture. SameSuite
     `ppu/`, age, mooneye `acceptance/ppu`: no window LCDC.5 write in mode 3. The acid tests
     write nothing in mode 3.
   - *Result.* No code changed: the case falls under the 2026-12-08 decision with this
     finding. For the oracle-parity tests: `oracle_stat_fuzz` seed 7 on cgb, cgbe and agb
     is this case (the brief's line 138, double speed, WX 1, LCDC `$BF` to `$86` at dot
     about 200, objects at X 106 and 117).

A rule for 2, 3, 4 and 6 that reproduces the oracle was not found in this session; each
needs the oracle's internal state machine, which the black-box probes show only through
4-dot STAT records and line hashes.
7. **A late SCX on a window line** (item D). With the fine scroll locked at 0 and SCX & 7
   rewritten to `s'` at `p` 90, the oracle's WX 39 line ends about `s'` dots later than this
   machine's, with or without an LCDC.5 clear (`m0w` `43:0s:90`: SCX 2, 4, 7 read mode 0 by
   264, 264, 268 against 260); a clear landing at `p` 134 with `s'` = 7 gives a bare line
   (256 against 260). The netlist's discard flag ROXY is set only outside mode 3, so a
   window start after the discard pays no fine scroll.

## Merge onto the rederived pipeline (2026-12-08)

Parent-side merge role. The branch was rebased onto `rederive` after the
pipeline (save state v38), VRAM DMA (v39) and interrupts (v40) landed; the
window code and docs kept the branch's side, the pipeline (`ppu/render.rs`,
`ppu/render/pipeline*`, `ppu/render/mode0.rs`) and everything else
`rederive`'s. No window rule changed; the call sites moved to the pipeline's
interface:

| Window call site | Old pipeline | Rederived pipeline |
|---|---|---|
| the fine scroll locked (`at_last_position`, `window_fine`, `window_edge`, the pixel counter of a loaded state) | the hunt-done flag | `Ppu::fine_scroll_locked` |
| the locked fine scroll (`window_fine`, `window_bg_column_after`) | the hunt's fine scroll | `Ppu::fine_scroll_value` |
| a start ahead of the comparator's match locks the fine scroll (`window_restart`) | sets those two | `Ppu::lock_fine_scroll` |
| the WX = 166 line's IRQ-side latch (`m0_flip_events`) | `irq_done` at `254 + SCX & 7` | `Ppu::wx166_irq_latch` (`lx` 159), gated by `window_draws_nothing` |
| `render_step` | `pos_dot` stepped before `window_trigger_step` | the same, after `fine_scroll_prefill_step` |

`Render::scx_write_dot` (a window field of the old block) is the pipeline's
since v38 (`bg_map_col`'s position form) and stays: set by the FF43 commit,
saved after `sp_fifo`. The object-selection query the old window code
asked (whether a line's objects are fetched) had no caller left and is gone.

Save state: the window layout is v41 (`STATE_VERSION` 41). v38-v40 streams
hold the earlier window bytes as v36-v37 do (the PPU head after
`pal_open_dot` and tail after `ds` did not move: VRAM DMA's v39 and
interrupts' v40 dropped bytes ahead of the head), except that the pipeline's
v38 portion took the prefill position from between the render block's last
two places; they convert through `window_from_earlier` like v1-v37, and the
SCX write dot among them (v2-v40) is kept. Tests: the window's
`a_v36_*` state tests run on v36 and v40 blocks, the pipeline's
`the_interleaved_layouts_read_whole` on v25-v41; the v40 fixtures are
3da35975's (`savestate_fixtures/regen.sh`).

### Decision (2026-12-08)

The user's decision, asked in the parent session and answered "Follow
evidence": where the evidence (test-ROM sources, the die, Pan Docs) shows the
old emulator's behaviour is an artefact, and the evidence-based behaviour
keeps all 7,199 census rows identical, the new code follows the evidence. The
golden lines that move are recaptured with the reason recorded, and exactly
those documented cases are exempted from the oracle-parity tests. It covers
this plan's open groups B-E ("Fix session"), whose oracle frames are the
findings 1-7 above, and the two CGB golden lines below. Neither ROM ships a
CGB reference (only `_dmg_blob` / `_dmg_b` photographs); both keep their DMG
lines and pass every matrix.

Checked on the merged tree (2026-12-08): the gbtr census reads 7,199 rows
identical to the pre-window baseline (suite, case, verdict); the golden
fingerprint moves on these two lines and no other, audio unchanged:

| Golden line | Frame | Why it moves |
|---|---|---|
| `mealybug-tearoom-tests/ppu/m3_lcdc_win_en_change_multiple_wx.gb` [Cgb] | `beccbdb3140c7f16` → `f03469ff5eeb3572` | finding 3: on lines 1-4 (SCX 0) an LCDC.5 clear lands inside a WX 1-7 restart; the oracle's line ends by 256, before the bare exit, where the netlist's clear only holds the window-mode latch clear and the restart is called off `min(L - T, 6)` dots on (260) |
| `mealybug-tearoom-tests/ppu/m3_wx_6_change.gb` [Cgb] | `b86855029ec00680` → `000f6f8093309254` | finding 2: WX 6 rewritten to 4 at `p` 94 on line 4; the oracle decides the WX 1-7 start at a step in `SCX & 7` (`90 + w` here), the netlist's comparator on the pixel counter `H == WX` after the fine-scroll discard |

`oracle_window` exempts exactly the 46 cases of groups B-E
(`WINDOW_DECISION_EXEMPT` in `tests/oracle.rs`, which fails an exempt case
that stops differing): B, finding 3, `late_disable_ds_1`,
`late_disable_scx{2,3}_1`, `late_disable_scx5_ds_1` on the CGB family (12);
C, finding 4, `late_disable_scx5_0` on the DMG family (5); D, finding 7,
`late_scx_late_disable_{1,2}` on the DMG family (10); E, mealybug
`m3_lcdc_win_en_change_multiple_wx` on every model (finding 3 on the CGB
family, the WX 1-15 family of findings 1-4 on the DMG family, not separated),
`m3_wx_4_change_sprites` on every model (finding 6) and `m3_wx_6_change` on
the CGB family (finding 2) (19). With them every other case matches the
oracle on every model but the DMG0: since the boot-and-power-on-data
rederivation (bf447976) the DMG0 boot leaves tile `$19` clear (no ®), so
every DMG0 case differs from the oracle in VRAM in frame 0. That is not this
plan's and is not exempted here; with the tile put back in a scratch build
every case passes.

The STAT fuzz (`oracle_stat_fuzz`, `STAT_FUZZ_WINDOW_EXEMPT`) has four more
instants under this decision, each the T-cycle ending the oracle's step that
holds the first differing record, after which the comparison resumes from the
oracle's state: `stat_seed1` on the DMG family at 600 312 and `stat_seed3` on
the DMG family at 436 816 (finding 4, an LCDC.5 clear on an armed line before
the start), `stat_seed1` on the CGB family at 76 966 (finding 6, objects
after a WX rewrite inside the drawing window) and `stat_seed7` on the CGB
family at 143 736 (finding 6, the LCDC.5-clear case: the object charge after
a clear inside the drawing window, line 138, double speed, WX 1).

### De-bias: ROM-source analysis

Implementation role, 2026-12-08. Every behaviour still marked oracle only
(the oracle-only tables, "Netlist against the oracle", "Findings", the
implementation-status overrides, code comments) was mutated in a scratch
copy of this tree and the gbtr census run against this tree's own (7202
`pass` rows plus the harness's two `demo` self-test fails); the rows that
moved were read in their sources. The scratch patches were generated by a
script not kept in the tree; each mutation is named in the table. The
census of the mutations D4, D5, D8, D10-D12 ran as one combined patch, its
three age rows then assigned to D11 by an age-only run of each; D2, D3, D1
ran with every suite, the others without golden, blargg, power-on and
smallsuites (no window).

| # | Item | Mutation | Census rows that move | Verdict | Change |
|---|---|---|---|---|---|
| D1 | CGB FF4A reads the old WY until the write reaches the compare | FF4A reads the written value at once | none; golden none | undecided | none |
| D2 | Mode-0 flip lead on a window line one dot shorter, two after a clear past the first load | no window term | none; golden `win_without_bg` [Cgb] | artefact | **made**: no window term |
| D3 | CGB single speed: WX 0-7 sampled at the match, WX 8-166 a dot later | every WX at the match | none; golden `ppu_wx_early` [Cgb] | artefact | **made** |
| D4 | WX = 0: objects aligned on window pixel 7's grid under any fine scroll | on the grid of the pixel at x 0 | none (fuzz `io_seed7` [DMG family] moves) | artefact | **made** |
| D5 | BG column after a mid-line window end: `+ 1` DMG, `+ 0` CGB | the two swapped | none | hardware structure (the pipeline's read instants) | none; comment |
| D6 | CGB clear calling off a start past the first output pixel: `+ 2` on the restart's third dot | `min(L - T, 6)` as for a start before it | none; golden `ppu_win_vs_wx`, `m3_lcdc_win_en_change_multiple_wx` [Cgb] | artefact | **made** |
| D7 | CGB tile-load hold only inside a drawing window | never; always | never: `m3_wx_4_change_sprites` [Cgb]; always: `cgb-acid2` [Cgb] | hardware | restated as the CGB request's LCDC.5 term (D13) |
| D8 | A prefill object fetched during the window restart | deferred to the restart's end | none | undecided | none; comment |
| D9 | First pixel-clock sample at pipeline dot 5 | 4; 6 | 4: age `stat-mode-window` (7), mealybug `m3_window_timing{,_wx_0}` (4); 6: 60 gambatte rows | hardware | none; brackets cited |
| D10 | Row counter stepped as window mode rises | stepped as it falls, the fetch under way keeping its row | none | equivalent | none |
| D11 | LCDC.0 is not an input of the window machine | LCDC.0 clear stops a start (DMG, CGB in DMG mode) | age `stat-mode-window-dmgC` [Dmg], `-ncmBCE` [Cgb, CgbE] | hardware | none |
| D12 | LCD off resets every window element | row counter, WY latch and request survive | none | hardware (netlist), unpinned | none |
| D13 | CGB: an LCDC.5 set landing during an object fetch after the match starts the window (neither the oracle nor C7) | LCDC.5 taken into the request with the match | none | artefact | **made** |
| D14 | DMG: a match with LCDC.5 clear on a tile's last pixel swallows an object at the next pixel (no fetch, no cost; "Netlist against the oracle" rows 1 and 4) | no hold where an object is due | none | artefact, mechanism not derived | none |
| D15 | DMG: an LCDC.5 set inside a carried line's first fetch costs nothing ("Netlist against the oracle" row 2) | not run | | undecided | none |
| D16 | DMG row counter on clears outside mode 3 ("Netlist against the oracle" row 3) | none needed: this tree already counts as the netlist | | netlist, unpinned | none; claim corrected |

Golden: the four CGB lines above move and nothing else against the branch's
base (recaptured; none of the four ROMs ships a CGB reference). On `rederive`
three move: `win_without_bg` [Cgb] already holds the branch's hash (the STAT
engine's task 5). Oracle: D2's cases (`m2int_wxA5_m0irq_{1,2}` and mealybug
`win_without_bg`, every model) are the window-line rise's on `rederive`
(`window_rise`), not in this plan's lists. D6 (`late_disable_late_scx00_wx{0f,10}_ds_1`
[CGB family]) is `WINDOW_D6_EXEMPT`, `oracle_fuzz`'s D4 case (`io_seed7` [DMG
family]) `FUZZ_DECISION_EXEMPT`, and `oracle_stat_fuzz`'s D4 instants are in
`STAT_FUZZ_WINDOW_EXEMPT`, all in `tests/oracle/` (the branch's own were in
`tests/oracle.rs`; "Oracle exemptions on the STAT engine" below has the
counts). Every other case of `oracle_window`, `oracle_corpus`, `oracle_fuzz`
and `oracle_save_state` matches but the DMG0's (its boot tile, above).

**D1, CGB FF4A readback.** Rows: none read FF4A inside the lag. The oracle-matching code
held one WY register that a CGB write reaches late; the compare's lag is
pinned (`late_wy_*` [cgb04c], C2-C4), the read's is not. On the DMG the
comparator takes FF4A_D0-7 straight from the register (sheet 27, NOJO..NEVU),
so one register serves the read and the compare; kept as one register.
Settles it: a CGB read of FF4A within three dots of a WY write.

**D2, the mode-0 flip lead.** Rows: none move; the window-line interrupt
rows bracket it only to four dots (`m2int_wxA5_m0irq_{1,2}`: IF clear at
`p` 258, set at 262). The oracle's lead was one dot shorter on any window
line and two after a clear past the first tile load; FF41 (`m3_over`) does
not use the lead, so the interrupt trailed FF41's mode 0 by one more dot on
window lines than on bare ones. Sheet 21: the mode-0 interrupt is INT_HBL
(TARU) from WODU = `H == 167` (XUGU) and not FEPO, and FF41's mode from XYMU,
reset through VOGA from the same WODU; no window signal enters either, and
Pan Docs ("Rendering", mode 3 length) charges the window 6 dots. Change: the
lead has no window term (the lead cut and its flag gone, the flag's
save-state slot kept as a constant); `window_costs_6_dots` now 254 + 6 with
and without a clear past the load, and nine other tests' window-line flips
one or two dots earlier. `win_without_bg` (LCDC `$F2`: window without BG; it times
HBlank from the mode-0 interrupt to the mode-2 one on a windowed and an
unwindowed line and prints both) has no reference. On `rederive` the rise
already had no window term (task 5 of [stat-irq](stat-irq.md)), so D2 there
moves the visible flip only: the rise and the flip fall on `254 + s` on a
bare line and on `260 + s` on a window line and on one whose window an
LCDC.5 clear ended after its first tile, both models (double speed: the
flip a dot after the rise on every line class). With the STAT de-bias's DMG
object hold (its item 4, which ends on the visible flip), D2 moves that
hold's end on a window line with objects on X = 167 to the dot FF41 first
reads mode 0, as on a bare line: WX `57` 272 to 271, WX `A5` 276 to 275, a
window cut after its first tile 273 to 271 (line 5, SCX 0). No census row
and no golden line moves with it.

**D3, the CGB WX sample instant.** Rows: `late_wx_wx03_{1,2}`,
`late_wx_scx{2,3,5}_*` (WX 3 and 7) pin the CGB single-speed match-dot
instant; `late_wx_wx0f_{1,2}` and `late_wx_ff_0f_{1,2}` (WX 15: writes at `p`
102 / 106, the match at 104) bracket WX 15 four dots apart and accept either
instant. The oracle-matching code split at `H < 8`; nothing in the rows or sheet 27 (one
comparator PUKY/NOGY into PYCO) depends on WX. Change: the CGB single-speed
request reads WX at the match for every WX (test
`a_wx_write_reaches_the_match_at_one_offset_for_every_wx`: the WX 15 cut-off
eight dots after WX 7's on both models; it was nine on the CGB). Golden
`ppu_wx_early` (gbmicrotest, WX 30 → 200 → 30 every line, no expected value).

**D4, the WX = 0 object grid.** Rows: none (gambatte
`sprites/space/10spritesPrLine_wx0_*` have SCX 0, where both grids agree).
The oracle-matching code aligned objects on window pixel 7 whatever the fine scroll; the
window's pixel at x 0 is `8 + SCX & 7` under a fine scroll (mealybug
`m3_window_timing_wx_0`, palette edges 11, 9, 8, ... 3 for SCX & 7 = 0..7 in
the DMG-blob and CPU CGB D images, one more on CPU CGB C). Pan Docs "OBJ
penalty algorithm" step 1 measures from "the tile (background or window)
that The Pixel is within". Change: the grid is the pixel at x 0 (test
`a_wx0_window_aligns_objects_on_its_own_tiles`: OAM X 17 waits five dots
less under SCX 4 than under SCX 0; it waited the same). The v1-v40 state
conversion uses the same grid.

**D5, the BG column after a window end.** Rows: none move with the DMG and
CGB lags swapped. The lag is the pipeline's own per-model tile-number read
instant (`bg_map_col`: the DMG forms the BG address on the read's dot, a CGB
on the step's first dot; the BG adder H + SCX, sheet 26), which the
pipeline's rows pin for every BG fetch (`scx_during_m3`). Kept; the comment
says so instead of "oracle only".

**D6, the CGB call-off.** Rows: `late_disable_early_scx03_wx0f_1` (+0),
`late_disable_early_scx03_wx12_2` (at least +1), `late_disable_late_scx03_wx12_2`
(at least +5), `late_disable_scx2_1` (at most +5) [cgb04c]: STAT read at
`p` 258 / 262 after a clear sampled in mode 3 (C9). The oracle-matching code called a start
before the first output pixel off where the clear landed and a later one on
the restart's third dot at +2 (+6 from `T + 5`), a split the rows do not
make: on the 4-dot grid +2 and `L - T` read the same. The specification's
CGB element ("the restart ends when window mode ends") is one rule. Change:
every running CGB restart is called off where the clear lands
(the third-dot rule gone, the start's mode-3 dot's save-state slot kept as
a constant; test `a_cgb_clear_calls_the_restart_off_where_it_lands_for_every_wx`:
WX 15 now 0, 0, 0, 0, +1 .. +5, +6 as WX 7, was +2 four times). The pixels
of a clear at `T + 5` (oracle-only table, first row) follow: the BG resumes.
Golden: `ppu_win_vs_wx` (gbmicrotest, WX = line, LCDC.5 off and on every
line, no expected value), `m3_lcdc_win_en_change_multiple_wx` [Cgb] (no
bundled CGB reference; already moved by the decision above).

**D7 and D13, the CGB request and LCDC.5.** Rows: no hold at all fails
`m3_wx_4_change_sprites` [Cgb] (WX 4, then WX = LY at M-cycle 14 and 80 at
38 of a mode-2 handler; the CGB C and D references, drawn by the author's
emulator, show one dark pixel at `x = LY - 7` on the lines `LY & 7 = 4`,
the colour-0 pixel an OBJ-priority object shows through; the CPU CGB C and D
photographs show the dots); a hold on every match fails
`cgb-acid2` [Cgb] (its footer lines keep WX on screen with LCDC.5 cleared;
reference photographed on a CGB). The oracle-matching code's predicate "hold if the window
is drawing or on the DMG" is what a request carrying LCDC.5 gives: a match
with LCDC.5 on and no window starts it, one with LCDC.5 off holds nothing,
one inside a drawing window holds. Separately the oracle-matching code read LCDC.5 for the
CGB start after an object fetch that followed the match, so a set landing
during that fetch still started the window (probe: WX 15, object X 16, sets
at `p` 106 and 110), which neither the oracle nor C7 (a CGB set must land by
the match: `late_reenable_1`, `late_reenable_scx3_2`) does. Change: the CGB
request takes LCDC.5 with the match (`Sample::latch`, no stream change) and
the hold is one predicate for both models (test
`a_cgb_late_set_during_an_object_fetch_starts_no_window`). Census and
golden unchanged.

**D8, a prefill object during the restart.** Rows: none move when the
object waits for the restart's end. Oracle only (its v36 states); kept.
Settles it: a STAT row or photograph with an object at OAM X 0-7 over a
WX 0-7 window.

**D9, the first pixel-clock sample.** Rows: at 4, age `stat-mode-window`
(LCDC `$A0`, WY 8, WX 0-9 and 162-167, SCX = LY set by the mode-2 handler,
STAT read 50 + k NOPs into the handler with k stepping every eight lines;
verified on DMG-CPU C and on CGB B, C, E in both modes and double speed) and
mealybug `m3_window_timing{,_wx_0}`; at 6, 60 gambatte rows, among them
`on_screen/wxA6_*` on both models, `m2int_wxA6_*`, `late_reenable_2`,
`late_wx_ds_2` and `sprites/space/10spritesPrLine_wx*_m3stat_ds_2`. Pinned both sides, so the
implementation-status override of C11 is the rows' value, not the oracle's.

**D10, rise or fall.** Rows: none. Stepping as the latch falls (the netlist,
WAZY) from 0 and as it rises from -1 give every episode the same row; they
differ only for a fetch under way when the latch falls, which the CGB
picture (`on_screen/wx17_weoff_wxA5_weon` [cgb04c] line 103) pins to the
episode's row and which the DMG never shows (its fetch turns BG at the
clear). Equivalent; kept.

**D11, LCDC.0.** Rows: age `stat-mode-window` writes LCDC `$A0` once and
never again: BG off, window on, for the whole test, and expects mode 3 to
last the window's length on DMG-CPU C and on CGB B, C, E in non-CGB mode
(`-ncmBCE`). A start gated by LCDC.0 fails both. Sheet 27 has no FF40_D0
input. Hardware: the oracle-only rows "LCDC.0 on the CGB window machine"
and "LCDC.0 clear with the DMG window active" are closed (CGB mode, where
LCDC.0 is priority, was not mutated).

**D12, LCD off.** Rows: none. Every window element has the video reset on
its clear input (sheet 27: PYCO, NUNU, NOPA, SARY, RYDY on RESET_VIDEO;
PYNU and the column counter through XOFO; REJO and the row counter through
REPU/SYNY), which the code follows. Unpinned; kept.

**D14, an object on the pixel after a held match** (DMG). Rows: none move
when the hold gives way to the object (gambatte `late_disable_spx10_wx0f_{1,2}`:
object X 16, WX 15, LCDC `$97` written 12 / 13 NOPs into the mode-2 handler,
STAT read at a fixed cycle, `out0` / `out3`: both orders read the same). The
oracle-matching code's hold consumes the dot before the object trigger, so the object at
`x = WX - 7 + 1` is never fetched: a line with it is bare length (probe:
X 15, 16, 17, 24 cost 5, 0, 9, 10 dots on the DMG and 5, 10, 9, 10 on the
CGB). On sheet 27 the hold only inhibits the BG tile load (PANY into RYFA);
the object matchers do not see it, so the object should be fetched (and the
late set during its fetch, "Netlist against the oracle" row 1, then starts
the window). Not changed: the order of the inhibited load, the object fetch
and the colour-0 pixel on that edge is not derived here. Settles it: a DMG
photograph or STAT row with WX 15, LCDC.5 clear and an object at OAM X 16.

**D15, a set inside a carried line's first fetch** (DMG). Not mutated in
this session; the probe (`wxA6-row-count`, clear 54 / set 86) reads bare
length here as in the oracle, the netlist four dots more. No gbtr row has
the set there. Settles it: `wxA6_late_we_reenable_3` at SCX 3 with STAT read
at 258 / 262.

**D16, the row counter on clears outside mode 3.** The `wxA6-row-count`
probes run on this tree (task 2's script against this tree's `obs_trace`)
read row 3 where the oracle reads 2 for a clear at 54 / set at 90, 150 or
302, and at 270 / 302 and 302 / 338: the netlist's count. "Ported arms
against the derived mechanism" said the implementation counts as the
oracle; it does not, and no gbtr or oracle-corpus case sees the difference.

**Findings 1 and 5** belong to the decided groups (B-E) and are not
reopened.

**Checks** (2026-12-08, this tree, default profile, `SLOPGB_REQUIRE_ROMS=1`):
`cargo test -p slopgb-core --no-fail-fast` passes but for the two tests this
sandbox breaks (`doc_symbols`: a read-denied doc; `provenance_allowlist_is_exact`:
the session's `.claude/settings.local.json` and the read-denied
`floor-history.md`), with lib 1185, mooneye 94, gbtr 232 of 232 after the
golden recapture; the gbtr census (gambatte matrix and the rest run apart,
concatenated) is identical to this tree's before the change, 7204 lines;
`golden_fingerprint` differs from before in the four CGB lines above only.
`oracle_window` (run per path filter), `oracle_fuzz`, `oracle_corpus` and
`oracle_save_state` against `~/.cache/slopgb-oracle/obs_trace`: no case
differs but the DMG0's and the exempt ones. `cargo test -p slopgb --bins`
passes (empty config home); fmt and clippy `-D warnings` (slopgb-core, all
targets) clean. Not run: the seed sweep (G9).

### Reconciliation with the STAT pass (attack-window)

Specification for the `attack-window` session (behaviour only). D2 lands on
top of the STAT de-bias; the visible mode-0 flip and the DMG object hold
then take no window term. The emulator already behaves so; the session
writes the two unit tests that pin it
(`ppu/stat_engine_tests.rs`, stubbed `todo!("rederive: attack-window")`).

Coordinates: `s` = SCX mod 8; "dot" is the line dot on which the PPU's
tick sets the IF bit; "FF41 reads mode 0 from" is the first line dot after
whose tick a FF41 read returns mode 0 (the read convention of
`docs/hardware-state/line-start-timeline.md`); "the visible flip" is the
dot the render marks mode 3 over (the flip the line's mode-0 bookkeeping
records). Single speed unless stated.

1. **No window term.** A window that starts on the line lengthens mode 3 by
   the 6 dots of its first tile fetch and by nothing else (Pan Docs
   `Rendering.md`, "Mode 3 length": the window's 6-dot penalty; mode 0 is
   376 minus mode 3). An LCDC.5 clear that ends the window after its first
   tile has loaded gives no dot back and costs none. The mode-0 interrupt's
   rise and the visible flip keep the bare line's relation to the end of
   the line on every line class:

   | Line (nothing on X = 167) | Rise | Visible flip | FF41 mode 0 from |
   |---|---|---|---|
   | bare | `254 + s` | `254 + s` | `253 + s` |
   | a window started (WX `07`, `50`, `57`, `A5`) | `260 + s` | `260 + s` | `259 + s` |
   | the same, LCDC.5 cleared after the window's first tile loaded | `260 + s` | `260 + s` | `259 + s` |

   Both models. CPU CGB double speed: on all three line classes the rise
   is on the same dot as in single speed, FF41 reads mode 0 from that same
   dot and the visible flip is one dot later (bare `254 + s`, `254 + s`,
   `255 + s`; window and cut window `260 + s`, `260 + s`, `261 + s`), the
   bare line's relation.

   Why: DMG-CPU B sheet 21 (`~/.cache/slopgb-evidence/DMG-CPU-Inside/Schematics/21_VIDEO_CONTROL.png`):
   the mode-0 source INT_HBL is `TARU` = `WODU` AND not vblank (`TOLU`);
   `WODU` = `XANO` (NOT `XUGU`, the NAND of H0, H1, H2, H5, H7: the pixel
   counter at 167) AND `XENA` (NOT `FEPO`, an object matched at the
   counter). FF41's mode bits come from `XYMU` (through `SADU`, `XATY`),
   which `VOGA` resets one `CLK2` edge after it takes `WODU`. No window
   signal enters `XUGU`, `XANO`, `XENA`, `WODU`, `TARU`, `VOGA`, `WEGO` or
   `XYMU`: a window can move these only by moving the pixel counter. Rows:
   gambatte `window/m2int_wxA5_m0irq_1` and `_2` [dmg08, cgb04c]
   (sources in `~/.cache/slopgb-test-rom-src/gambatte/test/hwtests/window/`:
   STAT = `08` written in a mode-2 handler, FF0F read by `ldff a, (0f)` at
   `.text@1033` / `@1034`, one M-cycle apart, `out0` / `out2`) bracket the
   rise to dots 257..260; `m2int_wxA5_m3stat_1` and `_2` (FF41 read by
   `ldff a, (c)` at `@1036` / `@1037`, reaching the same two instants,
   `out3` / `out0`) bracket FF41's flip to the same four dots.

2. **The DMG object hold ends on the line's mode-0 read.** On the DMG,
   objects matched on the last pixel position (OAM X = 167) hold the
   mode-0 source down from the dot after the rise until their fetches end
   (sheet 21: `FEPO` into `WODU`); the flag still sets on the rise's dot.
   The source comes back up on the dot FF41 first reads mode 0, whatever
   the line class: the window does not enter `FEPO`, `XENA` or `WODU`, so
   the hold's end keeps the bare line's relation to FF41's flip. With two
   objects on X = 167 on line 5, STAT = `08`, LCDC with objects on, SCX 0,
   IF bit 1 sets twice on the line:

   | Line | First (the rise) | Second (the hold ends) = FF41 mode 0 from |
   |---|---|---|
   | bare | 254 | 265 |
   | window from pixel 80 (WX `57`) | 260 | 271 |
   | the same, LCDC.5 cleared by a write whose M-cycle starts on dot 200 (after the first window tile) | 260 | 271 |
   | window from pixel 8 (WX `0F`), LCDC.5 cleared by a write whose M-cycle starts on dot 124 | 260 | 271 |

   A window line's hold that ended a dot after FF41's flip, or two after it
   on a line whose window a clear ended, would be a window term in the
   hold, which the die does not have. The CGB keeps the source up through
   those fetches (one IF edge, on the rise): unchanged, not yours.

**Pinned by** (`crates/slopgb-core/src/ppu/stat_engine_tests.rs`):

- `a_window_moves_the_rise_and_the_flip_only_through_the_pipe_end`
  (item 1): on line 5 under STAT = `08`, the dot the flag sets on, the
  visible flip (`flip_dot`) and the first dot FF41 reads mode 0, on DMG,
  CGB and CPU CGB double speed at SCX 0-7, for a bare line, window lines
  (WX `07`, `50`, `57`, `A5`) and lines whose window an LCDC.5 clear ended
  (WX `07` cleared by a write whose M-cycle starts on dot 124, WX `50` and
  `57` on 200, driven through the bus's staged-write path), with the
  fetcher checked off the window map at the end of each cut line. WX `A5`
  leaves no room for a clear after its first tile.
- `the_dmg_object_hold_ends_on_the_mode_0_read_on_a_window_line` (item 2):
  the DMG table above, as the two IF edges of line 5 and FF41's first
  mode-0 dot. The 11 dots of the two objects' fetches are the tree's
  (oracle only: no row reads a two-object line on X = 167).

Both fail when the visible flip's lead takes a window term (one dot less on
a window line, two once a clear ended it), the rise left without one: the
flip reads 261 against 260 (window) and 262 (cut window), and the hold's
second edge 272 and 273 against 271.

### Oracle exemptions on the STAT engine (B4.3)

The landing's oracle run (the STAT de-bias under the window de-bias, golden
and census as above) differs from the oracle in 11 `oracle_stat_fuzz` cases
beyond what `rederive` exempts, and nowhere else but the cases below. Each
was dumped on both sides (`obs_trace --dump`) and mutated: with D4's grid
put back to the oracle-matching code's (the pixel-7 grid whatever the fine
scroll) all 11 match the oracle and the instant `stat_seed1` CGB family 76 966
(finding 6, a WX 0 window rewritten to `$BB`) differs again, as the reference
patch has it. All 11 are D4; none matches no item.

| Case | First difference | Item |
|---|---|---|
| `stat_seed1` dmg0, dmg, mgb, sgb, sgb2 | frame 0, step ending 14 080 (line 7): our mode 0 and IF bit 1 ahead of the oracle's, so the HALT wake and the F register after it move | D4 |
| `stat_seed1` cgb, cgbe, agb | from the state at 71 976, step ending 72 408 (line 3): STAT `8B` (mode 3) here against `88` (mode 0) | D4 |
| `stat_seed3` cgb, cgbe, agb | frame 4, step ending 316 282 (line 112): the CPU state after the step (`S` line) differs | D4 |

At every one of these instants our step is on a line with a started window,
WX 0 and SCX & 7 = 2 (SCX `$22` in seed 1, `$02` in seed 3). The exempt
lists, with what each accepts:

| List | Entries | Signature (fails when it does not hold, and when the case stops differing) |
|---|---|---|
| `WINDOW_DECISION_EXEMPT` (groups B-E) | 46 cases | per entry, through `exempt_case`: `ours_mode3` (B and C: `late_disable_{ds_1,scx2_1,scx3_1,scx5_ds_1}` [CGB family], `late_disable_scx5_0` [DMG family]), `ours_mode0` (D `late_scx_late_disable_{1,2}`, `m3_wx_4_change_sprites` on every model, `multiple_wx` [DMG family]), `ours_mode3_picture` (`multiple_wx` and `m3_wx_6_change` [CGB family]); the shapes below |
| `RISE_EXEMPT` (the window-line rise, D2 and `stat-irq.md` G8; B5) | 83 cases: `m2int_wxA5_m0irq_{1,2}` x 8 models (1 rise step each), `win_without_bg` x 8 (2), `m0enable/enable_wxA6_2x_spxA7_ds_1` x 3 CGB models (1), and `oracle_stat_fuzz` 56 of the 64 (seed, model) cases (seed 0: 3 models, seed 7: 5, seeds 1-6: all 8; 1 to 4 395) | `window_rise`'s record signature, and the count of distinct exempt rise steps a case passes over (`rise_exempt_exact`) equals the listed one: a case that stops differing, starts, or moves a rise fails; an unlisted case that passes over a rise fails (not checked when `SLOPGB_STAT_FUZZ_FROM` starts mid-run) |
| `WINDOW_D6_EXEMPT` (D6) | 2 ROMs x 3 models = 6 cases | `ours_mode3` |
| `FUZZ_DECISION_EXEMPT` (D4) | `io_seed7` x 5 DMG models = 5 cases | `d4_signature`: the same record kinds, the flip either way round (39 lines at the first differing frame on the DMG, 36 `M` and 3 `F`) |
| `STAT_FUZZ_WINDOW_EXEMPT`, findings 4 and 6 | 3 instants (2 DMG, 1 CGB) = 13 cases | `mode_end_moved` of the first differing pair, and the line: no started window (finding 4: 600 312 `M` STAT `F3`/`F0`, line 60; 436 816 an `S` line, line 75), a started window (finding 6: 143 736 `M` STAT `D3`/`D0`, line 138, WX 1) |
| `STAT_FUZZ_WINDOW_EXEMPT`, D4 | 32 instants (13 DMG, 19 CGB) = 122 case-instants, 11 of them the cases above | `wx0_grid` (our step covering the instant is on a line with a started window, WX 0 and SCX & 7 other than 0: the two grids agree at 0) and `mode_end_moved` |

The shapes. `mode_flip_only` takes every differing line of the first differing
frame: an `M` record with the same access and value whose STAT alone differs,
in bits 0-1 as mode 0 against mode 3, or an `F` line differing in `mc=` (and,
for the picture shape, `fb=` and `lines=`). `ours_mode3` has mode 3 here and
0 in the oracle (the line's mode 3 ends later here), `ours_mode0` the reverse.
Measured at the first differing frame (an audit of 2026-12-11): B and C one or
two such records; D one; `multiple_wx` [DMG family] 23 records of ours mode 0,
`m3_wx_4_change_sprites` 128; `multiple_wx` [CGB family] 4 records and 21
picture lines, `m3_wx_6_change` 29 and 19. The finding states the direction
for B (3), C (4) and D (7); the others are measured only. `multiple_wx` [CGB
family] is finding 3 and, since the de-bias, D6 too (its golden line moved with
it; with D6 reverted the oracle difference is the same but for one frame's
`mc=`). `mode_end_moved` is true for an `M` pair with the same access and value
and every read equal but STAT bits 0-1 (equal or 0 against 3) and IF bit 1, one
of them differing, or for two `S` lines whose step end differs (a dispatch or
HALT wake that a moved IF bit shifted: the CPU registers after it are not
checked, which is the most an `S` line can say).

D6's direction. The clear of `late_disable_late_scx00_wx{0f,10}_ds_1` lands 3
(WX `0F`) and 2 (WX `10`) mode-3 dots after a start past the first output
pixel, the case the oracle-matching code called off on the restart's third
dot; line 1 flips on 259 and 258 with D6 against 257 before it, so our STAT
shows mode 3 where the oracle's shows 0. The direction belongs to these two
ROMs because of where their clear lands: across the clear's position D6 is
one dot shorter, equal, one and two dots longer, then one dot shorter.

`stat_seed1` CGB 76 966 is no longer an instant: the WX 0 window it rewrote
matches the oracle with D4. The signature functions have unit tests, and each
list was bitten both ways in a scratch run (an entry removed, an instant that
does not differ added, a signature made false, a direction flipped).
