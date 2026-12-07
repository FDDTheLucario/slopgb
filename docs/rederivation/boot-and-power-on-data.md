# Post-boot state and power-on data: provenance plan

Inventory at `433a06a0`. Blocks the relicense: **a decision, not a rewrite**.
No gambatte *code* is ported here. What comes from gambatte's repository is
measurement data (hardware memory captures) and one quoted expression. Shared
rules: [README](README.md).

Paths are under `crates/slopgb-core/`.

## What comes from gambatte's repository

| Item | Where | Origin | What is in our tree |
|---|---|---|---|
| DMG WRAM stripes and weak-cell rate | `src/ram_init.rs:177-178, 276-297` | `test/hwtests/wram_dumper_dmg08.bin`, a raw capture from a DMG-CPU-08 | two statistics and a stripe rule |
| CGB WRAM stripes, fall and rise rates | `src/ram_init.rs:179-181, 299-311` | `test/hwtests/wram_dumper_cgb.bin`, a raw capture | statistics |
| CGB HRAM parity bias | `src/ram_init.rs:186-188, 259-263` | `test/hwtests/fexx_ffxx_dumper_cgb.bin` (named only in `src/lib_tests/ram.rs:270`) | two densities |
| AGB WRAM density by address bit 7 | `src/ram_init.rs:182-185, 313-321` | `libgambatte/src/mem_dumps.h` `setInitialAgbWram`: a capture that exists **only inside a GPL-2.0-only source file** | two densities |
| CGB OBJ palette RAM density by address bit 1 | `src/ram_init.rs:189-192, 264-271` | `libgambatte/src/initstate.cpp` `cgbObjpDump`: likewise only inside source | two densities |
| DMG OAM after boot, 160 literal bytes | `tests/gbtr/power_on.rs:13-24` | `test/hwtests/fexx_ffxx_dumper_dmg08.bin` | the bytes |
| Expected boot residue bytes | `src/lib_tests/boot.rs:38-93` | the hwtests captures and `mem_dumps.h` | bytes also produced by running the boot ROMs |
| The reference unit's OBJ palette RAM, 64 literal bytes | `tests/gbtr/gambatte.rs:392-397` | `initstate.cpp` `cgbObjpDump` | handled in [gambatte-suite-harness.md](gambatte-suite-harness.md) |
| CGB/AGB hand-off dot (the two constants, removed in the preparation commit) | `src/model.rs:233-240, 360, 376` | `initstate.cpp`, expression quoted | two constants and the quotation (removed: `Model::cgb_lcd_phase_dots` is a `todo!` entry point) |
| "gambatte models the same bytes" | `src/interconnect/boot.rs:190-191, 197`; `src/interconnect/boot/residue.rs:7-9` | cross-check mentions | comments |

Not from an emulator, recorded for completeness: the CGB compatibility
palette tables in `src/interconnect/boot/palettes.rs:12-88, 129-146` are
Nintendo's `cgb_boot.bin` tables in the ROM's own byte layout, and eight
bytes at `src/interconnect/boot.rs:227-231` are the DMG boot ROM's ® tile.
`boot/cgb_palettes.inc` holds the same mapping re-encoded from black-box
observation (`examples/cgb_palette_extract.rs`).

One evidence problem found on the way: `src/interconnect/boot.rs:200-206`
leaves the DMG logo tile-map rows out of post-boot VRAM because the gambatte
suite's reference PNGs show a cleared map, and those PNGs are emulator
frames, not hardware photos. The rows judged by them are part of the 7199,
so the behaviour stays; the README lists it as open evidence.

## The decision for the user

The power-on RAM model is derived, by this project's own method
(`docs/hardware-state/power-on-ram.md`: bit-level analysis of published
captures, cross-checked against the boot ROMs run here and a second unit's
images). The captures are measurements of hardware. Three of them are
standalone `.bin` files that happen to sit in gambatte's test tree; two exist
only as arrays inside GPL-2.0-only source files. Whether statistics (or raw
bytes) of a hardware measurement carry the licence of the file that published
them is a legal question this plan does not answer. The options:

1. **Treat them as measurements** (facts). Nothing changes in the model; the
   comments cite the capture, the unit and the date instead of the source
   file. This keeps the golden byte-identical.
