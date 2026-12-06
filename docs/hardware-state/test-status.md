# Test status & harness

## Mooneye

- All mooneye tests green — 439/439 rom×model combos (mts-20240926 bundle), CI-verified on linux/windows/macos.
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
- 533 baselined floor cases (per-suite below), all 218 suite tests green. The
  harness emits no total case count, so re-derive one before citing it.

### Per-suite breakdown (cases/baselined)

Baselined counts are the live entry counts in `tests/gbtr/baselines/*.txt` plus
each suite's inline `BASELINE` const — one entry is one rom×model case, so they
sum to the 533 above. The Cases column predates the current tree and is *not*
verified; re-count it before citing.

| Suite | Cases (unverified) | Baselined |
|---|---|---|
| acid | 4 | 1 |
| age | 49 | 33 |
| blargg | 82 | 1 |
| gambatte | 5330 | 427 |
| gbmicrotest | 483 | 7 |
| mealybug | 55 | 23 |
| mooneye2022 | 439 | 1 |
| same-suite | 72 | 3 |
| smallsuites | 30 | 0 |
| wilbertpol | 561 | 37 |

- Floor classes A–C and E–H with lift conditions are indexed in
  `tests/gbtr/baselines/gambatte.txt`; class D (dot-serial OAM scan) was lifted.

### Runtime

- Full gbtr run ≈230 s debug / ≈350 s release. Heavily machine-dependent — a slow
  box runs several times longer; treat these as a fast-workstation figure, not a
  budget.
- Dominated by gambatte_matrix's 5272 frame-rendered cases (dev/test profiles already build core at opt-level 2).

## Unit tests & ROM availability

- All subsystems implemented; 890 core unit tests (`cargo test -p slopgb-core --lib`).
- Missing test ROMs skip silently unless `SLOPGB_REQUIRE_ROMS=1` (set in CI) — run `test-roms/download.sh` first.

## The age ladders — decoded

An age ROM's exit registers say nothing: every failing row reports the same
`B=00 C=6B D=14 E=06 H=98 L=10`. But the suite's shared checker compares a
MEASURED buffer (`$C600+`) against an EXPECTED ROM table byte by byte, and at
its `cp b` both values are live — so `docs/sameboy-port/tools/age_decode.py`
dumps the whole ladder and names the failing rungs. The checker is library code
at `$136F` (`$1382` in the `ncm` builds); the tool finds it by pattern.

State of the chaseable age rows (SameBoy passes all of them), 2026-12-05;
rows that pass are lifted from the baseline. `age_decode.py` now runs 600
frames: at its old 100 the CGB ladders, whose double-speed half runs after
the single-speed one, never reached the checker and read "0 rungs".

```
speed-switch/spsw-mode0-cgbBCE.gb                    [Cgb] 120 rungs,  7 bad  #25:want0E/got0D #100:want83/got80 #102:want83/got80 #108:want83/got80 #110:want83/got80 #116:want83/got80 …
stat-interrupt/stat-int-dmgC-cgbBCE.gb               [Cgb]  80 rungs,  5 bad  #43:want82/got80 #47:want82/got80 #51:want82/got80 #55:want82/got80 #59:want82/got80
stat-mode-sprites/stat-mode-sprites-ds-cgbBCE.gb     [Cgb] 128 rungs, 48 bad  #21:wantFF/got00 #22:wantFF/got00 #23:wantFF/got00 #29:wantFF/got00 #30:wantFF/got00 #31:wantFF/got00 …
stat-mode-window/stat-mode-window-cgbBCE.gb          [Cgb] 128 rungs, 10 bad  #81:wantFF/got01 #82:wantFF/got05 #89:wantFF/got01 #90:wantFF/got05 #97:wantFF/got01 #98:wantFF/got05 …
stat-mode-window/stat-mode-window-dmgC.gb            [Dmg] 128 rungs,  2 bad  #120:wantFF/got02 #121:wantFF/got06
stat-mode-window/stat-mode-window-ds-cgbBCE.gb       [Cgb] 128 rungs,  3 bad  #120:wantFF/got02 #121:wantFF/got04 #122:wantFF/got06
stat-mode-window/stat-mode-window-ncmBCE.gb          [Cgb] 128 rungs, 10 bad  #81:wantFF/got01 #82:wantFF/got05 #89:wantFF/got01 #90:wantFF/got05 #97:wantFF/got01 #98:wantFF/got05 …
stat-mode/stat-mode-dmgC-cgbBC.gb                    [Dmg] 112 rungs,  3 bad  #9:wantFF/got00 #42:wantFF/got00 #73:wantFF/got00
stat-mode/stat-mode-ds-cgbBCE.gb                     [Cgb] 112 rungs, 15 bad  #2:wantFF/got00 #3:wantFF/got00 #11:wantFF/got00 #19:wantFF/got00 #20:wantFF/got00 #28:wantFF/got00 …
```

