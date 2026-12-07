# slopgb hardware-state notes

Per-subsystem state and hardware behavior: the timing rules, quirks, the test ROMs that pin each, and the refuted approaches. Read the relevant file before touching that subsystem; most name a dead end not to re-chase. No gbtr row is baselined; the former floor classes and their refuted approaches are archived in [floor-history.md](floor-history.md). `docs/ARCHITECTURE.md` has the timing contract, module ownership and provenance.

| File | Covers |
|---|---|
| [test-status.md](test-status.md) | mooneye/gbtr scoreboard, harness, ROM-bundle requirement |
| [floor-census.tsv](floor-census.tsv) | every baselined case with its SameBoy verdict and class, empty (header only) while no case is baselined |
| [floor-history.md](floor-history.md) | archive: the former floor classes, lift conditions and refuted approaches, measured on line clocks since deleted |
| [cpu-interrupts.md](cpu-interrupts.md) | dispatch-ack sync-ahead, interrupt sampling, halt wake, HALT/STOP gate, CGB speed switch |
| [dma.md](dma.md) | OAM DMA bus conflicts, OAM×VRAM DMA composition, CGB VRAM (HBlank) DMA |
| [ppu-timing.md](ppu-timing.md) | mode-3 write strobe, SCX fine scroll, STAT IRQ events, post-boot LCD phase, CGB-C LY/STAT timeline, mode-0 end-of-line grid |
| [line-start-timeline.md](line-start-timeline.md) | The hardware-derived line-start / IRQ event timeline (per model, speed and post-STOP grid), CPU read / dispatch / HALT-wake / write sample instants, render-register writes, the FF41 read (`derived_stat`, CPU and debugger alike), the earlier-model paths still reached |
| [hardware-pass-plan.md](hardware-pass-plan.md) | The six-workstream plan for cases hardware passes and SameBoy fails, with each workstream's outcome (all rows pass or are exempt); the test-ROM source clones (§Test ROM sources) |
| [ppu-render.md](ppu-render.md) | OAM scan, window machine, mode-3 fetch, mealybug, DMG OAM bug, boot VRAM, frame skip, IRQ drain, mid-mode-3 SCX / BG map column |
| [ppu-window-wy.md](ppu-window-wy.md) | The window-Y latch (the latch shape, the derived compare cadence `line_clock::wy_compare_dot`) and the window-machine mechanisms (activation, aborts, re-enable, WX rewrites) |
| [apu.md](apu.md) | post-boot warmup, SameBoy countdown model, ch1 sweep |
| [io-misc.md](io-misc.md) | serial clock, SGB joypad, MBC30, MBC6 (+flash), public API facade, audio frontend |
| [camera.md](camera.md) | Game Boy Camera ($FC): MAC-GBD banking and registers, capture timing, the M64282FP sensor model, what is approximate |
| [mappers.md](mappers.md) | special-hardware mappers: MBC7 (accelerometer + 93LC56 EEPROM), HuC1/HuC3 (IR, HuC3 RTC microcontroller) |
| [power-on-ram.md](power-on-ram.md) | power-on contents of WRAM/HRAM/OAM/VRAM/wave/cart SRAM per model (hardware dumps, the `RamInit::PowerOn` model, boot ROM footprints and residue, quick power cycle, temperature), the cartridge open bus |
| [sgb.md](sgb.md) | SGB presentation: wiring, capture clock, default border, fade, SNES-side seams (the command handling is being re-derived) |
| [sgb-audio.md](sgb-audio.md) | SGB audio: SNES S-DSP (BRR/envelope/Gaussian/echo/noise), SPC700↔DSP clocking, SGB sound-command routing, BIOS gating (what works without it) |
| [sgb-icd2.md](sgb-icd2.md) | ICD2 bridge: SNES-side `$6000-$7FFF` register spec (fullsnes), packet mailbox / pad-latch semantics, the host-window plugin crossing design |
| [sgb-arcade-takeover.md](sgb-arcade-takeover.md) | Full-takeover protocol black-box pinned from the pilot: the BIOS-runtime WRAM/entry-point contract, resident firmware, the IPL upload chains, the pad-latch phase machine |
| [sgb-snes-ppu.md](sgb-snes-ppu.md) | SNES PPU LLE: the `slopgb-snes-ppu` crate's port/render/OBJ model, the wasm plugin wiring, the coprocessor scanline pump |
| [spc700.md](spc700.md) | SPC700 (S-SMP) CPU core in `slopgb-snes-apu`: instruction/timer/IPL model, why core never instantiates it, the `spc700.wasm` plugin seam |
