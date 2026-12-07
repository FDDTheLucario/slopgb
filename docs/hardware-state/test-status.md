# Test status & harness

## Mooneye

- All mooneye tests green — 559/559 rom×model combos (mts-20240926 bundle), CI-verified on linux/windows/macos.
- Pass-detection protocol per category:

| Category | Pass detection |
|---|---|
| acceptance / emulator-only / misc | Breakpoint protocol |
| sprite_priority | Frame compare |
| madness/mgb_oam_dma_halt_sprites | Frame compare (this ROM halts forever, never executes `LD B,B`) |

- Reference frames for the frame-compare cases are vendored under `crates/slopgb-core/tests/expected/`.

## game-boy-test-roms v7.0 battery

- Battery green (`tests/gbtr`: 10 suite modules).
- Each suite is ratcheted against an exact known-failure baseline:
  - unlisted failure = regression
  - passing/orphaned entry = stale
  - both fail the run.
- A whole-collection inventory guard pins every on-disk ROM claimed-or-exempt exactly once.
- 0 baselined floor cases (per-suite below), all 229 suite tests green.
- Four shipped ROMs cannot pass on hardware as built and are exempt, with the
  evidence at each list: gbmicrotest `dma_basic` (`TESTBENCHES`: it stores no
  verdict), `halt_op_dupe_delay` and `stat_write_glitch_l154_d`
  (`STALE_EXPECTATIONS`: the expected value is unreachable), blargg
  `oam_bug/rom_singles/7-timing_effect` (`DEFECTIVE`: the single overruns its
  own text buffer). The two stale expectations run as corrected builds from
  `roms/gbmicrotest-fixed/` (`corrected_fixtures_pass`); the blargg single
  passes with its text mirror stubbed (measured, not a standing test).
- Twelve gambatte DMG palette ROMs plan no matrix case: their reference is not
  what a DMG shows; the lists and evidence are in
  `tests/gbtr/gambatte/dmg_palette.rs` ([`line-start-timeline.md`](line-start-timeline.md), "Palette writes on the DMG").
- Every harness machine and the golden power up with
  `RamInit::PowerOn(PINNED_RAM_SEED)` (`tests/common/mod.rs`); twenty DMG ROMs
  that depend on OAM they never write get an OAM-only clear (gbmicrotest
  `OAM_CLEARED`, age `DMG_OAM_CLEARED`), and the gambatte suite starts
  CGB-flagged carts on its reference unit's OBJ palette RAM
  (`REFERENCE_OBJ_PALETTE_RAM`). `SLOPGB_RAM_SEED` re-runs at
  another seed: [`power-on-ram.md`](power-on-ram.md) §Seed sweep lists the
  rows that move.
- The counts are the hardware-derived line clock's
  ([`line-start-timeline.md`](line-start-timeline.md)).

### Per-suite breakdown (cases/baselined)

Counted from a `SLOPGB_GBTR_CENSUS` dump of the full run (2026-12-07, with
`SLOPGB_REQUIRE_ROMS=1`): one row is one rom×model case; 7199 cases, 0
baselined (the dump's five `demo` rows are the harness's own self-test, not
ROMs). Re-count after any change (`awk` over the dump) rather than editing by
hand.

| Suite | Cases | Baselined |
|---|---|---|
| acid | 4 | 0 |
| age | 84 | 0 |
| blargg | 81 | 0 |
| gambatte | 5259 | 0 |
| gbmicrotest | 480 | 0 |
| mealybug | 55 | 0 |
| mooneye2022 | 559 | 0 |
| same-suite | 92 | 0 |
| smallsuites | 24 | 0 |
| wilbertpol | 561 | 0 |

- No row is baselined. The former floor classes and the approaches each
  refuted are archived in [`floor-history.md`](floor-history.md).

### Runtime

- Full gbtr run ≈230 s debug / ≈350 s release. Heavily machine-dependent — a slow
  box runs several times longer; treat these as a fast-workstation figure, not a
  budget.
- Dominated by gambatte_matrix's 5259 cases (dev/test profiles already build core at opt-level 2).

## Unit tests & ROM availability

- All subsystems implemented; 1119 core unit tests (`cargo test -p slopgb-core --lib`, 2026-12-07).
- Missing test ROMs skip silently unless `SLOPGB_REQUIRE_ROMS=1` (set in CI) — run `test-roms/download.sh` first.

## The age ladders — decoded

An age ROM's exit registers say nothing: every failing row reports the same
`B=00 C=6B D=14 E=06 H=98 L=10`. But the suite's shared checker compares a
MEASURED buffer (`$C600+`) against an EXPECTED ROM table byte by byte, and at
its `cp b` both values are live — so `docs/sameboy-port/tools/age_decode.py`
dumps the whole ladder and names the failing rungs. The checker is library code
at `$136F` (`$1382` in the `ncm` builds); the tool finds it by pattern.

The age rows this decoding was built to chase all pass (2026-12-06) and
have left the baseline; the method stands for the next ladder.

**What a rung value means.** The ladder source is public (c-sp/age-test-roms,
`src/`). The suite's `compact_results` (`src/_include/utilities.inc`) folds
one `_TEST` run — 12 timed accesses — into one rung: `$FF` when all 12 match
the expected table, otherwise the INDEX (0-11) of the first mismatching
access. Rung `8*row + i` is SCX `row` at the `i`-th `DELAY` (rows 8-15 repeat
the sweep at double speed on CGB). So `#26: got 09` is SCX 3, third delay,
access 9 — for `vram-read` the next frame's line-0 mode-0 edge. Decode the
failing access this way, then align a SameBoy access trace against ours by
access index (the program flow is identical, so the N-th access is the same
instruction in both).
