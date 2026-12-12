# OAM DMA: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (gambatte
`memory.cpp`, `memptrs.cpp`, `memptrs.h`; GPL-2.0-only). Shared rules:
[README](README.md).

Paths are under `crates/slopgb-core/src/`.


## Status (2026-12-07): replaced

The controller is the clean-room bus model ([Clean-room record](#clean-room-record)).

Second final pass (2026-12-12, [final-debias.md](final-debias.md#inventory-rows-measured-in-this-pass)): ODMA-4, -5, -6 measured by mutation (50, 6 and 105 rows); comments re-sourced. No behaviour change.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Source classes by FF46 page; CGB `$E0-$FF` reads `$FF` | `interconnect.rs:60-79`; `interconnect/oam_dma.rs:133-144` | `OamDmaSrc`, `oamDmaInitSetup`, `oamDmaSrcPtr` | port |
| Bus-conflict page masks per class | `interconnect/oam_dma.rs:167-187` | "transcribed from gambatte-core memptrs.cpp `OamDmaConflictMap`" | data transcription |
| Conflicted CPU reads and writes: read sees the DMA byte, write derails into the OAM slot (wire-AND for DMG WRAM sources), CGB WRAM-region redirect chosen by FF46 bit 4, CGB VRAM-source zeroing | `interconnect/memory.rs:148-171, 194-228`; `interconnect/oam_dma.rs:189-201` | nontrivial_read / nontrivial_write conflict blocks (the port, removed), two expressions quoted | port |
| Byte commits to OAM at the head of the next M-cycle | `interconnect/oam_dma.rs:9-22`; `interconnect.rs:308-312` | `updateOamDma` | derived |
| PPU scan disconnected from OAM (latches `$FF`), both edges one M-cycle late | `interconnect/oam_dma.rs:24-43`; `ppu/render/sprite.rs:90-105`; `ppu/mod.rs:96-108, 340-348` | `startOamDma` / `endOamDma`, `OamReader` | derived |
| FF46 rewrite retargets the running transfer at once | `interconnect/memory.rs:419-435` | FF46 handler | derived |
| Advance by latching the VRAM-DMA bus byte during a steal | `interconnect/oam_dma.rs:92-131`; `interconnect/hdma.rs:58-78` | `dma()`, three expressions quoted | port |
| CGB-C extra OAM RAM: `$E7` index mask, write gate while a byte is in flight | `interconnect/memory.rs:97-104, 118-126, 136-145` | `memory.cpp` | derived |
| One catch-up cycle at a halt wake, none at the speed-switch pause exit | `interconnect/tick.rs:244-268` | SameBoy `GB_cpu_run` halt exit (Expat) | derived |

Clean already: the setup delay, restart, 160-byte run and HALT/STOP freeze
(`interconnect/oam_dma.rs:44-90`, `interconnect/tick.rs:206-227, 274-289`),
pinned by mooneye `oam_dma_start`, `oam_dma_restart`, `oam_dma/reg_read`,
`oam_dma/basic`, `madness/mgb_oam_dma_halt_sprites`.

Live: all of it. Probed 2026-12-07 in a scratch copy: ignoring FF46 bit 4 in
the CGB redirect fails 50 census rows, dropping the VRAM-source zeroing
fails 6 (README, probe table).

## Behaviour to preserve

OAM contents, every CPU read value and the memory effect of every CPU write
while a transfer is pending, running, frozen or being restarted; the sprites
the PPU selects on lines a transfer overlaps.

## Acceptance

The [gate](README.md#acceptance-gate). Specific: the oracle differential over
`gambatte/oamdma` (811 rows), `gambatte/dma/hdma_transition_oamdma_*`, mooneye
`acceptance/oam_dma*`, plus a fuzzer: programs that write FF46 with a random
page, then perform random reads, writes, pushes, pops and calls at random
addresses during the next 170 M-cycles, with HALT, STOP and a second FF46
write mixed in; 20 000 programs per model, both speeds on CGB.

## Clean-room procedure

Allowed: gbctr "OAM DMA" and "Memory access timing"; Pan Docs
`OAM_DMA_Transfer.md`; the hwtests assembly under `test/hwtests/oamdma/` with
the expected value in each file name; mooneye sources; the DMG and CGB
schematics for which bus each memory sits on; black-box oracle runs.
Forbidden: `libgambatte/src/mem*`, `memory.cpp`; the text of
`interconnect/oam_dma.rs` and the conflict blocks of `interconnect/memory.rs`
(removed from the implementer's worktree).

## Evidence map

| Behaviour | Hardware evidence | Status |
|---|---|---|
| Which pages conflict for each source page, DMG and CGB | `oamdma_src<page>_busyread<addr>` (71+3), `_busypush<addr>` (312), `_busypop<addr>` (312): a full source × address matrix with the value read back or left in memory per row | pinned two-sided |
| What a conflicted read returns | the same rows (`busyread`, `busypop`) | pinned |
| Where a conflicted write lands; wire-AND on DMG WRAM sources | `busypush`, `busywrite` (4), `busycall`, `busyrst`, `busyint` (2 each) | pinned |
| CGB: WRAM-region access during a ROM/SRAM/VRAM-source transfer reaches a WRAM cell selected by the source page | `oamdma_src*_busypop{BFFF,DFFF,EFFF,FDFF}`, `busypush{C001,E001,F001,FE01}` on `cgb04c` (50 rows by probe) | pinned; the *reason* is to be derived (see Design) |
| CGB: a VRAM-source conflict read zeroes the in-flight byte | `oamdma_src{8000,9F00}_busypop{7FFF,9FFF}` on `cgb04c` (6 rows by probe) | pinned |
| Banking is live at the source | `srambankchange` (12), `rombankchange` (4), `vrambankchange` (4), `wrambankchange` (3) | pinned |
| Byte reaches OAM one M-cycle after its read; scan sees `$FF` while the transfer owns OAM | `late_sp00/01/02/39{x,y}{,_ds}_{1,2}` (about 50 rows), `oamdma_late_halt_stat`, `oamdma_late_speedchange_stat_{1,2}` | pinned two-sided |
| Retarget on a mid-flight FF46 write | `oamdma_src8000_srcchange0000_busyread0000_{1,2}`, `srcchange*_busyinc` | pinned |
| Start delay | mooneye `oam_dma_start`; `oamdma/oamdma_busydelay` | pinned |
| Advance under a VRAM-DMA steal | `dma/hdma_transition_oamdma_{1,2}`, `oamdmasrcC000_hdmasrc0000` | pinned, three rows |
| DMG `$E0-$FF` source re-reads WRAM | mooneye `oam_dma/sources-GS` | pinned |
| CGB `$E0-$FF` source reads `$FF` | a unit test only | **gap**: find it in the `busyread` matrix or record it |
| AGB skips the extra-RAM capture | none | **gap** (no AGB capture exists) |
| Extra OAM RAM index mask `$E7` and write gate | `busypushFEA1`, `busypushFF01` | pinned for the cells those rows touch |
| Halt-wake catch-up cycle | `oamdmasrc80_halt_{m2irq,lycirq}_read8000`, `hdma_transition_oamdma_2`, `oamdmasrcC0_speedchange_readC000` | pinned |

## Design

Buses, not a table. The machine has three places a byte can travel: the
external bus (cartridge ROM and RAM; on the DMG family also WRAM), the video
bus (VRAM), and on CGB a separate WRAM bus. The mechanism:

- While a byte is being copied, the DMA controller drives the **address** of
  the bus its source sits on and takes the data from it. That M-cycle, a CPU
  access whose address decodes onto the same bus cannot place its own
  address: a read returns what the controller is reading, a write's data
  meets the controller's on the same wires.
- OAM itself is cut off from the CPU and from the PPU scan for the same
  M-cycles, shifted by the one-cycle latency between read and store.
- The page masks follow from "which bus is this page on" for each model. The
  specification derives the bus map from the schematics and checks every cell
  of it against the `busy*` matrix; the masks are then an output of the map,
  not constants.
- The CGB WRAM redirect and the VRAM zeroing are the two places the simple
  rule is not enough. The derivation task has to find the wiring reason from
  the rows (candidates: the WRAM chip select following the controller's
  address lines; the video bus being released). If no single mechanism
  explains the rows, the behaviour is kept as a measured table that cites
  its rows cell by cell, and the plan says so in the README.

State: start latch (page, delay), run (page, index), the byte awaiting its
store, last cycle's ownership. No class enum.

## Migration

1. Fuzzer and oracle hook.
2. Specification (bus map per model with its row citations).
3. A new module beside `interconnect/oam_dma.rs`, behind `SLOPGB_OAMDMA=port` (harness
   switch), differential clean, default flipped, port deleted.
4. Save states: the OAM DMA portions of the interconnect and PPU streams
   keep loading; if the layout is unchanged no version bump is needed,
   otherwise one bump with an exact field-for-field translation.

## Specification

Written 2026-12-07 in the specification role, from Pan Docs, gbctr §3.1,
§9.1 and Appendix C, the DMG-CPU-06 board schematic, the DMG die schematics
(DMG-CPU-Inside pages 4, 8 and 28), the `oamdma` hwtests sources and file
names, mooneye `oam_dma*`, and black-box runs of the oracle. Row tables:
[`oam-dma/rows.tsv`](oam-dma/rows.tsv) (all 811 rows, parsed and
classified), [`oam-dma/census.tsv`](oam-dma/census.tsv) (mutation census of
this specification), [`oam-dma/dumpers.tsv`](oam-dma/dumpers.tsv) (the
hardware memory dumps beside the rows).

**Method.** For every row the oracle was run with `--dump` on each frame up
to the one after the first FF46 write, giving every CPU M-cycle's access
(address, read or write, value). A replay model of this specification walked
that access stream: it tracks ROM (from the file), MBC5 RAM enable and
banks, SVBK, VBK, WRAM, VRAM, cart RAM, HRAM and OAM, learns a cell's value
from its first ordinary read, and predicts every later CPU read, including
the reads of OAM after the transfer that the rows print. A row is
**identical** when every predicted read equals the oracle's. Since the
oracle passes all 811 rows and the printed values are CPU reads, an
identical replay means the specification predicts the row. The replay does
not model the PPU, so the `late_*` rows (which print a STAT mode) are
CPU-identical but their verdict is the PPU view, below.

Notation: **W** is the M-cycle in which the CPU writes FF46; offsets are CPU
M-cycles in either speed. "Bus" is one of: *external* (cartridge pins, and on
the DMG family the on-board WRAM), *VRAM*, *WRAM* (CGB only), *OAM*,
*internal* (FF00-FFFF).

### Mechanism

1. **Controller.** (DMG die p.4.) The eight FF46 flip-flops drive the
   transfer's address lines A8-A15 directly; an 8-bit counter drives A0-A7
   and the OAM index. Writing FF46 sets a run latch; the counter resets and
   then advances once per M-cycle; detecting count `$9F` clears the run
   latch. A registered copy of the run latch selects the source bus and the
   OAM address mux. Source decode on the address lines: `A15 & !A14 & !A13`
   (pages `$80-$9F`) is the VRAM bus, everything else the external bus, and
   on the external bus A15 high asserts /CS (gbctr Table 9.1). Because the
   page comes straight from the register, a rewrite changes the source page
   of the running transfer.
2. **Timeline.** Byte *k* (0-159) is read from `page:k` in M-cycle W+2+k and
   stored to OAM index *k*. The source bus is owned in W+2 … W+161. The CPU's
   OAM gate is closed in W+2 … W+161. The stored byte *k* is in OAM by the
   next M-cycle (W+3+k).
3. **Bus map** (which bus a CPU address uses, and which device answers the
   transfer for each page):

   | | DMG family | CGB |
   |---|---|---|
   | CPU `0000-7FFF`, `A000-BFFF` | external | external |
   | CPU `8000-9FFF` | VRAM | VRAM |
   | CPU `C000-FDFF` | external (board WRAM: `/CE1=/CS`, `CE2=A14`, `/OE=/RD`, `/WE=/WR`, DMG-CPU-06) | WRAM |
   | CPU `FE00-FEFF` | OAM | OAM |
   | CPU `FF00-FFFF` | internal: never conflicts | internal |
   | page `$00-$7F` | external, cartridge ROM (current bank mapping) | same |
   | page `$80-$9F` | VRAM (VBK on CGB) | same |
   | page `$A0-$BF` | external, cartridge RAM (enable and bank as for the CPU; disabled or absent reads `$FF`) | same |
   | page `$C0-$DF` | external, board WRAM | WRAM bus (bank by A12 and SVBK, as for the CPU) |
   | page `$E0-$FF` | external, board WRAM at `addr - $2000` (`$FE`/`$FF` read `DE00-DEFF`/`DF00-DFFF`) | external with /CS and A14 high: no device answers, reads `$FF` |

4. **Conflict.** A CPU access in M-cycle W+2+k whose address is on the bus
   the transfer owns that cycle:
   - **read** returns the transfer's byte *k* (the source device's value
     for `page:k`), not the addressed memory;
   - **write** reaches no memory: on the DMG die /WR is gated off while the
     transfer owns the external bus (p.8, `PUVA = NEVY | DMA_ADDR_EXT`), and
     the rows show no write landing (MBC RAM-enable, cart RAM, WRAM, VRAM
     cells all keep their old value). What OAM receives for byte *k*:

     | Model, source bus | OAM byte *k* after a conflicting write of *d* |
     |---|---|
     | DMG, external, source device on the cartridge (pages `$00-$7F`, `$A0-$BF`) | *d* |
     | DMG, external, source device the board WRAM (pages `$C0-$FF`) | *d* AND byte *k* |
     | DMG, VRAM | *d* |
     | CGB, external | *d* |
     | CGB, WRAM | byte *k* (the write is lost) |
     | CGB, VRAM | `$00`, and the same for a conflicting **read** (the CPU still reads byte *k*) |

   External-source bytes reach OAM over the CPU's internal data bus (die
   p.28, "CPU-to-OAM path"); VRAM-source bytes over the MD bus ("DMA
   VRAM-to-OAM path"). The internal bus is precharged and its drivers pull
   low (gbctr §3.1), so two drivers combine as AND: that is the DMG
   board-WRAM case. Why the cartridge devices and the DMG VRAM lose outright
   to the CPU's write data, and why CGB VRAM gives `$00`, is not derivable
   from the schematics here (no series resistance on the DMG data lines);
   both are measured, two-sided, by the rows in the census.
5. **CPU OAM gate.** While closed, CPU reads of `FE00-FEFF` return `$FF` and
   CPU writes there are dropped (OAM and the CGB `FEA0-FEFF` RAM alike).
6. **CGB WRAM bank select while the transfer drives the external bus.** A
   CPU access to `C000-FDFF` that does not conflict (the transfer is on the
   external bus) uses bank `SVBK` when the transfer's address bit 12 (FF46
   bit 4) is 1 and bank 0 when it is 0, whatever the CPU's own bit 12; the
   low 12 bits are the CPU's. While the transfer is on the VRAM bus the CPU's
   own bit 12 is used. Reading: the WRAM bank select is taken from the
   external address lines, which carry the transfer's address while it owns
   them and the CPU's otherwise. The census rejects the two predicates the
   evidence might suggest instead: "always bank 0" (31 rows) and "also on
   VRAM sources" (7 rows: `src8000`/`src9F00` push to `C001-F001`, `FE01`).
7. **Restart and retarget.** A write to FF46 while a transfer runs moves the
   page lines at once; the running count continues through W'+1; byte 0 of
   the new transfer is read in W'+2, and both gates stay closed to W'+161.
   Rows: `srcchange*` (4 ROMs), mooneye `oam_dma_restart`.
8. **HALT and STOP.** Between the M-cycle that fetches the HALT or STOP
   opcode and the next opcode fetch after the wake (or after the
   speed-switch pause), the transfer advances in exactly one M-cycle; the
   gates stay closed throughout. Recommended structure: the transfer's
   clock stops one M-cycle after the CPU's and restarts with the CPU's first
   fetch. The alternative (stop at once, one catch-up cycle at the wake)
   gives the same CPU reads and the same OAM. (Refuted 2026-12-08: the PPU
   tells them apart, and `late_halt_stat_1` and `mgb_oam_dma_halt_sprites`
   allow only the alternative; [De-bias](#de-bias-rom-source-analysis) 2.)
9. **VRAM DMA steal (CGB).** In an M-cycle the VRAM DMA occupies, a running
   OAM transfer does not read its source: it stores the last byte the VRAM
   DMA moved in that M-cycle at OAM index = that byte's source address low
   byte, and its count advances as usual. In single speed that is the second
   byte of each pair, so only odd indices change. Checked by hand against
   `oamdmasrcC000_hdmasrc0000` (OAM `$0B` = ROM `$000B` = `$94`, `$0A`,
   `$0C`, `$0D` untouched) and `oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_1`
   (odd indices take `C1xx` while the GDMA's second pass overlaps, even
   indices from 6 keep the fill `$A0`); not yet replayed against the other
   dumps or `dma/hdma_transition_oamdma_*`. The vram-dma plan owns the VRAM
   DMA side and must agree with this.
10. **CGB extra OAM RAM.** `FEA0-FEFF` is 24 bytes at index `addr & $E7`
    (three 8-byte blocks, each mirrored four times), closed by the CPU OAM
    gate. DMG family: reads `$00` while the gate is open (Pan Docs
    Memory_Map "FEA0-FEFF range"; the gate-closed read and its OAM
    corruption belong to the OAM-bug item).
11. **PPU view.** While the transfer owns OAM the PPU's OAM scan reads `$FF`
    (objects off-screen; Pan Docs "OAM DMA bus conflicts"). The edges are
    the port's: one M-cycle after the CPU gate's (W+3 … W+162). The die has
    the two candidate signals (the run latch gates CPU OAM access, p.28
    `AJUJ`; its registered copy drives the OAM address mux, p.4 `MATU`), but
    this specification did not replay the PPU. The implementation brackets
    both edges with the `late_*` rows by moving each one M-cycle either way.

Why buses and not page masks: the 13 × 12 push and pop matrices on both
models follow from items 3-4 with no per-cell entry; a mask table would
encode the same map without the reason. Where two mechanisms fit (item 6:
"FF46 bit 4" against "the external address lines' A12"), the address-line
form is taken because it also says why VRAM sources do not redirect.

### Constants

| Constant | Value | Bracketing rows |
|---|---|---|
| First byte read | W+2 | `busyread0000_1` reads byte `$9E` at W+160 (`out4`); start W+1 breaks 347 rows, W+3 breaks 360 (census); mooneye `oam_dma_start` |
| Last source-bus conflict | W+161 | `src0000_busyread0000_2`/`_4`, `busyreadA000_1`, `src8000_busyread8000_1` conflict at W+161 (`out5`); `_3`, `busyreadA000_2`, `busyreadC000_2`, `busyread8000_2` are free at W+162 (`out1`) |
| CPU OAM gate opens | W+2 | mooneye `oam_dma_start` round 1: the fetch at W+1 executes `INC B` (`$04`), the fetch at W+2 reads `$FF` (RST `$38`), `C = 1` |
| CPU OAM gate closes | after W+161 | `busyreadFE00_1` reads `$FF` at W+161 (`out0`); `busyreadFE00_2` reads OAM at W+162 (`out2`) |
| Bytes per M-cycle | 1, both speeds | `busyread0000_ds_{1,2,3}` equal the single-speed rows (`out4`, `5`, `1`) |
| Advancing M-cycles inside a HALT span | 1 | `oamdmasrc80_halt_{m2irq,lycirq}_read8000` `out81`: byte `$1F` at W+120 (0 would print `82`, 2 `80`) |
| Advancing M-cycles inside a speed-switch STOP span | 1 | `oamdmasrcC0_speedchange_readC000` `out11` (0 would print `10`, 2 `12`) |
| CGB extra-RAM index mask | `$E7` | `fexx_ffxx_dumper_cgb.bin` (hwtests root): `FEA0-FEBF`, `FEC0-FEDF`, `FEE0-FEFF` each repeat one 8-byte block |
| PPU disconnect edges | W+3 … W+162 | start W+2 breaks `late_sp{00,01,02,39}x_2`, W+4 their `_1`; end after W+161 breaks `late_sp*y_2`, after W+163 their `_1` ([De-bias](#de-bias-rom-source-analysis) 6) |

### Evidence

| Behaviour | Evidence | Status |
|---|---|---|
| Source decode per page and model (item 3) | push/pop matrix, 156 + 156 rows × 2 models, all identical; gbctr Table 9.1; DMG-CPU-06 WRAM pins | pinned two-sided |
| Conflicting read returns byte *k* | `busypop*`, `busyread*` | pinned two-sided |
| Conflicting write lands nowhere | `busypush{A001,C001}` (cart RAM keeps `$34`, `_2` keeps `$FF`), `busypush8001` src `$80` (VRAM keeps `$34`), `busywrite*`; die p.8 /WR gate | pinned |
| DMG board-WRAM source: AND | 63 rows (`src{C0,DF,E0,EF,F0,FE,FF}` pushes), e.g. the `src{C000}` push to `0001`, `out4576…` (`$55 & $65`) | pinned two-sided (cartridge sources print *d*) |
| CGB VRAM conflict stores `$00` | 12 rows (`src{8000,9F00}_busypop{7FFF,9FFF,9FFF_2}`, `busypush{8001,A001,A001_2}`) | pinned two-sided (DMG prints the byte) |
| CGB WRAM-bus write lost | the `src{C000}` push to `C001`, `cgb04c_out6576AA34` | pinned |
| CGB WRAM bank select (item 6) | 32 push rows with external sources; 7 VRAM-source rows reject the wider form | pinned two-sided |
| CGB `$E0-$FF` source: no device answers | every `src{E0,EF,F0,FE,FF}` CGB row; `oamdma_srcE000_readFE00_dmg08_out2_cgb04c_out0` over a written `A000`; `sources-GS` fails on CGB/AGB | pinned; the value read is the undriven bus (De-bias 7) |
| DMG `$FE`/`$FF` sources read `DE00-DEFF`/`DF00-DFFF` | 6 rows (`src{FE,FF}00_busyread{0000,A000,C000}`) agree only through the pinned power-on WRAM (`DE9x = $FF`, `DF9x = $00` in the oracle) | one-sided: depends on power-on data |
| Banking live at the source | `rombankchange` (2), `srambankchange` (6), `vrambankchange` (4), `wrambankchange` (3) ROMs | pinned |
| Restart and retarget | `srcchange*` (4 ROMs), mooneye `oam_dma_restart`; retarget 2 M-cycles late breaks the `src8000` `srcchange0000` `busyinc` row | pinned for "by W'+1"; within W' unobservable |
| HALT freeze | `oamdmasrc80_halt_*_read8000` (4 rows); mooneye `madness/mgb_oam_dma_halt_sprites` | pinned (count) |
| STOP freeze | `oamdmasrcC0_speedchange_readC000`, `dma/hdma_transition_speedchange_oamdma` | pinned (count) |
| VRAM DMA steal | `oamdmasrcC000_hdmasrc0000` (1 row), `dma/hdma_transition_oamdma_{1,2}`; dumps in `dumpers.tsv` | pinned: rows plus the hardware dumps, past `$9F` and in double speed too (De-bias 9-11) |
| Extra OAM RAM gate | `busypush{FEA1,FF01}` CGB (`FEA0`, `FEFF` keep their old value) | pinned for those two cells |
| PPU sees `$FF` while OAM is owned | `late_sp*` (46 rows), `oamdma_late_halt_stat_{1,2}`, `oamdma_late_speedchange_stat_{1,2}` (6 rows) | rows pass on the oracle; edges not replayed here |

### Oracle-only behaviours

| Behaviour | Oracle observation | What would settle it |
|---|---|---|
| Page change inside the rewrite cycle W' | unobservable: the restart rewrites every index | nothing CPU-visible; take the register-drives-lines structure |
| Which M-cycle of a HALT or STOP span advances | unobservable to the CPU; OAM gate closed throughout | **settled**: the PPU sees it; `late_halt_stat_1`, `mgb_oam_dma_halt_sprites`, `late_speedchange_stat_2` pin it ([De-bias](#de-bias-rom-source-analysis) 2-3) |
| CGB `$E0` source with MBC5 RAM enabled and `A000-A09F` written `$5A` | reads `$FF` (probe built for this session, all of `cgb`, `cgbe`) | **settled**: `oamdma_srcE000_readFE00_dmg08_out2_cgb04c_out0` cgb04c reads `$FF` over a written `A000`; the value is now the undriven bus (De-bias 7) |
| Bank-select redirect at W+2 and W+161 | follows the source-bus window | a push at W+2/W+161 into `DFFF` (De-bias 8: no row moves either edge) |
| VRAM DMA steal at indices ≥ `$A0`, and in double speed | per the oracle | **settled** by the hwtests `*_oamdumper*.dump` hardware images (De-bias 9-11) |
| MGB, SGB, SGB2, DMG0 | DMG rules (only `dmg08` rows exist) | source decode: `sources-GS` and the MGB/SGB boards; conflicts: the `busy*` matrix on those models (De-bias 13) |
| CGB E, AGB | CGB rules; Pan Docs says their `FEA0-FEFF` is not RAM | an AGB run of `busypush{FEA1,FF01}` |

### Hardware dumps the oracle does not reproduce

The `*_dumper` ROMs are not census rows; their `.dump` files are hardware
memory images. Rebuilt from the oracle's SRAM writes
([`dumpers.tsv`](oam-dma/dumpers.tsv); OAM bytes `$00-$9F` only, since
`FEA0-FEFF` and VRAM past the GDMA length hold power-on data):

- `oamdma_src80_oambusy_dumper_1` (DMG and CGB): a VRAM-source transfer
  started in the mode-2 interrupt of line 2, so it overlaps the PPU's scan
  and fetch. Hardware OAM is not the source data (DMG: in most 8-byte
  groups bytes 0 and 2 hold the values of bytes 4 and 6; CGB: from index
  `$06` on, small repeating values); the oracle stores the source bytes.
  Candidate causes (the scan's OAM address against the transfer's, the
  fetcher's VRAM reads against a VRAM source) are not derived here.
- `oamdmasrc{8000,C000}_gdmasrcC000_2xgdmalen09_oamdumper_1`,
  `oamdmasrcC000_gdmasrcC0F0_gdmalen13_oamdumper_1`: the oracle differs at
  a few odd indices.

The gate requires the oracle's behaviour (README, G8); these are findings
to decide separately, not targets.

### Implementation notes

Written 2026-12-07 in the implementation role (`interconnect/oam_dma.rs`,
`Ppu::set_oam_scan_cut`; state in `docs/hardware-state/dma.md`).

- **State.** The restart latch, the next index, the byte awaiting its
  store, the byte on the source bus this M-cycle (`None` = no bus owned),
  the 24-byte extra OAM RAM; the PPU's cut-off flag. No source class: every
  outcome is computed from `cpu_bus` / `source_bus`.
- **Item 8, as built.** The first gated M-cycle still makes its store (the
  clock edge that ends the CPU's last running M-cycle); nothing reads while
  gated; a halt wake runs the M-cycle that observed it as a transfer M-cycle,
  read and store at once (`oam_dma_wake`); the speed-switch pause has none.
  CPU-equivalent to the recommended structure, and it gives the MGB freeze
  its "byte 2 mid-access" without a separate rule.
- **Item 11, refined by the oracle.** The cut-off is the registered copy of
  "the transfer owns a bus" and holds through a freeze only while the count
  runs: a HALT whose prefetch reads byte 159 releases the scan at that
  store. `oamdma_late_halt_stat_2` (DMG and CGB) and
  `oamdma_late_speedchange_stat_2` failed until this; every `late_*` row
  then matches the oracle on all eight models.
- **Save state** (v37). The v1-v36 portion was read off oracle `--save-at`
  states (FF46; running count as (source address, next index); start latch
  as (source address, 1 then 0); a flag set in M-cycles that both stored and
  read; the byte in flight; `cpu_halted`; the M-cycle's access as (source
  kind, page, index, byte), absent while frozen; 24 extra-RAM bytes in
  A0-A7, C0-C7, E0-E7 order) and is translated exactly
  (`read_oam_dma_state_v36`). The PPU byte kept its meaning. Every fixture
  v1-v35 loads and runs on; the v36 fixture needs `regen.sh` at the last
  v36 commit (history, not available to this role).
- **Finding, outside this plan.** A write's commit runs one PPU dot into
  the next M-cycle (`irq_write_commit_lead`), so right after an FF0F write
  (or an FF41 write on a CGB in single speed) that dot is owed. This tree's
  state carries it since v40 (`lead_steps`, `lead_rose`); a v36-v39 stream
  has no field for it, so such a state loads one dot ahead until the ROM next
  switches the LCD off: the oracle's states saved at those instants, loaded
  here, run a dot ahead of the oracle (`oamdma_late_halt_stat_2` saved at the
  step after its `ldh (0f),a`: only the frame lines' hashes move).
  `oracle_oam_dma_save_state` compares those instants through
  `write_commit::write_commit_load` (this tree's own save and round trip must
  match the oracle exactly; the import must match once this tree's two
  run-ahead bytes are copied in) and `write_commit::WRITE_COMMIT_LOADS`
  lists how many differ per case (this ROM, all 8 models, one load each).

### Clean-room record

Specification (8ef27025) and implementation (0ce92539) ran as separate
sandboxed sessions with no access to the ported controller, its history or
any emulator source tree. The implementer's base (the preparation branch at
8ef27025) still carried three upstream quotes in comments of files it kept:
a gambatte expression indexing OAM with the `$E7` mask
(`interconnect_tests/memory.rs`), gambatte function names for the
conflicting read/write paths (`interconnect_tests.rs`), and a SameBoy
function name for the bus lookup (`interconnect/memory.rs`). The session
removed the first two; the comment scrub (c4675b8f) removed the third. The
audit (2026-12-07) found no copied expression against the replaced
controller, gambatte or SameBoy: the conflict outcomes are computed from a
bus model rather than gambatte's mask table, and the write path, state and
VRAM-DMA steal differ in structure. Verdict PASS-WITH-CHANGES, the changes
being this record and the store-at-wake citation in `oam_dma_wake`. Later
preparation commits also strip upstream quotes from the files they keep.

### Families

| Family | Rows | Predicted | Not predicted |
|---|---|---|---|
| `busy{push,pop,read,write,call,rst,int}` | 708 | all, CPU-trace identical | none |
| `read{FE00,FE45}` (12), `busydelay` (2), `srcchange*` (8), `*bankchange*` (23) | 45 | all | none |
| `oamdmasrc80_halt_{m2irq,lycirq}_read8000` | 4 | by item 8 (`$1F` at W+120 → `81`) | not replayed (the replay has no freeze) |
| `oamdmasrcC0_speedchange_readC000` | 1 | by item 8 (`$11`) | not replayed |
| `oamdmasrcC000_hdmasrc0000` | 1 | by item 9 | not replayed |
| `late_sp*` (46), `oamdma_late_{halt,speedchange}_stat` (6) | 52 | CPU side identical | PPU view not replayed (item 11) |
| mooneye `oam_dma_{start,restart,timing}`, `oam_dma/{basic,reg_read,sources-GS}` (DMG) | 6 ROMs | all, CPU-trace identical | none |
| `dma/dma_oam_read` | 1 | identical | none |
| `dma/hdma_transition_oamdma_{1,2}`, `hdma_transition_speedchange_oamdma` | 3 | | need items 8-9; not replayed |

### De-bias: ROM-source analysis

Written 2026-12-08 in the implementation role. Every behaviour this plan
took from the oracle (the oracle-only table above, the PPU edges in
Constants, Implementation notes items 8 and 11, and the open items of
`docs/hardware-state/dma.md`) was switched off or moved one M-cycle in a
scratch copy (one build, the variants chosen by an environment switch) and
the full gbtr census run (G1, as two filtered runs under ten minutes each);
[`oam-dma/debias-census.tsv`](oam-dma/debias-census.tsv) lists every
mutation, the rows it breaks and whether `golden_fingerprint` moves. The
VRAM-DMA items were also run against the hardware images that the hwtests
`*_oamdumper*` ROMs dump (their `.dump` files: the cartridge RAM after the
ROM copies FE01-FEFF into it), compared byte for byte in
[`oam-dma/debias-dumps.tsv`](oam-dma/debias-dumps.tsv). Then the sources of
the rows that broke were read to see what each measures.

| # | Item | What pins it | Verdict | Change |
|---|---|---|---|---|
| 1 | Page change inside the rewrite cycle W' | nothing | undecided (unobservable) | none |
| 2 | HALT: which M-cycles of the span advance | `oamdma_late_halt_stat_1` (DMG, CGB), mooneye `madness/mgb_oam_dma_halt_sprites` (MGB, both copies), `oamdmasrc80_halt_{m2irq,lycirq}_read8000`, golden | hardware, two-sided | none; spec item 8's "recommended structure" is refuted |
| 3 | Speed-switch STOP: which M-cycle advances | `oamdma_late_speedchange_stat_2`, `oamdmasrcC0_speedchange_readC000`, golden | hardware | none |
| 4 | Halt-wake byte stored at once or at the next M-cycle head | nothing | undecided | none |
| 5 | Scan released when the last read lands before the freeze | `oamdma_late_halt_stat_2` (DMG, CGB), `oamdma_late_speedchange_stat_2`, golden | hardware | none |
| 6 | PPU scan cut-off W+3 … W+162 | `late_sp*x_{1,2}` (start), `late_sp*y_{1,2}` (end), 11-12 rows each way, golden | hardware, two-sided | the code comment cites the rows |
| 7 | CGB `$E0-$FF` source value | cartridge RAM answering: 31 rows; WRAM echo: 129 rows; `$FF` against the undriven-bus value: nothing | no device answers (hardware); the value is the undriven cartridge bus (gbctr §3.1) | `ext_open_bus()` instead of `$FF` |
| 8 | CGB WRAM bank redirect at W+2 and W+161 | nothing (W+1, W+3, W+160, W+162 each break no row, golden same) | undecided; kept on the source-bus window | none |
| 9 | VRAM DMA steal stores the pair's last byte | `dma/hdma_transition_oamdma_1`, `oamdmasrcC000_hdmasrc0000`, golden; 7 single-speed dumps | hardware | comment |
| 10 | VRAM DMA steal past `$9F` reaches the extra OAM RAM | no row; 3 single-speed dumps (12 extra-RAM cells each) | hardware (dumps) | comments cite the dumps |
| 11 | VRAM DMA steal in double speed | no row; 5 double-speed dumps | hardware (dumps) | test comment |
| 12 | A VRAM DMA block in the speed-switch pause leaves the transfer frozen | `dma/hdma_transition_speedchange_oamdma` | hardware | test comment |
| 13 | MGB, SGB, SGB2, DMG0 on DMG rules; CGB E, AGB on CGB rules | source decode: mooneye `oam_dma/sources-GS`; conflicts: nothing (off on those six models: no row, golden same) | bus map: hardware for MGB, SGB, SGB2, CGB, AGB; conflict outcomes off the two measured models undecided | none |

**1. Page change inside W'.** Mutation *retarget0* (the W' read redone
from the new page): no row, golden same. The rows that rewrite FF46
mid-transfer (`oamdma_src8000_srcchange0000_busyread0000_{1,2}`, `_busyinc`,
`oamdma_src8000_srcchangeC000_busyread8000_dmg08_cgb04c_out1`) start a VRAM-source transfer from an HRAM
routine, rewrite FF46 to `$00` or `$C0` after a fixed loop and read one
address later in the restarted transfer; the byte read in W' goes to an
index the restarted transfer rewrites, and the CPU is writing FF46 in W',
so no access sees it. The port retargeted "at once" (the ported table); the
oracle's W' byte is the old page's. Kept: FF46 drives A8-A15 directly, and
in this emulator's tick-then-access M-cycle the transfer's read precedes
the CPU's write. Settles it: nothing CPU-visible (spec, oracle-only table).

**2. HALT span.** Mutation *haltentry* (the transfer advances in the first
gated M-cycle and not at the wake, the same count): breaks
`oamdma_late_halt_stat_1` on DMG and CGB, both copies of
`madness/mgb_oam_dma_halt_sprites` on MGB, and golden. What the ROMs
measure: `late_halt_stat_1` starts a `$C0` transfer from an HRAM routine
(source sprite 0 at Y = 16), waits a fixed loop, clears IF and executes
HALT with IME off; the timer wakes it and a fixed run of NOPs later it reads
STAT. `_1` HALTs one M-cycle earlier than `_2`: its transfer still has byte
159 unread when the clock stops, the scan stays cut off through the halt,
mode 3 stays short and the read gives mode 0. `mgb_oam_dma_halt_sprites`
runs `ldh (DMA),a / nop / halt` with no interrupt enabled, and its source
comments describe the MGB picture as OAM bytes 0-1 replaced and byte 2
(`$30` old, `$1A` new) in progress: the transfer copied exactly two bytes
before the clock stopped. A read in the first gated M-cycle copies byte 159
in `_1` and three bytes in the MGB ROM. The total count inside the span is
the `oamdmasrc80_halt_*_read8000` rows' (`out81`, spec Constants), so the one advancing
M-cycle is at the wake. How the port got there: its halt-exit catch-up
(ported table, "one catch-up cycle at a halt wake"); the rows require that
shape, so it is hardware, not an artefact. Spec item 8's "recommended
structure" (clock stops one M-cycle after the CPU's) is the refuted
*haltentry* form; the code's "stop at once, one cycle at the wake" is the
one the rows allow.

**3. Speed-switch STOP span.** Mutation *stop_exit* (no advance in STOP's
operand-read M-cycle, one at the pause exit): breaks
`oamdma_late_speedchange_stat_2` and golden. The ROM starts a `$C0`
transfer (sprite 0 on line 0-7) in the LYC = 11 handler, waits a fixed
loop and switches speed; after the pause it reads STAT. `_2` (one NOP later
than `_1`) has the transfer's last byte read in STOP's operand M-cycle, so
OAM is released before the pause and the read sees mode 3 (`out3`); `_1`
leaves a byte for after the pause and sees mode 0. Hardware; the operand
read is a running M-cycle and the pause has no catch-up.

**4. Halt-wake byte stored at once.** Mutation *wake_store_later*: no row,
golden same. No ROM observes OAM or the scan within the wake M-cycle.
Undecided; kept (spec allows either).

**5. Scan release at the last read.** Mutation *halt_hold_cut* (the cut-off
held through a freeze even after the last read): breaks
`oamdma_late_halt_stat_2` (DMG, CGB), `oamdma_late_speedchange_stat_2` and
golden. These are the `_2` rungs of items 2 and 3: the last byte is read in
the last running M-cycle, and the scan on the next line already finds the
object. Hardware: the run latch clears with the count's `$9F`, and the
store edge at the head of the first gated M-cycle is enough to release OAM.
The implementation notes record this as "refined by the oracle"; the rows
pin it.

**6. PPU cut-off edges.** Mutations *cut_start_early* / *cut_start_late*
(W+2 / W+4) break the `late_sp{00,01,02,39}x` `_2` / `_1` rungs (with
`late_sp39x_4` / `_3` and the `_ds` rungs), and *cut_end_early* /
*cut_end_late* (after W+161 / W+163) the `late_sp{00,01,02,39}y` `_2` /
`_1` rungs; golden moves for all four. The ROMs: an HRAM routine started
from the LYC = 2 interrupt waits a fixed loop, writes FF46 = `$C0`, waits,
and reads STAT; `_2` writes FF46 one M-cycle later than `_1` against the
same read. In the `x` ROMs the old OAM holds one object on the line and the
source holds ten; the read falls on the line whose scan meets the
transfer's start, so mode 3 is long (`out3`) only if the scan still saw OAM.
In the `y` ROMs the old OAM is empty and the source puts objects on the
line whose scan meets the transfer's end, so mode 3 is long only if the
scan was already reconnected. So both edges are measured two-sided, at
W+3 and after W+162. How the port got there: its scan disconnect was one
M-cycle late on both edges (ported table); the rows require exactly that.
The Constants row "PPU disconnect edges: oracle only" is retired.

**7. CGB `$E0-$FF` source.** Mutations *e0cartram* (cartridge RAM at
`addr - $4000` answers) and *e0wram* (WRAM at `addr - $2000`, the DMG echo)
break 31 and 129 cgb04c rows and golden; *e0open* (the undriven-bus value)
breaks nothing and leaves golden alone. The ROMs: every
`oamdma_src{E000,EF00,F000,FE00,FF00}` row is MBC5 + RAM with RAM enabled.
`oamdma_srcE000_readFE00_dmg08_out2_cgb04c_out0` writes `$01` to `A000` (cartridge RAM) and to `E000`
(WRAM `C000`), runs a `$E0` transfer and prints OAM byte 0 plus one: DMG
`out2` (WRAM answered), CGB `out0` (`$FF`), so the written cartridge-RAM
cell does not answer; `oamdma_srcF000_busyreadA000_dmg08_out6_cgb04c_out0` reads `A000` late in a `$F0`
transfer and gets the transfer's byte, WRAM `D09E` on DMG (`out6`), `$FF`
on CGB (`out0`); the `busypush`/`busypop` rows read OAM bytes `$9D`/`$9E`
and the popped conflict bytes, all `$FF` on CGB.
mooneye `oam_dma/sources-GS` says the WRAM echo past `$DFFF` passes on DMG,
MGB, SGB, SGB2 and fails on CGB, AGB, AGS. Why nothing answers: gbctr Table
9.1 puts pages `$A0-$FF` on the external bus with /CS; the MBC sees A13-A15
(gbctr §14.3), and on the DMG board the WRAM chip answers every /CS access
with A14 high (DMG-CPU-06: /CE1 = /CS, CE2 = A14), so cartridge RAM must
stay off at A14 high; on the CGB the WRAM has its own bus. A read nobody
answers returns the undriven external bus (gbctr §3.1: 1s, except bits
driven low shortly before), which this emulator models as
`Interconnect::ext_open_bus`, already used for a transfer from disabled
cartridge RAM. How the port got there: a source class "CGB `$E0-$FF` reads
`$FF`" (ported table), right whenever the bus is idle, which is every row.
Changed to `ext_open_bus()` test first
(`cgb_high_source_reads_undriven_cartridge_bus`). Census identical, golden
identical. Oracle differential: `oracle_oam_dma_fuzz` differs in 3 cases
(seed 11 on `cgb`, `cgbe`, `agb`, OAM hash), and only through this change
(the scratch copy with the switch off is clean, with it on gives the same
3): after an FF46 rewrite moves a running transfer from a cartridge page to
`$E0-$FF`, the first `$E0+` read comes one M-cycle (in double speed up to
two) after the cartridge drove `$00`, and reads that held `$00` where the
oracle reads `$FF`. `oracle_oam_dma` on the `oamdma_srcE*`/`oamdma_srcF*`
ROMs, `oracle_corpus`, `oracle_fuzz`, `oracle_save_state` and
`oracle_oam_dma_save_state` are identical.
Exempt: `oracle_oam_dma_fuzz` skips these 3 cases by exact signature (`oam_dma_exempt` in `tests/oracle.rs`: seed 11 on the CGB family, only the frame-0 `F` line's `oam=` differs) and fails if one starts to match.

**8. Redirect edges.** Mutations *redir_late_start*, *redir_early_end*,
*redir_early_start*, *redir_late_end* each break no row, golden same. The
32 redirect rows (`busypush{C001,E001,F001}`, `busypop{DFFF,EFFF,FDFF}`
with external sources) push or pop in the middle of the transfer. Kept: the
redirect and the source-bus conflict are one signal (the transfer drives
the external address lines), and the conflict's edges are pinned by the
`busyread` rungs (Constants). Settles it: a push at W+2 and at W+161 into
`DFFF` (oracle-only table).

**9-11. VRAM DMA steal.** *steal_first* (the pair's first byte) breaks
`dma/hdma_transition_oamdma_1` and `oamdmasrcC000_hdmasrc0000`, and
mismatches 7 single-speed dumps in 44-159 OAM bytes. *steal_noextra*
(captures past `$9F` dropped) breaks no row and keeps OAM `01-9F` of every
dump, but in `oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_{1,2}` and
`gdmasrcC0F0_gdmalen13_oamdumper_1` the hardware's extra OAM RAM odd cells
hold the bytes of source offsets `$B9`, `$BB`, `$BD`, `$BF`, `$D9`-`$DF`,
`$F9`-`$FF` (for `C0F0`, `$46`, `$44`, ... = `C1B9`, `C1BB`, ...), the last
of each cell's four aliases under `index & $E7`, while even cells keep
power-on values; the code reproduces all 12 cells, *steal_noextra* none.
*steal_ds_read* (double speed: the transfer reads its own source in a steal
M-cycle) breaks no row but mismatches all five `_ds` dumps (4-159 bytes):
the single byte is captured. So the oracle-only rows "steal at indices
≥ `$A0`, and in double speed" are hardware, settled by the dumps already in
the hwtests tree. The port's "latch the VRAM-DMA bus byte" (ported table)
is what the dumps show. The dumps the code still misses
(`2xgdmalen09` at `01`, `03`, `05`, `07`, `13`, `25`; `gdmasrcC0F0` at `01`,
`03`, `05`, `07`) are unchanged findings.

**12. Steal during the speed-switch pause.** *steal_halted* breaks
`dma/hdma_transition_speedchange_oamdma` (`out71`: after the pause a
conflicting read of `C000` returns transfer byte `$2F`; advancing under the
HBlank block that the pause services moves it). Hardware.

**13. Model families.** *model_gate* (no source-bus conflict on MGB, SGB,
SGB2, DMG0, CGB E, AGB; OAM gate kept) breaks no row, golden same: no ROM
measures a conflict outside `dmg08` and `cgb04c`. What is pinned: source
decode, by `sources-GS` (above); the WRAM chip select on MGB-xCPU
(LH52A64N, /CE1 = /CS, CE2 = A14) and on the SGB board (SRAM /CS1 =
`GB./CS`, A14) is the DMG-CPU-06 wiring, so the DMG bus map holds there.
The conflict outcomes (who wins the data lines) are the SoC's and stay
undecided off the two measured models; settles it: the `busy*` matrix on
those models.

## Tasks

```xml
<plan goal="OAM DMA as a bus-ownership model derived from the oamdma row matrix">
  <task id="1" model="opus" deps="none">
    <do>write the OAM-DMA fuzzer and add OAM contents and per-access bus values to the oracle trace</do>
    <test>oamdma_fuzz_matches_oracle on the unmodified tree, 100 seeds per model</test>
    <done>20 000 programs per model run in minutes</done>
  </task>
  <task id="2" model="opus" deps="none">
    <do>tabulate the busyread/busypush/busypop matrix from file names: source page, access address, model, value</do>
    <test>oamdma_matrix.tsv has one line per row of the census under gambatte/oamdma with its expected value parsed</test>
    <done>the table is the single input for the bus map</done>
  </task>
  <analysis id="3" model="fable" deps="2">
    <do>derive the per-model bus map and the conflict rule from the matrix and the schematics; explain the CGB WRAM redirect and the VRAM-source zeroing or mark them measured</do>
    <done>specification: bus map, the rule, and for each matrix cell whether the rule predicts it</done>
    <why>fable recommended: the redirect has no documented mechanism and must not be fitted</why>
  </analysis>
  <task id="4" model="opus" deps="3,1">
    <do>implement the controller and the conflict resolution from the specification</do>
    <test>oamdma evidence table: every matrix cell as (page, address, model) -> value, computed by the bus model</test>
    <done>differential clean on the corpus and the fuzzer</done>
  </task>
  <task id="5" model="opus" deps="4">
    <do>implement the store latency, scan disconnect, retarget and the VRAM-DMA steal advance</do>
    <test>late_sp rungs and hdma_transition_oamdma rows as unit tests on the controller</test>
    <done>differential clean including the dma/ rows</done>
  </task>
  <task id="6" model="sonnet" deps="5">
    <do>flip the default, delete the port, the switch and the gambatte-quoting comments and tests; update docs/hardware-state/dma.md</do>
    <test>the full gate; the provenance check finds no gambatte identifier in interconnect/</test>
    <done>gate green</done>
  </task>
</plan>
```

6 steps: 1 fable (recommended), 4 opus, 1 sonnet. Critical path 2 → 3 → 4 → 5 → 6.

## Risks and size

- The matrix pins values, not wiring. A bus model that predicts every cell is
  still a model; where two models fit, the simpler one is taken and the other
  recorded.
- Composition with VRAM DMA: [vram-dma.md](vram-dma.md) shares the steal
  loop, so that plan lands after this one.
- Size: **M**. About 350 lines across three files.