Lifted in this pass (every `vram-read`, `oam-read` and `oam-write` leg, and
both `stat-mode-sprites-dmgC-cgbBCE` legs): line 0 and the LCD-enable line
take the same render-end access release as every other line at both speeds,
CGB line 0 follows the line-start OAM lock and read window, the LCD-enable
OAM lock sits in the read frame, the DMG line-start OAM write glitches row 0,
and an OAM X 0 object's penalty ignores SCX&7 — see `ppu-timing.md` § "The
age OAM access cluster" and `ppu-render.md` (sprites, DMG OAM corruption bug).

What the rest measure (SameBoy access trace vs ours, access by access):

* `stat-mode-dmgC` [Dmg] and `stat-mode-ds` [Cgb] fail on the LCD-enable
  line's FF41 reads: `vis_exit_hd` arm 8 skips that line. Covering it passes
  both but trades `gambatte/enable_display/ly0_late_scx7_m3stat_scx1_1`
  [Cgb], whose LCD-enable-line SCX=7 write our CGB render does not catch
  (parked; `ppu-timing.md`).
* `stat-mode-window-cgbBCE`/`-ncmBCE`: WX 162-165 lines read mode 3 one
  M-cycle too long. The off-screen-window read frame in `vis_exit_hd` arm 1
  (`-2` single speed) differs from the on-screen one (`-4` for a carried
  read); unifying them fixes WX 162-165 but breaks WX 166, whose CGB render
  projection runs a dot short at SCX >= 1 (`proj` 261, 261, 262 at SCX 0, 1,
  2 against WX 162's 261, 262, 263, where SameBoy's flip is the same for
  both). WX 167 fails in all three window rows.
* `stat-int` [Cgb]: the double-speed odd-SCX legs. SameBoy dispatches the
  mode-0 IRQ for SCX 2k and 2k+1 at the same instant (one 2-dot DS M-cycle);
  ours lands those legs' reads one DS M-cycle apart (line 3 dot 2 / dot 0,
  alternating with SCX parity) — a double-speed CPU-vs-PPU phase difference
  after each LCD re-enable, not a STAT-read defect.
* `stat-mode-sprites-ds`: double-speed sprite lines read mode 3 where
  SameBoy reads 0 on most lines — the DS sprite mode-3 length, separate from
  the X 0 rule.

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

Two levers were swept on the wrong reading and came back negative, which is
worth knowing regardless: raising the `eager_access_released` constant (6 → 8,
6 → 10) scores 0/−9 (the `oam_access`/`vram_m3`/`vramw_m3end` `postread`/
`postwrite` rows pin it), and moving the DMG VRAM read lock from dot 80 to 76
scores 0/−11 (mooneye `lcdon_timing-GS`, gbmicrotest `poweron_vram_*` /
`vram_read_l1_a`, gambatte `preread`). Both edges are pinned two-sided; neither
is where these ladders fail.
