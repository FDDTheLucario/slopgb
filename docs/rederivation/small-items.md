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
| 13 | CGB WRAM is off the cartridge bus | `interconnect/memory.rs:57-67` | SameBoy `bus_for_addr` | derived | Pan Docs `OAM_DMA_Transfer.md` (OAM DMA bus conflicts); `gambatte/oamdma` WRAM-source rows | covered by [oam-dma.md](oam-dma.md)'s bus map |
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

Oracle only (no hardware row pins the detail), as first specified: the
extra shift an FF02 write takes when the toggle is high; the CALL, RST and
LD SP,HL internal-cycle bus value; the OAM read-increase row bounds; the
operands of the DMG line-start row-0 write; item 12, the RP (FF56) bit 4
reading clear on CPU CGB E (`ff56-reads.tsv`; capture note: read FF56 on a
CPU CGB E with a CGB-flagged cart, after writing `$00`, `$C0` and `$FF`,
and record the byte; the CPU CGB C and AGB values `$3E` / `$FE` are the
comparison). The de-bias pass below re-examines each against the ROM
sources, the die trace, gbctr and Pan Docs; what stays oracle only after it
is listed in its summary table.

### Clean-room record

Specification (4e306ae5) and implementation (6b60a535) ran as separate sandboxed sessions with no access to the ported code, its history or any emulator source tree. Their transcripts show no read outside the clone, the evidence caches and oracle runs. The specification session was stopped before it wrote its prose section, so the specification is the six tables in `small-items/`: serial rows and probes, the MBC1M and MBC3 tables, and the FEA0-FEFF and FF56 reads. The OAM-bug items 4-7 were specified by the implementation session from Pan Docs, gbctr and its own oracle probes (`oam-bug-probes.tsv`). The implementer's base (432b2d58) kept no upstream quote, but its kept unit tests carried the port's expected values: the serial clock tests, including the SC-write forced shift; the CALL, RST and LD SP,HL bus events; and the MBC1M and MBC30 detection tests. The plan's inventory also states each ported mechanism in one line. The audit (2026-12-07) found the new code behaviour-identical to the port, as the oracle differential requires, with a different decomposition and names. The serial clock follows the die trace's toggle (COTY) and keeps the v1 save-state bytes, recovered from oracle `--save-at` files. The read-during-increase pattern and bounds and the MBC30 limits are Pan Docs'; the MBC1M logo check and the internal-cycle bus value are gbctr's. The line-start row-0 operands are oracle probes, marked oracle only. No gambatte formula or SameBoy name remains in the new code. The session's frontend colour-filter edit, a matrix fitted to one Pan Docs swatch, was dropped at landing: under decision (a) `postfx.rs` keeps its formula byte-identical and cites the howto's "Screenshot Colors" (36406b1c). Verdict PASS-WITH-CHANGES, the changes being this record, a specification section pointing to the tables, and task 6's text.

Items 11-13 (task 5) are done: the comments cite Pan Docs, and item 12 is oracle-only with a capture note.

### De-bias: ROM-source analysis

State date 2026-12-08, implementation session. Each item below was oracle
only, or rested on an oracle probe, after the clean-room pass. Method: switch
the behaviour off (or to a named alternative) in a scratch copy, run the gbtr
census (`SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=<file>`, golden skipped)
and diff it against the unmodified tree's 7199 passing rows; then read the
moving rows' sources (gambatte `test/hwtests`, age `src/`, mooneye; blargg's
`oam_bug` ships no source in the bundle, so its test lists are the ROMs'
strings) and the die trace (furrtek DMG-CPU-Inside, DMG-CPU-B). Probes are
in [small-items/mutation-census.tsv](small-items/mutation-census.tsv)
(the rows dated 2026-12-08).

