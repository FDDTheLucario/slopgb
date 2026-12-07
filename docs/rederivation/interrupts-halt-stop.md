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

## What is ported today

| Mechanism | Where | From | Class | Probe (2026-12-07) |
|---|---|---|---|---|
| Acknowledge swallows a re-set of the acked timer/serial bit: one machine tick on CGB/AGB, none on DMG | `interconnect/speed.rs:77-87`; `interconnect.rs:273-293`; `interconnect/tick.rs:12-22, 55, 60, 95` | `updateTimaIrq(cc + 2 + isCgb())`, `updateSerial(cc + 3 + isCgb())` quoted | **gambatte**, derived | off: 4 rows fail, all `[Cgb]`: `tima/tc00_irq_late_retrigger{,_ds}_2`, `serial/start_wait_trigger_int8_read_if{,_ds}_2` |
| Acknowledge swallows a STAT/VBlank rise for 2 dots (1 in double speed) | `interconnect/speed.rs:62-76`; `interconnect/tick.rs:110-120` | SameBoy "clears IF two T-cycles into the push" at one site, gambatte `lcd_.update(cc + 2)` at two others | derived, attribution inconsistent | off: 13 rows fail (7 ROMs: `irq_precedence/late_m0irq_retrigger*_2`, `ly0/lycint152_lyc{0,153}irq_late_retrigger_2`, `lyc153int_m2irq_late_retrigger_2`, `m1/lycint143_m1irq_late_retrigger_2`, `m1/lycint_vblankirq_late_retrigger_2`) |
| FF0F (all models) and FF41 (CGB single speed) writes commit one dot into the next M-cycle | `interconnect/bus.rs:64-99`; `interconnect/tick.rs:71-79`; `interconnect.rs:195-200` | SameBoy `GB_CONFLICT_WRITE_CPU` | derived | not probed (rows cited: `m2int_m0irq_scx3_ifw_{2,4}`, `lycint152_lyc153irq_ifw_2`, `m0enable/lycdisable_ff41_2`; none for the double-speed arm) |
| Halt wake misses second-half IF commits (the interconnect's late mask, the timer's `late`) | `interconnect/speed.rs:30-53`; `interconnect.rs:232-237`; `timer.rs:39-48, 148` | SameBoy `GB_cpu_run` (DMG samples mid-cycle) | derived | not probed; rows cited |
| DMG halt-late masks for the line-start OAM pulse and a second-half mode-0 rise | `interconnect/tick.rs:147-163`; `ppu/stat_irq/reclock.rs:181-216` | row-derived, SameBoy named for the line-0 exception | clean with one source-only arm | off: 78 census rows fail and mooneye `acceptance_ppu`, `intr_2_timing` |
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

