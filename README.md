# slopgb

[![CI](https://github.com/FDDTheLucario/slopgb/actions/workflows/ci.yml/badge.svg)](https://github.com/FDDTheLucario/slopgb/actions/workflows/ci.yml)

A Game Boy and Game Boy Color emulator in Rust, written to be cycle-accurate.

| Pokémon Crystal (CGB) | Space Invaders (Super Game Boy) |
|---|---|
| ![Pokémon Crystal running in slopgb](docs/screenshots/crystal-cgb.png) | ![Space Invaders in SGB mode with border](docs/screenshots/space-invaders-sgb.png) |

## What it emulates

Models: DMG (the early CPU 0 and the later revisions), MGB, SGB, SGB2, CGB
(CPU CGB C and CGB E) and the AGB in CGB mode.

Cartridges: no mapper, MBC1, MBC2, MBC3 with its clock, MBC5, MBC6, MBC7,
MMM01, HuC1, HuC3, TAMA5 and the Game Boy Camera. Battery saves are written
next to the ROM.

Super Game Boy: the border, palettes and command packets are handled in the
core. The SNES side (the SPC700 and S-DSP for music, the 65C816, and the SNES
PPU for the few games that take the SNES over) runs as wasm plugins. Without
the plugins an SGB game still shows its border and colours but plays no SGB
music.

## Accuracy

Measured on the current tree:

- [game-boy-test-roms](https://github.com/c-sp/game-boy-test-roms) v7.0
  (blargg, gambatte, mealybug-tearoom, SameSuite, AGE, gbmicrotest, the acid
  tests and others), run on every model each ROM applies to: 7,199 of 7,199
  ROM and model cases pass. A few ROMs in the bundle are not run because they
  are defective or their reference picture is not a hardware capture; each
  suite's harness lists them with the reason.
- [mooneye-test-suite](https://github.com/Gekkio/mooneye-test-suite): 559 of
  559 cases pass.

No test ROM is special-cased. Timing rules come from hardware evidence: Pan
Docs, gbctr, the DMG die schematic, test-ROM sources and hardware captures.

Earlier versions ported some subsystems from SameBoy and gambatte. All of them
have been re-derived in a clean room since, and no code from another emulator
remains. How each one was done, and what each still leaves open, is in
[`docs/rederivation/`](docs/rederivation/).

## Frontend

The desktop frontend (`crates/slopgb`) uses winit, softbuffer, cpal and gilrs.
Its debugger, VRAM and I/O viewers and menus follow bgb's layout. It also has:

- save states (states saved by any earlier version still load) and rewind
- link cable over TCP using bgb's protocol, so it can link with bgb
- a virtual Game Boy Printer that writes each print as a PNG (`--printer`)
- Game Boy Camera input from a still image, a test pattern or a USB camera
  (Linux, Windows and macOS)
- automatic CGB colouring of DMG games, the way the CGB boot ROM does it
  (`--cgb-palette` picks a palette by hand)
- headless scripted runs (`--headless script.slp`)
- an optional MCP server that exposes the debugger to an LLM agent
  (`--mcp-port`)
- wasm plugins for introspection, extra MCP tools and coprocessors, including
  MSU-1 audio (`--msu1`) and SoundFont instrument replacement for SGB music
  (`--sf2`)

The core (`crates/slopgb-core`) has no dependencies outside `std`, no `unsafe`,
and is deterministic.

## Building

Rust 1.97 or newer (pinned in `rust-toolchain.toml`), via
[rustup](https://rustup.rs).

The core builds anywhere. On Linux the frontend needs the usual desktop
libraries:

| Distro | Install |
|---|---|
| Arch | `sudo pacman -S base-devel alsa-lib libxkbcommon` (Wayland: `wayland`; X11: `libxcb libx11`) |
| Debian/Ubuntu | `sudo apt install build-essential pkg-config libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev libxcb1-dev` |
| Fedora | `sudo dnf install @development-tools alsa-lib-devel systemd-devel libxkbcommon-devel wayland-devel libxcb-devel` |

macOS and Windows need only the Rust toolchain.

```sh
cargo build --release              # everything; the binary is target/release/slopgb
cargo build -p slopgb-core         # the core alone
cargo xtask stage-plugins plugins  # build the wasm plugins into plugins/
```

## Running

```sh
cargo run --release -- game.gb
cargo run --release -- --plugins plugins game.gb   # with the SGB plugins
```

Started without a ROM it shows a blank screen; load one by dropping it on the
window or from the menu. A boot ROM is optional (`--boot dmg_boot.bin` or the
`SLOPGB_BOOT` variable); none is bundled. `--help` lists the other options,
such as `--model`, `--scale`, `--mute` and `--ram-init`.

## Tests

```sh
test-roms/download.sh          # fetch the pinned test-ROM bundles once
cargo test --workspace
```

The ROM, save-file, save-state and CDL parsers are fuzzed
(`crates/slopgb-core/tests/fuzz.rs`), every model is checked to run faster than
real time, and CI runs the suite plus `cargo fmt` and `clippy -D warnings` on
Linux, Windows and macOS.

## Credits

slopgb is built on the Game Boy reverse-engineering community's work. None of
these projects is bundled here.

- [Pan Docs](https://gbdev.io/pandocs/) and Gekkio's
  [Game Boy: Complete Technical Reference](https://github.com/Gekkio/gb-ctr)
  are the main hardware references.
- [SameBoy](https://github.com/LIJI32/SameBoy) (Lior Halphon),
  [gambatte](https://github.com/sinamas/gambatte) (Sindre Aamås) and
  [mooneye-gb](https://github.com/Gekkio/mooneye-gb) (Joonas Javanainen) were
  used as cross-checks.
- [bgb](https://bgb.bircd.org/) (beware): the debugger UI copies its layout
  from screenshots, not its code.
- The test ROMs come from the
  [mooneye-test-suite](https://github.com/Gekkio/mooneye-test-suite) and the
  [game-boy-test-roms](https://github.com/c-sp/game-boy-test-roms) collection,
  which gathers work by blargg (Shay Green), gambatte, Matt Currie
  ([mealybug-tearoom-tests](https://github.com/mattcurrie/mealybug-tearoom-tests),
  [acid2](https://github.com/mattcurrie/dmg-acid2)), Lior Halphon
  ([SameSuite](https://github.com/LIJI32/SameSuite)), Christoph Sprenger
  ([AGE](https://github.com/c-sp/AGE)), Austin Appleby
  ([gbmicrotest](https://github.com/aappleby/gbmicrotest)) and wilbertpol.
  `test-roms/download.sh` fetches them; they are not redistributed.

## License

MIT; see [`LICENSE`](LICENSE). Releases before the relicensing were
GPL-2.0-only and stay under that licence. Third-party notices, the frontend's
dependency licences, and how the SPC700 boot program and the N-SPC tables were
made are in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).