**D1. SC write in the toggle's high half (item 2; `Serial::write_sc`).**
Rows: none. With the edge removed (no shift, no count) and with the edge
shifting SB uncounted the census is unchanged. What the ROMs measure:
hwtests `serial/start_wait_*` start a transfer from the serial interrupt
(SC=$81 at DIV-counter $BC44 on dmg08) and read IF one M-cycle either side
of a completion. `start_wait_restart_*` restarts at $C434, eight tap falls
after the start, so the toggle is low: no edge, and the 16 falls to $D400
show the counter restarted. `start_wait_stop_read_if_1` and
`start_wait_sc80_read_if_1` write SC=$01 / $80 at $CBFC: fifteen falls
after the start, toggle high, seven bits counted, one M-cycle before the
16th fall; they read IF clear, so the write's edge does not complete the old
transfer (`_2`, written at $CC00, read it set). No row reads SB after such a
write or times a transfer it starts. How the port got there: it applied the
counter reset and then the edge as two events, so the edge counted toward
the new transfer (completion 14 falls after the write). That satisfies the
`_1` rows through the order of two statements, not through a mechanism.
Derivation: on the die trace (`6_SERIAL_LINK`) the FF02 write decode UWAM
drives COTY's reset and, through CARO = UWAM AND RESET2, the reset of the
four counter flip-flops (CAFA, CYLO, CYDE, CALY) for the whole strobe;
ETAF and CULY (SC bits 7 and 0) latch at the strobe's end. COTY falling
raises CAVE (inverting mux on SC bit 0) and DAWA = CAVE OR NOT SC.7, which
clocks CAFA and, as SER_TICK, the SB flip-flops; `start_wait_read_sb_1/_2`
(SB $7F one M-cycle before the completion, $FF at it) put the SB shift on
the same DAWA edge as the count. So SB shifts and the held counter does not
count: the `_1` rows follow, and the transfer a write starts takes 16 tap
falls whatever the toggle's phase. Verdict: the count is an artefact; the
SB shift is hardware (die trace), unread by rows. Change: `write_sc` shifts
SB without counting (`Serial::shift_register`); tests
`sc_rewrite_between_shifts_shifts_immediately` (completion 1280 + 7 × 512,
was + 6 × 512) and `sc_rewrite_before_the_last_shift_does_not_complete`.
Oracle: a transfer started by such a write completes two tap falls later
than the oracle's; `oracle_serial_fuzz` and every other oracle case stay
identical. Left open: a write switching SC from external to internal
clock latches CULY after the counter reset ends, so CAVE's output moves
from NOT SCK_IN to NOT COTY (= 1): a counted edge if the SCK pin idles high
with no partner. The code (and the oracle, `serial-probes.tsv` E5) takes
none; no row, and the pin's idle level is not in the evidence: undecided.

**D2. SC bit 1 on a CGB in DMG mode (`serial-probes.tsv` E8).** Rows: none
(a CGB honouring a stored bit 1 in DMG mode, still reading it as 1, moves no
row). The serial hwtests carry header $80, so cgb04c runs them in CGB mode;
`nopx*_start83_*` dmg08 rows pin the DMG ignoring the bit; mooneye
`misc/boot_hwio-C` (a DMG cart on CGB and AGB) pins only the read ($7E).
The port took it from its probe. Pan Docs "Internal Clock": "In Non-CGB
Mode the Game Boy supplies an internal clock of 8192Hz only", and bit 1 is
"CGB Mode only". Verdict: hardware (Pan Docs), unpinned. No change; the
comment on `Serial::tap` cites Pan Docs instead of the probe.

**D3. The fast clock in double speed (`serial-probes.tsv` P2).** Pan Docs'
"Internal Clock" table gives 524288 Hz for bit 1 in double speed, the
counter-rate doubling the code applies; the `_ds` rows pin the slow tap
only. Verdict: hardware (Pan Docs), no row for the fast tap. No change.

**D4. The other serial probes (E5-E7).** E7, an external-clock transfer
without a partner never completing: Pan Docs "Timeouts". E5, an SB write
mid-transfer loading the shift register and leaving the count: the die
trace's FF01 write (DAKU) drives the SB flip-flops' set and reset and
nothing of the counter. E6, the SC read mask: the die trace has read
buffers only for bits 7 (ELUV) and 0 (CORE); the rows pin $81 → $FF / $FD
and the completion's $7F / $7D. Verdict: hardware. No change.

