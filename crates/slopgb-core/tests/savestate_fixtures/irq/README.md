# Interrupt / HALT / STOP save-state fixtures

States saved by old builds at moments where the interrupt, HALT and STOP
fields of their streams are not zero, with what the same old build does after
loading each one. The layouts these fields sit in, and what a v40 reader sets
from each, are in `docs/rederivation/interrupts-halt-stop.md` § Frozen
save-state layouts (old versions). The fixtures one directory up are all
taken where these fields are zero, so they do not test them.

## Files

- `<build>-<scenario>.slz`: the state, packed as `../mkstate.rs` packs (the
  migration test's `unpack` reverses it). `<build>` is the label of the build
  that saved it (`regen.sh` maps it to its commit; `v37` is `c7b54de9`).
- `<build>-<scenario>.txt`: what the old build recorded.
- `fixture.rs`: the scenarios (ROM, model, builds, continuation length) and
  [`continuation`]. A loader test `include!`s it.
- `mkstate.rs`, `search.rs`, `regen.sh`: the generator.

## Recipe

```sh
WORK=/tmp/scen crates/slopgb-core/tests/savestate_fixtures/irq/regen.sh            # every build
WORK=/tmp/scen crates/slopgb-core/tests/savestate_fixtures/irq/regen.sh v30 stop_div
```

For each build a scenario lists, `regen.sh` extracts that commit's core into
`WORK/<build>`, builds the three generator files there as an example and runs
it. The generator steps the scenario's ROM from power-on and, past a warm-up,
looks at each step boundary's stream for the fields the scenario wants
non-zero (`search.rs`, by the layouts of the plan doc; it finds the
interconnect block just past HRAM and the PPU block just past OAM, both of
which the ROMs fill with a signature). A candidate is kept only when zeroing
one of its fields in the stream changes what this same build does in the
2000 steps after loading it; layout-only scenarios take the first candidate.
The ROM loops vary the instants (a 1-64 NOP sled per iteration), so every
alignment comes round.

## The summary

- `scenario`, `model`, `build`, `version`, `steps` (from power-on to the
  save point).
- `regs`, `ime`, `ds`; `io_ff00` (`debug_read` of FF00-FF7F, two hex digits
  each) and `ie`: the machine as saved.
- `ic_at` / `ic_bytes`, `ppu_at` / `ppu_bytes`: the stream offsets of the
  anchors and the 64 bytes after each, to decode by hand against the doc.
- `field <meaning>: <ic|ppu>+<offset> = <hex> sensitive=<yes|no>`: the field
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
2. `debug_read` of FF05-FF07, FF0F, FF40, FF42, FF43, FF45, FF47-FF4B and
   FFFF equals the `io_ff00` / `ie` bytes (plain storage: a misread span
   shows here first);
3. `continuation(&mut gb, cont_steps)` equals the continuation lines.

Check 3 also needs the current engine to do on the scenario what the old one
did. Run the scenario natively (power-on, `steps` steps, then
`continuation`): the table's `native` column says whether that run gives the
fixture's lines. Where it `differs` the engines differ on that scenario, and
check 3 is reported, not asserted. A `sensitive=yes` fixture that fails
check 3 while its native run matches points at that field's conversion.
`irq_block_fixtures_restore_and_agree_per_save_point`
(`tests/savestate_migration.rs`) applies the three checks to every fixture
and reads the column; re-measure the column when the engine changes what a
scenario does (the `pause_gate` native runs take 15-70 s each in a debug
build). Measured 2026-12-08: where the native run differs, the loaded run
still matches for `v18-halt_gate` and `v24-halt_gate`; the `pause_gate` and
`hdma_gate` loads differ since the HBlank-DMA gate byte is dropped
(docs/rederivation/vram-dma.md §De-bias 6).

## Fixtures

The scenarios (ROMs in `fixture.rs`):

- `halt_gate` (DMG): mode-0 STAT interrupts wake a HALT loop while the timer
  and VBlank raise IF bits IE does not enable. From v26: saved right after
  the core clock gated at the end of `P`, the IF snapshot `0x80 | IF` set,
  where a first-half rise in `P+1` would wake the CPU without it. Before v26:
  a halted DMG on line 0 with the PPU's LY = LYC byte set (layout only).
- `hdma_gate` (CGB, IME = 0): HALT with the STAT flag pending never holds;
  saved with the HBlank-DMA gate at 1 where the next M-cycle starts an
  HBlank and an HBlank DMA is armed. The current engine has no such gate
  (docs/rederivation/vram-dma.md §De-bias 6): it takes that HBlank's block,
  natively and after a load, so the old continuation is not reproduced.
- `pause_gate` (CGB): back-to-back speed switches with an HBlank DMA armed;
  saved right after a pause with the gate at 1, an HBlank starting in the
  next M-cycle.
- `stop_div` (CGB): `ei ; stop` with the timer flag pending: saved with the
  divider clear still 2 M-cycles away.
- `lcdoff_realign` (CGB): double speed, the LCD turned off with the half-dot
  count at 4; the next switch leaves double speed with the LCD off and moves
  the CPU 6 half-dots instead of 2.
- `edges` (CGB): saved on the M-cycle of a mode-3 end, the palette-unblock
  instant present (the span one byte longer), objects on, an HBlank DMA
  armed (layout only).
- `ff0f_write`, `ff0f_write_cgb`: saved right after an IF write (on CGB
  also FF41 writes in the loop). The old builds repay the write's run-ahead
  dot inside the step (`live=same`), so no older stream holds one: a v40
  reader leaves its run-ahead steps at 0 (layout only).

| Fixture | Model | Version | Field it pins (value, stream offset) | `live` | native |
|---|---|---|---|---|---|
| `v01-edges` | cgb | v1 | (layout only) | same | matches |
| `v01-halt_gate` | dmg | v1 | (layout only) | same | differs |
| `v04-edges` | cgb | v4 | (layout only) | same | matches |
| `v04-halt_gate` | dmg | v4 | (layout only) | same | differs |
| `v18-edges` | cgb | v18 | (layout only) | same | matches |
| `v18-halt_gate` | dmg | v18 | (layout only) | same | differs |
| `v18-lcdoff_realign` | cgb | v18 | LCD half-dot count 04 at ppu+9 (pins) | same | differs |
| `v24-edges` | cgb | v24 | (layout only) | same | matches |
| `v24-halt_gate` | dmg | v24 | (layout only) | same | differs |
| `v27-halt_gate` | dmg | v27 | halt-entry IF snapshot 85 at ic+3 (pins) | same | matches |
| `v27-hdma_gate` | cgb | v27 | HBlank-DMA gate countdown 01 at ic+33 (dropped on load) | same | differs |
| `v27-lcdoff_realign` | cgb | v27 | LCD half-dot count 04 at ppu+9 (pins) | same | matches |
| `v27-pause_gate` | cgb | v27 | HBlank-DMA gate countdown 01 at ic+33 (dropped on load) | same | differs |
| `v28-stop_div` | cgb | v28 | pending divider clear 02 at ic+34 (pins) | same | matches |
| `v30-ff0f_write` | dmg | v30 | (layout only) | same | matches |
| `v30-ff0f_write_cgb` | cgb | v30 | (layout only) | same | matches |
| `v30-halt_gate` | dmg | v30 | halt-entry IF snapshot 85 at ic+12 (pins) | same | matches |
| `v30-hdma_gate` | cgb | v30 | HBlank-DMA gate countdown 01 at ic+42 (dropped on load) | same | differs |
| `v30-lcdoff_realign` | cgb | v30 | LCD half-dot count 04 at ppu+9 (pins) | same | matches |
| `v30-pause_gate` | cgb | v30 | HBlank-DMA gate countdown 01 at ic+42 (dropped on load) | same | differs |
| `v30-stop_div` | cgb | v30 | pending divider clear 02 at ic+43 (pins) | same | matches |
| `v35-edges` | cgb | v35 | (layout only) | same | matches |
| `v35-halt_gate` | dmg | v35 | halt-entry IF snapshot 85 at ic+12 (pins) | same | matches |
| `v35-hdma_gate` | cgb | v35 | HBlank-DMA gate countdown 01 at ic+42 (dropped on load) | same | differs |
| `v35-lcdoff_realign` | cgb | v35 | LCD half-dot count 04 at ppu+9 (pins) | same | matches |
| `v35-pause_gate` | cgb | v35 | HBlank-DMA gate countdown 01 at ic+42 (dropped on load) | same | differs |
| `v35-stop_div` | cgb | v35 | pending divider clear 02 at ic+43 (pins) | same | matches |
| `v36-halt_gate` | dmg | v36 | halt-entry IF snapshot 85 at ic+12 (pins) | same | matches |
| `v36-lcdoff_realign` | cgb | v36 | LCD half-dot count 04 at ppu+7 (pins) | same | matches |
| `v37-ff0f_write` | dmg | v37 | (layout only) | same | matches |
| `v37-ff0f_write_cgb` | cgb | v37 | (layout only) | same | matches |
| `v37-halt_gate` | dmg | v37 | halt-entry IF snapshot 85 at ic+12 (pins) | same | matches |
| `v37-hdma_gate` | cgb | v37 | HBlank-DMA gate countdown 01 at ic+13 (dropped on load) | same | differs |
| `v37-lcdoff_realign` | cgb | v37 | LCD half-dot count 04 at ppu+7 (pins) | same | matches |
| `v37-pause_gate` | cgb | v37 | HBlank-DMA gate countdown 01 at ic+13 (dropped on load) | same | differs |
| `v37-stop_div` | cgb | v37 | pending divider clear 02 at ic+14 (pins) | same | matches |
