# Third-party licenses & attributions

This file lists the licences slopgb must reproduce and the work it was built
from. No third-party source file, ROM image or asset is vendored here. Test
ROMs are fetched separately by `test-roms/download.sh`.

slopgb is licensed under the MIT License (see [`LICENSE`](LICENSE)). Releases
before the relicensing commit were GPL-2.0-only and stay so. The MIT grant
covers the whole tree, including the SPC700 boot program and the N-SPC tables
(the section "The SPC700 boot program and the N-SPC tables" below says how
they were made).

---

## SameBoy: code still carried over

A small amount of code derived from SameBoy (Lior Halphon) is still in the
tree, carried over from the earlier port and not yet re-derived in a clean
room: the interrupt dispatch order (`crates/slopgb-core/src/cpu/execute.rs`),
the HALT rewind with IME set, the tile-select glitch read
(`crates/slopgb-core/src/ppu/render/mode0.rs`), two CGB E / AGB memory reads
(`crates/slopgb-core/src/interconnect/memory.rs`) and the OAM-bug patterns
(`crates/slopgb-core/src/ppu/oam_bug.rs`), about 60 lines in all. They are
being re-derived; until then SameBoy's notice applies to them.

SameBoy's Core is under the Expat License, which asks that its copyright and
permission notice travel with the work:

> Copyright (c) 2015-2026 Lior Halphon
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

<https://github.com/LIJI32/SameBoy> — Expat/MIT. SameBoy's `iOS/` and
`HexFiend/` directories carry additional terms; only Core files were drawn on here,
and those are under the grant above.

---

## The SPC700 boot program and the N-SPC tables

- `ipl_rom` in `crates/slopgb-snes-apu/src/spc700/ram.rs` is the 64-byte boot
  program of the SNES sound CPU, mapped at `$FFC0-$FFFF`. It was written in a
  clean room from a behavioural specification (the comm ports, RAM and the
  state handed to uploaded code), without the original firmware in view. It
  equals the firmware byte for byte: that behaviour forces 58 of the 64 bytes,
  and the other six landed on the same plain choices. It is this project's
  work and MIT like the rest. The record is "IPL clean-room record" in
  [snes-audio](docs/rederivation/snes-audio.md).
- The N-SPC engine in `crates/slopgb-sgb-coprocessor/nspc/` was made the same
  two-step way: `nspc/spec/SPEC.md` was written from a disassembly of the
  Super Game Boy ROM's engine, and the engine, including the `veltab` and
  `quanttab` tables (24 bytes) and the per-voice volume chain, was written
  from SPEC.md alone. SPEC.md records which parts came from the
  disassembly.
- The SGB coprocessor's host side reads the same ROM's disassembly for two
  things: the SOUND command word, formed as the system ROM forms it
  (program.rom `$00:C554`), and the APU block layout the system ROM's loader
  reads (`$00:AC6C`). Both are cited in
  `crates/slopgb-sgb-coprocessor/src/commands.rs`. The comm-port delivery
  (`nspc_flush`) was first taken from the system ROM's handshake
  (`$00:BAC4`) and has since been replaced by this project's own protocol.

---

## Reference implementations and documentation

No licence requires these to be named; they are the documentation and test
material the emulator was built from.

- **mooneye-test-suite**: Joonas Javanainen (Gekkio). The test suite this
  core is held to. <https://github.com/Gekkio/mooneye-test-suite>
- **Game Boy: Complete Technical Reference**: Gekkio. CPU and MBC timing.
  <https://github.com/Gekkio/gb-ctr>
- **Pan Docs**: the gbdev community. <https://gbdev.io/pandocs/>
- **fullsnes** — Martin Korth (nocash), and **anomie's** S-DSP and SPC700
  documents: the SNES audio chips' register maps, BRR, envelope and echo
  behaviour. <https://problemkaputt.de/fullsnes.htm>
- **SingleStepTests/spc700** — the SPC700 conformance vectors (MIT), 256 000
  hardware-traced cases the SPC700 core is held to.
  <https://github.com/SingleStepTests/spc700>