**D5. CALL, RST and LD SP,HL internal cycle (item 4;
`push_internal_cycle`).** Rows: none (all three as plain cycles; the
earlier probe ran blargg only, this one the whole census). blargg
`oam_bug/2-causes` lists INC/DEC rr, INC SP, POP BC from $FDFF, PUSH BC
from $FE00 and LD A,(HL±); `3-non_causes` LCD off, DEC DE from $FF00,
INC DE from $FDFF, INC E, POP BC from $FDFE, LD HL,SP+1, ADD HL,BC,
ADD SP,1; `8-instr_effect` checks the INC/DEC rp, POP, PUSH and LD A,(HL±)
patterns. None runs the three instructions. gbctr's detailed timing puts SP
on the address bus in CALL's M4 and RST's M2 (`SP ← SP - 1`) and HL in
LD SP,HL's M2 (`SP ← HL`), and $0000 in the internal cycles of ADD HL,rr,
ADD SP,e and LD HL,SP+e, so "a cycle whose address bus is in $FExx during
the scan corrupts" is the rule that separates blargg's causes from its
non-causes; Pan Docs names "the call family, rst xx" with PUSH. Verdict:
hardware (gbctr, Pan Docs), unpinned. No change; the comment cites gbctr.
Outside this plan: Pan Docs also names interrupt dispatch, whose two
internal cycles are plain ticks in `dispatch_interrupt`; gbctr has no table
for it ([interrupts-halt-stop](interrupts-halt-stop.md)).

**D6. Read-during-increase row bounds (item 5).** Rows: none (the guard
widened to every row with two rows before it). blargg `8-instr_effect`'s
LD A,(HL±) and POP checks do not land on rows 1-3 or 19. Pan Docs states
the bounds: not "if the accessed row is one of the first four, as well as
if it's the last row". Verdict: hardware per Pan Docs alone, unpinned. No
change.

**D7. DMG line-start row-0 write (item 6;
`Ppu::oam_write_line_start_glitch`).** Rows: age `oam-write-dmgC` [Dmg]
fails without the glitch, and also with row 0 taking the whole written row,
with words 1-3 not copied, or with the written row's third word as c; it
passes with row 0's first word taking the written word instead of the
formula. The ROM (`oam/oam-write.inc`, `write.inc`) zeroes $FE00-$FE0B with
the LCD off, turns it on with LCDC=$81 left in A, and for SCX 0-7 and
delays 0-4 issues twelve `ld [hl+],a` from $FE00 timed to the mode edges of
lines 0, 1 and 143 of two frames, then reads back $FE00-$FE0B. The rows
that need the glitch are the writes to $FE08 and $FE0A (row 1) at dot 0 of
lines 1 and 143: at $FE08 the written word is row 1's first word, so the
formula gives b = w; at $FE0A byte 0 is maj($81, $81, $81) and byte 1
maj($00, $81, $00), again w. $FE04-$FE07 end at $00 only through the copy
of $FE0C-$FE0F, which the ROM never writes; the age harness clears OAM for
it (`DMG_OAM_CLEARED`, `tests/gbtr/age.rs`), and the ROM notes the DMG-C
line "seems to depend on when the LCD was last switched off". The port took
the formula's operands from its probes (`oam-bug-probes.tsv`). Verdict:
the glitch, its row-0 target and the copy of words 1-3 are pinned; the
first word's operands are undecided between Pan Docs' write formula with
the written word as c and the written word itself. No change; the comment
records what the row pins.

**D8. No OAM bug during OAM DMA (item 7).** Rows: none (gate removed). The
die trace (`28_OAM`) gives the mechanism: ACYL = BESU AND NOT DMA_RUN
enables the scan's OAM address (OAM_ADDR_PARSE) and, through AJEP, its
share of the OAM clock; AJUJ = NOR(DMA_RUN, ACYL, the render enable) gates
the CPU's OAM access (AMAB). While the DMA runs the scan does not touch
OAM, so a CPU $FExx address meets no scan access. Verdict: hardware (die
trace), unpinned. No change; the comment cites the die trace instead of
"untested".

