# slopgb architecture & contribution contract

slopgb is a cycle-accurate Game Boy (DMG) / Game Boy Color (CGB) emulator.

- `crates/slopgb-core` — the emulator. **No external (crates.io) dependencies — std
  only, plus one in-tree path dep (`slopgb-snes-apu`, re-exported for the shared
  save-state `Reader`/`Writer`/`StateError`). `forbid(unsafe_code)`, deterministic.**
  It emulates no SNES chip: the SGB border, palettes and command-packet handling
  are core-side HLE (`ppu/sgb.rs` + `ppu/sgb/`, `src/sgb/`; the packet *receiver*
  is in `joypad.rs`), but every SNES-side *chip* arrives from outside as a wasm
  coprocessor plugin.
- `crates/slopgb` — desktop frontend (winit + softbuffer + cpal + gilrs). Keeps deps
  minimal and pure-Rust.
- The rest of the workspace `members` (root `Cargo.toml`) is the plugin system and
  its support crates: `slopgb-plugin-api` (guest SDK), `slopgb-plugin-host` (the
  `wasmi` runtime — the only crate that depends on it, so core and the frontend
  stay off it), `slopgb-sgb-coprocessor`, the clean-room chip cores
  `slopgb-snes-apu` / `slopgb-w65c816` / `slopgb-snes-ppu` with their
  `slopgb-{spc700,w65c816,snes-ppu}-plugin` wasm wrappers, `slopgb-sf2` +
  `slopgb-sf2-plugin`, `slopgb-msu1-plugin`, `slopfp`, and `xtask`. Nothing below
  applies to them: this file is the **core** contract.

## Ground rules (all work packages)

1. **TDD.** Write the failing unit test first, then the implementation. Every
   obscure hardware behavior you implement must have a unit test that fails
   without it.
2. **Emulate hardware, not test ROMs.** Never special-case a code path to make
   a test ROM pass — mooneye or any game-boy-test-roms suite. Every behavior
   must be justified by documented hardware behavior (cite in a comment when
   obscure). The test-ROM corpus is the *oracle*, not the *spec*.
3. References, in order of authority:
   - *Game Boy: Complete Technical Reference* (Gekkio, "gbctr") — CPU timing,
     instruction micro-ops, MBC register maps.
   - Pan Docs (gbdev.io/pandocs) — everything else.
   - mooneye-test-suite ROM **source** (`test-roms-src/` if present, or the
     GitHub repo) — each test's asm states exactly what it checks; read it when
     a test fails.
   - SameBoy / gambatte / mooneye-gb source — a cross-check for undocumented
     corners, never ported for new behaviour (see Provenance below).
4. No `unsafe`, no new external dependencies in core, rustfmt defaults, clippy clean
   (`cargo clippy --all-targets -- -D warnings`).
5. Unit tests live in a `#[cfg(test)] #[path = "X_tests.rs"] mod tests;` sibling of
   the module they cover, or in `crates/slopgb-core/tests/` for cross-module
   behavior. No `.rs` over 1000 lines, 2000 for test-only files
   (`tests/source_size.rs` enforces both), so inline `mod tests` blocks get
   externalized as a file grows.
6. **The golden-safe law.** Every core hook added for the UI is either read-only
   `&self` introspection or a default-off mutating hook (watchpoints, exception
   mask, profiler, CDL, link, channel mute, boot ROM, Game Genie) that
   never perturbs emulation when disarmed — so the debugger/viewers stay
   byte-identical to the golden. A third class — explicit user-initiated mutations
   (`debug_set_reg`, `debug_write`, load-state) — changes state only on a direct
   user action, never on the passive frame loop. Power-on RAM (`RamInit`) is a
   setting the golden and harnesses pin explicitly (`tests/common/mod.rs`
   `PINNED_RAM_SEED`). The debug surface lives in
   `lib/debug.rs`, `interconnect/{accessors,debug,link}.rs`, and the `debug/`
   module. See CLAUDE.md "The golden-safe law".

## Provenance

The core is a hybrid. New behaviour is derived from hardware evidence
(captures, test-ROM asm, Pan Docs, gbctr) with SameBoy and gambatte as a
cross-check only; nothing new is ported, and the ported pieces below are
replaced by derived mechanisms over time. Each file's own comments name its
source.

| Derived from hardware evidence | Where |
|---|---|
| Line-start timeline: STAT mode / LY / LYC-flag reads, interrupt rise instants, write lags | `ppu/line_clock.rs` (each instant cites its bracketing ROM rungs in `docs/hardware-state/line-start-timeline.md`) |
| The FF41 read, CPU and debugger alike | `Ppu::derived_stat` (`ppu/line_clock.rs`) |
| VRAM / OAM / palette access locks | `ppu/access_lock.rs` |
| Power-on RAM | `ram_init.rs` (`docs/hardware-state/power-on-ram.md`) |

