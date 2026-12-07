# slopgb (frontend)

The BGB-style player and debugger. Per-area state lives in
`docs/ui-state/<area>.md`; the module map is `docs/ui-state/frontend-layout.md`.

## Rules

- External deps stay `winit`, `softbuffer`, `cpal`, `gilrs` and `linuxvideo`.
  Live USB-camera input to the Game Boy Camera (user-approved, behind the
  default-on `webcam` feature; `docs/ui-state/camera.md`) is `linuxvideo` on
  Linux and the in-tree `slopcam` on Windows and macOS, whose OS bindings and
  FFI `unsafe` stay inside that crate (`crates/slopcam/CLAUDE.md`); this crate
  keeps `forbid(unsafe_code)`. A new dep needs the user's approval, and its
  whole subtree must be GPL-2.0 compatible: MIT, BSD, ISC, zlib, 0BSD, or
  dual-licensed with one of those; no Apache-2.0-only crates. `winit` and
  `cpal` themselves, and part of `winit`'s subtree, are Apache-2.0-only:
  pre-existing exceptions pending a licence decision
  (`THIRD_PARTY_LICENSES.md`), not precedent.
- Opt-in only: with `--mcp-port` and `--plugins` off, the run loop is
  byte-identical to the golden.
- Plugin CLI flags (`--msu1`, `--sf2`) come from plugin manifests, not `cli.rs`:
  `app_boot::build_registry` collects them (two plugins claiming one role exits
  2) and `Session::set_plugin_flags` passes them to the coprocessor as opaque
  name/value pairs. Add a flag by editing the plugin's manifest.
- `--plugins <dir>` feeds both the tier-1 pump and the SGB coprocessor, which
  loads `spc700.wasm` + `w65c816.wasm` (plus optional `snes-ppu.wasm`,
  `msu1.wasm`) from it. A per-plugin toggle applies at the next reset or ROM
  load. `sf2.wasm` is driven by `session_sf2.rs` on a `--sf2` cache miss.
- Never invent bgb's UI; copy the captures in `docs/bgb-reference/`.

## Test / run

```sh
cargo test -p slopgb --bins
cargo run --release -- [game.gb]     # no ROM = blank LCD
```
