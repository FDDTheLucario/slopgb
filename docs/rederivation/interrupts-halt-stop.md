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