| Ported | From | Where |
|---|---|---|
| STAT IRQ engine: one level line, IF on its rising edge | SameBoy `GB_STAT_update` | `stat_update.rs`, `ppu/stat_irq/reclock.rs` |
| Deferred-commit CPU clock and per-IO-write conflict classes (computed, not yet consumed: `interconnect/bus.rs` discards them) | SameBoy `pending_cycles` (`sm83_cpu.c`) | `cycle_clock.rs`, `interconnect/cycle.rs` |
| APU: noise LFSR, channel-1 sweep, envelope write glitch, power-on DIV-event skip | SameBoy `apu.c` | `apu/noise.rs`, `apu/pulse.rs`, `apu/envelope.rs`, `apu/mod.rs` |
| Window-Y latch (its compare instants are derived: `line_clock::wy_compare_dot`) | SameBoy `wy_check` | `Ppu::wy_check` (`ppu/engine.rs`) |
| SGB command packets and screen composite (HLE) | SameBoy `Core/sgb.c` | `ppu/sgb.rs` |
| SGB multiplayer joypad (MLT_REQ) | SameBoy | `joypad.rs` |
| OAM DMA engine and its bus conflicts | gambatte `memory.cpp` `oamDma*` | `interconnect/oam_dma.rs` |
| CGB VRAM DMA request engine | gambatte `memory.cpp` `dma()` | `interconnect/hdma.rs` |
| Interrupt-acknowledge windows, STOP and the speed switch | gambatte `Memory::ackIrq`, `Memory::stop` | `interconnect/speed.rs` |
| Window line counter | gambatte `winYPos` | `ppu/line_setup.rs`, `ppu/engine.rs` |

The full inventory and the per-subsystem plans to replace the ported pieces
are in [`rederivation/README.md`](rederivation/README.md).

## Timing model (the contract everything hangs on)

- 1 M-cycle = 4 T-cycles (dots). CGB double speed: CPU/timer/serial/DMA run
  2× — i.e. one CPU M-cycle = **2** dots of PPU/APU time.
- The CPU is clock master. `cpu::Bus::read`/`write`/`tick` each:
  1. advance every peripheral by one M-cycle (`Interconnect` internals:
     timer first, then DMA engine, PPU dots, APU, serial, joypad IRQ
     collection — IF bits OR-ed in as they are produced),
  2. then perform the memory access (if any).
  So a read observes peripheral state *after* the cycle's ticks; this is the
  same ordering mooneye-gb uses and the mooneye timing tests expect.
  The bus also drives SameBoy's deferred-commit `pending_cycles` clock
  (`crate::cycle_clock`, with its per-IO-write `Conflict` classes), but
  nothing consumes the leading-edge sample or commit positions it returns
  (`interconnect/bus.rs` discards them): every register read, FF41 included
  (`Ppu::derived_stat`), returns the post-tick value, and the debugger's
  views read the same functions.
- `Bus::pending`/`pending_halt_wake`/`ack` are free (no time). The CPU samples
  `pending()` at the architecturally correct points (see CPU notes); the halt
  idle loop samples `pending_halt_wake()` instead, an earlier intra-cycle view
  that misses timer IF bits committed in the second half of the current
  M-cycle for one cycle (SameBoy `GB_cpu_run` halt path; gambatte tima/,
  wilbertpol timer_if).
- The PPU is stepped per **half-dot** (`Ppu::tick_half`, the 8 MHz grain: two
  half-dots per dot at single speed, one per dot in double speed). The first half
  does no structural work and the second runs the whole-dot body, so a run of
  aligned half-dots is byte-identical to a whole-dot advance; the grain exists so
  a mode-3-exit or read boundary can sit on the odd half-dot. IF bits and
  accessibility edges are folded only on a dot-completing half
  (`Interconnect::fold_ppu_events`). The timer is stepped per M-cycle on the CPU
  clock (4 internal T-ticks); the APU per M-cycle with the DIV counter passed in
  (DIV-APU = falling edge of DIV bit 4, bit 5 in double speed).
