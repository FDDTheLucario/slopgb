# OAM DMA: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (gambatte
`memory.cpp`, `memptrs.cpp`, `memptrs.h`; GPL-2.0-only). Shared rules:
[README](README.md).

Paths are under `crates/slopgb-core/src/`.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Source classes by FF46 page; CGB `$E0-$FF` reads `$FF` | `interconnect.rs:60-79`; `interconnect/oam_dma.rs:133-144` | `OamDmaSrc`, `oamDmaInitSetup`, `oamDmaSrcPtr` | port |
| Bus-conflict page masks per class (`0xFCFF`, `0x0300`, `0xF000`) | `interconnect/oam_dma.rs:167-187` | "transcribed from gambatte-core memptrs.cpp `OamDmaConflictMap`" | data transcription |
| Conflicted CPU reads and writes: read sees the DMA byte, write derails into the OAM slot (wire-AND for DMG WRAM sources), CGB WRAM-region redirect chosen by FF46 bit 4, CGB VRAM-source zeroing | `interconnect/memory.rs:148-171, 194-228`; `interconnect/oam_dma.rs:189-201` | `nontrivial_read` / `nontrivial_write` conflict blocks, two expressions quoted | port |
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
| Byte reaches OAM one M-cycle after its read; scan sees `$FF` while the transfer owns OAM | `late_sp00/01/02/39{x,y}{,_ds}_{1,2}` (about 50 rows), `oamdma_late_halt_stat`, `late_speedchange_stat` | pinned two-sided |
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
4. Save states: the serialized fields (`dma_start`, `dma_run`,
   `dma_pending_oam`, `dma_oam_owned_prev`, `dma_conflict`) keep their
   meaning; if the layout is unchanged no version bump is needed, otherwise
   one bump with an exact field-for-field translation.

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