**Task status.** Task 2 (deriving `A`, `W`, `L` as one instant per family)
is marked fable-recommended and is not attempted:
[Acknowledge instant A](#acknowledge-instant-a) lists its evidence and what
it needs. `W` and `L` are stated as the line-start timeline already derived
them for the PPU sources; their extension to the timer and serial sources is
part of task 2. Task 6 (the STOP sequence in T-cycles, with its rows) is done
here: [STOP](#stop).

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

**Write commit `W`** (FF0F and FF41), from line-start-timeline.md D3:

| | DMG | CGB single speed | CGB double speed |
|---|---|---|---|
| a write is effective at | `[0, 1)` after `p_s` | `(1, 2]` after `p_s` | `(0, 1]` after `p_s` |
| a rise on the commit instant | the rise wins | the rise wins | not reached |
| bracketing rows (both sides) | `m0enable/disable_scxN_{1,2,3}` [dmg08]: too late from 258 at SCX 0-2, from 262 at SCX 3-5 | `m0enable/disable_scx{0,1}` [cgb04c] (STAT, `(1, 3)`) and `m2int_m0irq/m2int_m0irq_scx{3,4}_ifw_{1,2}` (IF, `(0, 2)`) | `m0enable/disable{,_scx5}_ds_{1,2}` (STAT) and `m2int_m0irq/m2int_m0irq_scx{3,4}_ifw_ds_{1,2}` (IF) |

The plan's "gap for the double-speed FF0F arm" is closed by
`m2int_m0irq_scx{3,4}_ifw_ds_{1,2}` (`cgb04c_out2` / `out0`: the SCX-3 rise at
`(257, 258]` survives a clear sampled at 255 and is removed by one sampled at
257; SCX 4 the same two dots later). The DMG FF41 write additionally enables
every source for an instant (D4, Pan Docs "STAT bug"): that glitch belongs
to the STAT plan, its instant is this `W`. The commit against the timer and
serial bits (`tima/tc00_irq_ifw{,_ds}_*`) is the same `W` against those
sources' set instants: task 2.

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
  push; none set (the push wrote IE): PC = 0000 and nothing is acknowledged
  (mooneye `ie_push`). The dispatch clears IME.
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
| `tima/tc00_irq_late_retrigger_{1,2,3}` | `E4` both models | `dmg08` `E4`, `cgb04c` `E0`; `_3` `E0` both | timer reload (task 2) |
| `tima/tc00_irq_late_retrigger_ds_{1,2}` C | `E4` | `E0` | timer reload, DS |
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

Status: every family is pinned two-sided by its own rung pair; the instant
itself is **not derived here** (task 2, fable recommended). What task 2
needs: for each pair, the check sample `p_s` of `F` of the forced dispatch (the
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
`P`'s sample missed wakes the CPU one M-cycle after `P` at the earliest
(CGB: the whole-M-cycle check; DMG: the half-M-cycle check of the M-cycle
after `P`). The same `L` predicts, with no further constant:

| Rows | DMG | CGB |
|---|---|---|
| OAM, lines 1-143: gbmicrotest `int_oam_halt` 148 vs int_oam_nops 147; `halt/noime_m2irq_m0stat_{1,2}` | wake one M-cycle after the running dispatch | same boundary |
| LYC: gbmicrotest `int_lyc_halt` = int_lyc_nops = 153; `halt/lycirq_m2stat_{1,2,3}` | wake = running | one M-cycle later (`_2`: `dmg08_out2_cgb04c_out3`) |
| VBlank: gbmicrotest `int_vblank{1,2}_halt` = `_nops`; `halt/m1int_ly_{1,2,3}` | wake = running | one M-cycle later (`_2`: `dmg08_out90_cgb04c_out91`) |
| mode 0 on the LCD-on line: gbmicrotest `int_hblank_halt_scx0-7` (98 98 98 99 99 99 99 100) vs `int_hblank_nops_scx0-7` (97 98 98 98 98 99 99 99) | the running ladder shifted by two SCX steps | — |
| timer: gbmicrotest int_timer_halt 15 vs int_timer_nops 14; `int_timer_halt_div_{a,b}` (42 / 43 NOPs: DIV 2 / 3) vs `int_timer_nops_div_{a,b}` (43 / 44: 2 / 3) | wake one M-cycle after the running dispatch | `tima/tc*_irq_*` (task 2) |
| mooneye `halt_ime1_timing2-GS`, `di_timing-GS` | pass: wake timing as a NOP sled | fail on hardware per their headers: the one-M-cycle CGB lag (not a DI delay) |

The timer row says the DMG timer flag rises within the two dots before the
running dispatch sample; placing the timer and serial set instants is
task 2. Joypad: no row.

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
| `W` DMG | `[0, 1)` after `p_s` | `m0enable/disable_scx2_*` [dmg08]: sampled at 258, too late for the rise at `(257, 258]` (a coincident rise fires) | `disable_scx3_*`: at 258, in time for `(258, 259]` | two-sided |
| `W` CGB SS | `(1, 2]` after `p_s` | `m0enable/disable_scx0_*` [cgb04c]: STAT = 00 sampled at 254 is too late for the rise at `(255, 256]` | `disable_scx1_*`: at 254 in time for `(256, 257]`; IF side `m2int_m0irq_scx{3,4}_ifw_*` puts the clear in `(0, 2)` | two-sided |
| `W` CGB DS | `(0, 1]` after `p_s` | `m2int_m0irq_scx3_ifw_ds_2`: a clear sampled at 257 removes the rise at `(257, 258]` | `m0enable/disable_ds_1`: STAT = 00 sampled at 253 prevents the rise at `(254, 255]` | two-sided |
| `A`, per family and model | not derived; after `F+4`'s write (`late_if_via_sp_if_1`) | retrigger `_2` rows (rise swallowed: `A` at or after it) | retrigger `_1` rows (rise delivered: `A` before it) | rows two-sided; constant open (task 2) |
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
| `A`, and the timer and serial set instants against `W` and `L` | the oracle's IF and dispatch trace | task 2 places them from the rows; nothing would then be oracle-only |
| Where inside the pause the speed changes; the split of `D` | only `D`, the divider phase and the timer counts are observable | a ROM reading the timer at one-dot resolution across the release |
| The wake from the pause on an interrupt, to the dot | the CGB `L` | an `spsw-interrupts`-style ROM with a NOP ladder on the timer reload |
| CPU CGB E STOP timer edges (65 / 16 KHz) | the oracle's `cgbe` model | a CGB E capture of the divider bits across the clear |
| The CPU's sub-dot phase against the dot clock after switches with the LCD off (the whole-dot phase is pinned by the four `lcdoff` pairs) | whatever half-dot state the oracle keeps; no CPU read in the probe above or in any row sees it | the ROM of task 8 on hardware, if a half-dot can be made visible at all (e.g. through a coincidence rule at `W`) |
| STOP outside the speed switch (DMG, KEY1 not armed, a button held), the IME = 0 pending case, the joypad wake | Pan Docs flowchart only | joypad-driven ROMs on hardware |
| Serial during the pause | the oracle's | a serial-clock ROM across a switch |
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
| gambatte `irq_precedence` | 64 | vector choice and the pushes into IE/IF (`if_and_ie_0_*`, late_if_via_sp_if), `A` (`late_m0irq_retrigger*`), the timer rise against the mode-0 rise (`late_m0irq_vs_tima*`), VRAM DMA against dispatch (`*hdma*`) | the push-order rows by kernel | `A` (task 2); `late_m0irq_vs_tima*` needs the timer set instant (task 2); `hdma_vs_m0_scx{1,2,3}` (`1234` / `0183` / `1234`) is the VRAM-DMA plan's |
| gambatte `lcdirq_precedence` | 62 | the STAT line's OR and the IF read sample | by kernel (IF read at `p_s`, dispatch at the boundary) | the STAT-line timing itself (stat-irq plan) |
| gambatte `speedchange` | 244 | the speed switch | 131 PPU rows to the dot (`stop-ppu-rows.tsv`); 8 DIV rows (divider after the release); 6 KEY1 rows | 35 TIMA rows (`speedchange{,2}_tima0*`, `speedchange_lcdoff_tima*`: divider clear in `F+1`, counting through the pause; not placed per row, oracle); 64 APU rows (`*_ch1_*`, `*_ch2_nr52_*`: jointly with the APU plan's clock tree) |
| gambatte `lcd_offset` | 62 | the grids D↑/D↓ produce | by the grid table (line-start-timeline.md consistency report) | — |
| gambatte `tima` | 232 | `L` for the timer (`tc0{0,1}_irq`), `W` against the timer (`tc00_irq_ifw{,_ds}`), `A` (`tc00_irq_late_retrigger{,_ds}`) | — | those 24 rows wait on task 2's timer set instant; the other 208 are timer internals (`timer.rs`, clean) seen through IF reads |
| gambatte `serial` | 82 | `W` against serial (`start_wait_clear_if_read_if{,_ds}`), `A` (`start_wait_trigger_int8_read_if{,_ds}`) | — | those 14 rows: task 2; the other 68 are serial-clock internals (small-items plan) |
| gambatte `dma/*speedchange*` | 51 (+ `oamdma/oamdmasrcC0_speedchange_readC000`) | VRAM DMA cases A/B/C, the byte after STOP in case B, OAM DMA frozen in the pause | every row placed by case (`stop-dma.tsv`), the case edges two-sided in SS and A'/B' in DS | the B'/C' edge (one-sided); the case-B copy instant, multi-block B', GDMA (oracle only); the halted anchors' DS wake taken from `L`, not from a row |
| mooneye `interrupts/ie_push`, `intr_timing`, `reti_intr_timing`, `ei_*`, `di_timing-GS`, `rapid_di_ei`, `halt_ime*` | see `rows-other.tsv` | dispatch, EI/DI, `L` | by kernel (headers' verified results; the `-GS` CGB failures follow from `L`) | — |
| gbmicrotest `int_*`, `halt_*` [Dmg] | 48 | D1, `L`, the halt bug | the hblank, OAM, LYC and VBlank ladders by the timeline (D1, D2) | `int_timer_*` place the DMG timer set instant one-sided (within two dots before the running sample): task 2 |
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
