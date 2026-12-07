# CGB VRAM DMA (HBlank and general-purpose): rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (gambatte
`memory.cpp` `dma()`, `memory.h`, `video.cpp`, `video.h`,
`next_m0_time.cpp`; GPL-2.0-only). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/`. Lands after
[oam-dma.md](oam-dma.md) (shared steal loop) and before
[interrupts-halt-stop.md](interrupts-halt-stop.md) (the STOP sequence carries
HDMA state).

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| Arming, request and halt-state types, live source/destination counters | `interconnect.rs:112-155, 326-342` | "mirroring gambatte-core's `memevent_hdma` time encoding"; `memory.h` `HdmaState` | port |
| The copy: 2 bytes per stolen M-cycle (1 in double speed), one trailing M-cycle, stop at the `0x10000` crossing, abort when serviced under a gated clock, disarm on bit 7 | `interconnect/hdma.rs:21-101` | `dma()`, six expressions quoted | port |
| FF55 write: cancel latches the written length, arm, immediate block with the LCD off or inside the window, general-purpose request; FF55 readback | `interconnect/hdma.rs:177-213`; `interconnect/memory.rs:343-346` | `nontrivial_ff_write` case `0x55`, `enableHdma` | port |
| FF51-FF54 merge into the live counters | `interconnect/memory.rs:463-485` | cases `0x51-0x54` | derived |
| LCD off kills the arming, LCD on resumes it | `interconnect/memory.rs:439-459` | `video.cpp` `lcdcChange`, one expression quoted | port |
| HBlank edge flags a block; no flag while halted or while a block copies | `interconnect/tick.rs:171-203` | `memevent_hdma`, `EventTimes::flagHdmaReq` | derived |
| Halt defers a flagged block; wake re-flags it or fires on the window | `interconnect/tick.rs:228-241`; `interconnect/hdma.rs:103-157` | `Memory::halt`, `Memory::event` | port (core), clean extensions |
| Trigger level = render end led by one dot; window closes 3 dots before the line ends | `ppu/access.rs:138-178`; `ppu/mod.rs:486-496`; `ppu/render/mode0.rs:94-133` | `next_m0_time.cpp`, `isHdmaPeriod` (expression quoted), "xpos 167" | derived |
| Service only after an opcode fetch, held off during dispatch; invalid sources copy `$FF` | `interconnect/hdma.rs:9-19, 159-175`; `interconnect/bus.rs:205-222`; `cpu/mod.rs:163-185` | SameBoy `GB_cpu_run` / `GB_hdma_run` (Expat) | derived |

Clean already: the arm window's instants (`ppu/access.rs:180-201` body), the
halt view of the window (`:203-230`), the held-prefetch block, all cited to
`dma/hdma_late_*` rungs. In the preparation commit the two window bodies could
not stand (they were written over the removed trigger level and margin) and the
held block's request kind is gone. The window instants survive as the `p`
tables of
[line-start-timeline.md](../hardware-state/line-start-timeline.md) (the halt
view and the arm window, single and double speed) with their rungs; the CPU's
held-prefetch handling survives in `cpu/execute.rs`, reached through the
`Bus::halt_prefetch_held` and `Bus::stop_operand_kept` entries.

## The preparation base

`interconnect/hdma.rs` holds the entry points only, each with its contract and
a `todo!("rederive: vram-dma")` body, plus the opaque `VramDma` state type the
`Interconnect` holds. Entries: `service_vram_dma`, `vram_dma_set_dispatching`,
`vram_dma_has_bus` (read by the OAM DMA tick), `vram_dma_read_ff55`,
`vram_dma_write` (FF51-FF55), `vram_dma_lcd_change`, `vram_dma_mcycle_head`,
`vram_dma_mcycle_tail`, `vram_dma_hblank_level`, `vram_dma_halt_enter`,
`vram_dma_halt_not_taken`, `vram_dma_unhalt`, `vram_dma_halt_prefetch_held`,
`vram_dma_stop_operand_kept`, and the STOP sequence's `vram_dma_stop_begin`,
`vram_dma_stop_operand`, `vram_dma_stop_unswitched`, `vram_dma_stop_no_pause`,
`vram_dma_stop_pause`. The block's stolen M-cycles call
`Interconnect::oam_dma_bus_capture`. The PPU keeps no VRAM-DMA query. The
interconnect and PPU save-state streams keep a `write_vram_dma_state` /
`read_vram_dma_state` hole each, and the interconnect's HALT latch group a
`write_vram_dma_halt_state` / `read_vram_dma_halt_state` hole.

Live: all of it, on CGB. Probed 2026-12-07: removing the window's 3-dot
margin fails 5 census rows (README, probe table).

## Behaviour to preserve

Bytes copied and when; the M-cycles the CPU loses; FF51-FF55 readback at
every instant; interaction with HALT, STOP, interrupt dispatch, LCD on/off
and a running OAM DMA.

## Acceptance

The [gate](README.md#acceptance-gate). Specific: oracle differential over
`gambatte/dma` (229 rows), `same-suite/dma` (4), mealybug `dma/hdma_timing-C`,
`dma/hdma_during_halt-C`, and the HDMA-bearing rows of `gambatte/irq_precedence`
and `speedchange`; a fuzzer writing FF51-FF55, FF40, HALT, STOP, EI/DI and
FF46 at random M-cycle offsets around mode-0 entries, 20 000 programs on
`Cgb`, `CgbE`, `Agb`, both speeds.

## Clean-room procedure

Allowed: Pan Docs `CGB_Registers.md` (VRAM DMA); the hwtests assembly under
`test/hwtests/dma/`; SameSuite `dma/*.asm`; mealybug sources and photos;
`docs/hardware-state/line-start-timeline.md` for the mode-0 instant; oracle
runs. Forbidden: `libgambatte/src/**`, SameBoy `Core/memory.c`,
`sm83_cpu.c`; the text of `interconnect/hdma.rs`, the HDMA types in
`interconnect.rs`, the HDMA parts of `ppu/access.rs` and `interconnect/tick.rs`.

## Evidence map

Rows are under `gambatte/dma/` unless prefixed.

| Behaviour | Hardware evidence | Status |
|---|---|---|
| Block pace and the trailing M-cycle, both speeds | `gdma_cycles_{short,long,2xshort}` (28), `hdma_cycles` (12); mealybug `hdma_timing-C` | pinned two-sided |
| Where in the instruction stream a block is taken | `hdma_start` (12), `dma/hdma_start_ly0`, `hdma_pc_7ffe`, `late_gdma_pc_7ffe`, `dma/hdma_vs_m0int_pc`; `irq_precedence/late_hdma_vs_{ei,ie,tima}` | pinned |
| The mode-0 instant that requests a block, per SCX | `hdma_start_scx*`, `hdma_late_*` rungs | pinned; it is the derived timeline's mode-0 entry |
| Arm inside or outside the HBlank | `hdma_late_enable{,_ds}{,_lcdoffset1,_lcdoffset3}_{1,2}` | pinned two-sided |
| Cancel, and what FF55 reads after | `hdma_late_disable` (12), `dma/hdma_late_length`, `dma/hdma_m3halt_m1unhalt_hdma5` | pinned |
| Destination crossing `0x10000` | `dma_dst_wrap_{1,2}` | pinned |
| Live-counter rewrites | `hdma_late_destl`, `dma/hdma_late_wrambank`; `same-suite/dma/gbc_dma_cont`, `same-suite/dma/gdma_addr_mask` | pinned (task 1 confirms which cells) |
| LCD off: one block at once on arming; an armed transfer when the LCD goes off | `same-suite/dma/hdma_lcd_off`; `dma/hdma_disable_display`, `dma/hdma_disabled_display` | pinned |
| A general-purpose transfer with the display off; a stale FF55 reaching it | `dma/gdma_weird` (to be confirmed by task 1) | **weak**: source-only at the code |
| LCD back on resumes an LCD-off arming | none found | **gap** |
| HALT: no request while halted; wake inside or outside the HBlank | `hdma_late_m0halt*`, `hdma_late_m0unhalt{,_ds}_{1,2}`, `dma/hdma_late_m3halt_m0unhalt` (8), `dma/hdma_m0halt_late_m3unhalt`, mealybug `hdma_during_halt-C` | pinned two-sided |
| A block that meets the M-cycle after HALT | `hdma_late_m3halt_m2unhalt_{ly,inc}` (18), `hdma_late_ei_m3halt_m2unhalt_{ly,pc}` (9) | pinned |
| STOP and the speed-switch pause | `hdma_late_m3speedchange_*` (33), `hdma_transition_speedchange_*` (9), `dma/hdma_m0speedchange_late_m3wakeup`, `dma/hdma_m3speedchange_late_m0wakeup` | pinned |
| The 3-dot margin before the line end in the halt and STOP views | by probe: `hdma_late_enable_lcdoffset3_2`, `hdma_late_m3speedchange_hdma5_scx1_ds_1`, `hdma_late_m3speedchange_read_hdmadst00_scx1_ds_1`, `hdma_late_m3speedchange_tima_scx1_ds_{1,2}` | pinned (5 rows); cite them at the code |
| Invalid sources copy `$FF` | unit test only; the comment notes gambatte behaves differently | **gap** |

## Design

An edge detector on one level, clocked by the CPU.

- **Level** `H = armed AND hblank`, where `hblank` is the derived timeline's
  mode-0 interval on lines 0-143 and is permanently true while the LCD is off.
- **Request** = rising edge of `H` as seen by a latch that only updates while
  the CPU clock runs. Consequences, each to be checked against its rows
  rather than assumed: arming inside an HBlank requests at once (the level
  rises under the write); arming with the LCD off requests exactly one block;
  a HALT that began outside an HBlank and wakes inside one requests on wake,
  one that began inside does not (the latch already held 1); nothing is
  requested while halted. This is the mechanism that replaces the three-state
  halt enum and the LCD-on/LCD-off arming modes.
- **Service** = the CPU grants the bus at its next opcode fetch boundary; the
  copy takes `ceil(bytes / per_cycle)` M-cycles plus one. A request that met
  the cycle after HALT or STOP has no trailing cycle (already derived).
- **Counters** are live registers; FF55 bit 7 is "not armed", set by
  completion, by the `0x10000` stop and by a service under a gated clock.
- The window's end ("3 dots before the line end") is expressed as an instant
  on the line clock with the five rows that bracket it.

If the edge model fails a row the three-state description passes, the row is
the counter-example and the specification records the extra state it needs.

## Migration

1. Mutation census, fuzzer, oracle hook.
2. Specification; implementation in a new module beside `interconnect/hdma.rs`, behind
   `SLOPGB_VRAMDMA=port`; differential clean; default flipped; port deleted.
3. Save states: the VRAM DMA state of the old streams is replaced by the
   latch and the armed bit. Translation from v35 is exact by construction
   of the mapping (armed with the LCD on or off → armed; a halt that began
   inside the window → latch 1; a request the halt deferred → pending
   request); the cross-version check proves it on states saved inside halts
   and blocks. One `STATE_VERSION` bump.

## Tasks

```xml
<plan goal="VRAM DMA as a CPU-clocked edge detector on (armed AND hblank), derived from the dma rows">
  <task id="1" model="opus" deps="none">
    <do>mutation census of the mechanisms in the table; fuzzer; FF51-FF55 and stolen-cycle observables in the oracle trace</do>
    <test>vramdma_fuzz_matches_oracle on the unmodified tree; vramdma_pin_census.tsv lists moved rows per mechanism</test>
    <done>the weak and gap rows of the evidence map are confirmed or corrected</done>
  </task>
  <analysis id="2" model="fable" deps="1">
    <do>derive the request rule: place every hdma_late rung on the line clock and decide whether one CPU-clocked edge latch reproduces the halt, wake, arm and LCD-off rows</do>
    <done>specification with the latch rule, the service point and the per-row check; counter-rows listed if the single latch is not enough</done>
    <why>fable recommended: replaces the mirrored gambatte state machine with a mechanism, across HALT, STOP and LCD state</why>
  </analysis>
  <task id="3" model="opus" deps="2">
    <do>implement request, service and copy from the specification</do>
    <test>vram dma evidence table: gdma_cycles, hdma_cycles, hdma_start and hdma_late_enable rungs as (write instant) -> (observed value)</test>
    <done>differential clean on rows without HALT or STOP</done>
  </task>
  <task id="4" model="opus" deps="3">
    <do>implement the halted and paused cases and the LCD on/off transitions</do>
    <test>the hdma_late_m0halt, m0unhalt, m3halt_m2unhalt and disable_display rungs as unit tests</test>
    <done>differential clean on the corpus and the fuzzer</done>
  </task>
  <task id="5" model="opus" deps="4">
    <do>v35 state translation and the STATE_VERSION bump</do>
    <test>vramdma_state_from_v35_runs_on: oracle states saved inside a halt with a transfer armed, and mid-block, load and stay identical for 30 frames</test>
    <done>savestate_migration passes with the new fixture</done>
  </task>
  <task id="6" model="sonnet" deps="5">
    <do>flip the default, delete the port, the switch and the gambatte-quoting comments and tests; update docs/hardware-state/dma.md</do>
    <test>the full gate; the provenance check finds no gambatte identifier in interconnect/ or ppu/access.rs</test>
    <done>gate green</done>
  </task>
</plan>
```

6 steps: 1 fable (recommended), 4 opus, 1 sonnet. Critical path 1 → 2 → 3 → 4 → 5 → 6.

## Risks and size

- `docs/hardware-state/dma.md` records two offsets that had to land together
  (the LYC-anchor wake and "the HBlank service lag"). The differential keeps
  today's behaviour; it does not resolve that pair.
- The edge model may need a second latch for the speed-switch pause, whose
  wake uses a different window from a HALT wake today.
- Size: **M**. About 450 lines across five files.
