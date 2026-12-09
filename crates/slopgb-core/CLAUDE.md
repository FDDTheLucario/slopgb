# slopgb-core

The emulator. Std only: its one path dep, `slopgb-snes-apu`, supplies the shared
save-state `Reader`/`Writer`/`StateError`, no chip code. Read
`docs/ARCHITECTURE.md` before touching timing (tick-then-access M-cycles).

## Pitfalls

- Every FF41 read, CPU and debugger, is `Ppu::derived_stat` (the derived
  timeline, `docs/hardware-state/line-start-timeline.md`). A row it gets
  wrong is a render-length or timeline fault: derive the mechanism, never a
  read-side arm. Compare censuses from default-profile builds: `--release`
  hides overflow panics.
- No gbtr row is baselined, and the ratchet still applies: it fails a run
  that fails an unlisted row or passes a listed one, so a new failure is a
  regression to fix. The former floor's classes and refuted approaches are
  archived in `docs/hardware-state/floor-history.md`; read the matching part
  before re-trying an old lever.
- No SNES chip lives here. SGB border, palettes and ATTR/PAL packets
  (`ppu/sgb/`) are core HLE; everything SNES-side comes through the
  `sgb::AudioCoprocessor` slot, which starts `None` and only
  `set_audio_coprocessor` (SGB/SGB2) fills.
- Save states: every older version must keep loading. When the stream
  changes, bump `STATE_VERSION` (`lib.rs`), append the new field and read it
  behind `if r.version() >= N` (absent, it keeps a fresh machine's value);
  skip a dropped field for the versions that have it; convert a re-meant one
  only when exact, else drop it. Add a line to the version table in
  `docs/ui-state/save-states-and-link.md` and the retired version's fixture
  (`tests/savestate_fixtures/regen.sh`).

## Hardware questions

Consult in order:

| Source | For |
|---|---|
| `docs/hardware-state/<subsystem>.md` | this emulator's state, quirks, refuted approaches |
| gbctr (Gekkio) | CPU / MBC timing, micro-ops |
| Pan Docs | everything else |
| The test's asm: mooneye in `test-roms-src/`; gambatte, age, mealybug, gbmicrotest and SameSuite clones in `~/.cache/slopgb-test-rom-src/` (`docs/hardware-state/hardware-pass-plan.md` §Test ROM sources) | what a failing test checks |
| `<suite>/game-boy-test-roms-howto.md` in the ROM bundle | each gbtr suite's pass protocol and verified devices |
| Another emulator's source | never read or ported; run it only as a black box |

## Test

```sh
cargo test -p slopgb-core --lib <module>
cargo test -p slopgb-core --test mooneye     # 559/559
cargo test -p slopgb-core --test gbtr        # 229/229 green, 0 baselined, ~4 min
SLOPGB_GBTR_CENSUS=<out.tsv> cargo test -p slopgb-core --test gbtr   # per-case verdicts, for A/B diffs
SLOPGB_GOLDEN=capture cargo test -p slopgb-core --test gbtr golden_fingerprint   # recapture; explain every changed line
cargo run -p slopgb-core --example run_mooneye -- <rom> [model]
```

`SLOPGB_RAM_SEED=<n>` re-runs the harnesses at another power-on seed
(`docs/hardware-state/power-on-ram.md` §Seed sweep).