- **Mode-3 write strobe** (a refinement *inside* tick-then-access, not an
  exception to it): the CPU drives the data bus during the second half of a
  write M-cycle (gbctr "Memory access timing"), which the dot-clocked pixel
  pipeline can observe mid-cycle. `Bus::write` therefore *stages*
  rendering-register writes (FF40, FF42/FF43, FF47-FF4B) with the PPU
  before ticking (`Ppu::stage_write`); the staged value expires into a
  separate pipeline-view register copy (`Ppu::eff`) 2 dots (1 in double
  speed) before the architectural commit, with pre-CGB palette registers
  reading old|new on the transition dot (the mealybug `m3_bgp_change`
  DMG photograph; `docs/hardware-state/line-start-timeline.md`, "Palette
  writes on the DMG"). Everything the tick-then-access
  contract calibrates — STAT/LYC/IRQ machinery, access blocking, LCDC.7,
  CPU reads — keeps using the architectural registers committed by
  `Ppu::write` after the tick, so nothing mooneye observes moves.
  Calibrated against the mealybug `m3_*` reference photographs and
  gambatte `dmgpalette_during_m3`/`scx_during_m3`/`scy`.
- **Window machine**: the WX comparator runs every mode-3 dot including
  the 8-dot prefill, edge-triggered, against the pause-aware position
  counter (sprite stalls freeze it, so a WX 0-7 match shifts later by
  the stall instead of being skipped), and a match sharing a dot with a
  sprite trigger starts the window first; the window line counter
  follows gambatte's winYPos (reset 0xFF per frame, incremented per
  activation); LCDC.5 mid-line disables abort the window at the
  pipeline-view commit with the BG resuming on a live-computed tile
  column (mattcurrie comprehensive-ppu-doc §WIN_EN; gambatte ppu.cpp
  setLcdc/Tile::f0); the WY condition is sampled at discrete dots
  (gambatte weMaster) with a live comparison against a delayed WY copy
  (wy2). WX writes commit to the pipeline one dot later than the
  palette class. DMG WX=166 matches carry a window-start request into
  the next line. Sprites with OAM X 0-7 are fetched during the
  pause-aware prefill walk that also drives the SCX comparator hunt.
- **BG/window fetch grid** (mealybug fetch cluster): every fetch VRAM
  access samples the pipeline-view registers (`eff`) at its read dot
  on both families (the gambatte bgtiledata cgb04c rows pin the clean
  commit on CGB-C; the CGB-C photo residue is documented in
  baselines/mealybug.txt). The BG fetcher
  free-runs through sprite-fetch stalls — the alignment penalty *is*
  the fetcher finishing its tile row in real time, prefill included —
  with the line's first push gated on the pause-aware startup walk
  (pixel 0 stays on its stall-shifted dot). The DMG blob pays the full
  6 dots for every OBJ fetch (no first-fetch discount; the mode-0
  flip leads sprite-extended pipe ends by 3 dots so every mooneye/
  gbmicrotest anchor keeps its dot), CGB-C discounts the line's first
  fetch to 5. LCDC.1 also gates sprite pixels at the mix, not just the
  fetch trigger. Calibrated against the mealybug m3_lcdc_*/m3_scy/
  m3_scx/m3_bgp/m3_obp0 reference photographs.
- The running CPU's interrupt dispatch samples plain `IF & IE`. Line 0's
  OAM STAT rise raises no interrupt while the VBlank source is enabled: line
  0 carries the VBlank source up to its OAM rise, so the STAT line is
  already high (`Ppu::stat_update_tick`; `m1/m2m1irq_ifw_2`).
