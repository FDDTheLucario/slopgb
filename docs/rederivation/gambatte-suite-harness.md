# The gambatte suite harness: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (derived from gambatte
`test/testrunner.cpp` and `libgambatte/src/initstate.cpp`, GPL-2.0-only).
Shared rules: [README](README.md) (acceptance gate, clean-room procedure, the
oracle).

This is test code, not emulator code. It is in scope because it is source in
this repository carrying text and data taken from a GPL-2.0-only file, and
because 5259 of the 7199 census rows are judged by it: a harness that judges
differently changes the bar itself.

## Status (2026-12-07): replaced

Every task below is done. The harness now lives in
`crates/slopgb-core/tests/gbtr/gambatte.rs` (case runner, inventory),
`gambatte/plan.rs` (names and pictures), `gambatte/verdict.rs` (hex, blank,
audio), `gambatte/reference_unit.rs` (one OBJ palette colour) and
`gambatte/plan_pin.rs`; `examples/run_gambatte.rs` includes `verdict.rs`.
Nothing of the transcribed table, the mirrored functions or the 64-byte dump
remains. Gate: census identical row for row (7204 lines, 5259 gambatte
`pass`), golden fingerprint passes with `fingerprint.txt` untouched, plan
pin unmoved. What was settled and what stays open:
[Specification](#specification), [Open points](#open-points).

| Replaced piece | Replacement | Evidence |
|---|---|---|
| Glyph table (two copies) | each ROM's own digit tiles at ROM offset `$7A00` | the hwtests print routines; measured over 3077 ROMs |
| Filename-tag selection | a word grammar with every v7.0 name and picture shape counted | the howto, the file names (counts in `plan.rs` tests) |
| Masked hex comparison | ink / paper at 5-bit channel precision, model-independent | the print routines' palettes; the howto's DMG shades |
| Colour conversion citation | the howto's "Screenshot Colors" table | the howto |
| "One more iteration" | the 16th frame kept for the golden; measured to decide no case | `run_length_decides_no_case` |
| "Every raw sample equals the first" | the howto's "silent" read as "one value, bit for bit" (this harness's reading) | the howto |
| 64-byte OBJ palette dump | one entry, OBJ palette 0 colour 2 = `$4261`, read back from a reference pixel | the reference PNGs; complement measurement |

## What was ported (inventory at `433a06a0`)

