# slopgb-plugin-host

Loads slopgb wasm plugins and drives them against a live `GameBoy`. The only
crate that depends on `wasmi` (all three tiers run on its interpreter), so core
stays dep-free. Guest SDK: `slopgb-plugin-api`. Human guide:
`docs/ui-state/plugin-api.md`.

## The loaders (one per capability, all peers)

| Type | Tier | Driven by |
|---|---|---|
| `PluginHost` | 1 `INTROSPECTION` | `pump(&GameBoy)` once per rendered frame, each plugin's `on_frame` over a fresh `Snapshot` |
| `LoadedTool` | 2 tool (MCP) | `call(idx, args, &mut dyn ToolContext)` on demand; the store borrows the frontend's context for one call |
| `LoadedCoprocessor` | 3 `SUBSYSTEM` | `reset` / `run_until` / `port_*`, host-clocked; never snapshots the Game Boy |

- A `SUBSYSTEM` plugin (SPC700, 65C816, SNES-PPU, MSU-1, SF2, any future chip)
  is a first-class plugin. `PluginHost` skips it because it is the wrong loader,
  not because it is invalid.
- Every loader checks `ABI_VERSION`, then rejects a plugin asking for more
  capability than its tier serves; `host_set_breakpoint` no-ops unless the
  module declared `MUTATE`.
- Coprocessors bind by filename: the SGB coprocessor loads `spc700.wasm`,
  `w65c816.wasm` and the optional `snes-ppu.wasm` / `msu1.wasm`, the frontend
  `sf2.wasm`. The roles a `Manifest` declares (`audio-coprocessor`,
  `snes-cpu`, `snes-video`, `streaming-audio`, `sample-import`) only feed
  `PluginRegistry`, which collects each unit's flags and menu rows; two units
  claiming one role is a hard `RegistryError::DuplicateRole`. Nothing looks a
  unit up by role yet (`unit_for_role` serves only that duplicate check).
- Guest memory crosses only through wasmi's bounds-checked `Memory::read`/`write`.

## Test

```sh
cargo test -p slopgb-plugin-host   # wat-driven units + fixture round-trips
```

The round-trips build `tests/fixtures/*` (standalone wasm32 crates) and the real
`slopgb-*-plugin` crates for `wasm32-unknown-unknown`; they skip if that target
is not installed.

## Rules

- Keep `wasmi` here; never add it to core or the frontend.
- `LoadedCoprocessor` stays generic over the coprocessor ABI: never special-case,
  hardcode or reject a `SUBSYSTEM` plugin by which chip it is. A new subsystem is
  a new caller, not a host change.
- A new capability is a new loader plus a fixture round-trip proving it end to end.
- Loading is opt-in: with no plugins loaded the pump is a no-op, so the golden
  stays byte-identical.
