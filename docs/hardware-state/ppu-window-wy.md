# The window-Y trigger and the window machine

FF41 is read from the render's pipe at the one sample instant
(`Ppu::derived_stat`; [`line-start-timeline.md`](line-start-timeline.md),
"Mode-3 exit on object and window lines"), so every window row is answered by
the render: the mechanisms below move pixels and the mode-3 length together.
The write instants the window ladders resolve are in `line-start-timeline.md`,
"Render-register writes" and "CGB writes".

## The window-Y latch

`Ppu::wy_triggered` is a frame-sticky latch, cleared at the frame top and set
by `Ppu::wy_check` when the window is enabled and WY equals the line (SameBoy
`wy_check`, `display.c:508`). Every window activation gates on it
(`window_trigger_step`, SameBoy `check_window`, `display.c:1315`), so the
mode-3 length it produces is the render's own.

A game depends on the enable condition. Warriors of Might and Magic sets WY=0,
WX=0 with the window disabled in VBlank and enables it only at line 121 for its
status bar, so the latch never sets and the garbage in the window map stays
hidden (gambatte `late_enable_afterVblank_*` pin the rule on DMG-08 and CGB).
WX=0 is not what hides it, as the gbdev wiki says: mealybug's CPU CGB C capture
of `m3_window_timing_wx_0` shows a WX=0 window (`tests/game_quirks.rs`
`warriors_status_bar_split_and_unarmed_window`).