| Mechanism | Where | From | Class |
|---|---|---|---|
| Hex digit glyph table GLYPHS | `crates/slopgb-core/tests/gbtr/gambatte.rs:211-235` (table at 218); a second copy in `examples/run_gambatte.rs:15-33` | `tileFromChar`'s `tiles` array, `testrunner.cpp` lines 65-220 ("transcribed from", line 215) | data transcription |
| Filename-tag selection (decode_out, str_expectations, png_refs, plan_rom) | `tests/gbtr/gambatte.rs:71-204` | `main` + `evaluateStrTestResults` ("mirrors", lines 72, 84, 100) | derived from source |
| Hex-screen comparison under the `0xF8F8F8` mask | `tests/gbtr/gambatte.rs:206-315` | `tilesAreEqual`, `frameBufferMatchesOut`, `runTestRom`'s colour lut | derived from source |
| CGB colour conversion `gambatte_rgb` | `tests/common/framecmp.rs:31-58`; copy in `examples/run_gambatte.rs:38` | named `gbcToRgb32`; the same formulae are printed in the bundle's gambatte `game-boy-test-roms-howto.md` | cross-check (an independent statement exists) |
| Run length "15 frames, then one more iteration" | `tests/gbtr/gambatte.rs:11-19, 66, 423-426`; `tests/gbtr/golden.rs` (16 frames) | the howto gives 15 frames; the extra frame is `runTestRom`'s loop bound | derived from source |
| Audio verdict "every raw sample equals the first" | `tests/gbtr/gambatte.rs:317-346` | the testrunner's `std::count` test, quoted in the function's doc | derived from source |
| REFERENCE_OBJ_PALETTE_RAM, 64 bytes | `tests/gbtr/gambatte.rs:385-420` | `cgbObjpDump`, `libgambatte/src/initstate.cpp` | data transcription |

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
| The `0xF8F8F8` mask | Not needed as a rule: with the two colours above, comparing 5-bit channels is exact. The mask only matters for how PNG references encode white (248 vs 255), which is the howto's colour table. | **settled**: no corpus verdict depends on it; on five near-black CGB colours the derived check is stricter ([Open points](#open-points)) |
| CGB colour formulae | Howto, "Screenshot Colors" (three formulae). | pinned (documentation) |
| DMG shades | Howto: `#000000 #555555 #AAAAAA #FFFFFF`. | pinned (documentation) |
| Tags `dmg08`, `cgb04c`, `_out<hex>`, `_outaudio0/1`, and "a png next to the rom" | Howto, sections "Game Boy Devices" and "Test Success/Failure". | pinned (documentation) |
| Precedence between tags (`dmg08_cgb04c_out` vs `dmg08_out … cgb04c_out`, a bare `_out` meaning CGB, the `x` prefix marking a side unverified) | The howto does not spell these out. They are properties of the file names: the specification enumerates the name shapes present in v7.0 and states which side each shape claims; the plan pin proves the enumeration reproduces today's case set. The reading of `x` as "unverified" has no statement outside the testrunner: it is recorded as the corpus convention it is (those sides have no reference to judge against). | **closed by enumeration**: 18 name shapes and 13 picture shapes, counted ([Specification](#specification)); the meaning of `x` stays open |
| Bare `<stem>.png` used by ROM extension | The bundle's convention (the howto: "a png … matching the respective test rom's file name"). Already the harness's own rule, not the testrunner's (which ignores bare PNGs). | clean |
| Run length | Howto: 15 frames. The 16th frame is evidence-free today. Close it by measurement: run the census at exactly 15 frames; the rows that fail there and pass at 16 are ROMs whose print lands in frame 16 (their `lprint_a` waits for line `$91`, disables the LCD, copies 256 bytes, re-enables it, so the first drawn frame is the next one). Record the count and three example rows with their T-cycle of the LCD re-enable from `probe_iotrace`. | **settled, hypothesis refuted**: the count is 0. All 5259 cases give the same verdict after 15 frames as after 16 (audio over frame 15 vs 16) |
| Audio verdict | Howto: "produce audio output or remain completely silent". "Silent" as "the raw stream never changes value within the judged frame" is this harness's reading; the ROM sources say which channel state each `outaudio0` row leaves (channel off, or DAC off). Keep the reading, state it as ours. | pinned by intent; the exact window (the last frame only) is the run-length item above |
| The reference unit's OBJ palette RAM | No hardware dump of it exists outside `initstate.cpp` (`cgb_objp_dumper.asm` is in hwtests, its output is not). What the references actually show is evidence: a PNG pixel that displays an OBJ colour the ROM never wrote gives that palette entry through the inverse of the howto formulae (`scx_during_m3_spx2*`: `#21926C` at x = 0 is OBJ palette 0 colour 2 = `$4261`). Entries no reference displays are unobservable and need no value. | **settled**: bytes 4-5 are the only ones any judged case displays or depends on (measured); that one entry is installed |

## Specification

