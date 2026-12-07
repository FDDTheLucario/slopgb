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
GPL-3.0-or-later; Blargg `snes_spc` LGPL-2.1-or-later and bsnes GPL-3.0-only,
both to be confirmed ([snes-audio.md](snes-audio.md)).

| Item | Main files (under `crates/slopgb-core/src/` unless noted) | From | Class | Live | Pinned by | gambatte | Plan |
|---|---|---|---|---|---|---|---|
| Deferred-commit cycle clock, write-conflict maps | `cycle_clock.rs`, `interconnect/cycle.rs` | SameBoy `sm83_cpu.c` | port, data | inert | nothing | no | [inert-deletion](inert-deletion.md) |
| cc+0 mode view (`vis_*`), palette stamp, line-0 pulse mask, PPU ack squash, dead fields, `mode_timeline.rs` | `ppu/stat_irq.rs`, `ppu/render/mode0.rs`, `interconnect/tick.rs`, `interconnect.rs` | SameBoy; palette stamp framed on gambatte | derived | inert | nothing | palette stamp: yes | [inert-deletion](inert-deletion.md) |
| Port tooling | `docs/sameboy-port/tools/` | SameBoy excerpts; gambatte glyph table | data | not built | n/a | yes | [inert-deletion](inert-deletion.md) |
| gambatte suite harness | `crates/slopgb-core/tests/gbtr/gambatte.rs`, `tests/common/framecmp.rs`, `examples/run_gambatte.rs` | gambatte `testrunner.cpp`, `initstate.cpp` | data, derived | live (judges 5259 rows) | itself | **yes** | [gambatte-suite-harness](gambatte-suite-harness.md) |
| OAM DMA engine and bus conflicts | `interconnect/oam_dma.rs`, `interconnect/memory.rs`, `interconnect.rs` | gambatte `memory.cpp`, `memptrs.cpp` | port, data | live | `gambatte/oamdma` (811), mooneye `oam_dma*` | **yes** | [oam-dma](oam-dma.md) |
| CGB VRAM DMA engine and its window edges | `interconnect/hdma.rs`, `interconnect/tick.rs`, `ppu/access.rs` | gambatte `memory.cpp` `dma()`, `video.cpp`; SameBoy for the service point | port, derived | live | `gambatte/dma` (229), same-suite `dma` (4), mealybug `dma` (2) | **yes** | [vram-dma](vram-dma.md) |
| Acknowledge windows, HALT sampling and entry, STOP / speed switch, LCD-off alignment shadow | `interconnect/speed.rs`, `interconnect/tick.rs`, `interconnect/bus.rs`, `cpu/mod.rs` | gambatte `Memory::ackIrq`, `Memory::stop`; SameBoy `sm83_cpu.c` | port, derived | live; the alignment shadow unobserved | `gambatte/{halt, irq_precedence, lcdirq_precedence, speedchange, tima, serial}`, mooneye, gbmicrotest, age | **yes** | [interrupts-halt-stop](interrupts-halt-stop.md) |
| Window machine | `ppu/render/window.rs`, `ppu/render.rs`, `ppu/engine.rs`, `ppu/line_setup.rs` | gambatte `ppu.cpp`; SameBoy `wy_check`, `check_window` | port, derived | live | `gambatte/window` (478), mealybug, acid tests | **yes** | [ppu-window](ppu-window.md) |
| Pipeline sampling instants, object fetch and abort rules, CGB write delays, mode-3 end anchors | `ppu/render.rs`, `ppu/render/mode0.rs`, `ppu/render/sprite.rs`, `ppu/regs/stage.rs` | SameBoy `display.c`, `sm83_cpu.c`; gambatte for two pieces | port, derived | live | `gambatte/{sprites, scx_during_m3, scy, m0enable, …}`, mealybug photos | two pieces | [ppu-pipeline](ppu-pipeline.md) |
| APU channels 1, 2, 4, envelope, frame sequencer; the granule grid | `apu/pulse.rs`, `apu/noise.rs`, `apu/envelope.rs`, `apu/mod.rs` | SameBoy `apu.c`; gambatte `sound.cpp` for the grid | port, data, derived | live | SameSuite `apu` (hardware on CPU CGB E; **SameBoy's verdict** on CPU CGB C, 43 ROMs), `gambatte/sound` (300), blargg | the grid: **yes** | [apu](apu.md) |
| STAT interrupt engine, FF0F read arm | `stat_update.rs`, `ppu/stat_irq/reclock.rs`, `ppu/stat_irq/ff0f.rs` | SameBoy `GB_STAT_update` | port, derived | live (the read arm for one ROM) | `gambatte/{miscmstatirq, lycEnable, m1, m0enable, m2enable, …}`, mooneye, gbmicrotest | no | [stat-irq](stat-irq.md) |
| SGB packets, commands, border composite | `joypad.rs`, `ppu/sgb.rs`, `ppu/sgb/{commands,transfer,border}.rs` | SameBoy `sgb.c` | port | live on SGB | same-suite `sgb`, unit tests | no | [sgb-hle](sgb-hle.md) |
| Serial clock, OAM-bug triggers, MBC30 and MBC1-multicart detection, bus corners | `serial.rs`, `cpu/execute.rs`, `ppu/blocking.rs`, `cartridge.rs`, `interconnect/memory.rs` | SameBoy; mooneye-gb; one quoted gambatte formula | port, derived | live | see the plan | one comment | [small-items](small-items.md) |
| "DMG on GBC LCD" colour matrix | `crates/slopgb/src/postfx.rs` | gambatte's formula (comment says SameBoy) | formula | live (optional filter) | none | **yes** | [small-items](small-items.md) |
| Post-boot and power-on data | `ram_init.rs`, `model.rs`, `interconnect/boot.rs`, `tests/gbtr/power_on.rs` | captures published in gambatte's tree; one quoted expression | measurement data | live | captures, boot ROM runs | **decision** | [boot-and-power-on-data](boot-and-power-on-data.md) |
| S-DSP, SPC700 corners, BRR in the SF2 codec | `crates/slopgb-snes-apu/src/dsp/`, `src/spc700/`, `crates/slopgb-sf2/src/brr.rs` | Blargg `SPC_DSP.cpp` ("verbatim port"); bsnes | port, data, derived | live with the SPC700 plugin | SingleStepTests (CPU only) | no | [snes-audio](snes-audio.md) |

**Confirmed clean** (hardware documents and ROM rows only):
`ppu/line_clock.rs` and `Ppu::derived_stat`, `ppu/access_lock.rs`,
`ppu/stat_write.rs`, the CPU decode and execute core (`cpu/execute.rs`,
gbctr tables), `timer.rs`, `apu/wave.rs`, `apu/length.rs`, `apu/output.rs`,
every mapper under `cartridge/`, the save-state code, `debug/`, the
`boot/` ROM sources, and outside core `slopgb-w65c816`, `slopgb-snes-ppu`,
`slopgb-sgb-coprocessor`'s Rust, `slopfp`, `slopscript`, `slopcam`, the
plugin API and host, `xtask`. Two notes on the clean set: `line_clock.rs`
reads the STAT engine's LYC latch and mode at two points
(`line_144_oam_bridge`, `derived_lcd_on_stat`), so it is coupled to
[stat-irq](stat-irq.md); and `ram_init.rs`'s method is this project's own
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
| FF0F read arm off | 1 (`window/m2int_wxA5_m0irq_2`) | n/a | n/a | live for one ROM (review) |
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
| G5 | Everything else | `cargo test --workspace` | every test green: core lib, `tests/game_quirks.rs`, `tests/savestate_migration.rs`, `tests/fuzz.rs`, `tests/line_clock.rs`, `tests/doc_symbols.rs`, `tests/source_size.rs`, frontend |
| G6 | Tests removed or rewritten | listed in the commit message with the row or test that now covers each | none dropped without a named replacement |
| G7 | Save states | `tests/savestate_migration.rs` with the retired version's fixture added; the cross-version check below | every older version loads and runs on; cross-version divergence only at instants the plan lists |
| G8 | Oracle differential | the plan's corpus and fuzzer ([The oracle](#the-oracle)) | zero divergence (not applicable to phase 0, which precedes the oracle) |
| G9 | Seed sweep | `cargo test -p slopgb-core --test gbtr golden_seed_sweep -- --ignored --nocapture` before and after | same report |
| G10 | Lint | the pre-commit hook (fmt, clippy `-D warnings`) | clean |

G2 and G3 are the user's bar stated as checks. G8 is what makes "no less"
credible beyond the cases a ROM happens to test. A change that passes G1-G7
and fails G8 is not accepted; the difference is recorded as a finding
(possibly a real improvement) and decided separately.

## The oracle

The existing implementation, used as a black box.

- **What it is.** The build of the commit tagged `rederive-oracle`: the
  first commit after [inert-deletion](inert-deletion.md) that also carries
  the trace example below. It is built once into `target/oracle/` and never
  rebuilt from a later tree.
- **What it emits.** A new example, working name obs-trace, that runs a ROM
  on a model with the harness's pinned power-on RAM and prints, per frame,
  hashes of the observables: per M-cycle the CPU registers, IME and halt
  state, IF, IE, the bus access of that cycle (address, value, direction)
  and a fixed set of register reads through the `&self` debug path (DIV,
  TIMA, FF41, FF44, FF55, NR52, PCM12/PCM34); per frame the framebuffer and
  per-line framebuffer hashes, the raw audio stream, and VRAM/OAM/WRAM/HRAM/
  cart-RAM hashes. With a frame number it prints that frame's M-cycles in
  full, to locate a divergence. Each plan adds the observables it names.
- **How it is compared.** A test in the new tree (ignored unless
  `SLOPGB_ORACLE=<binary>` is set) runs the same ROM in process
  and through the binary and compares the hashes: over the plan's corpus,
  and over the plan's fuzzer (seeded xorshift programs, as `tests/fuzz.rs`
  does), which writes the subsystem's registers at random M-cycle offsets.
