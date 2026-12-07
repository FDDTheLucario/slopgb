# Line-start / IRQ event timeline, derived from hardware captures

State date: 2026-12-06. The derivation, the plan, and — in
[Implementation status](#implementation-status-2026-12-06) — the part of it
that runs as the default `LineClock::Derived`. Every number below comes from hardware-captured test
ROMs (gambatte `cgb04c` / `dmg08` captures, gbmicrotest HRAM verdicts); no
emulator source was used to obtain a number. SameBoy appears only in the
cross-check column of the summary table.

- [Method and conventions](#method-and-conventions)
- [The CPU side](#the-cpu-side)
- [The timeline](#the-timeline)
- [Evidence](#evidence)
- [Line 144, line 153/0, the LCD-on line](#line-144-line-1530-the-lcd-on-line)
- [Grid phases after a speed switch](#grid-phases-after-a-speed-switch)
- [Consistency report](#consistency-report)
- [Against today's model](#against-todays-model)
- [Render-register writes](#render-register-writes)
- [CGB E and the AGB](#cgb-e-and-the-agb)
- [Not derived in this pass](#not-derived-in-this-pass)
- [Implementation plan](#implementation-plan)

## Method and conventions

**Instrument.** `crates/slopgb-core/examples/probe_iotrace.rs` prints the
T-cycle count at which each I/O access M-cycle, interrupt dispatch, HALT and
STOP happens; `docs/sameboy-port/tools/iotrace.py` collapses it per ROM. Only
the CPU-side instants are used (instruction timing is the trusted part: mooneye
439/439). The values our PPU returns are never evidence — a rung's value is the
one the ROM's filename / HRAM expectation says hardware produced.

**Rungs.** Gambatte kernels wait in a NOP sled, dispatch, `jp $1000`, run a
second NOP sled and access a register. A rung is written `k=<n>`: the number of
dots from the start of the interrupt vector's fetch M-cycle to the start of the
access M-cycle. Sibling ROMs differ by one NOP (`k` by one M-cycle). The `count`
kernels repeat the access once per line at a fixed `k mod 456` and report the
line at which the value first deviates, so one ROM pins a phase on *every* line.

**The line clock `p`.** `p = 0` is the instant the LY register changes
(lines 1..153). It is observable exactly: a CGB read sampling at that instant
returns `old AND new` (`lcd_offset/offset2_lyc98int_ly_count_2`,
`offset1_lyc98int_ly_count_ds_2`, whose loops compare LY against `b & (b+1)`).
All instants are in dots; an interval `(a, b]` means "not yet visible to a
sample at `a`, visible to a sample at `b`".

**Gauge.** A read is assigned the sample instant `p_s`; on a given CPU grid
the samples of consecutive M-cycles are 4 dots apart (2 in double speed). Where
inside the M-cycle the bus really latches is not observable and not needed:
every statement is "sample `p_s` is before/after event `e`". The interrupt
dispatch check and the write commit are then placed *relative to the read
sample of the same M-cycle* ([The CPU side](#the-cpu-side)).

**CPU grids.** Line length is 456 = 0 mod 4, so a grid keeps its phase on every
line until a speed switch.

| grid | how a ROM gets there | read samples at |
|---|---|---|
| single speed, aligned | power-on / LCD enable in single speed | `p = 2 mod 4` |
| `offset1` | `stop; ldh (4D),a; stop` (enter and leave double speed) | `p = 1 mod 4` |
| `offset2` | the `offset1` sequence twice | `p = 0 mod 4` |
| `offset3` | `stop; ldh (4D),a; nop; stop` | `p = 3 mod 4` |
| double speed, aligned | one `stop` from the aligned grid, or LCD enable in double speed | `p` odd |
| double speed, `offset1` | three `stop`s | `p` even |

**Rung → `p`.** With `j` the number of line starts between the anchoring
interrupt and the access:

| anchor (NOP-sled wait) | sample instant |
|---|---|
| LYC interrupt, single speed | `p = k + 26 + s - 456 j`, `s` = 0 aligned, -1 `offset1`, -2 `offset2`, +1 `offset3` |
| OAM interrupt lines 1..143, single speed aligned | `p = k + 22 - 456 j` |
| LYC interrupt, double speed | `p = k + 13 - 456 j` (aligned), `k + 14 - 456 j` (`offset1`) |
| OAM interrupt lines 1..143, double speed aligned | `p = k + 11 - 456 j` |
| LCD-enable write whose M-cycle starts at `W` | line 1: `p = t - W - 450` (single speed), `t - W - 451` (double speed) |

The constants are themselves results: 26 = dispatch sample at `p = 6` + 5
M-cycles; the `s` column is fixed by the mode-0 SCX ladders (below); the two
LCD-enable constants are the OAM-flag rungs of `enable_display/frame0_m2irq_count{,_ds}`.

## The CPU side

All relative to the read sample `p_s` of an M-cycle.

| what | DMG | CGB single speed | CGB double speed | evidence |
|---|---|---|---|---|
| register read samples | `p_s` (gauge) | `p_s` | `p_s` | — |
| running CPU: a dispatch begins at the instruction boundary whose first M-cycle would read the IF bit as set | same instant as the read sample, to the dot | same | same | D1 |
| HALT wake check | `p_s - 2` | `p_s - 4` | `p_s - 2` | D2 |
| write effective for STAT-IRQ evaluation / IF clear | `[0, 1)` after `p_s` | `(1, 2]` after `p_s` (STAT `(1,3)`, IF `(0,2)`) | `(0, 1]` after `p_s`: strictly between the events at `p_s + 1` and `p_s + 2` | D3 |
| a rise coincident with a write commit | the rise wins | the rise wins | not reached (the commit falls between two events) | D3 |
| FF41 write | every source enabled for an instant, then the value | the value | the value | D4 |
| FF45 write seen by the comparator | the dot after the sample | from 3 dots after the sample, on the comparator's next dot (every fourth) | 2 dots after the sample | D5 |

**D1 — dispatch sample = read sample.** The mode-0 flag moves one dot per SCX
step, so an SCX ladder scans both samplers across the M-cycle.

| ROM set | SCX 0 1 2 3 4 5 6 7 |
|---|---|
| gbmicrotest `hblank_int_scxN_if_b/c` [Dmg]: first FF0F read M-cycle (start, `t`) returning the flag | 768 768 768 772 772 772 772 776 |
| the same ROMs: dispatch boundary | 768 768 768 772 772 772 772 776 |
| gbmicrotest `hblank_int_scxN` (line 1, `t - W`) dispatch boundary | 708 708 708 712 712 712 712 716 |
| gambatte `m2int_m0irq_scx{2,3,5}_{1,2}` [Cgb]/[Dmg]: first FF0F read seeing it, `p` | 258 (scx2) 262 (scx3) 262 (scx5) |
| gambatte `m0int_m0stat_scx{2,3}` [Cgb]/[Dmg]: dispatch boundary sample, `p` | 258 (scx2) 262 (scx3) |

The steps fall at the same SCX for the read and the dispatch on both models, so
the two sample the IF bit at the same instant.

**D2 — HALT wake.** Wake boundary (dispatch start) against the running
dispatch, mode-0 interrupt on a bare line, sample `p`:

| SCX | event `(255,256]+SCX` | running | DMG halted | CGB halted |
|---|---|---|---|---|
| 2 | 258 | 258 | 262 | 262 |
| 3 | 259 | 262 | 262 | 266 |
| 4 | 260 | 262 | 262 | 266 |
| 5 | 261 | 262 | 266 | 266 |

Rows: gambatte `halt/m0int_m0stat_scx{2,3,4,5}_{1,2,3}` (the ISR's FF41 read
first returns mode 2 at `k` = 180/180/180/176 on `dmg08`, 180/176/176/176 on
`cgb04c`; the three `dmg08_out0_cgb04c_out2` rows are exactly this split) and
`m0irq_m0stat_scx*` (IME=0, same thresholds). DMG wakes iff the flag is set 2
dots before the dispatch sample, CGB iff 4 dots (one whole M-cycle) before.
The same constants reproduce:

| rows | DMG | CGB |
|---|---|---|
| gbmicrotest `int_hblank_halt_scxN` vs `int_hblank_{incs,nops}_scxN` [Dmg], LCD-on line | halted boundaries 256/260/264 at SCX 0-2/3-6/7 against running 252/256/260 at SCX 0/1-4/5-7 — the running ladder shifted by 2 SCX steps | — |
| OAM interrupt, lines 1..143: gbmicrotest `int_oam_halt` vs `int_oam_incs`; gambatte `halt/noime_m2irq_m0stat_{1,2}` (both models, same wants) | wake one M-cycle after the running dispatch | same boundary as DMG (the flag at `(1,2]` is 4 dots before the `p = 6` sample) |
| LYC interrupt: gbmicrotest `int_lyc_halt` vs `int_lyc_incs`; gambatte `halt/lycirq_m2stat_{1,2,3}` | wake = running; mode 3 first read at wake+80 | one M-cycle later: mode 3 first read at wake+76 (`_2`: `dmg08_out2_cgb04c_out3`) |
| VBlank: gbmicrotest `int_vblank2_halt`; gambatte `halt/m1int_ly_{1,2,3}` | wake = running; new LY at `k=432` | one M-cycle later; new LY at `k=428` (`_2`: `dmg08_out90_cgb04c_out91`) |
| double speed: `halt/m0int_m0stat_scx{2,3}_ds_{1,2}` | — | wake boundaries `p` = 259 / 261 against running 257 / 259 |

**D3 — write commit.** `m0enable/disable_scxN_{1,2,3}` write STAT=00 just
before the mode-0 interrupt and read FF0F afterwards. First write M-cycle
(sample `p`) that is too late to prevent the interrupt:

| SCX | 0 | 1 | 2 | 3 | 4 | 5 | 7 |
|---|---|---|---|---|---|---|---|
| event `(255,256]+SCX` | 256 | 257 | 258 | 259 | 260 | 261 | 263 |
| `dmg08` | 258 | 258 | 258 | 262 | 262 | 262 | 266 |
| `cgb04c` | 254 | 258 | 258 | 258 | 258 | 262 | 262 |

DMG: identical to the dispatch thresholds — the write commits at the sample
instant and a coincident rise still fires (SCX 2). CGB: the SCX-0 write at 254
is already too late and the SCX-1 write at 254 is not, so the commit is in
`(1,3)` after the sample. `m2int_m0irq_scx{3,4}_ifw_{1,2}` [Cgb] (FF0F=00 at
sample 258 clears the SCX-3 flag but not the SCX-4 one) put the IF clear in
`(0,2)`. One value in `(1,2]` satisfies both.

Double speed, same two ladders (samples from the mode-0 interrupt's own
dispatch, `p` = dispatch sample + 10 + `k`, and from an OAM one):

| ROM set | write sample `p` | event | outcome |
|---|---|---|---|
| `m0enable/disable_ds_{1,2}` (STAT=00) | 253 / 255 | SCX-0 mode-0 rise `(254, 255]` | prevented / fires |
| `m0enable/disable_scx5_ds_{1,2}` | 257 / 259 | SCX-5 rise `(259, 260]` | prevented / fires |
| `m2int_m0irq/m2int_m0irq_scx3_ifw_ds_{1,2}` (FF0F=00) | 255 / 257 | SCX-3 rise `(257, 258]` | flag survives / cleared |
| `m2int_m0irq/m2int_m0irq_scx4_ifw_ds_{1,2}` | 257 / 259 | SCX-4 rise `(258, 259]` | survives / cleared |

A STAT write sampled one dot before a rise is too late for it and an IF clear
sampled there still removes it; two dots before, the STAT write is in time and
the IF clear is over before the rise. The write lands between the event at
`p_s + 1` and the one at `p_s + 2`: one dot after the sample where single
speed has two — half an M-cycle at either speed.

The DMG `m2enable/disable_1` / `m0enable/late_enable_2` / `lycEnable` `_2`
`dmg08`-vs-`cgb04c` splits are this 2-dot difference plus D4.

**D4 — one STAT line; the DMG write glitch.** IF bit 1 is set when the OR of
the enabled sources that are up rises, and a write does nothing but change
the enables at its commit. On DMG the write has every source enabled for an
instant before its value lands (Pan Docs, "STAT bug"), so it raises the flag
whenever some source is up and the old enables did not already hold the line.

| ROM set (sources read: gbmicrotest `tests/*.s`, gambatte `hwtests/*/*.asm`) | write | captured |
|---|---|---|
| gbmicrotest `stat_write_glitch_l0_{a,b,c}` [Dmg] (LYC at its post-boot 0, the LCD-on line and line 1) | 0 / 109 / 110 `nop`s after the enable: LCD-on line, `p = 2` and `p = 6` of line 1 | `E2` / `E2` / `E0`: the LY 0 match, the ending sources, nothing |
| gbmicrotest `stat_write_glitch_l1_{a,b,c,d}`, `l143_{a,b,c}` [Dmg] | 58 / 59 / 109 / 110 `nop`s into the line | `E0` (mode 3) / `E2` (mode 0) / `E2` (`p = 2`) / `E0` (`p = 6`) |
| `lycEnable/lcdoff_lycirqen_4` | STAT=`00` over `00`, LCD off, a match held | `E2` on `dmg08`, `E0` on `cgb04c` |
| `m0enable/lycdisable_ff41_scx3_{1,2,3}` [dmg08] | STAT `48` to `08` under a held match, sampled at `p` = 254 / 258 / 262; the SCX 3 mode-0 rise is at `(258, 259]` | flag / flag / none: the write at 258 commits ahead of the rise and leaves a gap |
| `miscmstatirq/lycstatwirq_trigger_m0_late_ly44_lyc44_08_40_{1,2,3,4}` | STAT `08` to `40` on the matching line, sampled at `p` = 446 / 450 / 454 and at 2 of the next line | `E0` four times: the mode-0 source, then (to `p (3, 4]`) its tail, holds the line the match takes over |
| `miscmstatirq/lycstatwirq_trigger_ly00_10_50_{1,2}` [dmg08] | STAT `10` to `50`, LYC 0, sampled at `p` = 2 / 6 of line 0 | `E0` (the mode-1 source is still up) / `E2` |

**D5 — LYC writes.** A DMG write is seen by the compare of the dot after its
sample, after that dot's mode events; a single-speed CGB write is seen from
three dots after its sample and taken on the comparator's next dot, every
fourth from the line's own compare at `p (3, 4]` (the window-Y compare's
cadence).

| ROM set | write | captured |
|---|---|---|
| `m0enable/lycdisable_ff45{,_scx1,_scx2,_scx3}_{1..4}` [dmg08], LYC=`FF` under a held match, STAT=`48` | sampled at `p` = 250 / 254 / 258 | SCX 0 (rise `(255, 256]`): gap at 254, none at 258. SCX 3 (rise `(258, 259]`): gap at 254, none at 258 — the match ends on the rise's own dot, under it |
| the same rows [cgb04c] | sampled at `p` = 246 / 250 / 254 | gap at SCX 0 only from 246 (falls at 252); from 250 (falls at 256) at SCX 1, 2, 3; from 254 (falls at 260) at none |
| `lycEnable/lyc_ff45_trigger_delay_{1,2,3}` (a matching LYC written at `p = 78`, the handler timed by an FF41 read at the next line's start) | — | `dmg08` reads mode 0, 0, 2 and `cgb04c` 0, 2, 2: the CGB dispatch is one M-cycle later. Seen from `p = 81`, the CGB match starts at 84, past the dispatch sample at 82 |
| `lycEnable/late_ff45_enable_{1,2}` [cgb04c], `late_ff45_enable_lcdoffset1_{1,2}` | sampled at `p` = -6 / -2 and -3 / 1 | interrupt / none: seen by the compare at `p = 0` or not; the next compare is the new line's |

The cadence makes the "compare hold" after the LY change the gap between two
compares: the one at `p = 0` still holds the ending line and the next is the
line's own.

## The timeline

Lines 1..143 unless stated. `SS` = single speed (DMG and CGB — the two models
give the same value for every aligned-grid rung in these families unless noted),
`DS` = CGB double speed. DMG has only the aligned grid, so on DMG each row is
known only as "between the `p = 2 mod 4` samples that bracket the SS interval".

| event | SS `p` | DS `p` | SameBoy (cross-check only) |
|---|---|---|---|
| LY register changes | `0` (CGB reads `old & new` at 0 and, single speed, at 1) | `0` | — |
| LYC flag of the previous line clears | `(1, 2]` | `(1, 2]` | — |
| OAM (mode-2) interrupt rise, lines 1..143 and the CGB/DMG line-144 pulse | `(1, 2]` | `(0, 1]` | dot 3 of its own clock, 1 before LYC |
| STAT reads mode 2 | `(2, 3]` | `(1, 2]` | — |
| LYC interrupt rise (lines 1..152, and LYC=153 on line 153) | `(3, 4]` | `(2, 3]` | dot 4 |
| LYC flag sets | `(2, 6]` | `(1, 3]` | — |
| line 0: STAT stops reading mode 1 (reads 0) | `(1, 2]` | `(1, 2]` | — |
| line 0: OAM interrupt rise | `(3, 4]` | `(2, 3]` | dot 4 |
| line 144: VBlank IF, STAT mode-1 interrupt, STAT reads mode 1 | `(3, 4]` | `(2, 3]` | — |
| line 153: LY reads 0 | `(5, 6]` | `(5, 6]` | — |
| line 153: LYC=153 flag clears | `(6, 10]` | `(9, 11]` | — |
| line 153: LYC=0 flag sets and its interrupt rises | `(10, 14]` | `(9, 11]` | — |
| STAT reads mode 3 | `(82, 83]` | `(81, 82]` | — |
| STAT reads mode 0, bare line | `(254, 255] + SCX&7` | `(254, 255] + SCX&7` | — |
| mode-0 interrupt rise, bare line | `(255, 256] + SCX&7` | `(254, 255] + SCX&7` | 1 dot after the visible flip |

Readings that follow directly:

- **The lines 1..143 OAM rise leads the LYC rise by 2 dots** (the difference of
  the two intervals is in `(1, 3)`), at both speeds. Line 0's OAM rise is in the
  LYC interval.
- On the aligned single-speed grid (samples at `p = 2, 6, ...`) the OAM rise is
  seen at 2 and everything in `(3,4]` at 6: one M-cycle apart. On `offset1` /
  `offset2` (samples at 1, 5 / 0, 4) they are seen at 5 / 4 for both: the same
  M-cycle. In double speed (samples at odd `p`) they are seen at 1 and 3: one
  double-speed M-cycle (2 dots) apart.
- **Two classes under a speed change.** Relative to the LY change, the LY
  register, the LYC-flag clear, the line-153 LY reset and the visible mode-0
  flip sit at the same `p` in both speeds; every interrupt rise and the
  mode 1/2/3 readings are one dot earlier in double speed. Mode 3 therefore
  reads one dot longer in double speed (173 against 172 at SCX 0).
- Line 0 shows mode 0 for less than a dot between mode 1 and mode 2 in single
  speed (seen only by the aligned grid's sample at `p = 2`). In double speed
  mode 1 ends in the same `(1, 2]` and mode 2 starts there too: a sample at
  1 reads mode 1 and one at 2 mode 2, with nothing between. The end of
  line 0's mode 1 is in the LY class (same `p` at both speeds).
- **The same split, seen from the PPU.** A read returns the PPU's state half
  an M-cycle past `p`: our dot counter after the read's ticks is `p - 2` in
  single speed and `p - 1` in double speed (an LCD enable gives exactly that
  at both speeds: line 1's `p = 0` is 450 / 451 dots after the enabling
  M-cycle starts). Counted in those dots the interrupt rises and the mode
  1 / 2 / 3 readings fall on the *same* dot at both speeds, and it is the LY
  register, the previous line's LYC flag, the line-153 reset, the mode-0
  reading and the CGB OAM read lock that are one dot later in double speed.
  Writes follow the same half M-cycle: effective two dots after the sample in
  single speed, one in double speed.

## Evidence

Each row: ROM (family prefix omitted where it is the anchor's own family), the
rung, its sample `p`, the captured value, and the side of the event it lands on.
`C` = `cgb04c` only, `DC` = shared `dmg08_cgb04c` want.

**LY change = 0.**

| ROM | grid | rung | `p` | value |
|---|---|---|---|---|
| `lycint_ly/lycint_ly_1` DC | SS aligned | `k=428` | -2 | old LY |
| `lycint_ly/lycint_ly_2` DC | SS aligned | `k=432` | 2 | new |
| `lcd_offset/offset3_lyc98int_ly_count_1` C | `offset3` | loop `k=428` | -1 | old, every line |
| `lcd_offset/offset3_lyc98int_ly_count_2` C | `offset3` | loop `k=432` | 3 | new |
| `lcd_offset/offset2_lyc98int_ly_count_2` C | `offset2` | loop `k=432` | 0 | `old & new`, lines 1..153 |
| `lcd_offset/offset2_lyc98int_ly_count_3` C | `offset2` | loop `k=436` | 4 | new |
| `lycint_ly/lycint_ly_ds_1` C | DS aligned | `k=442` | -1 | old |
| `lycint_ly/lycint_ly_ds_2` C | DS aligned | `k=444` | 1 | new |
| `lcd_offset/offset1_lyc98int_ly_count_ds_2` C | DS `offset1` | loop `k=442` | 0 | `old & new` |
| `lcd_offset/offset1_lyc98int_ly_count_ds_{1,3}` C | DS `offset1` | loop `k=440` / `444` | -2 / 2 | old / new |
| gbmicrotest `lcdon_to_ly{1,2,3}_{a,b}` [Dmg] | aligned | `t-W` = 448/452 (+456n) | -2 / 2 | old / new |

**OAM interrupt flag, lines 1..143.**

| ROM | grid | rung | `p` | FF0F bit 1 |
|---|---|---|---|---|
| `lcd_offset/offset2_lyc99int_m2irq_count_1` C | `offset2` | loop `k=432` | 0 | clear, lines 1..152 |
| `lcd_offset/offset1_lyc99int_m2irq_count_1` C | `offset1` | loop `k=432` | 1 | clear |
| `m2int_m2irq/m2int_m2irq_{1,2}` DC | SS aligned | `k=432` / `436` | -2 / 2 | clear / set |
| `lcd_offset/offset3_lyc99int_m2irq_count_2` C | `offset3` | loop `k=432` | 3 | set, lines 1..144 |
| `lcd_offset/offset1_lyc99int_m2irq_count_ds_1` C | DS `offset1` | loop `k=442` | 0 | clear |
| `m2int_m2irq/m2int_m2irq_ds_{1,2}` C | DS aligned | `k=444` / `446` | -1 / 1 | clear / set |
| gbmicrotest `lcdon_to_if_oam_{a,b}`, `oam_int_if_edge_{a,b}` [Dmg] | aligned | `t-W` = 448 / 452 | -2 / 2 | clear / set |
| gbmicrotest `int_oam_incs`, `lcdon_to_oam_int_l{0,1,2}` [Dmg] | aligned | 111 `inc a` then dispatch at `t-W` = 452 | 2 | dispatched |

**Mode 2 visible; line 0.**

| ROM | grid | rung | `p` | FF41 mode |
|---|---|---|---|---|
| `lcd_offset/offset1_lyc99int_m2stat_count_1` C | `offset1` | first / loop `k=432` | 1 | 1 on line 0; 0 on lines 1..144 |
| `ly0/lycint152_ly0stat_2` DC | SS aligned | `k=888` | 2 | **0** on line 0 |
| `enable_display/frame1_m2stat_count_1` DC | SS aligned | first read, 153 lines after an LCD enable | 2 | `84` on line 0: mode 0 (`_2`, 6: `86`) |
| age `stat-mode-dmgC-cgbBC`, `stat-mode-ncmBC` (CPU CGB B and C, DMG C) | SS aligned | the `M1E` rung, 154 lines after an LCD enable | 2 | `80` on line 0 (-2: `81`, 6: `82`) |
| `m2int_m0stat/m2int_m0stat_1`, `lycint_m0stat/lycint_m0stat_1` DC | SS aligned | `k=436` / `432` | 2 | 0 |
| `lcd_offset/offset3_lyc99int_m2stat_count_2` C | `offset3` | loop `k=432` | 3 | 2 on lines 0..143 |
| `m2int_m0stat/m2int_m0stat_2` DC | SS aligned | `k=440` | 6 | 2 |
| `ly0/lycint152_ly0stat_ds_{2,3}` C | DS aligned | `k=900` / `902` | 1 / 3 | 1 / 2 (line 0) |
| `m2int_m0stat/m2int_m0stat_ds_{1,2}` C | DS aligned | `k=446` / `448` | 1 / 3 | 0 / 2 |
| `lcd_offset/offset1_lyc99int_m2stat_count_ds_{1,2}` C | DS `offset1` | loop `k=442` / `444` | 0 / 2 | 0 (1 on line 0) / 2 on lines 0..143 |

**Line-0 OAM flag; VBlank flag and mode 1.**

| ROM | grid | rung | `p` | value |
|---|---|---|---|---|
| `ly0/lycint152_m2irq_{1,2}` DC | SS aligned | `k=888` / `892` | 2 / 6 | line-0 OAM flag clear / set |
| `lcd_offset/offset3_lyc99int_m2irq_count_1` C | `offset3` | first `k=432` | 3 | clear |
| `lcd_offset/offset2_lyc99int_m2irq_count_2` C | `offset2` | first `k=436` | 4 | set |
| `ly0/lycint152_m2irq_ds_{1,2}` C | DS aligned | `k=900` / `902` | 1 / 3 | clear / set |
| `lcd_offset/offset1_lyc99int_m2irq_count_ds_1` C | DS `offset1` | first `k=444` | 2 | clear |
| `lcd_offset/offset3_lyc99int_m2irq_count_2` C | `offset3` | loop `k=432` on line 144 | 3 | `E2`: OAM pulse set, VBlank clear |
| `lcd_offset/offset{1,2}_lyc99int_m2irq_count_2` C | `offset1` / `offset2` | loop `k=436` on line 144 | 5 / 4 | not `E2` (loop exits with LY=`90`): VBlank set |
| `m1/lycint_vblankirq_{1,2}` DC | SS aligned | `k=432` / `436` | 2 / 6 | VBlank clear / set |
| `lcd_offset/offset3_lyc8fint_m1stat_1` C | `offset3` | `k=432` | 3 | `C0`: LYC flag cleared, mode 0 |
| `lcd_offset/offset2_lyc8fint_m1stat_{1,2}` C | `offset2` | `k=432` / `436` | 0 / 4 | `C4` / `C1` |
| `lcd_offset/offset1_lyc8fint_m1stat_{1,2}` C | `offset1` | `k=432` / `436` | 1 / 5 | `C4` (flag still set) / `C1` |
| `lcd_offset/offset1_lyc8fint_m1{irq,stat}_ds_1` C | DS `offset1` | `k=444` | 2 | VBlank clear; `C0` |
| `m1/lycint143_m1irq_ds_{1,2}` C | DS aligned | `k=444` / `446` | 1 / 3 | VBlank clear / set |
| `enable_display/frame0_m1stat_ds_{1,2}` C | DS aligned | `t-W` = 65660 / 65662 | 1 / 3 | mode 0 / 1 |
| gbmicrotest `vblank2_int_if_{a,b}`, `lcdon_to_stat1_{a,b}`, `int_vblank2_incs` [Dmg] | aligned | `t-W` = 65660 / 65664 | 2 / 6 | clear / set; dispatch at 6 |

**LYC interrupt rise.** There is no shifted-grid FF0F poll of an LYC rise; the
bracket comes from when each grid *dispatches* it. The ISR's reads then sit at
`k + 26 + s`, and the mode-0 SCX ladders read on all four grids fix `s`:

| grid | `m0stat_count` rows | reads mode 3 at | reads mode 0 at | so the SCX-0 flip is at ISR + |
|---|---|---|---|---|
| `offset3` | `scx0_{1,2}`, `scx1_{1,2}` | `k=680` (scx0), `684` (scx1) | `684` (scx0), `688` (scx1) | `(683, 684]` |
| `offset2` | `scx1_{1,2}`, `scx2_{1,2}` | `684`, `688` | `688`, `692` | `(686, 687]` |
| `offset1` | `scx2_{1,2}`, `scx3_{1,2}` | `684`, `688` | `688`, `692` | `(685, 686]` |
| aligned | `m2int_m3stat` scx0/2/3/5 | — | first mode 0 at one sample for SCX 0-3, the next for SCX 5 | `(684, 685]` |

The ISR therefore starts at 0, -1, -2, +1 dots (aligned, `offset1..3`), i.e.
the dispatch samples at `p` = 6, 5, 4, 7 on grids `2, 1, 0, 3 mod 4`: each is
the first sample at or after a rise in `(3, 4]`. The LYC=153 anchors
(`lyc99int`) and the ordinary ones (`lyc98int`, `lyc8fint`) give the same four
offsets. Aligned polls agree: `lycint_lycirq/lycint_lycirq_{1,2}` DC (`p` = 2
clear / 6 set), gbmicrotest `lyc1_int_if_edge_{a,b}`, `int_lyc_incs` [Dmg]
(dispatch at `t-W` = 456, `p = 6`). Double speed: the aligned and `offset1`
grids are one dot apart (LY rows above) and dispatch at `p` = 3 and 4, so the
rise is in `(2, 3]`; `ly0/lycint152_lyc153irq_ds_{1,2}` poll it clear at 1 and
set at 3.

**Mode 3 and mode 0.**

| ROM | grid | rung | `p` | mode |
|---|---|---|---|---|
| `lcd_offset/offset3_lyc99int_m3stat_count_{1,2}` C | `offset3` | loop `k=508` / `512` | 79 / 83 | 2 / 3, lines 0..143 |
| `m2int_m2stat/m2int_m2stat_{1,2}` DC | SS aligned | `k=60` / `64` | 82 / 86 | 2 / 3 |
| `m2int_m2stat/m2int_m2stat_ds_{1,2}` C | DS aligned | `k=70` / `72` | 81 / 83 | 2 / 3 |
| `lcd_offset/offset1_lyc99int_m3stat_count_ds_{1,2}` C | DS `offset1` | loop `k=522` / `524` | 80 / 82 | 2 / 3 |
| `lcd_offset/offset3_lyc99int_m0stat_count_scx0_2`, `scx1_1` C | `offset3` | loop `k=684` | 255 | 0 at SCX 0, 3 at SCX 1 |
| `lcd_offset/offset2_…_scx1_2`, `scx2_1` C | `offset2` | loop `k=688` | 258 | 0 at SCX 1, 3 at SCX 2 |
| `lcd_offset/offset1_…_scx2_2`, `scx3_1` C | `offset1` | loop `k=688` | 257 | 0 at SCX 2, 3 at SCX 3 |
| `m2int_m3stat/…_{1,2}`, `scx/m2int_scx{2,3,5}_m3stat_{1,2}` DC | SS aligned | first mode 0 | 258 (SCX 0, 2, 3), 262 (SCX 5) | — |
| `m2int_m3stat/scx/m2int_scx{1..7}_m3stat_ds_{1,2}` C | DS aligned | first mode 0 | 255, 257, 257, 259, 259, 261, 261, 263 (SCX 0..7) | — |
| `lcd_offset/offset1_lyc99int_m0stat_count_scx1_ds_2`, `scx2_ds_1` C | DS `offset1` | loop `k=698` | 256 | 0 at SCX 1, 3 at SCX 2 |
| `lcd_offset/offset1_lyc99int_m0irq_count_scx1_ds_2`, `scx2_ds_1` C | DS `offset1` | loop `k=698` | 256 | mode-0 flag set at SCX 1, clear at SCX 2 |
| `m2int_m0irq/m2int_m0irq_scx{2,3}_{1,2}` DC | SS aligned | first FF0F read with the flag | 258 (SCX 2), 262 (SCX 3) | — |

The two aligned SCX ladders were not used to place the mode-0 flip (the
`lcd_offset` rows were); the timeline predicts all eleven of their thresholds.

## Line 144, line 153/0, the LCD-on line

**Line 144.** The OAM pulse exists on both models at the ordinary position
(gbmicrotest `line_144_oam_int_{a..d}` [Dmg]: FF0F clear at `t-W` = 65656,
dispatch at 65660; `offset3_lyc99int_m2irq_count_2` [Cgb] above). VBlank IF and
mode 1 follow 2 dots later, so on the aligned grid a ROM sees the OAM pulse one
M-cycle before VBlank and STAT reads mode 0 with LY=144 for that M-cycle
(gbmicrotest `lcdon_to_stat1_a`; `enable_display/frame0_m1stat_1`).

**Line 153.**

| what | SS `p` | DS `p` | rows |
|---|---|---|---|
| LY reads 153 | `[0, 6)` | `[0, 6)` | SS: `ly0/lycint152_ly153_{2,3}` (2: `99`, 6: `00`), `offset1_lyc98int_ly_count_{1,2}` (5: `99`, 9: `00`), `offset2_…_{1,2}` (4: `99`, 8), `offset3_…_{1,2}` (3: `99`, 7: `00`). DS: `lycint152_ly153_ds_{4,5}` (5: `99`, 7: `00`), `offset1_…_ds_{1,2}` (4: `99`, 6: `00`). gbmicrotest `line_153_ly_{b,c}` [Dmg] |
| LYC=153 flag set | from `(2,6]` to `(6,10]` | from `(1,3]` to `(9,11]` | `ly0/lycint152_lyc153flag_{1,2,3}`, `…_ds_{1..4}`; gbmicrotest `line_153_lyc153_stat_timing_{a,b,c}` |
| LYC=153 interrupt | `(3, 4]` | `(2, 3]` | the `lyc99int` anchors; `lycint152_lyc153irq{,_ds}_{1,2}` |
| LYC=0 flag and interrupt | `(10, 14]` | `(9, 11]` | `lycint152_lyc0{flag,irq}_{1,2}`, `…_ds_{1,2}`; gbmicrotest `line_153_lyc0_stat_timing_{c,d}`, `line_153_lyc0_int_inc_sled` (dispatch `p = 14`) |
| LYC=0 flag clears at line 1 | `(1, 2]` | `(1, 3]` | `lycint152_lyc0flag_{3,4}` (`p` = -2: `C4`, 2: `C0`), `…_ds_{3,4}` (1: `C4`, 3: `C2`) |

If the LYC=0 compare is the ordinary one delayed by 8 dots, the single-speed
bracket is `(11, 12]` and the double-speed one `(10, 11]`.

**Line 0** differs from lines 1..143 only in its OAM rise (2 dots later, in the
LYC interval) and in ending mode 1 at `(1, 2]`. Modes 2, 3 and 0 are at the
ordinary positions on line 0: the `m2stat_count`, `m3stat_count` and
`m0stat_count` rows hold their value on lines 0..143 inclusive.

**The LCD-on line** (`W` = start of the M-cycle that writes LCDC bit 7; both
models give the same single-speed values):

| what | single speed, `t - W` | double speed, `t - W` | rows |
|---|---|---|---|
| STAT reads 0 until mode 3 | mode 3 from `(76, 80]` | `(78, 80]` | `enable_display/frame0_m3stat_count{,_ds}_{1,2}`, `nextstat_{1,2}`; gbmicrotest `lcdon_to_stat3_{a,b}` |
| mode 0, SCX 0 | `(248, 252]` | — | gbmicrotest `lcdon_to_stat0_{a,b}` |
| mode-0 interrupt, SCX `s` | dispatch at 252 (`s`=0), 256 (1-4), 260 (5-7): rise `(251, 252] + s` | — | gbmicrotest `int_hblank_{incs,nops}_scxN` [Dmg] |
| line 1 `p = 0` | `W + 450` | `W + 451` | `frame0_m2irq_count{,_ds}_{1,2}` |
| no OAM interrupt, no mode-2 reading on the LCD-on line | — | — | `enable_display_ly0_m2irq`; gbmicrotest `lcdon_to_stat2_a` |
| OAM locks to writes | `(76, 80]` | `(76, 78]` | `enable_display/ly0_late_oamw{,_ds}_{1,2}` |
| OAM locks to reads | `(76, 80]` | `(78, 80]` | `enable_display_ly0_oambusy_read{,_ds}_{1,2}` |
| VRAM locks, reads and writes | CGB `(80, 84]`, DMG `(76, 80]` | `(78, 80]` | `enable_display/ly0_late_vram{r,w}_{1,2,3}`, `ly0_late_vramr_ds_{1,2}` |
| CGB palettes lock | `(80, 84]` | `(80, 82]` | `enable_display/ly0_late_cgbp{r,w}{,_ds}_{1,2}` |
| LY reads 0, the comparator holds the enable's compare against LY 0 | the whole line | the whole line | `enable_display/ly`, `lcdcenable_lyc0irq_{1,2}`; mooneye `stat_lyc_onoff` |

Measured from line 1's `p = 0`, the LCD-on line's mode 3 starts where an
ordinary line's would (`p = 86` sample) in single speed and its mode-0
interrupt rise is 2 dots later than an ordinary line's.

Counted in the PPU's own dots (0 on the dot the enabling M-cycle ends, so a
read `k` dots after that M-cycle's start sees dot `k` at either speed), the
line's mode-3 events sit two dots before another line's: mode 3 reads from
dot 79 (81), the CGB VRAM lock is on dot 81 and 80 in double speed (83, 82),
the palette lock on 82 and 81 (84, 83), mode 0 reads from `251 + SCX` and
`252 + SCX` in double speed (253, 254) and the mode-0 interrupt rises on
`252 + SCX` (254). Each of those is inside its bracket above; the brackets
alone are four and two dots wide. Two things do not follow the shift: the
line is 452 dots long, and a DMG locks VRAM to writes with the reads (on
another line a whole M-cycle after them). OAM, which no scan locks at the
line's start, locks around the mode-3 start: to reads on the dot mode 3
starts reading and to writes a dot before, the order the two have at the
start of a double-speed line.

**LCD off.** FF44 reads 0 and FF41 mode 0. The comparator is stopped: its
result at the moment the LCD went off stays in FF41 bit 2 and on the STAT
line, and an FF45 write does not reach it. The enabling write compares LYC
against LY 0 in its own M-cycle, and that is a rise only if the stopped
result was "no match".

| ROM (source read) | sequence | captured |
|---|---|---|
| `lycEnable/lcdoff_lycirqen_1` | LYC 146 matched under STAT=`40`; LCD off; LYC=`FF`; STAT=`00`; FF0F=`00`; STAT=`40` | `E2`: the match is still held, the LYC write did not compare |
| `lcdoff_lycirqen_2` | LYC=`FF`, STAT=`00`; LCD off on line 145; FF0F=`00`; LYC=`00`; STAT=`40` | `E0`: no compare against LY 0 on the LYC write |
| `lcdoff_lycirqen_3` | as `_1`, STAT=`40` written over `40` | `E0`: the line never fell |
| `lcdoff_lycirqen_4` | as `_1`, STAT=`00` written over `00` | `E2` on `dmg08` (D4), `E0` on `cgb04c` |
| `enable_display/lcdcenable_lyc0irq_1` | STAT=`40`, LYC 0; LCD off on line 145; FF0F=`00`; LCD on | `E2` three M-cycles later |
| `lcdcenable_lyc0irq_2` | STAT=`40`, LYC 145 matched; LCD off; LYC=`00`; FF0F=`00`; LCD on | `E0`: match before, match after |
| mooneye `ppu/stat_lyc_onoff` | rounds 1-2: FF41 keeps `C4` across the LCD off and an LYC write; the enable reads `C0` with LYC 1 and `C4`, no interrupt, with LYC 0. Rounds 3-4: `C0` kept; the enable with LYC 0 dispatches before the next instruction | pass on every model |
| `enable_display/disable_display_regs_{1,2,3}` | FF41 read with the LCD off | `E4` / `E0` / `E0` |

The stopped result is taken to be the FF41 flag as it read when the LCD went
off; every row above switches it off mid-line, where the flag and the
interrupt-side match agree.

## Grid phases after a speed switch

The table in [Method](#method-and-conventions) is a result, not an assumption:
`offset3` differs from `offset1` only by one `nop` executed in double speed
before the second `stop`, and its grid is 2 dots — one double-speed M-cycle —
from `offset1`'s; `offset2` (the `offset1` sequence twice) is twice `offset1`'s
shift. So:

- entering double speed from the aligned grid puts the samples on odd `p`;
- a `stop; ldh (4D),a; stop` round trip moves the single-speed grid by -1 dot,
  additively;
- leaving double speed preserves the double-speed M-cycle the `stop` was
  executed on (a `nop` earlier or later moves the resulting grid by 2 dots).

**The leave carries the `stop`'s own sample.** Two more preambles reach
double speed without entering it by `stop` with the LCD running: they switch
the LCD off, `stop` into double speed, enable the LCD there (M-cycle starting
at `W`) and `stop` back.

| ROM set | `stop` M-cycle starts | as a double-speed sample (`t - W - 451`) | mode-3 exit rungs after the OAM interrupt | single-speed grid |
|---|---|---|---|---|
| `speedchange/speedchange2_lcdoff_m2int_m3stat_scx{2,3}_{1,2}` C | `W + 12` | `1 mod 4` | `k=232` reads mode 0 at SCX 2 and mode 3 at SCX 3: `p = 257` | `1 mod 4` |
| `speedchange2_lcdoff_nop_m2int_m3stat_scx{1,4}_{1,2}` C | `W + 14` | `3 mod 4` | `k=232` reads mode 3 at SCX 1, `k=236` mode 0 at SCX 4: `p = 255, 259` | `3 mod 4` |

So the single-speed grid after a leave samples at the `stop` M-cycle's own
double-speed sample, mod 4: the pause is a multiple of 4 dots. (`k` here is
from an OAM interrupt, whose rise at `(1, 2]` these grids dispatch at `p` = 5
and 3.) Read back through the same rule, the `offset1` leave puts the
double-speed grid entered from the aligned single-speed one at `p = 1 mod 4`
on the leaving `stop`. `speedchange/speedchange_ly44_m3_stat_{1,2}` C agree
without a leave: read in double speed straight after the entering `stop`,
they return mode 0 and, one M-cycle later, mode 2, so they sample at `p` = 1
and 3 — the same frame.

The four single-speed grids are separated by the SCX ladders into four
consecutive one-dot cells (each grid's SCX-0 flip falls in a different unit
interval of ISR time), and the `nop` and the doubled round trip each move the
grid by a whole number of dots; a half-dot component common to all grids is
not excluded by any row and would shift every bracket above together.

## Consistency report

One timeline (the table above, with the CPU-side constants) satisfies every row
examined in `m0int_*`, `m2int_*`, `lycint_*`, `ly0`, `lcd_offset`,
`lyc153int_m2irq`, the `enable_display/frame0_*` set, the `halt/` mode-0, LYC
and VBlank ladders, the `m0enable/disable_scx*` and `m2int_m0irq` write ladders
and the gbmicrotest `lcdon_*`, `int_*`, `line_1*`, `*_if_*` sets. No pair of
hardware rows was found to contradict another. What looked like contradictions
in earlier notes resolves as follows.

| earlier reading | resolution | kind |
|---|---|---|
| "The shifted frame's mode-0 edge — brackets contradict at whole-dot resolution" (`offset1_…_scx3_1`, `offset2_…_scx2_1`, `offset3_…_scx0_2`; ppu-timing.md) | The three reads sample at `p` = 257, 258 and 255 and the flips are at `(257,258]`, `(256,257]`, `(254,255]`: mode 3, 3, 0 as captured. They only collide in a model that puts `offset3` on `offset1`'s grid | evidence-reading error (ours) |
| "Line 153's LY hold in a shifted frame" — `offset{1,2}_lyc98int_ly_count_1` want `$99` where the aligned rows (`age ly-*`, wilbertpol `ly_lyc_0-GS`) want 0 one M-cycle after the line start | LY reads 153 for `p` in `[0, 6)`. The aligned grid samples at 2 and 6 (`99`, `00`); `offset1` at 5 (`99`), `offset2` at 4 (`99`). One hold length fits all | evidence-reading error |
| "CGB `getLyReg` +1 window": `halt/m1int_ly_2` [Cgb] reads the next LY four dots before the boundary, while `enable_display/frame*_ly_count_1` and the `dma/*_ly_*` ladders read the old LY at the same dot | Not an LY-read law. The CGB wakes from HALT one M-cycle later than the DMG (D2), so the row's read is one M-cycle later than the same row's on `dmg08`; LY changes at the same `p` on both | evidence-reading error |
| `enable_display/frame{0,1}_m2stat_count_ds_2` (want mode 2) and `ly0/lycint152_ly0stat_ds_2` (want mode 1) "read the identical state" | They sample at `p = 3` and `p = 1`. In our model the LYC-synced double-speed stream runs one double-speed M-cycle late, which maps both onto the same dot | evidence-reading error |
| `halt/m0int_m0stat_scx{3,4}_2`, `halt/lycirq_m2stat_2`, `halt/m1int_ly_2`: `dmg08` and `cgb04c` differ | Real model difference: the HALT wake check is 2 dots before the dispatch sample on DMG and 4 on CGB | model difference |
| `m0enable/disable_{,scx3_,scx4_,scx7_}2`, `m2enable/disable_1`, `m0enable/late_enable_2`, `lycEnable/late_ff4{1,5}_enable_2`, `m1/m1irq_late_enable_2`: `dmg08` and `cgb04c` differ | Real model difference: CGB writes take effect `(1,2]` dots later than DMG writes (D3); the DMG `disable_1` cases additionally fire through the STAT-write glitch | model difference |
| interrupt rises and modes 1/2/3 are one dot earlier in double speed, relative to the LY change, than in single speed, while LY, the LYC-flag clear, the line-153 reset and the mode-0 flip are not | Two independent ladders per event and per speed (aligned + shifted grid) give the same split, and the two aligned SCX ladders confirm the mode-0 row at both speeds. Treated as real | speed difference |

Reference-asset remarks: none of the rows used disagrees with a sibling. The
gbmicrotest rows are DMG-only captures; nothing in them resolves below one
M-cycle, so "DMG = CGB single speed" is established only at that resolution.
The `lcd_offset` and `_ds` rows are `cgb04c` only.

Found while implementing the grid (stage 5) — none is a conflict between
hardware rows:

| observation | resolution | kind |
|---|---|---|
| `speedchange2_lcdoff_*` leave onto the `offset1` grid although their `stop` runs two dots later in our double-speed frame than `offset1`'s | Our double-speed frame is not one frame: entered by `stop` it trails the hardware by a dot (a sample at `p` sees our dot `p - 3`), enabled in double speed it leads by a dot (`p - 1`); single speed is `p - 2`. Both are odd-`p` grids, so no double-speed row sees the 2 dots. Under `Derived` double speed has the one frame `p - 1`: entering advances the PPU two dots, leaving holds it one | model error (ours) |
| CGB STAT bit 6 "one T-cycle later than the mode bits" (the legacy two-phase write) | `lycEnable/late_ff41_enable_lcdoffset1_{1,2}`: an LYC enable sampled at `p = 1` still meets the ending line's match (which the `late_ff41_enable_{1,2,3}` aligned rows end at `p (3, 4]`), so bit 6 is in by `p = 3` — the same two dots as the mode bits. A bit-6 lag of a whole M-cycle is a fit to the aligned grid | evidence-reading error (ours) |
| the mode-0 STAT source "ends when the OAM one starts" | `m0enable/late_enable_lcdoffset1_{1,2}`, `m1/ly143_late_m0enable_lcdoffset1_{1,2}`: a mode-0 enable landing before `p = 4` fires. The two sources overlap for two dots (OAM from `(1, 2]`), which is the STAT blocking of mooneye `stat_irq_blocking` seen from the write side | evidence-reading error (ours) |
| the CGB line-start OAM read "window" (open for three dots after the line start) | `oam_access/preread_lcdoffset1_{1,2}` read at `p` = 1 and 5 — open, blocked — and the aligned `preread_{1,2}` at -2 and 2. One lock instant in `(1, 2]` fits all four; the window was the `offset1` read placed on the wrong side of the aligned one | evidence-reading error (ours) |
| `dma/gdma_cycles_*_ds_{1,2}`, `hdma_cycles*_ds_{1,2}`, `hdma_start*_ds_{1,2}` read the mode-0 flip two dots later than the LYC rung formula puts them | Their kernels wait in `halt`, and a halted CGB wakes one M-cycle after a running dispatch (D2): two dots in double speed. `gdma_cycles_2xshort_ds_{1,2}` (two transfers, still two dots) rules out a per-transfer cost | evidence-reading error (ours) |
| the first row of the double-speed `scx_during_m3` captures "needs line 0's handler four dots late" (the legacy line-0 SCX deferral of 0) | Comparing captures only: the first row of rung `n` equals the other rows of rung `n + 1` in all eight `scx_during_m3/scx_0060c0/scx_during_m3_ds_*` captures and in `window/on_screen/late_wx_ds_{1,2}`. Line 0 is one rung, two dots, late — the OAM rise at `(2, 3]` against `(0, 1]`. The four dots were the legacy dispatch, one M-cycle late, with the deferral removed to match | model error (ours) |
| line 153 in double speed: FF41 shows the LYC=153 flag at `p = 9` (`ly0/lycint152_lyc153flag_ds_3`), but a LYC=153 write first effective at `p = 8` raises nothing (`lycEnable/lyc153_late_ff45_enable_ds_6`; `..._ds_lcdoffset1_2` at 7) | Not one instant: the comparator stops taking a new match on its single-speed dot while the flag reads set two dots longer. Kept as two instants (`LYC153_END_DOT`, `LYC153_FLAG_END_DOT_DS`); the single-speed brackets `(6, 10]` (read) and `(6, 9]` (write) do not separate them | open |

**HALT entry.** `halt/late_m0irq_halt_m0stat_scx{2,3}_*`, their IME=1 twins
`late_m0int_halt_m0stat_*` and `late_m0irq_halt_dec_scx{2,3}_{1,2}` step a HALT
opcode one M-cycle at a time towards the mode-0 rise. `P` is the M-cycle after
the opcode's fetch (HALT's prefetch); the samples are `p`, the rise is at
`(258, 259]` for SCX 3 and `(257, 258]` for SCX 2.

| `P` samples at | rows | captured |
|---|---|---|
| 254 (SCX 3) | `late_m0irq_halt_m0stat_scx3_{1a,1b,1c}`, `late_m0irq_halt_dec_scx3_1` | halts; resumes on the M-cycle sampling 262 on `dmg08`, 266 on `cgb04c` (D2); `dec` runs once |
| 258 (SCX 3) | `..._scx3_{2a,2b}` | halts; resumes on 266 on **both** |
| 262 (SCX 3) | `..._scx3_{3a,3b}`, `late_m0irq_halt_dec_scx3_2` | does not halt: the next opcode runs from `P` with PC not advanced (`dec` runs twice, the stream is one M-cycle long) |
| 254 / 258 (SCX 2) | `late_m0irq_halt_dec_scx2_{1,2}` | halts / does not |

So the entry check is `P`'s ordinary sample on both models (the flag at 258
is seen by a `P` sampling 258, the one at 259 is not), and the M-cycle after
`P` wakes only on a flag that stood at `P`'s sample: on DMG the half-M-cycle
late wake check (D2) starts one M-cycle further on. The CGB check, a whole
M-cycle before the dispatch sample, gives the same instants without a
separate rule.

## Against today's model

Our post-tick PPU dot is the aligned single-speed sample clock: `dot = p - 2`
(a read whose M-cycle starts at our `n:452` returns the state of dot `n+1:0`).

| event | derived, as `dot` (SS) | ours | on the aligned grid | elsewhere |
|---|---|---|---|---|
| OAM rise, lines 1..143 | `(-1, 0]` | 0 | identical | identical |
| LYC rise | `(1, 2]` | 4 (`(N,4)`) | identical (next sample is 4) | 2 dots late: on `offset1`/`offset2` the dispatch lands one M-cycle late (measured: our PPU is 4 dots further on at the ISR's reads), on `offset3` 2 dots |
| line-0 OAM rise | `(1, 2]` | 4 | identical | same |
| VBlank IF / mode-1 STAT | `(1, 2]` | 4 (`144:4`) | identical | same |
| LYC=0 on line 153 | `(8, 12]` | 12 | identical | — |
| mode-0 rise | `(253, 254] + SCX` | the render's flip dot, committed up to an M-cycle around it | identical thresholds | sub-M-cycle position carried by `Ppu::m0_stat_flip_reached`, `m0sh_age` |
| double speed: OAM rise → LYC rise | 2 dots (one DS M-cycle) | 4 dots (two) | — | the LYC-synced DS stream runs one DS M-cycle late against the OAM-synced one |
| `offset3` grid | 2 dots from `offset1` | same grid as `offset1` (`lcd_offset/offset{1,3}_*` dispatch at the same cycle count and scan position); the 2 dots are carried in `lcd_phase_hd` | — | — |
| CGB HALT wake | one M-cycle before the dispatch sample, every source | per-event masks | — | — |

Because our LYC-class rises sit *on* an aligned M-cycle boundary instead of 2
dots before it, every observable the hardware resolves there has to be
re-created by a compensating term:

| code | what it stands in for |
|---|---|
| `Interconnect::ack` `ack_squash_dots` 6-dot widening on line 0/153 and line-start dots (`interconnect/speed.rs`) | the LYC / line-0 OAM / VBlank rise being 2 dots before the boundary, hence already inside the previous M-cycle |
| `Ppu::stat_update_halt_masks` (`stat_halt_late`, `m0_rise`, `lyc_rise`), `Bus::pending_halt_wake`, `Interconnect::halt_wake_mid_impl`, `Ppu::halt_refetch_read_override` | one rule: wake iff the flag was set 2 (DMG) / 4 (CGB) dots before the dispatch sample |
| `EAGER_READ_DEBT_HD_SS` / `_DS` in `Ppu::read_pos_hd`, `Ppu::isr_read_carry_hd` (+4 hd OAM ISR, +2 hd mode-0 ISR, -4 hd DS mode-0 ISR) | FF41 sampled on a different instant from FF44/FF0F, then re-aligned per anchoring interrupt; in the derived model every register is read at the one sample instant |
| `ppu/stat_irq/read_laws.rs` line-start arms (line 0, line 144 hold, visible-line back-dates), `read_laws_exit.rs` exit arms and `over` (`-2` polled / `+2` carried or shifted) | mode 2 at `(2,3]`, mode 1 end at `(1,2]`, mode 3 at `(82,83]`/`(81,82]`, mode 0 at `(254,255]+SCX` read at one instant |
| `ff0f_stat_peek`, `ff0f_ly0_pulse_mask`, `ff0f_cgb_ds_glitch_m0_mask`, `arm_ff0f_if_squash` (`ppu/stat_irq/ff0f.rs`) | the IF bit being set mid-M-cycle |
| `lcd_shift_dots`, `lcd_phase_hd`, the leave `k = 2 / 6` and `post_switch_exit_hd` (`interconnect/speed.rs`, `read_laws_exit.rs`), `Ppu::sb_dsa8` | the real CPU grid phase after a speed switch |
| `ly_for_comparison*`, `compare_ly_shift`, `compare_ly_irq_shift`, the line-153 LY hold in `engine.rs` | LY at `p = 0`, flag clear `(1,2]`, LY=153 for 6 dots, LYC=0 at `(10,14]` |
| `stat_ev` / `stat_lyc_ev` / `lyc_ev_m` staging delays (6 / 8 / 2 dots) | the write-commit instant (DMG +0, CGB `(1,2]`) against rises that are themselves 2 dots early |

## Render-register writes

A write to a rendering register is placed by the sample instant `p` of its
M-cycle, like every other access; `θ` is the cut-off: a write sampled before
`θ` reaches the named fetch, one sampled at or after it does not. Rungs are
gambatte `cgb04c` captures (image rows compared pixel for pixel, `out0` /
`out3` rows by the mode-3 length they read back).

| register → what it reaches | single speed | double speed | both |
|---|---|---|---|
| SCY → tile `n`'s map read (row select) | `scy/scy_during_m3_{2,3}`: 86 reaches tile 0, 90 does not; `_{4,5}`: 94 / 98 for tile 1; tail write of `_{2,3}`: 238 reaches tile 19, 242 does not | `scy_during_m3_ds_{2,3}`: 87 / 89 for tile 0; `_ds_{6,7}`: 95 / 97 for tile 1; tail of `_ds_{4,5}`: 239 / 241 for tile 19 | `θ = (87, 88] + 8n` |
| SCY → tile `n`'s low / high data reads | tail of `_{2,3}`: 242 misses the low read and reaches the high one | tail of `_ds_{3,4}`: 241 reaches both, 243 only the high read; `_ds_2`: 245 neither | low `θ + 2`, high `θ + 4` |
| LCDC.5 set again (window re-enable) → the WX = 7 window start, fine scroll `s` | `window/late_reenable_{1,2}`: 94 draws, 98 does not; `_scx2_{1,2}`, `_scx3_{1,2}` the same; `_scx5_{1,2}`: 98 / 102; `_wx0f_{1,2}` (WX = 15): 102 / 106 | `late_reenable_ds_{1,2}`: 93 / 95; `late_reenable_scx5_ds_{1,2}`: 99 / 101 | `θ = (94, 95] + s`, the WX row's |
| LCDC.2 → OAM entry `n`'s height compare, 16 → 8 | `sprites/late_sizechange_sp00_{1,2}`: 2 / 6; `_sp01_{1,2}`: 2 / 6; `_sp02_{1,2}`: 6 / 10; `_sp39_{1,2}`: 78 / 82; `late_sizechange_{1,2}` (entry 9): 18 / 22 | `_sp00_ds_{1,2}`: 3 / 5; `_sp01_ds_{1,2}`: 5 / 7; `_sp39_ds_{1,2}`: 81 / 83; `late_sizechange_ds_{1,2}`: 21 / 23 | `θ = (3, 4] + 2n` |
| LCDC.2 → the same, 8 → 16 | `late_sizechange2_sp00_{1,2}`: 2 / 6; `_sp01_{1,2}`, `_sp02_{1,2}`: 6 / 10; `_sp39_{1,2}`: 82 / 86 | `late_sizechange2_sp00_ds_{1,2}`: 3 / 5; `_sp01_ds_{1,2}`: 5 / 7; `_sp39_ds_{1,2}`: 81 / 83 | `θ = (4, 5] + 2n` |
| LCDC.5 cleared → the window start at WX = `w`, fine scroll `s` | `window/late_disable_early_scx03_wx{0f,10,11,12}_{1,2}`: with `s` = 3 a clear sampled at 106 leaves a bare line for WX 15 to 18 and one at 110 does for none | `late_disable_early_scx00_wx{0f,10}_ds_{1,2}`: 103 / 105 for WX 15 and 16; `..._wx{11,12}_ds_{1,2}`: 105 / 107 for WX 17 and 18 | `θ = (88, 89] + w + s` |
| LCDC.5 cleared → the decided start is called off (the line runs one to three dots over bare; from the cut-off on the window draws) | `late_disable_late_scx03_wx{0f,10,11}_{2,3}` and `..._wx12_{1,2}` with the `early` rows: sampled at 110 the line reads mode 3 on the bare exit and mode 0 four dots on, for WX 15 to 18; at 114 mode 3 four dots on | `late_disable_late_scx00_wx0f_ds_{1,2}`: 107 called off, 109 drawn; `..._wx10_ds_{1,2}`: the same | four dots after the row above: `θ = (92, 93] + w + s` |
| WX → the WX = 7 window start, fine scroll `s` | `window/late_wx_{1,2}`: 94 stops it, 98 does not; `late_wx_scx2_{1,2}`, `late_wx_scx3_{1,2}` the same; `late_wx_scx5_{1,2}`: 98 / 102 | `late_wx_ds_{1,2}`: 93 / 95; `late_wx_scx5_ds_{1,2}`: 99 / 101; `window/on_screen/late_wx_ds_{1,2}` (images) | `θ = (94, 95] + s` |

Tiles are eight dots apart from the first one on, and the three reads of a
tile two dots apart. Each cut-off is the same `p` at both speeds: the
double-speed write lands one dot after its sample where the single-speed one
lands two, and the fetch it races is one dot earlier in `p` (as mode 3 is).

**Every LCDC bit, and object lines.** The mealybug photos scan one write
across the fetch steps a dot at a time: the handler's writes sit at fixed `p`
(sources: `src/ppu/*.asm`; the OAM interrupt anchor of
[Method and conventions](#method-and-conventions)) and each 8- or 16-line
band carries an object one X further right, which puts `P` dots of object
fetch ahead of the tiles behind it (Pan Docs, "OBJ penalty algorithm": 11,
10, 9, 8, 7, 6, 6, 6 for an object at X 0 to 7). `n` counts tiles from the
one at x 0-7; `e` is the dot the pipeline pops again on after an object's
fetch (`p - 2`); a pixel "pops on dot `d`" (pixel `x` of a bare line on
`97 + x`).

| bit → what it reaches | CGB (CPU CGB C) | DMG (blob) |
|---|---|---|
| LCDC.3 → tile `n`'s map read | `m3_lcdc_bg_map_change_cgb_c.png` (set at `p` = 106, clear at 114): the tile at x 8-15 takes the other map on lines 0-7 only (`P` = 11) and the one at x 16-23 on lines 8-63 (`P` = 10 to 6); with an X 8 object (lines 64-71, 11 dots ahead of x 16-23 only) no tile does. `θ = (87, 88] + 8n + P`, SCY's | `..._dmg_blob.png`: x 8-15 on lines 0-23 (`P` = 11, 10, 9), x 16-23 on lines 24-63 (`P` = 8 to 6); none on lines 64-87 (X 8, 9, 10). `θ = (89, 90] + 8n + P` |
| LCDC.4 → tile `n`'s low / high read | `m3_lcdc_tile_sel_change_cgb_c.png` (set 106, clear 114; tile at x 8-15): both planes new on lines 0-23 (`P` = 11, 10, 9), low old / high new on lines 32-39 (`P` = 7). Low `θ = (89, 90] + 8n + P`, high two later | `..._dmg_blob.png`: both new on lines 0-39 (`P` = 11 to 7), low old / high new on lines 40-63 (`P` = 6). Low `θ = (91, 92] + 8n + P`, high two later |
| LCDC.4, a write sampled on the dot after the cut-off | caught in the read. A clear returns the tile number, a set the last byte read in the $8000 addressing mode (an object plane, or a BG plane read with LCDC.4 set, a read caught in a clear included). `m3_lcdc_tile_sel_change2_cgb_c.png` (set / clear at 122 / 130, 146 / 154, 170 / 178; `P` = 19 to 12 by band): lines 24-31 on the low reads, lines 40-47 on the high reads — the first set shows the object's high plane, the later ones the plane of the tile the previous clear caught, each clear the tile number. `m3_lcdc_tile_sel_change_cgb_c.png` lines 24-31, 40-63 and 128-143. Age `m3-bg-lcdc` [Cgb] line 64: clear at 130 (x 40, `$55`), set at 146 (x 56, `$00`). Double speed: gambatte `bgtiledata/bgtiledata_spx08_ds_4` [cgb04c] | none: the read takes the old area (`..._dmg_blob.png` lines 40-63, the clear on the low read of x 16-23) |
| LCDC.2 → an object's low / high plane | a write sampled by `p = e - 6` / `e - 4`. `m3_lcdc_obj_size_change_scx_cgb_c.png` (8x16 → 8x8 at 138; X 32 object, `e` = 143 on lines 64-79 and 142 on lines 80-127): low 8x16 and high 8x8 on both. `m3_lcdc_obj_size_change_cgb_c.png` (8x8 → 8x16 at 150; X 32 / 33 object, `e` = 154 on lines 0-15, 152 on lines 16-31): low 8x8 / high 8x16, then both 8x8 | by `p = e - 3` / `e - 1`. `m3_lcdc_obj_size_change_dmg_blob.png` (8x8 → 8x16 at 126; `e` = 127 for the X 16 object of lines 0-15, 126 for the X 17 one of lines 16-31): low 8x8 / high 8x16, then both 8x8. `..._scx_dmg_blob.png` (8x16 → 8x8 at 138; X 32 object, `e` = 139 on lines 0-15, 138 on lines 16-31): low 8x16 / high 8x8, then both 8x16 |
| LCDC.0 → the pixel popping on dot `d` | a write sampled by `p = d - 2` (`m3_lcdc_bg_en_change{,2}_cgb_c.png`, exact with the fetch rows' landing dot) | by `p = d - 1`, either direction, and pixel 0 by `p = d`. `m3_lcdc_bg_en_change_dmg_blob.png` (off at 106 and 126, on at 118 and 134): lines 0-7, where pixel `x` pops on dot `108 + x`, are blank on x 0-10 and 19-26; with an X 2 object (lines 16-23) pixel 0 pops on dot 106 and is blank, with an X 3 one (lines 24-31) pixel 1 pops there and is drawn |
| LCDC.5 cleared → the tile a drawing window ends before | — (the rows above) | sampled with LCDC.6, on the tile-number read's cut-off. `m3_lcdc_win_en_change_multiple_wx_dmg_blob.png` (WX = LY; clear at 98 and 126): line 1 keeps a second window tile and line 2 does not; lines 17-21 show three window tiles and line 22 two; lines 23-29 two and line 30 one |
| LCDC.5 → the window start at WX = `w`, on dot `T` | — (the rows above) | a clear sampled by `p = T` stops it, a set sampled by `p = T` starts it. See "The DMG window start" below |

Read together: a CGB write reaches the pixel pipeline two dots after its
sample (`p + 2` as a line dot) and a DMG one a dot after; a CGB fetch step,
BG or object, forms its address on the dot before its read, the DMG on the
read dot, and the DMG's object planes and first pixel see a write a dot
before its other consumers do. One landing dot per model
(`line_clock::lcdc_pipe_lag`) and each consumer's own step replace the
per-speed delays the legacy clock staged LCDC by.

**The DMG window start.** One ROM scans both LCDC.5 edges across the start
a dot a line: mealybug `m3_lcdc_win_en_change_multiple_wx` writes WX = LY at
`p` = 86, clears LCDC.5 at 98 and 126 and sets it at 106 and 134, over a
light BG and a black window. The repository has it on two consoles,
photographed and redrawn (`photos/` and `expected/`, `DMG-blob` and
`DMG-CPU B`). The `expected/` PNGs are screenshots of the author's emulator,
which he believes correct, and `photos/` the consoles themselves (README),
so the photographs were read directly: fitted to the 160 × 144 grid, each
LCD pixel about 14 photo pixels wide on the blob and 10 on the CPU B. The
two `expected/` PNGs differ on lines 16 and 44 only. With `T = 90 + w` the dot
a WX `w` window starts on (pixel `w - 7` pops there on a bare line):

| lines | write against `T` | DMG-blob photograph | DMG-CPU B (its PNG; the photograph where a number is given) |
|---|---|---|---|
| 6, 34 | clear at `p = T + 2` | one window tile (`w + 1` pixels on line 6), then BG | the same |
| 7, 35 | clear at `p = T + 1` | one window tile: 8 dark pixels from 0 and from 28 | the same |
| 8, 36 | clear at `p = T` | no window | the same |
| 15, 43 | set at `p = T + 1` | no window | the same |
| 16, 44 | set at `p = T` | the window one pixel late: line 16's left edge on line 17's (9.7 and 9.7, where lines 17-29 step a pixel a line), line 44's on line 45's (37.9 and 38.1) | in time: line 16's edge 0.8 pixel left of line 17's (8.9 and 9.7). Line 44, the first dark row under a light one, is too blurred to place; the PNG has both in time |
| 17, 45 | set at `p = T - 1` | in time | the same |
| 15, 39 | a match with LCDC.5 clear, `w - 7` a multiple of 8 | one lighter pixel on `w - 7` = 8 (5.6 σ above its neighbourhood, the strongest outlier of lines 9-15) and 32 (in the PNG; not resolved in the photograph) | the same in the PNG |
| 0, 1 | clear at `p` = 98, `T` = 90, 91 | `w + 9` window pixels: a second window tile | the same |
| 2-7 | clear at 98, `T` = 92..97 | `w + 1` window pixels: the first tile, cut at the left edge | the same |

Gambatte's hex rows put the same set cut-off on `dmg08`: a WX 7 window has
`T = 97 + SCX`, and `window/late_reenable_{1,2}` (set at `p` = 94 / 98),
`_scx2_{1,2,3}` and `_scx3_{1,2,3}` (94 / 98 / 102), `_scx5_{1,2,3}` (98 /
102 / 106) and `_wx0f_{1,2}` (WX 15, `T` = 105: 102 / 106) read the long
line for every set sampled by `p = T` and the bare one after it.
`late_reenable_scx5_2` is the set at `p = T` exactly, the lines 16 and 44
of the photograph, and its `dmg08` value is the window's.

One instant explains every line. An LCDC write sampled at `p` lands half a
dot after the pixel of dot `p` pops, on the clock edge the window logic's
own flip-flops take their inputs on, and loses to them:

- the window-mode latch is set by a one-dot pulse starting on `T`, and held
  clear while LCDC.5 is clear. A clear that has landed by `T` keeps it
  clear. A set landing inside the pulse (`p = T`) sets it half a dot late,
  after the pixel clock's next edge has begun: one more pixel is clocked
  out before the fetcher restarts. That edge is what the two consoles
  disagree on, the CPU B taking the write before it and the blob after.
- the restarted fetcher latches its tile number a dot and a half after `T`.
  A clear at `p = T + 1` lands on that latch and after it: the tile is the
  window's (lines 7, 35). The same holds for every later tile, which is the
  row above.
- a clear landing between the start and that latch (`p = T`) ends the
  window mode with the fetch running: it reads a BG tile, and the line is
  still the restart longer.
- the WX comparator's output also holds back the BG shifter's tile load
  for the dot it is high. When the match starts no window and falls on a
  tile boundary, the shifter runs one pixel empty and the tile follows a
  pixel late (lines 15, 39; Pan Docs, "Pixel FIFO", has the same pixel for
  a WX matched again inside a drawn window).
- the pixel counter the comparator reads does not move with LCDC.5, so the
  columns a WX < 7 window loses off the left edge stay lost when it is
  switched off (lines 2-7).

The five mechanisms are the DMG-CPU B netlist's (dmg-schematics, in
GateBoy's transcription: the one-dot request `NUNU`, the window-mode latch
`PYNU` held clear by `XOFO` = not LCDC.5, its delayed copy `NOPA` whose
difference restarts the fetcher and stops the pixel clock, the tile-number
flip-flops clocked by `LABU` on the half dot, and `PANY` keeping the
comparator's match out of the tile-load trigger `RYFA`). The half-dot
placement of the write is the one number taken from the captures, and it is
the cut-off the LCDC.3 and LCDC.6 rows above already have.

In code: `Ppu::dmg_window_enabled` (the window logic reads LCDC.5 from the
pipeline's view, on the dot after the sample), the start request living
through `T + 1` (`window_trigger_step`, `Render::win_pending_until`),
`Ppu::dmg_window_match_holds_tile_load`, and the left-edge cut kept in
`window_abort_render`. `Model::Dmg` is the blob. Unit test:
`dmg_window_start_against_lcdc5_and_wx_writes`
(`ppu/render_tests/window.rs`), the ROM's kernel on a bare `Ppu`, lines
0-47 against the rows above.

**Palette writes on the DMG.** A DMG palette register reads `old | new` on
the dot its write is sampled on and the written value from the next dot,
the one an LCDC write lands on. With `p` the sample, the pixel popping on
dot `p` (x = `p - 97 - SCX` on a bare line) is drawn through the OR of both
values, so a bit that rises shows one pixel before a bit that falls.

| ROM | writes (sample `p`; all `ld (c),a`) | captured |
|---|---|---|
| mealybug `m3_bgp_change`, the DMG-blob **photograph** (`photos/DMG-blob/m3_bgp_change.jpg` in the mealybug repository: about 17 photo pixels per LCD pixel, fitted to the 160 × 144 grid and read at each pixel's centre) | SCX 0, every pixel colour 0; BGP `b` = `swap(LY)`, so colour 0's shade is `LY / 16 mod 4`. `b + 1` at 98 and `b` at 110; `b + 2` at 170, `b` at 182; `b - 1` at 242, `b` at 254 | a pulse to a darker shade covers thirteen pixels (x 1-13, 73-85, 145-157) and one to a lighter shade eleven (x 2-12, 74-84, 146-156): the middle pulse in all nine 16-line bands, the outer two wherever the glare and the bezel leave them readable. Between shades 1 and 2, where neither value holds the other's bits (lines 16-31 left, 32-47 right, and their repeats), eleven pixels sit between two pixels darker than both |
| age `m3-bg-bgp-dmgC.png` | every pixel colour 0; `$FF` at `70 + 4n` and `$E4` 12 dots on, `n` = 4..12, each at SCX 0..7 | every pulse is black from the pixel popping on the `$FF` write's dot through the one popping on the `$E4` write's: thirteen pixels from x = `p - 97 - SCX` where the screen holds them all (lines 32, 33, 40-45, 48-79), and up to the closing write's pixel where the left edge cuts it (lines 8, 16-20, 24-31, 34-39, 46, 47) |
| gambatte `dmgpalette_during_m3/dmgpalette_during_m3_{1..5}`, `_scx1_{1,4}`, `_scx2_1`, `scx3/dmgpalette_during_m3_{1..5}`, `lycint_dmgpalette_during_m3_{1..4}` [dmg08] | every pixel colour 0 under BGP `$FF`; `$00` at `86 + 4(n-1)` and `$FF` at `258 - 4(n-1)` (`lycint`: 90 and 254); line 0's handler four dots late | the `$00` → `$FF` edge is black from x = `p - 97 - SCX` on every rung (157, 153, 149, 145 at SCX 0; 148 at SCX 1; 159 at SCX 2; 158 to 142 at SCX 3) |

**The first pixel is latched past the write.** Four sources put pixel 0
after a write the other pixels are still inside (the gambatte one is a
picture checked by eye, below: what it holds is that no strip stands at the
edge):

| ROM | write | pixel 0 |
|---|---|---|
| age `m3-bg-bgp-dmgC.png` lines 9 and 21 | `$FF` → `$E4` sampled on the dot pixel 0 pops on (98 at SCX 1, 102 at SCX 5) | white, the written value; lines 8 and 20, one SCX step back, have the blend black on x 1 |
| the same, lines 32 and 44 | `$E4` → `$FF` sampled a dot after pixel 0 pops (98 at SCX 0, 102 at SCX 4) | white, the old value and not the blend |
| gambatte `dmgpalette_during_m3_scx1_4` [dmg08], lines 1-143 | `$FF` → `$00` at 98, SCX 1 | white |
| mealybug `m3_lcdc_bg_en_change`, DMG-blob photograph and `_dmg_blob.png`, lines 16-23 | LCDC.0 cleared at 106, landing on dot 107; an X 2 object puts pixel 0 on dot 106 | blank, where pixel 1 of lines 24-31, popping on that dot, is drawn |

Pixel 0 leaves the pipe after the write of its own dot has gone through: it
shows the written palette where another pixel shows the blend, and an
LCDC.0 change a dot before any other pixel does. It still shows the old
palette when the blend is the next dot's. That orders the events inside a
dot — the other pixels' latch, the end of the write (the palette settled,
LCDC changed), pixel 0's latch, the start of the next dot's write — and
makes the stretch a palette reads `old | new` for shorter than a dot. The
mixer reads LCDC.0 and all three palettes for pixel 0 as that dot's write
leaves them (`Ppu::first_pixel_latch`). Only BGP and LCDC.0 have a capture
there; OBP0 and OBP1 keep the blend (the latch is BGP's alone), since no capture has an
object-palette bit falling on pixel 0. The LCDC.1 clear that reaches pixel
0 a dot early on `Model::Dmg` (`Ppu::dmg_lcdc_write_conflict`, mealybug
`m3_lcdc_obj_en_change`) is the same order.

**The `dmg08` palette references draw no blend.** On the `$FF` → `$00`
edge the gambatte `_dmg08.png` is white from x = `p - 97 - SCX`, the pixel
the photograph has still dark. Eight ROMs differ from the rule above by
that one pixel a line and by nothing else:

| ROM | lines whose `$00` write has `p - 97 - SCX` ≥ 1 | pixels |
|---|---|---|
| `dmgpalette_during_m3_3`, `_scx1_4`, `scx3/dmgpalette_during_m3_4` | line 0 (`$00` at 98, 102, 102) | 1 |
| `dmgpalette_during_m3_{4,5}`, `scx3/dmgpalette_during_m3_5` | 0-143 | 144 |
| `lycint_dmgpalette_during_m3_{3,4}` | 1-143 | 143 |

The kernel is `ei; jp $1000`, 10 to 14 NOPs (`_1` .. `_5`), `ldff(c),a`
(`$00`), `dec a`, NOPs, `ldff(c),a` (`$FF`) at a fixed address, from a NOP
sled. From the start of the dispatch to the end of the write M-cycle that
is 88 to 104 dots for the `$00` and 260 to 244 for the `$FF`; the `lycint`
kernels have no `ei` and a dispatch four dots later. `p` is that count less
2. Three sources have a colour-0 3 → 0 write on the very dot of
`dmgpalette_during_m3_4`'s `$00` (100 dots after a mode-2 dispatch from a
NOP sled, SCX 0, opcode `$E2`):

| source | console | x 0, 1, 2 |
|---|---|---|
| mealybug `m3_bgp_change`, the photograph, lines 48-63 and 112-127 (the `b + 1` write) | DMG-blob | dark, dark, light. Re-measured per LCD pixel (pitch 16.2 photo pixels, the mean of each pixel's middle half, red plus green): x 0-1 at 98 and 93, x 2-12 at 164-172, x 13 at 85 on lines 48-63; 72 and 66, 136-139, 58 on lines 112-127 |
| age `m3-bg-bgp-dmgC.png` line 8 (`$FF` → `$E4`, LCDC `$91`) | DMG-CPU-08 board, CPU C blob, verified 2021-11-12 (the ROM's header comment) | black, black, white |
| gambatte `dmgpalette_during_m3_4_dmg08.png` lines 1-143 (LCDC `$91`) | DMG-CPU-08 board, CPU not recorded | black, white, white |

Lines 16-31 and 80-95 of the photograph (colour 0 going 1 → 2 → 1) have x 1
and x 13 darker than either shade (lines 16-31: 104 and 98 against 116-121
for the eleven pixels between and 167 past them): an OR of the two values,
which no single instant draws. Age's author compared at one pixel: the unclipped
pulse of line 52 is x 5-17 on `-dmgC`, 6-17 on `-ncmBC` and 5-16 on `-ncmE`.
SameBoy stages the same OR for one cycle (`GB_CONFLICT_PALETTE_DMG`).

A `_dmg08.png` is not a capture. In the history of
pokemon-speedrunning/gambatte-core, which keeps the SVN log:

- All 133 `_dmg08.png` were added by one commit (r246, 2011-07-23, "tons of
  re (cgb _and_ dmg)", "Ran 2755 tests. 0 failures."). They and the 198
  `_cgb04c.png` are written alike: RGBA, a 3780 px/m `pHYs`, no other
  ancillary chunk. A DMG has no video output; one program wrote both
  consoles' pictures, and gambatte draws every one.
- The directory's older pictures, `<stem>.png` and `<stem>_gba.png`, are in
  the 2007 import, carry `Created with The GIMP` and a November 2006 `tIME`.
  Each `_dmg08.png` with a `_gba.png` beside it (13 of the 17) is that
  file's exact negative: the 2011 `.asm` swaps the two palette values of
  the 2007 binary (in `dmgpalette_during_m3_4` the set-up's `ld a, 00` /
  `dec a` is `ld a, ff` / `inc a`, and the handler's `inc a` at `$100E` and
  `dec a` at `$1032` change places). One picture for the DMG and the GBA.
- gambatte moves a DMG palette at one instant (`LCD::dmgBgPaletteChange`:
  `update(cc)`, then the new value), so its frame cannot hold the blend.

What the eye checks on such a picture is whether a black strip stands at
the screen edge, and there every rung agrees with the rule: a strip
wherever `p - 97 - SCX` ≥ 1 and none at 0 (`_scx1_4`, the first pixel) or
below. Only the strip's width, one pixel more on hardware, is not in the
picture: the `$FF` edge is at x = `p - 97 - SCX` on every rung, so the
picture's white run is as long as the two writes are apart (148 pixels for
148 dots on `_4`) where the photograph's is a pixel shorter (eleven for
twelve). Measured: with the palette moved at one instant on the blend dot
all seventeen `_dmg08.png` of the directory match exactly, and mealybug
`m3_bgp_change{,_sprites}` [Dmg] and age `m3-bg-bgp` [Dmg] fail (496, 388
and 62 pixels).

The eight ROMs are out of the gambatte matrix (`tests/gbtr/gambatte/dmg_palette.rs`,
`NO_BLEND_PIXEL`). Measured 2026-12-06: each frame equals its `_dmg08.png`
once the first pixel of every white run that starts at x ≥ 1 is black, and
differs from the picture as shipped. Not known: the CPU of gambatte's console.
gbhwdb lists DMG-CPU-08 boards with CPU C blobs (seven of nine), one
unlettered blob and one CPU B blob; mealybug's blob is unlettered too, and
no source has a palette write on a CPU A or B. A photograph of
`dmgpalette_during_m3_4` on a CPU B console would say whether the blend is
every DMG's.

**`halt/lycint_dmgpalette_during_m3_{1..4}` are CGB pictures.** These four
have no `_dmg08` reference, no hex sibling and no case in upstream's runner,
which opens only `_dmg08.png`, `_cgb04c.png` and `_dmg08_cgb04c.png`. The
harness judged `Model::Dmg` against the untagged `.png`, a 2006 GIMP file
like the others; the handler's bytes are the 2007 binary's. `Model::Cgb`
reproduces all four pixel for pixel. The picture holds the CGB HALT wake,
one M-cycle after the running dispatch (D2), where the DMG wakes on the
running dispatch (`halt/lycirq_m2stat_2_dmg08_out2_cgb04c_out3`): four
pixels on every edge. It also holds CPU CGB C's palette instant, the
written value from the pixel popping on dot `p + 1` and no blend, a fifth
pixel on the edge that darkens; `_gba.png` is the same picture one pixel to
the left, the later revisions' instant
([CGB E and the AGB](#cgb-e-and-the-agb)).

The kernel halts over BGP `$00`, wakes on LYC = LY and runs `jp $1000`,
`9 + n` NOPs, `ldff(c),a` (`$FF`), `inc a`, NOPs, `ldff(c),a` (`$00`). On
the DMG it writes `$FF` at `86 + 4(n-1)` and `$00` at `250 - 4(n-1)`
(`k + 26`, the LYC rung), on the CGB four dots later. A DMG therefore
draws lines 1-143 black from x = `p - 97` of the `$FF` write, or from 0,
through x = `p - 97` of the `$00` write, the blend pixel:

| ROM | `$FF`, `$00` at | DMG, lines 1-143 | the `.png` (CGB) |
|---|---|---|---|
| `_1` | 86, 250 | black x 0-153 | 0-157 |
| `_2` | 90, 246 | 0-149 | 0-153 |
| `_3` | 94, 242 | 0-145 | 2-149 |
| `_4` | 98, 238 | 1-141 | 6-145 |

LYC = 0 matches in line 153, where both writes then fall, so line 0 is
white on both. The four ROMs are out of the matrix (`CGB_PICTURE` of the
same file). Measured 2026-12-06: `Model::Cgb` draws the `.png` pixel for
pixel and `Model::Dmg` draws the table.

In code: `line_clock::dmg_palette_blend_lag` (the blend dot, one before
`lcdc_pipe_lag`'s landing), `Ppu::strobe_tick` (the OR),
`Ppu::first_pixel_latch`. Unit tests: `ppu/render_tests/dmg_palette.rs`.

**Objects on the last pixel position.** Ten objects at X 167 leave the
mode-0 interrupt on the bare line's dot and hold only the mode:
`sprites/10spritesPrLine_10xposA7_m0irq_{1,2}` [dmg08, cgb04c] read FF0F
clear at `p` = 254 and set at 258, where `10spritesPrLine_10xposA7_m3stat_
{1,2}` read mode 3 at 306 and mode 0 at 310. At X 166 the interrupt waits
with the mode (`10xposA6_m0irq_{1,2}`: clear at 306, set at 310). The
interrupt is the pixel position reaching the line's end; an object matched
on that position is fetched after it (`Ppu::m0_flip_events`).

The height compare sees a growing object one dot longer than a shrinking
one: for that dot the bit reads as the OR of its old and new value.

**LCDC.1 does not gate the CGB object fetch.** Every `cgb04c` row that reads
mode 3 on an object line with LCDC.1 clear reads the object-length mode 3:
`sprites/late_disable_ds_1` (clear since VBlank; mode 3 at `p = 355` of a
ten-object line), `sprites/enable/late_disable_ds_{3,4}` (cleared at `p = 29`
of the line before: mode 3 at 361, mode 0 at 363, the bracket
`late_disable_ds_{1,2}` give with it set), and the `cgb04c`-only OAM-DMA rows,
which run on the post-boot LCDC `$91` and never set it
(`oamdma/late_sp{00,01,39}{x,y}_ds_{1,2}`, `oamdma/late_sp39x_{3,4}`,
`oamdma/oamdma_late_speedchange_stat_{1,2}`). The bit hides the pixels only.
The DMG does gate the fetch (`sprites/sprite_late_{enable,disable}_spx*`
[dmg08]).

**Line 0 is an ordinary line.** Its handler starts two dots late (the OAM
rise at `(2, 3]`), so each of its writes is sampled two dots later than on
the other lines; nothing else differs. Where a rung moves one write later,
line 0's row is the next rung's: all eight
`scx_during_m3/scx_0060c0/scx_during_m3_ds_*`, `scy/scy_during_m3_ds_{2,3}`,
`window/on_screen/late_wx_ds_{1,2}`, and the head of the row in
`scx_0360c0/scx_during_m3_ds_{2,3}`. `old/offset_3/scx_during_m3_ds_{1,2}`,
whose two writes move apart, match with that timing and no line-0 term.

**Two pictures of one kernel.** `old/offset_3/scx_during_m3_ds_3` and
`scx_0360c0/scx_during_m3_ds_3` assemble the same handler (SCX 3 at `$1000`,
`$60` at `$1020`, `$C0` at `$1068`: the three writes end on dots 22, 88 and
238 in both) behind the same LCD-on write; their sources differ in the
tile, map and palette set-up only, and so do all seven rungs of the two
directories (`$60` at `$101E + n`, `$C0` at `$106A - n`). The `_cgb04c`
capture of the second draws lines 1-143 on the 8-pixel grid from x 0 and
changes map column at x 144; it passes. The untagged picture of the first
changes column at x 141, the grid of three dropped pixels.

The untagged picture is not a capture, and the tagged one supersedes it
(gambatte-core's history, `test/hwtests`):

| revision | what happened |
|---|---|
| svn r6, 2007-08-22, "Add hwtests" | `hwtests/scx_during_m3/offset_3/` added as ROM binaries and PNGs, no runner. `scx_during_m3_ds_3.png`, byte for byte today's file, is the one `_ds` picture of the directory with GIMP's 72.009 dpi tag (the DMG pictures `_2`, `_3`, `_4` carry it with "Created with The GIMP"); its 2723 white pixels are `#FFFFFF`, which gambatte's CGB conversion cannot output, and two pixels of line 0 keep the `#F8F8F8` of the screenshot it was painted over. The ROM shipped today is a later rebuild (`jp` → `jr` in the set-up, one `nop` less before the LCD-on write; the handler is the same) |
| svn r245, 2011-01-06 | the first `testrunner.cpp`: `_out` hex names only |
| svn r246, 2011-07-23, "tons of re (cgb _and_ dmg)" | the directory moved to `old/`; `scx_0360c0/` added, the same handlers over tiles that mark each tile's edge pixels, its `_ds` rungs with `_cgb.png` references. The runner opens tagged PNGs only (`_dmg08`, `_cgb`), as it does today |
| 2015-03-23, "hwtests: indicate cgb revision tested" | `_cgb.png` → `_cgb04c.png` (CPU CGB C) |

Mapped onto the old ROM's two tiles (columns 0-11 white, 12-31 black), the
seven `_cgb04c` captures equal the old pictures on `_ds_{1,2,4,5,6,7}` and
differ from `_ds_3.png` on lines 1-143, x 141-143, and nowhere else; our
frame of the old ROM is the mapped capture exactly. A solid black/white
edge three pixels off is what the 2011 tiles were drawn to show and the
2007 ones could not. The hex pair `m2int_m3stat/scx/late_scx4_ds_{1,2}`
[cgb04c] writes SCX on the samples `_ds_2` and `_ds_3` do (M-cycles ending
on dots 86 and 88) and reads the line four dots longer after the first and
not after the second: the `_ds_3` write lands inside the two dots after the
fine-scroll compare's first step, so SCX & 7 is 0 by the step that would
drop a third pixel. The three-pixel grid of the old picture needs the old
value still there.

The row is out of the matrix: `SUPERSEDED_BARE_PNG` in
`tests/gbtr/gambatte.rs` drops the bare picture, and the ROM, which has no
other, is counted among the exemptions. (Upstream's `testrunner.cpp`
compares frames under the mask `$F8F8F8`; ours compares exactly, so 2294 of
the row's 2723 differing pixels were that white and 429, three a line, the
column.)

In code: the map read of the line's first tile takes SCY from two fetcher
steps back at both speeds (`map_scy_formed`). A double-speed WX write is held
as many dots past its M-cycle as a single-speed one (`Ppu::stage_write`),
which is one dot more in `p`: our WX ≤ 7 comparator sits on one fixed dot,
a dot after the SCX 0 cut-off above, and only the double-speed rungs resolve
that dot. For a WX write the fine-scroll term is still the legacy
`window_wx_uncatch` / `window_trigger_step` phase bound. For LCDC.5 it is
the rows above: a CGB re-enable is in time if sampled by `p = 94 + s`
measured from the comparator's first match, which stays live until then
(`window_trigger_step`); a clear ahead of a WX 15 to 18 window leaves a bare
line if sampled by `p = m - 2`, `m` our comparator's match dot
(`window_abort_flags`), and calls the decided start off for the next four
dots: landing ahead of the match it withholds the start, and on the bus
when the comparator matches it is met there
(`Ppu::window_start_called_off`). The called-off start costs the line one
to three dots over a bare line (`late_disable_early_*_2` read mode 3 on the
bare exit; `late_disable_wx0f_1`, `late_scx_late_disable_1` [cgb04c] read
mode 0 three dots past it); two are charged (`DECIDED_START_COST`), and no
row resolves it further: every rung that reads such a line is one of those
two samples. The double-speed OAM scan reads
LCDC.2 live (`oam_scan_entry`); a CGB on the derived clock always fetches a
line's objects (`Ppu::obj_fetch_enabled`); the line-0 exception to the held
map column is gone (`render_step`). Unit tests: `ppu/render_tests/ds_writes.rs`.

Three legacy terms these rows show to be compensations:

| legacy term | what the captures say | kind |
|---|---|---|
| `OBJ_ENABLE_LAG`: a CGB object fetch needs LCDC.1 set for five dots | the fetch does not read LCDC.1 at all; ten rows above, no row against | model error (ours) |
| double speed, line 0, fine scroll 0: the map column is not held back when the first tile shifts out whole | line 0 holds it like every line; the exception stood in for the legacy clock's line-0 handler running four dots late instead of two | model error (ours) |
| the double-speed first tile reads SCY live; WX lands a dot earlier than in single speed | the cut-offs are the single-speed ones in `p` | model error (ours) |

## CGB E and the AGB

Sources: the age `-cgbE` / `-ncmE` builds (verified on CPU CGB E; each has a
`-cgbBC` / `-ncmBC` sibling built from the same source with one constant
changed, so `cmp` of the two ROMs lists the differing rungs), the age `-cgbBCE`
builds (one capture for B, C and E), and the wilbertpol `-C` rows, whose
headers record a pass on a CGB and an AGS and which CPU CGB C captures
contradict. All of them enable the LCD and count M-cycles from there, so they
sample the aligned grid (`p = 2 mod 4`, odd `p` in double speed) unless a
speed switch is named. No emulator source was used.

**What is the same.** Every `-cgbBCE` ladder: the mode-3 / mode-0 readings on
bare, object and window lines at both speeds (`stat-mode-ds`,
`stat-mode-sprites{,-ds}`, `stat-mode-window{,-ds,-ncm}`), the STAT interrupt
set (`stat-int`), HALT (`halt/*`), OAM writes, VRAM reads, and the speed
switch (`spsw-mode0`, `spsw-div`, `spsw-stop-prefetch`). The single-speed
`stat-mode` ladder differs in one rung (below), so the mode 2 / 3 / 0
readings are CPU CGB C's at M-cycle resolution. The double-speed halves of
`ly-cgbE` and `lcd-align-ly-cgbE` are the `-cgbBC` builds' byte for byte. The
grid across a speed switch is therefore taken as CPU CGB C's; with it
`lcd-align-ly-cgbE` puts its single-speed rows after 1, 2, 3 and 4 round
trips at `p = 3, 0, 1, 2 mod 4`.

**What differs, single speed.**

| event | CPU CGB C | CPU CGB E / AGB | rows (sample `p`: value) |
|---|---|---|---|
| FF44 changes | `old & new` at `p = 0` and at 1 | `p = 1`: `old & new`; old at 0 | age `lcd-align-ly-cgbE` after two round trips (0: old, where `-cgbBC` reads `old & new`), after three (1: `old & new` in both builds), aligned (-2: old, 2: new) |
| line 153: LY reads 0 | `(5, 6]` | `(6, 7]` | age `ly-cgbE`, `ly-ncmE` (2: `99`, 6: `99`, 10: `00`; `ly-dmgC-cgbBC` 6: `00`); `lcd-align-ly-cgbE` after one round trip (3: `99`, 7: `00`) and after two (4: `99`, 8: `00`); wilbertpol `ly_new_frame-C` (2, 6: `99`; 10: `00`) |
| the previous line's LYC flag clears | `(1, 2]` | `(2, 6]` | wilbertpol `ly_lyc-C` rounds 7, 8 (LYC=2, line 3; 2: `C4`, 6: `C2`), `ly_lyc_144-C` rounds 7, 8 (line 145; 2: `C5`, 6: `C1`), `ly_lyc_0-C` rounds 10-12 (line 1; -2: `C4`, 2: `C4`, 6: `C2`); CPU CGB C: `lycint_lycflag/lycint_lycflag_4`, `ly0/lycint152_lyc0flag_4` (2: clear) |
| line 153: the LYC=153 flag clears | `(6, 10]` | `(10, 14]` | wilbertpol `ly_lyc_153-C` rounds 4, 7, 8 (6: `C5`, 10: `C5`, 14: `C1`); CPU CGB C: `ly0/lycint152_lyc153flag_3` (10: clear) |
| line 0 stops reading mode 1 | `(1, 2]`: a sample at 2 reads mode 0 | `(2, 6]`: it reads mode 1 | age `stat-mode-cgbE`, `stat-mode-ncmE` (`M1E`; 2: `81`, 6: `82`) against `stat-mode-dmgC-cgbBC`, `stat-mode-ncmBC` (2: `80`); wilbertpol `ly00_mode1_2-C` (2: `81`), `ly_lyc_0-C` round 8 (2: `C5`); CPU CGB C: `ly0/lycint152_ly0stat_2`, `enable_display/frame1_m2stat_count_1` |
| OAM reads open at the end of mode 3 | with the mode-0 reading, `(254, 255] + SCX` | one dot later, `(255, 256] + SCX` | age `oam-read-cgbE`, `oam-read-ncmE` against `oam-read-dmgC-cgbBC`: the read at 258 is open up to SCX 3 on C and up to SCX 2 on E, the one at 262 up to SCX 7 / SCX 6; on the LCD-on line the third rung is open up to SCX 1 / SCX 0 |

**Palette writes, single speed.** CPU CGB E shows a BGP write one pixel
before CPU CGB C: age `m3-bg-bgp-ncmE.png` against `m3-bg-bgp-ncmBC.png` (one
ROM, a `$FF` pulse 12 dots long on 72 lines, SCX 0..7) has both edges one pixel
to the left on every line. CPU CGB D does too, for BGP and OBP0: mealybug
`m3_bgp_change{,_sprites}_cgb_d.png` and `m3_obp0_change_cgb_d.png` differ from
the `_cgb_c` photos by exactly the one pixel column before each transition.
`Ppu::stage_write` (10 half-dots where CPU CGB C has 12); with it `Model::CgbE`
reproduces all three `_cgb_d` photos pixel for pixel.

Unchanged at this resolution: the LYC, VBlank and OAM interrupt flags and the
LYC flag's set (`ly_lyc-C`, `ly_lyc_144-C`, `ly_lyc_153-C` rounds 3-6: clear at
`p = 2`, set at 6), line 153's LYC=0 flag and interrupt (`ly_lyc_0-C` rounds
3-6: clear at 10, set at 14), mode 2 (`ly_lyc-C` round 8, `stat-mode-cgbE`).

**What differs, double speed.** The OAM read lock at the start of lines 1..143
and of line 0: the rung sampling `p = 1` reads open in `oam-read-dmgC-cgbBC`
and locked in `oam-read-cgbE` at every SCX; -1 is open and 3 locked in both.
CPU CGB C locks in `(1, 2]`, CPU CGB E in `(-1, 1]`.

**CPU CGB C reads `old & new` for two dots.** `lcd-align-ly-cgbBC` has the
`LY & (LY + 1)` row after two round trips (`p = 0`, the gambatte
`offset2_lyc98int_ly_count_2` sample) and again after three (`p = 1`); no
gambatte row reads FF44 at `p = 1` in single speed (`offset1` reads it at 5
and 9, `offset3` at -1 and 3). In PPU dots: every CGB reads `old & new` on dot
455 and the new line from dot 0, and single-speed CPU CGB C alone already
reads `old & new` on dot 454 (double speed reads the old line there:
`lycint_ly/lycint_ly_ds_1`). `line_clock::ly`; this was the one undecoded rung
of `lcd-align-ly-cgbBC`, which now passes.

**One term for the LY class.** In PPU dots (`dot = p - 2` in single speed,
`p - 1` in double speed) the first four rows put CPU CGB E's single-speed
events on the dots CPU CGB C has them on in double speed: FF44 changes on dot
455 (C single speed: from 454), line 153 reads LY 0 from dot 5 (4), the previous
line's LYC flag clears on dot 1 (0), and line 153's LYC=153 flag clears on dot
9 — inside E's `(10, 14]`, where C's single-speed bracket `(6, 10]` is dots
5..8 and its double-speed one `(9, 11]` dot 9 or 10. So the later revisions
have no speed dependence in these four, and the term is "`ds_late` at either
speed" (`Ppu::ly_late`). That one term reproduces `ly-cgbE`, `ly-ncmE`, the
five wilbertpol rows and all 72 rungs of `lcd-align-ly-cgbE` (four grids at
each speed).

The fifth row is the same term. Line 0's mode 1 ends on dot 0 on
single-speed CPU CGB C and on dot 1 in double speed
(`ly0/lycint152_ly0stat_ds_2`: mode 1 at `p = 1`, which is dot 0), and mode
2 reads from dot 1 at both speeds. So single-speed CPU CGB C has one dot of
mode 0 and double speed none; CPU CGB E and the AGB, with the event on the
later dot at either speed, have none (`line_clock::line_start_mode`).

The OAM rows read the same way for the line-start lock (dot 0 at either speed
on E; C locks on dot 0 in single speed and dot 1 in double speed) and are
kept as two cited terms (`Ppu::oam_read_unlock_lag`,
`Ppu::ds_oam_lock_from_dot_0`).

**AGB.** The wilbertpol rows are the only scored ones with an AGB-family
verdict (AGS). Where only a CPU CGB E capture exists (the OAM rows, FF44's
`old & new` dot) `Model::Agb` is given CPU CGB E's value; no AGB row tests
it. The AGS readings in the gbmicrotest sources, taken from the boot
hand-off of a DMG cart, see line 153's LY reset, its LYC=0 flag, line 0's
mode 2 and its OAM read lock and release one M-cycle apart each, all from
one hand-off position
([`ppu-timing.md`](ppu-timing.md#post-boot-lcd-phase)).

**Not known for these revisions.** Everything the CPU CGB C timeline resolves
below one M-cycle with a shifted grid, apart from FF44: the interrupt rises,
mode 2 / 3 / 0, the write instants and the HALT rules have only aligned-grid
captures on CPU CGB E (the `-cgbBCE` set) and are CPU CGB C's.
`hblank_ly_scx_timing-C` [CgbE, Agb] is not a revision row: its ladder (the
handler's LY read changes one M-cycle later at SCX 0-2 / 3-6 / 7) is the
CGB-halted column of D2 at dispatch samples `p` = 262 / 266 / 270, and it
passes with the one CGB wake rule (see "Interrupts, HALT and the LCD-on
line").

## Not derived in this pass

- The LYC-flag *set* instant below `(2,6]` SS / `(1,3]` DS, and the line-153
  LYC brackets below 4 dots (no shifted-grid row reads them).
- The double-speed comparator's cadence, if it has one: the double-speed
  LYC rows are met by a write seen two dots after its sample and the compare
  hold from the dot after the LY change, and none separates that from a
  cadence.
- Which of the two LYC results the LCD-off freeze takes when they differ (the
  first dots of a line): no row switches the LCD off there.
- DMG OAM pulses on lines 145..153 and the end of the OAM-source window
  (`m2enable/late_enable_{1,2}`: a STAT=`20` sampled at `p = 2` fires, at 6
  does not).
- The IME=1 dispatch's IF re-sample after the pushes, and the acknowledge
  window.
- The speed switch with an interrupt pending, LCD on. Age
  `speed-switch/caution/spsw-interrupts-{cgbE,cgbBC}` run with the LCD off and
  show no operand read and no pause; the handler (dispatch 5 M-cycles, `push
  de` 4, `ret` 4, `DELAY n`, `ldh a,[rDIV]` 3) reads DIV 0 with `n = $30` and 1
  with `$31` on CPU CGB E, and with `$31` / `$32` on CPU CGB B/C — the 65th
  and 66th M-cycle after the `stop` fetch — the same for all five IF bits and
  both directions (the last four bytes of the DIV table are padding, not a
  joypad row). The 16 kHz TIMA rungs roll at the same instants. The DIV reset
  lands at the end of the second M-cycle after the fetch on all three, and
  CPU CGB E's handler starts one M-cycle later
  (`Interconnect::stop_div_reset_step`; [`cpu-interrupts.md`](cpu-interrupts.md),
  "The switch's DIV reset", has the tap that separates that from an earlier
  reset). No captured row switches with an interrupt pending and the LCD on,
  so which way the PPU moves there is not known.
- CGB E and the AGB below one M-cycle, FF44 apart: see
  [CGB E and the AGB](#cgb-e-and-the-agb).
- The boot ROM's hand-off below what
  [`ppu-timing.md`](ppu-timing.md#post-boot-lcd-phase) derives: DIV for a
  Nintendo licensee code (the palette-table search), and the DIV phase the
  CPU leaves reset with.
- The DMG window start against LCDC.5 ([Render-register writes](#render-register-writes),
  "The DMG window start"), where no capture reaches:
  - the tile-load hold of a WX ≤ 7 match that starts no window: a window
    at WX 7 switched off with LCDC.5 below its last line, the BG on a tile
    boundary (SCX & 7 = 0). The netlist's gate does not know the position,
    so pixel 0 would be colour 0 and the BG a pixel right on every such
    line; but the match then falls among the eight pixels shifted out
    ahead of pixel 0, where our comparator is a model of its own and the
    captures (pixels 8 and 32) do not reach. The hold is taken for WX > 7
    only (`Ppu::dmg_window_match_holds_tile_load`). Scribbltests
    `fairylake` is that scene on lines 105-143 (WX 7, WY 96, LCDC.5 clear
    from line 105, a black BG): a DMG photograph of its bottom-left corner
    decides it. Its README lists an MGB and a CPU CGB D as verified and
    shows an emulator recording with no such column.
  - a WX < 7 window started a dot late: one more of its columns would
    show. It is drawn in place.
  - the same hold's place in the line's length. The uniform BG of
    `m3_lcdc_win_en_change_multiple_wx` shows the pixel and not what
    follows it; the netlist shifts the rest of the line right by a pixel
    and leaves mode 3 its length, which is what is coded. An FF41 rung on
    such a line would confirm it.
  - a set landing inside the start's dot on the DMG-CPU B, which starts the
    window in time (the mealybug CPU B photograph and PNG, lines 16 and 44).
    `Model::Dmg` is the blob, and gambatte's `dmg08` rows cannot tell a
    window a pixel late from one in time.
  - the MGB and the SGB, which have no capture of any of it and take the
    DMG's rules.
- The DMG's first pixel beyond BGP and LCDC.0. An object-palette bit
  falling on pixel 0, and LCDC.1 set by a write landing the dot after
  pixel 0 pops, have no capture: `Ppu::mixer_palette` keeps the latch to BGP
  (OBP0 and OBP1 keep the blend), and LCDC.1 keeps its one early case, the clear on
  `Model::Dmg` (`Ppu::dmg_lcdc_write_conflict`). Giving the first pixel
  LCDC.1 from the landing write in both directions moves no pixel of
  mealybug `m3_lcdc_obj_en_change{,_variant}`, `m3_lcdc_bg_en_change`,
  `m3_obp0_change` or `m3_bgp_change_sprites` [Dmg]. The MGB and the SGB
  have no palette capture at all and take the DMG's rule.
- A DMG palette write on a CPU A or B console. Every capture of "Palette
  writes on the DMG" is a blob (age's a CPU C); a photograph of gambatte
  `dmgpalette_during_m3_4` on a CPU B would say whether its black strip is
  two pixels wide there too.
- The post-boot grid of `display_startstate/*` (which line/`p` the boot ROM
  hands over on).

## Implementation plan

**Flag.** `slopgb_core::debug::LineClock::{Legacy, Derived}`, a runtime `Ppu`
field (`ppu/line_clock.rs`) set through `GameBoy::set_line_clock` before the
first step; `Derived` is the default (flipped 2026-12-06; this section's
stages were scored with `Legacy` as the default). It is not a cargo feature,
so one binary scores both, and it is not serialized (a state loads into
whichever clock the machine was built with). The gbtr and mooneye harnesses
and the probe examples select the legacy clock with `SLOPGB_LINE_CLOCK=legacy`
(`tests/common::new_machine`); the golden fingerprint always runs the
default.

**Scoring.** For each stage: `SLOPGB_GBTR_CENSUS=<file>` once per flag value,
then diff. Three populations, reported separately:

| population | census rows (failing today) | requirement at every stage |
|---|---|---|
| A — DMG-family rows and CGB rows that never execute STOP (the aligned grid) | 5656 (95) | no passing row is lost. The derived timeline quantises to the same M-cycle as today's on this grid, so a loss is a bug in the stage, not a trade. Gains are expected only from stage 3 (CGB HALT) and the single-speed mode-0 gap on line 0 |
| B — CGB `_ds` rows (double-speed grid) | 873 (77) | tracked; may dip between stages 2 and 5 |
| C — `lcd_offset`, `*lcdoffset*`, `speedchange`, age `speed-switch` (shifted grids) | 537 (65) | tracked |

Population A is the regression gate that makes the stages scoreable in
isolation: it is 80% of the corpus and must not lose a row.

**Stages.**

| # | change (flag on only) | starts from these unit tests | deletes when flipped |
|---|---|---|---|
| 0 | flag plumbing; `probe_iotrace` grows a `p` column under the flag; the evidence tables above become a data-driven test (`tests/line_clock.rs`: grid, anchor, `k`, register, expected bits) that runs the listed ROMs' rungs and is `#[ignore]`d per stage until that stage lands | flag default-off test; table parser test | — |
| 1 | one sample instant: FF41, FF44, FF45, FF0F all read the post-tick state; the dispatch check reads the same state; no read debt, no carry | `read_sample_equals_dispatch_sample` (the D1 SCX ladder on a synthetic line), `ff41_ff44_ff0f_share_one_instant` | `EAGER_READ_DEBT_HD_*`, `isr_read_carry_hd`, `Interconnect::leading_edge_sample` |
| 2 | event instants from the timeline, single speed: LY `p=0` with the CGB `old & new` read, LYC-flag clear, OAM rise, mode 2, LYC/line-0 OAM/VBlank/mode-1 rises at `p` in `(3,4]`, line-153 hold of 6 dots and LYC=0, mode 3, mode 0 = flip, mode-0 rise = flip + 1 | one test per timeline row, each asserting both sides of its bracket on the grid that resolves it | line-start arms of `read_laws.rs`, `ly_for_comparison*`, `compare_ly*_shift`, `ff0f_ly0_pulse_mask`, the `ack_squash_dots` 6-dot widening |
| 3 | HALT wake = flag set 2 / 4 dots before the dispatch sample (DMG / CGB; 2 in double speed) | the D2 table, per SCX and per source | `stat_halt_late`, `m0_rise`, `lyc_rise`, `halt_wake_mid_impl` peek, `halt_refetch_read_override` |
| 4 | double-speed instants (the "one dot earlier" class) and the LCD-on line | DS rows of the evidence tables; `frame0_*_ds` | DS arms of `read_laws_exit.rs`, `ff0f_cgb_ds_glitch_m0_mask` |
| 5 | real grid phase across STOP: entering lands on odd `p`, a round trip is -1 dot, the leave preserves the DS M-cycle | `offset1/2/3` grid tests built from the three preambles; the `ly_count` AND rows | `lcd_shift_dots`, `lcd_phase_hd`, leave `k`, `post_switch_exit_hd`, `sb_dsa8` |
| 6 | write commit: DMG +0, CGB `(1,2]`; re-derive which enable copy each rise evaluates | the D3 tables; then the `miscmstatirq` / `lycEnable` / `m2enable` / `m0enable` ladders decoded with `iotrace.py` | `stat_ev` / `stat_lyc_ev` / `lyc_ev_m` staging delays that only bridge the 2-dot rise offset |
| 7 | mode-3 exit read on sprite/window lines: the read is the render's flip at the one sample instant | `sprites/*m3stat*`, `window/*m3stat*` sub-ladders | remaining `vis_exit_hd` arms |

Stage 1 holds population A only together with stage 2 (the read debt can go
only once the events sit at their derived instants), so 1 and 2 land as one
scored unit; they are listed separately because their unit tests are. Stages 3,
4 and 5 are independent of each other after 2. Stages 6 and 7 need 2 and 4.

**Order of work inside a stage.** Failing unit test from the evidence table →
change under the flag → population A diff must be empty → record B and C
deltas in this file → `/rust-diff-review`.

**Flip criterion.** With the flag on: every case that passes with the flag off
passes (all suites, all models, baselines only shrink), mooneye 439/439, and the
flag-on census is a strict superset. Then the default flips and the golden is
re-captured. Met and flipped 2026-12-06 (census 235 failing rows on `Legacy`,
87 on `Derived`, +148 / -0). The "deletes when flipped" column is a separate,
later change: the legacy arms are all still in the tree.

## Implementation status (2026-12-06)

Stage 0, the single-speed half of stages 1+2, stage 5 (the CPU grid across
`stop`), stage 4 (double speed), stage 6 (the write rules) and the LCD-off
comparator are in, and `LineClock::Derived` is the
default: the gbtr baselines and `golden_fingerprint` are the derived clock's.
`Legacy` is intact and runs wherever `SLOPGB_LINE_CLOCK=legacy` or
`GameBoy::set_line_clock` selects it for A/B measurement. `Ppu::derived` is
true whenever the LCD is on, the LCD-on line included; what legacy code a
`Derived` machine still reaches is listed under
[Legacy code still reached under `Derived`](#legacy-code-still-reached-under-derived). A legacy census still reproduces the pre-flip 235 failing rows
(247 with the age CPU CGB E legs, which were not run then). The stage records below predate the
flip: "flag on" is `Derived`, "flag off" is `Legacy`.

What `Derived` changes, single speed, LCD on, on every
model (CPU CGB E and the AGB with the terms of
[CGB E and the AGB](#cgb-e-and-the-agb)):

| piece | code |
|---|---|
| the timeline's dots as constants and pure functions, one unit test per row | `ppu/line_clock.rs`, `ppu/line_clock_tests.rs` |
| FF44: LY at `p = 0` with the CGB `old & new` read, LY=153 for 6 dots | `line_clock::ly`, `Ppu::read` |
| FF41 read after the M-cycle's ticks, like FF44/FF0F and the dispatch check: line-start modes, mode 1, the LYC flag, and the mode-0 flip on lines the render does not extend | `Ppu::derived_stat`, `Interconnect::derived_stat_read` |
| LYC compare for the interrupt at `p (3,4]` (line 153: LYC=153, then LYC=0), line 0's OAM rise, VBlank IF and the mode-1 source at `p (3,4]` | `reclock.rs` (`stat_update_tick`, `update_mode_for_interrupt`), `engine.rs` |
| compensations switched off because the rise now sits where they pretended it did: the FF0F LYC look-ahead, the single-speed LYC IF-write squash window, the 6-dot acknowledge widening, the CGB line-0 window-Y compare at dot 8, the DMG line-153 STAT-write deferral | `ff0f.rs`, `reclock.rs`, `interconnect/speed.rs`, `engine.rs`, `regs.rs` |
| CGB HALT: no PPU rise inside an M-cycle wakes a halt in it — every source, both speeds (D2); the woken handler's FF41 read is the one sample instant | `Interconnect::fold_ppu_events` |
| the evidence tables as a test; every row is met | `tests/line_clock.rs` |

**Score, flag on against flag off** (full gbtr census; mooneye 439/439 with
either clock):

| population | rows | failing, off | failing, on | gained / lost |
|---|---|---|---|---|
| A | 5653 | 93 | 58 | +35 / 0 |
| B | 873 | 77 | 9 | +68 / 0 |
| C | 537 | 65 | 20 | +45 / 0 |

No row that passes with the flag off fails with it on.

**The grid across `stop` (stage 5).** Every piece is single speed, LCD on.

| piece | evidence | code |
|---|---|---|
| the switch moves the PPU by a constant each way, so a double-speed `nop` before the leave moves the grid by its own two dots: `offset1/2/3` sample at `p = 1, 0, 3 mod 4` | the `lcd_offset` `m0stat_count` SCX ladders, `ly_count`, `m2irq_count`, `m2stat_count`, `m3stat_count`, `lyc8fint_m1stat` rows of [Evidence](#evidence); `speedchange2_lcdoff{,_nop}_m2int_m3stat_scx*` | `Ppu::derived_switch_hd`, `Interconnect::stop_impl` |
| the frame-anchored laws classify a post-switch access where it is, not `lcd_shift_dots` back | every row below | `Ppu::law_shift` (0 under `Derived`, at either speed), read by `law_pos` and each former `lcd_shift_dots` test |
| CGB STAT writes: all bits, bit 6 included, two dots after the sample; the write lands between that dot's events and the next's, so it meets the sources of the dot it lands after | `lycEnable/late_ff41_enable_lcdoffset1_{1,2}`, `lyc153_late_ff41_enable_lcdoffset1_{1,2}`; `m2enable/late_enable_lcdoffset{2,3}_{1,2}` (an OAM enable sampled at `p = 3` fires, at 4 does not: the source ends at `(5, 6]`) | `Ppu::write` FF41, `stat_update_tick` |
| the mode-0 source lasts to `p (3, 4]` of the next line for a late enable | `m0enable/late_enable_lcdoffset1_{1,2}` (`p = 1` fires, 5 does not) with `late_enable_{1,2,3}` (CGB `p = 2` does not, DMG does); `m1/ly143_late_m0enable_lcdoffset1_{1,2}` | `Ppu::m0_source_tail` |
| the LYC comparator is not re-evaluated from the dot after the LY change until the line's own compare | `lycEnable/late_ff45_enable_lcdoffset1_{1,2}` (CGB write sampled at `p = -3` fires, 1 does not) with `late_ff45_enable_{1,2}` [Cgb] (-6 fires, -2 does not); `ff45_enable_weirdpoint_lcdoffset1_{1,2}` | `line_clock::lyc_compare_held` |
| CGB OAM read lock from `p (1, 2]`, no line-start window | `oam_access/preread_{1,2}`, `preread_lcdoffset1_{1,2}` | `Ppu::oam_lock_dot` |
| CGB VRAM write lock with the read lock, `p (84, 85]` | `vram_m3/prewrite_lcdoffset2_{1,2}` (84 lands, 88 dropped), `prewrite_lcdoffset1_{1,2}` (81, 85); reads: `preread_lcdoffset2_1` open at 84, `preread_lcdoffset1_2` blocked at 85 | `Ppu::vram_lock_dot` |
| CGB palette lock `p (85, 86]` | `cgbpal_m3/cgbpal_{read,write}_m3start_lcdoffset1_{1,2}` (85 open, 89 blocked), `..._m3start_{1,2}` (82, 86) | `Ppu::derived_pal_blocked` |
| a halt sees the ending hblank for as long as STAT reads mode 0, to `p (2, 3]` | `dma/hdma_late_m0halt_{1,2}` (`p` = 2, 6), `hdma_late_m0halt_lcdoffset3_{1,2}` (-1, 3) | `Ppu::hdma_period_halt` |
| an HBlank-DMA arm gets its block if sampled before `p (-2, -1]` | `dma/hdma_late_enable_{1,2}` (-2, 2), `hdma_late_enable_lcdoffset3_{1,2}` (-5, -1) | `Ppu::hdma_arm_window` |

Population C's 25 rows lost before this stage, by what recovered them:

| rows | mechanism |
|---|---|
| `lcd_offset/offset3_lyc98int_ly_count_2`, `offset3_lyc99int_m0stat_count_scx0_2`, `offset3_lyc99int_m2irq_count_2`, `m2enable/late_enable_lcdoffset3_2`, `speedchange2{,_nop}_ly44_m3_nop_m3stat_scx1_1` | the grid (a double-speed `nop` before the leave is two dots) |
| `speedchange2{,_nop}_lcdoff{,_nopx2}_m2int_m3stat_scx2_2` | the grid, with the LCD-enabled-in-double-speed leave |
| `cgbpal_m3/cgbpal_{read,write}_m3start_lcdoffset1_2`, `vram_m3/preread_lcdoffset1_2` | the law frame (`law_shift`) |
| `vram_m3/prewrite_lcdoffset1_2` | the CGB VRAM write lock |
| `oam_access/preread_lcdoffset1_2` | the CGB OAM read lock |
| `lycEnable/late_ff41_enable_lcdoffset1_2`, `lyc153_late_ff41_enable_lcdoffset1_2`, `m1/m1irq_late_enable_lcdoffset1_2`, `m2enable/late_enable_lcdoffset2_2`, `late_enable_ly0_lcdoffset2_2` | the CGB STAT write on the real grid (one lag for all bits, landing between events) |
| `m0enable/late_enable_lcdoffset1_2`, `m1/ly143_late_m0enable_lcdoffset1_2` | the same, with the mode-0 source tail |
| `lycEnable/late_ff45_enable_lcdoffset1_1`, `ff45_enable_weirdpoint_lcdoffset1_1` | the LYC compare hold |
| `dma/hdma_late_m0halt_lcdoffset3_2` | the halt's hblank view |

None is an evidence conflict.

**Double speed (stage 4).** One frame: after a read's ticks the PPU is at
`dot = p - 1` (single speed `p - 2`). In those dots the interrupt rises and
modes 1 / 2 / 3 keep their single-speed dot; the rest of this table is what
does not.

| piece | evidence | code |
|---|---|---|
| entering advances the PPU two dots, leaving holds it for one (the first dot of the pause): the same two constants however double speed was reached | `speedchange_ly44_m3_stat_{1,2}` (first reads at `p` = 1, 3); the `speedchange*_ly44_m3_m3stat_scx*_{1,2}` reads that follow a leave with no interrupt in between (round trip +1 dot); `speedchange2_lcdoff*`; the `lcd_offset` grids | `Ppu::derived_switch_hd`, `Interconnect::stop_impl`, `tick_machine_ppu_held` |
| FF44, the previous line's LYC flag and line 153's LY reset at the single-speed `p` (one dot later in PPU dots) | the double-speed rows of [Evidence](#evidence) and of the line-153 table | `line_clock::{ds_late, ly, lyc_flag}` |
| LYC, VBlank, line 0's OAM and the mode-1 source on the single-speed dots; the legacy clock has them two dots (one double-speed M-cycle) later, which made every LYC-anchored double-speed stream read the PPU two dots further on than an OAM-anchored one | `lycint_ly/lycint_ly_ds_1`, `ly0/lycint152_ly153_ds_{1,4}` (failing on the legacy clock), and the rows below | the `derived()` branches of `reclock.rs` / `engine.rs`, at both speeds |
| the mode-0 interrupt rises with the mode-0 reading at `p (254, 255] + SCX`, a dot before the render's flip; VRAM opens to reads and writes there | `m2int_m0irq/m2int_m0irq{,_scx5}_ds_{1,2}`, `m0int_m0stat/m0int_m0stat_scx5_ds_2`; `vram_m3/postread{,_scx5}_ds_{1,2}`, `vramw_m3end/vramw_m3end{,_scx5}_ds_{1..6}` | `m0_flip_events`, `Ppu::m3_over` |
| FF41 reads mode 0 from two dots before the pixel pipe ends, on bare lines and lines with objects | `m2int_m3stat/scx/m2int_scx{1..7}_m3stat_ds_{1,2}`; `sprites/*_m3stat_ds_{1,2}` (all LYC-anchored) | `Ppu::derived_stat` |
| CGB writes take effect one dot after the sample (two in single speed): STAT through the staged write, IF through a borrowed dot, LYC, WY and LCDC.5 through their lags | the double-speed D3 table; `lycEnable/late_ff41_enable_ds_{1,2}`, `m1/m1irq_late_enable_ds_{1,2}`, `m2enable/late_enable_ds_{1,2}` and their `_ds_lcdoffset1` twins; `lycEnable/lyc153_late_ff45_enable_ds_{1..6}`; the `window/*late_wy*_ds*` ladders, which the single-speed compare cadence (dots `2 mod 4`) meets with this lag | `line_clock::{cgb_write_lag_hd, cgb_lyc_lag_dots}`, `Ppu::write`, `Bus::write`, `Ppu::derived_stat_write` |
| a late enable still meets: the mode-0 source to `p (1, 2]`, line 144's OAM pulse to `(2, 3]`, line 0's mode-1 source to `(2, 3]` | `m0enable/late_enable_ds{,_lcdoffset1}_{1,2}`; `m1/ly143_late_m2enable_ds{,_lcdoffset1}_{1,2}`; `m1/m1irq_late_enable_ds{,_lcdoffset1}_{1,2}`, `miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_{1,2}` | `Ppu::m0_source_tail`, `Ppu::line_144_oam_tail`, `stat_update_tick` |
| the LYC compare holds from dot 455 at both speeds; the LYC=153 comparator ends on its single-speed dot although FF41 shows the flag two dots longer | `lycEnable/late_ff45_enable_ds{,_lcdoffset1}_{1,2}`, `ff45_enable_weirdpoint_ds{,_lcdoffset1}_{1..4}`; `lyc153_late_ff45_enable_ds_{5,6}` against `ly0/lycint152_lyc153flag_ds_{3,4}` | `line_clock::{lyc_compare_held, lyc_flag, LYC153_FLAG_END_DOT_DS}` |
| a halted CGB wakes on a flag set a whole M-cycle (two dots) before the dispatch sample: no rise inside the cycle wakes it | `halt/m0int_m0stat_scx{2,3}_ds_{1,2}`, `halt/m0irq_m0stat_scx{2,3}_ds_{1,2}`; the halted LYC waits of `dma/gdma_cycles_*_ds_{1,2}`, `hdma_cycles*_ds_{1,2}`, `hdma_start*_ds_{1,2}` | `Interconnect::fold_ppu_events` |
| locks: CGB OAM read from `p (1, 2]`, palettes from `(83, 84]`, the HBlank-DMA arm window to `(-1, 0]` | `oam_access/preread_ds{,_lcdoffset1}_{1,2}`; `cgbpal_m3/cgbpal_{read,write}_m3start_ds{,_lcdoffset1}_{1,2}`; `dma/hdma_late_enable_ds{,_lcdoffset1}_{1,2}` | `access_lock.rs`, `Ppu::hdma_arm_window` |
| line 0's handler starts two dots after the other lines', so SCX defers on line 0 like everywhere | in each `scx_during_m3/scx_0060c0/scx_during_m3_ds_{1..8}` capture the first row shows what the next rung's other rows show | `Ppu::stage_write_dots` |
| legacy double-speed terms bypassed because the instant they stood in for is now modelled: the FF0F mode-0 look-ahead, the IF-write squash window, the mode-0 acknowledge windows, the mode-0 handler's read carry, the write-instant triggers the staged write replaces, the mode-0 access stamp, the shifted law frame | — | `ff0f.rs`, `reclock.rs`, `interconnect/speed.rs`, `engine.rs`, `stat_irq.rs`, `render/mode0.rs`, `Ppu::law_shift` |

One bridge remains: the legacy post-switch exit table keeps the leave class
the legacy clock would have had (`Ppu::derived_leave_class`); it is read
only where the legacy FF41 exit still is.

Line 0's handler runs one rung (two dots) later than the other lines', so
line 0 of a double-speed image ROM shows what the next rung's other lines
show (`window/on_screen/late_wx_ds_{1,2}`, `scy/scy_during_m3_ds_{2,3}`).
The write instants those rungs resolve are in
[Render-register writes](#render-register-writes).

Still failing with the flag on (every row fails on both clocks; the APU rows
listed here before pass with the derived APU rules, [`apu.md`](apu.md)).
Population B, 4:

| rows | count | needs |
|---|---|---|
| `scx_during_m3/old/offset_3/scx_during_m3_ds_3` | 1 | out of the matrix: its picture is a drawing the `_cgb04c` capture of `scx_0360c0/scx_during_m3_ds_3` supersedes (see [Render-register writes](#render-register-writes), "Two pictures of one kernel") |
| `scx_during_m3/scx_during_m3_spx2_ds`, `scx_attrib_during_m3_spx2_ds` (and single-speed `scx_during_m3_spx2` [Cgb]) | 2 | not timing: pixel 0 is an object pixel in OBJ palette 0 colour 2, which the ROM never writes (`ppu-render.md`, "two pixel rows decide on an unwritten palette entry") |
| `bgtiledata/bgtiledata_spx08_ds_4` | 1 | lifted: the LCDC.4 write lands on a tile-data read ([Render-register writes](#render-register-writes)) |

Population C, 0 (the eight `dma/hdma_*speedchange*` rows listed here before
passed with the HBlank-DMA rules of [`dma.md`](dma.md), "An HBlank request in
the M-cycle after HALT or STOP"):

| rows | count | needs |
|---|---|---|

**Mode-3 exit on object and window lines (stage 7).** FF41 is read at the
one sample instant on every line: mode 0 from three dots before the last
pixel leaves the pipe, two in double speed (`Ppu::derived_stat`). On a bare
line that is the timeline's `p (254, 255] + SCX`. Measured against the pipe
of each line class, every `_m3stat` rung in `sprites/`, `sprites/space/`,
`window/` and `oamdma/` puts the read on the same side of that instant —
`{1,4,8,10}spritesPrLine_m3stat{,_ds}_{1,2}`, `m2int_wx{03,07}_scx5_m3stat_
{1,2}`, `10spritesPrLine_wx{0..7}_m3stat_ds_{1,2}` among them — except
where the pipe itself was the wrong length:

| line | captures | pipe |
|---|---|---|
| an object on the first pixel of a window that started mid-line | `sprites/space/1pos8_8pos9_wx08_m3stat_ds_{1,2}` against `9pos8_wx08_m3stat_ds_{1,2}` (eight objects moved onto the WX 8 window's first pixel: mode 3 at `p` = 323, mode 0 at 325, against 319 / 321); `window/m2int_wxA6_spxA7_m3stat_{4,5}` [cgb04c] (mode 3 at 270, mode 0 at 274: 16 to 19 dots over bare = window 6 + object 6 + alignment 5) | the window start restarts the fetcher, so objects align to the window's tile grid from there (`Ppu::penalty_pos`, `WINDOW_GRID`) |
| DMG, WX 166 | `window/m2int_wxA6_scx{2,3}_m3stat_{1,2}` [dmg08] (mode 3 at 254, mode 0 at 258 with the bare exit at 257 and 258); `m2int_wxA6_spxA7_m3stat_{1,2}` [dmg08] (258 / 262: the object's six dots, no alignment); `m2int_wxA6_m0irq{,2}_{1,2}` | a bare line: the match holds nothing up (`window_trigger_step`); the legacy two-dot freeze and the FF0F look-ahead on that line are off |
| an SCX write on an object line | `sprites/space/10spritesPrLine_late_scx4_ds_{1,2}` (SCX 4 sampled at `p` = 87: the SCX 4 line; at 89: the SCX 0 line, 36 dots longer) | objects align to the fine scroll the line's start latched, not the live SCX (`Ppu::penalty_pos`) |
| CGB, LCDC.5 cleared ahead of the WX match | `window/late_disable_early_scx03_wx{0f,10,11,12}_{1,2}`, `late_disable_early_scx00_wx*_ds_{1,2}` | bare, fine scroll included, if the clear is in time; else one to three dots longer (see [Render-register writes](#render-register-writes)). The legacy "short exit" that dropped the fine scroll was the legacy read frame |

Legacy terms this takes out of the derived path: every arm of
`Ppu::vis_exit_hd` and the two-dot double-speed read bridge in
`Ppu::read_pos_hd` (deleted), the CGB pre-draw abort's `lx` give-backs in
`window_abort_render`, the DMG WX 166 freeze, and `window_trigger_step`'s
live-SCX re-enable deadline. `vis_exit_hd` still answers on the legacy
clock, on the LCD-on line with objects or a window, and for one DMG case:
`window/late_disable_scx5_2` [dmg08] reads mode 3 one dot past our pipe's
exit after a clear under a drawing window, and no sibling brackets where
the dot comes from.

**Two review points on the derived code, checked.**

- A CGB STAT write whose landing dot is line 144's `p (3, 4]` is ordered
  against that dot's compare by how far it has come: one landing ahead of
  the dot's events (stored step 1) goes first, one landing among them goes
  after the compare and before the mode-1 rise (`stat_update_tick`,
  `Ppu::line_144_compare`). `m1/lyc143_late_m0enable_lycdisable_ds_1` and
  `m1irq_m0disable_2` [cgb04c] are the two orders.
- `Interconnect::halt_exit_gate` is set when HALT executes, which is after
  the tick of HALT's own fetch; the next tick is the prefetch (gate 2, open)
  and the one after it reads 1 (closed). The count matches its comments and
  `dma/hdma_late_if_and_ie_halt_{1,2}`.

**CGB E and the AGB.** Both run the derived clock with three per-revision
terms; the evidence is in [CGB E and the AGB](#cgb-e-and-the-agb).

| piece | code |
|---|---|
| FF44, the previous line's LYC flag, line 153's LY reset and the end of its LYC=153 flag on the double-speed dots at either speed | `Ppu::ly_late`, read by `line_clock::{ly, lyc_flag}` |
| single-speed OAM reads open a dot later at the end of mode 3 | `Ppu::oam_read_unlock_lag`, `Ppu::derived_oam_read_blocked` |
| double speed: the OAM read lock from the line's first dot | `Ppu::ds_oam_lock_from_dot_0`, `Ppu::oam_lock_dot` |

The age ROMs naming CPU CGB E run on `Model::CgbE` (`tests/gbtr/age.rs`): 35
new cases, 28 register-checked and 7 screenshot legs.

| CgbE / Agb cases | count | passing, `Legacy` | passing, `Derived` |
|---|---|---|---|
| wilbertpol (`-C` and unsuffixed rows) | 14 + 90 | 13 + 89 | 14 + 90 |
| same-suite | 63 + 1 | 64 | 64 |
| mooneye (gbtr `mooneye2022`, Agb) | 55 | 55 | 55 |
| age, CPU CGB E legs | 35 | 23 | 35 |

Gained against `Legacy`: `lcd-align-ly-cgbE`, `oam-read-cgbE`, `oam-read-ncmE`
(the per-revision terms); `stat-mode-cgbE`, `stat-mode-ncmE`,
`stat-mode-ds-cgbBCE`, `stat-mode-sprites-ds-cgbBCE`, `stat-int-dmgC-cgbBCE`,
`spsw-mode0-cgbBCE` (the shared timeline); wilbertpol
`hblank_ly_scx_timing-C` [CgbE, Agb] (the CGB HALT wake); age `m3-bg-bgp`
[CgbE] (the CPU CGB E palette-write instant), `spsw-tima-cgbE` and
`spsw-interrupts-cgbE` (the switch's DIV reset,
[`cpu-interrupts.md`](cpu-interrupts.md)).

**Access locks.** Every OAM, VRAM and palette access is judged on the PPU
state after its M-cycle's ticks, the instant FF41 is read at
(`ppu/access_lock.rs`; unit tests `ppu/access_lock_tests.rs`). `p` is the
access's sample; the LCD-on line's rows are in
[its table](#line-144-line-1530-the-lcd-on-line).

| lock | single speed `p` | double speed `p` | rows (sample: outcome) | code |
|---|---|---|---|---|
| OAM, reads, from | CGB `(1, 2]`; DMG `(-2, 2]` | `(1, 2]`; CPU CGB E `(-1, 1]` | `oam_access/preread_{1,2}` (-2: open, 2: locked), `preread_lcdoffset1_{1,2}` (1, 5), `preread_ds_{1,2}` (1, 3), `preread_ds_lcdoffset1_{1,2}` (0, 2) | `Ppu::oam_lock_dot` |
| OAM, CGB writes, from | `(1, 2]` | `(0, 1]` | `prewrite_{1,2}` [cgb04c] (-2: lands, 2: dropped), `prewrite_lcdoffset1_{1,2}` (1, 5), `prewrite_ds_{1,2}` (-1, 1), `prewrite_ds_lcdoffset1_{1,2}` (0, 2) | `Ppu::oam_lock_dot` |
| OAM, DMG writes | land in the line's first M-cycle and in the one ending the scan | — | `prewrite_{1,2,3}`, `midwrite_{1,2,3}` [dmg08]; mooneye `lcdon_write_timing-GS` | `Ppu::derived_oam_write_blocked` |
| VRAM, from | CGB `(84, 85]`, reads and writes; DMG reads `(78, 82]`, writes `(82, 86]` | `(82, 83]` | `vram_m3/preread_lcdoffset2_{1,2}` (84, 88), `preread_lcdoffset1_{1,2}` (81, 85), `preread_ds_{1,2}` (81, 83), `preread_ds_lcdoffset1_{1,2}` (82, 84), the `prewrite_*` twins on the same samples; `preread_{1,2}` [dmg08] (78, 82), `vramw_m3start_{1,2}` (82, 86) | `Ppu::vram_lock_dot` |
| palettes, from | `(85, 86]` | `(83, 84]` | `cgbpal_m3/cgbpal_{read,write}_m3start_{1,2}` (82, 86), `..._lcdoffset1_{1,2}` (85, 89), `..._ds_{1,2}` (83, 85), `..._ds_lcdoffset1_{1,2}` (82, 84) | `Ppu::derived_pal_blocked` |
| OAM and VRAM, until | the mode-0 reading, `(254, 255] + SCX` on a bare line; CPU CGB E OAM reads a dot later | the same | `oam_access/postread{,_scx2,_scx3}_{1,2}` (254: locked, 258: open), `postread_scx5_{1,2}` (258, 262), `postread_ds_{1,2}` (253, 255), `postread_scx5_ds_{1,2}` (259, 261), `postwrite*`, `10spritesprline_postread_{1,2}`; the `vram_m3/postread*` twins; `vramw_m3end/*`; age `oam-read-cgbE` | `Ppu::m3_over`, `Ppu::oam_read_unlock_lag` |
| palettes, until | 4 dots past the mode-0 reading (the dot after the pipe's last) | 2 dots past it (the pipe's last dot) | `cgbpal_m3/cgbpal_m3end{,_scx2,_scx3}_{1,2}` (258: locked, 262: open), `cgbpal_m3end_scx5_{1,2}` (262, 266): SCX 0 allows `(3, 7]`, SCX 3 `(0, 4]`, SCX 5 `(2, 6]`; `cgbpal_m3end_ds_{1,2}` (255, 257), `cgbpal_m3end_scx5_ds_{1,2}` (261, 263) | `Ppu::derived_pal_blocked` |

A double-speed OAM write locks a dot before a read does, on a line's start
and on the LCD-on line alike. The release is one instant for the four OAM /
VRAM locks at both speeds, on bare, object and window lines: the mode-0
reading. What the legacy clock had instead, none of it consulted under
`Derived`: the read position `Ppu::read_pos_hd` with its read debts against
the projected flip (`eager_access_released`, `ds_lineend_open`), the WX 166
releases (`eager_offscreen_win_access` and the CGB `259 + SCX` VRAM arm),
the readback-after-write hold (`vram_wr_recent`), the line-start OAM window
and the M-cycle half stamp (`m0_access_edge`). No row lost any of them: the
census is unchanged.

**Interrupts, HALT and the LCD-on line.**

| piece | evidence | code |
|---|---|---|
| DMG: the M-cycle after HALT's prefetch wakes only on a flag that stood when the prefetch ended | the HALT-entry table of the [Consistency report](#consistency-report) | `Interconnect::halt_entry_if`, `halt_wake_mid_impl` |
| CGB, either speed: no PPU rise inside an M-cycle wakes a halt in it (D2) — OAM, LYC, VBlank, mode 1 and mode 0 alike. The legacy per-source terms (the mode-0 half-cycle mask, the sub-M-cycle wake peek, the woken handler's FF41 re-fetch override) are not consulted | `halt/m1int_ly_{1,2,3}` (the handler reads the next LY at `k = 428`, one read before `dmg08`); `halt/m0int_m0stat_scx{2,3,4,5}_{1,2,3}`, `m0irq_m0stat_scx*` (wake samples `p` = 262 / 266 / 266 / 266 against the running 258 / 262 / 262 / 262); wilbertpol `hblank_ly_scx_timing-C` [CgbE, Agb] (the handler's LY read moves one M-cycle at SCX 3 and at SCX 7: wake samples 262 / 266 / 270 for SCX 0-2 / 3-6 / 7, the rise at `p (255, 256] + SCX`) | `Interconnect::fold_ppu_events`, `halt_wake_mid_impl` |
| line 144: the OAM source holds the STAT line from its rise to the mode-1 start, so with both enabled mode 1 is not an edge; a write that takes the OAM source away on the mode-1 dot does not open a gap | `m1/m2m1irq_ifw_{1,2,3}`, `m1irq_m2disable_lycdisable_{1,2,3}`, `m1irq_m2enable_lyc_{1,2,3}` on both models (the `_2` rungs differ between `dmg08` and `cgb04c` by the write lag) and their `_ds_{1,2}` rungs; with STAT=`50` (`m1irq_m2enable_lyc_3`) mode 1 does raise the flag, so the ending line's LYC match is down before it | `Ppu::line_144_oam_bridge`, `stat_update_tick` |
| line 0's mode-1 source is over for a CGB enable landing on the line's OAM dot | `m1/m1irq_late_enable_{1,2,3}` (sampled at `p = -2` fires; 2 and 6 do not; DMG fires at 2), `m1irq_late_enable_lcdoffset1_{1,2}` (1 fires, 5 not) | `stat_update_tick` (the staged write decides at either speed) |
| double speed: the ending line's LYC match holds the STAT line for a write sampled at `p = 1`, not for one at 3 | `miscmstatirq/m1statwirq_trigger_ly94_lyc94_40_50_ds_{1,2}` | `stat_update_tick`: the match is held to the line's own compare |
| the LCD-on line: FF41 reads mode 0 from `k = 251 + SCX` dots after the enabling M-cycle starts (single speed) and `252 + SCX` (double speed); the mode-0 interrupt is at `252 + SCX` at both speeds | age `stat-mode-dmgC-cgbBC` (first mode-0 read at `k` = 252 for SCX 0-1, 256 for SCX 2-5), `stat-mode-ds-cgbBCE` (252, 254, 254, 256, 256, 258, 258 for SCX 0-6); `enable_display/ly0_m0irq_scx{0,1}{,_ds}_{1,2}`; gbmicrotest `lcdon_to_stat0_{a,b}` | `Ppu::derived_lcd_on_stat` |
| an HBlank-DMA request in the M-cycle after a HALT or STOP opcode: the byte read there runs once more than it would have (STOP's operand once, HALT's prefetched byte twice, or once ahead of a dispatch); a block starts only after an opcode fetch; the first M-cycle after a switch's pause takes no request | the tables of [`dma.md`](dma.md), "An HBlank request in the M-cycle after HALT or STOP": `dma/hdma_late_m3{halt_m2unhalt,speedchange}_inc_*_{1,2,3}`, the `hdma_transition_*` rows, mealybug `dma/hdma_timing-C` | `Bus::halt_prefetch_held`, `Bus::stop_operand_kept`, `Bus::run_dma`, `Interconnect::halt_exit_gate` |
| a HALT that does not hold (IME clear, IE & IF set) still gates the HBlank-DMA trigger off for the M-cycle after its prefetch | `dma/hdma_late_if_and_ie_halt_{1,2}`: HALT around the mode-0 start (SCX 1, `p (255, 256]`), then `ld a,(nn)` run with its opcode read twice, reading the block's eleventh byte. Prefetch sampling at 258: copied (`02`); at 254, the HBlank starting one M-cycle after it: not (`00`) | `Interconnect::halt_exit_gate`, `fold_ppu_events` |
| single-speed CGB: the comparator takes a new LYC on its next dot, every fourth from the line's own compare (`p = 0 mod 4`, the window-Y compare's cadence), for a match ending and for one starting (D5: `lycEnable/lyc_ff45_trigger_delay_{1,2,3}`); the write is seen from three dots after its sample | `m0enable/lycdisable_ff45{,_scx1,_scx2,_scx3}_{1,2,3}` [Cgb], LYC=`FF` under a held match before the mode-0 rise at `p (255, 256] + SCX`: sampled at 246 the rise finds a gap at SCX 0; at 250 not at SCX 0 (the fall at 256 is the rise's dot) and at SCX 1, 2, 3 it does; at 254 at none. `dmg08` needs only (1, 2] dots (SCX 3: 254 gap, 258 none); `lycdisable_ff45{,_scx1}_ds_{1,2}` fit the same PPU dots (`p = 3 mod 4`) and pass unchanged | `Ppu::lyc_compare_waits`, `stat_update_tick` |
| the LCD-on line: a CGB SCX write reaches the fine-scroll compare one dot after a DMG one | `enable_display/ly0_late_scx7_m3stat_scx{0,1,3}_*`: SCX=7 written 80 / 84 / 88 dots after the enable extends the line from SCX 0 at 84 on `dmg08` and only at 80 on `cgb04c`, from SCX 1 and 3 at 84 and not at 88 on both. With the compare `c + SCX` dots in, a DMG write effective `d` dots after its M-cycle starts and a CGB one `g` later: `84 + d < c <= 85 + d` from the SCX 0 and SCX 3 rows and `g = 1` from the SCX 0 and SCX 1 rows | `Ppu::stage_write` |

Rows these recovered: `halt/late_m0int_halt_m0stat_scx3_2b`,
`late_m0irq_halt_m0stat_scx3_2b` [Dmg]; `halt/m1int_ly_2` [Cgb];
`m1/m2m1irq_ifw_2`, `m1irq_m2disable_lycdisable_3`, `m1irq_m2enable_lyc_1`
[Dmg, Cgb]; `m1irq_m2disable_lycdisable_2`, `m1irq_late_enable_2` [Cgb];
`m1irq_m2enable_lyc_2` [Dmg]; `m1/m2m1irq_ifw_ds_2`,
`m1irq_m2disable_lycdisable_ds_2`, `m1irq_m2enable_lyc_ds_1`,
`miscmstatirq/m1statwirq_trigger_ly94_lyc94_40_50_ds_1`;
`enable_display/ly0_late_scx7_m3stat_scx1_2` [Dmg, Cgb]; age
`stat-mode-dmgC-cgbBC` [Dmg], `stat-mode-ds-cgbBCE`;
`dma/hdma_late_if_and_ie_halt_1`; `m0enable/lycdisable_ff45_2`,
`lycdisable_ff45_scx2_2`, `lycdisable_ff45_scx3_2` [Cgb]; the fourteen
`dma/hdma_*` rows and mealybug `dma/hdma_timing-C` listed in `dma.md`.

No interrupt-side row is left failing. Four ROMs that failed on both clocks
for reasons other than timing are exempt, with the evidence at each list:
gbmicrotest `dma_basic` (stores no verdict), `halt_op_dupe_delay` and
`stat_write_glitch_l154_d` (expected values their own code cannot produce;
the corrected builds in `roms/gbmicrotest-fixed/` pass) in
`tests/gbtr/gbmicrotest.rs`, and blargg `oam_bug/7-timing_effect` (the
single overruns its own text buffer) in `tests/gbtr/blargg.rs`.

**CGB writes (pulled forward from stage 6).** A CGB write takes effect two
dots after its sample, a DMG one on it, and a write landing on an event is too
late for it:

| piece | evidence | code |
|---|---|---|
| the window-Y compare runs every fourth dot from the LY change (dots `2 mod 4`), skipping CGB line 0's first | `window/late_wy_{1,2}`, `window/arg/late_wy_{10to0_ly1,FFto1_ly2,1toFF,2toFF}_{1,2,3}`: in every ladder the CGB cut-off is one M-cycle before the DMG one | `line_clock::wy_compare_dot`, `engine.rs` |
| WY and LCDC.5 reach that compare two dots late on CGB | the same ladders; `window/late_enable_afterVblank_{1,2,3}` | `WY_LAG` / `WIN_EN_LAG` in `Ppu::wy_check_in` |
| the latch reaches the window logic two dots after its compare; no CGB WX < 7 column cut | `late_wy_FFto2_ly2{,_scx2,_scx3,_scx5,_wx00,_wx0f}`, `late_scx_late_wy_FFto4_ly4_wx00_{1,2}` | `line_clock::WY_LATCH_LAG`, `Ppu::win_activation_lead` |
| a CGB STAT write sampled two dots before a line-start rise is in time for it, one the same distance before a mode-0 rise is not | `m2enable/disable_ly0_1`, `m1/m1irq_disable_1` against `m0enable/disable_1` | `stat_update_tick` (two-phase write) |
| on the line-start dot the order is: LYC rise, the CGB STAT write taking effect, line 0's OAM rise / line 144's mode-1 rise | `lycEnable/lyc153_late_m1disable_2` (the LYC rise still finds the VBlank source up) against the two rows above | `stat_update_tick` |
| a CGB LYC write is effective two dots on, with no write-time trigger: the dot-clocked compare raises the interrupt | `lycEnable/lycwirq_trigger_ly00_stat50_{1,2,3}` (a matching write sampled on line 0's dot 0 fires on CGB, the VBlank source being down by dot 2; not on DMG); `lyc153_late_ff45_enable_{1..5}` | `Ppu::write` FF45, `engine.rs` (`lyc_ev_m_staged` landing) |
| the LYC=153 match ends inside `p (6, 9]` | `lyc153_late_ff45_enable_{3,4}` [Cgb] | `line_clock::LYC153_END_DOT` |
| line 0's OAM source stays up to dot 4 | `m2enable/late_enable_ly0_{1,2}` | `update_mode_for_interrupt` |

**STAT, LYC and LCD on/off writes (stage 6).** The rules are D3-D5 of
[The CPU side](#the-cpu-side) and the LCD-off table of
[its section](#line-144-line-1530-the-lcd-on-line): one STAT line, and a
write that only changes what is on it at the instant it takes effect. The
legacy write-instant trigger tables are not consulted; every row of
`miscmstatirq`, `lycEnable`, `m0enable`, `m1` and `m2enable` that passed with
them passes without.

| piece | evidence | code |
|---|---|---|
| DMG FF41: on its sample, after that dot's events; every source enabled for an instant first; no flag if the old enables held the line | D4 | `Ppu::stat_write_lands` |
| CGB FF41: the staged write alone, landing between two dots' events (single speed: ahead of line 0's OAM rise and line 144's mode-1 rise on their dot). A source the old enables still held up past its mode kept the line high | D3; `m0enable/late_enable_lcdoffset1_{1,2}` for the tail | `Ppu::derived_stat_write`, `stat_update_tick`, `Ppu::stat_source_tails` |
| DMG FF45: the next dot's compare | D5 | `Ppu::derived_lyc_write` |
| CGB FF45, single speed: seen from three dots after the sample, taken every fourth dot, starting a match as well as ending one | D5 | `Ppu::lyc_compare_waits` |
| line 144, `p (3, 4]`: the compare that ends line 143's match, then a CGB write landing on the dot, then the mode-1 rise; a write landing ahead of the dot's events precedes all three | `m1/m1irq_m2enable_lyc_{1,2,3}` (STAT `50` to `70` under a held LYC 143 sampled at `p` = -2 / 2 / 6: no STAT flag, no flag on `dmg08` and a flag on `cgb04c`, a flag); `m1irq_m0disable_{1,2,3}` (STAT `18` to `10` one M-cycle apart: flag, flag on `dmg08` only, none); `m1/lyc143_late_m0enable_lycdisable_ds_{1,2}` (STAT `40` to `08` sampled at `p` = 1 / 3: none either time) | `Ppu::line_144_compare`, `stat_update_tick` |
| line 144's OAM pulse is a rise of the STAT line: line 143's mode-0 source or held match blocks it | `m1/m2m1irq_ifw_*`, `m1/ly143_late_m2enable*`, `m1/lyc143_late_m2enable_lycdisable*` unchanged with the delayed-copy predicate removed | `stat_update_vblank_oam_pulses`, `Ppu::line_144_oam_tail` |
| LCD off: the comparator stops on the FF41 flag's value and the STAT line keeps seeing it; FF45 does not reach it; FF41 writes act on the line at once | the LCD-off table | `Ppu::derived_lcd_off`, `derived_lyc_write`, `derived_stat_write` |
| LCD on: the enabling write compares LYC against LY 0 and the LCD-on line keeps comparing LY 0 | the LCD-off table; gbmicrotest `stat_write_glitch_l0_a` (the DMG write glitch finds the LY 0 match on the LCD-on line) | `Ppu::derived_lcd_on`, `derived_lyc_compare` |
| an LCDC.5 clear arms the window re-enable deadline when STAT reads mode 2 or 3 | the timeline's mode-2 and mode-3 rows | `Ppu::scanning_or_drawing` |

Rows these recovered: `lycEnable/lcdoff_lycirqen_4`,
`m0enable/lycdisable_ff41_scx3_2`,
`miscmstatirq/lycstatwirq_trigger_m0_late_ly44_lyc44_08_40_4` [Dmg];
`lycEnable/lyc_ff45_trigger_delay_2` [Cgb]. None was lost, on either clock.
The golden fingerprint moved on those four and on gbmicrotest
`lyc1_write_timing_b` [Cgb], an unscored DMG capture whose LYC write the CGB
comparator now takes a compare later.

### Legacy code still reached under `Derived`

Measured by marking each legacy function and running the gbtr corpus on the
default clock, then read against the call sites. This is what stands
between the tree and deleting `LineClock::Legacy`.

Not reached any more (legacy clock only): every release and window helper
of `ppu/blocking.rs` (`eager_access_released`, `eager_offscreen_win_access`,
`ds_lineend_open`, `cgb_linestart_oam_open`, `vram_lock_grace`, the bodies
of the five `*_blocked` predicates) and with them the read-debt use of
`Ppu::read_pos_hd` for accesses; the `m0_access_edge` half-cycle stamp
(never set) and the `vram_wr_recent` readback hold behind it;
`ff0f_cgb_ds_glitch_m0_mask`; the legacy LCD-on arm of
`update_mode_for_interrupt`; `law_pos` / `law_shift` with a
non-zero shift (`lcd_shift_dots` is not applied); the CGB HALT terms — the
LYC mask of `fold_ppu_events` (its OAM and mode-0 half-cycle masks still
serve DMG), the sub-M-cycle wake
peek of `halt_wake_mid_impl`, `Ppu::halt_refetch_read_override` and
`halt_refetch_crossed` (never armed); the data-read HBlank-DMA seam of
`Bus::read` with `read_precedes_hdma_trigger`.

Since stage 6, also legacy clock only:

- the write-instant rules: `Ppu::legacy_stat_write` and `legacy_lyc_write`
  (`ppu/regs/legacy_stat.rs`) with `stat_write_trigger_dmg`,
  `stat_write_trigger_cgb`, `write_lyc_dmg`, `write_lyc_cgb`, `lyc_period`,
  `lyc_cmp_held`, the two retroactive OAM-pulse reaches, the two-phase CGB
  STAT view (`EngStatPending::{fin, pre_high, mfi_t0}`, the mode-0 flip
  fast-forward), `eng_stat_half` (never armed, so `stat_update_half` returns at once), `ff41_ds_drop`,
  `lyc_if_delay`, `l153_lyc_write_dot` and the three line-153 delivery
  blocks of `stat_update_tick`;
- the level engine beside `StatUpdate`: `refresh_cmp`, `stat_line_level`,
  `compare_ly_irq`, `legacy_level_edge` and the fields `cmp`, `cmp_irq`,
  `stat_line` (not updated under `Derived`);
- `ly_for_comparison{,_at}` and the line-144 latch drop on dot 0;
- the delayed enable copies: `stage_stat_copies`, `stat_ev`, `stat_lyc_ev`
  and their staged twins, `lyc_event`, `m2_pulse_fires`
  (`flush_stat_copies` still resets them at an LCD on / off; nothing reads
  them). `lyc_ev_m` / `lyc_ev_m_staged` are the derived CGB LYC write's
  stage;
- the LCD-off arms: the FF4A / LCDC.5 compare scheduling of `Ppu::write`,
  the FF45 dot borrow of `Bus::write`, the acknowledge and HALT windows of
  `interconnect/{speed,tick}.rs` are keyed on the clock, not on the LCD.

Still reached:

| legacy code | reached from | what retires it |
|---|---|---|
| `Ppu::read(0xFF41)`: `vis_mode_read`, `vis_exit_hd`, `vis_mode`, `read_cmp` (`compare_ly` on the LCD-on line), `read_pos_hd`, `isr_read_carry_hd` | `Interconnect::leading_edge_sample`, on every FF41 read; its value is used in one case only: a DMG line whose drawing window LCDC.5 switched off (`derived_stat` returns `None`) | evidence: a rung that brackets `window/late_disable_scx5_2` [dmg08] (mode 3 a dot past our pipe's exit) from the other side, or a mealybug DMG photo that places the pipe's end after the clear. With the pipe's length right `derived_stat` answers every line and the leading-edge FF41 sample is deleted with the read laws |
| `vis_mode` through `Ppu::mode_bits` | the debugger's LCD-off-outside-VBlank exception (`Interconnect::check_exc_lcd`, default off) | mechanism: read `derived_stat`'s mode there; no evidence needed |
| `Ppu::derived_leave_class`, `stop_leave_k`, `stop_anchor_*`, `sb_dsa8` bookkeeping | every `stop` | feeds `vis_exit_hd`'s post-switch table, which only the FF41 case above can still read: it goes with that case |
| `pal_access_flip` / `pal_access_edge` | set at the pipe's end on bare lines | never read on either clock: deletable at any time, with a `STATE_VERSION` bump (both are serialized) |
| the DMG halves of `stat_update_halt_masks` (`stat_halt_late`, `m0_rise`) and `fold_ppu_events`' second-half test | a DMG rise inside a halted M-cycle | mechanism: D2's DMG rule (wake iff the flag stood two dots before the dispatch sample) written the way the CGB one is; the gbmicrotest `int_*_halt` and `halt/` ladders already bracket it |
| `SLOPGB_LINE_CLOCK=legacy` / `GameBoy::set_line_clock` | the A/B opt-out | deleting `LineClock::Legacy` once the rows above are gone |

**Contradictions found while implementing.**

- *The previous line's LYC flag on CGB at the aligned sample `p = 2`.*
  `ly0/lycint152_lyc0flag_4`, `lycint_lycflag/lycint_lycflag_4` read it clear
  and `lcd_offset/offset{1,3}_lyc8fint_m1stat_1` bracket the clear to `(1,2]`;
  wilbertpol `gpu/ly_lyc-C`, `ly_lyc_144-C`, `ly_lyc_153-C` need it still set.
  Resolved as a revision difference: the wilbertpol `-C` builds carry the
  CGB D/E values (SameBoy fails them at CGB C and passes them at CGB E and on
  the AGB) and run on `Model::CgbE` + `Agb`, where the flag clears a dot
  later ([CGB E and the AGB](#cgb-e-and-the-agb)).
- *Line 0's dot before mode 2 on CGB.* `ly0/lycint152_ly0stat_2`,
  `enable_display/frame1_m2stat_count_1` (shared wants) and age
  `stat-mode-dmgC-cgbBC`, `stat-mode-ncmBC` read mode 0 at `p = 2`; mooneye
  `acceptance/ppu/stat_irq_blocking` [Cgb] polls FF41 for mode 0 every 32
  dots with every STAT source enabled and fails if a poll finds it there;
  wilbertpol `ly00_mode1_2-C` wants mode 1 then 2. Resolved, in two parts.
  The wilbertpol and age `-cgbE` / `-ncmE` rows are the later revisions',
  where line 0's mode 1 ends a dot later
  ([CGB E and the AGB](#cgb-e-and-the-agb)). The mooneye row is CPU CGB C's
  (the test was written against a fleet whose only CGB was CPU CGB C:
  mooneye-gb README at the test's creating commit ccd2b8d, 2016-06-05) and
  is no conflict either: mooneye ROMs run in non-CGB mode (`$0143 = $00`)
  and this one never re-enables the LCD, so where its poll lands is set by
  the boot ROM's hand-off of a DMG cart. That position had been taken as
  the CGB-cart one plus the DIV difference between the two captures, which
  is four dots short: an AGS read from the hand-off shows it, and so does
  the boot ROM run from power-on
  ([`ppu-timing.md`](ppu-timing.md#post-boot-lcd-phase)). Of the eight
  hand-off phases mod 32 an M-cycle grid allows, the short one is the only
  one that puts a poll on line 0's `p = 2`; from the boot ROM's own
  position the polls sample `p = 6` there. All five rows pass.
- *LYC=153 is dispatched where every other LYC interrupt is.* `Legacy` is one
  M-cycle late there on CGB and four separate terms compensated for it (the
  line-0 FF0F pulse mask, the 6-dot acknowledge widening, the dot-8 line-0
  window-Y compare, the line-153 compare table starting at dot 6).
