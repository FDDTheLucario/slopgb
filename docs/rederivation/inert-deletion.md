# Phase 0: delete what no longer does anything

Inventory at `433a06a0`. Nothing here is re-derived: each item is ported or
earlier-model code whose result nothing consumes. Deleting it first shrinks
every later plan and removes a save-state panic site. Shared rules:
[README](README.md).

Paths are under `crates/slopgb-core/src/` unless they start with `docs/`.

## Status

**Done** (tasks 1-8). After each deletion the gbtr census (sorted rows,
7199 cases), `golden_fingerprint` (no line changed), the 94 mooneye
functions and the core lib / savestate_migration / `doc_symbols` /
`source_size` tests were unchanged: every item was inert. Not deleted:

- The STAT engine's previous-dot mode source (item 7): it is read by
  `stat_write.rs` and the STAT engine; only `m0_rise_dot`, `staged_ds`,
  one window latch and the constant slots went.
- `Ppu::ly` (item 10): only its line-153 writes went; it still drives the
  render on lines 0-143.
- `EdgeKind` and `event_phase`: only the PalAccess kind went; the HBlank-DMA
  kind went with the VRAM DMA preparation, and the halt rise kind, the last,
  with the interrupts / HALT / STOP one (`interconnect/phase.rs` with it).
- Item 6 also held `dot_phase` (a written-only field), which went with it.
- Tests removed with no replacement because they pinned only the removed
  code: cgb_palette_read_mid_override_returns_ff (it set the unread
  stamp), dot_phase_defaults_zero, the cycle clock's unit and wiring
  tests, the three flush_pending step tests, mode_timeline_tests.rs,
  and in `ppu/mod_tests/stat.rs` the cc+0-view tests
  (`sameboy_mode3_length_*`, `visible_mode0_backdates_*`,
  `mode3_entry_backdates_*`, `glitch_line_mode3_backdates_*`,
  `vis_hold_*`, mode0_irq_fires_at_render_done_not_lagged). The two
  interrupt-mode tests there keep their IRQ-side assertions;
  `mode0_irq_at_254_plus_scx_fine` and the gambatte `m*stat` rows cover the
  rest. The v28 LCD-off stream test became a direct `derived_lcd_off` test
  (the v28 fixtures still load).
- New tests: a v35 stream with non-zero dropped fields loading, and
  `exc_lcd_off_outside_vblank_uses_the_derived_mode`,
  `the_current_block_round_trips`.

## Items