**When it compares.** On `line_clock::wy_compare_dot`: every fourth dot from
the LY change (dots `2 mod 4`), CGB skipping line 0's first. The compare on
`p = 0` still holds the ending line. A DMG WY write is effective on the dot
its M-cycle ends; a CGB WY write, and a CGB LCDC.5 enable, two dots later (one
in double speed; `line_clock::cgb_write_lag_hd`), counted down in `Ppu::wy_check_in`
(`WY_LAG` / `WIN_EN_LAG`, `Ppu::wy_check_scheduled_tick`). A write landing on
a compare dot is too late for it. Pinned by the `window/late_wy*` and
`window/arg/late_wy_*` ladders (the rules and rungs are on
`wy_compare_dot`'s doc comment and in `line-start-timeline.md`, "CGB
writes"). SameBoy instead runs one extra compare 1-8 half-dots after each WY or
LCDC write (`display.c:1557-1578`); slopgb does not schedule one: the fixed
cadence plus the CGB lag meets every ladder.

**When the window sees it.** The window logic sees the latch
`line_clock::WY_LATCH_LAG` (2) dots after the compare that set it
(`Ppu::wy_triggered_for_activation`; `Ppu::wy_trig_dot` is the compare's dot, 0
for a latch carried in from an earlier line).

## Activation

- The WX comparator runs every mode-3 dot on the pause-aware position counter:
  a WX <= 7 window matches at `pos_dot == WX + 6`, a WX >= 8 one at
  `lx == WX - 7`; rising edge only (`window_trigger_step`).
- `Ppu::win_activation_lead`: a WX <= 7 match leads SameBoy's activation
  (`position_in_line`, which waits the SCX discard out) by the fine scroll the
  hunt latched (`hunt_fine & 7`). Dual-traced on
  `window/arg/late_wy_FFto2_ly2{,_scx2,_scx3,_scx5}`: SameBoy activates at dot
  97, 99, 100, 102 for SCX&7 = 0, 2, 3, 5, slopgb matches at 97 throughout. A
  WX >= 8 match is on `lx`, which has absorbed the discard, so it leads by
  nothing (`..._wx0f`: both at 105).
- `Render::win_pending_until`: a match that failed only on the latch stays live
  until that activation instant, so a WY write landing between the two still
  catches the line (`late_wy_FFto2_ly2_scx5_ds_1`).
- CGB, a mid-line SCX rewrite the fine-scroll hunt never absorbed: the window's
  screen position runs ahead of the match, and a compare inside that gap does
  not count (`late_scx_late_wy_FFto4_ly4_wx20_{1,2,3}` [Cgb]).
- The CGB activation gate reads the architectural LCDC, like SameBoy's
  `check_window`; the DMG's takes LCDC.5 where the rest of its pixel pipeline
  takes an LCDC write (`Ppu::dmg_window_enabled`).
- From WX 167 the window never starts: SameBoy activates on
  `WX < 166 + GB_is_cgb`, and only the DMG's WX 166 carries a start request
  into the next line (`win_start_pending`; age `stat-mode-window` WX 167 rows,
  `wx167_window_lines_read_stat_as_bare_lines`).
- The flip projection charges the dot the comparator takes to see the pixel at
  `WX - 7` pop as well as the 6-dot fetch restart, so an off-screen window start
  still ahead of the read lands where the render does (age `stat-mode-window`
  WX 162-166; `pending_window_projection_lands_on_the_flip`).

## Mid-line LCDC.5 and WX writes

| behaviour | code |
|---|---|
| CGB pre-draw clear (before the window's first fetch): the fetch phase at the clear decides. No latched row (`LoWait`): the line keeps nothing of the window, SCX fine-scroll penalty included (mattcurrie §WIN_EN); a latched row (`Push`): the long line. `late_disable_early_scx03_wx{0f,10,11,12}_{1,2}` | `window_abort_render` |
| CGB clear on the bus at the match: the decided start is called off at a cost of one to three dots; an object on the window's first pixel keeps mode 3 past it (`late_disable_spx10_wx0f_{1,2}`) | `window_start_called_off`, `DECIDED_START_COST` |
| DMG pre-draw clear: the in-flight BG fetch is kept; a latched fetch, or a tile-aligned hunt that already matched, pays the 6-dot refetch; a mid-line SCX rewrite invalidates the in-flight fetch's fine scroll (`late_scx_late_disable_{0,1,2}`) | `window_abort_render` |
| double-speed clear before the window ever matched: the line ends where a window-free one does (`late_disable_early_scx00_wx*_ds_1`) | `window_abort_render` |
| clear while drawing: the in-flight row still ships, the BG resumes on a tile boundary at the output position (mattcurrie §WIN_EN; `late_disable_scx5_ds_{1,2}`, mealybug `m3_lcdc_win_en_change_multiple_wx`) | `window_abort_render`, `Render::win_end_pending` |
| DMG clear under a WX 7 window: before the `SCX & 7` drops end, a bare line; after, the window's first tile ships (`late_disable_scx{2,3,5}_{0,1,2}` [dmg08]) | `window_abort_render` (`unstarted`) |
| re-enable after a clear: the redraw needs 5 dots past the WX match plus the fine scroll; a later re-enable leaves the line bare (`late_reenable{,_scx2,_scx3,_wx0f}_{1,2}`, both speeds) | `window_trigger_step`, `Render::win_disabled_line` |
| single-speed WX rewrite committing by the match: no window fetch starts when SCX&7 is at least 5 (CGB) / 3 (DMG) (`late_wx{,_scx2,_scx3,_scx5}_{1,2}`) | `window_trigger_step` |
| double-speed WX rewrite one dot past the match withdraws the start (`late_wx_scx5_ds_{1,2}`) | `window_wx_uncatch` |

## Refuted approaches

The dated campaign log this file held until 2026-12-07 (sweeps on line clocks
since deleted) is in git history: `git show 433a06a0:docs/hardware-state/ppu-window-wy.md`.

- Sampling `WY == LY` at fixed per-line dots and comparing a lagged WY copy at
  the WX match: it catches neither a mid-line WY write nor one at the line
  boundary. The latch above replaced it.
- Expressing the mid-line clear / re-enable / WX-rewrite rows as a read-side
  rule keyed on family, model, `SCX & 7` and the clear's distance from the
  match: 129 classes for 168 rows, no fit. The discriminator is the fetch phase
  at the clear, in the render.
- Moving the STAT dispatch to SameBoy's dot to line the ISR writes up with
  SameBoy's: delaying the mode-2 line-start STAT IF by two or three dots fails
  about 880 more gambatte rows and mooneye `intr_2_*`. Both oracles agree on the
  dispatch; SameBoy's ISR frame is the one that differs from hardware there.
- Moving the WX >= 8 match by the stale-hunt skew instead of gating the latch's
  instant: costs three rows.

## Method notes

- **Pin the frame, not just the PC.** These ROMs run 16 frames and act on frame
  3; measuring frame 16 invalidated three findings at once.
- **The first kernel read is often the observable one.** Many window ROMs read
  FF41 twice at the kernel PC; the carried mode-2 ISR read is the one the
  verdict reports.
- **Sweep for the unique optimum, and say when there isn't one.** A plateau
  means the rows bound the value on one side only.
- **Pull the want-opposite siblings in before trusting an interval.** A single
  constant passed every post-switch row wanting mode 0 and broke their `_1`
  siblings.
- **Gambatte's `_outN` filename is hardware; SameBoy is a reference
  implementation.** A SameBoy-FAIL is a reason to look harder at the mechanism,
  never a reason to give up on a row: it hid line 0's compare dot for a round.
- **`env::var("X").is_ok()` is true for `X=""`.** A `for v in "" 1` sweep runs
  the lever on in both arms. Use `env -u X`.

## Probe

`gambatte/window/**/*wy*` runs in ~10 s off the debug runner:

```sh
cargo build -p slopgb-core --release --example run_gambatte
# then, per ROM: target/release/examples/run_gambatte <rom> [dmg|cgb]
# expectation is in the filename: _dmg08_out<H> / _cgb04c_out<H> / _dmg08_cgb04c_out<H>
```