- **The STAT IRQ side is a single level line with rising-edge detection**
  (`Ppu::stat_update_tick`, a port of SameBoy `GB_STAT_update`,
  `display.c:523`; the rising-edge core itself is the unit-tested
  `crate::stat_update::StatUpdate`). The line is the OR of the **one**
  mode source selected by `Ppu::mode_for_interrupt` and the LYC source,
  and `IF |= STAT` fires only on its 0→1 rise — the classic STAT-blocking
  model, so a second source joining an already-high line raises nothing.
  `mode_for_interrupt` carries a deliberate no-mode-source state
  (`MODE_FOR_INTERRUPT_NONE`) that holds the mode side low between
  transitions; the LYC input is the `Ppu::lyc_interrupt_line` latch,
  re-derived from the comparator (`Ppu::derived_lyc_compare`) whenever that
  names a line and held while it holds. The mode-1/mode-2 pulses are
  direct pokes on top of that level (`stat_update_vblank_oam_pulses`).
  The line-start events sit where
  `docs/hardware-state/line-start-timeline.md` places them
  (`ppu/line_clock.rs`). The *readable* FF41 mode/LYC bits are a separate
  path (`Ppu::derived_stat`), not the IRQ source. The DMG line-start OAM
  pulses of lines 1-143 stay second-half commits for the halt-exit
  sampler (`Ppu::take_stat_halt_late` → `Interconnect::if_late`); a halted
  CGB wakes on no PPU rise inside its M-cycle. Those emission masks have
  no `GB_STAT_update` equivalent and are set by
  `Ppu::stat_update_halt_masks`. A register write only changes what is on
  the STAT line at the instant it takes effect (`ppu/stat_write.rs`;
  rules and evidence in `line-start-timeline.md`, "The CPU side" D3-D5).
  (See the CGB-C deltas section in
  `ppu/mod.rs` for the per-model timeline: readable-LYC holds, the
  delayed FF45 event copy, line-0 mode-1 tail, VRAM/OAM blocking
  shifts, the LY=153 windows, and the boot LCD phase.) The **mode-0 flip/IRQ
  anchor** (formerly parked) is re-derived jointly: the visible flip
  (STAT mode bits, OAM/VRAM unblock) and the mode-0 IRQ source rise
  together **2 dots before the pipe end** — 254+SCX%8 on a bare line,
  with the pipe-end anchors (HBlank-DMA trigger, palette blocking)
  unmoved at 256+SCX%8. With the fetch grid's OBJ cost (6 dots per
  fetch on every model — see `OBJ_FETCH_DOTS`),
  sprite-laden lines flip at pipe end −3, keeping every sprite-laden
  flip on its mooneye-frozen dot while bare lines flip 2 dots earlier
  (double speed: −1; DMG window-aborted lines: −0 — `m0_flip_events`).
  The rise is fully visible to the running
  CPU's interrupt sample in its own M-cycle (no dispatch law), but a
  rise in the second half of the M-cycle is missed by the halt-exit
  sampler for one cycle (the timer-`if_late` shape). The LCD-enable
  glitch line starts its pipe at dot 82 (blocking still at 78), putting
  its flip/IRQ at 252+SCX%8. Pinned jointly by the gbmicrotest
  hblank_int/int_hblank(+_halt)/ppu_sprite0/win/sprite4 grids, mooneye
  intr_2_mode0_timing(+_sprites)/hblank_ly_scx_timing-GS/lcdon_timing-GS
  and the mealybug photos (whose dispatch anchors stay bit-identical at
  SCX=0); gambatte's xpos-166/167 event pair folds to the same single
  dot under its cc+2 access offset.
- OAM DMA is an interconnect engine: 160 M-cycles + startup delay, restart
  semantics (an FF46 rewrite retargets the in-flight run immediately),
  source-range quirks (CGB sources ≥ $E0 read $FF; DMG re-reads WRAM), and
  bus conflicts mirroring gambatte-core memory.cpp: per-source-class page
  masks decide which CPU accesses collide; conflicted reads return the
  in-flight byte, conflicted *writes* derail into the in-flight OAM slot
  (DMG WRAM sources wire-AND), and CGB redirects WRAM-region accesses to
  the WRAM page picked by FF46 bit 4 (gambatte `oamdma/` is the oracle).
  Each copied byte commits to OAM at its cycle's *end*
  (`oam_dma_commit_pending`), and while the controller owns OAM — running
  or halt-frozen — the PPU's dot-serial mode-2 scan is disconnected and
  latches $FF per entry (`Ppu::oam_dma_active`; gambatte switches its
  OamReader source to rdisabledRam — the `oamdma/late_sp*` families pin
  both window edges per sprite slot).
- CGB VRAM DMA (FF51-FF55) is a *request* engine mirroring gambatte-core:
  the dot-exact mode-0 entry (led by one dot, `Ppu::hdma_trigger_level`)
  or an FF55 write flags a request, which steals the bus at the head of
  the CPU's next bus operation — an in-flight write commits first, a read
  in the trigger cycle yields — copying 2 bytes per stolen M-cycle (1 in
  double speed) plus one teardown M-cycle. FF55 is the live register; the
  full 16-bit destination counter terminates at the 0x10000 crossing.
  Blocks never run while the core clock is gated: HALT/STOP defer a
  pending block and the wake re-fires it (gambatte `haltHdmaState_`); the
  STOP speed switch aborts it entering double speed and defers it
  leaving. The STOP tail itself (skipped-byte read cycle, DIV-reset cell,
  the ~0x8000-M-cycle pause on the new clock) lives in `Bus::stop`
  (gambatte `Memory::stop`; `dma/` + `speedchange/` are the oracle).

## Memory map routing (interconnect)