- **Cross-version save states.** The oracle binary can save a state at a
  seeded instant. The new build loads it and must then stay identical to
  the oracle continuing from the same instant for 30 frames. This is the
  definition of "save-state compatibility preserved" used here; the fixture
  test alone covers one program at one instant.
- **What it is not.** It is not evidence about hardware. A behaviour known
  only from the oracle is reproduced (the gate requires it) and entered
  under [Open evidence](#open-evidence).

## Clean-room procedure

Three roles, never combined in one session.

| Role | Reads | Writes |
|---|---|---|
| **Specification** | hardware documents (Pan Docs at the pinned commit, gbctr, datasheets, schematics), test-ROM sources and expected values, hardware photos and captures, `docs/hardware-state/line-start-timeline.md`, oracle traces | a behavioural specification in the plan file: mechanism, constants with their bracketing rows, an evidence table, the list of oracle-only behaviours |
| **Implementation** | the specification, the same evidence, oracle traces | the new code and its tests |
| **Audit** | everything, including the port and the upstream source | a similarity report: does the new module's structure follow the port or the upstream rather than the specification |

Rules:

1. **Forbidden to the first two roles:** SameBoy and gambatte source, any
   other emulator's source, and the text of the ported code being replaced
   (each plan lists the ranges).
2. **Enforcement.** The implementer works in a worktree from which the
   ported ranges have been removed by a preparation commit (signatures and
   `todo!()` bodies remain). The session's permission settings deny reads
   of `target/oracle*` sources, of history (`git show`/`git log -p` on the
   ported paths), and of emulator trees. The test-ROM source clones are
   reduced first: `~/.cache/slopgb-test-rom-src/gambatte/` currently holds
   the whole emulator (`libgambatte/`, `test/testrunner.cpp`) beside
   `test/hwtests/`, and the wilbertpol `mooneye-gb/` clone holds an
   emulator beside its tests; only the test directories may remain.
3. **Evidence over oracle.** A constant in the specification cites the rows
   that bracket it from both sides. If only the oracle fixes it, the
   specification says "oracle only" and names what would settle it.
4. **No upstream names** in new code, comments or tests: fields are named
   for what they hold.
5. **Differential testing is allowed** until the port is deleted: the oracle
   is run, never read.
6. **Audit before deletion.** The auditor compares the new module with the
   deleted one and with the upstream file; a module that mirrors either is
   sent back.

Limits, stated once: the people and models doing this work have seen public
emulator source before. The procedure gives a specification written from
evidence, a record of what each role could read, and an audit; it does not
give legal certainty, and it is not legal advice.

## Open evidence

Behaviours the plans must reproduce to keep the gate but cannot support with
hardware evidence today. They are the honest remainder of "derived".

| Behaviour | Why it is open | What would close it |
|---|---|---|
| CPU CGB C behaviour of APU channels 1, 2 and 4 | 43 SameSuite ROMs are pinned to SameBoy 1.0.2's verdicts, not to hardware | run the 43 ROMs on a CPU CGB C |
| APU: both NR10 in-flight glitch forms, the sweep lead on a DIV write, the DMG delayed noise start and free-running counter, the noise tables for C/DMG/AGB, two PCM read masks | no row | SameSuite-style ROMs printing per-step tables, run on hardware |
| LCD-off realignment after a speed switch | unobserved by the whole corpus | the test ROM specified in [interrupts-halt-stop](interrupts-halt-stop.md) |
| OAM-bug read-increase row guard; OAM bug during OAM DMA | unobserved | a blargg-style ROM over all rows |
| FF0F write commit in double speed; line 0's OAM pulse and the halt | no row named | to be settled by the plan's mutation census, else a ROM |
| VRAM DMA: invalid sources copy `$FF`; LCD back on resumes an arming | unit tests only | two small ROMs on a CGB |
| OAM DMA: CGB `$E0-$FF` sources, the AGB extra-RAM skip | unit test only; no AGB capture | the `busyread` matrix extended; an AGB run |
| PPU: SGB and MGB LCDC-write arms, the aborted-object rule, LCDC.0 against the window, CGB's unlagged LCDC.5 at activation, WX = 166 re-arm | source-only at the code | mealybug-style photos on those models |
| SGB: stop-bit discard, the `$F1` single-packet rule, reserved border bits | no ROM, no capture | two small SGB ROMs |
| RP bit 4 on CPU CGB E | no row | one read on hardware |
| AGB WRAM and OBJ palette RAM statistics | one capture each, published only inside gambatte source | independent captures |
| The DMG logo tile-map rows left out of post-boot VRAM | the rows that need it are judged against emulator-rendered reference PNGs | hardware photos of those ROMs |
| S-DSP per-sample ordering | no hardware vector set in this tree | a register-log / sample vector set |

## Execution order

Phase 0, then gambatte-derived items (they gate the relicense), then
SameBoy-derived and the rest. Arrows are hard dependencies.

| Step | Plan | Size | Depends on | Gates the relicense |
|---|---|---|---|---|
| 0a | [inert-deletion](inert-deletion.md) | M | none | its gambatte-framed stamp and the tooling: yes |
| 0b | the oracle, the provenance and SPDX checks (tasks below) | S | 0a | enables everything |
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

## Relicense

The last step, one commit, after every row marked "yes" above has landed.

**The gate** (all must hold at the relicensing commit):

1. The inventory's `gambatte` column: every **yes** row is replaced, with
   the commit that deleted the port recorded beside it; the "decision" row
   is decided in writing.
2. The provenance test of step 0b passes with an **empty** gambatte
   allowlist, and this search prints nothing:

   ```sh
   git grep -nIE 'ioamhram_|[oO]amDma[A-Z_]|lOamDmaUpdate|dmaSource_|dmaDestination_|gdmaReqFlagged|memevent_|intevent_|intreq_|lcd_\.|psg_\.|flag[HG]dmaReq|hdmaIsEnabled|(enable|disable)Hdma|lcdcChange|haltHdmaState_|hdma_requested|ackDmaReq|rdisabledRam|OamReader|agbFlag_|Memory::(stop|halt|event|ackIrq)|nontrivial_|updateTimaIrq|updateSerial|predictedNextM0Time|m0Time|cgbpAccessible|isHdmaPeriod|plotPixel|M3Start|M2_Ly0|winYPos|lcdcWinEn|handleWinDrawStartReq|win_draw_start|LoadSprites|mstat_irq|LycIrq|PSG::|cgbObjpDump|setInitial(AgbWram|Vram)|gbcToRgb32|tileFromChar|testrunner|memptrs|initstate|mem_dumps|next_m0_time|sprite_mapper|(memory|video|ppu|sound)\.(cpp|h)\b' \
     -- crates xtask boot roms docs ':!docs/rederivation' ':!THIRD_PARTY_LICENSES.md'
   ```

   Test-ROM names (`gambatte/window/late_wx_1`) and the suite's name are
   not markers and stay. The "gambatte source symbols" group of
   `crates/slopgb-core/tests/doc_symbols.allow` is empty.
3. The [acceptance gate](#acceptance-gate) is green at that commit.
4. Each replaced gambatte-derived module has its audit report (role 3).
5. Every contributor whose GPL-2.0-only contributions remain has agreed in
   writing. `git shortlog -sne` shows two authors; the second
   (55 commits, 2026-07-13 to 2026-10-06) contributed under MIT before
   `b8f509a4` (2026-08-05) and under GPL-2.0-only after it (the headless
   mode and `slopscript` among others).
6. The upstream licences in [snes-audio](snes-audio.md) are confirmed, so
   that nothing GPL-3.0-incompatible is known to remain.

**The change** (a checklist, from the audit of 2026-12-07):

- `Cargo.toml:28`: `license = "GPL-2.0-only"` → the chosen GPL-3.0
  identifier. Eighteen crates inherit it through `license.workspace`.
- Four manifests hard-code `license = "MIT"` while their sources carry a
  GPL-2.0-only header (three plugin fixtures under
  `crates/slopgb-plugin-host/tests/fixtures/`, and
  `crates/slopgb/reference-tools`): make header and manifest agree.
- `crates/slopgb-core/tests/savestate_fixtures/regen.sh` writes a manifest
  with the licence string: update it.
- `LICENSE`: the preamble (version 2, "as published", the FSF postal
  address) and the GPLv2 text → GPLv3.
- SPDX headers: 579 Rust files and one shell script carry
  `SPDX-License-Identifier: GPL-2.0-only`; change the value everywhere with
  the check from step 0b guarding it. Files with no header today (assembly,
  Python, C, TOML, the headless example script) get one or are listed as
  exceptions.
- Dependency rules: `CLAUDE.md` (the GPL-2.0 compatibility rule and its
  Apache-2.0 exception note), `crates/slopgb/CLAUDE.md`,
  `crates/slopcam/CLAUDE.md`, the comments in `crates/slopgb/Cargo.toml` and
  `crates/slopcam/Cargo.toml`, and `docs/ui-state/camera.md`'s licence
  audit: Apache-2.0 becomes compatible, so the rule becomes "GPL-3.0
  compatible" and the pending exception for the seven Apache-2.0-only crates listed in
  `THIRD_PARTY_LICENSES.md` (winit, cpal and five in winit's subtree)
  closes. No dependency in `Cargo.lock` is GPL-3.0-incompatible.
- `THIRD_PARTY_LICENSES.md`: the opening statement and the gambatte section
  (it becomes a reference credit; "derived" no longer applies); the SameBoy
  Expat notice stays for as long as any SameBoy-ported code remains and
  becomes a credit after phase 2; the "pending a decision" table is
  resolved; add what is missing today (the DejaVu-derived UI font, the IPL
  ROM, any notice [snes-audio](snes-audio.md) task 1 finds due).
- `README.md`: the licence section and the gambatte credit; the
  "clean-room" wording for the SNES cores once it is true.
- `docs/ARCHITECTURE.md`'s Provenance section: the ported table shrinks to
  what phase 2 has not yet replaced.

History is not rewritten: every commit before the relicensing commit stays
under the licence it was published with.

## Decisions for the user

1. **GPL-3.0-only or GPL-3.0-or-later.** Nothing in the tree forces either
   once the plans land. "-or-later" lets the code combine with future GPL
   versions and with AGPL-3.0 network services; "-only" keeps the terms
   fixed. If any bsnes-derived routine is kept and bsnes is confirmed
   GPL-3.0-only, those files could not be "-or-later".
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
