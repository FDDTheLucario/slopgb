# CPU, interrupts, halt, speed switch

## Interrupt sampling (frozen)

- CPU interrupt sampling is FROZEN: sampled at end of opcode fetch; dispatch aborts the fetched instruction (mooneye-gb prefetch semantics).
- Recalibrate dependents (PPU IRQ anchors); do **not** move the sampling.

## Dispatch IF sample position

`cpu/execute.rs` `dispatch_interrupt`, after SameBoy `sm83_cpu.c`'s interrupt
block:

- **IE** is latched right after the PC-high push, so a high push landing on
  FFFF cancels or redirects the dispatch and a low push onto FFFF is already
  too late (mooneye `interrupts/ie_push`).
- **IF** is sampled one M-cycle later, *after* the PC-low push. A source whose
  flag rises inside that push cycle therefore still wins the vector:
  `irq_precedence/late_m0irq_vs_tima_scx{2,3}[_halt]_1` (out4) need the mode-0
  STAT rise to beat the already-pending TIMA overflow, and their `_2` siblings
  (out2, the write block one M-cycle later) need it not to.
  Pinball Fantasies depends on it: in play a timer request is often pending
  when a line's OAM STAT source rises inside the dispatch, and the game
  crashes within a few hundred frames if the vector comes from the flags at
  the dispatch's start (`tests/game_quirks.rs`
  `pinball_stat_rising_during_dispatch_takes_the_vector`;
  [`../game-accuracy-targets.md`](../game-accuracy-targets.md)).
- A low push onto **FF0F** reads the pre-push flags for the vector choice and
  the acknowledge then clears its bit out of the *pushed* value
  (`late_if_via_sp_if_1`, outFD = pushed `$7F` less bit 1).
- The acknowledge follows the low push. SameBoy clears IF two T-cycles into
  that M-cycle; the windows below are the remainder.
- The whole dispatch holds any flagged VRAM-DMA block — see
  [`dma.md`](dma.md).

### The LYC-anchor halt-wake dot (open, CGB single speed)

Measured, not swept — `SB_TRACE` `SBIF su`/`SBWAKE`/`SBACK`/`SBDISP` against a
probe on `Interconnect::ack_impl` + the FF41 read, on
`gambatte/dma/{gdma_cycles_short,gdma_cycles_long,hdma_cycles}_{1,2}` (LYC 153 /
144 / 1). SameBoy's `fp = absolute_debugger_ticks − display_cycles` is the PPU's
own position; the CPU's is `fp + dc`, and an `SBMODE cfl=257` line calibrates
both into `cfl`.

| anchor | SameBoy LYC rise | SameBoy dispatch | our rise (dot, cc) | our ack |
|---|---|---|---|---|
| LYC 1 | PPU cfl 0 | cfl 30 | dot 4, cc 4 | dot 20 |
| LYC 144 | PPU cfl 0 | cfl 30 | dot 4, cc 4 | dot 20 |
| LYC 153 | PPU cfl 0 | cfl 30 | dot 6, cc 2 | dot 24 |

SameBoy's dispatch dot does not move with the anchor line; ours splits by 4 dots,
and that 4 dots is the whole `gambatte/lyc-anchor` residual (the ISR's single FF41
read lands at 244/248 instead of 248/252 — see [`dma.md`](dma.md)).

The split is an M-cycle snap, not a rise-dot error: our line-153 rise falls in the
first half of its M-cycle (cc 2) and wakes the halt at once, while the ordinary
lines' rise falls in the second half (cc 4). `Ppu::stat_update_halt_masks` gives the
second-half halt-late mask to the mode-2 OAM rise (`stat_halt_late`) and the mode-0
HBlank rise (`m0_rise`) but to a **pure-LYC rise it gives none**, so the ordinary
anchors wake one M-cycle early.

Giving a pure-LYC rise the same second-half law (a `lyc_rise` flag drained in
`fold_ppu_events` against `obs_pre_edge(MID_PHASE, event_phase(EdgeKind::M0Rise,
cc, 0))`, scoped to CGB single speed) moves every anchor to dot 24 and scores
**+13/−5** over the corpus. Not shipped: the five are currently green —
`hdma_late_{destl,length,wrambank}_1`, `hdma_start_scx{2,3}_1` — and they lose
because the +4 walks their observation into the HBlank-DMA service M-cycle, which
is a second, independent offset (`dma.md`, "the HBlank service lag"). The two land
together or not at all.

