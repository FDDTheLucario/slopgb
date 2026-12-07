# slopgb-w65c816

Clean-room WDC 65C816 core, the SNES-side CPU the Super Game Boy runs. Generic
over a `Bus` trait so the same code runs natively against test vectors and as
the `w65c816.wasm` coprocessor plugin (wrapper crate `slopgb-w65c816-plugin`).
Depends on nothing.

## Clean-room rule

Never read an emulator's source. Implement from:
- TomHarte `ProcessorTests/65816` (SingleStepTests): per-opcode JSON vectors,
  the primary TDD oracle.
- Klaus `65C816_extended_opcodes_test` ROM, as an independent cross-check.
- The WDC W65C816S datasheet, Eyes & Lichty "Programming the 65816", the opcode
  matrix.

Cite the datasheet or vector source in a comment for any non-obvious behavior.

## State

- All 256 opcodes pass their full vector sets (10k cases each, emulation and
  native), cycle-exact: the `all_opcodes` sweep in `tests/vectors.rs`.
- The vectors show no decimal-mode cycle penalty on this core.
- Their MVN/MVP cases capture a cycle-capped partial move: the CPU yields via
  `step_bounded`, while `step` runs the move to completion.
- The Klaus cross-check is not wired: the canonical Klaus repo has no 65C816 build.
- The vectors (~2 GB) are gitignored; fetch them with
  `test-roms/download-65816-tests.sh`. Tests skip when they are absent, or fail
  under `SLOPGB_REQUIRE_65816_VECTORS` (separate from `SLOPGB_REQUIRE_ROMS`,
  which CI sets while fetching only the GB ROM bundles).

## Test

```sh
cargo test -p slopgb-w65c816                                     # unit + group vectors
cargo test -p slopgb-w65c816 --release -- --ignored all_opcodes  # full 256 sweep
```