| Range | Target |
|---|---|
| 0000-7FFF | `Cartridge::read_rom/write_rom` (an opt-in boot ROM overlays the low region until it writes FF50 — `interconnect/boot_rom.rs`) |
| 8000-9FFF | `Ppu` (VRAM, current VBK bank on CGB) |
| A000-BFFF | `Cartridge::read_ram/write_ram` |
| C000-DFFF | WRAM (CGB: D000 banked via SVBK, banks 1-7) |
| E000-FDFF | echo of C000-DDFF |
| FE00-FE9F | `Ppu` OAM (mode + DMA blocking) |
| FEA0-FEFF | prohibited area (DMG: 00/FF; CGB-C: 24 B extra OAM RAM, 4× mirrored; AGB: nibble echo — Pan Docs) |
| FF00 | `Joypad` |
| FF01-FF02 | `Serial` |
| FF04-FF07 | `Timer` |
| FF0F | IF (upper 3 bits read 1) |
| FF10-FF3F | `Apu` |
| FF40-FF4B | `Ppu` regs (FF46 DMA register lives in interconnect) |
| FF4D KEY1, FF4F VBK, FF50 boot-off, FF51-55 HDMA, FF56 RP, FF68-6B palettes, FF6C OPRI, FF70 SVBK, FF72-77 | CGB regs (interconnect, palette regs routed to PPU) |
| FF80-FFFE | HRAM |
| FFFF | IE (all 8 bits writable/readable) |