"Executed" = neutralised in a scratch copy with census, golden and mooneye
unchanged. The executed results marked *review* are from the code review of
2026-12-07 (code-review-433a06a0 in the main checkout's target/scratch) and
were not repeated.

| # | Item | Where | From | Proof it is inert |
|---|---|---|---|---|
| 1 | Deferred-commit cycle clock and the per-model write-conflict maps | cycle_clock.rs (193 lines); interconnect/cycle.rs:12-79; calls at `interconnect/bus.rs:14-16, 45-49, 127-129, 133-141, 147-148, 257-262`; `cpu/mod.rs:245-251`; `cpu/execute.rs:13-25`; field `interconnect.rs:185-194` | SameBoy `sm83_cpu.c` `pending_cycles`, `GB_CONFLICT_*`, conflict maps (port and table transcription) | executed (*review*); every return value is bound to `_` at the four call sites; `now()`/`pending()` are `cfg(test)`; the only non-test reader is the serializer |
| 2 | The cc+0 mode view: vis_mode, vis_early, vis_hold_until, mode3_entry_dot, mode_bits | `ppu/stat_irq.rs:9-76`; `ppu/render/mode0.rs:171-182, 230-235, 341-344`; fields `ppu/mod.rs:410-423` | SameBoy visible-mode instants | executed (*review*); sole consumer is the debugger's LCD-off exception (`interconnect/debug.rs:54-62`, default off), which only asks "is it mode 1" and never reaches these fields |
| 3 | Palette unblock stamp: pal_access_flip, pal_access_edge, EdgeKind::PalAccess | `ppu/render/mode0.rs:117`; `interconnect/tick.rs:164-170`; `interconnect.rs:265-272`; `interconnect/phase.rs:84-97` | gambatte `cgbpAccessible` / `m0Time` framing (**gambatte**) | executed (*review*); written and drained, never read; the live block is `Ppu::pal_ram_blocked` |
| 4 | Line-0 pulse read mask: the pulse age and the FF0F mask | the STAT engine (now `ppu/stat_engine.rs`); `ppu/mod.rs:300-307`; `ppu/engine.rs:197` | SameBoy trace | executed (*review*); the writer needs `line 0, dot 4` with the interrupt side's OAM mode, which holds only at dots 2-3 |
| 5 | PPU-side acknowledge squash: its counter and mask | `ppu/mod.rs:287-299`; `ppu/engine.rs:160-161, 196, 396-403`; the STAT engine (now `ppu/stat_engine.rs`) | SameBoy trace | static: no writer stores a non-zero value (only `= 0`, `saturating_sub`, state load). Confirm by deleting and running the gate |
| 6 | Seven always-zero `Interconnect` fields and the write-only hdma_opcode_fetch | `interconnect.rs:213, 255-258, 264, 297, 354-357` | earlier model | static: declaration, initialiser and serializer are the only uses |
| 7 | Never-read PPU fields: `m0_rise_dot`, the STAT engine's previous-dot mode source, `staged_ds`, one window latch; about 45 retired slots written as constants | `ppu/mod.rs`, `ppu/render.rs:299-305`, `ppu/state.rs:78-194` | earlier model | static |
| 8 | Test-only mode oracle | mode_timeline.rs (128 lines, `cfg(test)` at `lib.rs:28-29`), mode_timeline_tests.rs, its users `ppu/mod_tests/stat.rs:118, 178` | SameBoy 1.0.2 `display.c` line numbers (port) | not compiled into the library; its tests assert the emulator against SameBoy's instants, which is the wrong oracle |
| 9 | An unreachable arm | `ppu/render/window.rs:509-516` | n/a | its condition contradicts the enclosing `else if` |
| 10 | The early `LY = 153` load and the line-153 wrap written to `Ppu::ly` | `ppu/engine.rs:365-387` | SameBoy `display.c` | FF44 reads `derived_ly`; `Ppu::ly` is read only on lines 0-143. The early load: executed 2026-12-07 (census, golden, mooneye unchanged). The wrap write: static; confirm by deleting it and running the gate |
| 11 | Port tooling | docs/sameboy-port/tools/ (15 files: a script holding SameBoy excerpts as patch anchors, three C harnesses, Python classifiers of which two carry the gambatte glyph table) | SameBoy 1.0.2; gambatte `testrunner.cpp` glyphs (**gambatte**) | built by nothing in the workspace; forbidden as a source by the clean-room rules |

**Not in this phase: the alignment shadow.** It is reachable (a double-to-single speed
switch with the LCD off). Forcing its 6-half-dot arm off leaves the census,
the golden and mooneye identical (executed 2026-12-07), so no test observes
it, but a program can. It goes to
[interrupts-halt-stop.md](interrupts-halt-stop.md) as an evidence gap.

## Acceptance

The [gate](README.md#acceptance-gate), with nothing recaptured: this phase
may not change one census row or one golden line.

Save states: items 1-7 drop serialized fields. One `STATE_VERSION` bump
(35 → 36) for the whole phase; the reader skips each dropped field for
versions that carry it (`if r.version() < 36`), per
`crates/slopgb-core/CLAUDE.md`. `tests/savestate_fixtures/regen.sh` gains the
v35 line. Dropping the clock's `pending` field also removes the unvalidated
`checked_add(4).expect` at cycle_clock.rs:186.

## Clean-room procedure

Deletion needs none. Two rules still apply: comments rewritten here state
what the remaining code does and cite rows, never the removed upstream; and
the debugger exception in item 2 is re-pointed at `Ppu::derived_stat`'s mode
bits, not at a new copy of the old view.

## Evidence map

Not applicable: no behaviour is kept. The proof column above is the evidence
that none is lost.

## Design

No replacement is designed. The one piece of new code is the debugger
exception reading `Ppu::derived_stat`'s mode (item 2); everything else is
removal plus the state reader's skips.

## Migration

One commit per item, each with the gate run, in the order 6, 7, 5, 4, 3, 2,
1, 8, 9, 10, 11, so that the state-layout commits land together before the
version bump closes the phase. After item 1, `Bus::fetch` is `Bus::read` and
the flush_pending hook disappears from the `Bus` trait.

The same pass fixes the stale comments the inventory listed that the
comment refresh of `ad8e16ab` did not already reach (they name symbols that
no longer exist or describe removed engines); at `433a06a0` the worst were
the `ppu/stat_irq.rs` header, the module timeline at the top of
`ppu/mod.rs`, and the `pending_halt_wake_mid` doc in `cpu/mod.rs`. Each
touched comment is re-verified by grep, as the repo rule requires.

## Tasks

```xml
<plan goal="delete proven-inert ported code and tooling in one STATE_VERSION bump">
  <task id="1" model="sonnet" deps="none">
    <do>delete the seven unused Interconnect fields, hdma_opcode_fetch and the never-read PPU fields; keep reading them from older streams</do>
    <test>state_v35_with_nonzero_dropped_fields_loads: a v35 stream with wake_skew = 2 loads and runs like one with 0</test>
    <done>gate green; fields gone from the structs</done>
  </task>
  <task id="2" model="opus" deps="1">
    <do>delete the PPU-side acknowledge squash, the line-0 pulse age/mask and the palette stamp (items 3-5)</do>
    <test>existing tests that set these fields are rewritten to the live path or removed with a note of what they could not pin (subdot.rs cgb_palette_read_mid_override_returns_ff)</test>
    <done>gate green, census and golden byte-identical</done>
    <why>touches the tick fold; a wrong cut shows only in the census</why>
  </task>
  <task id="3" model="opus" deps="2">
    <do>re-point the debugger LCD-off exception at derived_stat's mode and delete the cc+0 view (item 2)</do>
    <test>exc_lcd_off_outside_vblank_uses_the_derived_mode: the exception fires on a mid-frame LCD disable and not in mode 1</test>
    <done>gate green; vis_* gone</done>
  </task>
  <task id="4" model="opus" deps="3">
    <do>delete the cycle clock, the conflict maps and their Bus/Cpu plumbing (item 1)</do>
    <test>cycle_counts_all_* and the gate; the clock's own unit tests go with it</test>
    <done>gate green; cycle_clock.rs and interconnect/cycle.rs removed</done>
  </task>
  <task id="5" model="sonnet" deps="4">
    <do>bump STATE_VERSION to 36, add the v35 fixtures, update the version table in docs/ui-state/save-states-and-link.md</do>
    <test>savestate_migration: fixtures_cover_every_older_version and every_fixture_restores_its_recorded_machine_and_runs_on</test>
    <done>both pass with v35 fixtures present</done>
  </task>
  <task id="6" model="sonnet" deps="none">
    <do>delete mode_timeline.rs with its tests, the unreachable window arm, and the Ppu::ly line-153 writes (the early load is proven inert; this task's gate run proves the wrap write)</do>
    <test>the mod_tests/stat.rs cases that compared against ModeTimeline are re-anchored on tests/line_clock.rs rungs or deleted with the row that already covers them named</test>
    <done>gate green</done>
  </task>
  <task id="7" model="haiku" deps="none">
    <do>delete docs/sameboy-port/tools; fix links to it</do>
    <test>grep for sameboy-port/tools in the repo returns nothing; doc_symbols passes</test>
    <done>links clean</done>
    <why>mechanical</why>
  </task>
  <task id="8" model="sonnet" deps="5,6">
    <do>refresh the stale comments the inventory listed, grepping every symbol each one names</do>
    <test>every identifier a touched comment names is found by grep; cargo test -p slopgb-core --test doc_symbols passes</test>
    <done>no touched comment names a missing symbol or an upstream identifier</done>
  </task>
</plan>
```

8 steps: 3 opus, 4 sonnet, 1 haiku. Critical path 1 → 2 → 3 → 4 → 5 → 8.

## Risks and size

- A "never read" claim that is wrong shows as a census or golden change; each
  commit is gated, so it is found at once and that item moves to a later plan.
- Size: **M**. About 700 lines of code and 600 of tests removed.
