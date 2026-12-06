# slopgb

Cycle-accurate GB/GBC emulator. Workspace: `crates/slopgb-core` (emulator, no
external deps, no unsafe — its one in-tree path dep, `slopgb-snes-apu`, is imported
for the shared save-state `Reader`/`Writer` only, no chip code)
+ `crates/slopgb` (frontend: winit/softbuffer/cpal + gilrs for game
controllers, a BGB-style debugger UI) + `crates/slopgb-plugin-api` (guest SDK for
Rust→wasm plugins) + `crates/slopgb-plugin-host` (the wasmi runtime — the one place
`wasmi` is a dep, isolated so core stays zero-dep and the frontend keeps its lean
dep set). Support crates: `slopfp` (dep-free file-picker state machine),
`slopgb-sgb-coprocessor` (the SNES-side SGB machine the frontend drives),
`slopgb-sf2` (dep-free SF2/BRR codec for the N-SPC sample bank), `slopscript`
(dep-free scripting language behind `--headless`), the
clean-room chip cores `slopgb-snes-apu` (SPC700 + S-DSP) / `slopgb-w65c816` /
`slopgb-snes-ppu` + their wasm wrappers
`slopgb-{spc700,w65c816,snes-ppu,msu1,sf2}-plugin` (built by
`cargo xtask stage-plugins <dir>`).

**Plugins have three peer capability tiers, one loader each** (see
[`crates/slopgb-plugin-host/CLAUDE.md`](crates/slopgb-plugin-host/CLAUDE.md)):
tier-1 `INTROSPECTION` (`PluginHost` per-frame pump, `--plugins`), tier-2 tool
(`LoadedTool`, MCP), tier-3 `SUBSYSTEM` (`LoadedCoprocessor`): the SGB
coprocessor auto-loads `spc700.wasm` + `w65c816.wasm` (and optionally
`snes-ppu.wasm` + `msu1.wasm`)
from the `--plugins` dir on SGB models; `--msu1` only points the MSU-1 plugin at its
`.pcm` pack. **Subsystem plugins (SPC700 / 65C816
/ MSU-1 / SF2 — `slopgb-*-plugin`, built by `cargo xtask stage-plugins <dir>`) are
first-class**: the host supports every valid subsystem type via the generic
coprocessor ABI. `sf2.wasm` (crate `slopgb-sf2-plugin`) is driven directly by the
FRONTEND on a `--sf2` cache miss, not auto-loaded by the SGB coprocessor. They
load through their own seam — the tier-1 `--plugins`
*scanner* skips them (a loader mismatch, not an invalid plugin), even though the
SGB coprocessor reads its plugins from that same directory.

**Read [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) before touching core** — timing
contract (tick-then-access M-cycles), memory map, module ownership, mooneye +
game-boy-test-roms harness protocols.

This tree integrates two lines: the **SameBoy cycle-exact timing port** (the
accuracy-critical core) and the **BGB-style debugger frontend** (viewers,
savestate, link, right-click menus). Core accuracy is authoritative; the UI
hooks are read-only introspection layered on top.

## The golden-safe law (the one invariant)

Every core change made *for the UI* is read-only `&self` debug introspection
(`slopgb_core::debug` + a few `GameBoy` accessors) that never advances a cycle or
mutates state; every mutating hook is gated off by default — watchpoints, the
exception mask, the profiler, CDL, link, channel mute, the opt-in boot ROM, and
Game Genie patches (all default-empty/off, verified per gate in a unit test). A
third class — explicit user-initiated mutations (`debug_set_reg`, `debug_write`,
load-state) — changes state only on a direct user action, never on the passive
frame loop. Power-on RAM is a setting, not a gate: `GameBoy::new` applies the
hardware-faithful `RamInit::default()` and a frontend may pick another, so the
golden and every suite harness pin their own explicit
`RamInit::PowerOn(PINNED_RAM_SEED)` (`tests/common/mod.rs`) — no default change or
user setting moves them (`golden_machine_applies_the_pinned_power_on_ram`,
`golden_fingerprint_is_independent_of_prior_ram_init`). So every UI path stays
**byte-identical** to the golden.
Verify any core touch with `cargo test -p slopgb-core --test gbtr`
(`golden_fingerprint`) + the mooneye matrix; the armed-hook half is pinned by
`armed_debug_hooks_do_not_perturb_emulation` + `cdl_logging_does_not_perturb_emulation`.

The SameBoy port is complete: the eager cycle-exact clock is the **only** clock (the
dual-clock fork scaffolding was deleted). The golden/baselines are the eager reference,
**NOT** byte-identical to the pre-port core. Never `pkill` a build sharing a
`CARGO_TARGET_DIR` (corrupts the target → false failures).

## Where the detail lives

This file is a lean index; implementation-state narratives live in dedicated dirs — **read the matching file before touching that area, and write changes there, not here** (see Rules).