- **bgb** — beware. The debugger, viewers and right-click menus here are a
  functional tribute, rebuilt from screenshots; none of bgb's code or artwork is
  used. <https://bgb.bircd.org/>

The test ROMs, run here and never redistributed:
mooneye-test-suite (Gekkio) and game-boy-test-roms (Christoph Sprenger), the
latter collecting work by blargg (Shay Green), mealybug-tearoom-tests and
dmg-acid2 (Matt Currie), SameSuite (Lior Halphon), AGE (Christoph Sprenger),
gbmicrotest (Austin Appleby), gambatte (Sindre Aamås) and wilbertpol. Links are
in the README.

Blargg's Game Boy test ROMs (cpu_instrs, instr_timing, mem_timing, dmg_sound
and the rest) are fetched by `test-roms/download.sh` for testing only. They are
never vendored or distributed with slopgb, so they do not bear on its licence.

---

## Fonts

### DejaVu Sans Mono

`crates/slopgb/src/ui/font.rs` is generated by `font_gen.py` from DejaVu Sans
Mono: it holds 8-bit coverage maps rasterised from the font's glyphs, so a
derivative of the font is embedded in every binary. The font is under the
Bitstream Vera licence (Copyright (c) 2003 Bitstream, Inc., "Bitstream Vera" a
trademark of Bitstream, Inc.), with DejaVu's own changes in the public domain.
The licence permits use, copying, modification and redistribution (the font may
not be sold by itself, and a modified font may not carry the names "Bitstream"
or "Vera"), provided the copyright and permission notice is kept with copies of
the font typefaces. It imposes no condition on the program around the font,
and is GPL-compatible. Text: `LICENSE` in DejaVu's distribution,
<https://dejavu-fonts.github.io/License.html>.

---

## Dependencies resolved by cargo

None of these live in this repository — cargo fetches them, and their notices
ship with the crates. They do link into a built `slopgb` binary, so a binary
distribution has to carry those notices. Licenses as each manifest declares
them, at the versions pinned in `Cargo.lock`:

| Crate | Version | License | Used by |
|---|---|---|---|
| `winit` | 0.30.13 | Apache-2.0 | `crates/slopgb` (windowing) |
| `softbuffer` | 0.4.8 | MIT OR Apache-2.0 | `crates/slopgb` (software framebuffer) |
| `cpal` | 0.16.0 | Apache-2.0 | `crates/slopgb` (audio out) |
| `gilrs` | 0.11.2 | Apache-2.0/MIT | `crates/slopgb` (game controllers) |
| `linuxvideo` | 0.3.5 | 0BSD | `crates/slopgb` on Linux (USB camera, `webcam` feature) |
| `wasmi` | 1.1.0 | MIT/Apache-2.0 | `crates/slopgb-plugin-host` (the wasm engine) |
| `wat` | 1.253.0 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | `crates/slopgb-plugin-host`, tests only |
| `windows` | 0.54.0 | MIT OR Apache-2.0 | `crates/slopcam` on Windows (Media Foundation) |
| `objc2`, `block2`, `objc2-foundation` | 0.6.4, 0.6.2, 0.3.2 | MIT | `crates/slopcam` on macOS (AVFoundation) |
| `dispatch2`, `objc2-av-foundation`, `objc2-core-media`, `objc2-core-video` | 0.3.1, 0.3.2 | Zlib OR Apache-2.0 OR MIT | `crates/slopcam` on macOS |

That is every external dependency any workspace crate declares — `slopgb-core`
is std-only. Transitive dependencies are pinned in `Cargo.lock` and not
enumerated here; generate that tree from the lock file when preparing a binary
release.

### Licence rule

A new dependency's whole licence subtree must be permissive: MIT, Apache-2.0,
BSD, ISC, Zlib, Unicode, Unlicense or 0BSD; no copyleft (`CLAUDE.md`,
`crates/slopgb/CLAUDE.md`). The Apache-2.0-only crates in the frontend's tree
(`winit`, `cpal`, `dpi`, `ab_glyph` and its two siblings, `gethostname`) fit
it.
