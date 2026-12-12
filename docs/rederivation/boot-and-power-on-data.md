# Post-boot state and power-on data: provenance plan

Inventory at `433a06a0`. Blocks the relicense: **a decision, not a rewrite**.
No gambatte *code* is ported here. What comes from gambatte's repository is
measurement data (hardware memory captures) and one quoted expression. Shared
rules: [README](README.md).

## Status (2026-12-08): replaced

Option 1 (measurements) is implemented: the hand-off dot is derived, the
comments cite the captures as measurements of named units, and the golden is
unchanged ([Clean-room record](#clean-room-record)).

Paths are under `crates/slopgb-core/`.


Second de-bias pass (2026-12-12, [final-debias.md](final-debias.md#boot-4-5-6-7-9-the-hand-off-against-the-dumped-boot-roms)): with the dumps in `bootroms/`, `tests/bootrom.rs` compares the DMG family's whole hand-off. The DMG0 LCD position, the SGB / SGB2 position and DIV (the send phase mod 8 M-cycles) and the DMG / MGB flags now follow the dumps; FF46 powers on at `$FF` on the DMG family. Census identical, golden untouched; the moved hand-offs are exempt in `tests/oracle/boot_handoff.rs`.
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

## Specification

Written 2026-12-07 by the specification role, in the clean room. Sources:
Pan Docs `Power_Up_Sequence.md`; `docs/hardware-state/line-start-timeline.md`
(its single-speed brackets and its line clock `p`); the dumper sources and
capture files in the gambatte `test/hwtests/` clone; the gbmicrotest and
mooneye test sources; the ROM bundles; and the oracle run as a black box
(per-M-cycle records from `--dump 0`, memory images read out of
`--save-at 0` state files, crafted header-only carts). A second pass the
same day added the mooneye `boot_regs` / `boot_hwio` / `boot_sclk_align`
families, the two I/O-page captures (`fexx_ffxx_dumper_*.bin`
`FF00-FFFF`) and the SGB header probe. No code under `crates/` was read and
no boot ROM was run: the only boot ROM images on this machine are another
emulator's replacement ROMs, neither official nor allowed. Row tables
beside this file:

| File | Rows | What |
|---|---|---|
| `boot-and-power-on-data/handoff-rows.tsv` | 62 | every hand-off row: read M-cycle, wanted value, its sample (line, `p`) at the specified hand-off, the hand-off interval the row allows on its own (bounds as `[low, high]` on the hand-off line's `p`, both inclusive) |
| `boot-and-power-on-data/handoff-oracle.tsv` | 24 | the oracle's hand-off on all eight models for a CGB-flagged cart and two non-Nintendo DMG carts: position, DIV, registers |
| `boot-and-power-on-data/capture-stats.tsv` | 84 | the counts behind every power-on statistic, per capture, region, rule and bit |
| `boot-and-power-on-data/dmg-cart-header-sweep.tsv` | 282 | oracle only: a DMG cart with old licensee `$01` per title sum (and per fourth letter where the sum is shared): palettes, B, HL, hand-off position, DIV |
| `boot-and-power-on-data/io-handoff.tsv` | 129 | the I/O page `FF00-FF7F` and IE just after the hand-off, eleven model × cart columns, against the `boot_hwio` masks, the two I/O captures and Pan Docs (S6) |
| `boot-and-power-on-data/sgb-header-probe.tsv` | 98 | oracle only: SGB and SGB2 hand-off position and system counter for 47 crafted headers, plus the two `boot_div` SGB ROMs (S3) |

### S1. The hand-off, in hardware terms

The boot ROM ends with `ldh ($50),a` at `$00FE`. That write sets the
boot-overlay disable latch at `$FF50`, and the next opcode fetch, at `$0100`,
reads the cartridge (Pan Docs, "Monochrome models"; the colour models end
the same way). Nothing else happens at that instant: every counter keeps
running on the one master clock. Starting a machine "after the boot ROM" is
therefore starting each counter where the boot ROM's instruction stream
leaves it:

- the PPU's line and dot counters, which are held while LCDC.7 is clear and
  run from the boot ROM's LCD enable; at the hand-off they encode the cycles
  since the boot ROM's last LCD-synchronised point (a wait on VBlank or LY,
  inferred: no row observes the wait itself);
- the system counter, which runs from reset and encodes the whole boot
  duration; DIV reads its bits 8-15 and the serial clock divides from it
  (mooneye `boot_sclk_align`: "clock edges align based on the *reset
  time*"), so one value per boot path fixes both (S3);
- what the boot ROM wrote (residue: registers, VRAM, the CGB's WRAM bank 2,
  HRAM's logo buffer and stack, palettes) and what it never wrote (power-on
  contents: WRAM, the rest of HRAM, DMG OAM, CGB OBJ palette RAM).

**Structure adopted: a base hand-off per boot ROM plus path increments.**
Boot paths differ by instruction counts. An increment after the last LCD
wait adds to both counters; one before the LCD is switched on adds to the
divider only; one in between is absorbed by the wait (whole frames aside).
What the evidence shows, read through that rule:

1. **AGB = CGB + one M-cycle, in both counters.** The AGB boot ROM
   increments B to identify itself (Pan Docs table "AGB0: Increments B
   register"; footnote: "an `inc b` is the last operation to touch the
   flags"), one 1-M-cycle instruction in the tail. mooneye
   `misc/boot_div-A` (AGB, AGS) runs the same six-read DIV ladder as
   `misc/boot_div-cgbABCDE` (CGB A-E) on the same header with one `nop`
   fewer: the divider is exactly 4 T-cycles ahead on AGB.
2. **DMG cart against CGB cart on one CPU: +2012 cycles.** The compatibility
   tail (KEY0, OPRI, the compatibility palettes; Pan Docs "Behavior") moves
   both the PPU position and the divider by 2012 for a non-Nintendo header
   (oracle; on the PPU side the CPU CGB C CGB-cart rows and the AGS DMG-cart
   readings of S2 are 2012 + 4 dots apart, the 4 being the `inc b`).
3. **The licensee check and the title-checksum search precede the LCD
   switch-on** (de-bias item 13: work between the switch-on and a wait on
   the PPU is absorbed by the wait). In the oracle they move the divider only: with old licensee `$33`
   the DIV step is one M-cycle later than with `$00`, the counter 4 lower
   (consistent with gbmicrotest `004-tima_boot_phase`, S3), and an
   unmatched Nintendo title sum moves DIV but not the PPU. A matched title changes the PPU position in 32-dot
   steps (frame dots 66944-67840 against 67840 unmatched: a
   palette-dependent tail), and title sums `$43` / `$58` (the logo tile map
   written; Pan Docs gives HL = `$991A` for B = `$43` / `$58`) put it 1024 /
   1208 dots after the unmatched one.
4. **The SGB packet transfer moves the counter only.** The SGB boot ROMs
   send the header in six packets, a set bit one cycle faster than a clear
   one (Pan Docs). In the oracle the PPU hand-off is the same for all 47
   probed headers while the counter moves (S3): the header-dependent time
   does not reach the PPU position. How the boot ROM arranges that is not
   derivable here (S3).

Alternatives the rows allow equally: a per-model (line, dot) table with an
unrelated DIV table fits every row, but keeps AGB/CGB and DMG cart/CGB cart
as unrelated numbers with no reason for their differences; counting the PPU
from the LCD-enable instant needs that instant, which nothing in this tree
measures (and the LCD-on line is 452 dots long, timeline "The LCD-on line").
The increment form is how the hardware produces the numbers (one clock, two
reference instants) and turns the AGB constant into the cost of one
instruction.

**Gauge.** A position is given three ways. `p`: the read sample of the
hand-off M-cycle (the first M-cycle of the instruction at `$0100`) on the
timeline's line clock (`p = 0` at the LY change; the boot ROMs enable the
LCD in single speed, so the hand-off is on the aligned grid, samples at
`p ≡ 2 mod 4`). **dot**: the PPU dot counter when that M-cycle begins,
`dot = p − 6` (the timeline's "our dot counter after the read's ticks is
`p − 2`", less the M-cycle's 4 dots). **frame dot**: `line × 456 + dot`. The
read of M-cycle `n` after the hand-off samples `p + 4n`.

### S2. Hand-off position

| Model, cart | line | `p` | dot | frame dot | Rows that bracket it | Status |
|---|---|---|---|---|---|---|
| CPU CGB C, CGB-flagged cart | 144 | 170 | 164 | 65828 | `display_startstate/stat_1_cgb04c_out87` (mode 3 at `p` 254 of line 0: `p ≤ 170`) and `stat_scx3_2_cgb04c_out84` (mode 0 at 258 with SCX 3: `p ≥ 170`); the other six `stat*` rows fall inside | pinned two-sided |
| CPU CGB E, CGB cart | 144 | 170 | 164 | 65828 | none; same boot ROM (Pan Docs lists one CGB boot ROM after CGB0), and the aligned-grid mode-0 readings are CPU CGB C's on E (timeline "CGB E and the AGB") | derived; oracle agrees |
| AGB, CGB cart | 144 | 174 | 168 | 65832 | none; CGB + `inc b` | derived; oracle agrees |
| AGB (AGS), DMG cart, licensee not Nintendo | 148 | 362 | 356 | 67844 | gbmicrotest `002-vram_locked.s` AGS note "474" (LY `$99` at line 153 `p` 6, E/AGB reset `(6, 7]`: `p ≤ 362`) and `000-oam_lock.s` AGS note "586" (OAM locked at line 0 `p` 2: `p ≥ 362`); nine more notes inside | pinned two-sided, by readings recorded in source comments (not built rows) |
| CPU CGB C and E, DMG cart, licensee not Nintendo | 148 | 358 | 352 | 67840 | the AGS value less the `inc b`; mooneye `acceptance/ppu/stat_irq_blocking` [Cgb] excludes 354 (timeline, "Line 0's dot before mode 2 on CGB"); wilbertpol `acceptance/gpu/stat_irq_blocking` [Cgb] excludes 362 (de-bias, item 2) | pinned two-sided given the AGS value; oracle agrees |
| DMG (DMG-CPU-08), MGB | 153 | 402 | 396 | 70164 | gbmicrotest `poweron_stat_006`, `_120`, `_234` (mode 0 at a line start's `p` 2: `p = 402` each); upper `poweron_stat_026/069/140/183`, lower `_007/027/070/121/141/184`; `display_startstate/stat_{1,2}_dmg08`, `ly_dmg08_out00`; mooneye `boot_hwio-dmgABCmgb` (STAT `$80` at M-cycle 1138, LY `$0A` at 1189: `(262, 466]`) inside | pinned two-sided |
| SGB, SGB2 | 153 | 402 | 396 | 70164 | none (`boot_hwio-S` masks LY and STAT); the same for every header probed (`sgb-header-probe.tsv`) | oracle only |
| DMG0 | 145 | 178 | 172 | 66292 | Pan Docs table: LY `$91`, STAT `$81` at `$0100` (the line); mooneye `boot_hwio-dmg0` STAT `$83` at M-cycle 1138 (line 1 `p` 170: mode 3 needs `p > 90`) and LY `$01` at 1189 (line 1 `p` 374: `p ≤ 260`) | pinned two-sided to `(90, 260]` (42 grid positions); 178 oracle only |
| CPU CGB / AGB, DMG cart, old licensee `$01` (or `$33` + "01") | per header | | | | `dmg-cart-header-sweep.tsv`: unmatched sums 67840 (CGB); matched sums 66944-67840 in 32-dot steps; sums `$43` / `$58` 68864 / 69048 | oracle only |

The 62 rows of `handoff-rows.tsv` all hold at these values (its last
column). The `boot_hwio` STAT reads fall on bare lines (LCDC `$91`: objects
off, SCX 0), so the timeline's mode edges apply unchanged; the DMG0 rows
assume DMG0 has the DMG's mode-3 length, which no row tests separately.
The MGB boot ROM differs from the DMG one in one byte (Pan Docs), so it
shares the DMG timing; gbmicrotest's README names only a DMG-CPU-08 as its
test unit.

### S3. Divider at hand-off

"Step" is the first M-cycle (counted from the hand-off M-cycle as 0) whose
read sees DIV incremented; the step recurs every 64 M-cycles. "Counter" is
the 16-bit system counter at the hand-off M-cycle's read sample,
`(DIV + 1) × 256 − 4 × step`: the lowest value the ladder allows. The true
value is that plus 0-3, fixed by where in an M-cycle the counter is sampled,
which no read resolves in single speed and which belongs to the timer, not
to this plan.

| Path | DIV | step | counter | Rows | Status |
|---|---|---|---|---|---|
| DMG, MGB | `$AB` | 13 | `$ABCC` | gbmicrotest `poweron_div_004` (`$AB` at 12), `_005` (`$AC` at 13); gambatte `div/start_inc_{1,2}_dmg08`; mooneye `boot_div-dmgABCmgb`; `boot_hwio-dmgABCmgb` (`$AD` at 85: step ≤ 21) inside; `boot_sclk_align` (below) | pinned two-sided, twice |
| CPU CGB C, CGB cart | `$1E` | 24 | `$1EA0` | gambatte `div/start_inc_1_cgb04c_out1E` (read at 23), `start_inc_2_cgb04c_out1F` (24) | pinned two-sided |
| AGB, CGB cart | `$1E` | 23 | `$1EA4` | none | derived (`inc b`); oracle agrees |
| CPU CGB, DMG cart, old licensee `$33` not Nintendo | `$26` | 34 | `$2678` | mooneye `misc/boot_div-cgbABCDE` (`$27` at 34, `$28` at 161) | pinned two-sided |
| AGB / AGS, same header | `$26` | 33 | `$267C` | mooneye `misc/boot_div-A` | pinned two-sided |
| AGB / AGS, DMG cart, old licensee `$00` | `$26` | 32 | `$2680` | gbmicrotest `004-tima_boot_phase` (AGS sum 11, DMG 10: the four TIMA reads at 16, 19, 22, 25 put the step at 0 mod 4 on AGS, 1 mod 4 on DMG) | mod 4 M-cycles only; oracle |
| CPU CGB, DMG cart, old licensee `$00` | `$26` | 33 | `$267C` | none | oracle only |
| DMG0 | `$18` | 52 | `$1830` | mooneye `boot_div-dmg0`; `boot_hwio-dmg0` (`$19` at 85: step in `(21, 85]`) inside | pinned two-sided |
| SGB, SGB2 | per header | | `boot_div-S`'s header `$D860`, `boot_div2-S`'s `$D850` | mooneye `boot_div-S`, `boot_div2-S` (its comment: the boot duration follows the header) | the two headers pinned; the dependence oracle only (below) |

Cross-check of S1: for the CGB cart and the `$00` DMG cart the counter
difference equals the PPU difference (2012); with old licensee `$33` the
DIV step is one M-cycle later (the counter 4 lower) and the PPU position
the same, so that M-cycle sits before the last LCD wait.

**A second tap on the same counter.** `boot_sclk_align-dmgABCmgb` writes
SC = `$81` (internal clock) at M-cycle 25 and counts 1-M-cycle `inc`s
(seven registers in turn) until the serial interrupt; the registers it
asserts put the dispatch between one `inc b` and the next `inc c`, so the
row resolves one M-cycle and is two-sided. In the oracle IF bit 3 is first
read set at M-cycle 1037, where the counter is `$ABCC + 4 × 1037 = $BC00`,
a multiple of 512: the transfer ends on the eighth 512-count boundary after
the write (`$AC30`), each a falling edge of counter bit 8 (8192 Hz is
2^22 / 512). With that edge, the row fixes the counter mod 512 to the same
four-count window as the DIV ladder: an independent confirmation of
`$ABCC`. Which serial edge completes the transfer is the serial clock's
question ([small-items](small-items.md)); the counter value is this plan's.
The ROM's header lists it failing on DMG 0, SGB, SGB2, CGB, AGB and AGS;
the oracle fails it on `dmg0`, `sgb`, `cgb` and `agb` and passes it on
`dmg` and `mgb`.

**SGB, SGB2 and the header** (`sgb-header-probe.tsv`, oracle only). Crafted
carts with every header byte zero except the logo, then one change at a
time: the PPU hand-off is line 153 `p` 402 in all 98 runs, SGB and SGB2
give the same counter for every header, and a byte outside `$104-$14F`
(`$151`) changes nothing. Inside, the counter is not a sum over set bits:
at `$140` each set bit lowers it by 8 and `$FF` by 64, additively within
the byte, but `$140-$141 = $FF $FF` lowers it by 92, not 128; single bits at
`$134` move it by -8 to +4 depending on the bit, and single bits in the
logo (`$104-$133`) by -8 to +24. Pan Docs' account (a set bit one cycle
faster; four VBlanks waited after each packet, "mostly but not entirely
grouping the timings") explains why the header matters and allows an
effect that is not additive, but does not give the values. Two headers are
pinned two-sided by hardware (`boot_div-S`, `boot_div2-S`, whose headers
differ only in the global checksum `$14E-$14F`); everything between is the
oracle's.

### S4. Power-on memory from the captures (task 1)

Capture layouts, from the dumper sources: `wram_dumper.asm` waits for LY
`$91`, switches the LCD off and copies `C000-DFFF` (SVBK 0) and then
`D000-DFFF` for SVBK 2-7, so a file is `[C000][D000 bank 1]...[bank 7]` in
4 KiB pieces; on the DMG the SVBK writes do nothing and file `0x2000-0x7FFF`
is six copies of `D000-DFFF` (identical, checked). `fexx_ffxx_dumper.asm`
copies `FE00-FFFF` with the LCD off. `vram_dumper.asm` copies `8000-9FFF`
for VBK 0 then 1. The tree has no capture file for AGB WRAM or for OBJ
palette RAM (`cgb_objp_dumper.asm` is the source for the latter). SHA-256
prefixes of the files are in `capture-stats.tsv`.

| Memory | Rule found in the capture | Statistics (count / total) | Oracle image (pinned seed) | Status |
|---|---|---|---|---|
| DMG WRAM (`wram_dumper_dmg08.bin`) | base `$FF` if A8 ⊕ A11 else `$00`; bytes with A0 ⊕ A8 ⊕ A11 = 1 equal the base (4096 / 4096); the other half holds the weak cells | 0→1 in `$00` stripes 647 / 16384 (3.95 %); 1→0 in `$FF` stripes 577 / 16384 (3.52 %); pooled 1224 / 32768 | same rule, 0 violations; 613 and 561 flips | measured, one unit |
| CGB WRAM (`wram_dumper_cgb.bin`), banks 0, 1, 3-7 | base `$FF` if A3 = A11 else `$00`, inverted where A9 = A10 = A11 = 1 and A2..A0 = `010` (columns 2 and 10 of pages `$xE` / `$xF`, whole columns, every bank) | 0→1 149 / 114688 (0.130 %); 1→0 1909 / 114688 (1.665 %) | same rule incl. the inverted columns; rates uniform per bit | measured, one unit |
| CGB WRAM bank 2 | boot ROM work area (cleared, then tables) | residue | byte-identical, 4096 / 4096 | pinned |
| CGB HRAM (`fexx_ffxx_dumper_cgb.bin`) | residue `FF80-FFAF` (the logo buffer, Pan Docs "copies the logo to a buffer in HRAM") and `FFF2-FFFD` (stack); noise `FFB0-FFF1`, `FFFE` | ones at even addresses 82 / 272 (0.301), odd 181 / 264 (0.686) | residue identical (a DMG cart changes `FFF6`, `FFFA`; AGB `FFFC`); noise 98 / 272, 182 / 264 | measured, one unit |
| DMG HRAM (`fexx_ffxx_dumper_dmg08.bin`) | stack residue `FFFA-FFFD` = `39 01 2E 00`; no address structure elsewhere | even 257 / 496, odd 258 / 488 | residue identical (DMG0 `39 01 73 00`) | measured |
| DMG OAM (same file) | not written by the boot ROM; no address structure | even 316 / 640, odd 293 / 640 | seeded noise; the captured bytes do not occur in its state | one unit's power-on contents |
| CGB OAM | cleared by the boot ROM | 160 / 160 zero | cleared | pinned |
| CGB wave RAM (`fexx_ffxx_dumper_cgb.bin` `FF30-FF3F`) | written by the boot ROM (Pan Docs: only CGB0's does not) | `00 FF` × 8 | identical, both cart modes, `agb` and `cgbe` too | pinned (capture) |
| DMG wave RAM (`fexx_ffxx_dumper_dmg08.bin` `FF30-FF3F`) | not written by the boot ROM (`boot_hwio` masks it as "random factors") | 16 bytes, no statistic | seeded bytes (`A8 84 7F DD ...` on `dmg0`/`dmg`/`mgb`, `F2 E7 18 FC ...` on `sgb`/`sgb2`); the captured bytes do not occur | one unit's power-on contents; the bytes oracle only |
| AGB WRAM | no capture in reach | none | density depends on A7 only: 0.600 at A7 = 0, 0.270 at A7 = 1 (other address bits 0.43-0.44) | oracle only |
| CGB OBJ palette RAM | no capture in reach | none | one 64-byte draw: density 0.316 at A1 = 0, 0.629 at A1 = 1; same on cgb, cgbe, agb | oracle only |

The CGB capture has more structure than two rates, which the oracle's model
does not use (a finding, not a change under option 1): falls are 282 / 57344
at A11 = 0 against 1627 / 57344 at A11 = 1; bits 0 and 4 almost never fall
(3 of 28672 bits) and bits 3 and 7 never rise. Per-bit and per-half counts
are in `capture-stats.tsv`.

The power-on-stats example (task 1) computes each `ram_init.rs` statistic as
the ratio of a count to its total above, from the capture with the rule in
this table, and the test compares each constant with it. A constant that is
not such a ratio cannot be recomputed from the captures; it is oracle only
and is listed with the reason.

### S5. Boot residue and palettes

- **VRAM.** CGB cart: the oracle's post-boot VRAM, both banks, is
  byte-identical to `vram_dumper_cgb.bin` (16384 / 16384). DMG family: tile
  data `$8010-$819F` (the logo and the ® tile) is identical to
  `vram_dumper_dmg08.bin`; the oracle leaves the logo tile map `$9904-$9910`
  and `$9924-$992F` clear (25 bytes) where the capture holds tiles `$01-$0C`,
  `$19` and `$0D-$18`. That is the README's open-evidence item, kept. The
  oracle also writes the ® tile on DMG0, whose boot ROM lacks the ® (Pan
  Docs): oracle only. The tree now leaves it clear (de-bias, item 16).
- **Palette RAM (oracle).** CGB cart: BG all `$7FFF` (Pan Docs: the boot ROM
  fades the BG palettes to white), OBJ untouched (power-on contents). DMG
  cart: BG0, OBJ0, OBJ1 hold the compatibility palettes, the other BG
  palettes white, the other OBJ palettes untouched.
- **Registers.** The oracle's hand-off registers match Pan Docs' tables on
  all eight models, including B = title sum (+1 on AGB) and HL = `$991A` for
  B = `$43` / `$58` on a Nintendo DMG cart (282 / 282 headers in the sweep).
  The mooneye `boot_regs` ROMs pin the non-Nintendo DMG-cart column of each
  model on hardware (A, F, B-L and SP = `$FFFE`): `boot_regs-dmg0`,
  `-dmgABC`, `-mgb`, `-sgb`, `-sgb2`, `misc/boot_regs-cgb`, `misc/boot_regs-A`
  and the wilbertpol set (`boot_regs-dmg`, `misc/boot_regs-{mgb,sgb,sgb2,cgb,A}`,
  the same asserts); all pass in the oracle on their verified models.
  The CGB-cart column (D = `$FF`, E = `$56`, L = `$0D`) has no ROM row.
- **Compatibility palettes (task 4).** The sweep is the black-box
  extraction: one crafted cart per title sum with a fourth letter found in
  no rule, plus one per rule that names a letter, palette RAM read after the
  hand-off. All 282 equal `boot/cgb_palettes.inc` when its set triples are
  read as (OBJ0, OBJ1, BG); the file's comment says "BG, OBJ0, OBJ1", a
  mislabel (not changed here). Task 4's expected palettes can be the sweep's
  columns.

### S6. The I/O page at hand-off

`io-handoff.tsv` reads `FF00-FF7F` and IE just after the hand-off with a
crafted cart (`ldh a,(c)` for C = 0 to `$7F`, then `ld a,($FFFF)`; the
M-cycle of each read is listed), on all eight models with a DMG cart (old
licensee `$00`) and on `cgb`, `cgbe`, `agb` with a CGB cart (flag `$80`;
`$C0` gives the same page). Each value is set against the mooneye
`boot_hwio` masks (`-dmg0`, `-dmgABCmgb`, `-S`, `misc/-C`, and the wilbertpol
`-G`, `misc/-S`, `misc/-C`, which also check DMA, OBP0 and OBP1), the two
`fexx_ffxx_dumper` captures (a CGB-flagged cart, so the CGB file is the
CGB-cart page; taken at LY `$91` with the LCD off, so DIV, IF, LCDC, STAT
and LY there are later values and are left out) and Pan Docs' "Hardware
registers" table.

The page is the sum of four kinds of state, and nothing else:

1. **Reset values**, with unused bits reading 1 (SB, TIMA, TMA, TAC, SCY,
   SCX, LYC, WY, WX, IE, HDMA1-5, every unmapped address). The read masks
   are the registers' own plans.
2. **The boot ROM's last writes.** LCDC `$91`; BGP `$FC`; the sound
   registers as the chime leaves them (NR52 `$F1`, channel 1 still flagged
   on; `$F0` on SGB, whose boot ROM plays nothing); P1's select lines;
   KEY0, which locks a DMG cart's colour machine into DMG mode, so KEY1,
   SVBK, RP, `FF74`, BCPD, OCPD and OPRI read `$FF` there; the palette index
   registers (DMG cart BCPS `$C8`, OCPS `$D0`: 8 bytes of BG palette 0 and
   16 of OBJ palettes 0-1 written from index 0 with auto-increment; CGB cart
   `$C0`, `$C1`); VBK `$FE`; SVBK `$F8` (CGB cart); the CGB wave RAM (S4).
   DMA (`$FF` DMG family and SGB, `$00` colour) and OBP0/OBP1 (`$FF` DMG
   family and SGB, `$00` colour; Pan Docs calls them uninitialised) are
   fixed by the rows, whether as reset values or as writes: the rows cannot
   tell, and the state does not depend on it.
3. **Timing**: DIV (S3), STAT and LY (S2), IF `$E1` on every model and
   cart (VBlank rose on line 144 of the boot's last frame and nothing
   clears it; DMG0's hand-off at line 145 is after that rise).
4. **Power-on contents**: DMG-family and SGB wave RAM, OCPD on a CGB cart
   (OBJ palette RAM byte 1: the oracle's seeded `$55` against the captured
   unit's `$00`; S4).

The header changes kind 3 only: Nintendo-licensee DMG carts with title sums
`$01`, `$43`, `$58` and an old-licensee `$33` cart give the `$00` cart's page
on `cgb` and `agb` except DIV, STAT and LY.

Every value of kinds 1 and 2 is the same in the oracle, the `boot_hwio`
rows and the captures (the one difference is OCPD above). Values with no
row and no capture: DMG0's DMA, OBP0, OBP1 (`$FF`; Pan Docs gives DMA
`$FF`); IE with a DMG cart on the colour models (`$00`, `boot_hwio-C` does
not read IE; Pan Docs `$00`); every register of a CGB cart on CPU CGB E and
AGB (equal to the CPU CGB C capture except RP: `$2E` on `cgbe` against
`$3E`, the README's open RP item).

Where Pan Docs disagrees, the rows and captures win and the oracle agrees
with them:

| Register | Pan Docs | Rows / captures | Oracle |
|---|---|---|---|
| SC, colour models | `$7F` | `boot_hwio-C` `$7E` (DMG cart); CGB capture `$7C` (CGB cart: bit 1, the clock-speed bit, readable and clear) | `$7E` / `$7C` |
| P1, SGB and a DMG cart on colour models | `$C7` or `$CF` | `boot_hwio-S`, `boot_hwio-C`: `$FF` (both select lines high) | `$FF`; `$CF` on a CGB cart, as the CGB capture |
| VBK, DMG cart on colour models | CGB-only registers read `$FF` outside CGB mode | `boot_hwio-C`: `$FE` | `$FE` |

Not covered by any register here: the APU's internal state at the hand-off
(channel 1's duty position and envelope count, the frame-sequencer step).
PCM12 reads `$00` at the hand-off on the colour models (the DMG family has
no PCM registers), so channel 1 is silent there; the rest is observable
only in the audio stream, which G8 compares, and is not part of the removed
boundary.

### Evidence table

| Behaviour | Evidence | Status |
|---|---|---|
| Hand-off is the `$FF50` write; the next fetch is `$0100` | Pan Docs Power_Up_Sequence | document |
| CGB cart, CPU CGB C: line 144, dot 164 | `display_startstate` 8 `stat*_cgb04c` rows (`stat_1` 87 at M-cycle 1161, `stat_scx3_2` 84 at 1162); `ly` 90 and `irq` E1 inside | pinned two-sided |
| CGB cart, CPU CGB E: the same | same boot ROM; oracle `cgbe` | derived |
| CGB cart, AGB: dot 168 | `inc b` (Pan Docs); `boot_div-A` vs `boot_div-cgbABCDE` (4 T-cycles); oracle `agb` | derived |
| DMG cart, AGS: line 148, dot 356 | gbmicrotest `002-vram_locked.s` AGS notes 474 / 475 / 476 / 587 / 588 and `000-oam_lock.s` 585 / 586 / 649 / 650; LY 148 at DELAY 0 | pinned two-sided |
| DMG cart, CPU CGB C/E: dot 352 | AGS less `inc b`; mooneye `stat_irq_blocking` [Cgb] excludes 354, wilbertpol's 362 | pinned two-sided given the AGS |
| DMG, MGB: line 153, dot 396 | gbmicrotest `poweron_stat_*` (17), `poweron_ly_*` (5), `poweron_oam_*` (13); `display_startstate` dmg08 rows; `boot_hwio-dmgABCmgb` STAT and LY | pinned two-sided |
| SGB, SGB2: line 153, dot 396, for every header | `obs_trace <rom> sgb 1 --dump 0`; `sgb-header-probe.tsv` (98 runs) | oracle only |
| DMG0: line 145, `p` in `(90, 260]` | Pan Docs LY `$91`, STAT `$81`; `boot_hwio-dmg0` STAT `$83` at 1138, LY `$01` at 1189 | pinned two-sided, 42 grid positions wide |
| DMG0: `p` 178 (dot 172) | oracle `dmg0` | oracle only |
| Nintendo DMG cart hand-off per header | `dmg-cart-header-sweep.tsv` | oracle only |
| DIV phases and counter values (S3) | the rows of S3 | as in S3 |
| DMG counter mod 512 through the serial clock | `boot_sclk_align-dmgABCmgb` (IF at counter `$BC00`); fails on `dmg0`, `sgb`, `cgb`, `agb` as on hardware | pinned two-sided, given the serial edge |
| SGB counter as a function of the header | `boot_div-S` (`$D860`), `boot_div2-S` (`$D850`); `sgb-header-probe.tsv` | two headers pinned; the function oracle only |
| CPU registers, non-Nintendo DMG cart, every model | mooneye `boot_regs-*` (7) and the wilbertpol set (6), all passing; Pan Docs tables | pinned |
| CPU registers, CGB cart | Pan Docs table; oracle | document; no row |
| I/O page, kinds 1 and 2 (S6) | `boot_hwio` masks (7 ROMs), `fexx_ffxx_dumper_{dmg08,cgb}.bin` `FF00-FF7F` | pinned, except the cells listed in S6 |
| I/O page on CPU CGB E / AGB with a CGB cart; DMG0 DMA, OBP0, OBP1; IE on colour models with a DMG cart | oracle (`io-handoff.tsv`) | oracle only |
| CGB wave RAM `00 FF` × 8 | `fexx_ffxx_dumper_cgb.bin` `FF30-FF3F` | pinned (capture) |
| DMG and SGB wave RAM bytes | seeded power-on contents in the oracle; one captured unit differs | oracle only (the generator) |
| DMG WRAM stripe rule and rates | `wram_dumper_dmg08.bin` | measured |
| CGB WRAM stripe rule, inverted columns, rates | `wram_dumper_cgb.bin` | measured |
| CGB HRAM parity densities; HRAM residue extents | `fexx_ffxx_dumper_cgb.bin`, oracle image | measured; residue pinned |
| AGB WRAM A7 densities, OBJ palette A1 densities | oracle images only | oracle only |
| DMG OAM after boot | `fexx_ffxx_dumper_dmg08.bin` `FE00-FE9F` | one unit |
| CGB VRAM, WRAM bank 2 residue | `vram_dumper_cgb.bin`, `wram_dumper_cgb.bin`, byte-identical in the oracle | pinned |
| DMG logo tile map left clear | contradicted by `vram_dumper_dmg08.bin` | kept (README open evidence) |
| Compatibility palettes per header | oracle sweep = `boot/cgb_palettes.inc` (282 / 282) | black-box, pinned by observation |

### Oracle-only behaviours and what would settle them

| Behaviour | What settles it |
|---|---|
| AGB CGB-cart hand-off 4 dots after CPU CGB C | the `display_startstate` `stat*` ROMs on an AGB: predicted 84 for every `_1` ROM (samples at `p` 258 / 262), where CPU CGB C reads 87 |
| CPU CGB C DMG-cart hand-off 4 dots before the AGS (settled by wilbertpol `stat_irq_blocking` [Cgb], de-bias item 2) | gbmicrotest `002-vram_locked` built with DELAY 588 on a CPU CGB C: predicted 84 (line 0 `p` 2, CPU CGB C's dot of mode 0) where the AGS reads 86; 86 there would put the `inc b` before the last LCD wait and the CGB value at 362 |
| CPU CGB E equal to CPU CGB C | the `display_startstate` `stat*` ROMs on a CPU CGB E |
| SGB, SGB2 position | the `poweron_stat_005/006/007` ladder on an SGB **Settled 2026-12-12** by the dumped SGB boot ROMs run from power-on: line 153 dot 136 plus the send phase ([final-debias](final-debias.md#boot-4-5-6-7-9-the-hand-off-against-the-dumped-boot-roms)). |
| SGB, SGB2 counter as a function of the header | the official SGB boot ROM run as a black box over the headers of `sgb-header-probe.tsv` (`examples/probe_handoff.rs` on `sgb`); or `boot_div-S`-style ladders on an SGB built with three or four of them (`$140 = $FF`; `$140-$141 = $FF $FF`; `$104 = $01`) **Settled 2026-12-12**: the dumps over 600 random headers; only the send time mod 8 M-cycles reaches the hand-off (`sgb_send_phase`). |
| DMG0 position inside `(90, 260]` | a `poweron_stat`-style ladder on a DMG0 **Settled 2026-12-12**: the DMG0 dump hands off at line 145 dot 92. |
| CGB-cart CPU registers (D `$FF`, E `$56`, L `$0D`; B `$01` on AGB) | a `boot_regs`-style ROM with the CGB flag set, on a CPU CGB C, E and an AGB **Settled 2026-12-12**: the three colour dumps hand these off (`cgb_boot_rom_hands_off_like_the_direct_install`). |
| CGB-cart I/O page on CPU CGB E and AGB (RP `$2E` on E) | `fexx_ffxx_dumper` on a CPU CGB E and an AGB The registers the dumps write are settled by them (2026-12-12); the rest are power-on values no dump touches. |
| DMG0 DMA, OBP0, OBP1 `$FF` | `boot_hwio-dmg0` with the wilbertpol masks (DMA, OBP0, OBP1 checked) on a DMG0 2026-12-12: no dump writes them; DMA follows Pan Docs' `$FF`, OBP0/OBP1 stay a choice (Pan Docs: uninitialised). |
| IE `$00` with a DMG cart on the colour models (bit 0 settled, de-bias item 10) | a `boot_hwio-C` build with the IE read the DMG variants have, on a CGB 2026-12-12: no dump writes IE; Pan Docs gives `$00`. |
| DMG and SGB wave RAM bytes | per-unit power-on contents: more `fexx_ffxx_dumper` runs (DMG units, an SGB) could pin a statistic, never the bytes |
| Nintendo-licensee DMG carts (DIV and PPU per header) | the official CGB boot ROM run as a black box over the same headers (`examples/probe_handoff.rs`), or hardware reads of a few sums **Settled 2026-12-12**: `tests/bootrom.rs` runs the official colour dumps over every palette path. |
| DIV of the `$00`-licensee DMG cart on CPU CGB C (step 33; the licensee cost settled through the CGB-flagged rows, de-bias item 13) | a `boot_div`-style ladder with old licensee `$00` on a CPU CGB C |
| AGB WRAM and OBJ palette densities | option 2: `wram_dumper` on an AGB, `cgb_objp_dumper` on a CPU CGB C |
| DMG0 ® tile in VRAM (now left clear per Pan Docs, de-bias item 16) | a `vram_dumper` run on a DMG0 |

### Families: rows predicted and not

- **`gambatte/display_startstate`** (14 rows: 12 ROMs, `ly` and `irq` on
  both models): all 14. The two `irq` rows read `E1`: VBlank rose on line
  144 of the boot's last frame and nothing cleared it; no STAT source is
  enabled.
- **The captures.** Statistics reproduce from the counts by construction.
  Residue reproduces byte for byte in the oracle except `vram_dumper_dmg08`
  `$9904-$9910` and `$9924-$992F` (kept, above).
- **The AGS readings** in gbmicrotest sources (14 note lines in the AGS
  sections of `002-vram_locked.s` and `000-oam_lock.s`): all agree except
  the LY half of "0 - stat 10000001 ly 10010101" (LY `$95` at DELAY 0),
  which contradicts the same file's "0 - ly reads as 148" and every other
  note; read as a note from another build.
- **gbmicrotest `poweron_*`** (66 ROMs): the 17 STAT, 5 LY and 13 OAM rows
  are predicted; the OAM "open" rows also need the byte at `$FE35` not to be
  `$FF`, which is power-on OAM (the capture's unit has `$62`), not timing.
  The 9 VRAM rows hold but bound the DMG VRAM read lock (`(78, 82]` on an
  ordinary line) rather than the hand-off. The 3 DIV rows are in S3; the
  other 22 are register values (Pan Docs' DMG column; this unit reads OBP0
  and OBP1 as `$FF`, which Pan Docs calls uninitialised).
- **mooneye `boot_div-*`** (6 ROMs): predicted by S3; the two SGB headers
  through the oracle's header-dependent model only. `misc/boot_div-cgb0`
  is for CPU CGB 0, which is not a modelled revision; it fails on `cgb` as
  its header says it fails on CGB ABCDE.
- **mooneye `boot_regs-*`** (7 ROMs, and the 6 wilbertpol ones with the
  same asserts): all predicted by S5's registers; all pass in the oracle on
  their verified models.
- **mooneye `boot_hwio-*`** (4 ROMs, and wilbertpol `boot_hwio-G`,
  `misc/boot_hwio-S`, `misc/boot_hwio-C`): all predicted by S6 and passing
  in the oracle on their verified models. Their timing reads (DIV, STAT,
  LY in `-dmg0` and `-dmgABCmgb`) are the four rows added to
  `handoff-rows.tsv` and the two DIV rows of S3; IF reads `$E1` in all.
- **mooneye `serial/boot_sclk_align-dmgABCmgb`**: predicted by the DMG
  counter `$ABCC` with a serial edge on counter bit 8 (S3); pass and fail
  on the six modelled models match its header.
- **The I/O captures** (`fexx_ffxx_dumper_{dmg08,cgb}.bin` `FF00-FF7F`):
  every kind 1 and 2 value reproduces (S6); OCPD is power-on contents.
- **The boot ROM run** (`tests/bootrom.rs`, `examples/probe_handoff.rs`): not
  run; the official boot ROM files are outside this session.
- **`golden_fingerprint`, `golden_seed_sweep`**: they pin the seeded
  generator's exact bytes, which no capture determines; under option 1 the
  generator is kept and they hold as long as its draws are unchanged.

### Open

- No task in the plan is marked fable; none was skipped for that reason.
- Task 5 inputs found in the sources: `wram_dumper` needs an MBC5 cart with
  32 KiB RAM (header `$147 = $1B`, `$149 = $03`); the `fexx` dumpers an MBC1
  with RAM (`$03`, `$01`); `cgb_objp_dumper` sets OCPS to `$80` and reads
  OCPD, writing each byte back to step the auto-increment (a read does not),
  64 bytes in order. A checklist entry the sources do not give: power-off
  time and temperature (Pan Docs: the patterns depend on "factors such as the
  ambient temperature").
- The second CGB unit's published bitmap named in the evidence map is a web
  page; not reachable here.
- The SGB counter function (S3) has no mechanism. It is outside the
  removed boundary (the preparation commit removed only the colour models'
  hand-off dot, `Model::cgb_lcd_phase_dots`), so it stays as it is; G8 runs
  the corpus and fuzz ROMs on `sgb` and `sgb2`, so any rewrite of it must
  match the oracle on those headers at least. Probing the oracle over more
  headers (the commands below) is the only way to fit it here, and such a
  fit stays oracle only.
- The APU's internal state at the hand-off (S6, last paragraph) is outside
  the removed boundary and was not specified.

### Commands relied on

```sh
O=~/.cache/slopgb-oracle/obs_trace
# hand-off position, DIV, registers (handoff-oracle.tsv): per-M-cycle records
$O <rom> <model> 1 --dump 0          # model: dmg0 dmg mgb sgb sgb2 cgb cgbe agb
# memory images (VRAM, WRAM, HRAM, palettes) read out of the state file
$O <rom> <model> 1 --save-at 0 <state>
# roms: gambatte/display_startstate/stat_1_cgb04c_out87.gbc, stat_1_dmg08_out85.gb,
#   mts misc/boot_div-cgbABCDE.gb, acceptance/ppu/stat_irq_blocking.gb,
#   gbmicrotest/004-tima_boot_phase.gb, and crafted carts (a dmg-acid2 logo,
#   jp $0150, jr -2; header fields as in the sweep)
sha256sum ~/.cache/slopgb-test-rom-src/gambatte/test/hwtests/*.bin

# second pass (S3 counter, S6, the mooneye boot families)
# position and counter: F0 from the first LY change in the M records
# (line L p 2, or line 153 p 6 for the change to 0), counter = (DIV+1)*256 - 4*step
$O <rom> <model> 1 --dump 0
# I/O page: crafted cart, ldh a,(c) for c = 0..$7F then ld a,($FFFF); first read of each FFxx
$O iodump.gb <model> 1 --dump 0      # carts: DMG old licensee $00; CGB flag $80 and $C0;
                                     # Nintendo licensee $01 with title sums $01/$43/$58; licensee $33 "01"
# mooneye verdict: last CPU step of frame 59 holds B-L = 03 05 08 0D 15 22 (pass) or 42 x6 (fail)
$O <mooneye rom> <model> 60 --dump 59
# roms: mts acceptance/boot_hwio-{dmg0,dmgABCmgb,S}, misc/boot_hwio-C, boot_regs-*,
#   misc/boot_regs-{cgb,A}, boot_div-*, misc/boot_div-*, serial/boot_sclk_align-dmgABCmgb;
#   wilbertpol boot_hwio-G, misc/boot_hwio-{S,C}, boot_regs-dmg, misc/boot_regs-*
# SGB probe: header all zero except the logo, one change at a time, no checksum fix-up
$O sgbprobe.gb sgb 1 --dump 0; $O sgbprobe.gb sgb2 1 --dump 0
xxd -s 0x100 -l 0x80 ~/.cache/slopgb-test-rom-src/gambatte/test/hwtests/fexx_ffxx_dumper_{dmg08,cgb}.bin
```

The bracket arithmetic (`handoff-rows.tsv`), the capture statistics
(`capture-stats.tsv`), the I/O comparison (`io-handoff.tsv`) and the SGB
probe (`sgb-header-probe.tsv`) were computed by short scripts over these
outputs and the capture files; each TSV's header names its columns.


### Clean-room record

Specification (15a0f244) and implementation (afbf59d2) ran as separate sandboxed sessions with no access to the ported `Model::cgb_lcd_phase_dots` body, its history or any emulator source tree; the specification session read nothing under `crates/`. The preparation commit (fc42a278) deleted the two hand-off literals and the quoted `initstate.cpp` expression, but the implementer's base kept the port's expected values in `model_tests.rs` (`144 * 456 + 164 + 0x7DC`, and `+ 4` on the AGB: the upstream expression's shape plus this project's DMG-cart tail) with a comment giving the same decomposition, a contract comment ("less `0x7DC` dots for a CGB-flagged cart; the AGB lands a few dots after the CGB"), and the derived positions, without upstream attribution, in `docs/hardware-state/ppu-timing.md` ("Post-boot LCD phase"), `tests/bootrom.rs`, `interconnect_tests/boot.rs` and `hardware-pass-plan.md`. The session replaced those expected values with tests on the bracketing rows. The audit (2026-12-07) compared the new code with the port and with gambatte `initstate.cpp` `setPostBiosState` and SameBoy's colour boot ROM source. The CGB-cart position `144 * 456 + 164` and the AGB's 4 dots coincide with gambatte's video-position expression: the first is forced from both sides by the `display_startstate` cgb04c rows, the second derived from Pan Docs' `inc b` and mooneye `boot_div-A` (no PPU row compares the AGB with the CGB directly). The 2012-dot DMG-cart tail has no upstream counterpart. The sum-of-increments structure follows specification S1, which derived it and named its alternatives; no expression, name or comment text was copied. Verdict PASS-WITH-CHANGES, the changes being this record and the bound convention of `handoff-rows.tsv` in the row-table list (its lower bounds are inclusive).

**Task 1, decided: kept as rounded constants.** The `ram_init.rs` constants are rounded figures, not
exact ratios of the capture counts (recomputed: `DMG_WEAK_FLIP` 2425 against
2448, `CGB_FALL` 1087/1091, `CGB_RISE` 89/85, `CGB_HRAM_EVEN` 19595/19757,
`CGB_HRAM_ODD` 44958/44932). Making them exact moves the golden, which the
accuracy bar forbids, so they stay as they are, measured statistics rounded
when they were first written; the power-on-stats example is not added.
Task 3 rewrote the provenance comments as measurement citations (unit, what
was dumped), task 5 added the dumper ROM sources and the capture checklist
under `roms/capture/power-on-dump/`, and task 4 is optional and not done.

### De-bias: ROM-source analysis

Done 2026-12-08 by the implementation role, in the clean room. Each
oracle-only item of this plan (the table "Oracle-only behaviours", the
oracle-only cells of S2-S6 and the code comments marked so), plus the
README's open item on the DMG logo tile map, was switched off or moved in a
scratch copy (`DEBIAS=<key>=<value>` switches in `target/debias-src`,
never in the tree) and run through the gbtr census
(`SLOPGB_REQUIRE_ROMS=1`, default profile), against an unmodified census of
this tree (7199 rows pass, plus the 5 `demo` rows). Mutations that touch
disjoint models ran together and were told apart by the census key's model
and, on the colour models, by the failing ROM's header (CGB flag, licensee).
The golden fingerprint covers `[Dmg]` and `[Cgb]` only; its changed lines
were taken with `SLOPGB_GOLDEN=capture` in the scratch copy. The `mooneye`
test family is inside the census (`mooneye2022`, `wilbertpol`).

| # | Item | Mutation | Census rows that fail | Verdict | Change |
|---|---|---|---|---|---|
| 1 | AGB hand-off 4 dots after CPU CGB C | AGB PPU 4 dots earlier, both carts | 0; `tests/bootrom.rs` `agb_hand_off_of_a_dmg_cart_matches_the_ags_notes` fails (LY 153 at 475 `nop`s, the AGS note says 0) | hardware (DMG cart, AGS notes); CGB cart derived | comment |
| 2 | CPU CGB C DMG-cart hand-off 4 dots before the AGS | CPU CGB C / E DMG cart 4 dots later, AGB CGB cart 4 earlier (the `inc b` moving the divider only) | 1: wilbertpol `acceptance/gpu/stat_irq_blocking` [Cgb]; golden 13 `[Cgb]` lines | hardware, now two-sided | test, comment |
| 3 | CPU CGB E equal to CPU CGB C | CgbE 4 dots later; 4 earlier (two runs) | 0 of 170 `[CgbE]` | hardware by document; rows undecided | none |
| 4 | SGB, SGB2 position | 4 dots later; 4 earlier | 0 of 320 | artefact (the DMG value reused); undecided | none |
| 5 | SGB counter as a function of the header | zero-bit count fixed at `boot_div-S`'s 443 | 2: `boot_div2-S` [Sgb], [Sgb2] | hardware for the two headers; the per-bit law from the boot ROM's loop | none |
| 6 | DMG0 position 178 in `(90, 260]` | 4 dots later; 4 earlier | 0 of 64 `[Dmg0]` | artefact (the window's midpoint); undecided | none |
| 7 | CGB-cart CPU registers | DMG-cart DE, HL kept | 0 | hardware by document; no row | none |
| 8 | CGB-cart I/O page on CPU CGB E, AGB (RP) | RP bit 4 read as on CPU CGB C | 0 | undecided ([small-items](small-items.md)'s register) | none |
| 9 | DMG0 DMA, OBP0, OBP1 `$FF` | `$00` | 0 | DMA by document; OBP undecided | none |
| 10 | IE `$00` with a DMG cart on the colour models | IE `$FF`; then IE `$FE` | `$FF`: 15 (below); `$FE`: 0 | hardware for bit 0; bits 1-7 undecided | none |
| 11 | DMG and SGB wave RAM bytes | all `$00` on DMG, MGB, SGB, SGB2 | 0; golden: `utils/dump_boot_hwio` [Dmg] only | power-on contents; undecided by nature | none |
| 12 | Nintendo-licensee DMG carts (DIV, PPU per header) | no palette-set or logo-map tail; unmatched-sum search cost | 0: no ROM in either bundle has a Nintendo licensee | undecided by rows | none |
| 13 | Licensee `$00` one M-cycle longer than `$33` | `$00` check as short as `$33`'s | 12 `[Cgb]` (below); golden 41 `[Cgb]` lines | hardware | comment |
| 14 | AGB WRAM densities | unbiased noise | 0; `[Agb]` is not in the golden | undecided (option 1/2) | none |
| 15 | OBJ palette RAM densities | unbiased noise | 0; golden 3 lines (`scx_during_m3_spx2*` [Cgb]) | undecided (option 1/2) | none |
| 16 | DMG0 ® tile in VRAM | tile `$19` left clear on DMG0 | 0; `[Dmg0]` is not in the golden | artefact | **changed** |
| 17 | DMG logo tile map left clear (README) | map rows written: DMG; MGB; DMG0 | DMG 14 (below), golden 3858 `[Dmg]` lines; MGB 0; DMG0 0 | artefact pinned by emulator-drawn references | none |

**1, 2. The `inc b` and the PPU.** gbmicrotest `000-oam_lock.s` and
`002-vram_locked.s` carry AGS readings ("`<nops>` - `<value>`") of LY, STAT and
an OAM read after a DMG cart's hand-off; `tests/bootrom.rs` builds the same
kernel and asserts them on `Model::Agb`, so moving the AGB's PPU fails it while
no census row moves (the gbmicrotest matrix runs `[Dmg]` only). For the CPU CGB
C the two `stat_irq_blocking` builds decide. Round 2 enables every STAT source,
keeps LYC = LY from mode 2 through mode 3 and polls STAT in 8-M-cycle loops, so
a poll grid 32 dots wide meets the line starts at a phase fixed by the
hand-off; one phase lets the internal line drop and a second interrupt fire
(the failure dump has B = `$02`). Swept on `[Cgb]` from `p` 342 to 386 in the
scratch copy (`run_mooneye`, `SLOPGB_WILBERT=1` for the 2016 build): the mooneye
build fails at `p` 354 and 386 only, the wilbertpol build at 362 only. Both
enter through `nop; jp $150`; the wilbertpol one starts with `di` (1 M-cycle),
the mooneye one with `ld sp, DEFAULT_SP` (3), so its grid runs 8 dots earlier,
which is the 8-dot offset between the two failing phases. Both headers list
CGB as passing on hardware. The AGS notes put the AGB at 362; an `inc b` that
moved only the divider would put the CPU CGB C there as well, which the
wilbertpol row refuses; 358 passes both. Pan Docs' footnote ("an `inc b` is
the last operation to touch the flags") places it after every polling wait on
its own. How the port got there: one constant per model fitted to the same
rows; the 4 dots now follow from rows on both sides. The AGB CGB-cart position
(+4) still has no row of its own.

**3.** Pan Docs lists nine official boot ROMs, one CGB ROM after CGB0, so CPU
CGB E runs CPU CGB C's program; no census row sees a 4-dot move either way.

**4.** `boot_hwio-S` skips LCDC, STAT, LY (its `$FF40` mask `%00110101`), DIV
and wave RAM, so no SGB row reads the PPU position. The port copied the DMG
value ("SGB masks the LCD registers out and reuses the DMG value"). Pan Docs:
the SGB boot ROM waits four VBlanks after each packet, a tail synchronised to
the PPU and so the same for every header, as the oracle has it; its length is
not in evidence.

**5.** `boot_div2-S` differs from `boot_div-S` only in the global checksum
(`$14E-$14F`), "to expose hard-coded boot ROM durations"; both pass on SGB and
SGB2. A count fixed at `boot_div-S`'s fails `boot_div2-S` on both. The 4 T-cycles
per zero bit come from the SGB boot ROM's send loop (`sgb_header_zero_bits`)
and Pan Docs ("transferring a set bit one cycle faster"); the packets' checksum
byte makes the effect non-additive in the header bytes, which is what S3's
probe saw.

**6.** `boot_hwio-dmg0` reads STAT `$83` at M-cycle 1138 and LY `$01` at 1189;
nothing narrower exists. The port took the window's midpoint (66292).

**7, 9.** Pan Docs' CGB / AGB register columns give D `$FF`, E `$56`, H `$00`,
L `$0D` and B `$01` on the AGB (from the boot ROM disassemblies), and its I/O
table DMA `$FF` on the DMG0; OBP0 and OBP1 it calls uninitialised. No ROM
asserts them.

**10.** IE `$FF` fails mooneye `acceptance/halt_ime1_timing`,
`acceptance/reti_timing` and `acceptance/ppu/stat_irq_blocking` on `[Cgb]`,
`[CgbE]` and `[Agb]`, and the wilbertpol builds of the same three on `[Cgb]`
and `[Agb]` (each hangs). `acceptance/halt_ime1_timing` executes `ei` as its
first instruction and writes IE after it; `stat_irq_blocking` writes STAT,
`ei`, then IE; `acceptance/reti_timing` returns with `reti`. IF is `$E1` at the hand-off (`misc/boot_hwio-C`), so a set IE bit 0
dispatches the VBlank interrupt before the test has written IE. The headers
list CGB, AGB and AGS as passing: IE bit 0 is clear on hardware. IE `$FE`
moves no row, so bits 1-7 rest on Pan Docs (`$00`).

**11.** `WAVE_RAM_DMG` in `model.rs` is overwritten on every path: the DMG
family's wave RAM is not boot-written (`ram_init::boot_writes`), so
`GameBoy::init_ram` refills it from the power-on generator. The bytes are the
generator's draw at the pinned seed.

**12.** `palettes.rs` counts the colour boot ROM's own instructions for the
checksum search, the palette-set offset loop and the logo map; with the boot
ROMs present `tests/bootrom.rs` `cgb_boot_rom_hands_off_like_the_direct_install`
runs every palette ID against it (not here: `bootroms/` is outside the clean
room). No test ROM reaches these paths.

**13.** The licensee check runs for every cart, CGB-flagged ones included,
before the boot ROM switches the LCD on, so it moves the divider and not the
PPU. The 12 rows are the licensee-`$00` CGB-flagged gambatte ROMs
`div/start_inc_2` (DIV read 24 M-cycles in wants `$1F`, reads `$1E`),
`tima/tc00_start_2` and ten `sound/ch{1,2}_*_counter_timing_*` rows, whose
frame-sequencer phase follows DIV. gbmicrotest `004-tima_boot_phase` (AGS note,
a DMG cart, licensee `$00`) agrees mod 4 M-cycles. S1's wording ("precede the
last LCD wait") is loose: work done after the LCD is on and before a wait on
the PPU is absorbed by the wait and moves neither counter (whole frames
aside); only work before the LCD is switched on moves the divider alone.

**14, 15.** No capture in reach; the plan's option 1 or 2 decides.

**16.** Pan Docs, Power Up Sequence: "The DMG0 boot ROM also lacks the ®
symbol next to the Nintendo logo." The port installed the same tile data on
every DMG-family model. Now the DMG0 leaves tile `$19` clear
(`dmg0_boot_rom_leaves_no_trademark_tile`); the census is unchanged and the
golden has no `[Dmg0]` line. The oracle differential differs on `dmg0` in
VRAM `$8190-$819F` and wherever a ROM shows tile `$19` there. The 2026-12-08
decision ("follow evidence": exempt exactly the documented difference when the
census is unchanged) exempts it in `tests/oracle.rs` alone: `local_machine` pokes
the oracle's tile (`ORACLE_DMG0_TILE_19`) into this tree's DMG0 at power-on,
through the raw debug VRAM write, and fails the case if the tile there is not
clear, so the exemption ends when the difference does.

**17.** The 14 rows are `gambatte/scx_during_m3/old/{,offset_3/,revoffset_3/}scx_during_m3_{1..5}` [Dmg].
`scx_during_m3_1.asm` writes tile 1 and map columns 0-11 of rows 0-17 only,
then sets SCX to `$60` and `$C0` mid-line, which brings map columns 12-16 of
rows 8 and 9 (the logo's right end and the ® entry at `$9910`) on screen. The
reference PNGs are gambatte's frames (the bundle's howto: exact DMG shades,
gambatte's colour formula) drawn with no boot VRAM, while
`vram_dumper_dmg08.bin` holds the rows. The map stays clear on the whole
DMG family: writing it on the MGB or DMG0 alone, where no row looks, would be
a model predicate fitted to where the rows are.

Commands: `target/run_mut.sh <name> [libtest filter]` and
`target/run_golden.sh <name>` in the clone (gbtr binary of the scratch build,
census to `target/census/<name>.tsv`); the hand-off sweep
`DEBIAS=ppu_dmgcart_cgb=<d> [SLOPGB_WILBERT=1] run_mooneye <rom> cgb`.

## Tasks

```xml
<plan goal="post-boot and power-on data cited as measurements, reproducible from the captures">
  <task id="1" model="opus" deps="none" status="done: kept as rounded constants, see the clean-room record">
    <do>add the power_on_stats example that recomputes each ram_init statistic from a capture file</do>
    <test>ram_init_statistics_match_the_captures (ignored unless SLOPGB_CAPTURES names the directory holding the files): every constant equals the recomputed value</test>
    <done>all five memories reproduce from data</done>
  </task>
  <task id="2" model="opus" deps="none">
    <do>re-anchor the CGB/AGB hand-off dot on display_startstate rungs and the boot-ROM measurement; remove the quoted expression</do>
    <test>cgb_cart_handoff_is_line_144_dot_164: derived from the rungs in an evidence table, AGB four dots later</test>
    <done>model_tests and tests/bootrom.rs pass; no initstate reference in src/</done>
  </task>
  <task id="3" model="sonnet" deps="1" status="done">
    <do>rewrite the provenance comments in ram_init.rs, boot.rs, residue.rs, lib_tests and tests/gbtr/power_on.rs as measurement citations; update docs/hardware-state/power-on-ram.md's source table wording</do>
    <test>the provenance check finds no gambatte source-file name in these files</test>
    <done>gate green, golden untouched</done>
  </task>
  <task id="4" model="opus" deps="none" status="not done (optional)">
    <do>optional: generate the compatibility palette tables from the black-box extraction</do>
    <test>palette_choice_matches_for_every_header: all 256 checksums and the disambiguation letters give today's palettes</test>
    <done>tests/bootrom.rs palette comparison still passes where the ROM is present</done>
  </task>
  <task id="5" model="sonnet" deps="none" status="done: roms/capture/power-on-dump/">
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