## Dispatch-ack source sync-ahead

`Interconnect::ack` + `ack_squash_*` (gambatte memory.cpp `Memory::ackIrq`). The dispatch's IF clear syncs the acked bit's source slightly past the ack point first, so a hardware re-set due just after the clear is consumed by it.

Per-source sync-ahead point:

| Source | Sync-ahead (gambatte `ackIrq`) |
|---|---|
| Serial | `updateSerial(cc+3+isCgb())` |
| Timer (TIMA) | `updateTimaIrq(cc+2+isCgb())` |
| LCD (STAT/VBlank) | `lcd_.update(cc+2)` |

In our grid, the following are swallowed when their bit was just acked — and only the acked source is swallowed; others just get flagged:

- Timer/serial sets produced by the machine tick after the ack on CGB/AGB, none on the DMG family — `ack_squash_ticks`.
- STAT/VBlank rises inside the LCD squash window `ack_squash_dots`: **2** dots at single speed (the two T-cycles left of the low push's M-cycle), **6** when the ack lands on line 0 or 153 or on a line's first dot — the line-start LYC/OAM emissions there sit one M-cycle past our ack where SameBoy's clear already covers them (`ly0/lycint152_lyc{0,153}irq_late_retrigger`, `lyc153int_m2irq_late_retrigger`, `m1/lycint{143_m1irq,_vblankirq}_late_retrigger`) — **1** in double speed and **2** there when HBlank is the enabled STAT source (`Ppu::stat_src_hblank`, the `late_m0irq_retrigger` family).

  The 6-dot widening is **CGB-except-line-0** (2026-08-06, +4/−0: the four rows above's [Cgb] legs). CGB decouples its own line-0 emissions to dot 4 — a full M-cycle past a dot-0 ack, so the dispatch cannot fold them in and the rise is DELIVERED. The discriminator is the ack line, measured per row: the four lifted rows ack on line 153 or 144 (`lycint152_lyc0irq_2` at 153:8, `lycint152_lyc153irq_2` at 153:0, `lycint143_m1irq_2` and `lycint_vblankirq_2` at 144:0) where the emission is co-instant; `lyc153int_m2irq_late_retrigger_1` [Cgb] acks at 0:0 and wants delivery, and an unscoped CGB widening is exactly what costs it (+4/−1). Gating on the source instead (`stat_rise_oam`) does NOT separate them — measured, both read false at the ack. DMG keeps line 0: its pulse is not decoupled. Unit test `cgb_line0_acknowledge_takes_no_line_start_widening`.

Pins the gambatte `*_late_retrigger_2/3` model splits: tima tc00 dmg08_outE4 / cgb04c_outE0, serial trigger_int8, irq_precedence late_m0irq.

**Don't** widen the LCD window to the line-anchored rises' single-speed second-half emission dots:

- m2int_m2irq_late_retrigger_1 + late_m0irq_retrigger_scx1_1 pin the keeps.
- m2int_m2irq_late_retrigger_ds_1 is the one documented ds swap.
- The single-speed lyc/m1/m2-synced retrigger rows still in the baseline ride on their sync-IRQ's own one-cycle anchor (PPU event ordering), not on this window.

## Halt wake sampling

Halt wake uses a separate, earlier intra-cycle sample (`Bus::pending_halt_wake`, both IME states):

- A timer IF committed in the second half of the M-cycle is missed for one cycle (SameBoy `GB_cpu_run`).
- The STAT bit joins the mask per event (the PPU's dot-0 pulse commits, via `take_stat_halt_late`), **not** wholesale — masking other PPU bits breaks mooneye `intr_2_*` / `halt_ime1_timing2-GS`.
- The CGB/AGB start-of-cycle staleness for first-half PPU commits stays unmodelled (gambatte `halt/*_cgb04c` split rows) pending a per-model widening of the mask.

**Parked: masking the whole CGB M-cycle's commits (halt-wake-phase fix)** — probed and DISPROVEN: it is a DOUBLE-COUNT of gambatte's `cc+=4`, because our natural CGB wake already lands at gambatte's post-+4 phase (the seam $8000 read is dot-for-dot identical). Don't pursue a halt-wake-phase fix.

The 6 baselined CGB `halt/` rows (`m1int_ly_2`, `lycirq_m2stat_2`, `m0int`/`m0irq_m0stat_scx{2,3}_ds_2`) actually fail READ-side (CGB getLyReg LY+1-near-boundary + getStat line-start mode-2/3), entangled with the A/B-swept CGB-C LY/STAT timeline + the parked mode-3 +1-dot — see the class-H index note in `tests/gbtr/baselines/gambatte.txt`.

### Sub-M-cycle wake peek (`Interconnect::halt_wake_mid_impl`, CGB single-speed)

The halt idle loop samples the wake once per **whole** M-cycle, and the PPU
commits the mode-0 STAT IF at the END of the M-cycle containing the flip, so two
lines whose `projected_flip_dot` differ by <4 dots (an `SCX&7` delta) commit —
and wake — at the same boundary, collapsing the sub-M-cycle wake instant the
hardware separates. The 5 CGB halt bar rows
(`late_m0int_halt_m0stat_scx{2,3}_3a`, `late_m0irq_halt_dec_scx{2,3}_2`,
`late_m0irq_halt_m0stat_scx3_3b`) turn on that instant. It is restored by two
coupled **pure value peeks** — no machine advance, timer-safe:

- **`Ppu::m0_stat_flip_reached`** (`interconnect/speed.rs` wake): OR `IF_STAT` in
  when `self.dot ∈ [flip, flip+4)` (flip = `flip_dot`/`projected_flip_dot`), so
  the wake lands at the flip's M-cycle boundary rather than at the M-cycle-end IF
  commit — a flip projected at dot 256 wakes at 256, one at 257 wakes at 260, so
  the resumed stream and its FF41 read separate by the `SCX&7` delta. The `+4`
  upper bound stops it re-firing on the stale flip after the IME=1 halt rewind.
- **`Ppu::halt_refetch_read_override`** made the IME=1 dispatch's first FF41
  read return mode 2 at SameBoy's cc+4 re-fetch in the next line's OAM. It
  went with the earlier line clock, and the FF41 read-law frame it adjusted
  with the read-law table (2026-12-07): FF41 is read after the M-cycle's
  ticks (`Ppu::derived_stat`) and the halted wake follows the derived D2
  rule ([`line-start-timeline.md`](line-start-timeline.md)). `halt_wake_mid_impl` carries only this CGB single-speed arm
(`is_cgb() && !double_speed`); the DMG half-M-cycle halt sampler SameBoy runs is
**not modelled** — `Bus::pending_halt_wake_mid`'s default is the plain
end-sampled view. Distinct from the parked CGB whole-cycle mask above.

## HALT/STOP clock gating

- HALT/STOP gate the CPU core clock via `Bus::set_halted`, engaging only *after* the post-HALT prefetch M-cycle; the OAM DMA engine freezes with it.
- While frozen, the OAM-scan freeze glitch is model-dependent:

| Model | Frozen-OAM-scan glitch |
|---|---|
| MGB | PPU's OAM scan renders the glitch sprite (`test-roms-src/madness/mgb_oam_dma_halt_sprites.s`) |
| Other models | unreferenced — they keep the $FF scan disconnect, which gambatte's dmg08-verified oamdma_late_halt_stat rows pin for selection |

- HBlank DMA also never proceeds while the gate is on: a pending block defers (`Interconnect::halt_hdma`, gambatte `haltHdmaState_`) and re-fires at the wake (derived line clock: see [`dma.md`](dma.md), "An HBlank request in the M-cycle after HALT or STOP", for the request that meets HALT's prefetch or STOP's operand).

## CGB speed switch (STOP, KEY1 armed)

The whole tail lives in `Bus::stop(skipped_addr, interrupt_pending)`:

- The skipped byte costs a real read M-cycle.
- DIV resets one M-cycle after that read, on the divider's own step — see "The switch's DIV reset" below (`Apu::div_write` carries the frame-sequencer edge).
- The CPU then pauses 0x7FFF more M-cycles on the *new* clock while PPU/APU/timer run on.

Pause length — competing models:

| Approach | Pause length | Status |
|---|---|---|
| gambatte `cc+0x20000+4` | 0x7FFF more M-cycles on the new clock; leaving double speed costs twice the dots | Do (correct for cgb04c) |
| SameBoy `speed_switch_halt_countdown = 0x20008` | the same: the countdown runs on CPU T-cycles at the new speed (`GB_advance_cycles` decrements it before the `cycles <<= 1` scale), minus a 5-T PPU freeze | Equal to ours on the cc+0 frame (below) |

Early-exit / pending-IRQ rules:

- IE&IF ends the pause early.
- A pending IRQ skips read+pause entirely (age `caution/spsw-interrupts-*`);
  the DIV reset keeps its instant and the CPU sees it directly (below).
  SameBoy 1.0.2 passes the `-cgbE` build and fails the `-cgbBC` one.

### The switch's DIV reset (2026-12-06)

One instant and one edge detector cover every captured row: the four TIMA
taps of age `spsw-tima-{cgbBC,cgbE}`, the 35 gambatte
`speedchange/*tima*` ROMs (CPU CGB C) and `spsw-interrupts-{cgbBC,cgbE}`.

**The instant.** The reset lands at the end of the second M-cycle after the
`stop` fetch — the M-cycle after the operand read — on CPU CGB B, C and E,
with or without an interrupt pending.

| evidence | what it fixes |
|---|---|
| `spsw-interrupts-cgbBC`: with an interrupt pending the handler (dispatch 5, `push de` 4, `ret` 4, `DELAY n`, `ldh a,[rDIV]` 3) reads DIV 0 with `n = $31` and 1 with `$32`, all five IF bits, both directions | the divider restarts at the end of the second M-cycle after the fetch on CPU CGB B/C |
| `spsw-tima-cgbBC` 262 kHz, 65 kHz, 16 kHz; gambatte `speedchange{,2}_tima0{1,2,3}`: a tap raised by the step at the end of the M-cycle after the operand read clocks TIMA | without an interrupt the reset is not before that step on B/C — the same instant |
| `spsw-tima-cgbE` 262 kHz: `DELAY 3` reads `$04`, `DELAY 4` `$05`, as on B/C | nor on CPU CGB E |
| `spsw-div-cgbBCE` (DIV reads 0 with `DELAY $3C` after any switch and 1 with `$3D`: the divider is 0 as the CPU resumes) with `spsw-mode0-cgbBCE` (LY and the mode-3 ladders after four switches, one capture for B, C and E) | reset to resume and `stop` to resume are both revision-independent, so the reset instant is too |
| the line clock's count for an entering switch: the CPU resumes 8 + 2^16 dots after the `stop` fetch ends (`Ppu::derived_switch_hd`, from `speedchange_ly44_m3_stat_{1,2}` and the `lcd_offset` grids); the APU's 2 MHz grid is handed the same count (`Apu::set_double_speed_lag`) | two single-speed M-cycles, then 2^17 double-speed T-cycles from the reset. Leaving comes to 2^17 dots + 3 against the 4 of two double-speed M-cycles |

**The edge detector.** The divider is a ripple counter stepped once per
M-cycle: each stage is clocked by the one below and one line clears them all
(DMG-CPU schematics, cells UKUP..UPOF; the TIMA mux taps stages UFOR, TERO,
TAMA and TULU, bits 3, 5, 7 and 9 of the 4 MHz count). The reset comes off the
clock edge that steps the counter and overtakes the step's carry on its way
up. Stages the carry has reached show the stepped value; the ones above still
show the old one, so a tap there that this step raises is cleared before it
was ever high and TIMA is not clocked. A tap the step lowers falls once either
way (`spsw-tima` 4 kHz `DELAY` 237, 238, 239: one increment each).

`c` is the divider at the end of the operand read, `4 * (17 + DELAY)` in
`TEST_INC_EDGE`; the reset's step takes it to `c + 4`.

| tap | the step raises it at | CPU CGB B/C | CPU CGB E |
|---|---|---|---|
| 262 kHz (bit 3) | `DELAY 4`, 84 → 88 | clocked: `$04` at 3, `$05` at 4; gambatte `speedchange_tima01_nop_1` against `_1` | clocked: the same rungs |
| 65 kHz (bit 5) | `DELAY 6`, 92 → 96 | clocked: `$01` at 5, `$02` at 6; `speedchange{,2}_tima02_{1a,2a}` | not: `$01` at 6, `$02` at 7 |
| 16 kHz (bit 7) | `DELAY 14`, 124 → 128 | clocked: `$00` at 13, `$01` at 14; `speedchange{,2}_tima03_{1a,2a}` | not: `$00` at 14, `$01` at 15 |
| 4 kHz (bit 9) | `DELAY 110`, 508 → 512 | not: `$80` at 110, `$81` at 111; `speedchange{,2}_tima00_{1a,2a}` | not: the same rungs |
| DIV-APU (bit 12, the frame sequencer; entering double speed) | gambatte `speedchange{,3,5}_ch2_nr52_1a`, `speedchange2_ch2_nr52_ds_1a`: 4092 → 4096 | not: channel 2 stays on (`F2`); raised one M-cycle before the reset (`…_2b`) the tap falls and the length counter steps (`F0`) | no capture |

The frame-sequencer row is the same rule seen by another circuit: handing the
APU the divider one M-cycle later at the reset fails the four `_1a` rows, one
M-cycle earlier the four `_2b` rows, and nothing else in the gambatte suite
moves either way (probed).

So the carry has passed the 16 kHz stage and not the 4 kHz one on CPU CGB B/C,
and passed the 262 kHz stage and not the 65 kHz one on CPU CGB E
(`timer::STOP_CARRY_REACH{,_CGB_E}`, `Timer::stop_div_reset`). One number per
revision, and the order of the stages is the check: nothing above an unreached
tap is reached (E's 16 kHz and 4 kHz, B/C's 4 kHz) and nothing below a reached
one is missed (B/C's 262 kHz and 65 kHz). Where between the two bracketing
taps the cut falls is not observable: no tap sits there.

**CPU CGB E with an interrupt pending.** `spsw-interrupts-cgbE`'s handler sees
the divider roll one M-cycle sooner than B/C's (`DELAY $30` / `$31`). Its
16 kHz timer leaving double speed says which side moved: the `stop` fetch ends
with the divider at 124, the tap rises on the first M-cycle's step, and the
handler finds TIMA clocked by the reset (1 with `DELAY $2B`, 2 with `$2C`). A
reset on that step would have met the tap above CPU CGB E's carry and not
clocked it. So the reset is on the second M-cycle's step as everywhere else
and CPU CGB E's handler starts one M-cycle later
(`Interconnect::stop_impl`). Not excluded by any row: a reset that, only with
an interrupt pending, comes one M-cycle sooner and after the whole carry. A
CPU CGB E capture with a 262 kHz timer and an interrupt pending would separate
the two (the tap raised by the second M-cycle's step clocks TIMA in the first
reading only), as would one timing the handler against the LCD.

In code the no-interrupt reset is applied at the end of the operand read with
the next M-cycle's divider step run first
(`Timer::stop_div_reset_next_cycle`), because `stop_impl` counts the pause
from there: its 0x7FFF M-cycles after the internal cycle are one short of the
2^17 T-cycles from the reset, and entering double speed the PPU's +4 half-dots
and the APU's extra granule make up the same M-cycle. The interrupt-pending
one is a countdown to its own M-cycle
(`Interconnect::stop_div_reset_step`, serialized).

Not captured: the AGB (given CPU CGB E's carry and handler delay), STOP with a
running timer on the DMG family (given B/C's carry), what CPU CGB E does in
its extra M-cycle, and the PPU's pace through a switch taken with an interrupt
pending.

Pending HBlank block across the switch (`hdma_transition_speedchange` matrix):

| Transition | Pending HBlank block |
|---|---|
| Entering DS | aborts the block (FF55 \|= $80, count latched) |
| Leaving DS | defers it |

### The pause matches SameBoy; the post-STOP read frame does not (2026-12-05)

(Measured on the earlier clock, whose FF41 read laws were deleted on
2026-12-07; the derived clock's post-STOP grid is in
[`line-start-timeline.md`](line-start-timeline.md), "Grid phases after a
speed switch".)

The reading "the CPU resumes 2 dots early after entering double speed"
(STOP→next fetch 0x20010 half-dots for us, 0x20014 for SameBoy) compared our
fetch sample, taken at the END of its M-cycle, with SameBoy's, taken at the
START, across a switch that shrinks the M-cycle from 8 to 4 half-dots. Counted
from M-cycle start to M-cycle start — the cc+0 instant where our FF41 read
samples and where SameBoy performs every access — the two pauses are equal in
both directions:

| direction | SameBoy STOP fetch → next fetch | ours, cc+0 → cc+0 |
|---|---|---|
| enter | 8 (STOP) + 8 (skipped byte) + 2 + 0x20002 (6 T at 1×, 5 of them frozen, then 0x20002 T at 2×) = 0x20014 | 8 + 8 + 8 (internal) + 0x7FFF × 4 = 0x20014 |
| leave | 4 + 4 + (0x20008 − 5) × 2 = 0x4000E | 4 + 8 (skipped byte, already single speed) + 8 + 0x7FFF × 8 + k 2 = 0x4000E |

Traced on `speedchange_ly44_m3_stat_2`, `speedchange2_ly44_m3_stat_4` and age
`spsw-mode0-cgbBCE`: our cc+0 offset to SameBoy's line clock is −10 half-dots
before the STOP and still −10 after it, both directions. The `dsa7 == 4`
leave's `k = 6` is not SameBoy's, whose `speed_switch_freeze = 2` (odd mode)
is overwritten by `= 5` whenever no interrupt is pending.

What does differ is the frame each speed's read laws were calibrated in:

| CPU stream | cc+0 − SameBoy | measured on |
|---|---|---|
| single speed, IRQ-synced | −10 | `speedchange_ly44_m3_stat_2` (LYC), `m0int_m0stat_scx2_2` (HBlank), `late_sp00x_1` (LYC) |
| double speed, IRQ-synced | −2 / −4 (DS grid phase) | `m0int_m0stat_ds_{1,2}`, `late_sp00x_ds_1` |
| after a STOP, not re-synced | −10 (carried over) | the speedchange rows, age `spsw-mode0` |
| after a leave, re-synced by an IRQ (shifted grid) | −2 | `lcd_offset/offset1_lyc99int_m2stat_count_1` |

The single-speed −10 is one whole M-cycle more than the grid phase: the ISR
starts one M-cycle early, and the `+8` read debt absorbs it. Two routes lead
there. For the line-start LYC rise it is the order of co-instant events:
SameBoy's `GB_SLEEP` suspends on `cycles <= 0` (timing.h), so a display event
due at instant t runs only after the CPU's access or interrupt check at t,
while our tick-then-access check sees a commit that lands on its boundary — and
on the unshifted grid the LYC commit lands exactly there (`speedchange_ly44_*`:
we dispatch from line 68 dot 0, SameBoy one M-cycle later). For the mode-0
rise it is the commit itself, 4 dots ahead of the flip (`m0int_m0stat_scx2_2`:
seen at dot 252 against SameBoy's flip at 256). In double speed neither happens
(`m0int_m0stat_ds_2`: seen at dot 254, SameBoy's flip at 254) and the DS laws
are calibrated on time. A STOP carries the single-speed stream into double
speed unchanged, so post-STOP DS reads are evaluated 8 half-dots early against
the DS laws — which is what the post-switch exit table and the earlier
clock's shift terms (deleted 2026-12-07) bridged.

The split reaches writes too. Two scan-side families calibrated at single
speed sit one double-speed M-cycle late in double speed: the OAM-DMA scan
disconnect (`oamdma/late_sp*_ds`, both edges) and the per-entry LCDC.2 sample
(`sprites/late_sizechange*_ds_1`). Whichever side of the split moves, those
rows (and the CGB LCDC.1 fetch rule, which needs them) move with it — see
ppu-render.md "CGB fetches with LCDC.1 clear".

Measured on the full gbtr battery, none shipped:

| change | result |
|---|---|
| enter pause 0x8000 DS M-cycles | +16/−94 (78 SameBoy-pass losses: the speedchange tima/div + APU frame-sequencer rows, every unsynced post-switch m3stat `_1`) |
| PPU-only +4 half-dots on entry, both post-switch exit arms off, the leave toggled after the skipped read | +6/−68: every DS row that poll-syncs after its boot STOP moves |
| a single-speed FF41 read past the line end reads the next line's mode 2 | +1/−1: lifts `speedchange2_ly44_m3_stat_4` (samples dot 455, SameBoy reads line+8 → `C2`) and drops `offset1_lyc99int_m2stat_count_1`, which samples the identical state (dot 455, leave-shifted grid) while SameBoy reads line+0 → `80`; the rows differ only in whether the stream was IRQ-synced before or after the leave |

So `speedchange_ly44_m3_stat_2`, `speedchange2_ly44_m3_stat_4`,
`speedchange2_nop_m2int_m3stat_scx1_1` and age `spsw-mode0` (7 rungs: the
first DS block's second LY read lands 4 half-dots before the line change
SameBoy reads 2 after, and the last single-speed SCX block's mode-3 reads come
out 0) all wait on the co-instant interrupt order above. It is the dispatch
frame the next section parks; until it moves, a STOP cannot carry a stream
between the two speeds' read laws without a compensating arm.

### Line-start event placement against SameBoy (measured 2026-12-05)

(Measured on the earlier clock; the FF41 read laws it names were deleted on
2026-12-07, and the derived clock places these events in
[`line-start-timeline.md`](line-start-timeline.md).)

Our dot numbering is SameBoy's line clock for the LYC compare: both fire the
LYC rise at dot 4 (`ly_for_comparison` −1 at dot 3, the line at dot 4 —
`display.c` state 6/7; traced `lycint_lycflag_4`, `SBIF su ly=5` at line
top + 8 half-dots against our IF at 5:4). On that clock SameBoy raises

| event | SameBoy dot | ours |
|---|---|---|
| OAM rise, lines 1-143 (`GB_STAT_update` first runs at state 6) | 3 | 0 (the engine re-evaluates `mode_for_interrupt` = 2 every dot from the line top) |
| OAM rise, line 0 (`display.c:1778` "except on line 0") | 4 | 4 |
| LYC rise, lines 0-152 | 4 | 4 |

so ours is the only placement with the lines 1-143 OAM rise three dots ahead
of the LYC rise instead of one. A rise that lands on our M-cycle boundary
dispatches one M-cycle earlier, relative to SameBoy, than one that lands
inside the M-cycle (the boundary check sees it, SameBoy's co-instant check
does not). Vector fetch, ours (cc+0) against SameBoy's, same PPU clock:

| stream | ours | SameBoy | offset |
|---|---|---|---|
| single speed, OAM-synced (`m2int_m3stat_1`, rise at our dot 0) | 1:16 | 1:24 | −8 |
| single speed, LYC-synced (`lycint_lycflag_4`, rise on the boundary) | 5:20 | 5:28 | −8 |
| single speed, LYC-synced, shifted grid (`offset2_lyc98int_ly_count_1`, rise at cc 2) | 152:22 | 152:26 | −4 |
| double speed, OAM-synced lines 1-143 (`bgtiledata_spx08_ds_3`) | 1:8 | 1:14 | −6 |
| double speed, OAM-synced line 0 (same ROM) | 0:12 | 0:16 | −4 |
| double speed, LYC-synced (`lycint_lycflag_ds_4`) | 5:12 | 5:16 | −4 |

On the aligned single-speed grid every line-start rise lands on a boundary, so
those streams agree with each other; on a shifted grid and in double speed
they separate. The `bgtiledata`/`bgtilemap` `spx*_ds` line-0 handler is the
double-speed case: SameBoy's line-0 handler starts 2 dots after its lines 1-143
one, ours 4.

Full-battery census against main, none shipped:

| change | result |
|---|---|
| a pure-LYC rise on the M-cycle boundary hidden from that boundary's dispatch check | +19/−501 |
| line-0 OAM rise at dot 1 (one dot after our lines 1-143 rise) | +21/−61 |
| same, plus the double-speed FF43 line-0 "defers nothing" stage arm removed | +21/−29: the nine `bgtiledata`/`bgtilemap spx*_ds` rows, six `scy_during_m3*_ds`, `frame1_m2irq_count_ds_2`; every `scx_during_m3` loss gone |
| + line 0 given the OAM ISR read carry or the halt mask | no change |
| the same move to dot 2 instead of dot 1 | +21/−22 (same gains; the co-instant FF0F and STAT-write rows still lose) |
| LYC compare three dots earlier (the lines 1-143 OAM offset applied to it) | +34/−329 |
| line-0 move + LYC compare move | +48/−333 (lifts `offset{1,2,3}_lyc98int_ly_count_1`, `offset2_..._3`, `lycint152_ly153_ds_{1,4}`, `lycint_ly_ds_1`) |
| + the CGB single-speed LYC rise always halt-late | +48/−297 |
| + double-speed read debt 8 half-dots | +48/−334 |

24 of the 29 losses of the line-0 move are LYC-synced streams (LYC 152/153/0)
whose write or FF0F read is co-instant with SameBoy's line-0 rise:
`lyc153int_m2irq_1` reads FF0F at the rise's instant and must see it clear,
`m2enable/{late_enable,disable}_ly0_1` write STAT at that instant and their
phase-1 value must win (`GB_CONFLICT_STAT_CGB`). They keep that relation only
if the LYC compare moves with the pulse, and moving the LYC compare moves
every double-speed LYC-synced stream one M-cycle against the FF41 read laws
calibrated on it (143 `sprites/*m3stat_ds*`, `window`, `dma` `_ds`), swaps the
shifted `lcd_offset` `_1`/`_2` legs instead of lifting them, and drops the
CGB single-speed LYC halt wake out of the second-half halt mask
(`dma/{g,h}dma_cycles_*_2`: wake at 144:20 instead of 144:24).
The other five are double-speed rows synced by the line-0 OAM rise itself:
`scy_during_m3_ds_2` (it loses on line 0 alone while its `_ds_5`/`_6`/`spx*`
siblings lift), `window/on_screen/late_wx_ds_1` and
`window/late_enable_{afterVblank,afterVblank_lcdoffset1,ly0}_ds_2` — the
double-speed SCY, WX and LCDC write offsets are calibrated against the old
line-0 handler as well, not only FF43's.

## Parked: moving the dispatch dot off the read frame

Four approaches to separating the IRQ-dispatch dot from the read frame were each
built and measured during the SameBoy port, and each dropped a test SameBoy
passes. Kept here so none is re-attempted; the eager clock landed without them.

- **Advancing the PPU +4 at dispatch, alone.** Hangs mooneye `intr_2_*`
  (B=42) — the dispatch dot is counter-pinned by those tests and cannot move
  independently of the frame the ISR reads.
- **Imminent-rise fold** (dispatch a cycle late, reads at the leading edge). Won
  presence rows but lost dispatch-*count* rows plus the same `intr_2` hang: the
  two are incoherent, and on the shared mode-0 rise there is no bus-observable
  discriminator between a row that wants the move and one that does not.
- **Eager-PPU / deferred-CPU split.** Built in full and refuted: it traded
  coherent-count rows the wrong way and cost mooneye passes.
- **Folding the timer/serial completion into the read.** Even the minimal
  `FF0F`-OR fold drops `gambatte/tima/tc00_late_div_write_if_1a`. The timer
  read-state is identical for rows with opposite wants, so no read-time
  discriminator exists.

Two sweeps in the same area also measured inert: the power-on DIV offset across
{−4..12} changes nothing, and reading `FF0F` a cycle late is refuted.

Before concluding that a surviving row here is structurally welded, read
`.claude/skills/rom-diff-weld/SKILL.md` — that method recovered rows several
investigations had each called a floor.
