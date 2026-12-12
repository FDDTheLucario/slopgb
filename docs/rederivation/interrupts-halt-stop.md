# Interrupt acknowledge, HALT and STOP / speed switch: rederivation plan

Inventory at `433a06a0`. Blocks the relicense: **yes** (the timer/serial
acknowledge window and the STOP sequence skeleton are from gambatte
`memory.cpp` `Memory::ackIrq`, `Memory::stop`, `Memory::halt`). The halt
entry, wake and write-commit pieces are from SameBoy `sm83_cpu.c` (Expat).
Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/`. Lands after
[vram-dma.md](vram-dma.md).

On the clean-room preparation branch the mechanism is reduced to its
boundary, `interconnect/speed.rs`: the `Bus` entry points
(`halt_wake_mid_impl`, `halt_wake_impl`, `ack_impl`, `stop_impl`,
`halt_entry_impl`, `halt_entry_rewind_impl`), the per-M-cycle folds
`tick_machine` and `fold_ppu_events` call (`irq_fold_timer`, `irq_fold_ppu`,
`irq_fold_serial`, `irq_mcycle_end`), the write-commit pair
(`irq_write_commit_lead`, `irq_write_lead_repays`), the gate hooks
(`irq_halt_gate_changed`, `halt_exit_blocks_hdma`) and the save-state pair,
all `todo!` with their contracts.

## Status (2026-12-08): replaced

The clean-room module is merged on `rederive`; census identical, golden changed only on lines the user's decisions name. Its de-bias pass is merged (2026-12-11, landed on `rederive` as 525144d3, B2, after the VRAM DMA de-bias); the unit test for item 12 comes from a separate clean-room session. Tasks 8 and 9 stay open. Oracle: `oracle_irq_halt_stop` and `oracle_irq_fuzz` pass with exact exemptions (items 1 and 12, [De-bias](#de-bias-rom-source-analysis)); `oracle_oam_dma_fuzz` passes with 62 more (item 1, third shape) per the analyst's ruling.

Second final pass (2026-12-12, [final-debias.md](final-debias.md#inventory-rows-measured-in-this-pass)): IHS-9 and IHS-14 measured by mutation (2 rows each, already cited). No change.

## What is ported today

| Mechanism | Where | From | Class | Probe (2026-12-07) |
|---|---|---|---|---|
| Acknowledge swallows a re-set of the acked timer/serial bit: one machine tick on CGB/AGB, none on DMG | `interconnect/speed.rs:77-87`; `interconnect.rs:273-293`; `interconnect/tick.rs:12-22, 55, 60, 95` | `updateTimaIrq(cc + 2 + isCgb())`, `updateSerial(cc + 3 + isCgb())` quoted | **gambatte**, derived | off: 4 rows fail, all `[Cgb]`: `tima/tc00_irq_late_retrigger{,_ds}_2`, `serial/start_wait_trigger_int8_read_if{,_ds}_2` |
| Acknowledge swallows a STAT/VBlank rise for 2 dots (1 in double speed) | `interconnect/speed.rs:62-76`; `interconnect/tick.rs:110-120` | SameBoy "clears IF two T-cycles into the push" at one site, gambatte `lcd_.update(cc + 2)` at two others | derived, attribution inconsistent | off: 13 rows fail (7 ROMs: `irq_precedence/late_m0irq_retrigger*_2`, `ly0/lycint152_lyc{0,153}irq_late_retrigger_2`, `lyc153int_m2irq_late_retrigger_2`, `m1/lycint143_m1irq_late_retrigger_2`, `m1/lycint_vblankirq_late_retrigger_2`) |
| FF0F (all models) and FF41 (CGB single speed) writes commit one dot into the next M-cycle | `interconnect/bus.rs:64-99`; `interconnect/tick.rs:71-79`; `interconnect.rs:195-200` | SameBoy `GB_CONFLICT_WRITE_CPU` | derived | not probed (rows cited: `m2int_m0irq_scx3_ifw_{2,4}`, `lycint152_lyc153irq_ifw_2`, `m0enable/lycdisable_ff41_2`; none for the double-speed arm) |
| Halt wake misses second-half IF commits (the interconnect's late mask, the timer's `late`) | `interconnect/speed.rs:30-53`; `interconnect.rs:232-237`; `timer.rs:39-48, 148` | SameBoy `GB_cpu_run` (DMG samples mid-cycle) | derived | not probed; rows cited |
| DMG halt-late masks for the line-start OAM pulse and a second-half mode-0 rise | `interconnect/tick.rs:147-163`; ppu/stat_irq/reclock.rs:181-216 | row-derived, SameBoy named for the line-0 exception | clean with one source-only arm | off: 78 census rows fail and mooneye `acceptance_ppu`, `intr_2_timing` |
| HALT entry sees a mode-0 rise inside its own fetch cycle | `interconnect/speed.rs:364-391`; `ppu/stat_irq.rs:94-111` | SameBoy `halt()` | derived | not probed; rows cited |
| IME=1 HALT with a pending interrupt rewinds PC onto the HALT | `interconnect/speed.rs:393-400`; `cpu/execute.rs:530-539` | SameBoy `halt()` (`halted = false; pc--`) | port (8 lines) | not probed |
| STOP / speed-switch sequence: HDMA snapshot, speed toggle order, DMA freeze, extra M-cycle, `0x7FFF`-M-cycle pause | `interconnect/speed.rs:193-321` | `Memory::stop`, `Memory::halt` (five expressions quoted); SameBoy `stop()`, `0x20008` | **gambatte** port + SameBoy derived | not probed (live by construction) |
| LCD-off realignment after leaving double speed: 2 half-dots, or 6 when the alignment shadow reads 4 | `interconnect/speed.rs:322-350`; `ppu/mod.rs:364-374`; `ppu/engine.rs:164-165, 313-324`; `ppu/regs.rs:240-242` | "shadow of SameBoy's double-speed alignment counter", fitted to SameBoy run-time values | derived | 6-arm forced off: census, golden and mooneye **all unchanged** |
| Event/observer phase grid docs | `interconnect/phase.rs:10-62` | gambatte "access offset", "xpos formulas" | **gambatte**, comments over a generic grid | n/a |

Clean already: dispatch (IE after the high push, IF after the low push,
cancellation; mooneye `ie_push`, `irq_precedence/late_m0irq_vs_tima_*`), the
halt bug, the halted idle loop, the CGB halt rule (`tick.rs:121-146`), STOP's
operand and DIV reset (`speed.rs:92-191`), and the LCD-on switch realignment
(`Ppu::derived_switch_hd`).

## Behaviour to preserve

The M-cycle on which every interrupt is dispatched or wakes a HALT; the IF
value at every read; the vector taken; the length and side effects of a STOP;
the CPU-to-PPU phase after any number of speed switches.

## Acceptance

The [gate](README.md#acceptance-gate). Specific: oracle differential over
`gambatte/{halt (162), irq_precedence (64), lcdirq_precedence (62),
speedchange (244), lcd_offset (62), tima (232), serial (82)}`, mooneye
`acceptance/{interrupts, halt_*, ei_*, di_*, rapid_di_ei, intr_timing}`, the
gbmicrotest `int_*` and `halt_*` files, age `speed-switch/*`; `tests/game_quirks.rs`
(`pinball_stat_rising_during_dispatch_takes_the_vector`,
`smurfs_halt_bug_reads_the_next_opcode_twice`). Fuzzer: programs that arm
random interrupt sources against random EI/DI/HALT/STOP placements and FF0F,
FFFF, FF41, FF45, FF07 writes, with the LCD on and off; 20 000 per model.

## Clean-room procedure

Allowed: gbctr (interrupt dispatch, HALT, STOP); Pan Docs `Interrupts.md`,
`halt.md`, `CGB_Registers.md` (KEY1); hwtests assembly of the directories
above; age and mooneye sources; `docs/hardware-state/line-start-timeline.md`
section "The CPU side"; oracle runs. Forbidden: `libgambatte/src/**`,
SameBoy `Core/sm83_cpu.c`, `timing.c`; the text of `interconnect/speed.rs`,
`interconnect/tick.rs:100-165` and the `Bus` hook docs in `cpu/mod.rs:96-251`.

## Evidence map

| Behaviour | Hardware evidence | Status |
|---|---|---|
| Timer/serial bit re-set around the acknowledge | `tima/tc00_irq_late_retrigger{,_ds}_{1,2,3}`: DMG `outE4`, CGB `outE0`; `serial/start_wait_trigger_int8_read_if{,_ds}_{1,2,3}`: DMG `outE8`, CGB `outE0` | pinned, two-sided across rungs and across models |
| STAT/VBlank re-set around the acknowledge | the seven `late_*_retrigger` pairs (`_1` delivered, `_2` swallowed) | pinned two-sided |
| IF/FF41 write commit instant | the four `ifw` / `ff41` rows | pinned in single speed; **gap** for the double-speed FF0F arm |
| Halt wake lag for timer, OAM, mode-0, LYC, VBlank | `tima/tc*_irq_*`; gbmicrotest `int_oam_*`, `int_hblank_halt_scx0-7`; mooneye `intr_2_*`, `hblank_ly_scx_timing-GS`, `halt_ime1_timing2-GS`; `halt/m0int_m0stat_scx*`, `lycirq_m2stat_*`, `m1int_ly_*`, `noime_m2irq_m0stat_*`; wilbertpol `timer_if`, `hblank_ly_scx_timing-C` | pinned two-sided (78 census rows for the DMG masks alone) |
| Line 0's OAM pulse takes no halt mask | SameBoy only | **gap** (task 1 probes it) |
| HALT entry against a rise in its own cycle; the IME=1 rewind | `halt/late_m0int_halt_m0stat_scx*`, `late_m0irq_halt_*`; gbmicrotest `int_hblank_halt_*` | pinned |
| STOP: operand, DIV reset, pause length, what runs during the pause | age `spsw-div-cgbBCE`, `spsw-tima-cgb{BC,E}`, `spsw-stop-prefetch-cgbBCE`, `spsw-mode0-cgbBCE`, `caution/spsw-interrupts-cgb{BC,E}`; `speedchange/*` (244); `dma/hdma_*speedchange*` | pinned; the toggle order and the extra M-cycle are source-cited at the site and need their rows named (task 1) |
| CPU-to-PPU grid after a switch, LCD on | `lcd_offset/*` (62), derived in `line-start-timeline.md` "Grid phases after a speed switch" | derived already |
| CPU-to-PPU grid after a switch, **LCD off** | none. The probe shows no row, golden line or mooneye case observes it | **gap, no evidence** |

Closing the LCD-off gap needs a new test ROM for hardware: switch speed
`n` times with the LCD off (`n` = 1..4, entering and leaving), enable the
LCD, and locate the grid with the same `ly_count` ladder the `lcd_offset`
ROMs use. Until it has been run, the choice is the user's: reproduce today's
value as "oracle only" (the default, so the differential stays clean), or
drop the shadow and take the plain 2 half-dots, which no existing test can
tell apart.

## Design

One time base, one comparison.

- **Set instants.** Every IF source reports the T-cycle at which its flag
  sets: PPU sources from the line clock, the timer at the end of its reload,
  serial on its DIV edge. This is already how the derived line clock states
  its events.
- **Acknowledge instant `A`.** The dispatch clears the acked flag at one
  instant inside the PC-low push M-cycle. A set at or before `A` is consumed
  with the clear, a later one survives. The STAT/VBlank window is "A is two
  T-cycles into the push". Whether the timer/serial rows follow from the
  same `A` plus those sources' set instants, or need `A` to differ by
  family, is what the derivation decides from the `_1/_2/_3` rungs on both
  models; either way the result is one instant per family with its
  brackets, not a window per source.
- **Write commit instant `W`.** FF0F and FF41 writes take effect at one
  instant of the write M-cycle; today's "one dot into the next cycle" is
  that instant seen from an end-of-cycle model.
- **Halt sampler.** A halted CPU wakes on a flag that stood `L` T-cycles
  before the sample: a whole M-cycle on CGB (already written that way), a
  half on DMG. The late-commit masks and the second-half mode-0 flag
  become that one comparison against set instants.
- **HALT entry.** The same comparison at the end of HALT's own fetch.
- **STOP.** A sequence stated in T-cycles from the opcode fetch: operand
  cycle, DIV reset, clock gate on, gate off after the measured pause,
  realignment. Each clock domain (CPU, PPU, timer, APU, DMA controllers)
  has a line saying whether it runs through the pause, with its rows.

## Migration

1. Mutation census for the unprobed rows of the table; fuzzer; oracle hook.
2. Specification of `A`, `W`, `L` and the STOP sequence.
3. Implementation in place, one mechanism at a time behind
   `SLOPGB_IRQ=port`, each landing only when the differential is clean:
   acknowledge, write commit, halt sampler, halt entry, STOP.
4. Save states: the acknowledge windows, the late masks, the halt-entry latch,
   the write-commit borrow, the halt-exit gate and the alignment shadow are replaced
   by set-instant stamps. A v35 state carries flags, not instants; the
   translation is exact only when no flag is mid-window. The specification
   lists the windows (a few T-cycles after an acknowledge or a late commit),
   the cross-version check measures how often a seeded save lands in one,
   and those instants are documented as resuming one M-cycle off or are
   reconstructed from the stored flags if that is exact.

## Specification

Written by the specification role, 2026-12-07, from the evidence the
clean-room section allows: Pan Docs (`Interrupts.md`, `halt.md`,
`CGB_Registers.md` KEY1, Reducing_Power_Consumption.md and its STOP
flowchart `imgs/stop_diagram.svg`, Timer_and_Divider_Registers.md), gbctr
(EI/DI timing and the fetch/execute overlap; its HALT and STOP entries are
"TODO"), `docs/hardware-state/line-start-timeline.md` (its CPU-side
constants D1-D5 and its HALT-entry table are derived from hardware captures
and are used here as evidence), test-ROM sources and expected values, and
black-box oracle runs. No emulator source and no text of the removed port
was read. Row tables beside this file, in
[interrupts-halt-stop/](interrupts-halt-stop/):

| File | Rows | What |
|---|---|---|
| `rows-gambatte.tsv` | 912 | every row of the seven gambatte families the plan names: family, ROM, model, expected value (from the file name), kernel group |
| `kernels-gambatte.tsv` | 146 kernel groups | halt, irq_precedence, lcdirq_precedence, tima, serial: anchor, what the ladder moves, the ladder's values, the mechanisms it pins |
| `stop-ppu-rows.tsv` | 131 | every `speedchange` STAT/LY row (87 anchored on an LYC interrupt before the switches, 44 on the LCD-enable write or an OAM interrupt after them) placed on the line clock with D↑/D↓ below, the timeline's prediction, and the range of read shift that keeps the prediction |
| `stop-dma.tsv` | `dma/*speedchange*` | VRAM and OAM DMA across a speed switch |
| `rows-other.tsv` | 70 | the mooneye, gbmicrotest and age rows the plan names, with the mechanism each pins |
| `irq-instants.tsv` | 200 | task 2: every retrigger, `ifw`, timer, serial, vector and halt rung placed against its source's rise, with the bound it puts on the instant |

**Task status.** Task 2 (deriving `A`, `W`, `L` as one instant per family)
is done in [Analysis: task 2](#analysis-task-2), by a later session; where
it corrects the sections before it, they are changed and say so. Task 6
(the STOP sequence in T-cycles, with its rows) is done here: [STOP](#stop).

### Time base and gauge

- **One clock.** The dot (4.194304 MHz, half the CGB's 8.388608 MHz
  oscillator). The PPU, the APU and the VRAM DMA run on it at both CPU speeds
  (Pan Docs KEY1: "LCD Video Controller, HDMA Transfer to VRAM, All Sound
  Timings and Frequencies" keep operating as usual). A CPU M-cycle is 4 dots
  in single speed (SS) and 2 in double speed (DS). The divider (DIV is its
  bits 8-15) counts CPU T-cycles, 4 per M-cycle at either speed (Pan Docs:
  DIV runs at 32768 Hz in double speed).
- **Instants** are line-clock positions `p` in dots, `p = 0` being the LY
  change, as in line-start-timeline.md "Method and conventions"; an interval
  `(a, b]` is "not visible to a sample at `a`, visible to one at `b`". Every
  CPU-side constant is an offset from the **read sample** `p_s` of an
  M-cycle. Where inside the M-cycle the bus latches is not observable: an
  implementation maps `p_s` to one point of its own tick once and keeps that
  for every constant here. The oracle's T-cycle count is not this gauge
  across a speed switch (its CPU count and the line clock differ by a few
  dots after one); compare instants on the line clock, never on the count.
- **Models.** DMG = DMG, MGB, SGB, SGB2 (hwtests `dmg08`, gbmicrotest, the
  mooneye DMG-family rows). CGB = CPU CGB C (hwtests `cgb04c`; oracle model
  `cgb`); the CPU CGB E differences the age ROMs show are listed where they
  occur (oracle model `cgbe`). AGB: no row of these families separates it
  from CGB (the mooneye `*-GS` headers list it with CGB).

### Request lines and IF

**Mechanism.** Each source drives a request line: VBlank, the STAT line (the
OR of the enabled STAT conditions, line-start-timeline.md D4), the timer
overflow, the serial transfer end, the joypad. IF bit `n` is a set/reset
latch: set by the rising edge of line `n`, cleared by the CPU's acknowledge
of vector `n` or by an FF0F write of 0 to it; an FF0F write of 1 sets it.
Nothing else stores interrupt state. FF0F reads bits 7-5 as 1.

Why an edge-set latch: Pan Docs IF ("when an interrupt request signal
changes from low to high, the corresponding bit in the IF register becomes
set"); a level-sensitive IF is excluded by every `late_*_retrigger_2` row
(a STAT line still high after the acknowledge leaves IF clear: `E0`).

**Read sample.** An FF0F read returns the latch at its `p_s` (D1: gbmicrotest
`hblank_int_scxN_if_{b,c}` [Dmg] step at the same SCX as the dispatch;
`m2int_m0irq_scx{2,3,5}_{1,2}` on both models).

**Write commit `W`**, from line-start-timeline.md D3. The table is the FF41
commit, and on CGB the FF0F one too. On DMG an FF0F write is **not** at
this instant: its clear ends one dot cell later, where the CGB's does
(corrected by [Analysis: task 2](#analysis-task-2), `Wif`; every `ifw` row
has one want for both models at the same write sample):

| | DMG (FF41 only) | CGB single speed | CGB double speed |
|---|---|---|---|
| a write is effective at | `[0, 1)` after `p_s` | `(1, 2]` after `p_s` | `(0, 1]` after `p_s` |
| a rise on the commit instant | the rise wins | the rise wins | not reached |
| bracketing rows (both sides) | `m0enable/disable_scxN_{1,2,3}` [dmg08]: too late from 258 at SCX 0-2, from 262 at SCX 3-5 | `m0enable/disable_scx{0,1}` [cgb04c] (STAT, `(1, 3)`) and `m2int_m0irq/m2int_m0irq_scx{3,4}_ifw_{1,2}` (IF, `(0, 2)`) | `m0enable/disable{,_scx5}_ds_{1,2}` (STAT) and `m2int_m0irq/m2int_m0irq_scx{3,4}_ifw_ds_{1,2}` (IF) |

The plan's "gap for the double-speed FF0F arm" is closed by
`m2int_m0irq_scx{3,4}_ifw_ds_{1,2}` (`cgb04c_out2` / `out0`: the SCX-3 rise at
`(257, 258]` survives a clear sampled at 255 and is removed by one sampled at
257; SCX 4 the same two dots later). The DMG FF41 write additionally enables
every source for an instant (D4, Pan Docs "STAT bug"): that glitch belongs
to the STAT plan, its instant is this `W`. Against the timer and serial
bits (`tima/tc00_irq_ifw{,_ds}_*`, `serial/start_wait_clear_if_read_if{,_ds}_*`)
an FF0F write ends before the divider edge of its own M-cycle, on both
models and speeds ([Analysis: task 2](#analysis-task-2)).

### Dispatch

Clean already (`cpu/execute.rs`), restated because `A` and the HALT wake
sit inside it.

- **Check.** At each instruction boundary the opcode fetch M-cycle `F`
  evaluates `IME AND (IE AND IF AND 1F) ≠ 0` at its `p_s` (gbctr
  fetch_cycle returns `intr`; D1: the dispatch steps at the same SCX as the
  FF0F read). EI sets IME in the M-cycle of the next fetch, so the
  instruction after EI is never interrupted (gbctr EI; mooneye `ei_sequence`,
  `ei_timing`); DI clears it in its own fetch with the check suppressed
  (gbctr DI; mooneye `rapid_di_ei`, `di_timing-GS` [DMG]); RETI sets IME with
  no delay (mooneye `reti_intr_timing`).
- **Sequence**, 5 M-cycles from `F` to the vector fetch: `F` (the fetched
  opcode is discarded and PC is not advanced), `F+1` and `F+2` internal,
  `F+3` writes PC high to SP-1, `F+4` writes PC low to SP-2, `F+5` fetches at
  the vector (the handler's first M-cycle). Pan Docs "lasts 5 M-cycles";
  mooneye `intr_timing`. The line-start timeline's rung constant
  26 = dispatch sample 6 + 5 M-cycles is this count.
- **Vector** = the lowest set bit of `IE AND IF` evaluated after the PC-high
  push, at the sample of the PC-low push `F+4` (16 dots after `F`'s in
  single speed, to the dot: `irq_precedence/late_m0irq_vs_tima_scx{2,3}{,_halt}_{1,2}`,
  [Analysis: task 2](#analysis-task-2)); none set (the push wrote IE):
  PC = 0000 and nothing is acknowledged (mooneye `ie_push`). The dispatch
  clears IME.
- **Acknowledge.** The chosen IF bit is cleared at the instant `A` inside the
  dispatch (next section).

### Acknowledge instant A

**Observable.** A source rise that falls after `A` re-sets the bit the
dispatch has just cleared (the handler reads it set, and it dispatches again
later); a rise at or before `A` is consumed by the clear and, its line still
being high, never re-sets it.

**Evidence.** The LCD kernels: an OAM, LYC or VBlank interrupt anchors the
line; the handler enables the second source, clears IF, runs a NOP sled,
writes IF = the second source's bit and EIs, so that the forced dispatch of
that bit lands beside the second source's own rise; the re-entered handler
reads IF. `_1` and `_2` differ by one NOP. `DC` = one want for `dmg08` and
`cgb04c`, `C` = `cgb04c` only.

| Rows | `_1` | `_2` | Rise interval (line-start timeline) |
|---|---|---|---|
| `irq_precedence/late_m0irq_retrigger{,_scx1}_{1,2}` DC, `_ds` C | `E2` delivered | `E0` swallowed | mode 0: `(255, 256] + SCX` SS, `(254, 255] + SCX` DS |
| `m2int_m2irq/m2int_m2irq_late_retrigger_{1,2}` DC, `_ds` C | `2` | `0` | OAM, lines 1-143: `(1, 2]` SS, `(0, 1]` DS |
| `lyc153int_m2irq/lyc153int_m2irq_late_retrigger_{1,2}` DC, `_ds` C | `2` | `0` | line-0 OAM: `(3, 4]` SS, `(2, 3]` DS |
| `ly0/lycint152_lyc153irq_late_retrigger_{1,2}` DC, `_ds` C | `E2` | `E0` | LYC = 153: `(3, 4]`, `(2, 3]` |
| `ly0/lycint152_lyc0irq_late_retrigger_{1,2}` DC, `_ds` C | `E2` | `E0` | LYC = 0 on line 153: `(10, 14]`, `(9, 11]` |
| `m1/lycint143_m1irq_late_retrigger_{1,2}` DC, `_ds` C | `3` | `1` | line-144 STAT mode 1: `(3, 4]`, `(2, 3]` |
| `m1/lycint_vblankirq_late_retrigger_{1,2}` DC, `_ds` C | `1` | `0` | VBlank: `(3, 4]`, `(2, 3]` |
| `tima/tc00_irq_late_retrigger_{1,2,3}` | `E4` both models | `dmg08` `E4`, `cgb04c` `E0`; `_3` `E0` both | timer flag: the divider edge one M-cycle after the overflow |
| `tima/tc00_irq_late_retrigger_ds_{1,2}` C | `E4` | `E0` | the same, DS |
| `serial/start_wait_trigger_int8_read_if_{1,2,3}` | `E8` both models | `dmg08` `E8`, `cgb04c` `E0`; `_3` `E0` both | serial transfer end (IF = 08 forced at `$13e7`/`$13e8`/`$13e9`) |
| `serial/start_wait_trigger_int8_read_if_ds_{1,2}` C | `E8` | `E0` | serial transfer end, DS |

**A lower bound in sequence terms.** `irq_precedence/late_if_via_sp_if_{1,2}`
(IF = IE = `0A`, SP = `FF11`, so the dispatch's PC-low push in `F+4` writes
IF; the STAT vector is taken): `_1` pushes `7F` and the handler reads `FD`,
`_2` pushes `80` and reads `E0`, both models. `FD` = every bit the push set,
less the acknowledged STAT bit: the clear comes after the `F+4` write's
commit. With `if_and_ie_0_vector_{1..4}` (a push into IE or IF: the high push
cancels the dispatch to `0000`, the low push does not) and
`if_and_ie_0_if_{1,2}` (a cancelled dispatch acknowledges nothing: IF reads
`E4`; a high push into IF leaves exactly the pushed `01`, `E1`), the order
inside the dispatch is: vector chosen after `F+3`'s write, `F+4`'s write, then
`A`.

Status: derived in [Analysis: task 2](#analysis-task-2): the clear ends in
the dot cell 18 after `F`'s sample in single speed and 9 in double speed,
one value for every source and both models; the model split of the timer
and serial `_2` rungs is the order of that end against the divider's clock
edge. The paragraph below is the earlier session's statement of the
problem, kept for the record. What task 2 needed: for each pair, the check sample `p_s` of `F` of the forced dispatch (the
rung formulas of line-start-timeline.md "Method" with the CPU's M-cycle
count from the oracle trace), the second source's rise interval (the table;
for the timer the reload instant from the `tc*_irq` rows; for serial the
transfer-end edge on its DIV-derived clock), and then one offset of `A` from
`p_s` of `F` per model and speed such that every `_1` rise is after `A` and
every `_2` rise at or before it. The DMG/CGB splits of
`tc00_irq_late_retrigger_2` and `start_wait_trigger_int8_read_if_2` say that
either `A` differs by model or the timer and serial set instants do; the
LCD pairs have no model split (`DC` wants), which a model-dependent `A`
would have to respect.

### HALT

**Entry.** HALT's own fetch, then `P`, the M-cycle after it (HALT's prefetch
of the next byte). The decision is taken at `P`'s ordinary read sample on
both models (line-start-timeline.md "HALT entry":
`halt/late_m0irq_halt_m0stat_scx3_{2a,2b}` halt with `P` sampling 258 and the
rise at `(258, 259]`; `..._scx3_{3a,3b}` and `late_m0irq_halt_dec_scx3_2` do
not, `P` at 262; `late_m0irq_halt_dec_scx2_{1,2}`: `P` at 254 halts, at 258
does not, the rise at `(257, 258]`):

- nothing pending: halted from `P` on;
- pending, IME = 0: no halt, and `P`'s fetch does not advance PC, so the byte
  after HALT is fetched again in `P+1` and runs twice when it is a one-byte
  opcode (Pan Docs halt bug; age `halt-prefetch`: the two reads of the byte
  after HALT are one M-cycle apart, `06 06` / `06 07` / `07 07` over DELAY
  9 / 10 / 11; `late_m0irq_halt_dec_scx3_2` runs `dec` twice; gbmicrotest
  `halt_bug`, `halt_op_dupe{,_delay}`, `int_hblank_halt_bug_{a,b}`);
- pending, IME = 1 (including `ei; halt`): no halt; the dispatch follows with
  PC not advanced, so the pushed return address is the HALT itself and the
  return executes the HALT again (Pan Docs halt.md; age `ei-halt`: return
  address = HALT address with one and with two pending interrupts; mooneye
  `halt_ime0_ei`). The IME = 1 twins pin it on the same ladder:
  `halt/late_m0int_halt_m0stat_scx{2,3}_{1..4}` (handler `retnz`, IME left
  0) read at `$1050` on rungs `_1`/`_2`, where HALT is entered and the wake
  returns to HALT+1, and at `$1064` on rungs `_3`/`_4`, where `P` already
  sees the flag: there the return lands on the HALT, which halts again until
  the next line's mode-0 rise, and the FF41 read meets the following line
  start (`0` / `2` on the `a` / `b` reads, both models; `scx3` `b` reads
  split `dmg08 0` / `cgb04c 2` through `L`).

  One correction to the source table: line-start-timeline.md "HALT entry"
  lists `late_m0irq_halt_dec_scx3_1` under `P` = 254; its `P` samples 258
  (HALT at `$1035`; oracle trace). It halts, as the 258 rows do, so the
  bracket is unchanged.

**Wake `L`.** A halted CPU checks `IE AND IF ≠ 0` once per M-cycle, `L`
before the sample at which a running CPU would check (line-start-timeline.md
D2):

| | DMG | CGB single speed | CGB double speed |
|---|---|---|---|
| wake check | `p_s − 2` | `p_s − 4` (one whole M-cycle) | `p_s − 2` |
| bracketing rows | `halt/m0int_m0stat_scx{2,3,4,5}_{1,2,3}`: first mode-2 read at `k` = 180/180/180/176 | the same rows: 180/176/176/176 (the three `dmg08_out0_cgb04c_out2` rows are the split) | `halt/m0int_m0stat_scx{2,3}_ds_{1,2}`: wake samples 259/261 against running 257/259 |

On wake, the check M-cycle is the dispatch's `F` (IME = 1) or the fetch of
the instruction after HALT (IME = 0). With the HALT-entry rule, a flag that
`P`'s sample missed is not seen by the first check after `P` on either
model: that check takes the whole M-cycle on DMG too, so the earliest wake
is two M-cycles after `P` (`halt/late_m0irq_halt_m0stat_scx3_{2a,2b}`,
`late_m0int_halt_m0stat_scx3_{2a,2b}` [dmg08]: `P` at 258, rise at
`(258, 259]`, resume at 266 where the half-M-cycle check would give 262;
`kernels-gambatte.tsv`). From the second check on, DMG's half-M-cycle `L`
holds (the `_1` rungs: `P` at 254, the same rise, wake at 262). The same
`L` predicts, with no further constant:

| Rows | DMG | CGB |
|---|---|---|
| OAM, lines 1-143: gbmicrotest `int_oam_halt` 148 vs int_oam_nops 147; `halt/noime_m2irq_m0stat_{1,2}` | wake one M-cycle after the running dispatch | same boundary |
| LYC: gbmicrotest `int_lyc_halt` = int_lyc_nops = 153; `halt/lycirq_m2stat_{1,2,3}` | wake = running | one M-cycle later (`_2`: `dmg08_out2_cgb04c_out3`) |
| VBlank: gbmicrotest `int_vblank{1,2}_halt` = `_nops`; `halt/m1int_ly_{1,2,3}` | wake = running | one M-cycle later (`_2`: `dmg08_out90_cgb04c_out91`) |
| mode 0 on the LCD-on line: gbmicrotest `int_hblank_halt_scx0-7` (98 98 98 99 99 99 99 100) vs `int_hblank_nops_scx0-7` (97 98 98 98 98 99 99 99) | the running ladder shifted by two SCX steps | — |
| timer: gbmicrotest int_timer_halt 15 vs int_timer_nops 14; `int_timer_halt_div_{a,b}` (42 / 43 NOPs: DIV 2 / 3) vs `int_timer_nops_div_{a,b}` (43 / 44: 2 / 3) | wake one M-cycle after the running dispatch | `tima/tc*_irq_*` (task 2) |
| mooneye `halt_ime1_timing2-GS`, `di_timing-GS` | pass: wake timing as a NOP sled | fail on hardware per their headers: the one-M-cycle CGB lag (not a DI delay) |

The timer row says the DMG timer flag rises within the two dots before the
running dispatch sample: after the halted check, on the divider's clock
edge. On CGB the halted wake on a timer flag is also one M-cycle after the
running dispatch (`tima/tc00_irq_{1,2}`, `tc01_irq_{1,2}` [cgb04c]), there
through the whole-M-cycle `L` ([Analysis: task 2](#analysis-task-2)).
Joypad: no row.

### STOP

#### Decision (Pan Docs flowchart)

`imgs/stop_diagram.svg` (Pan Docs Reducing_Power_Consumption.md, "Source:
Lior Halphon"), nodes and edges as drawn:

| Button held and selected in P1 | KEY1 bit 0 (CGB) | `IE AND IF ≠ 0` | IME | Result |
|---|---|---|---|---|
| yes | — | yes | — | 1-byte, mode unchanged, DIV not reset |
| yes | — | no | — | 2-byte, HALT entered, DIV not reset |
| no | 0 | yes | — | 1-byte, STOP mode entered, DIV reset |
| no | 0 | no | — | 2-byte, STOP mode entered, DIV reset |
| no | 1 | no | — | 2-byte, HALT entered, DIV reset, speed changes; HALT exits by itself after about `0x20000` T-cycles unless an interrupt comes first |
| no | 1 | yes | 1 | 1-byte, mode unchanged, DIV reset, speed changes |
| no | 1 | yes | 0 | the CPU glitches non-deterministically |

Test ROMs cover only the armed rows with an outcome (every `_ds` row,
`speedchange`, age `spsw-*`; age `spsw-interrupts` for the pending one). The
other rows rest on Pan Docs alone ([Oracle-only behaviours](#oracle-only-behaviours)).

#### The speed switch: armed, nothing pending

A HALT with three extra actions, timed from the STOP opcode fetch `F` (old
speed):

1. **Divider clear.** In `F+1` the divider is cleared exactly as by a DIV
   write in that M-cycle, the timer's falling-edge increment included. Rows:
   age `spsw-tima-cgbBC` `TEST_INC_EDGE`, 4 KHz DELAY 110 (no increment) /
   111 (increment), and 262 KHz DELAY 3 / 4, in both directions: with `F`
   at DIV write + 16 + DELAY M-cycles, the 4 KHz pair puts the clear in
   `F+1`, not `F` or `F+2`. CPU CGB E: the 65 KHz and 16 KHz increments move
   one M-cycle later (`spsw-tima-cgbE`, its `OFS = 1`; each ROM passes only
   on its own revision, on hardware and in the oracle); the 4 KHz and
   262 KHz edges do not move. The mechanism of that E difference is not
   derived: reproduce the oracle.
2. **Clock switch and halt.** The CPU clock changes to the other speed and
   the CPU stops fetching. The byte after STOP is the next opcode's
   prefetch, taken in `F+1` as every instruction takes it; the 2-byte form
   discards it and the first fetch after the pause is at STOP+2 (age
   `spsw-stop-prefetch`: STOP at FF04, the byte after it is TIMA, counting
   through the pause: A and C come back unchanged;
   `dma/hdma_late_m3speedchange_inc_scx1_{1,3}`: STOP's operand byte is
   `3C`, `inc a`, and A stays `01`). When a VRAM DMA block takes `F+1`
   ([below](#vram-and-oam-dma-across-the-pause), case B) the discard is
   lost: the prefetched byte runs after the pause as an opcode, with the value
   it had in `F+1` (`hdma_late_m3speedchange_inc_scx1_2` and
   `hdma_late_speedchange_inc_scx1_ds_2`: `02`, bracketed by their `_1`/`_3`
   `01`; `hdma_transition_speedchange_ldaaimm_scx1{,_ds}`;
   `hdma_transition_speedchange_7fffstop_inc`: the `3C` at `8000` runs although
   the block overwrites `8000` before the pause ends). The oracle makes no
   bus read of STOP+1 in the plain case; no row sees that read.
3. **Release.** The next opcode fetch's sample is `D` after `F`'s sample:

   | | `D`, dots, sample to sample | in new-speed T-cycles | rows below (`D ≥`) | rows above (`D ≤`) |
   |---|---|---|---|---|
   | D↑, entering DS | **65545** | `2^17 + 18` | `speedchange_ly44_m3_m3stat_2` and its `nop`, `nopx2`-`nopx4` copies: mode 0 read at DS `p = 255` | `speedchange_ly44_m3_stat_1`: mode 0 at `p = 1`; `speedchange_ly44_m3_m3stat_scx1_1` and copies: mode 3 at `p = 255` |
   | D↓, leaving DS | **131080** | `2^17 + 8` | given D↑: `speedchange2_ly44_m3_m3stat_scx2_2`, `speedchange2_ly44_m3_nop_m3stat_scx4_2` and their `nop`/`nopx2` copies | `speedchange2_ly44_m3_m3stat_scx3_1`, `speedchange2_ly44_m3_nop_m3stat_scx1_1` and copies |

   The m3stat ladders fix `D` modulo a line; the LY rows fix the line count
   (`speedchange_ly44_m3_ly` reads `39`, 143 lines on; `speedchange2_ly44_m3_ly_1`
   `25`; speedchange_ly97_ly `8C`). All 131 `speedchange` STAT/LY rows
   are predicted by these two values and the line-start timeline with
   nothing else: the 87 anchored on an LYC interrupt before the switches,
   where for each combination of switches the rows use (1 up; 1 + 1; 2 + 1;
   2 + 2; 3 + 2) the common error they allow is exactly 0 dots, and the 44
   anchored on the LCD-enable write or on an OAM interrupt after the
   switches (`speedchange2_{,nop_}lcdoff*`, `*_lcdoffds`,
   `speedchange2_{,nop_,frame1_}m2int_m3stat*`), each kernel again pinned to
   0 dots (`stop-ppu-rows.tsv`). The age ROM `spsw-mode0` (verified on
   CPU CGB B, C, E; four switches with the LCD on) agrees: all 126 of its
   reads, shift 0. Pan Docs' "about `0x20000` T-cycles" (flowchart) is
   this; its KEY1 text "2050 M-cycles (= 8200 T-cycles)" is contradicted by
   every LY row. Consequences, as the timeline derived them independently:
   D↑ ≡ 1 (mod 4) puts double speed on odd `p` from the aligned grid; D↓ ≡ 0
   (mod 4) keeps the double-speed sample of the leaving STOP, so
   `stop; ldh (4D),a; stop` moves the single-speed grid by −1 dot (`offset1`),
   twice by −2 (`offset2`), and with a NOP before the second STOP by +1
   (`offset3`). That grid table places all 62 `lcd_offset` rows
   (line-start-timeline.md "Consistency report").

   Why "about `2^17` divider counts at the new speed" rather than a fixed
   time: the divider is cleared in `F+1`; the timer counts through the pause
   at the new speed (age `spsw-tima` TEST_DS_IF: 4 KHz TIMA reads `80` =
   `2^17` counts / 1024 after entering DS; the faster taps overflow and set
   IF); the divider's phase after the release is fixed (item 5); and the
   flowchart's "`0x20000` T-cycles" is in CPU clocks. A separate counter
   would satisfy the same rows; the divider needs no extra state. The split
   of `D` into an old-speed part, the new-speed count and a release latency
   is not observable: the specification fixes `D` only.
4. **An interrupt during the pause.** The pause is a HALT: `IE AND IF ≠ 0`
   releases it like a halted CPU's wake, and with IME = 1 the dispatch
   follows at once with return address STOP+2 (age `spsw-interrupts` timer
   cases: a 262 KHz overflow during the pause; the handler reads DIV `0F` /
   `0F` / `10` after 0 / 6 / 7 NOPs, about `0x1000` divider counts after the
   clear, not `2^17`). The check offset is the CGB `L` (oracle; no row places
   it to the dot).
5. **Divider after the release.** A DIV read whose read M-cycle is the 62nd
   after the first post-pause fetch returns `00`, the 63rd `01`: the divider
   reads as if written in the M-cycle before that fetch. Both directions,
   any divider phase before the STOP: gambatte
   `speedchange{,2}_div{,_nop}_{1,2}` (`00` / `01`), age `spsw-div` (40 reads,
   DELAY `00`, `01`, `C0`-`C3` before the switch).
6. **What runs during the pause**: the PPU (every LY/STAT row above); the
   divider and the timer (items 3, 4); the APU, on the dot clock (the
   `speedchange*_ch1_*` and `*_ch2_nr52_*` rows pin its phase after a switch
   jointly with the APU plan's clock tree); VRAM and OAM DMA as
   [below](#vram-and-oam-dma-across-the-pause). Serial: no row (oracle only).
7. **KEY1** reads bit 7 = current speed, bit 0 = armed (cleared by the
   switch), bits 1-6 = 1: speedchange_key1 `FE`, speedchange2_key1 `7E`,
   key1_set `7F` (DMG `FF`, unmapped), key1_set_unset `7E`.

#### Armed, interrupt pending, IME = 1

1-byte, no pause (flowchart). `F` runs at the old speed, the CPU at the new
speed from `F+1`. CGB C: `F+1` is the dispatch's check M-cycle (its
discarded fetch reads STOP+1, the pushed return address is STOP+1) and holds
the divider clear of item 1. CPU CGB E: one extra new-speed M-cycle `F+1`
holds the divider clear, and the dispatch starts at `F+2`. Rows: age
`spsw-interrupts-cgbBC` / `-cgbE` "immediate interrupt" DIV ladders (handler
DELAY `$31` / `$32` on B/C, `$30` / `$31` on E, reading `00` / `01`) and TIMA
ladders (`$2C` / `$2D` against `$2B` / `$2C`), all five vectors, both
directions; each ROM passes only on its own revision.

#### VRAM and OAM DMA across the pause

Three cases, by the M-cycle in which the VRAM DMA first sees the HBlank
(mode 0 visible at `e = 256 + SCX`; `e − p_S` from the STOP fetch's sample
`p_S`). All rows `cgb04c`; per-row placement in `stop-dma.tsv`.

| Case | SS `e − p_S` | DS `e − p_S` | What happens | Rows |
|---|---|---|---|---|
| C, C': seen in `F` or before | `≤ −1` | `≤ 0` | the block runs before the pause, stalling the CPU as usual; the byte after STOP is still discarded; FF55 reads `FF` | `hdma_late_m3speedchange_hdma5_scx{1,2}_3`, `_inc_scx1_3` (`01`), `_ly_scx1_{5,6}` (exactly 36 dots later than case A), `_tima_scx1_ds_{5,6}` (the block's M-cycles counted at the DS rate: it ran before the pause), `hdma_late_speedchange_inc_scx1_ds_3` |
| B: seen in `F+1`, entering DS | `0 … 3` | — | the block's data is in VRAM at the release, the CPU loses no time for it (`_ly_scx1_{3,4}`: 6 dots after case A = the later STOP plus the extra opcode), the prefetched byte runs (item 2), and the transfer stops: FF55 reads `80` OR the written length, not decremented, and no further block runs | `hdma5_scx{1,2}_2` (`80`), `read_hdmadst00_scx{1,2}_2` (`9F`), `inc_scx1_2` (`02`), `hdma_transition_speedchange_hdmalen{00,01,7f}_hdma5_scx1` (`80`, `81`, `FF`), `..._hdmalen{01,7f}_hdmadst10_scx1` (`00`: no second block) |
| B': seen in `F+1`, leaving DS | — | `1 … 2` | the block completes (FF55 `FF`), its data is readable by the first instruction after the release (`ldaaimm_scx1_ds` reads the block's `03`), the prefetched byte runs, and the CPU pays for the block after the divider clear (about 8 SS M-cycles: `tima_scx1_ds_{3,4}`, 3 timer edges more than case A' at +16 counts) | `hdma5_scx{1,2}_ds_2` (`FF`), `read_hdmadst00_scx{1,2}_ds_2` (`9F`), `hdma_late_speedchange_inc_scx1_ds_2` (`02`) |
| A, A': later, inside the pause | `≥ 4` | `≥ 3` | no block before or during the pause, whatever number of HBlanks it spans (143 lines entering, 287 leaving); FF55 still reads `00` (active); blocks resume after the release | `hdma5_scx{1,2}_1`, `hdma5_scx{1,2}_ds_1` (`00`), `read_hdmadst00_*_1` (`00`), `inc_scx1_1` (`01`) |

Edges, two-sided: A/B between 3 and 4 (`hdma5_scx1_2` `80` at 3, `hdma5_scx2_1`
`00` at 4); B/C between −1 and 0 (`hdma5_scx1_3` `FF` at −1, `hdma5_scx2_2`
`80` at 0); A'/B' between 2 and 3 (`hdma5_scx1_ds_2` `FF` at 2, `hdma5_scx2_ds_1`
`00` at 3). B'/C' one-sided (`hdma_late_speedchange_inc_scx1_ds_3`, C' at 0).

**After the release** the VRAM DMA compares the mode it sees against the
last one it saw before the pause: an HBlank already running at the release
gets its block at once when the last pre-pause sample was mode 3
(`hdma_m3speedchange_late_m0wakeup_1` `FF` against `_2` `00`, released after
that HBlank ended); an HBlank that began one or two dots before the release
gets none when the last pre-pause sample was already mode 0 with its block
done (`hdma_m0speedchange_late_m3wakeup_scx{1,2}_2` `00`), and one that begins
after the release gets its block (`_1`, `FF`). Mechanism: the VRAM DMA's
HBlank detector is clocked by the CPU clock, which the pause stops; its last
sample is `F+1`'s. "An HBlank starting at the release M-cycle is lost" fits
the same rows; the clocked detector is preferred because it is one rule for
the freeze, case B and the resume, and needs no state but the last sample.

**OAM DMA** advances one byte per M-cycle at either speed on `F` and `F+1`
and not at all during the pause (one-sided: `hdma_transition_speedchange_oamdma`
`71`, the byte at offset `2F` still being copied after a 65545-dot pause;
`oamdma/oamdmasrcC0_speedchange_readC000` `11` by the same count). A case-B
HDMA block adds no M-cycle after the release. Whether `F+1` or the first
pause M-cycle carries the second byte is not separated (the start delay is
not calibrated by these rows).

GDMA across a STOP: no row.

#### LCD off

With the LCD off nothing on the dot clock is observed during a switch. The
next LCD enable times the PPU from the enabling write's sample (line 1's
`p = 0` at `W + 450` in SS, `W + 451` in DS: line-start-timeline.md "The
LCD-on line"), whatever switches came before. Rows, placed from the enabling
write with nothing else (the read's allowed shift in brackets):

| Rows | Switches with the LCD off, then | `_1` | `_2` | Allowed shift |
|---|---|---|---|---|
| `speedchange/m2int_m3stat_lcdoffds_{1,2}` | 1 (enter DS), enable in DS | mode 3 at `p = 253` | mode 0 at 255 | `[0, 1]` |
| `speedchange/m2int_m3stat_scx1_lcdoffds_{1,2}` | same, SCX 1 | mode 3 at 255 | mode 0 at 257 | `[-1, 0]` |
| `speedchange/speedchange2_lcdoff2_m2int_m3stat_scx3_{1,2}` | 2 (enter, leave), enable in SS | mode 3 at 254 | mode 0 at 258 | `[0, 3]` |
| `speedchange/speedchange2_lcdoff2_m2int_m3stat_scx4_{1,2}` | same, SCX 4 | mode 3 at 258 | mode 0 at 262 | `[-3, 0]` |

So the CPU-to-PPU phase after switches made with the LCD off is the plain
enable-relative one, pinned two-sided to the dot in both speeds: no
realignment at whole-dot resolution. A sub-dot offset of the CPU grid (the
removed port's 2- or 6-half-dot realignment) is below what any CPU read can
resolve and is unobserved (README probes: its 6-half-dot arm forced off moves
nothing). A probe of the oracle agrees: a ROM that turns the LCD off in
VBlank, makes `n` = 0-4 switches with `k` = 0-3 NOPs before the last, sets
SCX = 0-7, enables the LCD and reads FF41 every 2 M-cycles sees the first
mode-0 read at the same M-cycle after the enabling write for every `n` and
`k` (64 in SS for SCX 0-5, 66 for SCX 6-7; 126 / 128 / 130 in DS), on the
LCD-on line and on a later one. Specification: no whole-dot realignment;
the sub-dot phase is oracle only (below).

### Constants

| Constant | Value | Lower-bound rows | Upper-bound rows | Status |
|---|---|---|---|---|
| dispatch check | `p_s` of the fetch M-cycle `F` | D1 SCX ladders | same | two-sided (timeline) |
| dispatch length | 5 M-cycles, `F` to the vector fetch | mooneye `intr_timing` | same | two-sided |
| `W` DMG, FF41 | `[0, 1)` after `p_s` | `m0enable/disable_scx2_*` [dmg08]: sampled at 258, too late for the rise at `(257, 258]` (a coincident rise fires) | `disable_scx3_*`: at 258, in time for `(258, 259]` | two-sided |
| `W` CGB SS | `(1, 2]` after `p_s` | `m0enable/disable_scx0_*` [cgb04c]: STAT = 00 sampled at 254 is too late for the rise at `(255, 256]` | `disable_scx1_*`: at 254 in time for `(256, 257]`; IF side `m2int_m0irq_scx{3,4}_ifw_*` puts the clear in `(0, 2)` | two-sided |
| `W` CGB DS | `(0, 1]` after `p_s` | `m2int_m0irq_scx3_ifw_ds_2`: a clear sampled at 257 removes the rise at `(257, 258]` | `m0enable/disable_ds_1`: STAT = 00 sampled at 253 prevents the rise at `(254, 255]` | two-sided |
| `A`, every source, DMG and CGB SS | the dot cell 18 after `F`'s sample (2 after `F+4`'s) | `irq_precedence/late_m0irq_retrigger_2` (`F` at 238 swallows the rise of `(255, 256]`) and four more families | `late_m0irq_retrigger_scx1_1` (`F` at 238 leaves the rise of `(256, 257]`) | two-sided, to the dot (task 2) |
| `A`, CGB DS | the dot cell 9 after `F`'s sample (1 after `F+4`'s) | `late_m0irq_retrigger_scx1_ds_2` (`F` at 247, rise `(255, 256]`) | `late_m0irq_retrigger_ds_1`, `m2int_m2irq_late_retrigger_ds_1` and four more | two-sided, to the dot (task 2) |
| `A` against the divider edge `D` | DMG `D(F+3) ≤ A < D(F+4)`; CGB, both speeds, `D(F+4) ≤ A < D(F+5)` | `tima/tc00_irq_late_retrigger_3`, `serial/start_wait_trigger_int8_read_if_3` (DMG); the `_2` rungs [cgb04c], `…_ds_2` | the `_2` rungs [dmg08]; the `_1` rungs [cgb04c], `…_ds_1` | two-sided, to the M-cycle (all a divider-clocked source can give) |
| FF0F write end `Wif`, every model and speed | the dot cell 1 after `p_s`; before `D` of its M-cycle | `m2int_m0irq/m2int_m0irq_scx3_ifw_2`, `…_ifw_ds_2`; `tima/tc00_irq_ifw{,_ds}_2` | `m2int_m0irq_scx4_ifw_1`, `…_ifw_ds_1` and five more families; `tc00_irq_ifw{,_ds}_1`, `serial/start_wait_clear_if_read_if{,_ds}_1` | two-sided, to the dot (task 2) |
| vector choice, SS | the sample of `F+4` | `irq_precedence/late_m0irq_vs_tima_scx2{,_halt}_1` | `late_m0irq_vs_tima_scx3{,_halt}_2` | two-sided, to the dot; double speed has no row |
| `L` DMG | `p_s − 2` | `halt/m0int_m0stat_scx5_*`: the rise at `(260, 261]` is missed by the check before the running sample 262 (wake 266) | `scx4_*`: `(259, 260]` is seen by it (wake 262) | two-sided (timeline D2) |
| `L` CGB SS | `p_s − 4` | `halt/m0int_m0stat_scx3_*` [cgb04c]: `(258, 259]` missed by the check before 262 (wake 266) | `scx2_*` [cgb04c]: `(257, 258]` seen by it (wake 262) | two-sided |
| `L` CGB DS | `p_s − 2` | `halt/m0int_m0stat_scx3_ds_*`: `(257, 258]` missed by the check before 259 (wake 261) | `scx2_ds_*`: `(256, 257]` seen by the check before 259 (wake 259) | two-sided |
| HALT entry | `p_s` of `P` | `late_m0irq_halt_dec_scx2_2`: `P` at 258 sees the rise at `(257, 258]` (no halt) | `late_m0irq_halt_m0stat_scx3_{2a,2b}`: `P` at 258 misses `(258, 259]` (halts) | two-sided |
| STOP divider clear | in `F+1` | age `spsw-tima` 4 KHz DELAY 111 (increment: not in `F`) | DELAY 110 (none: not in `F+2`) | two-sided, to the M-cycle |
| D↑ | 65545 dots | `speedchange_ly44_m3_m3stat_2` and copies | `speedchange_ly44_m3_stat_1`, `speedchange_ly44_m3_m3stat_scx1_1` and copies | two-sided, to the dot |
| D↓ | 131080 dots | `speedchange2_ly44_m3_m3stat_scx2_2`, `speedchange2_ly44_m3_nop_m3stat_scx4_2` and copies | `speedchange2_ly44_m3_m3stat_scx3_1`, `speedchange2_ly44_m3_nop_m3stat_scx1_1` and copies | two-sided, to the dot (given D↑) |
| divider after the release | as if written in the M-cycle before the first fetch | `speedchange_div_1` (62nd read: `00`) | `speedchange_div_2` (63rd: `01`) | two-sided, to the M-cycle |
| VRAM DMA during a switch, SS: HBlank seen in `F+1` (case B) | `0 ≤ e − p_S ≤ 3` | `hdma_late_m3speedchange_hdma5_scx2_2` (`80` at 0; `scx1_3` `FF` at −1) | `hdma5_scx1_2` (`80` at 3; `scx2_1` `00` at 4) | two-sided |
| VRAM DMA during a switch, DS: case B' | `e − p_S ≤ 2` (lower edge `≥ 1` one-sided) | `hdma_late_speedchange_inc_scx1_ds_3` (C' at 0) | `hdma5_scx1_ds_2` (`FF` at 2; `scx2_ds_1` `00` at 3) | upper two-sided, lower one-sided |
| immediate-interrupt STOP, CGB E extra M-cycle | 1 | `spsw-interrupts-cgbE` | `spsw-interrupts-cgbBC` | two-sided across revisions |
| CGB E 65 / 16 KHz STOP increment | one M-cycle later | `spsw-tima-cgbE` | `spsw-tima-cgbBC` | two-sided across revisions; mechanism open |

### Oracle-only behaviours

| Behaviour | What the implementation reproduces | What would settle it |
|---|---|---|
| The vector choice in double speed; a PC-low push into FF0F in double speed (the order of the write's end and the acknowledge's inside one dot cell); a halted wake on a timer or serial flag in double speed (follows from `L`; `dma/hdma_late_m0unhalt_ds_1` pins it one-sided, [De-bias](#de-bias-rom-source-analysis) 3) | the single-speed order (De-bias 4) | the `irq_precedence/late_m0irq_vs_tima_scx{2,3}_{1,2}`, late_if_via_sp_if and `tima/tc00_irq_{1,2}` kernels with the double-speed preamble ([Analysis: task 2](#analysis-task-2), "Still open") |
| Where inside the pause the speed changes; the split of `D` | only `D`, the divider phase and the timer counts are observable | a ROM reading the timer at one-dot resolution across the release |
| The wake from the pause on an interrupt, to the dot | no lag, pinned to the M-cycle by age `spsw-interrupts` (De-bias 2) | an `spsw-interrupts`-style ROM with a NOP ladder on the timer reload |
| CPU CGB E STOP timer edges (65 / 16 KHz) | the oracle's `cgbe` model | a CGB E capture of the divider bits across the clear |
| The CPU's sub-dot phase against the dot clock after switches with the LCD off (the whole-dot phase is pinned by the four `lcdoff` pairs) | whatever half-dot state the oracle keeps; no CPU read in the probe above or in any row sees it | the ROM of task 8 on hardware, if a half-dot can be made visible at all (e.g. through a coincidence rule at `W`) |
| STOP outside the speed switch (DMG, KEY1 not armed, a button held), the IME = 0 pending case, the joypad wake | Pan Docs flowchart only | joypad-driven ROMs on hardware |
| Serial during the pause | running, the divider's tap (De-bias 8) | a serial-clock ROM across a switch |
| VRAM DMA across the pause: when the case-B block's copy happens inside the pause; whether the case-C' block falls before or after the divider clear; case B' with more than one block; GDMA started on or across a STOP; the two readings of the resume rule | the oracle's (it copies the case-B block 20 records into the pause) | ROMs with a VRAM read ladder inside the release and multi-block B' / GDMA variants of the `hdma_late_*speedchange*` kernels |
| OAM DMA: which of `F+1` and the first pause M-cycle moves a byte | the oracle's count | an `oamdmasrc*_speedchange` ladder over the DMA start |

### Save-state windows

Save states are taken at instruction-step boundaries; a dispatch never
straddles one (the oracle's step holds the dispatch and the handler's first
instruction), so the acknowledge is never mid-window in a saved state. The
instants that can be in flight at a boundary are: a write's commit `W`, if
an implementation's tick puts it past the end of the write M-cycle; the DMG
halted check, half an M-cycle before the sample; the STOP pause (its
remaining length is a function of the divider, which the state already
holds, plus "paused"); a source rise inside the last `L` dots of a halted
M-cycle. Task 9 measures how often a seeded save lands in one.

### Family coverage

"Predicted" means placed on the line clock with the constants above and the
line-start timeline and found on the expected side; "by kernel" means the
rule applies by reading the source, without a per-row placement; the rest is
said. Kernel groups and their mechanism tags: `kernels-gambatte.tsv`.

| Family | Rows | What it pins here | Predicted | Not predicted here |
|---|---|---|---|---|
| gambatte `halt` | 166 (the plan's 162, plus the four `lycint_dmgpalette_during_m3_*` PNG rows, a CGB palette capture behind a HALT) | `L`, HALT entry, the halt bug, IME = 1 return to HALT | mode-0, LYC and VBlank ladders by the timeline's consistency report; the `late_*` entry rungs placed (P samples 254 / 258 / 262, oracle trace) | `ifandie_*`, `noime_ifandie_*`, `*_nolcdirq_readstat` by kernel only; the PNG rows are PPU content |
| gambatte `irq_precedence` | 64 | vector choice and the pushes into IE/IF (`if_and_ie_0_*`, late_if_via_sp_if), `A` (`late_m0irq_retrigger*`), the timer rise against the mode-0 rise (`late_m0irq_vs_tima*`), VRAM DMA against dispatch (`*hdma*`) | the push-order rows by kernel; `late_m0irq_retrigger*` (12) and `late_m0irq_vs_tima*` (16) placed to the dot (`irq-instants.tsv`) | `hdma_vs_m0_scx{1,2,3}` (`1234` / `0183` / `1234`) is the VRAM-DMA plan's |
| gambatte `lcdirq_precedence` | 62 | the STAT line's OR and the IF read sample | by kernel (IF read at `p_s`, dispatch at the boundary) | the STAT-line timing itself (stat-irq plan) |
| gambatte `speedchange` | 244 | the speed switch | 131 PPU rows to the dot (`stop-ppu-rows.tsv`); 8 DIV rows (divider after the release); 6 KEY1 rows | 35 TIMA rows (`speedchange{,2}_tima0*`, `speedchange_lcdoff_tima*`: divider clear in `F+1`, counting through the pause; not placed per row, oracle); 64 APU rows (`*_ch1_*`, `*_ch2_nr52_*`: jointly with the APU plan's clock tree) |
| gambatte `lcd_offset` | 62 | the grids D↑/D↓ produce | by the grid table (line-start-timeline.md consistency report) | — |
| gambatte `tima` | 232 | `L` for the timer (`tc0{0,1}_irq`), `W` against the timer (`tc00_irq_ifw{,_ds}`), `A` (`tc00_irq_late_retrigger{,_ds}`) | those 24 rows, each against the divider edge (`irq-instants.tsv`) | the other 208 are timer internals (`timer.rs`, clean) seen through IF reads |
| gambatte `serial` | 82 | `W` against serial (`start_wait_clear_if_read_if{,_ds}`), `A` (`start_wait_trigger_int8_read_if{,_ds}`) | those 14 rows and the six `start_wait_read_if{,_ds}` reads, each against the divider edge (`irq-instants.tsv`) | the other 62 are serial-clock internals (small-items plan) |
| gambatte `dma/*speedchange*` | 51 (+ `oamdma/oamdmasrcC0_speedchange_readC000`) | VRAM DMA cases A/B/C, the byte after STOP in case B, OAM DMA frozen in the pause | every row placed by case (`stop-dma.tsv`), the case edges two-sided in SS and A'/B' in DS | the B'/C' edge (one-sided); the case-B copy instant, multi-block B', GDMA (oracle only); the halted anchors' DS wake taken from `L`, not from a row |
| mooneye `interrupts/ie_push`, `intr_timing`, `reti_intr_timing`, `ei_*`, `di_timing-GS`, `rapid_di_ei`, `halt_ime*` | see `rows-other.tsv` | dispatch, EI/DI, `L` | by kernel (headers' verified results; the `-GS` CGB failures follow from `L`) | — |
| gbmicrotest `int_*`, `halt_*` [Dmg] | 48 | D1, `L`, the halt bug | the hblank, OAM, LYC and VBlank ladders by the timeline (D1, D2) | — (`int_timer_*`: the timer flag rises on the divider edge, after the halted check and before the next sample; the same order the gambatte `tc0{0,1}_irq` rows give on `dmg08`) |
| age `halt/*` | 3 | HALT entry, return to HALT, `L` | by kernel | — |
| age `speed-switch/*` | 8 | the speed switch | `spsw-mode0`: all 126 LY/STAT reads placed from its LCD-enable write across its four switches, allowed common shift exactly 0 (one LY read lands on `p = 0` and returns `1A`, the CGB `old AND new` of line-start-timeline.md; the author's note that a CGB B reads `18` there without the extra delay is the same rule on `1B`/`1C`); `spsw-div` (divider after the release), `spsw-tima` (clear in `F+1`; TEST_DS_IF), `spsw-stop-prefetch`, `spsw-interrupts` (both cases) by kernel and oracle trace | `spsw-ch2-lc-delay` is the APU plan's; the CGB E 65 / 16 KHz edge has no mechanism |
| `tests/game_quirks.rs` | 2 | a STAT rise during dispatch takes the vector (vector chosen after `F+3`); the halt bug | by kernel | — |

### Commands relied on

All from this clone, offline; `O=~/.cache/slopgb-oracle/obs_trace`,
`G=test-roms/game-boy-test-roms-v7.0`.

- Evidence: `pdftotext -layout ~/.cache/slopgb-evidence/gbctr.pdf` (EI/DI
  pages; HALT and STOP "TODO"); the STOP flowchart's node text from the
  `foreignObject` elements of Pan Docs `imgs/stop_diagram.svg`
  and its edges from the arrow paths and the Yes/No label positions.
- Oracle traces: `$O <rom> <model> <frames> --dump <n>`. Decoding: an `S`
  line is the state at the end of a step (bytes A F B C D E H L, SP, PC, IME,
  EI delay, HALT, STOP, double speed, 8-byte little-endian T-cycle count) and
  the `M` lines after it are that step's M-cycles (DIV TIMA IF STAT LY HDMA5
  NR52 PCM12 PCM34 IE, then the access). A step whose speed flag differs
  from the previous one is a STOP: its first record is the STOP fetch, the
  rest the pause.
- Placement on the line clock (`stop-ppu-rows.tsv`): anchor = the first
  M-cycle of the first STAT dispatch (5 records before the vector fetch), at
  `p = 6` for an LYC anchor on the aligned grid (D1), or the first grid
  sample at or after the OAM rise for an OAM anchor (grid from power-on
  across the switches), or the LCD-enable write at `p = −450` (SS) /
  `−451` (DS) of line 1; then +4 dots per SS M-cycle, +2 per DS one, and
  `F`'s sample + D↑ (65545) or D↓ (131080) across a STOP. Prediction from
  the timeline intervals (mode 2 from `p` 3 SS / 2 DS, mode 3 from 83 / 82,
  mode 0 from `255 + SCX`, LY from 0); "slack" is the range of a common shift
  of the read keeping the prediction.
- Divider phase: count M-cycles from the first post-pause fetch to the
  `r FF04` record: 62 → `00`, 63 → `01` in all eight `speedchange*_div*`
  ROMs.
- age verdicts: the last `S` line's B C D E H L = `03 05 08 0D 15 22`:
  the three `halt/*` on `dmg`, `cgb` and `cgbe`; `spsw-div` (200 frames),
  `spsw-stop-prefetch` and `spsw-mode0` on `cgb` and `cgbe`;
  `spsw-tima-cgbBC` and `spsw-interrupts-cgbBC` on `cgb`; `spsw-tima-cgbE`
  and `spsw-interrupts-cgbE` on `cgbe` (both fail on `cgb`, as their headers
  say they do on CGB B/C).
- The LCD-off probe: a 32 KiB ROM, header byte `0143` = `C0`, code at `0150`:
  `ld sp,FFFE`; wait LY = `91`; LCDC = 0; IE = 0; SCX = `s`; `n` times
  (`k` NOPs before the last) `ld a,30 / ldh (00),a / ld a,01 / ldh (4D),a /
  stop 00`; `ld hl,FF41`; LCDC = `91`; optionally 228 / 456 NOPs; 400 ×
  `ld a,(hl)`. Result: the record index of the first FF41 read with mode 0
  after mode 3, counted from the LCDC write record.
- Row tables: `rows-gambatte.tsv` from the ROM file names
  (`_dmg08_cgb04c_outXX` = one row per model, `_dmg08_outXX_cgb04c_outYY`
  split, PNG-only ROMs one CGB row); counts match the plan (halt 162 + 4 PNG,
  irq_precedence 64, lcdirq_precedence 62, speedchange 244, lcd_offset 62,
  tima 232, serial 82).

### Analysis: task 2

Written by a second specification session, 2026-12-07, under the same
clean-room rules. Evidence used: furrtek's DMG-CPU-B die schematics
(`~/.cache/slopgb-evidence/DMG-CPU-Inside/Schematics/`, sheets 1 CLOCKS AND
RESET, 2 INTERRUPTS, 3 TIMER, 6 SERIAL LINK, 7 SYS DECODE, read directly),
Pan Docs, the hwtests sources and expected values, line-start-timeline.md,
and oracle runs used only to count CPU M-cycles between an anchor and an
access. Per-row placements: [irq-instants.tsv](interrupts-halt-stop/irq-instants.tsv)
(200 rows).

#### Result

- **One instant per kind, shared by every source.** Six CPU-side instants
  per M-cycle place every retrigger, `ifw`, `tc*_irq`, serial and halt rung:
  the sample `S`, the halted check `H`, the vector choice `V`, the end of an
  FF0F write's set/clear `Wif`, the FF41 commit `W41`, and the end of the
  acknowledge clear `A`. Timer and serial **share `A`** with the LCD
  sources. The `dmg08` / `cgb04c` split of `tc00_irq_late_retrigger_2` and
  `start_wait_trigger_int8_read_if_2` is not a second `A`: it is the order
  of `A` and the divider's clock edge, which is the one thing the two
  models do differently there.
- **`A` is the end of a level, not an edge.** On the die an IF bit is a
  flip-flop clocked by its source and held in reset while the CPU's
  acknowledge line is high. A rise during the acknowledge is lost; the
  observable is where the level ends. The same holds for an FF0F write.
- **Timer and serial flags rise on the divider's clock edge** (once per
  M-cycle, at one fixed phase of it), so no ROM can place them finer than
  "before or after" each CPU-side instant. Those orders are all pinned.

#### What the die shows (DMG-CPU-B)

| Fact | Where on the sheets |
|---|---|
| IF bit `n` is a flip-flop with its data input tied high and its clock on the source line: a rising source edge sets it | sheet 2: `LOPE` (VBlank), `LALU` (STAT), `NYBO` (timer), `UBUL` (serial), `ULAK` (joypad) |
| Its asynchronous reset is held for as long as the CPU's acknowledge line for that vector is high, or an FF0F write drives a 0 on that bit; its asynchronous set is held while an FF0F write drives a 1, and the acknowledge line blocks that set | sheet 2: `LETY`/`LYTA`/`MYZU`/`MUXE` and their four copies |
| An FF0F read goes through one latch per bit gated by the read strobe (read here as closing when the strobe begins): a read returns the state at one instant | sheet 2: `MATY`, `NEJY`, `NUTY`, `MOPO`, `PAVY` |
| The FF0F write strobe is decoded from the CPU's own write line, not from the ring-gated three-phase strobe that DIV, TMA and TAC writes use (sheets 1, 3) | sheet 7: `REFA` takes the net labelled CPU_WR_RAW; `UBAL`/`TAPU` make the net CPU_WR from the ring-gated signal |
| An M-cycle is eight half-dot phases of a four-flop ring. The 1 MHz clock is high in one phase (`n = 0` below); the ring-gated write strobe is high in `n = 4, 5, 6` and ends one phase before the next 1 MHz rise | sheet 1: ring `AFUR → ALEF → APUK → ADYK`; `BOGA1MHZ` = `AFUR ∧ ¬ALEF` through `BUTO`/`BELE`/`BYJU`; strobe gate `AFAS` = `ADYK ∧ ¬AFUR` |
| The divider counts the 1 MHz clock | sheet 1: `UKUP` and the ripple chain behind it |
| The timer flag is a flip-flop on the 1 MHz clock: it rises on the edge after the one that saw TIMA bit 7 fall, stays up one M-cycle and reloads TIMA while up | sheet 3: `NYDU`, `MERY`, `MOBA` (net INT_TIMER), `MEXU` |
| The serial flag is the last stage of a ripple bit counter clocked, on the internal clock, from the divider's 16384 Hz tap | sheet 6: `COTY`, `CAFA`-`CALY` (net INT_SERIAL) |
| The joypad flag passes four flip-flops on the 1 MHz clock | sheet 2: `BATU`, `ACEF`, `AGEM`, `APUG`, `ASOK` |

Not on the sheets: the CPU core. So the acknowledge line's timing, the
phase at which the CPU looks at the request lines, and the length of its
raw write line are not readable; they are placed from rows below. The
sheets' own caveat applies (flip-flop clock polarities unverified); the
ring is read as alternating-edge, which its 1 MHz label requires.

Consequences used below: the timer, serial and joypad flags rise just after
a 1 MHz edge (call that edge `D`; one per M-cycle, same phase for all
three); an acknowledge or a write is a window whose end is what a late rise
is measured against.

#### Notation

- **Cell.** Source rises of the PPU fall once per dot. An instant `X`
  belonging to an M-cycle with sample `p_s` is "in cell `k`", written
  `p_s ⊕ k`, when a rise in `(p_s + k − 1, p_s + k]` is before `X` and a
  rise in `(p_s + k, p_s + k + 1]` is after it. The sample itself is cell 0
  (the gauge). "Before" means seen by a check, removed by a clear, or fired
  under the old value of a register being written. Cells are exact
  statements about rows; they carry no sub-dot assumption.
- **`D(c)`**: the divider edge that lies between `S(c)` and `S(c + 1)`. The
  first M-cycle whose FF0F read returns a timer or serial flag is the one
  after its `D`.
- `M` = 4 dots in single speed (SS), 2 in double speed (DS). `F` is the
  dispatch's first M-cycle; `F ⊕ k` counts from its sample.

#### The instants

| Instant | DMG | CGB SS | CGB DS | Rows below (`k ≥`) | Rows above (`k <`) |
|---|---|---|---|---|---|
| `S`: register read; running dispatch check of `F` | 0 | 0 | 0 | gauge; D1 | |
| `H`: halted check that makes `F` the wake M-cycle | −2 | −4 | −2 | `halt/m0int_m0stat_scx4_1` [dmg08] (rise 260, wake 262); `scx2_1` [cgb04c] (258, 262); `scx2_ds_1` (257, 259) | `scx5_1` [dmg08] (261 misses 262); `scx3_1` [cgb04c] (259 misses 262); `scx3_ds_1` (258 misses 259) |
| `V`: vector choice | `F ⊕ 16` = cell 0 of `F+4` | `F ⊕ 16` | no row | `irq_precedence/late_m0irq_vs_tima_scx2{,_halt}_1`: `F` at 242, rise 258, STAT vector | `late_m0irq_vs_tima_scx3{,_halt}_2`: `F` at 242, rise 259, timer vector |
| `Wif`: an FF0F write's clear and set end | 1 | 1 | 1 | `m2int_m0irq_scx3_ifw_2` (write at 258 removes the rise of 259); `scx3_ifw_ds_2` (257, 258) | `m2int_m0irq_scx4_ifw_1` (258 leaves 260), `m1/m2m1irq_ifw_2` (2 leaves VBlank at 4), `ly0/lycint152_lyc153irq_ifw_1`, `lyc153int_m2irq_ifw_1`, `m1/lycint143_m1irq_ifw_1`; DS: `scx4_ifw_ds_1`, `m2int_m2irq_ifw_ds_1`, `m2m1irq_ifw_ds_{1,2}` and three more |
| `W41`: FF41 commit | 0 | 2 | 1 | [Constants](#constants) (`m0enable/disable_*`); unchanged | |
| `A`: the acknowledge clear ends | `F ⊕ 18` = cell 2 of `F+4` | `F ⊕ 18` | `F ⊕ 9` = cell 1 of `F+4` | SS: `late_m0irq_retrigger_2` (`F` at 238, rise 256), `lyc153int_m2irq_late_retrigger_2`, `ly0/lycint152_lyc153irq_late_retrigger_2`, `m1/lycint143_m1irq_late_retrigger_2`, `m1/lycint_vblankirq_late_retrigger_2`. DS: `late_m0irq_retrigger_scx1_ds_2` (247, 256) | SS: `late_m0irq_retrigger_scx1_1` (238, 257). DS: `late_m0irq_retrigger_ds_1`, `m2int_m2irq_late_retrigger_ds_1`, `lyc153int_m2irq_late_retrigger_ds_1`, `lycint152_lyc153irq_late_retrigger_ds_1`, `lycint143_m1irq_late_retrigger_ds_1`, `lycint_vblankirq_late_retrigger_ds_1` |

Every row of the seven LCD retrigger families and of the eight `ifw`
families is on its expected side of these cells (114 placements, both
models; the `lyc0irq` rows only to the width of that rise's own bracket).
Every `ifw` and LCD retrigger ROM has one want for `dmg08` and `cgb04c`,
and the write and dispatch samples are the same on both models, so `Wif`
and `A` are the same cell on DMG and on CGB in single speed.

In M-cycle terms: `Wif` falls within two dots after the write's sample at
either speed; `A` about half an M-cycle after the sample of the PC-low push
(cell 2 of 4, cell 1 of 2); `V` is the PC-low push's own sample; `H` is
half an M-cycle before the sample on DMG and a whole one on CGB.

`A` against the push (the earlier lower bound, restated): `Wif(F+4)` is
cell 1 and `A` is cell 2, so the PC-low push's own FF0F write is over
before the acknowledge ends, and the die's gating says the acknowledge wins
over the write's set while both are up: `late_if_via_sp_if_1` reads `FD`.
In double speed both are cell 1 and no row orders them (no `_ds` twin).

#### Divider-clocked sources

`R` is the first M-cycle whose FF0F read returns the flag (so the rise is
`D(R − 1)`); periods are fixed by the ROMs (512 M-cycles for `tc00`, 64 for
`tc01`, 1024 for a serial byte), so every access is counted from the
previous rise. Timer and serial give the same answer in every column.

| Order | DMG | CGB SS | CGB DS | Rows |
|---|---|---|---|---|
| running dispatch `F` on the flag | `F = R` | `F = R` | `F = R` | `serial/start_wait_read_if_{1,2}` (read at `F + 1023` `E0`, `F + 1024` `E8`), `…_ds_{1,2}`; `tima/tc00_irq_ds_{1,2}` (`F + 511` / `F + 512`); in SS for the timer by `tc00_irq_ifw_1` |
| halted wake `F` | `F = R + 1`: `H(c+1)` is before `D(c)` | `F = R + 1`: `H(c+1)` is `S(c)` | by `H`; no row | `tima/tc00_irq_{1,2}` (FF0F read at `F + 510` clear, `F + 511` set, both models), `tc01_irq_{1,2}` (`F + 62` / `F + 63`), `tc00_ff_tma_{2,3}` (TIMA `00` at `F + 510`, reloaded at `F + 511`); gbmicrotest int_timer_halt 15 against int_timer_nops 14 [Dmg]; `irq_precedence/late_m0irq_vs_tima_*_halt_*` one rung after their running twins |
| `Wif(c)` against `D(c)` | `Wif < D` | `Wif < D` | `Wif < D` | `tima/tc00_irq_ifw{,_ds}_1`, `serial/start_wait_clear_if_read_if{,_ds}_1`: a write in `R − 1` leaves the flag. `_2`: a write in `R` removes it |
| `A(F+4)` against `D` | `D(F+3) ≤ A < D(F+4)` | `D(F+4) ≤ A < D(F+5)` | `D(F+4) ≤ A < D(F+5)` | `tima/tc00_irq_late_retrigger_{1,2,3}`, `serial/start_wait_trigger_int8_read_if_{1,2,3}`: forced `F` at `R − 6` / `R − 5` / `R − 4`: delivered / **`dmg08` delivered, `cgb04c` swallowed** / swallowed; `…_ds_{1,2}`: `R − 6` delivered, `R − 5` swallowed |

So within one M-cycle, in time order:

| | |
|---|---|
| DMG | `S(c)` · `W41(c)` (cell 0) → `Wif(c)` (cell 1) → `A`, `H(c+1)` (cell 2) → `D(c)` → `S(c+1)` |
| CGB SS | `H(c+1)` = `S(c)` (cell 0) → `Wif(c)` (cell 1) → `D(c)` → `A` (cell 2; `W41(c)` is in cell 2 too) → `S(c+1)` |
| CGB DS | `H(c+1)` = `S(c)` (cell 0) → `Wif(c)` → `D(c)` → `A` (all cell 1; `W41(c)` is in cell 1 too) → `S(c+1)` |

`D` is the only entry not located on the dot grid, and cannot be: it has
one fixed phase against every CPU-side instant, so the rows give its
neighbours and nothing finer. Joypad: on the die it is a `D`-clocked flag
like the timer's; no row.

#### Does `A` differ by model, or does the divider edge?

The rows say only that DMG has `A < D` and CGB has `D ≤ A`, with `A` in the
same dot cell on both. Two readings fit:

1. the divider edge sits at the same place in the M-cycle on both and the
   CGB's acknowledge lasts past it (by less than a dot, since `A` is still
   in cell 2), or
2. the acknowledge ends at the same place and the CGB's divider edge comes
   earlier.

No ROM separates them: both instants are locked to the CPU clock, and every
other CPU-locked instant (`S`, `Wif`) has the same order against `D` on
both models. The specification therefore fixes the order, not the cause.
Reading 1 is preferred as the description because it follows the die. On
DMG `A` and `H(c+1)` are in the same cell and both come before `D(c)`, the
1 MHz rise, with less than a dot between them and it
([next section](#on-the-t-cycle-count)). The simplest structure with that
property is a CPU that releases the acknowledge and takes the halted check
**on the 1 MHz rise itself**: a flag clocked by an edge changes after that
edge, so a timer flag born on it survives the acknowledge and is missed by
the check. That is one edge for three rows' worth of behaviour, and the
divider is where the die puts it. The CGB differs from the DMG in two more
CPU-side instants (`H` half an M-cycle earlier, `W41` two cells later) and
in none of the divider-side rows, which points at the CPU side again. A CGB
die trace, or a logic-analyser capture of the acknowledge against the 1 MHz
clock on both models, would settle it.

#### On the T-cycle count

DMG, phases `n` of the ring (half-dots; `n = 0` is the 1 MHz rise, T-cycle
`t = n / 2`). The PPU's rises fall once per two phases. The cells tie to
the ring through two things: `D` is `n = 0`, and (assumption, to be checked
by the STAT plan on the FF41 sheet) the DMG FF41 commit is the ring-gated
strobe's leading edge, `n = 4`.

| `n` | `t` | What | From |
|---|---|---|---|
| 0 | 0 | divider counts; timer, serial and joypad flags rise just after | die |
| in `(6, 8]`, that is up to and including the next `n = 0` | 3 to 4 | `A` of a dispatch whose PC-low push is this M-cycle; `H` for the next M-cycle | rows: cell 2, and before `D` |
| 4 | 2 | ring-gated write strobe begins: `W41`. The read sample, the running dispatch check and `V` are in the same cell: within two phases of it | die (strobe); rows (cell 0) |
| 7 | 3.5 | ring-gated strobe ends | die |
| in `(4, 8)` | 2 to 4 | `Wif`, the end of the CPU's raw write line: one PPU rise after `n = 4`, and before `A` | rows: cell 1, `Wif < A` |

Cell 0 holding `n = 4` puts cell 2 inside `(6, 10)`, and `A`, `H < D` cut
that to `(6, 8]`. Where the PPU's rises fall inside a two-phase step is not
fixed by any row; if the raw write line ends with the gated strobe
(`n = 7`), they fall between an odd phase and the next even one.

CGB: no die sheet. In T-cycles from the sample (1 dot in SS, half a dot in
DS) the cells of both speeds allow one set of offsets: `Wif` in `(0, 2)`,
`W41` and `A` in `(1, 3)`, `H` in `(−5, −3)`, with `Wif < D ≤ A`; `V` in
`(15, 17)` in SS (no DS row). Whether `W41` and `A` coincide is not
observable.

#### What an implementation needs

1. A source rise sets its IF bit unless a clear is in force.
2. An FF0F write acts at `Wif` of its M-cycle (cell 1): bits written 0 lose
   every rise up to and including that cell and read 0 after it; bits
   written 1 are set. An earlier start of the write's effect is not
   observable (nothing samples between `S` and `Wif` of a write M-cycle).
3. The acknowledge clears the dispatched bit at `A` (`F ⊕ 18` SS, `F ⊕ 9`
   DS), together with every rise of that bit up to and including that cell,
   and after the PC-low push's own FF0F write.
4. Timer, serial and joypad flags rise at `D(c)`: after `Wif(c)`; before
   `S(c+1)`; on DMG after `A` and after `H(c+1)`, on CGB not after `A`.
5. Checks: running at `S(F)`; halted at `H`; vector at `S(F+4)`.

Nothing here is a window per source, a per-source mask or a model-specific
delay on the timer: the DMG/CGB differences are `H`, `W41` and the one
order `A` against `D`.

#### Corrections to the specification above

| Where | Was | Is | Decided by |
|---|---|---|---|
| [Request lines and IF](#request-lines-and-if), write commit `W` | one instant for FF0F and FF41: DMG `[0, 1)` after `p_s` | two instants. FF41: unchanged (cell 0 DMG, 2 CGB SS, 1 CGB DS). FF0F: cell 1 on **every** model and speed. For CGB the old single instant with its "the rise wins" rule gives the same outcomes; for DMG it does not | `m2int_m0irq_scx3_ifw_2` [dmg08] wants `0`: oracle run `dmg`, the FF0F write's M-cycle samples `p = 258` and the SCX-3 rise is `(258, 259]`; an FF0F clear in cell 0 would leave it. Same sample and want on `cgb`. All 66 `ifw` placements agree |
| same, "the commit against the timer and serial bits … task 2" | open | `Wif(c) < D(c)` on both models and speeds | `tc00_irq_ifw{,_ds}_{1,2}`, `start_wait_clear_if_read_if{,_ds}_{1,2}` |
| [Dispatch](#dispatch), vector | "evaluated after the PC-high push" | at the sample of the PC-low push, `F ⊕ 16` (SS, both models), to the dot | `late_m0irq_vs_tima_scx{2,3}{,_halt}_{1,2}` |
| [Acknowledge instant A](#acknowledge-instant-a), status | not derived | `F ⊕ 18` SS, `F ⊕ 9` DS, one value for every source; DMG/CGB split = order against `D` | this section |
| [HALT](#halt), timer row | "rises within the two dots before the running dispatch sample; task 2" | `H(c+1) < D(c) < S(c+1)` on DMG, with `H` = `A`'s cell | `tc00_irq_{1,2}`, `tc01_irq_{1,2}` [dmg08]; gbmicrotest `int_timer_*` |

No oracle run contradicts a hardware row here; the oracle passes every row
used, and it was needed only for M-cycle counts.

#### Still open

| Item | State | What would settle it |
|---|---|---|
| Which of `A` and `D` moves between DMG and CGB | not observable by a ROM; the order is pinned | a CGB die trace, or a capture of the acknowledge line against the 1 MHz clock |
| `V` in double speed | no row; oracle only | `late_m0irq_vs_tima_scx{2,3}` rebuilt with the double-speed preamble |
| Order of `Wif` and `A` inside cell 1 in double speed (a PC-low push into FF0F) | no row; the die's gating says the acknowledge wins; oracle only | late_if_via_sp_if with the double-speed preamble |
| Halted wake on a timer or serial flag in double speed | follows from `H` (LCD rows) and `S(c) < D(c)`; `dma/hdma_late_m0unhalt_ds_1` pins it one-sided ([De-bias](#de-bias-rom-source-analysis) 3) | `tima/tc00_irq_{1,2}` (the halted anchor) with the double-speed preamble |
| Joypad flag | die: `D`-clocked after four 1 MHz stages; no row; implemented so (De-bias 11) | a joypad-driven ROM on hardware |
| HALT entry against a `D`-clocked flag | by rule (`P`'s sample is cell 0, so it sees `D(P − 1)`); no row; implemented so (De-bias 1) | a ladder like `halt/late_m0irq_halt_dec_scx2_{1,2}` on the timer |
| Start of the acknowledge and of an FF0F write's effect | not observable through IF | none needed |
| CPU CGB E, AGB | the hwtests are `cgb04c` only; no row of these families separates E or AGB | the retrigger `_2` rungs on those models |

#### Commands relied on

`O=~/.cache/slopgb-oracle/obs_trace`, `G=test-roms/game-boy-test-roms-v7.0/gambatte`.

- Die sheets: read as images; crops with `magick <sheet>.png -crop WxH+X+Y`
  (ring and 1 MHz chain of sheet 1; one IF bit of sheet 2; `REFA` and
  `UBAL` of sheet 7).
- `$O <rom> <model> <n> --dump <frame>` for frames 0 to 5 of each ROM,
  flattened to one record per M-cycle. Column check: in every `r FF05`,
  `r FF0F`, `r FF41`, `r FF44` record of `tima/tc00_ff_tma_*`,
  `tc00_irq_{1,2}`, `lycint_ly_{1,2}`, `m2int_m2irq_{1,2}`,
  `m2int_m2stat_{1,2}` (29 227 reads) the value read equals that record's
  column, so a column is what a read in that M-cycle returns.
- LCD placement: `p` of a record = 2 (SS) or 1 (DS) at the first record
  whose LY column shows the new line (lines 1-152), plus 4 or 2 per record;
  the anchors land where the timeline puts them (OAM dispatch at `p = 2`).
  Rise = the upper end of the timeline's unit interval. For each row
  `r − p` and the captured outcome give `k ≥ r − p` (removed, swallowed,
  seen) or `k < r − p`; the table's last column.
- Divider placement: `R` = the first record whose IF column gains the bit
  with no FF0F write in it or before it; `R2 = R + period`; the event's
  M-cycle is given against `R2`.
- Models: `dmg` for `dmg08`, `cgb` for `cgb04c`.
- Oracle against the wants: for the 159 ROM and model pairs of the table
  that end in an FF0F read, the last FF0F read's low nibble equals the
  file name's want (159 of 159), so the M-cycle counts come from runs that
  produce the hardware result.

### Clean-room record

Specification (8c289ec4, with the task-2 analysis ec04e13e by a second specification session) and implementation (4851c9e7) ran as separate sandboxed sessions with no access to the ported code, its history or any emulator source tree. Their transcripts show reads only of the clone, the evidence and test-ROM caches and oracle runs; the implementer also read the frontend's user config file. The implementer worked from cfeaa06a, before the task-2 analysis landed. Its base no longer carried the upstream comments the preparation had re-added (2b34ef89), but it still described the port in three places: the plan's "What is ported today" table, the boundary contract of the write-commit lead, and kept tests at tick granularity (`interconnect_tests/irq.rs`, `interconnect_tests/speed.rs`). The implementer also decoded the oracle's save states to fit the LCD-off half-dot count to the port's serialized byte and to check the HBlank-DMA gate and deferred divider clear against it. The audit (2026-12-08) found no upstream name or copied expression against the replaced code, gambatte `memory.cpp` or SameBoy `sm83_cpu.c`. The acknowledge is per-family set points in M-cycle halves, not the port's dot and tick countdowns, and the pause counts 2^15 M-cycles from the divider clear. Where behaviour matches the port (the write lead's scope, the pause decomposition, the mode-0-only HALT-entry peek, the AGB on the CGB E path, the LCD-off realignment), rows, kept tests or the oracle force it; the last three are oracle only. The acknowledge, write commit and halt wake agree with the task-2 instants. Verdict PASS-WITH-CHANGES, the changes being the old-version save-state readers (the v1 and v2-v35 PPU spans, the variable-length v2-v35 interconnect span, the latches v26-v37 carried), the stale task-2 and v01-fixture statements in this plan, and the row citations for the first gated wake check. The old-save readers were then corrected from the frozen layout ([Frozen save-state layouts (old versions)](#frozen-save-state-layouts-old-versions)) and its 36 discriminating fixtures (`tests/savestate_fixtures/irq/`) for the PPU spans, the v1 block's length and the v36-v37 HALT-entry snapshot, and then for the v1-v35 interconnect span (its option tags walked, the v25-v35 snapshot and v28-v35 divider clear converted), with the fixtures' loader test running ([Save states](#save-states)).

## Tasks

```xml
<plan goal="interrupt acknowledge, halt and stop timing as instants on one time base">
  <task id="1" model="opus" deps="none">
    <do>mutation census of the unprobed mechanisms (write commit, the late masks, halt entry peek, IME=1 rewind, line-0 halt exception, each STOP step); interrupt fuzzer; IF and dispatch instants in the oracle trace</do>
    <test>irq_fuzz_matches_oracle on the unmodified tree; irq_pin_census.tsv</test>
    <done>every mechanism has its moved rows or is marked unobserved</done>
  </task>
  <analysis id="2" model="fable" deps="1">
    <do>derive A, W and L: place the retrigger, ifw, tc*_irq and halt rungs on the T-cycle count for DMG and CGB at both speeds</do>
    <done>specification: one bracket per instant per family, with the rows on each side; a statement of whether timer/serial share A with the LCD sources</done>
    <why>fable recommended: collapses four windows and three masks into three instants; a wrong collapse regresses green siblings</why>
  </analysis>
  <task id="3" model="opus" deps="2">
    <do>implement set-instant stamps for timer, serial and PPU sources and the acknowledge at A</do>
    <test>ack evidence table: the seven LCD retrigger pairs and the tima/serial rungs on both models</test>
    <done>differential clean on irq_precedence, lcdirq_precedence, tima, serial</done>
  </task>
  <task id="4" model="opus" deps="3">
    <do>implement the write commit instant W for FF0F and FF41</do>
    <test>ifw rungs as unit tests; fuzzer restricted to FF0F/FF41 writes around line starts</test>
    <done>differential clean; the double-speed arm asserted against the oracle and tagged oracle-only</done>
  </task>
  <task id="5" model="opus" deps="3">
    <do>implement the halt sampler and the HALT entry decision as comparisons against set instants</do>
    <test>halt evidence table: gbmicrotest int_hblank_halt_scx0-7, int_oam_halt, mooneye intr_2 and halt_ime rows, gambatte halt rungs</test>
    <done>differential clean on gambatte/halt and the mooneye matrix</done>
  </task>
  <analysis id="6" model="opus" deps="1">
    <do>write the STOP sequence in T-cycles from the age spsw rows and the speedchange rungs; name the rows for the toggle order, the extra M-cycle and the pause length</do>
    <done>sequence table with one row citation per step and per clock domain</done>
    <why>derivation from named rows; the mechanism is a list, not a collapse</why>
  </analysis>
  <task id="7" model="opus" deps="6,5">
    <do>implement STOP and the pause from the sequence table</do>
    <test>speed-switch evidence table over age spsw-* and the speedchange tima/nr52 rungs</test>
    <done>differential clean on speedchange, lcd_offset and dma/*speedchange*</done>
  </task>
  <task id="8" model="opus" deps="7">
    <do>write the LCD-off speed-switch test ROM (source and build under roms/) and record the decision on the alignment shadow</do>
    <test>the ROM runs in the emulator and prints the grid it finds; the expected hardware value is left blank until captured</test>
    <done>ROM committed with a README saying it awaits a hardware run; README open-evidence table updated</done>
  </task>
  <task id="9" model="opus" deps="7">
    <do>v35 state translation and the STATE_VERSION bump</do>
    <test>irq_state_from_v35_runs_on: oracle states at 500 seeded instants in halt and retrigger ROMs; divergences only inside the documented windows</test>
    <done>savestate_migration passes with the new fixture</done>
  </task>
  <task id="10" model="sonnet" deps="8,9">
    <do>flip the default, delete the port paths and the switch, rewrite the Bus hook docs and phase.rs docs without upstream names; update docs/hardware-state/cpu-interrupts.md</do>
    <test>the full gate; the provenance check finds no upstream identifier in interconnect/ or cpu/</test>
    <done>gate green</done>
  </task>
</plan>
```

10 steps: 1 fable (recommended), 8 opus, 1 sonnet. Critical path
1 → 2 → 3 → 5 → 7 → 9 → 10.

## Risks and size

- This is the most coupled plan: `docs/hardware-state/cpu-interrupts.md`
  records fixes that scored `+13/−5` because two offsets had to move
  together. The differential guards against that, and it also means a
  cleaner model that is right on hardware but differs from today on an
  unobserved case will be rejected; such cases are logged, not adopted.
- Save states taken inside an acknowledge window cannot be translated
  exactly from flags alone.
- Size: **L**. About 600 lines in four files, plus 500 lines of tests.

## Implementation status

Implementation role, 2026-12-07. Code: `interconnect/speed.rs` (state
`IrqHaltStop`, acknowledge, halt wake and entry, write commit, save state) and
`interconnect/speed/stop.rs` (STOP and the speed switch); the PPU's
`lcd_half_dots` (`ppu/mod.rs`, counted in `Ppu::tick_half`, reset by the LCD
enable in `ppu/regs.rs`); the HALT entry's second half is the CPU's first
halted fetch (`cpu/execute.rs`, `Bus::pending_at_halt_prefetch`, since the
[De-bias](#de-bias-rom-source-analysis) of 2026-12-08). Save states: v40
(`docs/ui-state/save-states-and-link.md`). Tests:
`interconnect_tests/halt_entry.rs`, new cases in `interconnect_tests/speed.rs`;
`tests/oracle.rs` gains `oracle_irq_halt_stop` (the §Acceptance corpus) and
`oracle_irq_fuzz`.

### As built

- **Set points.** Each IF bit records whether it rose in the M-cycle just
  ticked and in which half: PPU dots by their clock step (cc 3-4 = second
  half), the timer by its reload substep (`TimerTick::late`), serial and the
  joypad at the M-cycle's end (both clocked on the divider's edge).
- **Acknowledge `A`.** One instant for every source and model, as
  [Analysis: task 2](#analysis-task-2) derives it: the clear ends in the first
  half of the M-cycle after the PC-low push (dot cell 2 after the push's
  sample in single speed, 1 in double speed), and a re-set of the acked bit
  up to it is consumed. PPU rises are placed against it to the dot. The timer,
  serial and joypad flags rise on the push M-cycle's divider edge, which
  comes before `A` on the CGB family and after it on DMG, so their rise in
  the next M-cycle is consumed on the CGB family only.
- **Write commit `W`.** An FF0F write (every model) and a CGB single-speed FF41
  write run the next M-cycle's first dot ahead and commit after it; the next
  M-cycle skips that dot.
- **Halt wake `L`.** DMG: bits that rose in the M-cycle's second half wait a
  cycle; CGB: every bit that rose in the M-cycle waits a cycle. The first
  check after the clock gates waits for every bit that rose in its M-cycle on
  DMG too ([HALT](#halt): `late_m0i{rq,nt}_halt_m0stat_scx3_{2a,2b}` [dmg08]).
- **HALT entry.** `IE AND IF` at the sample of `P`, every source, both
  speeds: what stood at HALT's fetch is taken there (`Bus::pending_halt_entry`,
  `Bus::halt_entry_rewind`), a rise inside `P` by the CPU's first halted
  fetch once `P` has ticked (`Bus::pending_at_halt_prefetch`), which then
  runs the halt bug or the dispatch onto the HALT. Until the
  [De-bias](#de-bias-rom-source-analysis) it was the fetch's `IE AND IF` plus,
  in single speed only, a projection of the next M-cycle's mode-0 rise.
- **STOP.** As the Specification, with the pause = `2^15` machine M-cycles
  after `F+1`; the switch timing, divider clear, VRAM / OAM DMA cases and
  KEY1 as below.

### Oracle findings that refine the Specification

Black-box `obs_trace` runs against probe ROMs (scripts and ROMs were scratch,
not kept); each was reproduced as found. The
[De-bias](#de-bias-rom-source-analysis) census later found rows for some
and changed three; each bullet says which.

- HALT entry looks ahead for the **mode-0** rise only, and only in single
  speed: a rise anywhere in `P` (every SCX) gives the halt bug / rewind; an
  LYC, OAM, VBlank or timer rise in `P`, or a double-speed mode-0 one, does
  not, and wakes through `L`. The mode-0 peek covers the LCD-on line too.
  **Replaced** (De-bias item 1): every rise up to `P`'s sample counts; no row
  has any but a mode-0 rise in `P`.
- The first wake check after the core clock gates (`P+1`) sees only bits that
  stood before it, on DMG too: a first-half rise in `P+1` wakes at `P+2`.
  Pinned by `halt/late_m0irq_halt_m0stat_scx3_{2a,2b}` and
  `late_m0int_halt_m0stat_scx3_{2a,2b}` [dmg08] (resume at 266, not 262), with
  the `_1` rungs bounding it to that one check ([HALT](#halt)).
- The speed switch's pause wakes on `IE AND IF` with **no** `L` lag (the
  Specification's "the check offset is the CGB `L`" does not hold). Pinned by
  age `caution/spsw-interrupts-cgbBC` / `-cgbE` (De-bias item 2).
- Entering double speed, `F+1` and `P1` run at single speed and the rest at
  double speed; a pause cut short still changes speed. With the LCD on the PPU
  and the cycle count take 2 dots at the release. Leaving, `F+1` already runs
  at single speed and the PPU is held one dot in `P2`.
- The divider clear lands at the end of `F+1` with its falling-edge check on
  the next M-cycle's step (`Timer::stop_div_reset_next_cycle`). An immediate
  switch clears at the end of the dispatch's first M-cycle (CPU CGB C) or of
  one extra new-speed M-cycle inside STOP (CPU CGB E **and the AGB**), with the
  check on the following step. Leaving, the frame sequencer takes no edge from
  the clear (`Apu::div_write_switching`; pinned, De-bias item 15); an
  immediate leave moved the APU grid like a paused one
  (`Apu::leave_double_speed`), an immediate enter did not. **Replaced**
  (De-bias item 12): an immediate switch moves neither the APU nor the PPU.
- VRAM DMA across the pause: entering, a block flagged in `F+1` copies from
  `P2` on with the clock gated (FF55 `80` OR the length) and the operand is
  kept; leaving, only `F+1`'s first half counts (old speed's clock) and the
  block waits for the release as a held block. The M-cycle after any pause
  takes no HBlank trigger. These match the case table above to the row.
  Since the rebase onto the VRAM DMA rederivation these cases are that
  engine's: STOP calls its STOP hooks (`vram_dma_stop_begin`,
  `vram_dma_stop_operand`, `vram_dma_stop_pause`, `vram_dma_pause_copying`,
  `vram_dma_unhalt`).
- LCD off: leaving double speed moves the CPU by 6 half-dots when the PPU's
  half-dot count since the last LCD enable reads 4, else by 2. The count runs
  on PPU half-dots with the LCD on (HALT and the pause included) and steps by
  4 at every switch except a full-length LCD-on leave. Unobserved by every
  row; reproduced because the oracle's cycle count and frame boundaries see it
  (README decision 5, default; De-bias item 7).

### De-bias: ROM-source analysis

Written 2026-12-08 in the implementation role. Every behaviour this plan took
from the oracle (the [Oracle-only behaviours](#oracle-only-behaviours)
table, task 2's [Still open](#still-open) list, the
[Oracle findings](#oracle-findings-that-refine-the-specification) and the
code comments marked oracle only) was switched off or moved in a scratch
build (one build, the variants chosen by an environment switch, since
removed) and the full gbtr census run (G1, as a `gambatte::` run and a
`--skip gambatte::` run, each under ten minutes) and diffed against an
unmodified run (7202 `pass` rows plus the harness's 2 `demo` rows). Where
several variants shared a run, each failing row was re-run alone per variant
(`examples/run_gambatte`, `examples/run_mooneye`) and its golden line
recomputed per variant. "Probe" variants panic on reaching a path, to list
the rows that reach it at all. Then the sources of the rows that broke were
read. [`interrupts-halt-stop/debias-census.tsv`](interrupts-halt-stop/debias-census.tsv)
lists every variant, the rows it breaks and the golden lines it moves
(golden runs DMG and CGB only, so `[CgbE]` / `[Agb]` rows never move it).

| # | Item | What pins it | Verdict | Change |
|---|---|---|---|---|
| 1 | HALT entry sees the mode-0 rise inside `P` only, single speed only | the mode-0 rows, two-sided; nothing pins the restriction | artefact | entry decided at `P`'s sample for every source and speed |
| 2 | Pause woken by `IE AND IF` with no halted lag | age `caution/spsw-interrupts-cgbBC` [Cgb], `-cgbE` [CgbE] | hardware, to the M-cycle | comments cite the rows |
| 3 | Halted wake on a timer / serial flag in double speed | `dma/hdma_late_m0unhalt_ds_1` [Cgb] (earlier wake fails it) | hardware, one-sided | none (spec's "no row" corrected) |
| 4 | Vector choice and a PC-low push into FF0F, double speed | nothing reaches them | undecided | none |
| 5 | CPU CGB E STOP timer edges (65 / 16 kHz) | age `spsw-tima-cgbE` [CgbE] | hardware edges; mechanism open | none |
| 6 | AGB on the CGB E path (immediate switch, carry reach) | nothing (no AGB row switches at once) | undecided | comment |
| 7 | LCD-off realignment, 2 / 6 half-dots, and its half-dot count | nothing (14 rows reach it) | artefact, kept (README decision 5) | none |
| 8 | Serial clocked through the pause | nothing | hardware by structure (die) | none |
| 9 | STOP outside a switch | nothing reaches it | undecided (Pan Docs only) | none |
| 10 | Armed STOP, IME clear, interrupt pending | nothing reaches it | undecided | none |
| 11 | Joypad flag: no set point, not consumed by the acknowledge | nothing (2 ROMs reach it) | artefact | flag folded on the divider edge |
| 12 | Immediate leave moves the APU grid, not the PPU | nothing | artefact | no move on an immediate switch |
| 13 | A pause cut short still changes speed | nothing | Pan Docs flowchart | none |
| 14 | Where in the pause the speed changes; the APU's 2 extra dots entering | the 15 `*ch1_duty0_pos6_to_pos7_timing*_2` rows, for the total only | totals hardware, split undecided | none |
| 15 | Leaving: no frame-sequencer edge from the divider clear | `speedchange{2,4}_ch2_nr52_1a`, `speedchange_ch2_nr52_ds_1a` | hardware | none |
| 16 | OAM DMA: `F+1` or `P1` moves a byte | settled in [oam-dma](oam-dma.md) De-bias 3 | hardware | none |
| 17 | VRAM DMA across the pause | the VRAM DMA engine's | out of scope ([vram-dma](vram-dma.md)) | none |

**1. HALT entry.** Variant *entry_none* (no look-ahead into `P`) breaks 13
rows: gambatte `halt/late_m0irq_halt_dec_scx{2,3}_2`,
`late_m0int_halt_m0stat_scx{2,3}_3a` [Dmg, Cgb], `late_m0int_halt_m0stat_scx3_3b`,
`late_m0irq_halt_m0stat_scx3_3b` [Dmg], age `halt/halt-m0-interrupt-dmgC-cgbBCE`
[Dmg, Cgb, CgbE]. Variant *entry_all* (the decision sees `IE AND IF` after
`P`'s tick: every source, both speeds) breaks nothing, golden same, mooneye
94/94; the probe of a rise inside `P` that the old decision missed fires on
no row of the census or the golden. What the ROMs measure:
`late_m0irq_halt_dec_scx2_{1,2}` take a mode-2 interrupt, enable the mode-0
source in the handler (IME now clear) and execute `halt; dec a` with A = 8 at
`$1034` / `$1035`: `out7` (halted, woken, one `dec`) against `out6` (halt
bug, two). `late_m0int_halt_m0stat_*` are the IME = 1 twins (`ei` before the
HALT, a `retnz` handler, STAT read at `$1064`: the return landed on the HALT
or after it). Age `halt-m0-interrupt` (verified DMG C, CGB B, C, E) runs
the same `halt; inc a` from line 10's mode-2 handler over SCX 0-7 after
`DELAY 44`: `2` (halt bug) for SCX 0-2, `1` for 3-7, so the entry sample is
placed to the dot on both families. Every row is a mode-0 rise. How the port
got there: the rows needed the decision one M-cycle ahead of HALT's own
fetch, and the old engine met them with a projection of the render's mode-0
interrupt, the only source it could project; no row exercised another
source, so the restriction never failed. Derived mechanism: the
specification's own rule, "the decision is taken at `P`'s ordinary read
sample" ([HALT](#halt)), which names no source; task 2's "HALT entry against
a `D`-clocked flag: by rule, `P`'s sample sees `D(P − 1)`" is the same rule.
It also explains the first gated check (the second bullet of the Oracle
findings): that check is `P`'s own sample over again, so the half-M-cycle
check starts at `P+2`. **Changed**, test first:
`a_rise_in_halts_prefetch_gives_the_halt_bug`,
`a_rise_in_halts_prefetch_returns_onto_the_halt` (`cpu/execute_tests/interrupts.rs`),
`halt_entry_sees_every_rise_up_to_its_prefetch_sample`,
`the_entry_decision_ends_when_the_clock_gates`
(`interconnect_tests/halt_entry.rs`). What stood at HALT's fetch keeps the
early decision (`Bus::pending_halt_entry`, `Bus::halt_entry_rewind`, now
plain `IE AND IF`); a rise inside `P` is read by the CPU's first halted fetch
(`Bus::pending_at_halt_prefetch`), which then runs the halt bug, or the
dispatch with PC back on the HALT. The PPU's mode-0 interrupt projection,
kept only for this decision, is deleted. Census identical, golden identical. Oracle differential:
the 11 `halt/late_m0i{rq,nt}_halt_*` ROMs with the mode-0 rise in `P` differ
on every model in one frame's step hash (the step boundary between HALT and
`P` now shows the CPU halted, the decision pending), the IME = 1 ones also
in one frame's M-cycle hash (`P` reads HALT+1, the prefetch, where the old
engine had rewound PC before `P` and read the HALT); frames, audio, memories
and cycle counts are identical over 20 frames on `dmg`, `cgb`, `agb`.
`oracle_irq_fuzz` differs on seeds 1 and 10 only. The first difference is
either that same step boundary (a mode-0 rise inside `P` with IME set: seed
1 on the DMG family and, CGB features off, on the CGB family) or a timer rise
inside `P`, which now keeps the HALT from being entered, so the dispatch runs
where the oracle halts (seed 10 on every model; seed 1 on `dmg0` and, CGB
features on, on the CGB family).

**2. Pause wake.** Variant *pause_lag* (the CGB halted lag applied to the
pause's check) breaks `spsw-interrupts-cgbBC` [Cgb] and `-cgbE` [CgbE], and
both golden lines. The ROM's timer cases restart a 262 kHz timer, enable only
its interrupt, `ei`, switch speed; the overflow lands inside the pause, whose
handler (`push de; ret`) reads DIV after `DELAY` 0, 6, 7: `0F`, `0F`, `10`,
then DIV `10`, TIMA `08` / `09` and IF `E0` after the switch. DIV is cleared
in `F+1` and the overflow sits at a fixed divider count, so the 6 / 7 pair
places the dispatch against the overflow to the M-cycle; a lag moves it a
whole M-cycle (4 divider counts). The port matched these rows. Verdict:
hardware, the M-cycle being all a divider-clocked flag gives (task 2's `D`).

**3. Double-speed halted wake on a divider-clocked flag.** Variant
*ds_halt_timer* (timer and serial bits seen by the double-speed halted check
in the M-cycle they are folded) breaks `dma/hdma_late_m0unhalt_ds_1` [Cgb] and
its golden line. The ROM enters double speed, runs a 4096 Hz timer with TIMA
= TMA = `FC` and only its interrupt enabled; the handler enables the LCD
(`_2`: one M-cycle later), sets a VRAM DMA source and destination, arms one
HBlank block, clears IF and HALTs with IME clear; the timer wakes it, a NOP,
then FF55 is read: `_1` `00`, `_2` `FF`. The wake M-cycle is placed against
the HBlank request to the M-cycle; the earlier wake turns `_1` into `FF`. A
later wake was not probed, so it is one-sided here; the single-speed
`tima/tc00_irq_{1,2}` rows pin the same whole-M-cycle CGB `L` two-sided.

**4. Double-speed dispatch order.** Variants *ds_vector* (the vector chosen
at `F+3`'s sample in double speed) and *ds_wif_a* (a double-speed PC-low push
into FF0F sets the acknowledged bit after the clear) break nothing, golden
same; their probes find no double-speed dispatch whose vector differs
between the two samples and no double-speed push into FF0F. The code applies
the single-speed order at both speeds, one rule with no speed arm.
Undecided; task 2's "Still open" ROMs would settle it.

**5. CPU CGB E STOP timer edges.** Variant *cgbe_reach* (CPU CGB E with CGB
C's carry reach) breaks `spsw-tima-cgbE` [CgbE]. The ROM (verified pass on
CPU CGB E, fail on B, C and DMG) restarts the timer, waits `DELAY n` and
switches, reading TIMA after a second delay, for each tap; on E the 65 kHz
and 16 kHz immediate increments need `DELAY 6+1` / `14+1` where B/C need 6 /
14, while the 4 kHz and 262 kHz edges are shared. Edges hardware, two-sided
across revisions; the carry-reach mechanism (`Timer::stop_div_reset`) is
read off the DMG die's ripple counter and fitted to E with one constant per
revision; no CGB E die. No change.

**6. AGB on the CGB E path.** Variant *agb_c* (the AGB on CPU CGB C's
immediate switch and carry reach) breaks nothing; the probe finds no `[Agb]`
row taking an immediate switch. Undecided; `Ppu::later_revision` keeps one
grouping for every revision split (the wilbertpol `-C` captures cover the
AGS, not CPU CGB C). The comment no longer calls it the oracle's.

**7. LCD-off realignment.** Variant *lcdoff_0* (no realignment at all on an
LCD-off leave) breaks nothing, golden same (the README's probe forced only
the 6-half-dot arm off). Its probe lists the rows that reach it: count 4 in
age `spsw-div`, `spsw-tima-cgbBC`, `spsw-tima-cgbE`, `spsw-ch2-lc-delay`,
same-suite `channel_3_and_glitch` and gambatte
`speedchange2_lcdoff2_m2int_m3stat_scx{3,4}_{1,2}`, count 0 in age
`oam/oam-write-cgbBCE`. Each turns the LCD on again before it reads anything
on the dot grid, and the enable re-anchors the PPU to the enabling write
([LCD off](#lcd-off)); the realignment moves only the emulator's T-cycle count
and the idle PPU's half-dot phase, not the divider or the APU. Artefact of
the old engine's cycle count; kept as README decision 5 has it (the user's).

**8. Serial in the pause.** Variant *serial_pause* (serial frozen in the
pause) breaks nothing, golden same. On the die the serial clock is the
divider's 16384 Hz tap (sheet 6, `CALY`), and the divider runs through the
pause (spec item 6, `spsw-tima` TEST_DS_IF), so a running serial clock is the
die's structure. No change.

**9-10. STOP outside a switch; the IME-clear pending switch.** The probes
find no row executing a STOP outside an armed switch and none executing an
armed one with IME clear, no EI pending and an interrupt pending (the
`ei; stop` of `spsw-interrupts` has IME pending, the flowchart's IME = 1
row). Variant *stop_plain_noskip* (no operand M-cycle) breaks nothing, golden
same. Undecided; Pan Docs' flowchart only.

**11. Joypad flag.** The flag was OR-ed into IF at the M-cycle's end with no
set point, and the acknowledge consumed nothing of it. Variant *joy* (folded
with the serial bits, consumed on the CGB family) breaks nothing, golden
same, mooneye 94/94. The probe finds joypad interrupts in little-things
`tellinglys` [Dmg, Cgb] (it seeds an entropy check from LY at each joypad
interrupt) and `rtc3test` (three subtests, both models: menu input); neither
times the interrupt to the M-cycle. Die: the joypad flag passes four
flip-flops on the 1 MHz clock (sheet 2: `BATU`, `ACEF`, `AGEM`, `APUG`,
`ASOK`), a divider-edge flag like the timer's and serial's, which task 2
derives the acknowledge and halted-check orders for. Artefact. **Changed**,
test first (`joypad_flag_is_set_on_the_divider_edge`,
`interconnect_tests/irq.rs`): the joypad bits fold with the serial bits at
the M-cycle's end and the CGB acknowledge consumes their re-set as it does
the timer's and serial's. Census, golden and every oracle differential
unchanged (no harness presses a button there).

**12. Immediate switch and the APU grid.** Variant *apu_imm_leave* (no
`Apu::leave_double_speed` on an immediate leave) breaks nothing, golden same.
Re-measured on the clean-room APU before the merge: census identical, golden
same, the 12 CPU CGB C PCM12 cases the APU's fifth round is about unchanged
(their ROMs write IE = 0 before every `stop`, so each of their switches
pauses). The only rows switching at once are `spsw-interrupts`' "immediate
interrupt" cases, which turn the sound off and read DIV, TIMA and IF only.
The PPU and the APU run on one clock (Pan Docs KEY1: the LCD controller and
all sound timings "keep operating as usual" in double speed; [apu](apu.md)
"Clock tree", and "Analysis: task 3", "The mechanism" item 1: a leave's dot
is the CPU's machine-cycle ends slipping against the master clock, the slip
the PPU takes too), and an immediate switch holds the PPU no dot, so moving
the APU alone split the two. `LEAVE_EXTRA_DOTS` comes from K2, measured on
paused switches only. Artefact. Whether an immediate leave slips both by a
dot is decided by no row; a capture of PCM12 or STAT after a switch taken
with an interrupt pending would settle it. **Changed**: an immediate switch
moves neither. Pinned by `the_apu_takes_no_dot_from_a_switch_without_a_pause`
(`interconnect_tests/speed.rs`): it reads the APU's master-clock dot count
(`Apu::dots`, test only) across `stop` and the 10 M-cycles after it, and
finds exactly 2 dots per double-speed and 4 per single-speed M-cycle for a
switch at once in both directions, and one dot fewer for a leave through
the pause; given the paused leave's shortening, the immediate leave reads 39
dots where 40 are due. Census and golden identical; the
oracle differential differs in the audio hash of `spsw-interrupts-cgbBC` /
`-cgbE` on `cgb`, `cgbe`, `agb` and of `oracle_irq_fuzz` seeds 3, 12 and 13
with CGB features on, on the same three models, in their audio hash only
(unmodified `rederive`, which has the call, matches the oracle in all of
them).

**Item 12, specification for the replacement unit test (behaviour only;
session attack-ihs).** Task B2.1s of `docs/rederivation/attack-meta-prompt.md`,
from the B0a ruling. No stubs: the session writes one unit test and changes
no emulator behaviour.

An armed CGB speed switch (CGB mode, KEY1 bit 0 set) that STOP executes
while `IE AND IF` is non-zero takes no pause: the CPU runs at the new speed
from the M-cycle after STOP's fetch (interrupts-halt-stop.md, "Armed,
interrupt pending, IME = 1"; age `speed-switch/caution/spsw-interrupts-cgbBC`
and `-cgbE`, the "immediate interrupt" rows). Across such a switch, in
either direction, the APU's clock advances by exactly the dots of the
machine cycles that run: 2 for each double-speed M-cycle, 4 for each
single-speed one. No dot is added or removed, so the APU keeps its phase
against the CPU's machine-cycle ends, as the PPU does (this tree holds the
PPU no dot in a switch without a pause).

A switch with a pause is unchanged and is not yours: entering, its first
double-speed M-cycle runs 2 dots long for the APU; leaving, the first
M-cycle after the leave runs 1 dot short (docs/rederivation/apu.md K1, K2:
65548 and 131077 real dots; `ENTER_EXTRA_DOTS`, `LEAVE_EXTRA_DOTS`).

Why (read these yourself and cite them in the test's doc comment):
- Pan Docs `CGB_Registers.md`, "FF4D — KEY1/SPD": in double speed "the
  following will keep operating as usual: LCD Video Controller, HDMA
  Transfer to VRAM, All Sound Timings and Frequencies". The LCD and the APU
  run on one undivided clock.
- Pan Docs `Audio.md`: "The length of APU ticks is not affected by CGB
  double speed".
- docs/rederivation/apu.md, "Clock tree" (die sheets 1, 9, 15, 20: every
  APU clock is a divider of the master clock) and "Analysis: task 3", "The
  mechanism", item 1: a paused leave's dot is the CPU's machine-cycle ends
  moving one dot against the master clock, the same slip the PPU takes;
  docs/hardware-state/apu.md, "The APU keeps real time through a speed
  switch": the APU's pause values equal the PPU's.
- So the APU takes at a switch exactly the slip the PPU takes. Whether a
  switch without a pause slips both by a dot is decided by no row:
  docs/hardware-state/line-start-timeline.md (no captured row switches with
  an interrupt pending and the LCD on); the age `spsw-interrupts` ROMs
  (sources in ~/.cache/slopgb-test-rom-src/age-test-roms/src/speed-switch/caution/)
  turn the sound off and read DIV, TIMA and IF only. Say this in the test's
  comment: the test pins the APU to the PPU, and what would settle the
  direction is a capture of a channel's PCM12, or of STAT, after a switch
  taken with an interrupt pending.

**13. A pause cut short.** Variant *pause_cut_nospeed* (a cut pause keeps the
old speed) breaks nothing, golden same: `spsw-interrupts` reads only
divider-based values after its cut pauses. The flowchart's node "HALT
entered, DIV reset, speed changes … exits by itself after about `0x20000`
T-cycles unless an interrupt comes first" has the speed change regardless.
Pan Docs, no row; no change.

**14. The split of the pause.** Variant *split_enter* (entering, `P1` at
double speed and the PPU given the 2 dots back at the release) breaks the 15
`speedchange{,2,3,4,5}{,_nop}_ch1_{,nr4init_}duty0_pos6_to_pos7_timing{,_nop,_ds,_nop_ds}_2`
rows and their golden lines, the same 15 as variant *ds_lag* (no 2 extra
APU dots on the first double-speed M-cycle), plus the golden line of
`spsw-ch2-lc-delay`. Each pair triggers channel 1 at duty 12.5 % and a high
frequency, switches speed, waits a fixed loop and modulates NR12 with a
retrigger; `_1` and `_2` differ by one NOP and hear the duty position at 6
(silent) or 7 (sound). They fix the APU's dot count across the switch, as
the STAT rows fix the PPU's (`D↑`) and the DIV rows the divider's. Any split
keeping the three totals is the same to every row; the code's (`F+1`, `P1`
at single speed, the APU's 2 dots in `P2`, the PPU's at the release) is one
of them. Totals hardware, split undecided. No change.

**15. Frame sequencer at the leaving clear.** Variant *fs_edge* (a leaving
STOP's clear takes the ordinary DIV-write edge) breaks
`speedchange2_ch2_nr52_1a`, `speedchange4_ch2_nr52_1a`,
`speedchange_ch2_nr52_ds_1a` and their golden lines. Each starts channel 2
with length 14 (NR21 `32`, NR24 `C7`), enters and leaves double speed, waits
and reads NR52: `1a` `F2` (still on) against `1b` `F0` one M-cycle later. An
extra length clock from the clear ends the channel early. Hardware; the
mechanism is the APU plan's (`Apu::div_write_switching`).

**16-17.** OAM DMA in the pause: [oam-dma](oam-dma.md) De-bias 3
(`oamdma_late_speedchange_stat_2`, `oamdmasrcC0_speedchange_readC000`).
VRAM DMA across the pause: the VRAM DMA engine's hooks, whose oracle-only
parts are marked in `interconnect/hdma.rs`; not re-probed here.

Not probed: the CGB acknowledge and halt rules on CPU CGB E and the AGB
(task 2: the hwtests are `cgb04c` only).

**Oracle differential after the changes** (`SLOPGB_ORACLE` = the tag's
`obs_trace`): `oracle_corpus`, `oracle_fuzz` and `oracle_irq_fuzz` also
differ on `dmg0` for every case at frame 0's VRAM hash, the post-boot tile
`$19` (no ® on the DMG0, `interconnect/boot.rs`), which predates this work;
`oracle_save_state` passes. `oracle_irq_halt_stop` was run over the age ROMs
and `halt/late_m0` only (the whole corpus exceeds the ten-minute limit here);
its remaining families are the parent's G8.

Exempt: `oracle_irq_halt_stop`, `oracle_irq_fuzz` and `oracle_oam_dma_fuzz`
skip these cases by exact signature (`EXEMPT` in
`tests/oracle/interrupts_halt_stop.rs`) and fail if one starts to match.
Item 1: the 11 `halt/late_m0` ROMs, age `halt-m0-interrupt` and fuzz
seeds `irq_seed1_0`, `irq_seed1_1` and `irq_seed10_0` on every model, each
difference one HALT-entry step of the two shapes `entry_step` checks (the
HALT entered here, or `P`'s dispatch returning onto the HALT where the
oracle halts), the comparison resuming from the oracle's state after each.
Item 12: `spsw-interrupts-cgbBC` / `-cgbE` and `irq_seed3_1`, `irq_seed12_1`,
`irq_seed13_1` on the CGB family, and 21 `oracle_oam_dma_fuzz` cases (seeds
1, 9, 10, 12, 13 and 15 on the CGB family, seed 5 on `cgbe` / `agb`, seed 8
on `cgb`; their `KEY1 ; stop` rounds run with the timer flag set), only the
audio hash differing. Counts: 218 cases exempt: item 1, 182 (the 11 `halt/late_m0` ROMs and
`halt-m0-interrupt` on 8 models each, 88 + 8, 24 fuzz, and the 62 below); item 12,
36 cases on it alone (6 + 9 + 21); the 27 CGB-family cases of the 62 carry it
too (counted under item 1).

Item 1, third shape (`oracle_oam_dma_fuzz`): the 62 cases of seeds 0, 2, 3,
4, 7, 11 and 14 on every model, seed 6 on the CGB family, seed 5 on `cgb`
and seed 8 on `cgbe` / `agb`. At each `xor a ; ldh (FF0F),a ; halt ; nop`
round with IME clear, a timer flag rises between the HALT's fetch and `P`:
`P`'s sample sees it (rule: a sample sees `D(P - 1)`, "HALT entry against a
`D`-clocked flag"), so this tree does not enter the HALT, and the oracle's
halted check, one M-cycle behind, misses it and stays halted through `P`.
The bus records, registers and T-cycles are equal; the one step state's HALT
bit differs (`entry_step`'s `Shape::NotEntered`), and the frame's `F` line
differs only in `steps=`. No hardware row has a divider-clocked rise inside
`P`; a timer version of `halt/late_m0irq_halt_dec_scx2_{1,2}` would settle
it. A case lists every item it shows (`EXEMPT`; seed 11 on the CGB family
also takes the OAM DMA item 7 from `oam_dma_exempt`) and fails when one is
never seen. A frame's `F` line may differ only in `steps=`, the fields of the
case's other items (`au=`, `oam=`), and `mc=` where the HALT entered here
and `P` read the HALT's address again. A dispatch taken a step apart (the
second shape) sends the program down a different path, which the frame's
fields cannot tell from another difference: the case instead compares this
tree's frame from the start of the differing step on its own state with its
frame from the oracle's state saved at that instant, and they must be equal
but for the case's other items' fields. The seed-11 OAM exemption failed "beyond its
signature" at B2.2 because these HALT-flag steps came with its `oam=` hash.

**Commands relied on** (this clone, offline, `CARGO_TARGET_DIR=target/debias`):

- Census: `SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=<tsv> <gbtr test binary> gambatte::`
  and `… --skip gambatte::` (run from `crates/slopgb-core`), sorted and
  diffed against the unmodified tree's run: identical after the changes
  (7202 `pass` + 2 harness `demo` rows; `golden_fingerprint` passes).
- Per-row attribution: `cargo run -p slopgb-core --example run_gambatte -- <rom> cgb`,
  `--example run_mooneye -- <rom> <model>`; golden lines recomputed per
  variant with a scratch example copying `tests/gbtr/golden.rs`'s
  fingerprint (since deleted).
- `SLOPGB_REQUIRE_ROMS=1 cargo test -p slopgb-core --lib` (1181 pass),
  `--test mooneye` (94 functions pass) and the other integration targets;
  `provenance_allowlist_is_exact` fails here only on two sandbox files
  (`.claude/settings.local.json`, a read-denied placeholder for
  `docs/hardware-state/floor-history.md`); `doc_symbols` cannot run here (the
  same placeholder), so every name the section cites was grepped instead.
- `cargo test -p slopgb --bins`: 794 pass with `HOME` pointed at an empty
  directory; with the user's real config one test
  (`recovery_save_state_restores_a_crashed_session_and_clears_on_clean_quit`)
  fails on its settings, unrelated to the core.
- `SLOPGB_ORACLE=~/.cache/slopgb-oracle/obs_trace cargo test -p slopgb-core --test oracle -- --ignored --exact <test>`
  for `oracle_corpus`, `oracle_fuzz`, `oracle_save_state`, `oracle_irq_fuzz`
  and `oracle_irq_halt_stop` with `SLOPGB_ORACLE_FILTER=age-test-roms` and
  `=halt/late_m0`; local `obs_trace` against the oracle's, field by field,
  over 20-40 frames for the HALT-entry rows.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.

### Save states

v40 writes 4 bytes (run-ahead steps and their IF rises, first-gated flag,
deferred clear) and the PPU's 1-byte count. v38 (the pipeline's layout) and v39 (the VRAM DMA
engine's) hold this plan's fields as v36-v37 do, v39's block without the
gate.

- **Interconnect block, v36-v38** (7 bytes; meanings read off oracle v36
  states at a HALT that holds, one that does not and an immediate switch):
  byte 1 is IF as HALT entered, non-zero only at the boundary after `P` (on
  DMG with bit 7 set, so always non-zero there): the first-gated flag; byte 2
  the HBlank-DMA gate, handed to the VRAM DMA engine
  (`read_vram_dma_halt_byte_v38`); byte 3 the deferred divider clear. All
  three convert exactly on DMG; on the CGB family a HALT entered with IF = 0
  leaves byte 1 zero, and the flag it would set is not read there. Bytes 0
  and 4-6 are dropped: byte 0 was seen holding a bit that rose in the M-cycle
  just ended (here the next M-cycle's check sees such a bit with nothing
  carried), byte 4 a small count (0, 1, 2 or 4) with no counterpart here,
  bytes 5-6 zero in every probe. No v36 state holds a write commit's run-ahead dot
  (none was found after FF0F writes), so a state saved right after one
  resumes without it.
- **Interconnect block, v39** (6 bytes): v38's without byte 2.
- **Interconnect block, v1-v35.** Read by the frozen layout ([Frozen
  save-state layouts (old versions)](#frozen-save-state-layouts-old-versions)):
  the fixed head (v1 2 bytes, v19-v27 32, the others 33), the three
  `opt<u8>` instants walked by their tags, then the fixed tail (v1 3 bytes,
  the others 4). From the head, as v36-v38's bytes 1-3 convert: byte 1, the
  HALT-entry snapshot, sets the first-gated flag from v25; byte 31, the
  HBlank-DMA gate, goes to the VRAM DMA engine from v26; byte 32, the
  pending divider clear, is the deferred clear from v28.
  `irq_block_fixtures_restore_and_agree_per_save_point` loads the 36
  fixtures of `tests/savestate_fixtures/irq/` and applies their README's
  checks; dropping any one of the three conversions fails its pinning
  fixture (`v27-halt_gate`, `v27-hdma_gate`, `v28-stop_div`), and the
  fixed-length skip failed `v01-edges` (an instant present).
- **PPU, every version below 40.** One byte after `dhalf`'s retired
  neighbour (v2 on): the count the LCD-off realignment reads, kept. Two
  retired flags further on, v1 included: the late-halt tag of a line-start
  STAT rise (after `pending_if`) and the mode-0 rise flag (after
  `lyc_interrupt_line`); nothing here holds them across a step boundary.

`oracle_save_state` (96 instants) loads the oracle's v36 states and tracks it
for 30 frames.

### Frozen save-state layouts (old versions)

Parent-side record (2026-12-08), read off the writers of the last commit of
each version (`docs/ui-state/save-states-and-link.md` § Format versions; v2's
BGB-UI-line variant has v1's layout). It covers the stream bytes of this
plan's state in every older version: the interconnect's span between IE and
the OAM DMA portion, and three places in the PPU block. Encodings: `u8`;
`bool` one byte, 0 or 1; `u16` / `u32` / `u64` little-endian; `opt<u8>` a
tag byte, 0 (absent, nothing follows) or 1 followed by the `u8`. The v40 state
named in the last column: the run-ahead steps and their IF rises, the
first-gated-M-cycle flag, the deferred divider clear (the interconnect's four
bytes) and the LCD half-dot count (the PPU's). Any
v40 state an older stream does not set keeps the fresh machine's value; no
older stream holds a run-ahead step or its rises, so those two stay 0.

**Interconnect span** (right after IE; from v30 IE follows the cart bus byte
and its `u64` stamp):

| Versions | Bytes | Layout (byte: width, meaning) |
|---|---|---|
| v1 | 8 + 0-3 | 0: `u8` second-half IF bits; 1: `u8` second-half STAT bit (line-0 OAM rise); 2, 3, 4: `opt<u8>` OAM/VRAM unblock, palette unblock, FF41 mode-bit flip instants; then `u8` acknowledged bit, `u8` M-cycle window, `u8` dot window |
| v2-v18 | 40 + 0-3 | 0: `u8` second-half IF bits; 1: `u8` HALT byte A; 2-9: `u64`, 10-13: `u32`, 14-21: `u64`, 22: `bool`, 23-30: `u64` (clock stamps); 31: `u8` HALT byte B; 32: `u8` second-half STAT bit; 33-: the three `opt<u8>` instants; then `u8` acknowledged bit, `u8` M-cycle window, `u8` dot window, `u8` latched squash |
| v19-v27 | 39 + 0-3 | v2-v18 without byte 32: the instants start at byte 32 |
| v28-v35 | 40 + 0-3 | v19-v27 with byte 32 the pending divider clear (`u8`); the instants start at byte 33. The last v35 writer leaves the first and third instants absent; the palette unblock instant stays live through v35 |
| v36-v38 | 7 | 0: second-half IF bits; 1: HALT byte A; 2: HALT byte B; 3: pending divider clear; 4: acknowledged bit; 5: M-cycle window; 6: dot window |
| v39 | 6 | v36-v38 without byte 2 (HALT byte B is the VRAM DMA portion's from v39): 2: pending divider clear; 3-5: the acknowledged bit and windows |

The option fields make the span's length depend on its content: a reader
walks the three tags, it never skips a fixed count. Meanings, and what a v40
reader sets:

| Field | Meaning | v40 |
|---|---|---|
| second-half IF bits | the IF bits the last M-cycle raised in its second half (the timer's reload, and on the DMG the line-start OAM pulse and a second-half mode-0 rise; on CGB every STAT and VBlank rise of the M-cycle), which that M-cycle's halted check did not see. Rewritten at the start of every M-cycle's tick, before any check reads it, so dead at an instruction boundary | nothing |
| second-half STAT bit (v1-v18) | the STAT bit a line-0 OAM rise set in the last M-cycle's second half, hidden from that M-cycle's interrupt sample | nothing |
| HALT byte A | v2-v5: a mode-0 halt-wake hold count of the alternative clock mode (0 in the default one). v6-v24 and early v25: 0 (nothing sets it). Late v25-v37 (DMG only; 0 on CGB): the HALT-entry IF snapshot, `0x80` OR the IF bits standing when the core clock gated at the end of `P`; the next halted check (`P+1`) wakes only on those bits | v25-v39: the first-gated flag = byte ≠ 0. On CGB the flag is redundant with `L` (a bit that rose in `P+1` waits a cycle anyway), so 0 there is exact. v2-v24: nothing |
| HALT byte B | v2-v5: a one-shot LY back-date (dots) after a mode-0 halt wake, alternative clock mode only. v6-v24 and early v25: 0. Late v25-v37 (CGB): the HBlank-DMA gate, in M-cycle ends: set to 2 by a HALT that did not hold with IME = 0 (an interrupt pending), and from v27 to 1 at the end of a switch's pause; stepped down at each M-cycle's end; the M-cycle that starts with it at 1 takes no HBlank trigger | v26-v38: handed to the VRAM DMA engine (`read_vram_dma_halt_byte_v38`), which drops it. v2-v25: nothing |
| clock stamps (v2-v35) | the earlier engine's deferred-commit clock: an acknowledge deadline, a wake skew, the machine T-cycle, a VRAM-DMA request flag at a deferred write, a mode-0 wake-visibility deadline | nothing |
| pending divider clear (v28-v39) | M-cycles until the divider clear of a switch taken with an interrupt pending (no pause); stepped at each M-cycle's end, the clear on reaching 0 | the deferred clear = byte |
| the three instants (v1-v35) | the eighth of the last M-cycle at which the OAM/VRAM block, the palette block and the FF41 mode bits flipped at mode 3's end; absent when none flipped in it. Reset at every M-cycle's start | nothing (walk the tags) |
| acknowledged bit, windows | the bit the last acknowledge cleared and the M-cycles / dots left in which a re-set of it is consumed | nothing (the windows close inside the dispatch's step) |
| latched squash (v2-v35) | the timer/serial squash of the earlier engine's deferred M-cycle; 0 in the default clock | nothing |

"Dead at an instruction boundary" is measured as well as read off the code:
over 20 001 step boundaries of the `halt_gate` fixture ROM on the v18 and the
v37 build, no acknowledge window and no IF-group halt flag was open, and the
second-half IF bits were set at 115 of them, none of 100 tested changing what
the build does in the next 2000 steps when zeroed in the stream.

In v2-v5 the two clock-mode flags (interconnect, before the double-speed flag,
and PPU) say whether the alternative clock wrote the stamps and HALT bytes; the
v40 reader drops them either way. A HALT byte that only a v2-v5 stream in
the alternative clock made non-zero is carried unchanged by later builds that
loaded it (nothing rewrote HALT byte B before v25), which is why v2-v24 are
dropped, not converted.

**PPU block.** Three places, after the LCD-enabled byte, the line (`u8`)
and the line dot:

| Versions | After the line dot (`u16`) | After the pending-IF byte | After the LYC line (`bool`) |
|---|---|---|---|
| v1 | nothing | `bool` late STAT flag, `bool` IF-group halt flag, then the line-rendered flag, the mode-0 source flag, a retired mode-0 dot flag, `bool` mode-0 halt flag, then the three access flags | (no LYC line; the mode-0 halt flag sits as listed) |
| v2-v4 | `u8` half-dot phase, `u16` retired, `u8` count, `u16` retired | `bool` late STAT flag, `bool` IF-group halt flag | `bool` ×2 clock-mode flags, `bool` mode-0 halt flag |
| v5 | as v2-v4 | as v2-v4 | `bool` ×2 (a clock-mode flag, the eager-value flag), `bool` mode-0 halt flag |
| v6-v18 | as v2-v4 | as v2-v4 | `bool` mode-0 halt flag |
| v19-v35 | as v2-v4 | `bool` IF-group halt flag | `bool` mode-0 halt flag |
| v36-v39 | `u8` half-dot phase, `u8` count | `bool` IF-group halt flag | `bool` mode-0 halt flag |

- **Count:** the LCD alignment count, mod 8: +2 per dot with the LCD on, 0 at
  the LCD enable, +4 after every switching pause; leaving double speed with
  the LCD off moves the CPU 6 half-dots when it reads 4, else 2. v40: the LCD
  half-dot count = byte AND 7, v2-v39 (v1 has none: fresh value). The
  half-dot phase before it is 0 at every instruction boundary.
- **IF-group halt flag:** the STAT bit the PPU's last dot raised was a
  second-half rise (DMG halt-late mask). **Mode-0 halt flag:** that bit came
  from the mode-0 rise. The interconnect drains both on every completed dot,
  so both are 0 at an instruction boundary. v40: skip; mind that in v2-v5 the
  mode-0 flag follows the two clock-mode flags.
- **Late STAT flag (v1-v18):** not this plan's (already skipped).

**The first reader against these layouts** (the implementation commit before
its fix, when this plan's layout was v38):

- Interconnect: v1 reads none of its 8-11 bytes; v2-v35 skip a fixed 40
  (v19-v27: 39) bytes where the span holds 40-43 (39-42), so a state with an
  instant present reads the OAM DMA portion and everything after it 1-3 bytes
  early; v25-v35 drop the snapshot, the gate and the divider clear; v36-v37
  drop the snapshot.
- PPU, v2-v35: 3 bytes skipped where the count is 1, so the bytes up to the
  pending-IF byte read 2 late; the IF-group flag, not skipped, leaves the
  rest 1 late up to the LYC line, where the unskipped mode-0 flag realigns
  it; the count is dropped. v1: neither flag is read, the block ends 2 bytes
  short.

Fixtures: `crates/slopgb-core/tests/savestate_fixtures/irq/` (its README
lists them and what a loader test checks). Each `sensitive=yes` field there
changes, when zeroed in the stream, what the build that wrote it does in the
next 2000 steps.

### Open

- Task 8 (the LCD-off test ROM), task 9's 500-instant cross-version measure,
  task 10 (default flip is moot: no port remains; `docs/hardware-state/
  cpu-interrupts.md` still describes the port).