**D9. FEA0-FEFF reads (item 11; `prohibited_read`).** Rows: CPU CGB C read
like the DMG: 26 rows, all [Cgb] gambatte `oamdma_src*_busypush{FEA1,FF01}`
(they push $3412 to $FEA0/$FE9F in vblank, push again during a transfer,
and pop: cgb04c gets the first $34 back from the extra RAM, dmg08 $00);
AGB / CPU CGB E read like the DMG: none. The dumpers
`fexx_ffxx_dumper` and `fexx_read_reset_set_dumper` (LCD off) give the
cgb04c cells and the dmg08 zeros. Pan Docs "FEA0–FEFF range": "This area
returns $FF when OAM is blocked, and otherwise the behavior depends on the
hardware revision", then $00 (DMG family), RAM (CGB 0-D), the nibble
pattern (CGB E, AGB). The port's AGB / CGB E arm returned the nibble while
OAM was locked too, against that sentence. Verdict: CGB C RAM and the DMG
arm hardware and pinned; the AGB / CGB E lock was an artefact. Change: AGB
and CPU CGB E read $FF while the PPU has OAM locked (test
`prohibited_area_agb_and_cgb_e_read_ff_while_oam_blocked`). Oracle:
`oracle_oam_bug_fuzz` differs in 16 of its 64 cases, every seed on cgbe
and agb, each first at a register loaded from $FEA0-$FEFF while OAM is
locked ($FF against the nibble); every other oracle test is identical.
Exempt: `oracle_oam_bug_fuzz` skips these cases by exact signature (`oam_bug_exempt` in `tests/oracle/small_items.rs`: seeds 0-7 on cgbe and agb, every differing register byte ours $FF against an oracle $nn) and fails if one starts to match.

**D10. RP bit 4 on CPU CGB E (item 12).** Rows: none (CGB E reading $3E
like the others). No ROM in the corpus reads FF56 in CGB mode on CGB E.
Pan Docs gives $3E after boot for "CGB / AGB" and says RP's unused bits
read 1, naming no revision; the $2E is the port's alone. Verdict:
undecided, leaning to $3E. No change: one FF56 read on a CPU CGB E settles
it. Since 2026-12-10 the split is deleted: every CGB-mode model reads $3E
([carryover](carryover.md), S5).

**D11. MBC30 and MBC1 multicart detection (items 8-9).** Rows: with both
detections off, mooneye `emulator-only/mbc1/multicart_rom_8Mb` [Dmg] [Cgb]
and `mbc3-tester` [Dmg] fail. The detections follow Pan Docs "MBC3"
(MBC30: 8-bit ROM bank, four more RAM banks) and the MBC1M layout (a game
header every 256 KiB of an 8 Mbit image); the cartridge wiring is not in
the image, so some header heuristic is unavoidable. Verdict: hardware
limits, pinned. No change.

| # | Item | Rows that move | Verdict | Change |
|---|---|---|---|---|
| D1 | SC write's edge in the toggle's high half | none (stop/sc80 `_1` pin that it cannot complete) | count: artefact; SB shift: die trace | shift uncounted |
| D2 | CGB in DMG mode ignores SC bit 1 | none | hardware (Pan Docs) | comment |
| D3 | fast tap in double speed | none for the fast tap | hardware (Pan Docs) | none |
| D4 | SB write, SC mask, external clock | E6 two-sided | hardware (die trace, Pan Docs) | none |
| D5 | CALL / RST / LD SP,HL bus value | none | hardware (gbctr, Pan Docs) | comment |
| D6 | read-increase rows 4-18 | none | hardware (Pan Docs alone) | comment |
| D7 | line-start row-0 write | age `oam-write-dmgC` [Dmg] | pinned but the first word's operands: undecided | comment |
| D8 | no OAM bug during OAM DMA | none | hardware (die trace) | comment |
| D9 | FEA0-FEFF on AGB / CGB E while locked | none (CGB C: 26 rows) | artefact (Pan Docs) | $FF while locked |
| D10 | RP bit 4 on CPU CGB E | none | undecided | none |
| D11 | MBC30 / MBC1M detection | 3 rows | hardware limits | none |

Still oracle only after this pass: the line-start glitch's first-word
operands (D7), RP bit 4 on CGB E (D10), the external-to-internal SC switch
(D1). The gate after the changes: the census identical (7199 rows),
`golden_fingerprint` unchanged, mooneye 94 functions, core lib tests pass;
the oracle differential differs only in D1's and D9's cases above.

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
