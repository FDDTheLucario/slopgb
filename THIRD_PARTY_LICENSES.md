# Third-party licenses & attributions

Almost nothing in an accurate Game Boy emulator is discovered alone. The
hardware's undocumented corners — the dot the STAT flag really flips on, what a
mid-scanline SCX write does to the fetcher, which DMA cycle steals the bus —
were mapped over two decades by people who then gave the results away. slopgb is
downstream of that work in every sense, and this file records the debt: the
licenses it is obliged to reproduce, and the projects it leaned on even where no
license compels a word.

No third-party source file, ROM image or asset is vendored here, and no code
ported from another emulator remains: every subsystem that was ported has been
re-derived in a clean room (docs/rederivation/). Test ROMs are fetched
separately by `test-roms/download.sh`.

slopgb is licensed under the MIT License (see [`LICENSE`](LICENSE)). Releases
before the relicensing commit were GPL-2.0-only and stay so. The MIT grant
covers the whole tree, including the SPC700 boot program and the N-SPC tables
(the section "The SPC700 boot program and the N-SPC tables" below says how
they were made).

---

## Code this project is built from

### SameBoy — Lior Halphon

Earlier versions of slopgb ported several subsystems from SameBoy
(`Core/apu.c`, `Core/display.c`, `Core/sm83_cpu.c`, `Core/sgb.c`). All of
them have since been re-derived in a clean room and merged: the APU, the STAT
engine, PPU pipeline and window, the interrupt / HALT / STOP engine, boot and
power-on data, and the SGB HLE (`docs/rederivation/`). SameBoy remains a
cross-check for verdicts, and tests and comments name its behaviour as a
comparison. Its notice is kept below because releases before the rederivation
contain ported code.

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
`HexFiend/` directories carry additional terms; only Core files are ported here,
and those are under the grant above.

### gambatte — Sindre Aamås

The HDMA and OAM-DMA engine, the STAT interrupt and mode-event model, the
interrupt acknowledge / HALT / STOP engine and several corners of the PPU fetch
and window machinery were written with gambatte's source open. Each of those
has since been re-derived in a clean room from hardware evidence and the
oracle's observable behaviour, and merged (plans and audits in
`docs/rederivation/`); no gambatte-derived emulator code is known to remain on
`rederive`, apart from the colour-conversion formulae the test harness uses as
data. The history keeps the old code.

gambatte is under the GNU General Public License, version 2. That is why
releases before the relicensing commit are GPL-2.0-only; nothing derived from
it remains for the MIT licence to conflict with.

<https://github.com/sinamas/gambatte> — GPL-2.0. Its test ROMs are run through a
harness written here against the documented `testrunner.cpp` protocol; no
gambatte source files are vendored.

### snes_spc and bsnes: no longer used

The S-DSP (`crates/slopgb-snes-apu/src/dsp/`), the SPC700 corner opcodes (ADDW,
SUBW, DIV, DAA, DAS, BRK) and the BRR/ADSR codec in `crates/slopgb-sf2` were
rewritten on 2026-12-07 in an enforced clean room, from documents (fullsnes,
anomie's S-DSP document), measured oracle behaviour and the SingleStepTests
vectors. No code of Shay Green's `snes_spc` (LGPL-2.1-or-later) or of bsnes or
higan (GPL-3.0-or-later) remains; no source file carries their notices. The
audit and the clean-room records are in
[snes-audio](docs/rederivation/snes-audio.md).

### The SPC700 boot program and the N-SPC tables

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

---

## Reference implementations and documentation

These shaped the emulator without a line of their code reaching it. No license
requires their mention. They are here because the project would not exist
without them.

- **mooneye-gb** and the **mooneye-test-suite** — Joonas Javanainen (Gekkio).
  The test suite is the acceptance bar this core is held to; the emulator
  (GPLv3) informed methodology only. <https://github.com/Gekkio/mooneye-gb>
- **Game Boy: Complete Technical Reference** — Gekkio. Where the CPU and MBC
  timing questions get settled. <https://github.com/Gekkio/gb-ctr>
- **Pan Docs** — the gbdev community. The first place to look, for twenty years
  and counting. <https://gbdev.io/pandocs/>
- **fullsnes** — Martin Korth (nocash), and **anomie's** S-DSP and SPC700
  documents: the SNES audio chips' register maps, BRR, envelope and echo
  behaviour. <https://problemkaputt.de/fullsnes.htm>
- **SingleStepTests/spc700** — the SPC700 conformance vectors (MIT), 256 000
  hardware-traced cases the SPC700 core is held to.
  <https://github.com/SingleStepTests/spc700>
- **bgb** — beware. The debugger, viewers and right-click menus here are a
  functional tribute, rebuilt from screenshots; none of bgb's code or artwork is
  used. <https://bgb.bircd.org/>

The test ROMs are their own act of generosity — each one is somebody's afternoon
spent proving what the hardware does. Run here, never redistributed:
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
