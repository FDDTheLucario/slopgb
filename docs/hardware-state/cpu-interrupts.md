# CPU, interrupts, halt, speed switch

## Interrupt sampling (frozen)

- CPU interrupt sampling is FROZEN: sampled at end of opcode fetch; dispatch aborts the fetched instruction (the mooneye prefetch semantics).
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

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the earlier mechanism is removed from this base.

## Dispatch acknowledge

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the earlier mechanism is removed from this base.

## Halt wake sampling

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the earlier mechanism is removed from this base.

### The M-cycle after HALT's prefetch

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the earlier mechanism is removed from this base.

## HALT/STOP clock gating

- HALT/STOP gate the CPU core clock via `Bus::set_halted`, engaging only *after* the post-HALT prefetch M-cycle; the OAM DMA engine freezes with it.
- While frozen, the OAM-scan freeze glitch is model-dependent:

| Model | Frozen-OAM-scan glitch |
|---|---|
| MGB | PPU's OAM scan renders the glitch sprite (`test-roms-src/madness/mgb_oam_dma_halt_sprites.s`) |
| Other models | unreferenced — they keep the $FF scan disconnect, which gambatte's dmg08-verified oamdma_late_halt_stat rows pin for selection |

- VRAM DMA and the gate: see [`vram-dma.md`](../rederivation/vram-dma.md).

## CGB speed switch (STOP, KEY1 armed)

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the earlier mechanism is removed from this base.

### The switch's DIV reset (2026-12-06)

Being re-derived ([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the description of the earlier mechanism is removed from this base.

A pending VRAM DMA request across the switch is part of the VRAM DMA
rederivation ([`vram-dma.md`](../rederivation/vram-dma.md)).

## Parked: moving the dispatch dot off the read frame

Four approaches to separating the IRQ-dispatch dot from the read frame were each
built and measured on the earlier clock, and each dropped a test that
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
