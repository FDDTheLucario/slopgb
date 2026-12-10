# CPU, interrupts, halt, speed switch

## Interrupt sampling (frozen)

- CPU interrupt sampling is FROZEN: sampled at end of opcode fetch; dispatch aborts the fetched instruction (the mooneye prefetch semantics).
- Recalibrate dependents (PPU IRQ anchors); do **not** move the sampling.

## Dispatch IF sample position

`dispatch_interrupt` (`cpu/execute.rs`; derivation in
[carryover](../rederivation/carryover.md) S1) runs two idle M-cycles
(`Bus::tick`), then pushes PC high and low (`Bus::write`). It chooses the
interrupt at one instant inside the low push's M-cycle: after that cycle's
peripheral flags rise, before the CPU's write lands.

- IE is read after the high push: a high push onto IE cancels or redirects,
  a low push onto IE is too late (mooneye `ie_push` rounds 1, 3, 4).
- IF is read after the low push, which holds every flag raised up to and
  inside it (peripherals only set IF bits; `late_m0irq_vs_tima_*_1` against
  `_2`). When the low push itself wrote IF (SP = `$FF11`), IF as it stood
  before that M-cycle is used instead (`if_and_ie_0_vector_4`,
  `late_if_via_sp_if_{1,2}`); a flag raised inside that M-cycle is then
  missed, which is oracle only.
- Lowest set bit of IE & IF wins; `Bus::ack` clears it after the low push.
  Nothing left: no acknowledge, PC = `$0000`, IME stays clear.

HALT with IME set (or EI pending) whose entry view is already pending
(`Bus::halt_entry_rewind`) does not halt: PC goes back onto the HALT, so the
next fetch is the one a dispatch aborts and the handler returns onto the
HALT (carryover S2; Pan Docs halt.md, SameSuite `interrupt/ei_delay_halt`).

The whole dispatch holds any flagged VRAM-DMA block (see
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
