# slopgb-plugin-api

Guest SDK for slopgb plugins: Rust compiled to `wasm32-unknown-unknown` and
loaded by `slopgb-plugin-host`. A plugin implements one capability trait and
invokes its macro. Human guide: `docs/ui-state/plugin-api.md`.

## The unsafe rule

This crate sets `unsafe_code = "deny"` in its own `Cargo.toml` instead of the
workspace `forbid`, because a wasm guest needs two linkage markers `forbid`
rejects: the `unsafe extern` import block (`abi.rs`) and the
`#[unsafe(no_mangle)]` exports (the macros). Both are scope-`allow`ed and are the
whole unsafe surface: no `unsafe` blocks, raw pointers or `from_raw_parts`.
Host-to-guest bulk data goes through a guest-owned scratch buffer read by safe
indexing; guest-to-host through the guest's own `as_ptr`/`len`.

## Capabilities

| Trait | Macro | Shape |
|---|---|---|
| `Plugin` | `slopgb_plugin!` | tier 1: per-frame read-only `on_frame(&GameBoyView)` |
| `ToolPlugin` | `slopgb_tools!` (many) / `slopgb_tool_plugin!` (one) | tier 2: on-demand `call(args, &view) -> ToolResult`, each tool with `name`/`description`/`input_schema` for MCP `tools/list` |
| `Coprocessor` | `slopgb_coprocessor_plugin!` | tier 3: host-driven `reset`/`run_until`/comm ports, plus a `MANIFEST` of role(s), contributed flags and menu rows |

`GameBoyView`'s debug helpers (`read_banked`, `cdl_flag`, `set_breakpoint`, the
bulk-result calls) need the tool host, not the per-frame host. `abi.rs` is
cfg-split (real wasm imports vs off-wasm `unreachable!` stubs) so the crate
builds for both targets.

## Build / test

```sh
cargo build  -p slopgb-plugin-api --target wasm32-unknown-unknown
cargo clippy -p slopgb-plugin-api --target wasm32-unknown-unknown -- -D warnings
cargo test   -p slopgb-plugin-api                                   # host: units + doctest
```

## Rules

- Never add an `unsafe` block or `from_raw_parts`; extend the scalar / own-pointer
  ABI instead.
- Any import or export shape change bumps `ABI_VERSION` (the host rejects a
  mismatch at load).
- Terse rustdoc on every public item; narrative goes in `docs/ui-state/plugin-api.md`.
