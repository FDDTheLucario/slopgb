# slopcam

Minimal live camera capture for the Game Boy Camera's USB-camera source on
Windows and macOS: `list()`, `Camera::open(id or name)`, `Camera::frame()` →
8-bit luma. Linux capture stays on `linuxvideo` in the frontend; here Linux
(and every other OS) builds a stub that lists nothing. Built state, licence
audit and UI: `docs/ui-state/camera.md`.

## The unsafe rule

The workspace forbids `unsafe`; the user approved this crate as the one place
that may call the OS camera APIs, which are only reachable through FFI. So:

- `Cargo.toml` sets `unsafe_code = "deny"` (not `[lints] workspace = true`) and
  `lib.rs` repeats `#![deny(unsafe_code)]`. Only the backend modules are
  scope-`allow`ed: `mf.rs` (Windows) and `avf.rs` (macOS). `lib.rs` and its
  tests stay safe, and so does the public API.
- Every `unsafe` block carries a `// SAFETY:` comment stating the invariant it
  relies on (`clippy::undocumented_unsafe_blocks` is denied).
- The frontend keeps `forbid(unsafe_code)`; it only calls the safe API.

## Rules

- Dependencies stay `windows` (pinned to the version cpal and gilrs already
  use) and the `objc2` family with default features off; each must be MIT,
  or dual/triple-licensed with MIT or Zlib. No build scripts, no `cc`, no
  bindgen: the Linux machine checks both backends by cross-target `cargo
  check`/`clippy`.
- `mf.rs` resolves the Media Foundation DLLs at run time from System32, never
  by import, so the program still starts on Windows without them.

## Check / test

```sh
cargo test -p slopcam                                   # platform-independent units
cargo clippy -p slopcam --all-targets --target x86_64-pc-windows-gnu -- -D warnings
cargo clippy -p slopcam --all-targets --target aarch64-apple-darwin -- -D warnings
cargo run -p slopcam --example grab [-- "<camera id or name>"]   # on real hardware
```