| Dir / file | Holds |
|---|---|
| [`docs/hardware-state/`](docs/hardware-state/README.md) | **core** per-subsystem state, quirks, parked/disproven approaches (one file per subsystem) |
| [`docs/ui-state/`](docs/ui-state/README.md) | **frontend / bgb-UI** per-area state (menus, debugger, options, viewers, save-states + link, startup + boot, layout) |
| [`docs/bgb-reference/`](docs/bgb-reference/README.md) | real bgb screenshots + capture rig — **never invent bgb's UI, capture it** |
| [`docs/msu1-plugin-plan.md`](docs/msu1-plugin-plan.md) | MSU-1 streaming-audio coprocessor plugin (`msu1.wasm` from the plugins dir), driven the real-hardware way — SNES `$2000-$2007` via the game's DATA_SND-uploaded resident 65C816 handler (the SGB bridge); `--msu1` selects the `.pcm` pack dir (defaults to the ROM dir), requires an SGB model + the resident-handler/polled-mailbox pattern |
| [`docs/headless-plan.md`](docs/headless-plan.md) | **Decision record** for `--headless <script.slp>` + `slopscript` (built — see [`docs/ui-state/headless.md`](docs/ui-state/headless.md) for the built state): why a new dep-free language over wasm plugins / embedded Lua / a declarative timeline (`## Rejected`), and the language's deliberate ceiling (no maps/closures/modules) |
| [`docs/ui-state/headless.md`](docs/ui-state/headless.md) | **frontend** `--headless` + `slopscript` built state: CLI surface, exit codes, the `gb:`/global builtin table, `within` budget semantics, golden-safe position, known limitations |
| [`docs/game-accuracy-targets.md`](docs/game-accuracy-targets.md) | per-game accuracy targets + ROM checksums/hashes for the commercial titles used as real-world checks |
| `crates/slopgb-core/tests/gbtr/baselines/gambatte.txt` header | floor-class index (A–C, E–H + lift conditions; class D was lifted) — read before touching baselined behavior |

When a **hardware** question comes up, consult in order:

| Source | For |
|---|---|
| `docs/hardware-state/` | this emulator's per-subsystem state + quirks |
| gbctr (Gekkio, Complete Technical Reference) | CPU/MBC timing, micro-ops |
| Pan Docs | everything else |
| `test-roms-src/<failing test>.s` asm | what a failing mooneye test actually checks |
| `<suite>/game-boy-test-roms-howto.md` (in the collection) | each gbtr suite's pass protocol + verified devices |
| SameBoy / mooneye-gb / gambatte source | undocumented corners, tie-breaks |

## Rules

- TDD: failing test first. Every obscure hardware behavior gets a unit test.
- Never special-case test ROMs (mooneye or the game-boy-test-roms battery) — emulate
  the documented hardware behavior and cite the source in a comment when obscure.
- Before touching any baselined behavior, read the floor-class index header in
  `crates/slopgb-core/tests/gbtr/baselines/gambatte.txt`: every baselined cluster is an
  A/B-swept trade — one-sided "fixes" regress the now-green siblings.
- No new deps in core (std only); no unsafe anywhere (`forbid(unsafe_code)`); clippy
  `-D warnings` clean. The external runtime dep (`wasmi`, the sole wasm engine —
  all three plugin tiers run on the interpreter; the coprocessor path holds
  >=66fps on the pilot post-optimization) is quarantined in
  `crates/slopgb-plugin-host`; the guest SDK uses
  `deny(unsafe_code)` + a scoped `allow` for two wasm linkage markers only (no
  `unsafe` blocks).
- No god files: keep every `.rs` **under 1000 lines**; test-only files (a crate's
  `tests/`, `*_tests.rs`, `*_tests/`) under 2000 (`tests/source_size.rs` enforces
  both). The pre-commit hook notes a staged file past 80% of its cap (800 / 1600):
  split then, cohesively, not when the cap forces it. Split a growing file into
  cohesive submodules (`foo.rs` + `foo/`, each a second `impl` block via
  `use super::*`; struct/fields/consts stay in the parent) and externalize inline
  tests to a `#[cfg(test)] #[path = "X_tests.rs"] mod tests;` sibling (split further
  into nested `#[path]` category modules if it too passes 2000).
- Functions stay under clippy's 100-line `too_many_lines` ceiling (workspace lint,
  denied by the gate). The long functions that predate it carry
  `#[expect(clippy::too_many_lines, reason = ...)]`, which fails the build once the
  function shrinks; new code splits instead, and a new `#[expect]` needs a real
  reason (an opcode/register dispatch match, a field-by-field table).
- **Document state in the dedicated dirs, not here.** When you build or change a
  subsystem, write its state/quirks to the matching `docs/hardware-state/` (core) or
  `docs/ui-state/` (frontend) file — one file per subsystem/area. Keep CLAUDE.md a
  lean index: durable rules, commands, and pointers only.
