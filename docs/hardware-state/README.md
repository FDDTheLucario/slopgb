# slopgb hardware-state notes

Per-subsystem implementation-state + hardware-behavior notes (timing laws, quirks, the test ROMs that pin each, the parked/disproven approaches). **Read the relevant file before touching that subsystem** — every baselined cluster is an A/B-swept trade, and most notes name a dead-end not to re-chase. The floor-class index with lift conditions lives in `crates/slopgb-core/tests/gbtr/baselines/gambatte.txt`; `docs/ARCHITECTURE.md` has the timing contract and module ownership.

State date: 2026-07-30.

| File | Covers |
|---|---|
| [test-status.md](test-status.md) | mooneye/gbtr scoreboard, harness, ROM-bundle requirement |
| [cpu-interrupts.md](cpu-interrupts.md) | dispatch-ack sync-ahead, interrupt sampling, halt wake, HALT/STOP gate, CGB speed switch |
| [dma.md](dma.md) | OAM DMA bus conflicts, OAM×VRAM DMA composition, CGB VRAM (HBlank) DMA |
| [ppu-timing.md](ppu-timing.md) | mode-3 write strobe, SCX hunt, STAT IRQ events, post-boot LCD phase, CGB-C LY/STAT timeline, mode-0 end-of-line grid |
| [line-start-timeline.md](line-start-timeline.md) | Hardware-derived line-start / IRQ event timeline (per model, speed and post-STOP grid), CPU read / dispatch / HALT-wake / write sample instants, the consistency report against today's model, and the flag-gated implementation plan |
| [hardware-pass-plan.md](hardware-pass-plan.md) | Plan for the failing cases hardware passes and SameBoy fails (51 rows left): six workstreams (APU timing, DMG BGP writes, render-register writes, the CGB C line-0 dot, speed-switch side effects, DMG STAT/LYC writes), their evidence and order, as TDD tasks |
| [ppu-render.md](ppu-render.md) | OAM scan, window machine, mode-3 fetch, mealybug, DMG OAM bug, boot VRAM, frame skip, IRQ drain, mid-mode-3 SCX / BG map column |
| [ppu-window-wy.md](ppu-window-wy.md) | The window-Y trigger (SameBoy `wy_check` + its write-scheduled compare), what each FF41 read-law arm compensates for, and the state of the port that deletes them |
| [apu.md](apu.md) | post-boot warmup, SameBoy countdown model, ch1 sweep |
| [io-misc.md](io-misc.md) | serial clock, SGB joypad, MBC30, MBC6 (+flash), public API facade, audio frontend |
| [power-on-ram.md](power-on-ram.md) | power-on contents of WRAM/HRAM/OAM/VRAM/wave/cart SRAM per model (hardware dumps, the `RamInit::PowerOn` model, boot ROM footprints), the cartridge open bus |
| [sgb.md](sgb.md) | SGB presentation: palette/attr/mask commands (PAL01-12, ATTR_BLK, MASK_EN), colorization wiring, deferred commands |
| [sgb-audio.md](sgb-audio.md) | SGB audio: SNES S-DSP (BRR/envelope/Gaussian/echo/noise), SPC700↔DSP clocking, SGB sound-command routing, BIOS gating (what works without it) |
| [sgb-icd2.md](sgb-icd2.md) | ICD2 bridge: SNES-side `$6000-$7FFF` register spec (fullsnes), packet mailbox / pad-latch semantics, the host-window plugin crossing design |
| [sgb-arcade-takeover.md](sgb-arcade-takeover.md) | Full-takeover protocol black-box pinned from the pilot: the BIOS-runtime WRAM/entry-point contract, resident firmware, the IPL upload chains, the pad-latch phase machine |
| [sgb-snes-ppu.md](sgb-snes-ppu.md) | SNES PPU LLE: the `slopgb-snes-ppu` crate's port/render/OBJ model, the wasm plugin wiring, the coprocessor scanline pump |
| [spc700.md](spc700.md) | SPC700 (S-SMP) CPU core in `slopgb-snes-apu`: instruction/timer/IPL model, why core never instantiates it, the `spc700.wasm` plugin seam |