Written 2026-12-07 from the allowed inputs: the howto (H), the v7.0 file
names (N, counts measured over the 3524 ROMs), the hwtests print routines
(A), the ROM bytes (R), the reference PNGs (P), and black-box runs of the
replaced harness and of this emulator (M). The replaced ranges and
`testrunner.cpp` were not read (see [Clean-room record](#clean-room-record)).

**Cases.** One case per model side a ROM claims: DMG (`dmg08`) on
`Model::Dmg`, CPU CGB C (`cgb04c`) on `Model::Cgb` (H, "Game Boy Devices").
No name claims an AGB.

**Names** (N). Words are `_`-separated. Model words: `dmg08`, `cgb04c`, and
`cgb` (no revision). Result words: `out<hex>` (1, 2, 4, 8 or 20 digits,
1919 / 988 / 23 / 534 / 3 uses; three 20-digit values use lowercase `e`),
`outaudio0`, `outaudio1`, `blank`, and any word starting `xout` (`xout<hex>`
×4, `xoutaudio1` ×1, `xoutaudio1lowpitch` ×4, `xoutblank` ×3), which is
x-marked. A result word applies to the model words since the previous result
word. A value claims the `dmg08` and `cgb04c` sides, `blank` also claims
`cgb`, an x-marked word claims nothing. The shapes, with ROM counts:

| Shape | ROMs | (DMG, CGB) |
|---|---|---|
| `cgb04c_out<hex>` | 1425 | (–, hex) |
| `dmg08_cgb04c_out<hex>` | 1207 | (hex, hex) |
| `dmg08_out<hex>_cgb04c_out<hex>` | 390 | (hex, hex) |
| `dmg08_cgb04c_outaudio<n>` | 65 | (audio, audio) |
| `dmg08_out<hex>` | 49 | (hex, –) |
| `cgb04c_outaudio<n>` | 42 | (–, audio) |
| `dmg08_outaudio<n>_cgb04c_outaudio<n>` | 22 | (audio, audio) |
| `dmg08_out<hex>_cgb_xout…` | 4 | (hex, –) |
| `dmg08_cgb_blank` | 2 | (blank, blank) |
| `dmg08_outaudio<n>_cgb_xout…` | 2 | (audio, –) |
| `dmg08_xout…_cgb04c_outaudio<n>` | 2 | (–, audio) |
| `dmg08_cgb_dmg08_out<hex>` | 1 | (hex, –) |
| `dmg08_xout…_cgb04c_out<hex>` | 1 | (–, hex) |
| `dmg08_cgb_xout…`, `dmg08_xout…`, `xout…` | 1 each | (–, –) |
| `cgb` (the two palette dumpers) | 2 | (–, –) |
| no result word | 307 | pictures decide |

**Pictures** (H: "a png screenshot file matching the respective test rom's
file name"; N). `<stem>_dmg08.png` is the DMG reference, `<stem>_cgb04c.png`
the CGB one, a bare `<stem>.png` the reference of the model its extension
names (`.gb` DMG, `.gbc` CGB) when that side has no tagged picture;
`_xdmg08`, `_xcgb` and `_gba` pictures are never references. No v7.0 ROM has
both a result word and a picture. The 309 ROMs without a result word fall
into 13 picture shapes (counted in `each_picture_shape_plans_its_sides`):
112 `.gbc` with `_dmg08` + `_cgb04c`, 84 `.gbc` with `_cgb04c`, 45 with
none, 25 `.gbc` bare, 14 `.gb` bare, 13 `.gb` bare + `_dmg08` + `_gba`, 4
`.gb` bare + `_gba`, 4 `.gbc` `_dmg08` + `_xcgb`, 3 `.gb` `_dmg08`, 2 `.gbc`
`_cgb04c` + `_xdmg08`, 2 `.gbc` `_xcgb`, 1 `.gb` bare + `_dmg08`. The 12
DMG palette kernels and the one superseded bare picture stay out of the
matrix on this project's own evidence (`dmg_palette.rs`,
`SUPERSEDED_BARE_PNG`), unchanged. Result: 5259 cases (4674 hex, 361 PNG,
220 audio, 4 blank) over 3461 ROMs, the plan pin unmoved.

**Print** (A). Every one of the 3077 hex-result ROMs ends in a print routine
that waits for LY `$90` or `$91`, turns the LCD off, copies tiles from `$7A00`
to `$8000` (`$80`, `$A0` or `$100` bytes), writes digit i of the value to
map entry `$9800 + i`, sets BGP `$C0`, BG palette 0 = `$7FFF` ×3, `$0000`,
SCX 0 (two ROMs leave the post-boot SCX 0) and turns the LCD on with LCDC
`$91`. The routines fall into five store patterns: one digit at `$9800`
(1781 ROMs), two nibbles at `$9800`/`$9801` (954), four at
`$9800-$9803` (23), eight from a pointer at `$9800` (316), twenty from
HRAM `$FF80-$FF89` (3). So digit i covers x = 8i..8i+7 on lines 0-7.
`$7A00` is read with ROM bank 1 mapped: ROM offset `$7A00`.

**Glyphs** (R). Tile n at ROM offset `$7A00 + 16n` draws digit n; both bit
planes of every row are equal in all 3077 ROMs, and every digit a name
expects has one tile across the corpus (three distinct 256-byte blocks,
differing only in tiles their routine does not copy). A pixel is ink where
the tile's colour index is 3.

**Colours** (A; H, "Screenshot Colors"). Ink is black, paper white: DMG
shades `$00` / `$FF` (the howto's `#000000` / `#FFFFFF`), CGB colours
`$0000` / `$7FFF`. Both are compared at 5-bit channel precision (each 8-bit
channel `>> 3` is 0 or 31), so one rule serves both models. The howto's CGB
conversion is used only for reference pictures.

**Audio** (H, "produce audio output or remain completely silent"). The
judged frame's raw stream (one stereo sample per dot, before resampling and
the high-pass). `outaudio0`: every sample equals the first, bit for bit;
`outaudio1`: some sample differs. An empty stream fails both. This is the
harness's reading of "silent".

**Blank** (A). The two `_blank` ROMs clear IE and IF, enable interrupts and
halt, so they never reach their print routine: the top tile row stays paper
on both models.

**Run length** (H, "Exit Condition"; M). 15 × 70224 dots from the post-boot
hand-off, then one more frame, judged. Judged after 15 frames instead, every
case gives the same verdict (`run_length_decides_no_case`, ignored, ~30 s).
The 16th frame is kept because the golden fingerprint is taken there.

**Reference unit** (P; M). Complementing all 64 OBJ palette bytes at
hand-off changes the judged frame of three cases and the verdict of no
other; complementing one entry at a time moves those three only through OBJ
palette 0 colour 2 (bytes 4 and 5 each flip the verdict). The three
(`scx_during_m3_spx2`, `scx_during_m3_spx2_ds`, `scx_attrib_during_m3_spx2_ds`
[Cgb]) show it at x = 0 on lines 0-7 as `#21926C`, whose one preimage under
the howto's conversion is `$4261`. The harness writes that colour on
CGB-flagged carts (OCPS restored) and leaves the other 31 entries and bit 15
at the pinned power-on model; DMG-compatibility carts cannot reach OBJ
palette RAM and get nothing. Over the corpus the old and new machines give
bit-identical judged frames and raw audio for all 5259 cases.

**Differential** (task 7, run before the replaced code was deleted): 0
planner differences over 3524 ROMs; 0 verdict differences over 4898 hex,
audio and blank cases; 0 disagreements over 3000 seeded corruptions (per
kind 1000: ink/paper flips, recoloured pixels, a wrong expected digit;
flipped sample bits, flattened or cut streams, inverted expectations;
recoloured pixels in and below the blank print area).

## Open points

- **The `x` prefix.** No allowed input defines it. In v7.0 it marks 12
  result words and 8 pictures (above); several of them are not values
  (`xoutblank`, `xoutaudio1lowpitch`) or sit beside the revision-less `cgb`
  word. The harness runs no x-marked side, which reproduces the case set;
  that the mark means "not verified on hardware" is a reading of the corpus,
  not a documented fact.
- **The revision-less `cgb` with `blank`.** Both `_dmg08_cgb_blank` ROMs are
  judged on the CGB too. The asm shows the program never prints on any
  model; no capture of a CGB-side result exists.
- **The 16th frame.** No row needs it; whether "15 frames" counts from power-on
  (through the boot ROM) or from the hand-off is not stated by the howto.
- **Bit 15 and the other 31 OBJ palette entries** are unobservable on this
  corpus; they keep the power-on model. A future ROM that reads FF6B or shows
  another unwritten OBJ colour would need a capture.
- **Near-black CGB ink.** The replaced comparison (masked after the howto's
  colour conversion) took five 15-bit colours for black: `$0001`, `$0020`,
  `$0021`, `$0400`, `$0401`. The derived check wants `$0000`. No judged frame
  shows them (census identical), so this changes no verdict today, but it is
  a stricter verdict on such a frame, against "behaviour to preserve" 2. For
  the user: keep the stricter check (the ROMs write `$0000`), or restore the
  tolerance with one comparison through `gambatte_rgb`.
- **Decision 3 (captures in gambatte's tree as measurements)** no longer
  touches this harness: nothing of the 64-byte dump remains here. The OBJ
  palette density statistics in `ram_init.rs` still come from it
  ([boot-and-power-on-data](boot-and-power-on-data.md)).

## Clean-room record

One session held the specification and implementation roles under the honor
system (before the enforced clean room existed). It did not open
`testrunner.cpp` or `libgambatte/`, and no glyph-table or dump bytes appeared
in its tool output. The role-3 audit (2026-12-07, which read its transcript)
found two exposures larger than first recorded:

- A grep whose exclusion filter failed printed about 50 forbidden lines of the
  replaced harness at 8fa4703b: lines 89-97, 109-122 (all four substring
  branches of the old planner), 175-201, selected lines in 241-308, the
  signatures at 331 and 360, and 405-415.
- One read printed lines 348-391 in full: the old blank check's doc comment
  and body, the run-to-dot helper, and the dump's doc comment.

It also saw the module doc, the code outside the forbidden ranges, and the
copy of the screen reader in `examples/run_gambatte.rs` (not its glyph
table).

Audit verdict: PASS-WITH-CHANGES. Every new file passed except the blank
check, which mirrored the old one. Its body was removed in the preparation
commit 585e9c8b and rewritten by a sandboxed implementation session under the
enforced clean room (`docs/rederivation/cleanroom/`) from a behaviour-only
specification, with no access to the old code or history (2d20e38c). The
re-check then found its doc comment and the kept
test (blank_wants_a_paper_top_row_only, as of 94330653) also identical to the honor-system
version; both were removed in the preparation commit b7404125 and rewritten
in the clean room in 5b5d8b0b (the test is now
`blank_judges_every_top_row_pixel_and_nothing_below`, beside
`blank_error_names_the_first_non_paper_pixel` from 2d20e38c). The second
re-check found no copied expression in the body, doc comment or tests:
PASS. The planner works on words rather than substring offsets.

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
  <task id="1" model="sonnet" deps="none" status="done">
    <do>add the plan pin: hash and per-kind counts of every planned (key, check, expectation) under gambatte/</do>
    <test>gambatte_plan_is_pinned: recompute the hash over the bundle and compare with the committed value (capture mode by env var, as golden.rs does)</test>
    <done>pin committed; changing one expectation in a scratch copy fails it</done>
  </task>
  <analysis id="2" model="opus" deps="1" status="done">
    <do>write the protocol specification from the howto, the file names, the hwtests print routines and ROM bytes only: name grammar with per-shape counts, print position, colours, glyph source</do>
    <done>specification section added to this file; every rule cites a howto section, an asm label or a measured count</done>
    <why>specification role: works from the allowed inputs only, never testrunner.cpp</why>
  </analysis>
  <task id="3" model="sonnet" deps="1" status="done: hypothesis refuted">
    <do>measure the run length: census at 15 frames versus 16, with the LCD re-enable instant of three late-printing rows</do>
    <test>late_printing_rows_need_the_sixteenth_frame: the three named rows fail when judged after 15 frames and pass after 16</test>
    <done>the 16-frame rule cites its rows instead of the testrunner loop</done>
  </task>
  <task id="4" model="opus" deps="2" status="done">
    <do>implement glyph extraction from the ROM font and the hex check in machine colour space</do>
    <test>hex_glyphs_come_from_the_rom_font: a synthetic ROM with an altered digit tile at $7A00 is judged against its own tile; a frame drawn with the standard tile then fails</test>
    <done>test passes; no glyph constant in the module</done>
    <why>clean-room implementation from the specification</why>
  </task>
  <task id="5" model="opus" deps="2" status="done">
    <do>enumerate the OBJ palette entries any reference PNG displays unwritten, and derive each value from its pixel</do>
    <test>reference_obj_palette_entries_match_their_pngs: each table entry equals the inverse conversion of the cited PNG pixel</test>
    <done>table holds only displayed entries; rows depending on them listed</done>
    <why>derivation from the reference images; replaces a dump known only from gambatte source</why>
  </task>
  <task id="6" model="opus" deps="2" status="done">
    <do>implement case planning from the name grammar</do>
    <test>each name shape in the specification has a unit test with its expected (dmg, cgb) checks and the count of ROMs it matches in v7.0</test>
    <done>gambatte_plan_is_pinned passes on the derived planner</done>
    <why>clean-room implementation from the specification</why>
  </task>
  <task id="7" model="sonnet" deps="4,5,6" status="done">
    <do>run old and derived harness side by side over the corpus and over corrupted frames</do>
    <test>old_and_derived_harness_agree: same verdict for all 5259 cases and for 1000 seeded corruptions per check kind</test>
    <done>zero disagreements</done>
  </task>
  <task id="8" model="sonnet" deps="7" status="done">
    <do>switch gambatte.rs and examples/run_gambatte.rs to the derived module; delete the old functions, the glyph tables, the dump and the temporary agreement test; reword the docs</do>
    <test>the full gate; grep for testrunner, tileFromChar, cgbObjpDump, gbcToRgb32 in crates/ returns nothing</test>
    <done>gate green, census identical</done>
  </task>
</plan>
```

8 steps: 4 opus, 4 sonnet. Critical path 1 → 2 → 4/6 → 7 → 8.

As done (2026-12-07): task 3 found no late-printing row, so its test is
`run_length_decides_no_case` (every case, same verdict at 15 and 16 frames).
Task 7 ran the replaced and derived code in one process (an agreement test
module, committed in `94763e20` and deleted in task 8) rather than through
the oracle build, which did not exist
yet: the replaced code was called, not read. Task 8's grep over `crates/` is
empty for `testrunner`, `tileFromChar` and `gbcToRgb32`; `cgbObjpDump` and
`initstate` remain only in core files that
[boot-and-power-on-data](boot-and-power-on-data.md) owns (`ram_init.rs`,
`lib_tests/ram.rs`, `interconnect/boot.rs`, `model.rs`, `ppu/mod.rs` and
their tests).

## Risks and size

- **The OBJ palette dump cannot be replaced byte for byte.** If a row turns
  out to need an entry no reference displays (a CPU read of FF6B, say), that
  byte has no source but gambatte. Task 5 finds out; such a row would be
  listed in the README's open-evidence table and the decision goes to the
  user (keep one measured value as a fact, or capture on hardware).
- **A fifth name shape** hiding in the corpus: the per-shape counts sum to the
  ROM count or task 6 fails.
- Size: **S**. About 350 lines of test code replaced, no core change.