- **No jargon comments; keep comments fresh.** A comment explains what the *current*
  code does + *why* the hardware behaves so — never process narrative (no fork/session
  codenames, A/B-sweep stories, or unverified "inert/dead/never-called" claims).
  Narrative belongs in the commit or `docs/`; keep the pinning ROM + hardware citation
  inline. **When you touch a comment, re-verify it**: every named symbol must exist
  (grep it); a "byte-identical if removed" claim must be *probed* (force the value
  off, run `golden_fingerprint` — if golden changes it's LIVE, the claim is false). A
  stale/false core comment is a regression trap, not a nit.
- Commit + push frequently. **Every commit MUST be SSH-signed** (`gpg.format=ssh`,
  key = `~/.ssh/id_ed25519.pub` in `user.signingkey`, committer
  `richard@richardmoch.xyz`, `gpg.ssh.allowedSignersFile` set so `%G?` can verify;
  commit `-S` and check `%G?`=G). `export SSH_AUTH_SOCK=/run/user/1000/ssh-agent.socket`
  before committing (env does not persist across tool calls); signing that fails with
  `ssh_askpass` means the agent is down — ask the user to start it in-session.
- Each iteration: run `/rust-diff-review` on that iteration's diff, fix every finding
  before the next iteration.
- **Enable the pre-commit gate once per clone: `git config core.hooksPath .githooks`.**
  It runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -D
  warnings`, then `cargo clippy -p slopgb-plugin-api --target wasm32-unknown-unknown
  -D warnings` (the guest SDK ships to wasm, which the host-target run doesn't
  cross-compile) on the pinned toolchain (`rust-toolchain.toml`, 1.97.0), and blocks
  the commit if any fails. Bump the pin + fix new lints in the same PR.
- Keep this file updated (and `/clean-docs`-clean) as the project evolves.

## Commands

```sh
test-roms/download.sh                                  # fetch both pinned ROM bundles (once)
cargo test -p slopgb-core --lib <module>               # core unit tests
cargo test -p slopgb --bins                            # frontend (binary crate) tests
cargo test -p slopgb-core --test mooneye               # full mooneye matrix
cargo test -p slopgb-core --test gbtr                  # game-boy-test-roms battery (~4 min)
cargo run -p slopgb-core --example run_mooneye -- <rom> [model]   # single ROM debug
cargo run --release -- [game.gb]                       # play (no ROM = blank LCD; load via menu/drag-drop)
```

Parallel cargo runs: set `CARGO_TARGET_DIR=target/<name>` to dodge lock contention.

## Mooneye protocol

Test ends on `LD B,B` (`GameBoy::debug_breakpoint_hit`). Pass ⇔ B,C,D,E,H,L =
3,5,8,13,21,34. Model from filename suffix (see ARCHITECTURE.md §Mooneye). Timeout 120
emulated s.

## State

Baseline (all green, on `main`): mooneye **559/559** (rom×model), gbtr v7.0
**226/226** suite tests green with **59** baselined floor cases (every entry in
`tests/gbtr/baselines/*.txt` plus the in-source `BASELINE` arrays), core lib +
frontend green, clippy clean. The hardware-derived line clock
(`LineClock::Derived`, [`docs/hardware-state/line-start-timeline.md`](docs/hardware-state/line-start-timeline.md))
is the default; `SLOPGB_LINE_CLOCK=legacy` runs the harnesses on the old one. Missing ROMs skip unless `SLOPGB_REQUIRE_ROMS=1` (run
`test-roms/download.sh` first). Per-area detail:
[`docs/ui-state/`](docs/ui-state/README.md) + [`docs/hardware-state/`](docs/hardware-state/README.md).

**Core emulates no SNES chip.** Every SNES-side capability arrives as a plugin: with
no `spc700.wasm` + `w65c816.wasm` (or either disabled in Options→Plugins) the
coprocessor slot stays empty and an SGB machine plays no SGB music. The GB APU, the
SGB border, palettes and the ATTR/PAL packet handling are core PPU/APU HLE and are
unaffected. Save states carry the SNES tail only when a coprocessor is installed
(`STATE_VERSION` 31; older states are rejected outright, there is no migration).
UI theming (contemporary Light default / Dark / Classic + custom-theme API; colour-only,
`T` toggles Light↔Dark): [`docs/ui-state/theming.md`](docs/ui-state/theming.md).
Known residuals (all SameBoy-FAIL/floored, NOT regressions): DS mid-dot render floor,
halt-wake/HDMA levers. The FF41 read-law arm table
(`ppu/stat_irq/read_laws{,_exit}.rs`) is a compensating layer being retired arm
by arm: the window-Y group is gone, replaced by SameBoy's `wy_check` in the
render ([`docs/hardware-state/ppu-window-wy.md`](docs/hardware-state/ppu-window-wy.md)).