2. **Re-source the two source-embedded captures.** An AGB WRAM capture and a
   CPU CGB C OBJ-palette capture taken independently (the dumper ROMs'
   sources are in `test/hwtests/`; rebuilding them or writing equivalents is
   a day's work, running them needs the hardware). The statistics are then
   recomputed. They will differ unit to unit, so the golden's AGB and
   OBJ-palette lines change: an explained recapture, and the only case in
   these plans where the golden moves.
3. **Until a capture exists**, replace those two models with unbiased noise.
   This changes the golden the same way and is strictly less evidence, so it
   is not recommended.

The plan below implements option 1 and prepares option 2.

## Acceptance

The [gate](README.md#acceptance-gate), with the golden untouched under
option 1. `golden_fingerprint_is_independent_of_prior_ram_init`,
`golden_machine_applies_the_pinned_power_on_ram` and the seed sweep
(`golden_seed_sweep`, run with `--ignored`) keep passing.

## Clean-room procedure

Allowed: the capture files as data, the dumper ROM sources, the official
boot ROMs run as black boxes (`examples/probe_handoff.rs`,
`examples/cgb_palette_extract.rs`), Pan Docs `Power_Up_Sequence.md`.
Forbidden: `libgambatte/src/initstate.cpp` and `mem_dumps.h` as *sources of
logic*; reading the two arrays as data is what option 1 or 2 decides.

## Evidence map

| Value | Independent evidence | Status |
|---|---|---|
| CGB/AGB hand-off LCD position | `gambatte/display_startstate` (14 rows, `cgb04c`); the real boot ROM run to its hand-off (`tests/bootrom.rs`, `examples/probe_handoff.rs`); an AGS read (`docs/hardware-state/ppu-timing.md`, "Post-boot LCD phase") | pinned without the quoted expression |
| DMG/CGB WRAM, CGB HRAM structure | the three `.bin` captures; a second CGB unit's published bitmap; the boot ROMs' own writes | measured |
| AGB WRAM | one capture, inside `mem_dumps.h`; two other units look different | one unit, per-unit by nature |
| OBJ palette RAM | one capture, inside `initstate.cpp`; a second capture confirms byte 1 only | one unit |
| DMG OAM after boot | one capture | one unit |
| Compatibility palettes | Nintendo's boot ROM observed as a black box (already done for `boot/cgb_palettes.inc`) | pinned by observation |

## Design and migration

- `model.rs`: state the hand-off dot from the `display_startstate` rungs and
  the boot-ROM measurement; delete the quotation.
- `ram_init.rs`, `boot.rs`, `residue.rs`, the tests: cite each capture as a
  measurement (file hash, unit, who read it) under option 1; no upstream
  identifier remains in the text.
- A small example (working name power-on-stats) recomputes every statistic in
  `ram_init.rs` from a capture file given on the command line, so the
  numbers are reproducible from data and can be recomputed from a new
  capture under option 2.
- Optional, independent of the licence: generate the core's compatibility
  palette tables from the black-box extraction instead of the ROM-layout
  transcription, behind a test that both give the same palette for all 256
  checksums and the fourth-letter rules.

No save-state impact.

## Tasks

```xml
<plan goal="post-boot and power-on data cited as measurements, reproducible from the captures">
  <task id="1" model="opus" deps="none">
    <do>add the power_on_stats example that recomputes each ram_init statistic from a capture file</do>
    <test>ram_init_statistics_match_the_captures (ignored unless SLOPGB_CAPTURES names the directory holding the files): every constant equals the recomputed value</test>
    <done>all five memories reproduce from data</done>
  </task>
  <task id="2" model="opus" deps="none">
    <do>re-anchor the CGB/AGB hand-off dot on display_startstate rungs and the boot-ROM measurement; remove the quoted expression</do>
    <test>cgb_cart_handoff_is_line_144_dot_164: derived from the rungs in an evidence table, AGB four dots later</test>
    <done>model_tests and tests/bootrom.rs pass; no initstate reference in src/</done>
  </task>
  <task id="3" model="sonnet" deps="1">
    <do>rewrite the provenance comments in ram_init.rs, boot.rs, residue.rs, lib_tests and tests/gbtr/power_on.rs as measurement citations; update docs/hardware-state/power-on-ram.md's source table wording</do>
    <test>the provenance check finds no gambatte source-file name in these files</test>
    <done>gate green, golden untouched</done>
  </task>
  <task id="4" model="opus" deps="none">
    <do>optional: generate the compatibility palette tables from the black-box extraction</do>
    <test>palette_choice_matches_for_every_header: all 256 checksums and the disambiguation letters give today's palettes</test>
    <done>tests/bootrom.rs palette comparison still passes where the ROM is present</done>
  </task>
  <task id="5" model="sonnet" deps="none">
    <do>option 2 preparation: build instructions for the WRAM and OBJ-palette dumper ROMs and a capture checklist (unit, revision, power-cycle count)</do>
    <test>the dumper ROMs run in the emulator and write the expected regions to cart RAM</test>
    <done>checklist committed under roms/ with the ROM sources</done>
  </task>
</plan>
```

5 steps: 3 opus, 2 sonnet; no fable. Tasks are independent except 3 after 1.

## Risks and size

- Option 2 moves the golden; that is intended and bounded to the AGB and
  OBJ-palette lines. It needs hardware nobody has scheduled.
- Size: **S**.
