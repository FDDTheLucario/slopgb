# Small items: serial, OAM-bug triggers, mapper detection, bus corners, colour filter

Inventory at `433a06a0`. Blocks the relicense: **two lines do** (a quoted
gambatte expression in `serial.rs`, and the colour matrix in the frontend's
`postfx.rs`, whose weights are gambatte's). The rest is SameBoy (Expat) or
mooneye-gb (GPL-3.0-or-later). Shared rules: [README](README.md).

## Status (2026-12-08): replaced

Each item is small enough for one or two tasks; they share this file so the
index stays short. Paths are under `crates/slopgb-core/src/` unless noted.

## Items

| # | Mechanism | Where | From | Class | Hardware evidence | Status |
|---|---|---|---|---|---|---|
| 1 | Serial clock: DIV bit 7 (bit 2 fast) falling edges toggle a flip-flop, a bit shifts on its high→low toggle | `serial.rs:10-24, 43-49, 111-131, 140-144, 177-180` | SameBoy `timing.c` `GB_serial_master_edge`, field names | port | mooneye `serial/boot_sclk_align-dmgABCmgb`; `gambatte/serial` (82 rows: `serial/start_wait_read_if_*`, `serial/nopx*`, `serial/*late_div_write*`) | pinned two-sided |
| 2 | SC write: counter reset, a forced edge that shifts one bit of the old transfer, then store | `serial.rs:320-347` | SameBoy `memory.c` `GB_IO_SC` | port | unit tests that restate the source; no row named (candidates: `serial/start_wait_restart_read_if_*`, `start_wait_sc80_read_if_*`) | **gap** until task 1 confirms the rows |
| 3 | A gambatte completion formula quoted as a cross-check | `serial.rs:11, 19-21` | gambatte `memory.cpp` | **gambatte**, comment only | n/a | delete the quotation |
| 4 | OAM-bug write pattern on the internal cycle of CALL, CALL cc, RST and LD SP,HL | `cpu/execute.rs:773-797, 834-839` | SameBoy `call_a16`, `ld_sp_hl` | derived | Pan Docs `OAM_Corruption_Bug.md`; blargg `oam_bug/2-causes`, `3-non_causes`, `8-instr_effect` | to be confirmed per instruction by task 3 |
| 5 | Read-during-increase pattern only for rows 4-18, then the plain read pattern | `ppu/blocking.rs:74-97` | SameBoy v0.12.1 | derived | none: with the row guard removed the census, golden and mooneye are unchanged (probed 2026-12-07) | **gap**: unobserved, oracle-only |
| 6 | DMG OAM write in a line's first four dots glitches row 0 | `ppu/oam_bug.rs:76-91`; `ppu/blocking.rs:61-72` | SameBoy `write_high_memory` | derived | age `oam-write-dmgC` | pinned; re-cite |
| 7 | OAM bug suppressed while an OAM DMA runs | `interconnect/memory.rs:82-85` | none ("untested on hardware") | n/a | none | **gap, no evidence either way** |
| 8 | MBC30 = MBC3 with ROM over 2 MiB or RAM over 32 KiB | `cartridge.rs:229-233`; `cartridge/header.rs:60-62` | SameBoy `mbc.c` | derived | Pan Docs `MBC3.md` (MBC30); the sizes an MBC3 can address | follows from the documented limits; re-cite |
| 9 | MBC1 multicart = an 8 Mbit image with two or more logos | `cartridge.rs:73-79, 338-356` | mooneye-gb (the emulator) | derived | gbctr MBC1 multicart wiring; mooneye `emulator-only/mbc1/multicart_rom_8Mb` (pins the wiring, not the detection) | detection is a heuristic with no hardware side: write it from the cartridge layout |
| 10 | Interrupt check at the end of the opcode fetch, the fetched opcode discarded | `cpu/execute.rs:171-205` | named "mooneye-gb's `prefetch_next` model" | cross-check | mooneye `intr_timing`, `ei_sequence`, `ei_timing`, `rapid_di_ei`, `serial/boot_sclk_align` | pinned; drop the emulator's name |
| 11 | FEA0-FEFF on CPU CGB E and AGB echoes the address's high nibble | `interconnect/memory.rs:106-117` | SameBoy `GB_read_oam` beside Pan Docs | cross-check | Pan Docs "FEA0-FEFF range" (by revision) | documented; re-cite |
| 12 | RP bit 4 reads clear on CPU CGB E | `interconnect/memory.rs:347-357` | SameBoy `GB_IO_RP` | derived | none | **gap** |
| 13 | CGB WRAM is off the cartridge bus | `interconnect/memory.rs:57-67` | SameBoy `bus_for_addr` | derived | the CGB schematic; `gambatte/oamdma` WRAM-source rows | covered by [oam-dma.md](oam-dma.md)'s bus map |
| 14 | "DMG on GBC LCD" colour filter | `crates/slopgb/src/postfx.rs:105-123` | comment says SameBoy; the weights equal gambatte's `gbcToRgb32` as printed in the ROM bundle's howto | **gambatte-shaped**, formula | none: a display preference, not hardware behaviour | decision below |
| 15 | Camera exposure stage | `cartridge/camera.rs:134-150` | AntonioND's technical document (an emulation model) | derived from a document | the M64282FP datasheet for the sensor; no measurement | not an emulator port; noted, no task |

Items 4-6 cite SameBoy for patterns that Pan Docs documents; they are
mostly re-citations once task 3 has checked each instruction against the
blargg tests.

Item 14: the filter is cosmetic, so the gate does not constrain it. Either
(a) keep the formula and cite the howto, which documents it as the suite's
colour conversion (the test harness needs the same formula for a different
reason: its reference images are encoded with it), or (b) replace it with a
matrix computed from published measurements of the CGB panel's primaries.
(b) would remove the last gambatte-shaped expression from shipped code, but
it changes frontend code and the picture.

**Decision (2026-12-07): (a).** The user's rule is that the rederivation
makes no code change in the frontend (`crates/slopgb`, `slopfp`,
`slopscript`, `slopcam`, `slopgb-plugin-host`), which must build and pass
unmodified. The formula stays byte-identical and its comment cites the
howto's "Screenshot Colors" table, which publishes it. The implementation
session does not touch `postfx.rs` or `postfx_tests.rs`.

## Evidence map

The table's last two columns are the evidence map. The gaps are items 2
(until task 1 confirms its rows), 5, 7 and 12; items 4, 6, 8, 10, 11 and 13
need re-citation only.

## Acceptance

The [gate](README.md#acceptance-gate). Specific: oracle differential over
`gambatte/serial`, `blargg/oam_bug`, age `oam-*`, and a serial fuzzer (SC
and SB writes and DIV writes at random M-cycles, both clock rates) for items
1-2; an OAM-bug fuzzer (every opcode with HL, SP, BC, DE in FE00-FEFF at
every dot of mode 2) for items 4-6; cartridge header tables for 8-9.

## Clean-room procedure

Allowed: Pan Docs `Serial_Data_Transfer_(Link_Cable).md`,
`OAM_Corruption_Bug.md`, `MBC3.md`; gbctr (MBC1, serial); blargg's oam_bug
sources and readme; hwtests `serial/`; the DMG schematic's serial cells.
Forbidden: SameBoy `Core/timing.c`, `memory.c`, `sm83_cpu.c`, `mbc.c`;
mooneye-gb's emulator source (its test suite is allowed); the ported ranges
above.

## Design

- **Serial.** The shift clock is a divide-by-two of a DIV-bit falling-edge
  stream, and an SC write resets the divider. Both statements are to be
  derived from the `serial/start_wait*` rungs (completion time against DIV phase at
  the write) and the `serial/*late_div_write*` rows, which give the two-sided
  brackets; the forced-edge glitch bit is kept only if a row or the
  schematic supports it, otherwise it is oracle-only.
- **OAM-bug triggers.** A table `opcode → (M-cycle, which register is on the
  address bus, read/write/none)` from gbctr's per-instruction bus tables;
  the corruption fires when that value is in FE00-FEFF during mode 2. The
  per-instruction special cases then need no upstream citation.
- **Detection heuristics.** Written from what the cartridges are: an MBC3
  header whose sizes exceed the MBC3's address lines; an MBC1 image whose
  16th bank starts a second game (logo at the documented offset).

## Migration

Each item lands on its own, in place, through the full gate. Only the
serial rewrite needs a temporary switch (`SLOPGB_SERIAL=port`) for its
differential; the serial clock's part of the save-state stream keeps loading;
if its layout is unchanged no version bump is needed.

## Specification

The specification session was stopped before it wrote this section; its
result is the tables in [small-items/](small-items/):

| Table | Items |
|---|---|
| `serial-rows.tsv`, `serial-probes.tsv` | 1-3: the serial clock, its DIV tap, the SC-write and DIV-write edges |
| `mbc1-multicart-detection.tsv`, `mbc3-bank-width.tsv` | 8-10: MBC1M and MBC30 detection |
| `fexx-reads.tsv`, `ff56-reads.tsv` | 11-13: FEA0-FEFF and FF56 reads (task 5, done) |

Items 4-7 (the OAM bug and the CPU's internal-cycle bus value) were
specified by the implementation session from Pan Docs, gbctr and its own
oracle probes (`oam-bug-probes.tsv`, `mutation-census.tsv`).

Oracle only (no hardware row pins the detail): the extra shift an FF02
write takes when the toggle is high; the CALL, RST and LD SP,HL
internal-cycle bus value; the OAM read-increase row bounds; the operands of
the DMG line-start row-0 write (age `oam-write-dmgC` pins only that the
glitch exists); item 12, the RP (FF56) bit 4 reading clear on CPU CGB E
(`ff56-reads.tsv`; capture note: read FF56 on a CPU CGB E with a
CGB-flagged cart, after writing `$00`, `$C0` and `$FF`, and record the
byte; the CPU CGB C and AGB values `$3E` / `$FE` are the comparison).

### Clean-room record

Specification (4e306ae5) and implementation (6b60a535) ran as separate sandboxed sessions with no access to the ported code, its history or any emulator source tree. Their transcripts show no read outside the clone, the evidence caches and oracle runs. The specification session was stopped before it wrote its prose section, so the specification is the six tables in `small-items/`: serial rows and probes, the MBC1M and MBC3 tables, and the FEA0-FEFF and FF56 reads. The OAM-bug items 4-7 were specified by the implementation session from Pan Docs, gbctr and its own oracle probes (`oam-bug-probes.tsv`). The implementer's base (432b2d58) kept no upstream quote, but its kept unit tests carried the port's expected values: the serial clock tests, including the SC-write forced shift; the CALL, RST and LD SP,HL bus events; and the MBC1M and MBC30 detection tests. The plan's inventory also states each ported mechanism in one line. The audit (2026-12-07) found the new code behaviour-identical to the port, as the oracle differential requires, with a different decomposition and names. The serial clock follows the die trace's toggle (COTY) and keeps the v1 save-state bytes, recovered from oracle `--save-at` files. The read-during-increase pattern and bounds and the MBC30 limits are Pan Docs'; the MBC1M logo check and the internal-cycle bus value are gbctr's. The line-start row-0 operands are oracle probes, marked oracle only. No gambatte formula or SameBoy name remains in the new code. The session's frontend colour-filter edit, a matrix fitted to one Pan Docs swatch, was dropped at landing: under decision (a) `postfx.rs` keeps its formula byte-identical and cites the howto's "Screenshot Colors" (36406b1c). Verdict PASS-WITH-CHANGES, the changes being this record, a specification section pointing to the tables, and task 6's text.

Items 11-13 (task 5) are done: the comments cite Pan Docs and the CGB schematic, and item 12 is oracle-only with a capture note.

## Tasks

```xml
<plan goal="re-anchor or rewrite the small ported items on documents and rows">
  <task id="1" model="opus" deps="none">
    <do>serial: mutation census of the SC-write forced edge and the divider reset; serial fuzzer against the oracle</do>
    <test>serial_fuzz_matches_oracle on the unmodified tree; the rows moved by each mutation listed</test>
    <done>item 2 is pinned by named rows or marked oracle-only</done>
  </task>
  <task id="2" model="opus" deps="1">
    <do>rewrite the serial clock from the start_wait and late_div_write rungs and the schematic; remove the SameBoy field names and the quoted gambatte formula</do>
    <test>serial evidence table: (SC write DIV phase) -> (IF rise M-cycle) for each rung, both clock rates</test>
    <done>differential clean on gambatte/serial and the fuzzer; gate green</done>
  </task>
  <task id="3" model="opus" deps="none">
    <do>OAM bug: build the opcode bus table from gbctr and check every entry against blargg oam_bug and an opcode fuzzer; mutation census of items 5-7</do>
    <test>oam_bug_trigger_table_matches_oracle: every opcode at every mode-2 dot corrupts the same rows as today</test>
    <done>items 4-6 cite Pan Docs, gbctr and blargg rows only; item 7 recorded with its census result</done>
  </task>
  <task id="4" model="sonnet" deps="none">
    <do>rewrite MBC30 and MBC1-multicart detection from the documented cartridge limits and layout; drop the emulator names from cartridge.rs and cpu/execute.rs</do>
    <test>header table tests: MBC3 sizes at and above the limits; an 8 Mbit image with a logo at bank $10 and one without</test>
    <done>the mapper game tests and mooneye emulator-only/mbc1 pass</done>
  </task>
  <task id="5" model="sonnet" deps="none" status="done">
    <do>re-cite items 11 and 13 to Pan Docs and the schematic; record item 12 as oracle-only with a capture note (read FF56 on a CPU CGB E)</do>
    <test>the provenance check finds no upstream identifier in interconnect/memory.rs</test>
    <done>gate green</done>
  </task>
  <task id="6" model="sonnet" deps="none">
    <do>colour filter: decided (a), done by the parent: the formula stays, its comment cites the howto; no session task</do>
    <test>none: postfx.rs and postfx_tests.rs stay byte-identical in code</test>
    <done>frontend tests pass unmodified; the comment cites the howto's "Screenshot Colors"</done>
  </task>
</plan>
```

6 steps: 3 opus, 3 sonnet; no fable. All independent except 2 after 1.

## Risks and size

- The serial forced-edge bit and RP bit 4 may stay oracle-only.
- Size: **S** each, **M** together.
