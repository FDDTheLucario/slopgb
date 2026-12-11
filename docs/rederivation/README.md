# Rederiving the ported subsystems

State date: 2026-12-07. Inventory taken at `433a06a0`; file:line ranges in
these plans are as of that commit (the comment refresh `ad8e16ab` moved some
by a few lines).

**The bar.** Each subsystem that is a port or close adaptation of another
emulator's code is to be re-derived from hardware evidence, with *exactly
the same accuracy, no less*. When no gambatte-derived code remains, the
workspace moves from GPL-2.0-only to GPL-3.0 ([Relicense](#relicense)). These
files are plans; nothing in the emulator has changed.

- [Inventory](#inventory)
- [Probes](#probes)
- [Acceptance gate](#acceptance-gate)
- [The oracle](#the-oracle)
- [Clean-room procedure](#clean-room-procedure)
- [Open evidence](#open-evidence)
- [Execution order](#execution-order)
- [Relicense](#relicense)
- [Decisions for the user](#decisions-for-the-user)

## Inventory

Verified from the code (its comments, identifiers and structure, and the git
history: at that commit 449 commit messages name SameBoy and 262 gambatte).
Classes: **port** (self-described, or structured on the upstream's internals), **derived**
(logic or constants justified by upstream source), **data** (transcribed),
**cross-check** (upstream named beside sufficient hardware evidence). Citing
a test ROM is evidence; citing an emulator's source file is provenance.
Licences: SameBoy Expat/MIT; gambatte GPL-2.0-only; mooneye-gb (the emulator)
GPL-3.0-or-later; Blargg `snes_spc` LGPL-2.1-or-later and bsnes
GPL-3.0-or-later, both verified ([snes-audio.md](snes-audio.md)).

| Item | Main files (under `crates/slopgb-core/src/` unless noted) | From | Class | Live | Pinned by | gambatte | Plan |
|---|---|---|---|---|---|---|---|
| gambatte suite harness | `crates/slopgb-core/tests/gbtr/gambatte.rs`, `tests/common/framecmp.rs`, `examples/run_gambatte.rs` | gambatte `testrunner.cpp`, `initstate.cpp` | data, derived | live (judges 5259 rows) | itself | **yes**; replaced in `bb3cd450` (no audit yet) | [gambatte-suite-harness](gambatte-suite-harness.md) |
| OAM DMA engine and bus conflicts | `interconnect/oam_dma.rs`, `interconnect/memory.rs`, `interconnect.rs` | gambatte `memory.cpp`, `memptrs.cpp` | port, data | live | `gambatte/oamdma` (811), mooneye `oam_dma*` | **yes** | [oam-dma](oam-dma.md) |
| CGB VRAM DMA engine and its window edges | `interconnect/hdma.rs`, `interconnect/tick.rs`, `ppu/access.rs` | gambatte `memory.cpp` `dma()`, `video.cpp`; SameBoy for the service point | port, derived | live | `gambatte/dma` (229), same-suite `dma` (4), mealybug `dma` (2) | **yes** | [vram-dma](vram-dma.md) |
| Acknowledge windows, HALT sampling and entry, STOP / speed switch, LCD-off alignment shadow | `interconnect/speed.rs`, `interconnect/tick.rs`, `interconnect/bus.rs`, `cpu/mod.rs` | gambatte `Memory::ackIrq`, `Memory::stop`; SameBoy `sm83_cpu.c` | port, derived | live; the alignment shadow unobserved | `gambatte/{halt, irq_precedence, lcdirq_precedence, speedchange, tima, serial}`, mooneye, gbmicrotest, age | **yes** | [interrupts-halt-stop](interrupts-halt-stop.md) |
| Window machine | `ppu/render/window.rs`, `ppu/render.rs`, `ppu/engine.rs`, `ppu/line_setup.rs` | gambatte `ppu.cpp`; SameBoy `wy_check`, `check_window` | port, derived | live | `gambatte/window` (478), mealybug, acid tests | **yes** | [ppu-window](ppu-window.md) |
| Pipeline sampling instants, object fetch and abort rules, CGB write delays, mode-3 end anchors | `ppu/render.rs`, `ppu/render/mode0.rs`, `ppu/render/sprite.rs`, `ppu/regs/stage.rs` | SameBoy `display.c`, `sm83_cpu.c`; gambatte for two pieces | port, derived | live | `gambatte/{sprites, scx_during_m3, scy, m0enable, …}`, mealybug photos | two pieces | [ppu-pipeline](ppu-pipeline.md) |
| APU channels 1, 2, 4, envelope, frame sequencer; the granule grid | apu/pulse.rs, apu/noise.rs, apu/envelope.rs, `apu/mod.rs` | SameBoy `apu.c`; gambatte `sound.cpp` for the grid | port, data, derived | live | SameSuite `apu` (hardware on CPU CGB E; **SameBoy's verdict** on CPU CGB C, 43 ROMs), `gambatte/sound` (300), blargg | the grid: **yes** | [apu](apu.md) |
| STAT interrupt engine (the FF0F read arm deleted 2026-12-08: [stat-irq](stat-irq.md), Implementation status) | `ppu/stat_engine.rs` (boundary only) | SameBoy `GB_STAT_update` | port, derived | live | `gambatte/{miscmstatirq, lycEnable, m1, m0enable, m2enable, …}`, mooneye, gbmicrotest | no | [stat-irq](stat-irq.md) |
| SGB packets, commands, border composite | `joypad.rs`, `ppu/sgb.rs`, `ppu/sgb/{commands,transfer,border}.rs` | SameBoy `sgb.c` | port | live on SGB | same-suite `sgb`, unit tests | no | [sgb-hle](sgb-hle.md) |
| Serial clock, OAM-bug triggers, MBC30 and MBC1-multicart detection, bus corners | `serial.rs`, `cpu/execute.rs`, `ppu/blocking.rs`, `cartridge.rs`, `interconnect/memory.rs` | SameBoy; mooneye-gb; one quoted gambatte formula | port, derived | live | see the plan | one comment | [small-items](small-items.md) |
| "DMG on GBC LCD" colour matrix | `crates/slopgb/src/postfx.rs` | gambatte's formula (comment says SameBoy) | formula | live (optional filter) | none | **yes** | [small-items](small-items.md) |
| Post-boot and power-on data | `ram_init.rs`, `model.rs`, `interconnect/boot.rs`, `tests/gbtr/power_on.rs` | captures published in gambatte's tree; one quoted expression | measurement data | live | captures, boot ROM runs | **decision** | [boot-and-power-on-data](boot-and-power-on-data.md) |
| S-DSP, SPC700 corners, BRR in the SF2 codec | `crates/slopgb-snes-apu/src/dsp/`, `src/spc700/`, `crates/slopgb-sf2/src/brr.rs` | Blargg `SPC_DSP.cpp` ("verbatim port"); bsnes | port, data, derived | live with the SPC700 plugin | SingleStepTests (CPU only) | no | [snes-audio](snes-audio.md) |
| Carried-over regions found by the 2026-12-10 audit: interrupt dispatch, the IME = 1 HALT return, the CGB tile-select read, FEA0-FEFF on CPU CGB E / AGB, the OAM corruption patterns; FF56 bit 4 deleted | `cpu/execute.rs`, `ppu/render/mode0.rs`, `interconnect/memory.rs`, `ppu/oam_bug.rs` | SameBoy | derived | live | see the plan | no | [carryover](carryover.md) |

**Confirmed clean** (hardware documents and ROM rows only):
`ppu/line_clock.rs` and `Ppu::derived_stat`, `ppu/access_lock.rs`,
`ppu/stat_write.rs`, the CPU decode and execute core (`cpu/execute.rs`,
gbctr tables), `timer.rs`, `apu/wave.rs`, `apu/length.rs`, `apu/output.rs`,
every mapper under `cartridge/`, the save-state code, `debug/`, the
`boot/` ROM sources, and outside core `slopgb-w65c816`, `slopgb-snes-ppu`,
`slopgb-sgb-coprocessor`'s Rust, `slopfp`, `slopscript`, `slopcam`, the
plugin API and host, `xtask`. Two notes on the clean set: `line_clock.rs`
reads the STAT engine's LYC register (`derived_lcd_on_stat`), so it is
coupled to [stat-irq](stat-irq.md); and `ram_init.rs`'s method is this project's own
while two of its inputs were published only inside gambatte source.

Against the Provenance section of `docs/ARCHITECTURE.md` (as of `88dc3cc9`),
this inventory adds: the gambatte suite harness; the VRAM-DMA window edges
in `ppu/access.rs`; the window comparator, WX = 166 carry-over and abort
re-anchor in `ppu/render/window.rs`; the pipeline items; the APU granule
grid; the colour matrix; the port tooling; and the S-DSP port.

## Probes

Mutations run in a scratch copy under `/tmp` on 2026-12-07 (default-profile
build, `SLOPGB_REQUIRE_ROMS=1`, census diffed against an unmodified run of
the same tree: 7199 rows pass, plus the harness's 5 `demo` self-test rows).
"Review" rows are from the code review of 2026-12-07
(code-review-433a06a0 in the main checkout's target/scratch) and were not
repeated.

| Mutation | Census rows that fail | Golden | Mooneye | Reading |
|---|---|---|---|---|
| Cycle clock and conflict maps, `vis_*`, palette stamps and the line-0 pulse mask, neutralised together | 0 | same | pass | inert (review) |
| FF0F read arm off | 1 (`window/m2int_wxA5_m0irq_2`) | n/a | n/a | live for one ROM (review); the arm is deleted since, with the window line's rise moved to the dot it stood in for |
| Timer/serial acknowledge window off | 4, all `[Cgb]` (`tima/tc00_irq_late_retrigger{,_ds}_2`, `serial/start_wait_trigger_int8_read_if{,_ds}_2`) | drifts | pass | pinned |
| STAT/VBlank acknowledge window off | 13 (seven `late_*_retrigger_2` ROMs) | drifts | pass | pinned |
| DMG halt-late masks off | 78 (35 mooneye2022, 28 wilbertpol, 9 gambatte, 6 gbmicrotest) | drifts | 2 functions fail | pinned |
| LCD-off alignment shadow's 6-half-dot arm off | 0 | same | pass | **unobserved** |
| VRAM-DMA window's 3-dot end margin removed | 5 | drifts | pass | pinned |
| OAM DMA: CGB redirect ignores FF46 bit 4 | 50, all `[Cgb]` | drifts | pass | pinned |
| OAM DMA: CGB VRAM-source read no longer zeroes | 6 | drifts | pass | pinned |
| CGB double-speed render-write delay 4 → 2 half-dots | 15 (`scx_during_m3_ds_*`) | drifts | pass | pinned |
| Early `LY = 153` load removed | 0 | same | pass | inert |
| OAM-bug read-increase row guard removed | 0 | same | pass | **unobserved** |

Every plan's first task repeats this for the mechanisms it lists (a
"mutation census"): a mechanism whose mutation moves no row, golden line or
mooneye case is unobserved, and the plan may not claim hardware evidence
for it.

## Acceptance gate

Run on a default-profile build (`--release` hides overflow panics) with the
ROM bundles present. All of it, for every step that lands:

| # | Check | Command | Pass |
|---|---|---|---|
| G1 | gbtr battery | `SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=<after.tsv> cargo test -p slopgb-core --test gbtr` | 229 functions pass, 1 ignored |
| G2 | Census identical | sort both TSVs and `diff` them | empty; 7199 `pass` rows, 0 baselined (the four `baselines/*.txt` and the in-source lists stay empty) |
| G3 | Golden byte-identical | `golden_fingerprint` (in G1) and `git diff --exit-code <base> -- crates/slopgb-core/tests/gbtr/golden/fingerprint.txt` | passes; the 9020-line file is untouched |
| G4 | mooneye | `SLOPGB_REQUIRE_ROMS=1 cargo test -p slopgb-core --test mooneye` | 94 functions (559 ROM × model) |
| G5 | Everything else | `cargo test --workspace` | every test green: core lib, `tests/game_quirks.rs`, `tests/savestate_migration.rs`, `tests/fuzz.rs`, `tests/line_clock.rs`, `tests/doc_symbols.rs`, `tests/source_size.rs`, `tests/provenance.rs` (with the plan's entries removed from `tests/provenance.allow`), frontend |
| G6 | Tests removed or rewritten | listed in the commit message with the row or test that now covers each | none dropped without a named replacement |
| G7 | Save states | `tests/savestate_migration.rs` with the retired version's fixture added; the cross-version check below | every older version loads and runs on; cross-version divergence only at instants the plan lists |
| G8 | Oracle differential | `SLOPGB_ORACLE=<repo>/target/oracle/debug/examples/obs_trace cargo test -p slopgb-core --test oracle -- --ignored`, plus the plan's corpus and fuzzer ([The oracle](#the-oracle)) | zero divergence (not applicable to phase 0, which precedes the oracle) |
| G9 | Seed sweep | `cargo test -p slopgb-core --test gbtr golden_seed_sweep -- --ignored --nocapture` before and after | same report |
| G10 | Lint | the pre-commit hook (fmt, clippy `-D warnings`) | clean |

G2 and G3 are the user's bar stated as checks. G8 is what makes "no less"
credible beyond the cases a ROM happens to test. A change that passes G1-G7
and fails G8 is not accepted; the difference is recorded as a finding
(possibly a real improvement) and decided separately.

## The oracle

The existing implementation, used as a black box.

- **What it is.** The `obs_trace` example built from the commit tagged
  `rederive-oracle` (step 0b), once, into `target/oracle/`, and never rebuilt
  from a later tree. A plan that adds observables changes only
  `crates/slopgb-core/tests/oracle/trace.rs`, on a branch from the tag, and
  builds that into `target/oracle-<plan>/`: the emulator stays the tag's.
  State with no public accessor gets a read-only `&self` one that advances
  no cycle (`GameBoy::sgb_view_state`).
- **What it emits** (`tests/oracle/trace.rs`). It runs a ROM on a model
  with the harness's pinned power-on RAM and prints a header naming the
  format, then one line per frame (a frame as `GameBoy::run_frame` ends it)
  with the frame count, the T-cycle count and hashes of: every instruction
  step's CPU state (registers, IME and the EI delay, HALT and STOP, double
  speed, T-cycle count); every M-cycle's record (`GameBoy::set_mcycle_trace`:
  DIV, TIMA, IF, FF41, FF44, FF55, NR52, PCM12, PCM34 and IE read through the
  `&self` debug path once the cycle's peripherals have advanced, then the
  CPU's access that cycle, read or write, address and value); the
  framebuffer and each of its 144 lines; the raw audio stream; VRAM, OAM,
  WRAM, HRAM, cart RAM, the I/O page with IE, and CGB palette RAM. CPU
  registers are taken per instruction, not per M-cycle: mid-instruction
  values are not architectural state. `--dump <frame>` prints that frame's
  steps and M-cycles in full, to locate a divergence. `--sgb` (the SGB HLE
  plan's build, branch `rederive-tools/obs-trace-sgb`) marks the header
  `sgb` and adds four hashes to every frame line: `sgb=` the SGB command
  state (screen palettes, attribute map, mask, system palettes, attribute
  files, border tiles, map and palettes), `snes=` the rest of the SGB view
  (`GameBoy::sgb_view_state`), `p1=` the CPU's P1 reads, `border=` the
  bordered 256×224 frame (`GameBoy::sgb_border`). Without it that build
  prints the tag's traces byte for byte.
- **How it is compared.** `crates/slopgb-core/tests/oracle.rs`, ignored
  unless run with `SLOPGB_ORACLE=<binary>`, runs each case in process and
  through the binary and compares the traces line for line, on all eight
  models: `oracle_corpus` (cgb-acid2, dmg-acid2 and ten gambatte ROMs, 60
  frames) and `oracle_fuzz` (seeded xorshift programs, as `tests/fuzz.rs`
  does, writing random values to random I/O registers at random M-cycle
  offsets; a plan's fuzzer calls `fuzz_rom` with its subsystem's registers).
  The plans' own differentials sit beside them (`oracle_oam_dma`,
  `oracle_sgb_fuzz` and the like).
  On the first differing frame both sides run again with that frame dumped,
  and the failure names the first differing step or M-cycle.
- **Cross-version save states.** `--save-at <cycles> <file>` saves the
  state at the first step boundary at or past that T-cycle and traces on
  from there. The new build loads it and must then stay identical to the
  oracle continuing from the same instant for 30 frames (`oracle_save_state`,
  one seeded instant per corpus ROM and model). This is the definition of
  "save-state compatibility preserved" used here; the fixture test alone
  covers one program at one instant.
- **What it is not.** It is not evidence about hardware. A behaviour known
  only from the oracle is reproduced (the gate requires it) and entered
  under [Open evidence](#open-evidence).

Building it (once, from the main checkout) and running G8:

```sh
git worktree add --detach /tmp/rederive-oracle rederive-oracle
cd /tmp/rederive-oracle
CARGO_TARGET_DIR=<repo>/target/oracle cargo build -p slopgb-core --example obs_trace
cd <repo> && git worktree remove /tmp/rederive-oracle

# G8, from the tree under test (about a minute)
SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE=<repo>/target/oracle/debug/examples/obs_trace \
  cargo test -p slopgb-core --test oracle -- --ignored

# one trace by hand
<repo>/target/oracle/debug/examples/obs_trace <rom> <model> <frames> \
  [--dump <frame>] [--save-at <cycles> <state-file>]
```

The build is the default profile (slopgb-core is optimised there), so an
overflow in the old code panics instead of wrapping.

Each test runs its cases in parallel on every hardware thread
(`SLOPGB_ORACLE_JOBS=<n>` sets the count; `SLOPGB_ORACLE_MODEL=<name>` keeps
one model) and lists its failures in case order. Each case holds one
machine-wide CPU slot while it runs (`/tmp/slopgb-slot-<i>.lock`, one per
hardware thread, `SLOPGB_SLOTS=<n>` overrides; shared with the gbtr matrices,
`crates/slopgb-core/tests/common/par.rs`), so gates run at once, from any
session or worktree, interleave case by case at about one busy case per core.
Slot files are created if possible, else opened read-only (a sandbox that
cannot open any runs unthrottled); `SLOPGB_GBTR_NO_LOCK=1` skips the slots.

## Clean-room procedure

**Frontend compatibility (user rule, 2026-12-07).** The rederivation makes no
code change in the frontend crates (`crates/slopgb`, `slopfp`, `slopscript`,
`slopcam`, `slopgb-plugin-host`); comments may change. Every public item
they use stays source-compatible, and `cargo test -p slopgb --bins` passes
with the frontend unmodified. The gate checks both.

Three roles, never combined in one session.

| Role | Reads | Writes |
|---|---|---|
| **Specification** | hardware documents (Pan Docs at the pinned commit, gbctr, datasheets, schematics), test-ROM sources and expected values, hardware photos and captures, `docs/hardware-state/line-start-timeline.md`, oracle traces | a behavioural specification in the plan file: mechanism, constants with their bracketing rows, an evidence table, the list of oracle-only behaviours |
| **Implementation** | the specification, the same evidence, oracle traces | the new code and its tests |
| **Audit** | everything, including the port and the upstream source | a similarity report: does the new module's structure follow the port or the upstream rather than the specification |

Rules:

1. **Forbidden to the first two roles:** SameBoy and gambatte source, any
   other emulator's source (gate-level ones such as GateBoy and MetroBoy
   included: the schematics are evidence, a transcription of them into an
   emulator is not), and the text of the ported code being replaced (each
   plan lists the ranges).
2. **Enforcement.** Each session runs in its own depth-1 clone of a
   preparation branch, under sandboxed settings that deny the main
   checkout, the quarantined emulator sources and the shared temp
   directories: [cleanroom/README.md](cleanroom/README.md), as built and
   checked. The preparation branch (`rederive-prep/<plan>`, on `rederive`)
   keeps only the ported module's boundary: the entry points the rest of
   the emulator calls (names and signatures as callers use them, with
   `todo!("rederive: <plan>")` bodies and a contract comment) and the
   save-state call sites, whose portion of the stream becomes
   `todo!("rederive: <plan> state")` without the old field order.
   Everything internal goes: private fields, types, helpers and their
   signatures, constants, state layout, fields an outside struct held only
   for the mechanism (replaced by one opaque placeholder type), and the
   comments and docs that describe them. A grep of the clone for the
   removed names finds nothing.
3. **Evidence over oracle.** A constant in the specification cites the rows
   that bracket it from both sides. If only the oracle fixes it, the
   specification says "oracle only" and names what would settle it.
   Derive mechanisms from hardware-level evidence first (die-shot netlists
   and schematics such as furrtek's read directly, gbctr, Pan Docs,
   datasheets, captures, test-ROM sources); do not adopt an existing
   emulator's architecture, state machines, event scheduling or
   terminology. Where several mechanisms fit equally, prefer the one that
   follows the hardware's structure and say why. The Design sections of
   these plans were written with knowledge of the ports: hypotheses to
   re-derive, not the design.
4. **No upstream names** in new code, comments or tests: fields are named
   for what they hold.
5. **Differential testing is allowed** until the port is deleted: the oracle
   is run, never read.
6. **Audit before deletion.** The auditor compares the new module with the
   deleted one and with the upstream file; a module that mirrors either is
   sent back.
7. **Where the work lands.** Sessions leave their work uncommitted in the
   clone; the parent session reviews it and commits it, signed, on the
   `rederive` branch. Rederivation work reaches `main` only when the user
   decides.

Limits, stated once: the people and models doing this work have seen public
emulator source before. The procedure gives a specification written from
evidence, a record of what each role could read, and an audit; it does not
give legal certainty, and it is not legal advice.

## Open evidence

Behaviours the plans must reproduce to keep the gate but cannot support with
hardware evidence today. They are the honest remainder of "derived".

| Behaviour | Why it is open | What would close it |
|---|---|---|
| CPU CGB C behaviour of APU channels 1, 2 and 4; the PCM12 rise lag that a retrigger does not end (round 5, 5041b708: closes the 12 `oracle_irq_halt_stop` cases, oracle only) | 43 SameSuite ROMs are pinned to SameBoy 1.0.2's verdicts, not to hardware; the lag rule has the oracle's 12 `speedchange` reads alone | run the 43 ROMs on a CPU CGB C; a PCM12 read one double-speed M-cycle after a retrigger |
| APU: the resume of a stalled sweep calculation (a tick inside the restart's calculation follows the die since [final-debias](final-debias.md)), the sweep lead on a DIV write, the DMG delayed noise start and free-running counter, the noise tables for C/DMG/AGB, two PCM read masks | no row | SameSuite-style ROMs printing per-step tables, run on hardware |
| LCD-off realignment after a speed switch | unobserved by the whole corpus | the test ROM specified in [interrupts-halt-stop](interrupts-halt-stop.md) |
| OAM-bug read-increase row guard; OAM bug during OAM DMA | unobserved | a blargg-style ROM over all rows |
| FF0F write commit in double speed; line 0's OAM pulse and the halt | no row named | to be settled by the plan's mutation census, else a ROM |
| VRAM DMA: the undriven-bus value of invalid sources; the LCD going off and on under an active transfer (now the plain latch, against the oracle); FF55 after a destination carry ([vram-dma](vram-dma.md) §De-bias) | no row reads them | two small ROMs on a CGB; an FF55 read after a carry |
| OAM DMA: the AGB extra-RAM skip; the WRAM redirect's first and last M-cycle; bus conflicts off `dmg08`/`cgb04c` (the CGB `$E0-$FF` source is settled: [oam-dma](oam-dma.md) §De-bias) | no AGB capture; no row moves the redirect edges; no conflict row on the other models | an AGB run; pushes into `DFFF` at W+2/W+161; the `busy*` matrix on those models |
| PPU: SGB and MGB LCDC-write arms (now the DMG's, no capture), CGB's unlagged LCDC.5 at activation, WX = 166 re-arm; the object-fetch OAM read and the HBlank-DMA lead on an `E_mode > E_irq` line ([ppu-pipeline](ppu-pipeline.md#de-bias-rom-source-analysis)) | source-only at the code | mealybug-style photos on those models |
| PPU window: a CGB FF4A read inside the WY write lag; a prefill object during a WX 0-7 restart; the DMG hold against an object on the next pixel; a DMG LCDC.5 set inside a carried line's first fetch ([ppu-window](ppu-window.md#de-bias-rom-source-analysis) D1, D8, D14, D15) | no row moves when each is mutated (D15 not mutated) | a CGB FF4A read within three dots of a WY write; DMG STAT rows or photographs of the three object and carry cases |
| SGB: the `$F1` single-packet rule, reserved border bits; the stop-bit discard ("oracle only", undecided with parity kept: Pan Docs says only that the bit "must be" 0); the pending command across a cut or bad-stop packet (kept here against the oracle, an evidence decision: [sgb-hle](sgb-hle.md) De-bias; the 66 fuzz cases that differ are exempt exactly, fd8e2091) | no ROM, no capture | two small SGB ROMs, case S1 of [sgb-hle/capture-rom-receiver.md](sgb-hle/capture-rom-receiver.md), and [sgb-hle/pending-cut.asm](sgb-hle/pending-cut.asm) |
| STAT: the double-speed LYC register's 4-dot cadence, the LYC value LCD off keeps on dots 0-1 of a line, the CGB WX = 166 mode-0 rise on the bare line's dot, the DMG mode-0 level held down through the fetch of objects on X = 167 (each against the oracle: [stat-irq](stat-irq.md#de-bias-rom-source-analysis)) | taken from the DMG-CPU B die's structure; no capture separates them from the oracle's choices (census identical) | a CGB double-speed LYC write seen on a dot `0 mod 4` with FF0F read on the next two M-cycles; LCD off on dots 0-2 with LYC = the ending line, then STAT = `40`; `window/m2int_wxA6_m0irq_{1,2}` at SCX 1-3 on a CGB; the `m0enable/enable_wxA6_2x_spxA7_{1-4}` kernel on a DMG with STAT = `08` written during the fetches and FF0F cleared before it |
| PPU: the extra dot the mode-0 interrupt leads the pipe end by once an object was fetched on the line ([final-debias](final-debias.md), PIPE-10) | against DMG-CPU B sheet 21 (one source, `WODU`, for the interrupt and FF41's mode); kept because 66 oracle cases differ without it and have no exemption | the exemption set, or FF0F read on each dot around the rise on a DMG line with one object |
| RP bit 4 on CPU CGB E (reads 1, as on every CGB, since the revision split was deleted: [carryover](carryover.md), S5) | no row | one read on hardware |
| The WRAM bus read on the AGB (R3's AGB arm); the AGB arms of the later revision where only CPU CGB E evidence exists, and of the immediate switch's extra M-cycle inside STOP; the OAM DMA release byte in OAM before any tick after a HALT wake (W25) | no AGB row or document; no row tells the store at the release from one a tick later | an AGB run of the busy-pop kernel, of the age `-cgbE` ROMs and of `spsw-interrupts-cgbE`; a ROM that reads FE05 in the release's own M-cycle |
| AGB WRAM and OBJ palette RAM statistics | one capture each, published only inside gambatte source | independent captures |
| The DMG logo tile-map rows left out of post-boot VRAM | the rows that need it are judged against emulator-rendered reference PNGs | hardware photos of those ROMs |
| S-DSP per-sample ordering; the S-DSP items where anomie's document (and fullsnes) contradict the oracle: the KON/KOFF poll, the echo sum's single clamp and the FIR output's bit 0 (the documents disagree there); the six rules where both agree (key-on envelope, end-without-loop, FLG bit 7's mute, main clamp, echo store, FIR form, GAIN phase) follow the documents since 2026-12-11, unchecked by hardware ([snes-audio](snes-audio.md#six-rules-to-the-documents-2026-12-11)); the IPL's port-sampling instants | no hardware vector set and no test ROM in this tree | a register-log / sample vector set; a capture of the APU port bus |

## Execution order

Phase 0, then gambatte-derived items (they gate the relicense), then
SameBoy-derived and the rest. Arrows are hard dependencies.

| Step | Plan | Size | Depends on | Gates the relicense |
|---|---|---|---|---|
| 0a | [inert-deletion](inert-deletion.md) (done: the inventory rows are removed) | M | none | its gambatte-framed stamp and the tooling: yes |
| 0b | the oracle, the provenance and SPDX checks, the clean-room kit (done: [as built](#step-0b-as-built)) | S | 0a | enables everything |
| 1a | [gambatte-suite-harness](gambatte-suite-harness.md) | S | none (tests only) | yes |
| 1b | [oam-dma](oam-dma.md) | M | 0b | yes |
| 1c | [vram-dma](vram-dma.md) | M | 1b | yes |
| 1d | [interrupts-halt-stop](interrupts-halt-stop.md) | L | 1c | yes |
| 1e | [ppu-pipeline](ppu-pipeline.md) | L | 0b | yes (two pieces) |
| 1f | [ppu-window](ppu-window.md) | L | 1e | yes |
| 1g | [apu](apu.md) tasks 1-4 (the clock tree replaces the granule grid) | M | 0b | yes |
| 1h | [small-items](small-items.md) tasks 2 and 6; [boot-and-power-on-data](boot-and-power-on-data.md) tasks 2-3 and the data decision | S | 0b | yes |
| 2a | [stat-irq](stat-irq.md) | M | 1d, 1e | no |
| 2b | [apu](apu.md) tasks 5-12 | L | 1g | no |
| 2c | [sgb-hle](sgb-hle.md) | M | 0b | no |
| 2d | [small-items](small-items.md) remaining tasks | S | 0b | no |
| 2e | [snes-audio](snes-audio.md) | M | none (other crates) | no, subject to the licence check in its task 1 |
| 3 | [Relicense](#relicense) | S | every "yes" above, and the decisions | n/a |

1b-1d, 1e-1f and 1g are three independent chains and can run in parallel
worktrees; each still lands through the full gate. The user's bar is no
ports at all, so phase 2 is part of the work, but the relicense does not
wait for it.

Step 0b:

```xml
<plan goal="shared infrastructure: the oracle, the provenance check, the SPDX check">
  <task id="1" model="opus" deps="none">
    <do>add the observable-trace example (per-frame hashes, full dump of one frame, save-at-instant) and the ignored comparison test driven by SLOPGB_ORACLE</do>
    <test>oracle_matches_itself: the in-process run and the binary of the same tree agree on cgb-acid2, dmg-acid2 and ten gambatte ROMs on every model</test>
    <done>tag rederive-oracle placed; target/oracle built from it</done>
    <why>every plan's G8 depends on it</why>
  </task>
  <task id="2" model="sonnet" deps="none">
    <do>add tests/provenance.rs: walk the workspace as source_size.rs does and fail on any upstream marker (file names and private identifiers of gambatte, SameBoy, bsnes, snes_spc, mooneye-gb) outside docs/rederivation and THIRD_PARTY_LICENSES.md; an allowlist per plan that shrinks as plans land</do>
    <test>provenance_allowlist_is_exact: fails on a marker in a file not allowlisted and on an allowlisted file that no longer has one</test>
    <done>passes at the tag with today's files allowlisted</done>
  </task>
  <task id="3" model="haiku" deps="none">
    <do>add an SPDX header check for every tracked source file type that carries one</do>
    <test>spdx_headers_are_uniform: one value across the workspace, listed exceptions (MIT example plugins, boot ROM sources)</test>
    <done>passes today with GPL-2.0-only as the value</done>
    <why>mechanical; nothing enforces the header today</why>
  </task>
  <task id="4" model="sonnet" deps="none">
    <do>reduce the test-ROM source clones to their test directories and record the session permission denials the implementation role runs under</do>
    <test>a scripted check that libgambatte/, testrunner.cpp and the mooneye-gb emulator sources are absent from the cache</test>
    <done>docs/hardware-state/hardware-pass-plan.md's clone table updated</done>
  </task>
</plan>
```

### Step 0b as built

**The oracle** (task 1). Tag `rederive-oracle` = `9badec49`. The core gained
a default-off hook, `GameBoy::set_mcycle_trace` / `take_mcycle_trace` (armed
in `armed_debug_hooks_do_not_perturb_emulation`, layout pinned by
`mcycle_trace_records_each_cycle_and_its_access`), and the read-only
`GameBoy::cpu_sleep`; the rest is `examples/obs_trace.rs`,
`tests/oracle/trace.rs` and `tests/oracle.rs`. Check at the tag: the tag's
binary against its own tree reports every corpus, fuzz and save-state case
identical (96 + 64 + 96 cases, about a minute). A scratch copy whose OAM
DMA start delay was 2 M-cycles instead of 1 (`interconnect/memory.rs`)
differed in 8 corpus cases (the `oamdma` ROM on every model, first at the
step after the transfer's first CPU read: A = `$C0` against the oracle's
`$C3`), 32 fuzz cases and 3 save-state cases.

**Provenance** (task 2). `tests/provenance.rs` `provenance_allowlist_is_exact`
against `tests/provenance.allow` (`<path> <upstreams> <plans>`, one file per
line; 119 files today: 89 name SameBoy, 50 gambatte, 11 `snes_spc`, 6 bsnes,
1 mooneye-gb). The markers (`MARKERS` there): the gambatte set is the relicense search below; SameBoy's
are its function names (`GB_` and a lowercase letter), its `GB_MODEL_` /
`GB_CONFLICT_` / `GB_IO_` / `GB_FETCHER_` / `GB_FRAMESKIP_` / `GB_SQUARE_`
families and a few other macros, its `Core/` file names, and the private
names the plans list (`wy_check`, ...);
bsnes `instruction`/`algorithm` method names and `SMP::`; `snes_spc`
`SPC_DSP`, `counter_rates`, `counter_offsets`, `new_kon`; mooneye-gb
`prefetch_next`. Emulator names and test-ROM names are not markers, so the
mooneye-gb multicart heuristic ([small-items](small-items.md) item 9) and
the "no emulator name" check of [snes-audio](snes-audio.md) stay those
plans' own checks. The search below was tightened to match: as first
written, `[oO]amDma[A-Z_]` also caught two of this project's own
identifiers, and `memory\.h\b` the field path `l.memory.h`.

**SPDX** (task 3). `spdx_headers_are_uniform` (same file): every Rust file
starts with `// SPDX-License-Identifier: GPL-2.0-only` and every shell script
has `# SPDX-License-Identifier: GPL-2.0-only` after its `#!` line (the three
scripts that had none got it). The one exception is a skill's reference
snippet (`SPDX_EXCEPTIONS`). Assembly, Python, TOML and Markdown carry no
header and are not checked. The value is the `LICENSE` constant.

**Clone reduction and permission denials** (task 4): applied on
2026-12-07 as below; the session settings and their check are
[cleanroom/README.md](cleanroom/README.md).

The test-source clones in `~/.cache/slopgb-test-rom-src/` are depth-1 git
clones, so each `.git/` holds the whole cloned tree too:

| Clone | Keep | Remove or move aside |
|---|---|---|
| `gambatte/` (gambatte-core) | `test/hwtests/`, `COPYING`, `README.md` | `libgambatte/` (the emulator), `common/`, `scripts/`, `test/testrunner.cpp`, `test/SConstruct`, `test/qdgbas.py`, `test/scripts/`, `changelog`, `INSTALL.md`, `README`, `.github/`, `.git/` |
| `mooneye-gb/` (wilbertpol fork) | `tests/`, `LICENSE`, `README.markdown` | `src/` (the emulator), `Cargo.toml`, `Cargo.lock`, `build_win.bat`, `run_acceptance_tests.sh`, `roms/`, `docs/`, `.travis.yml`, `.git/` |
| `age-test-roms/`, `gbmicrotest/`, `mealybug-tearoom-tests/`, `mooneye-test-suite/`, `SameSuite/` | all | nothing: test sources only |

Elsewhere on disk: `~/.cache/sbbuild/` holds the SameBoy 1.0.2 source
(`SameBoy-1.0.2/`, with this project's harness programs `mooneyerun.c`,
`ftrun.c`, `hramdump.c`, `sbaudio.c` at its root and its `make tester`
build in `build/`) and the same source as `sb.tgz`; `~/.cache/yay/sameboy/`
holds the AUR package's SameBoy 1.0.1-1.0.3 source tarballs. No bsnes or
`snes_spc` source was found under the home directory. The removed parts
and both SameBoy caches now sit in one quarantine directory,
`~/.cache/rederive-quarantine/`, which the denials cover; the SameBoy boot
ROMs are copied to `~/.cache/sameboy-bin/BootROMs/` for the audit role.

The specification and implementation roles run under the settings in
[cleanroom/](cleanroom/README.md). What the denials break for those roles:

- The SameBoy tester (`sameboy_tester`), which
  `.claude/skills/rom-diff-weld/SKILL.md` uses to classify rows
  SameBoy-pass, and the SameBoy trace diffs that skill's method relies on:
  audit role only.
- `mooneyerun` and the other harness programs: their sources left the
  repository with `docs/sameboy-port/tools` in `8fa4703b` and survive only
  as copies inside the SameBoy tree, no binary of them is cached, and a
  build links SameBoy's `Core` objects. The CPU CGB C SameSuite verdicts
  cited in `tests/gbtr/same_suite.rs` and `docs/hardware-state/apu.md`
  cannot be re-derived in those roles.
- `docs/hardware-state/hardware-pass-plan.md`'s clone table and its
  "re-clone with `git clone --depth 1`" instruction: a re-clone brings the
  emulators back, so it becomes "re-clone, then strip as above", and the
  wilbertpol row's sources are `tests/` only (they already are).
- Web access: Pan Docs (gitignored under `docs/reference/`) and the ROM
  bundles are copied into the clone; gbctr and the schematics are fetched
  before the session starts.
- The main checkout, its history and `target/oracle*` are out of reach;
  the parent session reviews and commits the work left in the clone.

## Relicense

**Target: MIT** (decided 2026-12-08; the second contributor approved). One
commit, last on `rederive`, made by `tools/relicense-mit.sh` (SPDX headers and
`license` fields) plus the text changes the same branch carries
(`rederive-tools/relicense`: `LICENSE`, `README.md` and
`THIRD_PARTY_LICENSES.md` licence sections, the dependency rule in the
`CLAUDE.md` files, the `LICENSE` constant of `tests/provenance.rs`). The
Sony/Nintendo IPL bytes and N-SPC tables stay outside the grant, stated in
both licence sections.

**Before applying:**

1. The APU clean-room version (`rederive-int/apu`) merges with its gate
   green, so no SameBoy-ported code remains (until then the SameBoy notice
   stays).
2. The final integrated acceptance gate is green on the merged `rederive`.
3. Re-run the script on that `rederive` and the checks below; rebuild the
   branch rather than rebasing it.

**Checks after applying:** the script exits 0 (it fails if a GPL-2.0 header
or `license` field is left); `cargo test -p slopgb-core --test provenance
--test doc_symbols --test source_size`, `cargo test -p slopgb --bins`,
clippy and fmt pass.

History is not rewritten: every commit before the relicensing commit stays
under the licence it was published with.

The earlier GPL-3.0 gate and checklist (this section before 2026-12-08) are
superseded; the plans and records elsewhere keep that history.

## Decisions for the user

1. **GPL-3.0-only or GPL-3.0-or-later.** Nothing in the tree forces either
   once the plans land. "-or-later" lets the code combine with future GPL
   versions and with AGPL-3.0 network services; "-only" keeps the terms
   fixed. bsnes is GPL-3.0-or-later (verified in
   [snes-audio](snes-audio.md)), so a kept bsnes-derived routine allows
   either; it does not fit today's GPL-2.0-only.
2. **The second contributor's consent** (relicense gate, item 5).
3. **Captures published in gambatte's tree** as measurement data:
   [boot-and-power-on-data](boot-and-power-on-data.md), options 1-3.
4. **The guest SDK's licence.** `b8f509a4` said `slopfp` and
   `slopgb-plugin-api` stay MIT so that plugin authors are not bound by the
   GPL; both now inherit the workspace licence and carry GPL-2.0-only
   headers. Decide which was intended before the headers are rewritten.
5. **Unobserved behaviours** (the LCD-off alignment shadow, the OAM-bug row
   guard): reproduce from the oracle (the default here) or remove, given
   that no test can tell the difference.
6. **The colour filter** in `postfx.rs`: new matrix (default) or keep and
   cite.
7. **The N-SPC engine's provenance** ([snes-audio](snes-audio.md)): its
   specification says part was disassembled from Nintendo's ROM engine.
   Decided 2026-12-07: kept, and said so in `THIRD_PARTY_LICENSES.md`.
8. **The SPC700 IPL ROM** ([snes-audio](snes-audio.md)): 64 bytes of
   Sony/Nintendo firmware under no licence. Decided 2026-12-07: replaced by
   a clean-room program with the same behaviour at the SPC700's boundary;
   the original stays until that lands. The clean-room program came out
   identical to the original; the user chose to ship it as written
   (2026-12-07).
