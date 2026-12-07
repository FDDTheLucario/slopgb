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
