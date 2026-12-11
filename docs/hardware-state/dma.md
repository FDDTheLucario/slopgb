# OAM DMA & VRAM DMA

## OAM DMA

Bus ownership, from the specification in `docs/rederivation/oam-dma.md`
(`interconnect/oam_dma.rs`; the PPU side is `Ppu::set_oam_scan_cut`).

- **Timeline** (W = the FF46 write's M-cycle). Byte `k` is read from
  `FF46:k` in W+2+k and stored at the head of the next M-cycle. The source
  bus and the CPU's OAM gate (FE00-FEFF read `$FF`, writes dropped) are the
  transfer's in W+2 … W+161; the PPU's scan reads `$FF` (selects nothing) in
  W+3 … W+162, a registered copy of the first. FF46 drives the page lines
  directly: a rewrite retargets the running count at once, which still reads
  in W'+1; byte 0 of the new transfer comes in W'+2.
- **Buses.** CPU 0000-7FFF and A000-BFFF are external; 8000-9FFF video;
  C000-FDFF external on the DMG family (the board WRAM shares the cartridge
  pins), the CGB's own WRAM bus otherwise; FF00-FFFF never conflicts.
  Pages $80-$9F are the video bus, $C0-$DF the CGB WRAM bus, the rest
  external (CGB $E0-$FF: no device answers, the transfer reads the undriven
  cartridge bus, `ext_open_bus`: `$FF` unless something drove it within the
  last M-cycle; DMG $E0-$FF read WRAM at `addr - $2000`).
- **Conflicts.** A CPU access on the transfer's bus in its M-cycle: a read
  returns the transfer's byte; a write reaches no memory and sets the OAM
  byte in flight to the CPU's byte (cartridge sources, DMG VRAM, CGB
  external), the AND of both (DMG board-WRAM sources), the transfer's own
  (CGB WRAM) or `$00` (CGB VRAM, where a conflicting read zeroes it too).
  CGB, external source: C000-FDFF accesses take their WRAM bank from FF46
  bit 4 (SVBK bank when set, bank 0 when clear), the low 12 bits the CPU's.
- **HALT / STOP.** The first gated M-cycle still stores; nothing reads until
  the clock runs again. A halt wake runs the M-cycle that observed it as a
  transfer M-cycle (`oam_dma_wake`); the speed-switch pause has no such
  cycle. Frozen mid-run, the transfer keeps the bus and the scan cut-off;
  frozen after its last read, it lets go with that store
  (`oamdma_late_halt_stat_2`).
- **VRAM DMA steal.** In a VRAM DMA byte-copy M-cycle the count advances
  without a source read and the last byte the VRAM DMA moved is stored at
  the index of its source address low byte (past $9F: the extra OAM RAM).
- **Extra OAM RAM** (CPU CGB C): 24 bytes behind FEA0-FEFF at `addr & $E7`.
- **Save state.** v37 writes the controller's own fields; v1-v36 streams
  are translated (`read_oam_dma_state_v36`).
- **Checks.** `cargo test -p slopgb-core --test oracle -- --ignored`
  `oracle_oam_dma` (every `gambatte/oamdma` ROM, the `dma/` OAM DMA ROMs,
  mooneye `oam_dma*`, eight models), `oracle_oam_dma_save_state`,
  `oracle_oam_dma_fuzz` (`SLOPGB_OAM_DMA_FUZZ=<programs>`).
- **Evidence** (docs/rederivation/oam-dma.md §De-bias): the HALT and STOP
  spans, the scan release and both scan cut-off edges are pinned by
  `oamdma_late_halt_stat_{1,2}`, `oamdma_late_speedchange_stat_{1,2}`,
  `late_sp*` and mooneye
  `mgb_oam_dma_halt_sprites`; the steal past $9F and in double speed by the
  hwtests `*_oamdumper*.dump` hardware images.
- **Open**: the redirect's first and last M-cycle and the byte read in a
  rewrite's own M-cycle (no row moves them); bus conflicts on MGB, SGB,
  SGB2, DMG0, CGB E and AGB (no row measures one; the source decode is
  `sources-GS`'s); the hardware dumps the code does not reproduce
  (`oamdma_src80_oambusy_dumper_1` and three GDMA dumpers).

## CGB VRAM DMA

Being re-derived: `docs/rederivation/vram-dma.md` (its §De-bias for what
the rows pin and what they leave open). Behaviour the rows leave open now
follows the engine's mechanisms rather than the old emulator: sources off
the cartridge bus and WRAM read the undriven external bus
(`ext_open_bus`); FF55 after a destination carry reads `$80 | L` with the
LCD on or off; the LCD reaches the request latch only through the HBlank
level (high while the LCD is off), so an active transfer survives an
LCD-off write and resumes on the LCD-on line.
