# slopgb

Cycle-accurate GB/GBC emulator (Cargo workspace). `crates/slopgb-core` is the
emulator, `crates/slopgb` the BGB-style frontend; every crate with its own
rules has a `CLAUDE.md`. Core accuracy is authoritative and the UI only reads it.

## Verify

```sh
git config core.hooksPath .githooks          # once per clone: fmt + clippy -D warnings (host, and wasm32 for the guest SDK)
test-roms/download.sh                        # once: the pinned ROM bundles
cargo test -p slopgb-core --lib <module>     # core unit tests
cargo test -p slopgb-core --test mooneye     # mooneye matrix
cargo test -p slopgb-core --test gbtr        # game-boy-test-roms battery + golden_fingerprint (~4 min)
cargo test -p slopgb --bins                  # frontend
cargo test -p slopgb-core --test doc_symbols # every code name / path the docs cite exists (allowlist: tests/doc_symbols.allow)
cargo run -p slopgb-core --example run_mooneye -- <rom> [model]   # one ROM
cargo run --release -- [game.gb]             # play
```

- Missing ROMs skip; `SLOPGB_REQUIRE_ROMS=1` makes them fail.
- Give each parallel cargo run its own `CARGO_TARGET_DIR=target/<name>`. Never
  `pkill` a build that shares one: it corrupts the target and fakes failures.
- The toolchain is pinned in `rust-toolchain.toml`, and the workspace
  `rust-version` (MSRV) tracks it; bump both together and fix the new lints in
  the same PR. `slopfp`, `slopgb-plugin-api` and the plugin fixtures keep their
  own lower `rust-version`: they are built outside this workspace too.

## The golden-safe law

Every UI path stays byte-identical to the gbtr golden (`golden_fingerprint`):

| Kind of core change | Allowed as |
|---|---|
| Debugger / viewer introspection | read-only `&self` (`slopgb_core::debug`, `GameBoy` accessors) that never advances a cycle |
| A hook that mutates (watchpoints, exception mask, profiler, CDL, link, channel mute, boot ROM, Game Genie) | gated off by default, with a unit test per gate |
| A user action (`debug_set_reg`, `debug_write`, load-state) | only on that action, never on the frame loop |

Power-on RAM is a setting: `GameBoy::new` applies `RamInit::default()`, while
the golden and every suite harness pin `RamInit::PowerOn(PINNED_RAM_SEED)`
(`tests/common/mod.rs`), so no default or user setting moves them. Armed hooks
are pinned by `armed_debug_hooks_do_not_perturb_emulation` and
`cdl_logging_does_not_perturb_emulation`.

## Rules

- TDD: failing test first. Every obscure hardware behavior gets a unit test.
- Never special-case a test ROM; emulate the hardware and cite the source inline.
- No row-fitted laws. A timing rule is a mechanism derived from hardware
  evidence (captures, test-ROM sources, Pan Docs, gbctr), not a predicate or
  offset that happens to match the failing rows. SameBoy and gambatte source
  are a cross-check: never port new behaviour from them. The subsystems that
  are ports (`docs/ARCHITECTURE.md` §Provenance) get replaced by derived
  mechanisms over time, never extended. A row with no derivable mechanism
  stays baselined, with the reason documented.
- No `unsafe` (workspace `forbid`). Seven crates set `unsafe_code = "deny"`
  instead: `slopgb-plugin-api` and the five `slopgb-*-plugin` wasm wrappers,
  for the guest SDK's two wasm linkage markers and no `unsafe` blocks
  (`crates/slopgb-plugin-api/CLAUDE.md`), and `crates/slopcam`, whose camera
  FFI holds the only `unsafe` blocks (`crates/slopcam/CLAUDE.md`).
- No new deps in core; `wasmi` lives only in `crates/slopgb-plugin-host`;
  frontend deps are listed in `crates/slopgb/CLAUDE.md`. A new dep's subtree
  must be GPL-2.0 compatible (the project is GPL-2.0-only: no Apache-2.0-only
  crates). `winit`, `cpal` and part of `winit`'s subtree are Apache-2.0-only:
  pre-existing exceptions pending a licence decision
  (`THIRD_PARTY_LICENSES.md`).
- File caps: `.rs` under 1000 lines; test-only files (`tests/`, `*_tests.rs`,
  `*_tests/`) under 2000 (`tests/source_size.rs`). Split at 800 / 1600, when the
  pre-commit hook notes it: `foo.rs` + `foo/` with a second `impl` via
  `use super::*` (struct, fields and consts stay in the parent), and inline tests
  in a `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;` sibling.
- Functions under 100 lines (clippy `too_many_lines`, denied). Split new code; a
  new `#[expect(clippy::too_many_lines, reason = ...)]` needs a real reason (an
  opcode dispatch match, a field-by-field table).
- Comments say what the current code does and why the hardware behaves so, with
  the pinning ROM and citation. Process narrative (codenames, sweep stories,
  unverified "dead/inert" claims) goes in the commit or `docs/`. When you touch a
  comment, grep every symbol it names, and probe any "byte-identical if removed"
  claim against `golden_fingerprint`.
- State goes in docs, not here: core subsystems in `docs/hardware-state/`,
  frontend areas in `docs/ui-state/`, one file each. Read the matching file
  before touching that area and update it with the change.
- Each iteration: run `/rust-diff-review` on its diff and fix every finding first.
- Commit and push often. Every commit is SSH-signed by committer
  `richard@richardmoch.xyz`: `export SSH_AUTH_SOCK=/run/user/1000/ssh-agent.socket`
  in the same command, `git commit -S`, then check `git log -1 --format=%G?`
  prints `G`. A signing error naming `ssh_askpass` means the agent is down: ask
  the user to start it.

## Where the detail lives

| Read | Before |
|---|---|
| `docs/ARCHITECTURE.md` | touching core: timing contract, memory map, module ownership, harness protocols |
| `docs/hardware-state/README.md` | a core subsystem (test counts: `test-status.md`) |
| `docs/ui-state/README.md` | a frontend area |
| `docs/bgb-reference/README.md` | any bgb-clone UI: copy the real captures, never bgb from memory |
| `docs/ui-state/headless.md` (built state), `docs/headless-plan.md` (decision record) | `--headless` / `slopscript` |
| `docs/msu1-plugin-plan.md` | the MSU-1 plugin |
| `docs/game-accuracy-targets.md` | commercial-game checks: titles, hashes, known quirks |
| `crates/slopgb-plugin-host/CLAUDE.md` | anything plugin-shaped (three loaders, one per capability) |
