# CPU, interrupts, halt, speed switch

## Interrupt sampling (frozen)

- CPU interrupt sampling is FROZEN: sampled at end of opcode fetch; dispatch aborts the fetched instruction (mooneye-gb prefetch semantics).
- Recalibrate dependents (PPU IRQ anchors); do **not** move the sampling.

## Dispatch IF sample position

`cpu/execute.rs` `dispatch_interrupt`:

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
- The acknowledge follows the low push (`Bus::ack`).
- The whole dispatch holds any flagged VRAM-DMA block (see
  [`vram-dma.md`](../rederivation/vram-dma.md)).

### The LYC-anchor halt-wake dot (CGB single speed)

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the ported mechanism is removed from this base.

## Dispatch-ack source sync-ahead

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the ported mechanism is removed from this base.

## Halt wake sampling

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the ported mechanism is removed from this base.

### The M-cycle after HALT's prefetch

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the ported mechanism is removed from this base.

## HALT/STOP clock gating

- HALT/STOP gate the CPU core clock via `Bus::set_halted`, engaging only *after* the post-HALT prefetch M-cycle; the OAM DMA engine freezes with it.
- While frozen, the OAM-scan freeze glitch is model-dependent:

| Model | Frozen-OAM-scan glitch |
|---|---|
| MGB | PPU's OAM scan renders the glitch sprite (`test-roms-src/madness/mgb_oam_dma_halt_sprites.s`) |
| Other models | unreferenced — they keep the $FF scan disconnect, which gambatte's dmg08-verified oamdma_late_halt_stat rows pin for selection |

- VRAM DMA and the gate: see [`vram-dma.md`](../rederivation/vram-dma.md).

## CGB speed switch (STOP, KEY1 armed)

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the ported mechanism is removed from this base.

### The switch's DIV reset (2026-12-06)

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the ported mechanism is removed from this base.

A pending VRAM DMA request across the switch is part of the VRAM DMA
rederivation ([`vram-dma.md`](../rederivation/vram-dma.md)).

### The pause matches SameBoy; the post-STOP read frame does not (2026-12-05)

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the ported mechanism is removed from this base.

### Line-start event placement against SameBoy (measured 2026-12-05)

(Measured on the earlier clock; the FF41 read laws it names were deleted on
2026-12-07, and the derived clock places these events in
[`line-start-timeline.md`](line-start-timeline.md). Every row named here
passes on the derived clock.)

Our dot numbering is SameBoy's line clock for the LYC compare: both fire the
LYC rise at dot 4 (the compare line is −1 at dot 3 and the new line at dot 4;
traced `lycint_lycflag_4`, `SBIF su ly=5` at line
top + 8 half-dots against our IF at 5:4). On that clock SameBoy raises

| event | SameBoy dot | ours |
|---|---|---|
| OAM rise, lines 1-143 | 3 | 0 (the engine re-evaluates the interrupt mode = 2 every dot from the line top) |
| OAM rise, line 0 | 4 | 4 |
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
| + the CGB single-speed LYC rise always seen one M-cycle late by a HALT wake | +48/−297 |
| + double-speed read debt 8 half-dots | +48/−334 |

24 of the 29 losses of the line-0 move are LYC-synced streams (LYC 152/153/0)
whose write or FF0F read is co-instant with SameBoy's line-0 rise:
`lyc153int_m2irq_1` reads FF0F at the rise's instant and must see it clear,
`m2enable/{late_enable,disable}_ly0_1` write STAT at that instant and their
phase-1 value must win. They keep that relation only
if the LYC compare moves with the pulse, and moving the LYC compare moves
every double-speed LYC-synced stream one M-cycle against the FF41 read laws
calibrated on it (143 `sprites/*m3stat_ds*`, `window`, `dma` `_ds`), swaps the
shifted `lcd_offset` `_1`/`_2` legs instead of lifting them, and drops the
CGB single-speed LYC halt wake onto the wrong M-cycle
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
