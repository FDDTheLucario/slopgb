# STAT interrupt engine save-state fixtures

States saved by old builds at moments where the STAT engine's fields of their
streams are not at their resting values, with what the same old build does
after loading each one. The layouts these fields sit in, and what the v42
reader sets from each, are in `docs/rederivation/stat-irq.md` § Frozen
save-state layouts (old versions). The fixtures one directory up are taken
mid-mode-3 with no FF41 write on its way and the LCD on, so they do not test
them.

## Files

- `<build>-<scenario>.slz`: the state, packed as `../mkstate.rs` packs (the
  migration test's `unpack` reverses it). `<build>` is the label of the build
  that saved it (`regen.sh` maps it to its commit; `v37` is `c7b54de9`).
- `<build>-<scenario>.txt`: what the old build recorded.
- `fixture.rs`: the scenarios (ROM, model, builds, continuation length) and
  [`continuation`]. A loader test `include!`s it.
- `mkstate.rs`, `search.rs`, `regen.sh`: the generator (`mkstate.rs` and
  `regen.sh` are shared with the interrupts plan's fixtures; here a field's
  offset may be negative, span A sitting before the palette anchor).

## Recipe

```sh
WORK=/tmp/scen crates/slopgb-core/tests/savestate_fixtures/stat/regen.sh            # every build
WORK=/tmp/scen crates/slopgb-core/tests/savestate_fixtures/stat/regen.sh v30 ff41_pending
```

For each build a scenario lists, `regen.sh` extracts that commit's core into
`WORK/<build>`, builds the three generator files there as an example and runs
it. The generator steps the scenario's ROM from power-on and, past a warm-up,
looks at each step boundary's stream for the fields the scenario wants
(`search.rs`, by the layouts of the plan doc). It finds span A by walking
back from the CGB palette RAM, which the ROMs fill with a signature (SCY to
OCPS are the 14 bytes before it), and span B and the comparator byte from
the end of OAM, also signed. A candidate whose fields must matter is kept
only when zeroing one of them in the stream changes what this same build
does in the 2000 steps after loading it.

## The summary

- `scenario`, `model`, `build`, `version`, `steps` (from power-on to the
  save point).
- `regs`, `ime`, `ds`; `io_ff00` (`debug_read` of FF00-FF7F, two hex digits
  each) and `ie`: the machine as saved.
- `ic_at` / `ic_bytes`, `ppu_at` / `ppu_bytes`, `pal_at`: the stream offsets
  of the anchors (just past HRAM, just past OAM, the BG palette RAM) and the
  64 bytes after the first two, to decode by hand against the doc.
- `field <meaning>: <anchor><offset> = <hex> sensitive=<yes|no>`: the field
  the fixture pins and whether zeroing it changes the old build's
  continuation.
- `cont_steps` and the continuation lines (`steps8`, `steps64`, `steps512`,
  `end<N>`, `end<N>.frame`): [`continuation`] run by the old build on a fresh
  machine that loaded the `.slz`. `live=same` says the machine that saved it
  ran the same; otherwise `live.*` lines give what it ran (the stream lacks
  something that machine held).

## What a loader test checks

For each `.txt`: take the scenario named in it from `scenarios()`, build
`GameBoy::new(model, rom)`, `load_state` the unpacked `.slz`, then

1. the load succeeds and `GameBoy::state_migrated_from` returns `version`;
2. `debug_read` of FF40, FF42, FF43, FF45, FF47-FF4B and FFFF equals the
   `io_ff00` / `ie` bytes (a misread span A shifts SCY onwards), and FF41
   bits 2-6 equal them (bit 2 is the LYC register: the `lcdoff_*` fixtures
   pin it with the LCD off);
3. `continuation(&mut gb, cont_steps)` equals the continuation lines.

Check 3 needs the current engine to do on the scenario what the old one
did: run the scenario natively first (power-on, `steps` steps, then
`continuation`); where that already differs, check 3 is reported, not
asserted.

## Fixtures

The scenarios (ROMs in `fixture.rs`):

- `ff41_pending` (CGB): saved right after an FF41 write of $08 (the mode-0
  enable) with the LCD on, the write still on its way (span A's option
  present: 5 more bytes in v2-v35); a mode-0 rise follows inside the 120
  M-cycles before the next FF41 write, so losing the write loses an IF.
  Not found in `v04` (2 000 000 steps): v2-v5 stage it only under a clock
  flag that is off by default. From v26 the old build's own reload differs
  from the machine that saved it (`live.*`): the CGB FF41 write's run-ahead
  dot is not in those streams.
- `lcdoff_match`, `lcdoff_nomatch` (DMG and `_cgb`): LYC 144 or $45, the
  LCD turned off on line 144, then a loop toggling the LYC source and
  logging FF41 and IF with the LCD off: saved with the comparator stopped on
  a match or not. The fresh machine's comparator is set on DMG and clear on
  CGB, so `lcdoff_nomatch` catches a dropped latch on DMG and
  `lcdoff_match_cgb` on CGB.
- `hblank_ds` (CGB, double speed): FF41 = $08 alone, mode-0 interrupts wake a
  HALT loop; saved halted on dot 0 of line 1, IF clear. The stored line level
  is 0 (the earlier engine had switched to the OAM source) while the mode-0
  source still holds until the dot's end. In single speed the halted
  M-cycles never end on dot 0 or 1 (none found in v35-v37 on DMG or CGB,
  the LCD enabled in single speed or after a round trip through double
  speed), so double speed carries this case.

| Fixture | Model | Version | Field (stream offset = value) | `live` | Branch reader (2026-12-08) |
|---|---|---|---|---|---|
| `v18-ff41_pending` | cgb | v18 | write on its way pal-29 = 08 08 (pins) | same | load error (RomMismatch) |
| `v27-ff41_pending` | cgb | v27 | write on its way pal-29 = 08 08 (pins) | differs | load error (RomMismatch) |
| `v30-ff41_pending` | cgb | v30 | write on its way pal-29 = 08 08 (pins) | differs | load error (Truncated) |
| `v35-ff41_pending` | cgb | v35 | write on its way pal-29 = 08 08 (pins) | differs | load error (Truncated) |
| `v36-ff41_pending` | cgb | v36 | write on its way pal-17 = 08 (pins) | differs | matches |
| `v37-ff41_pending` | cgb | v37 | write on its way pal-17 = 08 (pins) | differs | matches |
| `v27-lcdoff_match` | dmg | v27 | comparator ppu+14 = 01 (pins) | same | matches |
| `v27-lcdoff_match_cgb` | cgb | v27 | comparator ppu+14 = 01 (pins) | same | matches |
| `v27-lcdoff_nomatch` | dmg | v27 | comparator ppu+14 = 00 | same | matches |
| `v27-lcdoff_nomatch_cgb` | cgb | v27 | comparator ppu+14 = 00 | same | matches |
| `v30-lcdoff_match` | dmg | v30 | level ppu+33 = 00, latch ppu+34 = 01 (pins) | same | matches |
| `v30-lcdoff_match_cgb` | cgb | v30 | level ppu+33 = 00, latch ppu+34 = 01 (pins) | same | continuation differs |
| `v30-lcdoff_nomatch` | dmg | v30 | level ppu+33 = 00, latch ppu+34 = 00 | same | continuation differs |
| `v30-lcdoff_nomatch_cgb` | cgb | v30 | level ppu+33 = 00, latch ppu+34 = 00 | same | matches |
| `v35-lcdoff_match` | dmg | v35 | level ppu+33 = 00, latch ppu+34 = 01 (pins) | same | matches |
| `v35-lcdoff_match_cgb` | cgb | v35 | level ppu+33 = 00, latch ppu+34 = 01 (pins) | same | continuation differs |
| `v35-lcdoff_nomatch` | dmg | v35 | level ppu+33 = 00, latch ppu+34 = 00 | same | continuation differs |
| `v35-lcdoff_nomatch_cgb` | cgb | v35 | level ppu+33 = 00, latch ppu+34 = 00 | same | matches |
| `v36-lcdoff_match` | dmg | v36 | level ppu+18 = 00, latch ppu+19 = 01 (pins) | same | matches |
| `v36-lcdoff_match_cgb` | cgb | v36 | level ppu+18 = 00, latch ppu+19 = 01 (pins) | same | matches |
| `v36-lcdoff_nomatch` | dmg | v36 | level ppu+18 = 00, latch ppu+19 = 00 | same | matches |
| `v36-lcdoff_nomatch_cgb` | cgb | v36 | level ppu+18 = 00, latch ppu+19 = 00 | same | matches |
| `v37-lcdoff_match` | dmg | v37 | level ppu+18 = 00, latch ppu+19 = 01 (pins) | same | matches |
| `v37-lcdoff_match_cgb` | cgb | v37 | level ppu+18 = 00, latch ppu+19 = 01 (pins) | same | matches |
| `v37-lcdoff_nomatch` | dmg | v37 | level ppu+18 = 00, latch ppu+19 = 00 | same | matches |
| `v37-lcdoff_nomatch_cgb` | cgb | v37 | level ppu+18 = 00, latch ppu+19 = 00 | same | matches |
| `v35-hblank_ds` | cgb | v35 | level ppu+33 = 00 | same | matches |
| `v36-hblank_ds` | cgb | v36 | level ppu+18 = 00 | same | continuation differs |
| `v37-hblank_ds` | cgb | v37 | level ppu+18 = 00 | same | continuation differs |

"Branch reader": the reader on `rederive-prep/stat-irq` at `100c697c`
loading the fixture (checks 1 and 3). Its native run matches the fixture's
lines for every scenario but `ff41_pending`: there from the first steps for
`v18` (the earlier line clock), and only on the `end50000` line for v27-v37
(the engines part later in that loop). Every failure above is the reader's.
