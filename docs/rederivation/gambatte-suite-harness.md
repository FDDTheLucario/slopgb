# The gambatte suite harness: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (derived from gambatte
`test/testrunner.cpp` and `libgambatte/src/initstate.cpp`, GPL-2.0-only).
Shared rules: [README](README.md) (acceptance gate, clean-room procedure, the
oracle).

This is test code, not emulator code. It is in scope because it is source in
this repository carrying text and data taken from a GPL-2.0-only file, and
because 5259 of the 7199 census rows are judged by it: a harness that judges
differently changes the bar itself.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Hex digit glyph table `GLYPHS` | `crates/slopgb-core/tests/gbtr/gambatte.rs:211-235` (table at 218); a second copy in `examples/run_gambatte.rs:15-33` | `tileFromChar`'s `tiles` array, `testrunner.cpp` lines 65-220 ("transcribed from", line 215) | data transcription |
| Filename-tag selection (`decode_out`, `str_expectations`, `png_refs`, `plan_rom`) | `tests/gbtr/gambatte.rs:71-204` | `main` + `evaluateStrTestResults` ("mirrors", lines 72, 84, 100) | derived from source |
| Hex-screen comparison under the `0xF8F8F8` mask | `tests/gbtr/gambatte.rs:206-315` | `tilesAreEqual`, `frameBufferMatchesOut`, `runTestRom`'s colour lut | derived from source |
| CGB colour conversion `gambatte_rgb` | `tests/common/framecmp.rs:31-58`; copy in `examples/run_gambatte.rs:38` | named `gbcToRgb32`; the same formulae are printed in the bundle's gambatte `game-boy-test-roms-howto.md` | cross-check (an independent statement exists) |
| Run length "15 frames, then one more iteration" | `tests/gbtr/gambatte.rs:11-19, 66, 423-426`; `tests/gbtr/golden.rs` (16 frames) | the howto gives 15 frames; the extra frame is `runTestRom`'s loop bound | derived from source |
| Audio verdict "every raw sample equals the first" | `tests/gbtr/gambatte.rs:317-346` | the testrunner's `std::count` test, quoted in the function's doc | derived from source |
| `REFERENCE_OBJ_PALETTE_RAM`, 64 bytes | `tests/gbtr/gambatte.rs:385-420` | `cgbObjpDump`, `libgambatte/src/initstate.cpp` | data transcription |

Live: all of it, on every gambatte row. Liveness needs no probe.

## Behaviour to preserve

1. The planned case set: for every ROM in `gambatte/`, which models run and
   with which check (hex value, audio 0/1, reference PNG and which file,
   blank). 5259 cases today.
