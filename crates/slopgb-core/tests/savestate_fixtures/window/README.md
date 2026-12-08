# Window save-state fixtures

States saved by old builds at moments where the window bytes of their
streams matter, with what the same old build does after loading each one.
The layouts these bytes sit in, and what a v38 reader sets from each, are in
`docs/rederivation/ppu-window.md` § Frozen save-state layouts (old versions).
The fixtures one directory up are all taken before their frame's window
starts (line 60, WY 80), so none of these bytes is set in them.

## Files

- `<build>-<scenario>.slz`: the state, packed as `../mkstate.rs` packs (the
  migration test's `unpack` reverses it). `<build>` is the label of the build
  that saved it (`regen.sh` maps it to its commit; `v37` is `c7b54de9`).
- `<build>-<scenario>.txt`: what the old build recorded.
- `fixture.rs`: the scenarios (ROM, model, builds, continuation length) and
  [`continuation`]. A loader test `include!`s it.
- `mkstate.rs`, `search.rs`, `regen.sh`: the generator (`mkstate.rs` and
  `regen.sh` are shared, unchanged, with the interrupt plan's fixtures).

## Recipe

```sh
WORK=/tmp/scen crates/slopgb-core/tests/savestate_fixtures/window/regen.sh            # every build
WORK=/tmp/scen crates/slopgb-core/tests/savestate_fixtures/window/regen.sh v30 wx166_mode2
```

For each build a scenario lists, `regen.sh` extracts that commit's core into
`WORK/<build>`, builds the three generator files there as an example and runs
it. The generator steps the ROM from power-on and, past a warm-up, looks at
each step boundary on lines 130-143 (or right after the lag ROM's WY write)
for the window bytes the scenario wants (`search.rs`: it finds the PPU
block's render-register copy, which the ROMs sign with SCY $13, SCX 5 and
OBP1 $1B, takes the head and tail before it and walks the render block after
it, refusing a walk that does not end at the frame buffer). A candidate is
kept only when zeroing one of its fields in the stream changes what this same
build does in the 2000 steps after loading it; the saves sit late in the
frame so the frame they are in completes inside those steps.

## The summary

- `scenario`, `model`, `build`, `version`, `steps` (from power-on to the
  save point).
- `regs`, `ime`, `ds`; `io_ff00` (`debug_read` of FF00-FF7F, two hex digits
  each) and `ie`: the machine as saved.
- `ic_at` / `ic_bytes`, `ppu_at` / `ppu_bytes`: the stream offsets of the
  anchors (just past HRAM, just past OAM) and the 64 bytes after each.
- `field <meaning>: ppu+<offset> = <hex> sensitive=<yes|no>`: a window byte
  (offset counted from the end of OAM) and whether zeroing it changes the old
  build's continuation.
- `cont_steps` and the continuation lines (`steps8`, `steps64`, `steps512`,
  `frame1@<step>` / `frame2@<step>`: the picture at each of the first two
  frame ends after the load and the step it ended on, `end<N>`,
  `end<N>.frame`): [`continuation`] run by the old build on a fresh machine
  that loaded the `.slz`. `live=same`: the machine that saved it ran the same.

## Scenarios

| Scenario | Model | Save point | Pins |
|---|---|---|---|
| `wy_latched` | DMG, CGB (`_cgb`) | lines 130-143 outside mode 3, the frame's WY latch set, row counter past 0 (window from line $10 at WX $30) | the latch and the row: zeroing the latch drops the window for the rest of the frame, zeroing the row redraws rows from 0 |
| `win_mode3` | DMG, CGB (`_cgb`) | mode 3 after the window started on the line (fetch and line-activation flags set) | the in-window mode-3 state (fetch flag, line activation), the latch and the row |
| `wx166_hblank` | DMG | WX 166: the HBlank after the match, the carried request and the line-activation flag set | the carried request (the next line starts in the window) |
| `wx166_mode2` | DMG | WX 166: mode 2 of the next line, the request still carried | the carried request |
| `wy_lag_cgb` | CGB | right after a WY write, still on its way to the compare (lag byte bit 7) | the WY write's lag: zeroing it, the write never reaches the compare |

Builds: `v01`, `v13`, `v15`, `v24`, `v27`, `v30`, `v35`, `v36`, `v37` (one per
layout: v1, v2-v13, v14-v15, v16-v24, v25-v35 with the dot cleared at the line
start, v36-v37); `wy_lag_cgb` only from `v27` (the lag byte's CGB meaning
starts late in v25).

## What a loader test checks

For each `.txt`: take the scenario named in it from `scenarios()`, build
`GameBoy::new(model, rom)`, `load_state` the unpacked `.slz`, then

1. the load succeeds and `GameBoy::state_migrated_from` returns `version`;
2. `debug_read` of FF40, FF42, FF43, FF45, FF47-FF4B and FFFF equals the
   `io_ff00` / `ie` bytes (for `wy_lag_cgb` FF4A reads the old WY until the
   lag ends, as recorded);
3. `continuation(&mut gb, cont_steps)` equals the continuation lines.

Check 3 also needs the current engine to do on the scenario what the old one
did: run it natively first (power-on, `steps` steps, then `continuation`);
where that already differs from the recorded lines, check 3 is reported, not
asserted.

## Fixtures

Every `.txt` names its fields; all of them are `sensitive=yes` except the
line-activation flag (whose effect needs more than the 2000-step check).
59 fixtures:

| Builds | `wy_latched{,_cgb}` | `win_mode3{,_cgb}` | `wx166_hblank`, `wx166_mode2` | `wy_lag_cgb` |
|---|---|---|---|---|
| v01, v13, v15, v24 | latch 01, row 71 | fetch flag 01, latch 01, row 72 | carried request 01 | — |
| v27, v30, v35, v36, v37 | latch 01, row 71 | fetch flag 01, latch 01, row 72 | carried request 01 | lag `85` (bit 7, 5 half-dots) |

Against the ppu-window branch's reader (2026-12-08): the native run agrees
with every v27-v37 fixture, and loading fails each one except v36-v37's
`wy_latched*`; with the conversions of the doc's v38 column (checked in a
scratch copy of that reader) every v26-v37 `wy_latched*`, `wx166_*` and
`wy_lag_cgb` passes, the `win_mode3*` ones still fail on the in-window line.
For v01-v24 the native run already differs on most scenarios (an engine
difference, not a reader check).