Any CPU access with a $FE00-$FEFF value on the address bus during the
mode-2 OAM scan triggers the DMG-family OAM corruption bug (Pan Docs "OAM
Corruption Bug"): `Interconnect` gates on model/halt/DMA and routes to
`Ppu::oam_bug`; the 16-bit inc/dec-unit CPU cycles reach it through
`Bus::tick_addr`/`Bus::read_inc` (blargg `oam_bug/` is the oracle).

## Models

`Model = {Dmg0, Dmg, Mgb, Sgb, Sgb2, Cgb, CgbE, Agb}`. By default no boot ROM is
executed (`GameBoy::new`; every golden and test path);
`Registers::post_boot(model)` + `Interconnect::apply_post_boot_state()` set
the exact PC=0x100 state including the internal 16-bit DIV counter (this is
what `boot_div*` ROMs measure). Values come from gbctr/mooneye-gb and are
verified by `boot_regs-*`/`boot_hwio-*`/`boot_div*` ROMs. On CGB/AGB the
hand-off moment depends on the cart header: the boot ROM hands a DMG cart
off 0x7DC T-cycles later in the frame than a CGB-flagged one, and its
licensee check moves DIV by a further M-cycle or more, so
`apply_post_boot_state` shifts DIV and the LCD phase per header (mooneye
ROMs — DMG carts — pin one DIV, gambatte's `$143=$C0` ROMs the other DIV and
the LCD position; see the model.rs table docs and
`docs/hardware-state/ppu-timing.md`, "Post-boot LCD phase"). A real boot ROM
can be attached opt-in
(`GameBoy::new_with_boot`, the frontend's `--boot`); it overlays 0000-7FFF until
it writes FF50 and is inert on every other path (`interconnect/boot_rom.rs`).

## CGB revision policy (Model::Cgb, Model::CgbE)

`Model::Cgb` models **CPU CGB C** (the CGB-CPU-04 SoC); `Model::CgbE` models
**CPU CGB E** (CGB-CPU-06). They share the boot hand-off and everything else
except the per-revision deltas at the sites SameBoy splits on
`CGB_C`/`CGB_D`/`CGB_E` (listed under *CgbE deltas* below). ROMs whose
references name a revision neither model covers are model-skips, exactly like
`-dmg0` ROMs on `Model::Dmg`.

Why C: the reference corpus pins it. gambatte's 3,352 `cgb04c`-tagged
expectations were captured on CGB-CPU-04; mealybug-tearoom's `_cgb_c`
screenshots are the only complete CGB reference set (no `_cgb_e` refs exist
anywhere); age-test-roms' `-cgbBC` variants and blargg `cgb_sound` (real
CGB-C passes) align. age proves real single-speed LY/STAT divergence between
B/C and E silicon — pinning E (SameBoy's default) would put gambatte's
~1,000+ dot-timing ROMs at legitimate-fail risk with no way to tell a real
bug from revision skew.

**Revision-split rule:** a C-only quirk that breaks an E-verified
expectation goes in only together with the route that sends that
expectation to `Model::CgbE`. The CGB≤C PCM12/PCM34 same-M-cycle read glitch
(same-suite apu/README "To Do") is the case that forced the split (trigger T1
below): it is modelled on `Model::Cgb` after SameBoy 1.0.2, and the channel
1/2/4 same-suite ROMs, verified on CGB-E only, run on `Model::CgbE`.

### DMG revision

`Model::Dmg` likewise pins **one** DMG revision for reference selection:
late-DMG silicon — the "blob" (DMG-C-ish) capture series. This is consistent
across the corpus: age routes its `-dmgC` variants to `Model::Dmg`,
gambatte's `dmg08` expectations come from a DMG-CPU-08 (late-revision)
board, and mooneye's `-dmgABC` ROMs pass on this model. mealybug-tearoom is
the one suite that also ships early-revision screenshots: its two
`_dmg_b.png` references differ from the `_dmg_blob` series and stay
**parked** — the policy picks blob for corpus consistency, exactly like the
parked `_cgb_d.png` series. A future DMG-B model split would follow the
same upgrade shape as the CGB one below.

### Reference selection per suite

| Suite | On `Model::Cgb` run / compare against | Revision-skips (empty model list, loud note) |
|---|---|---|
| mooneye | `-C`/`-cgb`/`-cgbABCDE` and every unsuffixed ROM whose header passes CGB; the same set also runs on CgbE (plain "CGB" covers CPU CGB C and E) | `-cgb0` (pre-existing) |
| gambatte | ROMs with a `cgb04c` name segment; that tag's `_out<hex>`/`_outaudio`/PNG expectation | none (suite is CGB-C); `dmg08`-only → Dmg; `*_dumper.gbc` manual |
| same-suite | `apu/channel_3/*` and top-level `apu/*.gb` (README: C passes them) + `-cgb0BC` + non-APU dirs; CgbE: every unsuffixed `apu/` ROM + `-cgbDE`. The channel 1/2/4 ROMs are also run on Cgb against SameBoy 1.0.2's CGB-C verdicts (`same_suite_cgb_c_matches_sameboy`) | `-cgb0`, `-cgb0B`, `-cgbB` (no C, no E: the extra_length_clocking hole); `-A` → Agb |
| mealybug ppu | the 27 ROMs with `*_cgb_c.png` | `_cgb_d.png` parked (future CgbE/D); DMG-ref-only ROMs (`m3_wx_4/5/6_change`, `…multiple_wx`) → Dmg only; `win_without_bg` has no ref: never run |
| mealybug dma | `hdma_during_halt-C`, `hdma_timing-C` | none |
| age | `-cgbBC(E)`, `-dmgC-cgbBC(E)` CGB leg, `-ncmBC(E)`, unsuffixed `m3-bg-*`, `-ds`; CgbE: every segment naming E (`-cgbE` ×6, `-ncmE` ×3, the `-cgbBCE` / `-ncmBCE` ROMs and references) | none; `-nocgb`/`-dmgC` → Dmg |
| blargg | `cgb_sound` (real C passes; only B fails case 3) | none |
| cgb-acid2 / acid-hell | single upstream reference (revision-agnostic) | none |

Failures that triage to genuine C-vs-E silicon divergence route the ROM to
the revision its reference names; where no per-ROM hardware verdict exists
for C (same-suite channel 1/2/4), the C leg is asserted against SameBoy
1.0.2's CGB-C verdict instead of being baselined.

### Escalation triggers (when to parameterize the revision)

- **T1:** we implement any C-only quirk (PCM12/34 read glitch foremost) that
  breaks an E-targeted expectation we currently pass.
- **T2:** baseline triage attributes **>10** rom×reference failures to
  genuine C-vs-E divergence that suffix/reference routing cannot absorb.

Upgrade shape (taken): `Model::Cgb` ≡ CGB-C (all existing baselines, vendored
references and the mooneye matrix stay valid), `Model::CgbE` behind the
facade, per-revision deltas in small `match`es at the divergence sites — no
speculative per-revision behavior tables for unbaselined behaviors.

### CgbE deltas

Ported (SameBoy 1.0.2 branch named): every APU split (table in
docs/hardware-state/apu.md); FEA0-FEFF reads echo the high nibble and drop
writes, no extra OAM RAM (`memory.c` `GB_read_oam`/`write_oam`, `CGB_E` case);
FF56 RP bit 4 reads 0 (`memory.c` GB_IO_RP, `model != CGB_E`); CGB palette
writes take the `>= CGB_D` conflict class (`sm83_cpu.c:206`; `Bus::write`
does not consume the class yet).

Derived from CPU CGB E captures, not ported (the default line clock;
[`docs/hardware-state/line-start-timeline.md`](hardware-state/line-start-timeline.md)
"CGB E and the AGB"): FF44, the previous line's LYC flag, line 153's LY reset
and its LYC=153 flag one dot later in single speed; single-speed OAM reads
open a dot later at the end of mode 3; the double-speed OAM read lock from the
line's first dot; a single-speed palette write one pixel earlier; a speed
switch's DIV reset overtaking the divider step's carry above the 262 kHz
stage (CPU CGB C: above the 16 kHz one), and the handler of a switch taken
with an interrupt pending starting one M-cycle later
([`cpu-interrupts.md`](hardware-state/cpu-interrupts.md), "The switch's DIV
reset").

**Not ported** — `Model::CgbE` behaves as CGB C at these SameBoy splits, so
its PPU/DMA timing is CGB C's:

- `display.c:971/1000/1049` — the BG fetcher caches `fetcher_y` on `> C`
  (no mid-line SCY tile mixing);
- `display.c:648` — a halted OAM DMA blocks the mode-2 scan on `< E`;
- `memory.c:318-327` — CPU VRAM reads in the fetcher's state 22 (C: 0 or the
  last tile address; E: the VRAM bus latch);
- `memory.c:1910-1913` — a CPU write that conflicts with OAM DMA also
  performs the write on E (our DMA conflict engine is gambatte's);
- `memory.c:2008` — the single-speed HDMA address-conflict corruption,
  E-only ("unit specific" upstream);
- `gb.c` `reset_ram` — per-revision power-on RAM patterns. slopgb's
  power-on RAM is its own hardware-derived model (`ram_init.rs`,
  [`power-on-ram.md`](hardware-state/power-on-ram.md)), and it gives CPU
  CGB E the CGB C cells.

The remaining `display.c`/`memory.c`/`timing.c`/`gb.c` splits (`<= E` /
`> E`, `!= D`) separate the AGB or CGB-D from C and E alike.

## Mooneye test protocol (harness)

A test ends by executing `LD B,B` (opcode 0x40, exposed as
`GameBoy::debug_breakpoint_hit()`).
Pass ⇔ registers are the Fibonacci sequence B=3, C=5, D=8, E=13, H=21, L=34.
Anything else (or 120 emulated seconds without the breakpoint) is a failure.
The harness is `crates/slopgb-core/tests/mooneye.rs`; the model mapping itself
lives in `tests/common/mod.rs::models_for`, which maps every ROM under
`test-roms/` to the model(s) it applies to via its filename suffix:
`-dmg0`, `-dmgABC`, `-dmgABCmgb`, `-mgb`, `-sgb`, `-sgb2`, `-cgb`/`-cgbABCDE`,
`-agb`, plus the group letters `G`(=DMG0+DMG+MGB) / `S`(=SGB+SGB2) /
`C`(=CGB C+CGB E+AGB) / `A`(=AGB) in any combination (`-GS`, `-C`, `-A`, …);
`-cgb`/`-cgbABCDE` run on CGB C and CGB E. `-cgb0` maps to the empty model
list — CGB revision 0 is not modeled, so no machine can pass it. With no
recognized suffix a ROM runs on every model (DMG0+DMG+MGB+SGB+SGB2+CGB C+CGB
E+AGB), except `misc/` (CGB C+CGB E+AGB — the suite README calls it CGB/AGB
extras), `emulator-only/` (DMG+CGB: mapper tests are model-agnostic) and the
unsuffixed ROMs whose verified-results header passes fewer models
(`UNSUFFIXED_PINS`: `stat_irq_blocking` — "pass: DMG ABC, MGB, CGB, AGB, AGS /
fail: DMG 0", no SGB verdict). The routing follows the headers: a plain family
name covers every revision in the suite's test fleet (README "Hardware
testing": CPU CGB 0 and A–E since 2016; the header convention writes plain
"DMG" once DMG 0 passes, as `ei_sequence`'s "DMG0, DMG" shows), so "CGB"
includes CPU CGB C and E and "DMG" includes DMG 0. 556 breakpoint cases plus
the three frame-compare legs: 559.
`manual-only/sprite_priority` and `madness/` are verified by frame compare
against a vendored reference image instead (`tests/expected/`); the latter halts
forever and never executes `LD B,B`.

## game-boy-test-roms battery (harness)

`crates/slopgb-core/tests/gbtr/` runs the pinned c-sp/game-boy-test-roms
v7.0 collection (fetched by `test-roms/download.sh` alongside the mooneye
bundle): one module per suite — acid, age, blargg, gambatte, gbmicrotest,
mealybug, mooneye2022, same-suite, smallsuites (bully/strikethrough/
turtle-tests/scribbltests/little-things-gb/mbc3-tester/rtc3test),
wilbertpol — each
implementing its suite's documented pass protocol (the
`game-boy-test-roms-howto.md` inside each suite directory) and asserting
its full rom×model matrix against an exact known-failure baseline
(`gbtr/harness.rs::assert_against_baseline`): an unlisted failure is a
regression, a now-passing or orphaned baseline entry fails the run too.
Every baseline is empty: all 7,199 rom×model cases pass. A whole-collection
inventory guard (`gbtr/inventory.rs`) pins that every `.gb`/`.gbc` on
disk is claimed or documented-exempt by exactly one suite, so a re-pinned
collection can never silently shrink coverage. `gbtr/golden.rs`'s
`golden_fingerprint` is the byte-identity gate the golden-safe law above is
verified against. The ROMs a suite does not run are listed, with their
evidence, in that suite's module. The history of the former failure floor
(its classes and the approaches each refuted) is archived in
[`floor-history.md`](hardware-state/floor-history.md).

## Work package file ownership (parallel development)

| Package | Files (exclusive) |
|---|---|
| CPU | `src/cpu/execute.rs`, `src/cpu/registers.rs`, `src/cpu/mod.rs` (the `Bus` trait), `src/cycle_clock.rs` |
| Timer/serial/joypad | `src/timer.rs`, `src/serial.rs`, `src/joypad.rs` |
| Cartridge | `src/cartridge.rs` + `src/cartridge/` (`banking`/`header`/`mbc6`/`rtc`/`save`/`state`) |
| PPU | `src/ppu/mod.rs` (struct + driver) + submodules below, `src/stat_update.rs`, `src/mode_timeline.rs` |
| APU | `src/apu/mod.rs` + `envelope`/`length`/`noise`/`output`/`pulse`/`wave` |
| Interconnect | `src/interconnect.rs` (struct + sub-dot machinery) + submodules below, `src/model.rs`, `src/lib.rs` + `src/lib/`, `tests/` |
| SGB presentation | `src/ppu/sgb.rs` + `src/ppu/sgb/` (`commands`/`transfer`/`border`/`defaults`/`bios`), `src/sgb/` (the SNES-side seams), `src/lib/sgb_api.rs` |

Each god-file split keeps the struct, its fields, and shared consts in the
parent; every submodule is a second `impl` block (`use super::*`) owning one
concern. Module ownership (each file's `//!` header names its oracle suite):

| Parent | Submodule | Owns |
|---|---|---|
| `interconnect.rs` | `interconnect/bus.rs` | `impl Bus for Interconnect` (a trait impl cannot split across files, so its bodies live in the siblings below) |
| | `interconnect/boot.rs` | power-on / post-boot state install |
| | `interconnect/boot_rom.rs` | opt-in boot-ROM overlay (inert with none attached) |
| | `interconnect/cycle.rs` | deferred-commit clock helpers: write-conflict class, staged-write offset |
| | `interconnect/phase.rs` | the eighth-grid sub-cc phase model (`EdgeKind`, the edge-stamp helpers) |
| | `interconnect/speed.rs` | STOP / speed switch, halt-wake samplers, IF ack, halt-entry view |
| | `interconnect/oam_dma.rs` | OAM DMA engine + bus conflicts |
| | `interconnect/hdma.rs` | CGB VRAM (HBlank/General) DMA request engine |
| | `interconnect/memory.rs` | memory-map routing + IO register read/write |
| | `interconnect/tick.rs` | per-M-cycle machine advance + HALT/STOP gate |
| | `interconnect/state.rs` | save-state (de)serialization |
| | `interconnect/accessors.rs`, `debug.rs`, `link.rs` | the golden-safe debug surface (see the golden-safe law above) |
| `ppu/mod.rs` | `ppu/engine.rs` | the half-dot tick driver (`tick_half`) |
| | `ppu/line_clock.rs` | the derived line timeline: FF41 (`derived_stat`), FF44, the LYC flag, the STAT write rules |
| | `ppu/stat_irq.rs` | leading-edge mode view, mode-0 flip projection and halt-wake peeks, per-tick drains |
| | `ppu/stat_write.rs` | FF41, FF45 and LCD on/off writes |
| | `ppu/access_lock.rs` | the derived VRAM / OAM / palette access locks |
| | `ppu/stat_irq/reclock.rs` | the production STAT IRQ engine (`stat_update_tick`, the `GB_STAT_update` port) |
| | `ppu/stat_irq/ff0f.rs` | the FF0F read-view / squash family |
| | `ppu/blocking.rs` | mode/DMA access-block predicates |
| | `ppu/access.rs` | accessibility queries + the HDMA trigger level |
| | `ppu/oam_bug.rs` | the DMG OAM-corruption patterns (free fns, not an `impl` block) |
| | `ppu/regs.rs` | FF40-FF4B read/write |
| | `ppu/regs/stage.rs` | mode-3 write strobe (`stage_write`/`commit_eff`/`strobe_tick`) |
| | `ppu/line_setup.rs` | per-line setup at a line boundary (`start_line`) |
| | `ppu/render.rs` | mode-3 pipeline driver (struct + `render_step`) |
| | `ppu/render/sprite.rs` | OAM scan + OBJ fetch/mix |
| | `ppu/render/window.rs` | window machine |
| | `ppu/render/mode0.rs` | BG fetcher + mode-0/IRQ end-of-line grid |
| | `ppu/state.rs` | save-state (de)serialization |

Public signatures in the skeleton are the inter-package API. If you must
change one, it's a coordination point — keep the change minimal and adjust
callers in your own package only when the file table above gives you the file.
