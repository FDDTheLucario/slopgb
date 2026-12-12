# CGB VRAM DMA (HBlank and general-purpose): rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (gambatte
`memory.cpp` `dma()`, `memory.h`, `video.cpp`, `video.h`,
`next_m0_time.cpp`; GPL-2.0-only). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/`. Lands after
[oam-dma.md](oam-dma.md) (shared steal loop) and before
[interrupts-halt-stop.md](interrupts-halt-stop.md) (the STOP sequence carries
HDMA state).

## Status (2026-12-08): replaced

The clean-room module is merged on `rederive`; census identical, golden changed only on lines the user's decisions name. Its de-bias pass is merged (2026-12-10, landed on `rederive` as 6a40e1e8, B1): census identical (7199 rows), golden unchanged, one oracle exemption (`oracle_fuzz` seed 3, item 1; see the end of the de-bias section).

Final pass (2026-12-11, [final-debias.md](final-debias.md)): the dispatch guard on the service is measured (no row moves) and marked oracle only in the code; no behaviour change.

Second final pass (2026-12-12, [final-debias.md](final-debias.md#inventory-rows-measured-in-this-pass)): the source wrap (VDMA-18) is pinned by `dma/dma_src_wrap` [cgb04c]; comment added. No behaviour change.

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
| Invalid sources copy `$FF` | unit test only; the comment notes gambatte behaves differently | **gap**; now the undriven bus ([De-bias](#de-bias-rom-source-analysis) 1) |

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

## Specification

Written in the specification role on 2026-12-07 from Pan Docs
(`CGB_Registers.md`, "LCD VRAM DMA Transfers", and its two bus captures
`imgs/hdma_normal_speed.png`, `imgs/hdma_double_speed.png`), the test-ROM
sources (gambatte `test/hwtests/dma/`, SameSuite `dma/`, mealybug
`src/dma/`), [line-start-timeline.md](../hardware-state/line-start-timeline.md)
and oracle runs. It covers the registers, the copy, where a block takes the
bus, and the HBlank request with the CPU running and with the LCD off. The
request rule under HALT and STOP, the clock the request latch runs on and
the LCD-off decision are in [Analysis: task 2](#analysis-task-2), written
after the rest; where the two differ the analysis holds
([its corrections](#8-corrections-to-the-sections-above)).

**Conventions.** Instants are the line clock `p` of the timeline: dots from
the LY change, each M-cycle placed at its read sample (aligned single speed
`p = 2 mod 4`, aligned double speed `p` odd, the `lcdoffset` grids as there).
An event in `(a, b]` is seen by a sample at `s` iff `b <= s`. SS / DS: single
/ double speed. Oracle instants come from `obs_trace <rom> cgb <n> --dump <f>`:
each step line carries the step's cycle count in dots, the M-cycle lines after
it end at that count, and `p` is anchored at an LCD-enable write (line 1's
`p = 0` at `W + 450` SS, `W + 451` DS, the timeline's Method) or at the first
M-cycle reading a changed LY after an odd LY (that M-cycle samples at the
grid's phase). The rows, with every arm, cancel, block and result read placed
on that clock: [rows.tsv](vram-dma/rows.tsv) (235 rows),
[mealybug-hdma_timing.tsv](vram-dma/mealybug-hdma_timing.tsv) (the 48
sub-tests of the one ROM verified on CGB and AGB hardware),
[oracle-probes.tsv](vram-dma/oracle-probes.tsv) (probe programs for the
oracle-only cells; the last six are task 2's), and
[halt-stop-rows.tsv](vram-dma/halt-stop-rows.tsv) (the 126 HALT and STOP
rows, task 2).

### Mechanism

**1. Registers.** FF51-FF54 load two address counters; FF55 is a 7-bit length
counter `L` and a stopped bit `S`.

- Source counter, 16 bits: FF51 loads bits 15-8, FF52 bits 7-4, bits 3-0 are
  cleared (Pan Docs; SameSuite `gdma_addr_mask` writes low nibbles `$F`). It
  counts one per byte and wraps from `FFFF` to `0000` with the transfer going
  on (`dma_src_wrap`: the second block is read from `0000`).
- Destination counter, 16 bits: FF53 loads bits 15-8, FF54 bits 7-4, bits 3-0
  are cleared; the byte goes to VRAM `8000 + (counter AND 1FFF)` in the
  FF4F bank current at the write (Pan Docs' warning; no row). All 16 bits
  count, and the carry out of bit 15 ends the transfer after the block that
  produced it. Why 16 bits:
  `dma_dst_wrap_1` (FF53 = `DF`, start `9FF0`) lands its second block at
  `8000`, `dma_dst_wrap_2` (FF53 = `FF`) does not. A 13-bit counter that
  stops at the VRAM end fails `_1`; a stop at `E000` and above fails `_1`
  too (`DFF0` becomes `E000` and goes on). Only the carry separates the two.
  `gdma_weird_{1,2}` (one block to `FFF0`, the carry at its end) stall
  exactly as `gdma_cycles_short_{1,2}`.
- FF51-FF54 are written into the live counters at any time, between blocks
  of a running transfer included (`hdma_late_destl_{1,2}`; SameSuite
  `gbc_dma_cont`: a second transfer continues where the first stopped). They
  read `$FF` (`ff5{1,2,3,4}_bits`).
- FF55 reads `S << 7 | L`. Each block decrements `L`; the transfer is
  complete when `L` passes `00` to `7F`, which sets `S`: `$FF` after a
  complete transfer (Pan Docs; mealybug sub-tests 6-8; every `gdma_*` row
  reads past it). While a transfer is running `S = 0`.

**2. FF55 writes.**

| state when written | bit 7 | effect | evidence |
|---|---|---|---|
| no HBlank transfer active | 0 | general-purpose transfer of `L + 1` blocks, requested at once | `gdma_*`, `dma_*` |
| no HBlank transfer active | 1 | HBlank transfer active, `S = 0`, `L` = written | `hdma_*`, SameSuite `hdma_lcd_off` (`$83` reads `$02` after its one block) |
| HBlank transfer active | 0 | cancel: inactive, `S = 1`, `L` = written low 7 bits; a request already latched is still served; no general-purpose transfer starts | `hdma_late_disable_{1,2}` (the cancel at `_1` copies nothing, the one at `_2` lets the latched block land); SameSuite `hdma_lcd_off`, `hdma_mode0` (`$80` after writing `$00` with three blocks left); non-zero low bits: oracle only (`$05` reads back `$85`) |
| HBlank transfer active | 1 | `L` = written, stays active, no request | `hdma_late_length_1` (`$81` rewritten to `$80` before the first block: one block, not two); "no request": oracle only |

The carry stop sets `S` too: the oracle reads `$80` OR `L`, `L` counted down
once per copied block, after an HBlank block (LCD on or off) and after a
general-purpose transfer with the LCD on (oracle only, probe `carry`). A
general-purpose transfer that carries with the LCD off reads `$FF` (oracle
only, probe `overflow`, which runs with the LCD off; the code now reads
`$80` OR `L` there too, [De-bias](#de-bias-rom-source-analysis) 2). A
transfer whose last block carries reads `$FF` as any complete one.

**3. Source bus.** Source bytes are read through the cartridge bus and WRAM,
with the banks current at the read (`hdma_late_wrambank_{1,2}`: an SVBK
write sampled before the block changes the byte copied, one after it does
not). Other sources are not on that bus: HRAM reads `$FF`
(`dma_hiram_read_result`: `(8007) = $FF`; `dma_hiram_read`), VRAM and OAM do
not deliver their contents (`dma_vram_read`, `dma_oam_read`: the copy differs
from the source). The oracle copies `$FF` from every source in `8000-9FFF`
and `E000-FFFF`, echo RAM included, and from a RAM-less `A000` it copies the
byte last on the cartridge bus (oracle only beyond HRAM; probe `sources`).
Why this structure: Pan Docs gives `0000-7FFF` and `A000-DFFF` as the
sources; VRAM is the side being written, and OAM, I/O and HRAM sit on the
CPU's internal bus, which the copy does not drive from.

**4. The copy.** A block is 16 bytes at one byte per 2 dots at either CPU
speed (8 M-cycles SS, 16 DS), then one CPU M-cycle in which the CPU still has
no bus. The CPU makes no access for the whole of it. A general-purpose
transfer of `n` blocks runs them back to back with one trailing M-cycle:
`8n + 1` M-cycles SS, `16n + 1` DS. An HBlank transfer copies one block per
request, each with its trailing M-cycle: 9 SS, 17 DS.

- The captures: SS, two source addresses per 1 µs PHI cycle, `0000-000F` in
  8 µs; DS, one per PHI cycle at twice the rate, the same 8 µs. After `000F`
  one M-cycle with A15 high and the address of the CPU's last fetch, then the
  CPU's next fetch.
- Two-sided by the rows: `gdma_cycles_short_{1,2}` (9), `_long_{1,2}` (1025),
  `_short_ds_{1,2}` (17), `_long_ds_{1,2}` (2049), `_2xshort_ds_{1,2}` (two
  transfers, 17 each), `hdma_cycles*_{1,2}` (9 / 17), each pair one M-cycle
  apart on the STAT read that follows; mealybug sub-tests 17-24 and 41-48
  (DIV across one and two blocks).
- Why one trailing M-cycle per transfer and not per block: 128 blocks with
  one each would stall 1152 M-cycles; `gdma_cycles_long_{1,2}` hold it to
  1025 within one M-cycle. Why a CPU M-cycle and not a fixed time: a block
  costs 36 dots SS and 34 DS.

**5. Where a block takes the bus.** A pending request is served in the
M-cycle right after an opcode fetch: the fetched opcode is held, the block
runs, then that instruction executes. No other M-cycle starts a block. The
first M-cycle of an interrupt dispatch counts as an opcode fetch.

- The capture: the fetch at `0194` comes before the 16 source reads.
- `hdma_pc_7ffe` (`$02`): the opcode `FA` is fetched from `8000` before the
  block and its operands after it, from the copied bytes (`FF FF`, so
  `A = IE = $02`).
- `hdma_start_{1,2}`: a data read sampled at 258 comes before the block; a
  fetch sampled at 258 is followed by the block before its data read.
- mealybug sub-tests 5/6, 14/15, 29/30, 38/39 and `hdma_late_destl_1`: an
  operand fetch whose sample sees the request does not start the block (the
  FF55 read after it returns `$00`; the FF54 write after it still lands);
  the next opcode fetch does.
- The alternative, a fixed delay after the request: sub-test 5 needs at least
  two M-cycles after the first sample that sees it and `hdma_start_2` exactly
  one, so no single delay fits.
- Hardware reading: the bus is granted at the CPU's instruction boundary, the
  point where the opcode is latched and interrupts are sampled (the
  timeline's D1: the dispatch samples at the read instant of that M-cycle).
- A general-purpose request is the FF55 write itself; the M-cycle after a
  write's last M-cycle is always an opcode fetch or a dispatch, so its block
  starts two M-cycles after the write (`gdma_*`, `late_gdma_pc_7ffe_{1,2}`).
- `hdma_vs_m0int_pc_scx1_{1,2}`: the oracle serves the block after the
  dispatch's first M-cycle; the row pins only that the pushed PC (`$1033`) is
  the same with and without the transfer.

**6. The HBlank request, CPU running.** A request is latched on a rising edge
of `A AND H`:

- `A`: an HBlank transfer is active.
- `H`, the HBlank level: 1 while the LCD is off; with the LCD on, 1 on lines
  0-143 from `T` to `E` and 0 elsewhere, lines 144-153 included.
- `T`: SS `p (256, 257] + SCX&7`, DS `(255, 256] + SCX&7` (bare lines).
- `E`: the last sample that still sees `H` is `p = 454` SS and `455` DS;
  `H` falls in `(454, 455]` SS, `(455, 456]` DS.
- The edge is taken once per M-cycle, at its start, after an FF55 write
  that committed there ([Analysis: task 2](#analysis-task-2), section 2). A
  latched request stays latched until a block serves it; a cancel does not
  remove it.

What follows, row by row: an arming write between `T` and `E` is served at
the next fetch (`hdma_late_enable{,_ds}{,_lcdoffset*}_1`, SameSuite
`hdma_mode0`); one before `T` waits for `T` (`hdma_start*`, `hdma_cycles*`),
one after `E` for the next line's `T` (`hdma_late_enable*_2`); arming on line
153 waits for line 0 (`hdma_start_ly0_{1,2}`); a cancel sampled before `T`
leaves nothing, one at or after `T` lets the line's block run
(`hdma_late_disable*`); a running transfer takes one block per line
(`hdma_late_length_2`, mealybug sub-tests 21-24); arming with the LCD off is
served at once, and nothing more comes while the LCD stays off
(`hdma_disabled_display_{1,2}`, SameSuite `hdma_lcd_off`, `gdma_addr_mask`);
the LCD going off under an active transfer outside `H` is served at once,
once (`hdma_disable_display_{1,2}`).

Replayed over the oracle's M-cycle stream, this rule with sections 4-5 places
every block of the 103 gambatte running and LCD-off rows, the four SameSuite
rows and the 56 blocks of mealybug `hdma_timing-C`, up to each row's result
read. Past the result read three rows go on with the LCD back on
(`hdma_disable_display_2`, `hdma_disabled_display_2`, SameSuite
`gdma_addr_mask`), where the oracle does what section 7 lists.

**Hardware reading of `T` and `E`.** `T` and `E` are sample comparisons:
`T` is a fetch's sample, `E` a write's. Taken at the M-cycle boundary the
latch is clocked on, they are one instant each at both speeds: the level
rises at `p (254, 255] + SCX`, where FF41 starts reading mode 0, and falls
at `p (0, 1]` of the next line
([Analysis: task 2](#analysis-task-2), section 1, with the rows on both
sides). The implementation needs only the sample comparisons. On lines whose
mode 3 objects or the window lengthen, no row has a transfer. The hypothesis
is that the rise stays on that line's mode-0 reading (oracle only).

**7. Where the edge rule and the oracle part (oracle only, LCD off).** The
rows stop before the LCD comes back on, and the oracle keeps more state than
section 6:

| case | section 6 | oracle | probe / row |
|---|---|---|---|
| armed with the LCD off, one block, LCD on | `H` falls, rises on the LCD-on line's HBlank: block there, then one per line | the same: block after the fetch at `W + 256`, then lines 1, 2 at `p = 258` | `lcdon`; `hdma_disabled_display_2` and SameSuite `gdma_addr_mask` after their result reads |
| armed with the LCD on outside `H`, LCD off (one block), LCD on | blocks resume on the next HBlanks | no block ever again; FF55 keeps reading the transfer active (`$02` of `$83`); a second LCD off copies nothing | `lcdoff_armed`; `hdma_disable_display_2` after its read |
| block taken inside `H`, then LCD off inside the same HBlank | no edge (`H` stays 1): no block | one more block at once | `hblank_lcdoff` |

The last two are a state that section 6's single edge does not have: an
active transfer that the LCD-off write serves once, unconditionally, then
freezes. G8 runs the fuzzer over FF40 and FF55 and will meet both. No
hardware row decides between the two. Decided in
[Analysis: task 2](#analysis-task-2), section 5: the implementation
reproduces the oracle with one rule on the LCD-off write and no extra
state.

### Constants

| constant | value | lower side | upper side | status |
|---|---|---|---|---|
| bytes per block | 16 | Pan Docs; captures | captures | pinned |
| copy rate | 1 byte / 2 dots, both speeds | captures | captures; `gdma_cycles_*` | pinned two-sided |
| block cost | 8 + 1 M-cycles SS, 16 + 1 DS | `gdma_cycles_short_2`, `_ds_2`, `hdma_cycles_2`, `_ds_2` (one M-cycle fewer moves their read back onto mode 3) | `gdma_cycles_short_1`, `_ds_1`, `hdma_cycles_1`, `_ds_1` (one more moves their read onto mode 0) | pinned two-sided |
| trailing M-cycles per general-purpose transfer | 1 | `gdma_cycles_long_2`, `_ds_2` | `gdma_cycles_long_1`, `_ds_1` | pinned two-sided |
| service point | the M-cycle after an opcode fetch | mealybug 5, 14, 29, 38; `hdma_start_1`; `hdma_late_destl_1` (not before) | mealybug 6, 15, 30, 39; `hdma_start_2`; `hdma_pc_7ffe` (not after) | pinned two-sided |
| `T`, SS | `p (256, 257] + SCX&7` | mealybug 14 (SCX 2, fetch at 258 not served); `hdma_start_scx2_1` | mealybug 6 (SCX 1, fetch at 258 served); `hdma_start_scx5_2` (SCX 5, fetch at 262 served) | pinned two-sided |
| `T`, DS | `p (255, 256] + SCX&7` | mealybug 38 (SCX 2, fetch at 257 not served); `hdma_start_scx5_ds_1` | mealybug 30 (SCX 1, fetch at 257 served); `hdma_start_scx5_ds_2` | pinned two-sided |
| cancel against `T` | the same comparison as a fetch: a cancel sampled at `s` stops the line's block iff `s` does not see `T` | `hdma_late_disable_1` (254), `_scx{2,3,5}_1` (258), `_ds_1` (255), `_scx5_ds_1` (259) | `_2` rows: 258, 262, 257, 261 | pinned two-sided |
| `E`, SS | last arming sample 454 | `hdma_late_enable_1` (454), `_lcdoffset3_1` (451) | `hdma_late_enable_lcdoffset3_2` (455), `_2` (2 of the next line) | pinned two-sided |
| `E`, DS | last arming sample 455 | `hdma_late_enable_ds_1` (455), `_ds_lcdoffset1_1` (454) | `_ds_lcdoffset1_2` (456 = 0 of the next line), `_ds_2` (1) | pinned two-sided |
| lines with an HBlank level | 0-143 | `hdma_start_ly0_{1,2}` (armed on 153, served on line 0) | Pan Docs (none in VBlank) | one-sided |
| destination stop | carry out of bit 15 | `dma_dst_wrap_1` (`DFF0` goes on) | `dma_dst_wrap_2` (`FFF0` stops) | pinned two-sided |
| source wrap | `FFFF` to `0000`, goes on | `dma_src_wrap` | none | one-sided |
| HRAM source byte | `$FF` | `dma_hiram_read_result` | same | pinned |
| other invalid source bytes | the undriven external bus (`$FF` once drained) for `8000-9FFF`, `E000-FFFF` ([De-bias](#de-bias-rom-source-analysis) 1; the oracle: `$FF`) | `dma_vram_read`, `dma_oam_read` (not the source data) | none | the value has no row |
| FF55 after a cancel | `$80` OR the written low 7 bits | SameSuite `hdma_lcd_off`, `hdma_mode0` (written `$00`) | none for non-zero bits | zero write pinned, the rest oracle only |

### Evidence table

| behaviour | evidence (expected value) | status |
|---|---|---|
| FF51-FF54 read `$FF` | `ff5{1,2,3,4}_bits` (`FF`) | pinned |
| address low nibbles ignored, FF53 bits 7-5 ignored for the VRAM address | Pan Docs; SameSuite `gdma_addr_mask` (tile at `8800` from `$68 / $0F` writes) | pinned |
| counters live; a later transfer continues | `hdma_late_destl_{1,2}` (`0` / `1`), SameSuite `gbc_dma_cont` | pinned two-sided |
| destination carry stops, `DFF0` goes on | `dma_dst_wrap_{1,2}` (`1` / `0`) | pinned two-sided |
| source wraps | `dma_src_wrap` (`1`: ROM byte `0000` = `$01`) | one-sided |
| source bank read at copy time | `hdma_late_wrambank_{1,2}` (`0` / `1`) | pinned two-sided |
| HRAM, VRAM, OAM sources | `dma_hiram_read_result` (`1`: `$FF`), `dma_hiram_read`, `dma_vram_read`, `dma_oam_read` (`7`: the first compared byte differs) | HRAM pinned, VRAM / OAM "not the source" |
| copy rate, block and transfer cost | captures; `gdma_cycles_*` (28, `3` / `0`), `hdma_cycles*` (12), `gdma_start_1`, `gdma_weird_{1,2}`; mealybug 17-24, 41-48 | pinned two-sided |
| service after an opcode fetch | captures; `hdma_pc_7ffe` (`02`); `hdma_start*`; `hdma_late_destl_1`; mealybug 5-8, 13-16, 29-32, 37-40 | pinned two-sided |
| block inside a dispatch | `hdma_vs_m0int_pc_scx1_{1,2}` (`1033` both) | PC unchanged pinned; the position oracle only |
| fetch from locked VRAM next to a general-purpose write | `late_gdma_pc_7ffe_{1,2}` (`02` / `00`): the fetch at 82 reads the old byte, the one at 86 reads `$FF` (the CGB VRAM lock `(84, 85]`) | pinned; a VRAM-lock row, the copy only "after the fetch" |
| `T` per SCX and speed | `hdma_start*` (14), mealybug 1-16, 25-40 | pinned two-sided |
| cancel cut-off; a latched request survives the cancel | `hdma_late_disable*` (12) | pinned two-sided |
| arming inside `H`; `E` | `hdma_late_enable*` (8), SameSuite `hdma_mode0` (`$02`) | pinned two-sided |
| length rewrite while active | `hdma_late_length_{1,2}` (`0` / `1`) | `_1` pinned; "no request" oracle only |
| FF55 readback: running, complete, cancelled | mealybug 5-8, 13-16 (`00` / `FF`); SameSuite `hdma_lcd_off`, `hdma_mode0` (`$02`, `$80`) | pinned |
| LCD off: one block on arming, one on the LCD-off write, none after | `hdma_disabled_display_{1,2}`, `hdma_disable_display_{1,2}` (`1` / `0`); SameSuite `hdma_lcd_off` | pinned |
| LCD back on | none | oracle only (section 7) |
| a running OAM DMA reading the bus during a block | `hdma_transition_oamdma_1` (`509E529C`: OAM bytes 1 and 3 hold the source bytes `9E`, `9C` at ROM `0001`, `0003`), `_2`, `hdma_transition_speedchange_oamdma` | rows pinned; they wait in HALT, so open with task 2; the capture rule is [oam-dma](oam-dma.md)'s |

### Oracle-only behaviours

| behaviour | oracle | what would settle it |
|---|---|---|
| invalid sources other than HRAM | `$FF` for `8000-9FFF`, `E000-FFFF`; the last cartridge-bus byte for a RAM-less `A000` (probe `sources`); now the undriven bus for all ([De-bias](#de-bias-rom-source-analysis) 1) | a CGB run of the probe: one-block transfers from echo RAM, `FEA0`, `FF00`, VRAM, OAM, read back |
| cancel with non-zero low bits | `$80` OR the written bits (probe `cancel`) | a CGB read of FF55 after cancelling with `$05` |
| bit-7 rewrite of an active transfer inside `H` | no request | a CGB rewrite inside the HBlank whose block was taken, VRAM read back |
| destination carry: stall and FF55 | stall stops after the carrying block; FF55 `$80` OR `L` after an HBlank block and after a general-purpose transfer with the LCD on (probe `carry`) | a DIV-timed carry and an FF55 read, as mealybug `hdma_timing-C` does for whole blocks |
| destination carry of a general-purpose transfer with the LCD off: FF55 | `$FF`, as a complete transfer (probe `overflow`, LCD off); now `$80 \| L` as with the LCD on ([De-bias](#de-bias-rom-source-analysis) 2) | a CGB read of FF55 after such a carry with the LCD off |
| the block's place in a dispatch | after the dispatch's first M-cycle | a dispatch row whose pushed PC or a bus read depends on it |
| `T` on object and window lines | one dot after that line's mode-0 interrupt rise | an `hdma_start`-style ladder with objects |
| LCD back on, and the LCD-off freeze (section 7) | three cases, probes `lcdon`, `lcdoff_armed`, `hblank_lcdoff`; the freeze and the extra block are removed ([De-bias](#de-bias-rom-source-analysis) 4) | the two small ROMs of the README's open-evidence row: arm with the LCD off / on, LCD off, LCD on, read FF55 and VRAM a few lines later; plus the LCD off inside a served HBlank |
| the LCD-on line's HBlank instant for a block | served after the fetch at `W + 256` | an `hdma_start` ladder on the LCD-on line |

### Per family

| family (rows) | predicted | not predicted |
|---|---|---|
| `ff5*_bits` (4), `dma_*` (7) | all | VRAM / OAM source values beyond "not the source" (oracle only) |
| `gdma_cycles_*` (28), `gdma_start` (1), `gdma_weird` (2), `late_gdma_pc_7ffe` (2) | all | none |
| `hdma_start*` (14), `hdma_cycles*` (12) | all | none |
| `hdma_late_enable*` (8), `hdma_late_disable*` (12) | all | none |
| `hdma_late_destl` (2), `hdma_late_wrambank` (2), `hdma_late_length` (2), `hdma_pc_7ffe` (1), `hdma_vs_m0int_pc` (2) | all | the block's place inside the dispatch (oracle only) |
| `hdma_disable_display` (2), `hdma_disabled_display` (2) | all, to the result read | past it, section 7 |
| SameSuite `dma` (4) | all | `gdma_addr_mask` past its result: section 7 |
| mealybug `hdma_timing-C` (48 sub-tests) | all | none |
| the 126 HALT / STOP rows and mealybug `hdma_during_halt-C` | all ([Analysis: task 2](#analysis-task-2)) | one boundary after a HALT that does not hold; the order inside a prefetch-latched block (oracle only) |

Corrections to the [evidence map](#evidence-map): `gdma_weird` is a one-block
general-purpose transfer to `FFF0` with the display on (the carry at its
end), not a display-off case; "invalid sources copy `$FF`" has a row for HRAM
(`dma_hiram_read_result`); `gdma_addr_mask` pins the address masks, not a
live rewrite, and `hdma_late_wrambank` the bank at copy time;
`hdma_vs_m0int_pc` pins only the pushed PC.

### Open: HALT and STOP

Left open by the first specification session; done in
[Analysis: task 2](#analysis-task-2), which places each of these rows on the
line clock.

| family | rows |
|---|---|
| `hdma_late_m0halt*`, `hdma_late_m0unhalt*` | 8, 4 |
| `hdma_late_m3halt_m0unhalt*`, `hdma_late_m3halt_m2unhalt{,_ly,_inc}*`, `hdma_late_ei_m3halt_m2unhalt_{ly,pc}*` | 8, 22, 9 |
| `hdma_m0halt_late_m3unhalt*`, `hdma_m{1,2}halt_m0unhalt_hdma5`, `hdma_m3halt_m1unhalt_hdma5` | 2, 2, 1 |
| `hdma_ei_m3halt_m0unhalt_ly*`, `hdma_m3halt_m0unhalt_ly*` | 2, 2 |
| `hdma_late_if_and_ie_halt*` | 2 |
| `hdma_transition_*halt*` | 11 |
| `hdma_late_m3speedchange_*`, `hdma_late_speedchange_inc*`, `hdma_m0speedchange_late_m3wakeup*`, `hdma_m3speedchange_late_m0wakeup*`, `hdma_transition_speedchange_*` | 33, 3, 4, 2, 9 |
| `hdma_transition_oamdma*` | 2 |
| mealybug `hdma_during_halt-C` | 1 |

What it starts from: sections 1-6 (not yet checked against these rows); the
timeline's derived instants for these rows (a halt
sees the ending HBlank to `p (2, 3]`; `hdma_late_if_and_ie_halt_{1,2}`; the
held-prefetch rows in its Interrupts table); FF55 reading `$80` after the
switch in `hdma_late_m3speedchange_hdma5_scx{1,2}_2` (stopped, `L`
unchanged). Sections 1-3 already give the data path these rows read back.

### Analysis: task 2

Written in the specification role on 2026-12-07, from the same evidence as
the sections above plus gbctr (its instruction model: every instruction's last
M-cycle is the next opcode's fetch; "HALT: Halt system clock", "STOP: Stop
system and main clocks") and the two Pan Docs captures read again. Method:
every HALT and STOP row placed on the line clock from oracle dumps
([halt-stop-rows.tsv](vram-dma/halt-stop-rows.tsv), 126 rows), then the rule
below replayed over the oracle's M-cycle stream for all 229 `gambatte/dma`
rows, the four SameSuite rows and both mealybug ROMs (the 56 blocks of
`hdma_timing-C` among them): every block and every STOP outcome lands where
the oracle has it, with the one exception rule of section 3.
[Open](#open-after-task-2) lists what is left.

**Result.** One latch reproduces the halt, wake, arm, cancel and STOP rows.
It needs no halt enum and no second latch for the speed switch. It is clocked
once per M-cycle by the CPU's system clock, the clock HALT and STOP stop. Two
behaviours are outside it and only the oracle has them: the LCD-off write
(section 5 below) and one M-cycle after a HALT that does not hold (section 3).

#### 1. The latch's clock and the level

The sample-gauge constants of section 6 (`T`, `E`) are right as comparisons
but are not one instant each. They become one instant each, the same at both
speeds, when the latch is clocked at the **M-cycle boundary**: the start of
each M-cycle, half an M-cycle before that M-cycle's read sample (`b = s - 2`
single speed, `s - 1` double speed, `s` the sample `p`).

- That boundary is where the timeline's D3 puts a CGB register write: it
  commits `(1, 2]` dots after its own M-cycle's sample in single speed and
  `(0, 1]` in double speed, the start of the next M-cycle. D3 comes from STAT
  and IF rows only, so the two derivations are independent.
- The capture shows the clock: PHI has one period per M-cycle and runs
  through a block. gbctr names it as what HALT halts.

On that clock the HBlank level `H` is:

| edge | instant, both speeds | lower side (a tick here does not see the new level) | upper side (a tick here sees it) |
|---|---|---|---|
| rises | `p (254, 255] + SCX&7`, bare line: the instant FF41 starts reading mode 0 and VRAM and OAM open (timeline, access locks) | SS: mealybug 14 and `hdma_late_m3halt_m2unhalt_scx2_1` (SCX 2, cycle sampled 258, tick 256); `hdma_late_m3speedchange_hdma5_scx2_1`. DS: mealybug 38 (SCX 2, sampled 257, tick 256); `hdma_late_m3speedchange_hdma5_scx2_ds_1` | SS: mealybug 6 and `hdma_late_m3halt_m2unhalt_scx1_2` (SCX 1, sampled 258, tick 256); `hdma_late_m3speedchange_hdma5_scx1_2`. DS: mealybug 30 (SCX 1, sampled 257, tick 256); `hdma_late_m3speedchange_hdma5_scx1_ds_2` |
| falls | `p (0, 1]` of the next line | tick at 0: `hdma_late_enable_1` (write sampled 454, commits at the boundary 0), `hdma_late_m0halt_1` (prefetch sampled 2), `hdma_late_m0unhalt_2` (first cycle sampled 2); DS `hdma_late_enable_ds_1`, `hdma_late_m0halt_ds_1`, `hdma_late_m0unhalt_ds_2` (sampled 1). Tick at 455: `hdma_late_enable_ds_lcdoffset1_1`, `hdma_late_m0halt_ds_lcdoffset1_1` | tick at 1: `hdma_late_enable_lcdoffset3_2` (write sampled 455), `hdma_late_m0halt_lcdoffset3_2` (prefetch sampled 3); DS `hdma_late_enable_ds_lcdoffset1_2`, `hdma_late_m0halt_ds_lcdoffset1_2` (sampled 2) |

Both edges are pinned two-sided at both speeds, the rise through SCX (one dot
per step) and the fall through the `lcdoffset` grids. The rise is in the
timeline's LY class (same `p` at both speeds), where section 6 had it in the
interrupt-rise class: that was the sample gauge. The fall is one dot after the
LY change.

What is derived and what is gauge: the rows fix `b = s - d` only up to
`d(SS) - d(DS) = 1`. Both edges require that same relation, which is the
finding: one latch on one clock sees one level. `d = 2, 1` is chosen because it
is half an M-cycle at either speed, it is D3's write instant, and it puts the
rise on the VRAM release. `d = 3, 2` would put the fall on the LY change and
the rise a dot before the release; no row tells the two apart. The
implementation compares samples (`s >= 257 + SCX` single speed, `256 + SCX`
double speed for the rise; `s <= 2` and `s <= 1` for the fall) and needs no
gauge.

The halt view of the timeline ("a halt sees the ending hblank to `p (2, 3]`")
and the arm window ("sampled before `p (-2, -1]`") are this one fall, read at
the prefetch's sample and at the write's sample. They are one M-cycle apart
because a write commits at the boundary the next M-cycle starts on.

#### 2. The rule

State: `A` (an HBlank transfer is active), `Q` (the latch), `R` (a block is
requested), besides the counters and `S` of section 1.

1. **Tick.** At each M-cycle boundary at which the system clock runs:
   `level = A AND H`; if `level` and not `Q` and no block is being copied,
   `R` is set; then `Q = level`.
2. **Writes** commit at the boundary that ends their M-cycle, before that
   boundary's tick. Arming inside `H` therefore requests at once
   (`hdma_late_enable*`), a cancel committing at the boundary the level rises
   on leaves nothing (`hdma_late_disable*_1`), and one committing a boundary
   later leaves `R` set (`_2`).
3. **Service.** A block starts after the first opcode-fetch M-cycle whose own
   boundary has `R` set (section 5). The fetch M-cycles are: an instruction's
   opcode fetch, the first M-cycle of an interrupt dispatch, the M-cycle
   after HALT's opcode (HALT's prefetch) and the M-cycle after STOP's opcode
   (its operand read). In gbctr's model those two are fetches like any other:
   HALT and STOP are one-M-cycle instructions whose M-cycle loads the next
   byte into the instruction register.
4. **The clock runs** in every M-cycle of a running CPU, in HALT's prefetch,
   in STOP's operand cycle and through a block (copy and trailing cycles). It
   does not run in a halted M-cycle or in the speed-switch pause. The first
   M-cycle after a wake or a pause ticks at its own start.
5. **A level that rises while a block copies requests nothing** and still
   sets `Q`.

Why the latch is on `A AND H` and not on `H`: arming inside the HBlank and
arming with the LCD off both copy one block, and with `Q` on `H` alone
neither would. Why rule 5 is a row and not a guess:
`hdma_transition_halt_late_unhalt_scx1_{1,2}` and
`hdma_transition_ei_halt_late_unhalt_scx1_{1,2}` put a resumed block's copy
around the boundary the level rises on (256, SCX 1). In `_2` the copy ends
at that boundary, the tick there belongs to the next fetch and the fetch is
served (`FF`); in `_1` the last copy cycle starts on it and nothing is
served on that line (`00`).

Checked against the Design section's four consequences: arming inside an
HBlank requests at once; arming with the LCD off requests one block; a HALT
that began outside the HBlank and wakes inside one requests on wake
(`hdma_late_m0halt*_2`, `hdma_m{1,2}halt_m0unhalt_hdma5`,
`hdma_late_m3halt_m0unhalt_scx1_{1,2}`), one that began inside does not
(`hdma_late_m0halt*_1`); nothing is requested while halted (mealybug
`hdma_during_halt-C`, verified on CGB and AGB: FF55 reads `$01` after three
halted lines). All hold.

#### 3. HALT

`f` is the M-cycle that fetches the HALT opcode, `pf` the prefetch after it;
samples are `p`.

| case | rows (sample of `pf` or of the first cycle after the wake) | what the latch does | pinned |
|---|---|---|---|
| halt across the HBlank's end | `hdma_late_m0halt_{1,2}` (`pf` 2 / 6), `_lcdoffset3_{1,2}` (455 / 3), `_ds_{1,2}` (1 / 3), `_ds_lcdoffset1_{1,2}` (0 / 2) | `pf` still ticks: level seen there, `Q` stays 1 and the wake inside a later HBlank requests nothing (`00`); level gone, `Q = 0` and the wake requests (`FF`) | two-sided, both speeds |
| wake across the HBlank's end, `Q = 0` | `hdma_late_m0unhalt_{2,1}` (first cycle 2 / 6), `_ds_{2,1}` (1 / 3) | the first cycle's own tick: level still up, request, block after that cycle (`FF`); gone, none (`00`) | two-sided, both speeds |
| wake across the HBlank's start, `Q = 1` | `hdma_m0halt_late_m3unhalt_scx1_{1,2}` (first cycle 254 / 258; boundary 256) | first tick before the rise clears `Q` and the next one requests (`FF`); first tick on the level finds `Q = 1`: nothing on that line (`00`) | two-sided |
| halt across the HBlank's start, `Q = 0` | `hdma_late_m3halt_m2unhalt_scx1_{1,2}` (`pf` 254 / 258), `_scx2_{1,2}` (258 / 262); `_inc_*`, `_ly_*`, `hdma_late_ei_m3halt_m2unhalt_{ly,pc}_*` | the rise seen by `f`: block after `f`, then the HALT (9 M-cycles). Seen first by `pf`: `R` is set and the clock stops under it | two-sided per SCX |
| HALT that does not hold | `hdma_late_if_and_ie_halt_{1,2}` (`pf` 254 / 258) | `pf` is a fetch: a rise at its boundary is served after it (`02`). One M-cycle later the cycle is the operand read, so nothing is served before the read at 266 (`00`) | two-sided |

**A request the prefetch latched.** The clock stops with `R` set, and the
block cannot be copied until it runs again (`hdma_during_halt-C`). On the
wake the rows give:

- nine M-cycles more than a wake without a request, with `IME` clear and
  set: `hdma_late_m3halt_m2unhalt_ly_scx{1,2}_{3,4}` and
  `hdma_late_ei_m3halt_m2unhalt_ly_scx1_{3,4}` read LY on the same two rungs
  as `_{1,2}`, whose nine M-cycles are an ordinary HBlank block;
- the prefetched instruction runs with PC not advanced: a one-byte one runs
  twice (`hdma_late_m3halt_m2unhalt_inc_scx{1,2}_2`: `A = 02`), `ld a,(nn)`
  reads its own opcode as the low address byte
  (`hdma_transition_halt_late_unhalt_ldaaimm_hdma_scx1_1`,
  `hdma_transition_halt_m0unhalt_ldaaimm_scx1_cgb04c_out02`: the byte at
  `80FA`);
- what runs is the opcode latched by `pf`, not a byte read on the wake:
  `hdma_transition_7fffhalt_inc_m3unhalt_cgb04c_out01` halts at `7FFF`, `pf`
  reads `inc a` from VRAM while it is open, the wake comes in mode 3 where
  `8000` reads `$FF`, and `A` is `01`: `inc a` ran once, then `rst 38` from
  the locked read. `hdma_transition_halt_hdmadst_unhalt_cgb04c_out01` is the
  same with the block overwriting the byte: the new byte runs second;
- with `IME` set the dispatch pushes the address of the prefetched byte
  (`hdma_late_ei_m3halt_m2unhalt_pc_scx1_{1,2,3}`: `AC`, `AD`, `AE`);
- the cycle after the block is a fetch again when the instruction is one
  M-cycle long, and is served if the level rose
  (`hdma_transition_halt_late_unhalt_ldaaimm_hdma_scx1_2` and
  `hdma_transition_halt_late_unhalt_scx1_2`, where a `nop` is prefetched:
  second block on the same line); with `ld a,(nn)` prefetched it is an
  operand read and is not (`..._ldaaimm_hdma_scx1_1`: `80FA` still `00`).

Hardware reading: this is the block of section 4 taken at a fetch whose PC
did not advance. A block freezes the CPU after a fetch with the opcode in
the instruction register and resumes it there. HALT's prefetch does not
advance PC (the same fact as the HALT that does not hold: timeline, HALT
entry). So after the block the CPU is where a HALT that did not hold would
be, and by then the interrupt flag has released the halt. Nine M-cycles is
the eight of the copy and one more. The oracle's order is: the first cycle
after the wake reads the prefetched address and its byte is discarded, eight
copy cycles, no trailing cycle, then the latched opcode executes. Eight copy
cycles then the trailing cycle fits every row equally; only the oracle
chooses, and a bus capture of a wake with the request pending would settle
it.

**Oracle only: the M-cycle after a prefetch that did not hold** (removed
from the code: [De-bias](#de-bias-rom-source-analysis) 6). In
`hdma_late_if_and_ie_halt_1` the level rises at the boundary of the operand
read after `pf`. The row ends at the read (`00`), which the rule gives. Past
it the rule serves the next opcode fetch (sampled 270); the oracle copies
nothing on that line and takes line 2's block: at that one boundary it sets
`Q` without `R`. Probes (the row's ROM with the HALT moved one, two and
three bytes earlier): a rise two or more M-cycles after `pf` is served at
the next fetch. No row sees the difference. To pass G8 the implementation
drops a request at that one boundary; a hardware run of the row with a
second read of `80FA` two M-cycles later would settle it.

#### 4. STOP with a speed switch

`f` fetches the STOP opcode, `op` is the operand cycle after it. All 51 rows
switch speed (KEY1 armed, IE = 0).

| case | rows | outcome | pinned |
|---|---|---|---|
| no request by `op` | `hdma_late_m3speedchange_hdma5_scx1_1`, `_scx2_1`, `_ds_1` rungs | nothing during the pause; FF55 unchanged after it (`00`) | yes |
| pause held with `Q = 0`, first cycle after it on the level | `hdma_m3speedchange_late_m0wakeup_{1,2}` (first cycle sampled 455 / 3, double speed) | tick at 454 requests, block after that cycle (`FF`); at 2 the level is gone (`00`) | two-sided |
| pause held with `Q = 1` | `hdma_m0speedchange_late_m3wakeup_scx1_{1,2}` (first cycle 255 / 259), `_scx2_{1,2}` | first tick before the rise, a later one requests (`FF`); first tick on the level: `Q` was 1, nothing (`00`) | two-sided |
| the rise seen by `f` | `hdma_late_m3speedchange_hdma5_scx{1,2}_3`, `_inc_scx1_3`, `_ly_scx1_{5,6}`; `_tima_scx1_ds_{5,6}`, `hdma_late_speedchange_inc_scx1_ds_3` | ordinary block after `f` (9 / 17 M-cycles), then the switch | yes |
| the rise seen first by `op`, entering double speed | `hdma_late_m3speedchange_hdma5_scx{1,2}_2` (`80`), `hdma_transition_speedchange_hdmalen{00,01,7f}_hdma5_scx1*` (`80`, `81`, `FF`), `_read_hdmadst00_scx{1,2}_2` (`9F`), `hdmalen{01,7f}_hdmadst10_scx1*` (`00`), `_inc_scx1_2` (`02`), `_ly_scx1_{3,4}`, `hdma_transition_speedchange_7fffstop_inc_cgb04c_out02`, `hdma_transition_speedchange_ldaaimm_scx1_cgb04c_outFF` | the transfer ends: `S = 1`, `L` unchanged, no later block; the block's first byte is in VRAM after the pause; the switch is one double-speed M-cycle longer and the operand byte runs once as an instruction | yes, except bytes 1-15 |
| the rise seen first by `op`, leaving double speed | `hdma_late_m3speedchange_hdma5_scx{1,2}_ds_2` (`FF`), `_read_hdmadst00_scx{1,2}_ds_2` (`9F`), `_tima_scx1_ds_{3,4}`, `hdma_late_speedchange_inc_scx1_ds_2` (`02`), `hdma_transition_speedchange_ldaaimm_scx1_ds_cgb04c_out03` | a whole block with its ordinary bookkeeping (`L` decremented, `$FF` when it was the last); the switch is 36 dots longer; the operand byte runs once, after the copy (it reads the copied byte) | yes |

The latch needs nothing new here: `Q` is held through the pause as through a
halt, `f` and `op` tick, and the first cycle after the pause ticks at its
start. (The timeline's implementation table said the first M-cycle after a
pause takes no request; `hdma_m3speedchange_late_m0wakeup_1` is served after
exactly that cycle, and the table is corrected.)

The request in the operand cycle is the STOP form of the prefetch case: the
operand cycle is the fetch that loads the next byte, the request freezes the
CPU there, and the byte runs afterwards (once, PC having advanced). What the
two directions do with the copy is pinned and asymmetric: entering double
speed, it costs the CPU no time and ends the transfer without counting the
block; leaving, it costs its 32 dots and counts. The dots add up in both:
the extra time is the copy (0 or 32 dots) plus the operand instruction at
the new speed (2 or 4 dots for one M-cycle; `ld a,(nn)` three M-cycles
more). No evidence in reach explains the asymmetry (there is no CGB
netlist); the specification states the two outcomes as observed. Oracle
only: entering, all 16 bytes are copied (probe: the row's ROM reading
`8001`, `8007`, `8008`, `800F`: the source bytes; `8010` untouched).

Not covered by any row: a STOP that does not switch speed, a STOP with an
interrupt pending (no pause), a general-purpose request meeting a STOP. The
preparation base has entries for them
(`vram_dma_stop_unswitched`, `vram_dma_stop_no_pause`); they are oracle
only and not characterised here.

#### 5. LCD off and on

Decision for section 7 (superseded by [De-bias](#de-bias-rom-source-analysis) 4: the code now has the
plain latch and no LCD-off rule): the implementation reproduces the oracle,
as the gate requires for oracle-only behaviour, and it can do so without a
new mode. The oracle's behaviour is one rule on the LCD-off write, on top of the
latch with `H = 1` while the LCD is off:

- **LCD-off write with `A = 1`:** `R` is set whatever `Q` holds; when that
  block has been copied `A` is cleared and `S` is not set.

The state it leaves, `A = 0` and `S = 0` with `L` counted down once, is the
state of section 2's first table row read with bit 7 clear. Every probe
follows from that with no further rule:

| probe (arm `$83` unless noted) | oracle | by the rule |
|---|---|---|
| armed LCD on outside `H`; LCD off; LCD on | one block at the LCD-off write; none on any later line; FF55 `$02` | block; `A = 0`, so no level; `S = 0` reads `$02` |
| the same, then FF55 = `$83` (LCD on) | `$03`, then a block on that line's HBlank and each line after | `A = 0`: the write arms |
| the same, then FF55 = `$00` | a general-purpose transfer of one block, `$FF` | `A = 0`: bit 7 clear starts a general-purpose transfer |
| the same, FF55 = `$05` with the LCD still off | six blocks, `$FF` | the same |
| the same, FF55 = `$83` with the LCD still off | one block at once; LCD on: one per line | arms; level already up |
| the same, LCD off and on again | nothing | `A = 0` |
| block taken inside `H` (arming, or the line's own request), LCD off inside that HBlank | one more block at the LCD-off write, then as the first row | `R` set although `Q = 1` |
| LCD off in mode 3 after two lines' blocks | one block, then as the first row | the same |
| armed with the LCD off (`$85`); LCD on; LCD off on line 1 | one block on arming, one on the LCD-on line, one at the LCD-off write; then none | arming under LCD off is the plain latch; the LCD-off write rule applies whenever `A = 1` |
| armed with the LCD off; LCD on | one block on arming, then one after the first fetch sampled `W + 256` or later, then one per line | plain latch: the LCD-on write drops the level, the LCD-on line's HBlank raises it |
| armed with the LCD off; FF55 = `$85`; FF55 = `$02` | `$05`, no block; `$82` | section 2: rewrite keeps `A`, no edge; cancel |

Hardware rows cover only the first row's first clause
(`hdma_disable_display_{1,2}`) and arming under LCD off
(`hdma_disabled_display_{1,2}`, SameSuite `hdma_lcd_off`). The plain latch
agrees with them and differs from the oracle exactly in what the rule adds:
it would request at the LCD-off write only when `Q = 0`, and it would leave
`A` set so that blocks resume when the LCD comes back. Which of the two a CGB
does is open; the two small ROMs of the README's open-evidence row decide the
`A` clause, and an LCD-off inside a served HBlank decides the `Q` clause.

The LCD-on line: the level rises two dots later than on other lines, with
its mode-0 reading (timeline: FF41 reads mode 0 from `251 + SCX` dots after
the enabling M-cycle starts, `252 + SCX` in double speed). The probes bracket
it only to four dots (a fetch sampled `W + 252` is not served, one at
`W + 256` is).

#### 6. Per family

All 126 rows are in [halt-stop-rows.tsv](vram-dma/halt-stop-rows.tsv) with
the gate's two samples, the latch before and after the resume, each block
and what decides the row. Summary:

| family | rows | decided by |
|---|---|---|
| `hdma_late_m0halt*` | 8 | the fall seen or not by the prefetch's tick |
| `hdma_late_m0unhalt*` | 4 | the fall seen or not by the first cycle after the wake |
| `hdma_m0halt_late_m3unhalt*` | 2 | `Q = 1` held through the halt against the rise |
| `hdma_m{1,2}halt_m0unhalt_hdma5`, `hdma_m3halt_m1unhalt_hdma5` | 3 | wake inside the HBlank with `Q = 0` requests; wake in VBlank does not |
| `hdma_late_m3halt_m0unhalt*`, `hdma_m3halt_m0unhalt_ly*`, `hdma_ei_m3halt_m0unhalt_ly*` | 8, 2, 2 | the same; rungs 3 (SCX 1) and 3 (SCX 2) are a prefetch-latched request resumed inside the HBlank |
| `hdma_late_m3halt_m2unhalt*` (plain, `_ly`, `_inc`), `hdma_late_ei_m3halt_m2unhalt_{ly,pc}*` | 4, 12, 6, 9 | the rise seen by the HALT fetch, by the prefetch, or by neither |
| `hdma_late_if_and_ie_halt*` | 2 | the prefetch of a HALT that does not hold is a fetch; the cycle after it is not |
| `hdma_transition_*halt*` | 11 | the prefetch-latched block: latched opcode runs, PC not advanced, a rise during the copy lost |
| `hdma_transition_oamdma_{1,2}` | 2 | the same block under a running OAM DMA (bytes: [oam-dma](oam-dma.md)) |
| `hdma_late_m3speedchange_*`, `hdma_late_speedchange_inc*` | 33, 3 | the rise seen by the STOP fetch, by the operand cycle, or by neither |
| `hdma_m0speedchange_late_m3wakeup*`, `hdma_m3speedchange_late_m0wakeup*` | 4, 2 | `Q` held through the pause |
| `hdma_transition_speedchange_*` | 9 | the operand-cycle request, entering and leaving |
| mealybug `hdma_during_halt-C` | 1 | no tick while halted |

#### 7. Oracle only, after this task

Moved to derived (rows cited above): the request rule under HALT and under
a switching STOP; the halt view and the arm window as one fall instant; the
"3-dot margin before the line end" of the evidence map, which is the fall at
`p (0, 1]` seen through a sample gauge (the five probe rows are
`hdma_late_enable_lcdoffset3_2`, whose write commits at the boundary 1, and
`hdma_late_m3speedchange_hdma5_scx1_ds_1`,
`hdma_late_m3speedchange_read_hdmadst00_scx1_ds_1` and
`hdma_late_m3speedchange_tima_scx1_ds_{1,2}`, which leave double speed with
`Q = 0` and whose first cycle after the pause is sampled at 5, boundary 3:
the level is gone and nothing is requested).

"No request on a bit-7 rewrite of an active transfer inside `H`" follows from
the latch being on `A AND H` (no edge), but has no row of its own: it stays
oracle only as listed above.

Still oracle only, with what would settle each:

| behaviour | oracle | what would settle it |
|---|---|---|
| the LCD-off write's rule (section 5; removed, [De-bias](#de-bias-rom-source-analysis) 4) | block whatever `Q`; `A` cleared without `S` | the README's two ROMs; an LCD-off inside a served HBlank, VRAM and FF55 read back |
| the M-cycle after a prefetch that did not hold (removed, [De-bias](#de-bias-rom-source-analysis) 6) | a rise at its boundary sets `Q` without `R` | `hdma_late_if_and_ie_halt_1` with a second read two M-cycles later, on a CGB |
| order inside the nine M-cycles of a prefetch-latched block | lead cycle, eight copy cycles, no trailing cycle | a bus capture of a HALT wake with the request pending |
| entering double speed with the request in the operand cycle: bytes 1-15, and when the copy runs | all 16 copied; time not observable | the row's ROM reading the other bytes; a bus capture across the switch |
| STOP without a switch, STOP with an interrupt pending, a general-purpose request at a STOP | not characterised | rows in the style of `hdma_late_m3speedchange_*` without KEY1 armed, on a CGB |
| a rise during the trailing cycle of an ordinary block | not reachable by the rows' programs (a block starts inside the level) | none needed unless the fuzzer reaches it |
| FF55 after a destination carry | `$80 OR L`, `L` counted once per copied block, after an HBlank block and after a general-purpose transfer with the LCD on (probe `carry`) | a CGB read of FF55 after a carry |
| FF55 after a general-purpose transfer's carry with the LCD off (now `$80 \| L`, [De-bias](#de-bias-rom-source-analysis) 2) | `$FF` (probe `overflow`, LCD off) | a CGB read of FF55 after such a carry with the LCD off |

#### 8. Corrections to the sections above

- Section 6, "the edge is taken at each M-cycle's sample, once before that
  M-cycle's FF55 write takes effect and once after it": one tick per
  M-cycle, at its start, after the write that committed there. The sample
  constants `T` and `E` stand.
- Section 6, "Hardware reading of `T` and `E`": superseded by section 1
  here. The rise is the mode-0 reading, not one dot after the interrupt
  rise; both edges are one instant at both speeds.
- Section 2 and the constants table, "`$FF` after a general-purpose
  transfer" stopped by the carry: with the LCD on the oracle reads `$80 OR
  L`. Probes (`carry`, LCD on, in VBlank): length `$01` to `FFF0` reads
  `$80` (this is `dma_dst_wrap_2`), `$03` to `FFF0` `$82`, `$03` to `FFE0`
  `$81`, `$7F` to `FFD0` `$FC`; `$01` to `FFE0` and `$00` to `FFF0` complete
  with the carry and read `$FF`. With the LCD off it reads `$FF` after every
  one of them, as the `overflow` probe (LCD off, `$03` to `FFE0`) does; an
  HBlank transfer carrying with the LCD off still reads `$80 OR L` (`$83` to
  `FFF0`: `$82`, re-armed `$02`). The `overflow` row of
  [oracle-probes.tsv](vram-dma/oracle-probes.tsv) reads `$FF`.
- Section 2's table, "HBlank transfer active": the row applies to `A = 1`.
  With `A = 0` and `S = 0` (after the LCD-off write's block) FF55 reads bit 7
  clear and a write is treated as "no HBlank transfer active".
- Section 4, "an HBlank transfer copies one block per request, each with its
  trailing M-cycle": not the prefetch-latched block (eight or sixteen copy
  cycles and the re-run of section 3) nor the operand-cycle request of a
  STOP (section 4).
- Section 5, "no other M-cycle starts a block": the fetch M-cycles include
  HALT's prefetch and STOP's operand cycle.
- Section 7's three cases are confirmed and are the one rule of section 5
  here.
- Design, "a request that met the cycle after HALT or STOP has no trailing
  cycle": the rows pin the total (nine M-cycles for HALT; none or 32 dots
  plus the operand instruction for STOP), not which cycle is missing.
- Risks, "the edge model may need a second latch for the speed-switch
  pause": it does not.

#### Open after task 2

- CPU CGB E and AGB: the rows are `cgb04c` captures, so nothing here is
  hardware evidence for them. The oracle's `CgbE` and `Agb` follow the same
  rule on the 68 rows that bracket the two edges and the HALT cases
  (`hdma_start*`, `hdma_late_enable*`, `hdma_late_disable*`,
  `hdma_late_m0halt*`, `hdma_late_m0unhalt*`, `hdma_m0halt_late_m3unhalt*`,
  `hdma_late_m3halt_m2unhalt_scx*`, `hdma_late_if_and_ie_halt*`, the
  `hdma_transition_*halt*` rows and the three `hdma5` halt rows): replayed, no
  difference. The oracle's AGB leaves the boot ROM four dots earlier on the
  line; the STOP rows were not replayed on either.
- Objects and the window on a transfer's line: unchanged from section 6
  (the rise is taken to follow that line's mode-0 reading).
- The STOP forms without a row (section 4, last paragraph).
- Save states: the mapping of the Migration section (latch, request) is not
  checked against oracle states here; that is task 5's.

### Implementation: task 4 (HALT, STOP, LCD)

Implemented in the implementation role on 2026-12-07 in
`interconnect/hdma.rs` from the analysis above; tests in
`interconnect_tests/hdma_halt_stop.rs` (one per rule, each citing its rows)
and `interconnect/state_tests.rs`. Status: all 229 `gambatte/dma` rows, the
four SameSuite and both mealybug rows pass; every test of
`tests/oracle.rs` passes against the oracle (`oracle_oam_dma` run in
filtered batches); `gambatte/dma`, SameSuite `dma`, mealybug `dma`,
`irq_precedence/*hdma*` and `speedchange` trace identically to the oracle on
`cgb`, `cgbe` and `agb`; the gbtr census (7202 pass) and the golden are
unchanged.

Where the rules sit in the emulator:

- **The tick.** The end of each M-cycle's `tick_machine`
  (`vram_dma_mcycle_tail`), where the PPU's dot counter is the M-cycle's read
  sample less 2 (single speed) or 1 (double speed): numerically the
  specification's boundary `b`. So the level is compared there with no gauge:
  the rise at the pixel pipe's end (dot `255 + SCX&7` on a bare line), the
  fall after the next line's dot 0 (`vram_dma_level_now`). A write lands
  before the next M-cycle's tick; no tick runs while `cpu_halted` (halted
  M-cycles, the pause and its gated internal M-cycle); copy M-cycles tick
  without requesting (`has_bus`).
- **HALT.** The prefetch M-cycle ticks (the gate engages after it); the
  M-cycle that observes the wake ran gated, so its tick is taken in
  `vram_dma_unhalt(true)`. A request held across the gate is the
  prefetch-latched block: `vram_dma_halt_prefetch_held` reports it, and its
  service has no trailing M-cycle.
- **STOP.** STOP's operand M-cycle ticks; a request there keeps the operand
  (`vram_dma_stop_operand_kept`). Entering double speed the block is copied in
  the pause's first 17 M-cycles and the transfer ends (`$80 | L` from the
  head of the 18th); leaving it, the block is served after the operand's
  M-cycle with no trailing M-cycle. The emulator runs the operand M-cycle
  out of double speed at single speed (`stop_impl`), while its tick belongs
  two dots after the fetch's (the double-speed pace of
  `hdma_late_m3speedchange_hdma5_scx{1,2}_ds_{1,2}`): that tick is taken in
  the per-dot hook after its second dot (`early_tick`). The first M-cycle
  after the pause ticks itself; `vram_dma_unhalt(false)` takes no tick.
- **Save states.** v39 holds the counters, FF55, the arming, the request,
  the latch and the unheld-HALT countdown (now a reserved 0 byte:
  [De-bias](#de-bias-rom-source-analysis) 6). The v37 HALT bytes were read off
  the oracle's own states: the VRAM DMA portion's first HALT byte is the
  halt's view of the latch (0 / 1 / 2 as `read_vram_dma_state_v38` says) and
  the HALT group's byte is the unheld-HALT countdown; with that,
  `oracle_oam_dma_save_state` passes on `hdma_transition_oamdma_2` (states
  saved inside its prefetch-latched halt).

Oracle only, added in this task (found by a throw-away fuzzer of random
FF55 / FF40 / HALT / STOP / EI / DI / FF46 programs against the oracle; each
has a unit test):

| behaviour | oracle | what would settle it |
|---|---|---|
| a pause that carries a kept block runs its 17 M-cycles even if IE & IF would end it (`vram_dma_pause_copying`, read by the pause loop in `stop_impl`) | the pause lasts the copy, FF55 `$80 \| L` after it | `hdma_late_m3speedchange_hdma5_scx1_2` with an interrupt raised during the pause's first 17 M-cycles (a timer overflow timed there), DIV read after it, on a CGB. One already pending at the STOP does not reach this rule: the switch then has no pause (the oracle: a KEY1 STOP with IE & IF set reads KEY1 five M-cycles after its fetch, against 32773 without) |
| the operand M-cycle's tick out of double speed does not see the level on the next line's dot 0 (removed, [De-bias](#de-bias-rom-source-analysis) 5) | a STOP fetch on dot 454 of the line whose block was taken leaves the latch at 0; one on dot 452 at 1. A positional exception, not a mechanism: delete it if hardware disagrees | a CGB row timing the STOP fetch across the line end, as the `_ds_{1,2}` rows do across the rise |

Still differing from the oracle (oracle-only territory, no row; the same
programs differ on the HEAD build before this task, 215 of 240 fuzz cases
then, 63 now):

- An interrupt that cuts the speed-switch pause short, with the level rising
  between the pause's end and the first M-cycle's tick (latch 0): after a
  pause of several lines (about 2000 dots and more) the oracle requests
  nothing on that line; after one shorter than a line it requests at that
  tick, as this engine does in both. Probes: the pause ending on dot 254 or
  253 of an SCX 0 line (entering and leaving double speed, IME clear or set)
  against fuzz programs whose pause lasts under 456 dots. No
  mechanism found; a fitted rule on the pause's length was not adopted.
- A HALT woken by the timer on the first sample that reads mode 0 on an
  offset grid (SCX 3, the wake M-cycle ticking on dot 257): the oracle
  serves the block at the wake, this engine one M-cycle later.
- A rise one M-cycle earlier in the oracle on a line with SCX written during
  mode 3 (the fetch that sees it still reads mode 3).

### Clean-room record

Specification (fbe3cb67; task 2 on Fable, 648849b5) and implementation (63b450f8, then 60c278c0 for HALT, STOP and the LCD) ran as separate sandboxed sessions with no access to the ported engine, its history or any emulator source tree; outside their clones they ran the oracle and read only test-ROM sources, Pan Docs, gbctr and the schematics index. The implementer's base still carried port behaviour in kept tests of `interconnect_tests/hdma.rs`: `gdma_terminates_at_dest_0x10000_crossing` asserted the port's `$FF` after a carried general-purpose transfer with the LCD off, under the port's own comment, and two tests stated its LCD-off disarm and LCD-on resume. All three are what the oracle does (the first specification's `overflow` probe read `$FF`; `lcdoff_armed` and `lcdon` give the rest), so nothing entered that the differential would not have forced. The audit (2026-12-08) found no copied expression against the replaced engine, gambatte's `dma()` and FF55 handler, or SameBoy's HDMA loop: the request is one CPU-clocked edge latch where both keep a halt-state enum and LCD-mode arming, and the shapes shared with the port (the FF55 branch order, the carry room, the two-byte copy handed to the OAM DMA capture, the source-read arms) are fixed by the specification's tables, the base's entry contracts and the clean OAM DMA's source read. The unheld-HALT countdown has the port's gate shape; its values were read off the oracle's v37 states. The remaining pause-end difference is the port's one-M-cycle gate after every switching pause, whose rows the latch passes. Verdict PASS-WITH-CHANGES, the changes being this record, the v37 conversion of a halt under an LCD-off arming, the LCD-off case of the carry rule restored to the oracle-only tables, the pause rule's settling row, and the timeline's row on the first M-cycle after a pause.

### De-bias: ROM-source analysis

Written 2026-12-08 in the implementation role. Every behaviour this plan
took from the oracle (the oracle-only tables of the Specification, of
Analysis: task 2 §7 and of Implementation: task 4, and the code comments
marked oracle only) was switched off or replaced in a scratch copy of this
tree (one build, the variant chosen by an environment switch) and the gbtr
rows re-run. Which rows can move at all was settled first: a canary that
panics on any CGB-mode FF55 write fails exactly 251 census rows
(`gambatte/dma` 224, `gambatte/irq_precedence` 20, `gambatte/oamdma` 1,
`same-suite/dma` 4, mealybug `dma` 2) and 270 golden lines (those ROMs on
`[Cgb]`, with 19 more `gambatte/oamdma` ROMs that run only on DMG in the
census); no other row reaches the engine. Each mutation then re-ran those
rows (`gambatte_matrix` filtered to `dma/` and `irq_precedence/`, the
SameSuite and mealybug matrices, `eager_dispatch_holds_the_vram_dma_block`)
and the golden over those 270 ROMs. A control run moved nothing.
[`vram-dma/debias-census.tsv`](vram-dma/debias-census.tsv) lists every
mutation, its item, and the rows and golden lines it moves. Then the sources
of the rows that moved were read.

| # | Item | Rows that move | Verdict | Change |
|---|---|---|---|---|
| 1 | Source bytes off the cartridge bus and WRAM | VRAM read: `dma_vram_read`; OAM read: `dma_oam_read`; HRAM read: `dma_hiram_read{,_result}`; echo answering, or the undriven bus instead of `$FF`: none | not the source data: hardware; the value: undriven external bus (gbctr §3.1), as the OAM DMA's de-bias found | `$FF` → `ext_open_bus()` |
| 2 | FF55 after a destination carry | none (S at retire, `$FF` always, LCD-off case uniform: each 0) | undecided by rows; the LCD-off `$FF` is an artefact (no mechanism) | `$80 \| L` at either LCD state; S set at retire |
| 3 | FF55 writes: cancel with non-zero low bits; bit-7 rewrite while active | cancel keeping the old length: SameSuite `hdma_lcd_off`, `hdma_mode0`; rewrite re-requesting: none | write loads `L`: hardware; non-zero bits and "no request": undecided, follow from the counter and the latch | none |
| 4 | LCD off / on with an active transfer | plain latch (no LCD-off rule), block whatever the latch, A kept: none; level up on the LCD-on line's first 79 dots: none | undecided by rows; the oracle's rule is an artefact (a second request path and a frozen-active state with no mechanism) | the LCD-off write rule removed: the level alone |
| 5 | STOP operand tick out of double speed missing the next line's dot 0 | none | artefact (positional exception) | removed |
| 6 | No request at the tick after an unheld HALT's prefetch | none | artefact | removed; its save-state byte reserved |
| 7 | Order inside the nine M-cycles of a prefetch-latched block; a rise in an ordinary block's trailing M-cycle | copy first, non-copy cycle last: `hdma_transition_{,ei_}halt_late_unhalt{,_ldaaimm_hdma}_scx1_1`; trailing cycle taking no request: none; both together: none | the rows pin that the ninth cycle takes no request; which cycle is not a copy: undecided | none |
| 8 | Speed-switch pause copy (bytes 1-15, place, an interrupt cutting it); STOP without a switch | none | undecided | none |
| 9 | The level's rise on object lines | following the mode-0 interrupt instead of the pipe end: none | undecided by DMA rows; the code follows the signal FF41 and the VRAM lock follow | none |
| 10 | The block's place in an interrupt dispatch | after the dispatch instead of after its first M-cycle: `irq_precedence/hdma_vs_m0_scx{1,3}`, `late_hdma_vs_{ei,ie}_scx{1,2}_2`, `late_hdma_vs_tima_scx{1,2}_1` | hardware | comments; the `dispatching` guard is unreachable (moves nothing) |

The six changes together move no row and no golden line (the combined
mutation, then the full census and `golden_fingerprint` on this tree).

**1. Sources off the cartridge bus and WRAM.** `dma_hiram_read_result` fills
`FF80-FF87` with 1-8, runs a one-block general-purpose transfer from `FF80`
to `8000` in VBlank and prints `(8007) - $FE`: `1`, so byte 7 is `$FF`.
`dma_hiram_read`, `dma_vram_read` (`9000-9007` = 1-8, copied to `8000`) and
`dma_oam_read` compare the copy with the source from byte 7 down and print
the index of the first mismatch: `7`, so byte 7 differs and nothing more is
known. Reading HRAM, VRAM or OAM as the CPU does breaks those rows: hardware.
`$FF` for every other byte is the oracle's; so is the byte last on the
cartridge bus for an absent cartridge RAM at `A000`, which the code already
read through `read_cart_ram`. One rule covers both: the copy's source read
goes out on the external bus (Pan Docs: sources `0000-7FF0`, `A000-DFF0`),
and where no device answers it reads the undriven bus, gbctr §3.1: pull-ups
draw the lines to 1 but not at once. `ext_open_bus()` is that model (the
OAM DMA's `$E0-$FF` source, [oam-dma](oam-dma.md) §De-bias 7). Every row
still passes: byte 7 is read four M-cycles after the opcode fetch that last
drove the bus, and has drained to `$FF`. What changes: within the hold
(one single-speed M-cycle) after an opcode fetch from the cartridge, bytes
0-1 copy the fetched opcode, at either speed. How the port got there: a fixed `$FF`
for addresses outside the two source ranges, beside a cartridge-RAM read
that already went through the bus model. Settles it: a CGB transfer from
`FF80` right after a fetch with zero bits, bytes 0-1 read back.

**2. FF55 after a destination carry.** No row reads FF55 after a carry:
`dma_dst_wrap_{1,2}` read `(8000)` (`DFF0` goes on into `8000`, `FFF0`
stops), `gdma_weird_{1,2}` read STAT after a one-block transfer to `FFF0`
(the stall). Pan Docs: "The status of the registers if this happens still
needs to be investigated." The oracle read `$80 | L` (L counted per copied
block) except after a general-purpose transfer with the LCD off (`$FF`),
and set bit 7 from the first stolen M-cycle of a transfer that would carry.
Both exceptions have no mechanism in the counter model of section 1: the
LCD does not reach the length counter, and every other FF55 change lands
when the service ends. They look like a port that retired an LCD-off
general-purpose transfer whole and computed the stop before copying. Now:
`$80 | L` at either LCD state, bit 7 set with the rest at the end of the
service (the CPU cannot read FF55 during the stall; the debugger's M-cycle
trace can). Settles it: a CGB read of FF55 after a carry with the LCD off.

**3. FF55 writes while active.** SameSuite `hdma_lcd_off` (LCD off) and
`hdma_mode0` (armed inside mode 0) arm `$83`, read `$02` after the one block,
write `$00` and read `$80`: the written low bits are loaded; keeping the
remaining length (`$82`, Pan Docs' "how many blocks remained") fails both:
hardware, against Pan Docs. Whether a non-zero cancel loads its bits or
clears them, both fit; loading is the same rule as every other FF55 write,
kept. `hdma_late_length_{1,2}` rewrite `$81` to `$80` before / after the
line's first block and read `(8000)` a line later (`0` / `1`): one block
then two; a rewrite that re-requested inside the level would land its block
before the read in both, so no row tells. The latch on `A AND H` gives no
edge there; kept.

**4. LCD off and on.** `hdma_disable_display_{1,2}` arm in the line-153 LYC
handler (outside the level), switch the LCD off and read `(8000)`: `_1`
(one block, `$80`) reads the copied `01`; `_2` (two blocks, `9FF0` then
`8000`) reads `00` later with the LCD still off: one block at the write,
none after. `hdma_disabled_display_{1,2}` do the same with the LCD switched
off first. Each reads before the LCD comes back. The edge latch with the
level high while the LCD is off gives all four; so do the oracle's extra
rules (a block at the LCD-off write whatever the latch held, then the
transfer disarmed while FF55 reads it running) and every variant tried. The
extra rules add a second request path and a state (inactive, bit 7 clear)
that no other mechanism has; they look like a port that handled LCD-off
transfers in a separate mode. Removed: the LCD reaches the engine only
through the level, so an LCD-off write inside a served HBlank requests
nothing, the transfer stays active, and the LCD-on line's HBlank raises the
level again. The level on the LCD-on line before mode 3 (FF41 reads mode 0
there) moves no row either way; left low. Settles it: the two ROMs of the
README's open-evidence row, and an LCD-off write inside a served HBlank,
VRAM and FF55 read back.

**5. The STOP operand tick and the next line's dot 0.** The operand
M-cycle's early tick (pinned by `hdma_late_m3speedchange_hdma5_scx{1,2}_ds_{1,2}`)
skipped the level on the next line's dot 0, where every other tick sees it;
the code called it a positional exception. Removing it moves nothing:
removed. Settles it: a CGB row timing the STOP fetch across the line end.

**6. The tick after an unheld HALT's prefetch.** `hdma_late_if_and_ie_halt_{1,2}`
arm a one-block transfer to `80F0` on line 1, set IF = `$FF` with IME clear
and HALT, which does not hold: the halt bug makes `FA FA 80` read `(80FA)`.
`_2` (HALT one M-cycle later) reads the copied `02`, `_1` reads `00`. The
read is the next instruction, so a request latched in the M-cycle after the
prefetch could not be served before it either way. The oracle dropped that
one request; the analysis's own rule serves it at the next fetch. Removed.
Its save-state byte (v39, the last of the portion) is written 0 and skipped
on load; the v26-v38 HALT-group byte that fed it is dropped. A state saved
at that boundary, or at the first step after a speed-switch pause (the
v38 byte was 1 there), may now take one request the saving build would not
have. Settles it: `hdma_late_if_and_ie_halt_1` with a second read of
`80FA` two M-cycles later, on a CGB.

**7. The prefetch-latched block.** `hdma_transition_halt_late_unhalt_scx1_{1,2}`
arm two blocks, HALT so the prefetch latches the first, and let the timer
wake it one M-cycle apart: `_2` reads FF55 `$FF` (the second block on the
same line), `_1` `$00`. The nine M-cycles after the wake end on the level's
rise in `_1`. The oracle's order (the wake's own M-cycle, then eight copies)
puts a copy on the rise, which takes no request; copying from the wake's
M-cycle on and adding a trailing M-cycle puts a non-copy M-cycle there and
breaks `_1` and its two `ei` / `ld a,(nn)` siblings. With the trailing
M-cycle also taking no request the rows pass again, and no row moves for an
ordinary block's trailing M-cycle alone. Pan Docs' captures show that
M-cycle with A15 high and the address of the CPU's last fetch (`8194` at
normal speed, `8B14` at double speed; §Specification 4); they do not show
which unit drives the bus there, so whether the copy's address logic still
holds it is not established; the rows fit either. Undecided: what
the rows pin is that the ninth M-cycle takes no request; the code keeps the
copy there. Settles it: a bus capture of a HALT wake with a request
pending. (The scratch variant set the OAM DMA's steal flag in the trailing
M-cycle too; a real alternative would keep that separate.)

**8. The speed-switch pause.** `hdma_late_m3speedchange_hdma5_scx{1,2}_2`
and `_read_hdmadst00_scx{1,2}_2` (`9F`, ROM byte 0) read FF55 and byte 0
only; copying byte 0 alone, copying at the pause's end, or letting an
interrupt cut the pause short moves nothing. The CPU is paused through it,
and `hdma_transition_speedchange_oamdma` (`71`: the OAM DMA frozen through
the pause) does not see where the copy runs. A STOP without a switch that
serves a latched block at once instead of at the wake moves nothing.
Undecided; kept: a block copies its 16 bytes, and a stopped clock holds a
request as HALT does (mealybug `hdma_during_halt-C`).

**9. Object lines.** On bare lines the level rises where FF41 starts
reading mode 0, two-sided at both speeds (Analysis: task 2 §1). With
objects FF41 follows the pixel pipe's end (`sprites/*spritesPrLine_m3stat*`),
while the mode-0 interrupt does not wait for objects at X 167
(`10spritesPrLine_10xposA7_m0irq`). No VRAM DMA row has objects; a level
following the interrupt moves nothing. Kept on the pipe end: it is the
signal FF41's mode and the VRAM lock follow, and an HBlank transfer writes
VRAM. Settles it: an `hdma_start` ladder on an object line.

**10. Inside a dispatch.** `irq_precedence/hdma_vs_m0_scx1` puts the stack
at `CFF2` with `1234` pushed and popped at `CFF0`, arms a one-block transfer
from `CFF0` to `8000` in mode 2 with the mode-0 interrupt enabled, and
prints `(8000-8001)`: `1234`. The block and the interrupt come together;
the block must copy the stack before the dispatch pushes PC over it. Serving
it after the dispatch copies the pushed PC and fails all eight rows of the
family. Hardware: the block is served after the dispatch's first M-cycle,
the opcode fetch the dispatch aborts, as after any fetch. The engine's
`dispatching` guard never sees a service (the CPU calls `Bus::run_dma` only
after fetches) and moving it moves nothing; left in place.

Not items: the v37/v38 save-state conversions read off the oracle's own
states (the halt's view of the latch) convert old streams and are not
behaviour; the oracle differences listed under Implementation: task 4
were never copied.

**Where the oracle differential will differ** (expected from the items; G8
was started in this session and stopped at the session's time limit before
it reported): an undriven source byte read within the bus hold, FF55 during
a carrying stall and after an LCD-off carry, an LCD-off write with an
active transfer and everything after it, a STOP fetch on dot 454 leaving
double speed, a rise at the tick after an unheld HALT's prefetch, and save
states taken at the boundaries of item 6. G7: the `hdma_gate` and
`pause_gate` fixtures of `tests/savestate_fixtures/irq/` were saved at
exactly those boundaries; their native runs now differ from the old
continuation (measured: the pre-change tree reproduces it, this one does
not), so their `native` column reads `differs` and the loader test reports
them instead of asserting.

**Oracle differences measured at the merge (2026-12-10).** The differential,
run on the merged tree, differs on one case beyond the open APU list:
`oracle_fuzz` seed 3 (`io_seed3.gbc`) on CGB, CGB E and AGB. Its FF51-FF52
(`$7EB0`) and an FF55 write of `$E5` start an HBlank transfer of 102 blocks
that runs on from the cartridge into `8000`. The copy there reads the
undriven external bus (item 1): bytes 0-1 of each block take the byte the
CPU's loop last fetched (`05`, `20`), the other bytes `$FF`; the oracle reads
`$FF` throughout. A scratch edit returning `$FF` for those sources makes the
case equal on all three models; without it 236 VRAM bytes differ in frames 2
and 3, each the first or second byte of a block, and one OAM byte after them
(inferred: the OAM DMA running while such a block was stolen took the same bus
byte). The case is exempt (`vram_dma_exempt` in
`crates/slopgb-core/tests/oracle/vram_dma.rs`, rule 7): it must still differ,
and only in `vram=` (the first line) and `oam=`. The other items' predicted
differences (FF55 after a carry, the LCD-off rules, the STOP operand tick,
the unheld-HALT tick) are not met by another case of the gate's oracle run; the
two save-state fixtures read `differs` as above. No golden line moves.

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