2. Each verdict procedure's result on any frame or audio buffer.
3. The machine each case runs on (the reference unit's OBJ palette install).
4. The run length, which the golden fingerprint shares.

## Acceptance

The [gate](README.md#acceptance-gate) in full. Specific to this plan:

- A **plan pin**, added before any rewrite: the sorted list of
  `key | check kind | expected value or PNG suffix` over the whole directory,
  hashed (FNV-1a, as the golden does) with per-kind counts, compared to a
  committed value. It must not move.
- A **judgement differential**: for every case, the old and the new verdict
  procedures are applied to the same captured frame and audio buffer (the old
  one through the [oracle](README.md#the-oracle) build) and must return the
  same pass/fail. Then repeated on 1000 corrupted frames per check kind
  (seeded pixel flips in the top tile row) so that the two procedures agree
  on failures too, not only on today's all-pass corpus.
- `golden_fingerprint` is untouched: the fingerprint depends on the run
  length and the machine built, both kept.

## Clean-room procedure

Allowed inputs: the bundle's gambatte `game-boy-test-roms-howto.md` (c-sp's own
description of the protocol), the ROM and PNG files and their names, the
hwtests assembly under `~/.cache/slopgb-test-rom-src/gambatte/test/hwtests/`
(what a ROM prints and how), black-box runs of the current harness.
Forbidden: `test/testrunner.cpp`, anything under `libgambatte/`, and the
text of today's `tests/gbtr/gambatte.rs` lines 71-346 and 385-420 (the
implementer's worktree has them removed; see the README).

The specification task writes the protocol down from the allowed inputs only.
Where the howto is silent and only the testrunner decides (the cases below),
the specification states the rule as a fact about the corpus, verified by the
plan pin, not as a quotation.

## Evidence map

| Behaviour | Evidence without the testrunner | Status |
|---|---|---|
| Digit shapes | Every one of the 3077 hex-result ROMs carries its digit tiles at ROM offset `$7A00`, 16 bytes per digit (two identical bit planes), copied to `$8000` by its print routine (the tile-copy loop in each `.asm`). For every digit a ROM's name expects, the tile bytes are identical across the corpus (measured 2026-12-07: one base offset, one tile per digit, 0 ROMs without a `0` tile). | pinned by the ROMs themselves |
| Where the value is printed | The print routine (`lprint_a`) writes the two nibbles to `$9800`/`$9801` and sets SCX to 0: tiles 0 and 1 of the top row. Values of other lengths (`_out<1 or 3+ digits>`) use their ROM's own print routine; task 2 reads each variant's assembly. | pinned (hwtests asm) |
| Colour of ink and paper | The routine sets BGP `$C0` (colour 3 dark, others white) and, on CGB, BG palette 0 to white ×3 then black. A DMG frame is `FF/00` grey; a CGB frame is colour (31,31,31) and (0,0,0). | pinned (hwtests asm) |
| The `0xF8F8F8` mask | Not needed as a rule: with the two colours above, comparing 5-bit channels is exact. The mask only matters for how PNG references encode white (248 vs 255), which is the howto's colour table. | derivable; the differential confirms no verdict depends on it |
| CGB colour formulae | Howto, "Screenshot Colors" (three formulae). | pinned (documentation) |
| DMG shades | Howto: `#000000 #555555 #AAAAAA #FFFFFF`. | pinned (documentation) |
| Tags `dmg08`, `cgb04c`, `_out<hex>`, `_outaudio0/1`, and "a png next to the rom" | Howto, sections "Game Boy Devices" and "Test Success/Failure". | pinned (documentation) |
| Precedence between tags (`dmg08_cgb04c_out` vs `dmg08_out … cgb04c_out`, a bare `_out` meaning CGB, the `x` prefix marking a side unverified) | The howto does not spell these out. They are properties of the file names: the specification enumerates the name shapes present in v7.0 and states which side each shape claims; the plan pin proves the enumeration reproduces today's case set. The reading of `x` as "unverified" has no statement outside the testrunner: it is recorded as the corpus convention it is (those sides have no reference to judge against). | **gap, closed by enumeration**: the name shapes, listed with counts by task 2 |
| Bare `<stem>.png` used by ROM extension | The bundle's convention (the howto: "a png … matching the respective test rom's file name"). Already the harness's own rule, not the testrunner's (which ignores bare PNGs). | clean |
| Run length | Howto: 15 frames. The 16th frame is evidence-free today. Close it by measurement: run the census at exactly 15 frames; the rows that fail there and pass at 16 are ROMs whose print lands in frame 16 (their `lprint_a` waits for line `$91`, disables the LCD, copies 256 bytes, re-enables it, so the first drawn frame is the next one). Record the count and three example rows with their T-cycle of the LCD re-enable from `probe_iotrace`. | **gap**, closed by task 3 |
| Audio verdict | Howto: "produce audio output or remain completely silent". "Silent" as "the raw stream never changes value within the judged frame" is this harness's reading; the ROM sources say which channel state each `outaudio0` row leaves (channel off, or DAC off). Keep the reading, state it as ours. | pinned by intent; the exact window (the last frame only) is the run-length item above |
| The reference unit's OBJ palette RAM | No hardware dump of it exists outside `initstate.cpp` (`cgb_objp_dumper.asm` is in hwtests, its output is not). What the references actually show is evidence: a PNG pixel that displays an OBJ colour the ROM never wrote gives that palette entry through the inverse of the howto formulae (`scx_during_m3_spx2*`: `#21926C` at x = 0 is OBJ palette 0 colour 2 = `$4261`). Entries no reference displays are unobservable and need no value. | **gap**: only bytes 4-5 are known to be displayed; task 5 enumerates which entries any PNG shows and installs only those |

## Design

One module per concern, each fed by data the suite itself carries:

- **Glyphs from the ROM.** One function reads a digit's 16 bytes at
  `$7A00 + 16·digit` and expands the two planes to an 8×8 ink mask. A ROM
  without the print routine's table has no hex check (none exists in v7.0).
  No table in the source tree.
- **Comparison in the machine's own colour space.** DMG: shade 0 vs shade 3.
  CGB: the 15-bit colour. The framebuffer's 8-bit channels are reduced with
  the lossless `>> 3` the existing `five_bit_recovery_is_lossless` test
  proves. PNG references keep the documented conversion, cited to the howto.
- **Case planning from an explicit grammar** of the name shapes, each with the
  number of ROMs it matches, so a new bundle version with a new shape fails
  the count instead of being silently mis-planned.
- **Reference-unit state from the references.** A small table of the OBJ
  palette entries that some reference PNG displays, each with the PNG and
  pixel it was read from; a test recomputes every entry from its PNG.

## Migration

1. Add the plan pin and the frame/audio capture used by the judgement
   differential (tests only).
2. Write the specification; implement the new module beside the old one
   and run both over the corpus in one agreement test (task 7), which
   exists only until step 3.
3. Switch `gambatte.rs` to the derived module, delete the transcribed table,
   the mirrored functions and the dump, and the copies in
   `examples/run_gambatte.rs`; delete the temporary agreement test.
4. Reword the module docs: cite the howto, the ROM font and the measurements.

No save-state impact. No emulator code changes.

## Tasks

```xml
<plan goal="gambatte suite harness judged from the howto, the ROMs and the reference PNGs alone">
  <task id="1" model="sonnet" deps="none">
    <do>add the plan pin: hash and per-kind counts of every planned (key, check, expectation) under gambatte/</do>
    <test>gambatte_plan_is_pinned: recompute the hash over the bundle and compare with the committed value (capture mode by env var, as golden.rs does)</test>
    <done>pin committed; changing one expectation in a scratch copy fails it</done>
  </task>
  <analysis id="2" model="opus" deps="1">
    <do>write the protocol specification from the howto, the file names, the hwtests print routines and ROM bytes only: name grammar with per-shape counts, print position, colours, glyph source</do>
    <done>specification section added to this file; every rule cites a howto section, an asm label or a measured count</done>
    <why>specification role: works from the allowed inputs only, never testrunner.cpp</why>
  </analysis>
  <task id="3" model="sonnet" deps="1">
    <do>measure the run length: census at 15 frames versus 16, with the LCD re-enable instant of three late-printing rows</do>
    <test>late_printing_rows_need_the_sixteenth_frame: the three named rows fail when judged after 15 frames and pass after 16</test>
    <done>the 16-frame rule cites its rows instead of the testrunner loop</done>
  </task>
  <task id="4" model="opus" deps="2">
    <do>implement glyph extraction from the ROM font and the hex check in machine colour space</do>
    <test>hex_glyphs_come_from_the_rom_font: a synthetic ROM with an altered digit tile at $7A00 is judged against its own tile; a frame drawn with the standard tile then fails</test>
    <done>test passes; no glyph constant in the module</done>
    <why>clean-room implementation from the specification</why>
  </task>
  <task id="5" model="opus" deps="2">
    <do>enumerate the OBJ palette entries any reference PNG displays unwritten, and derive each value from its pixel</do>
    <test>reference_obj_palette_entries_match_their_pngs: each table entry equals the inverse conversion of the cited PNG pixel</test>
    <done>table holds only displayed entries; rows depending on them listed</done>
    <why>derivation from the reference images; replaces a dump known only from gambatte source</why>
  </task>
  <task id="6" model="opus" deps="2">
    <do>implement case planning from the name grammar</do>
    <test>each name shape in the specification has a unit test with its expected (dmg, cgb) checks and the count of ROMs it matches in v7.0</test>
    <done>gambatte_plan_is_pinned passes on the derived planner</done>
    <why>clean-room implementation from the specification</why>
  </task>
  <task id="7" model="sonnet" deps="4,5,6">
    <do>run old and derived harness side by side over the corpus and over corrupted frames</do>
    <test>old_and_derived_harness_agree: same verdict for all 5259 cases and for 1000 seeded corruptions per check kind</test>
    <done>zero disagreements</done>
  </task>
  <task id="8" model="sonnet" deps="7">
    <do>switch gambatte.rs and examples/run_gambatte.rs to the derived module; delete the old functions, the glyph tables, the dump and the temporary agreement test; reword the docs</do>
    <test>the full gate; grep for testrunner, tileFromChar, cgbObjpDump, gbcToRgb32 in crates/ returns nothing</test>
    <done>gate green, census identical</done>
  </task>
</plan>
```

8 steps: 4 opus, 4 sonnet. Critical path 1 → 2 → 4/6 → 7 → 8.

## Risks and size

- **The OBJ palette dump cannot be replaced byte for byte.** If a row turns
  out to need an entry no reference displays (a CPU read of FF6B, say), that
  byte has no source but gambatte. Task 5 finds out; such a row would be
  listed in the README's open-evidence table and the decision goes to the
  user (keep one measured value as a fact, or capture on hardware).
- **A fifth name shape** hiding in the corpus: the per-shape counts sum to the
  ROM count or task 6 fails.
- Size: **S**. About 350 lines of test code replaced, no core change.
