# Third-party licenses & attributions

Almost nothing in an accurate Game Boy emulator is discovered alone. The
hardware's undocumented corners — the dot the STAT flag really flips on, what a
mid-scanline SCX write does to the fetcher, which DMA cycle steals the bus —
were mapped over two decades by people who then gave the results away. slopgb is
downstream of that work in every sense, and this file records the debt: the
licenses it is obliged to reproduce, and the projects it leaned on even where no
license compels a word.

No third-party source file, ROM image or asset is vendored here. What is
committed that came from others is named below: code ported from SameBoy,
gambatte and Shay Green's `snes_spc`, SPC700 corner cases that cite bsnes, the
SPC700's 64-byte IPL boot ROM, and two tables and a volume formula from the
Super Game Boy's N-SPC sound engine. Test ROMs are fetched separately by
`test-roms/download.sh`.

slopgb is licensed under the GNU General Public License, version 2 (see
[`LICENSE`](LICENSE)) — because parts of the core are derived from gambatte,
which is GPL-2.0. The gambatte section below explains where and why.

---

## Code this project is built from

### SameBoy — Lior Halphon

The core's cycle-exact timing is a Rust port of SameBoy's model: the sub-dot PPU
and SM83 implementation (`Core/display.c`, `Core/sm83_cpu.c`) and the SGB HLE
layer (`Core/sgb.c`), with behaviour from `Core/memory.c`, `Core/timing.c`,
`Core/mbc.c` and `Core/apu.c` ported or cited file by file in the comments. When
this emulator disagrees with hardware, the usual cause is that the port drifted
from SameBoy rather than that SameBoy was wrong. It is the reference the rest of
the core is measured against.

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

The HDMA and OAM-DMA engine, the STAT interrupt and mode-event model, and
several corners of the PPU fetch and window machinery were written with
gambatte's source open. The comments say so throughout, and they quote it:
`ioamhram_[0x155] = halted() ? ioamhram_[0x155] | 0x80` sits in
`interconnect/hdma.rs`, and names like `haltHdmaState_`, `dmaSource_`,
`eventTimes_` and `flagGdmaReq` appear across the interconnect. Those are
gambatte's private internals. No amount of running test ROMs would have revealed
them — that understanding came from reading Sindre's code, and the honest word
for the result is derived.

gambatte is under the GNU General Public License, version 2, which asks that
work built from it stay free on the same terms. That is why slopgb is GPL-2.0,
and it seems a small thing to give back for what the source taught this project
about the parts of the hardware nobody documented.

<https://github.com/sinamas/gambatte> — GPL-2.0. Its test ROMs are run through a
harness written here against the documented `testrunner.cpp` protocol; no
gambatte source files are vendored.

### snes_spc — Shay Green (blargg)

The S-DSP in `crates/slopgb-snes-apu/src/dsp/` is a Rust port of `SPC_DSP.cpp`
from snes_spc 0.9.0: the BRR decode, the 512-entry Gaussian table and the
interpolation, the envelope rate tables and ADSR/GAIN steps, the pitch counter
and end/loop handling, the key-on re-arm. `crates/slopgb-sf2` holds a second
copy of the BRR decode and the rate table (`src/brr.rs`,
`src/mapping/adsr.rs`). The echo unit (`dsp/echo.rs`) cites "bsnes `dsp`"
instead; see bsnes below. The [snes-audio](docs/rederivation/snes-audio.md)
plan replaces all of it.

Verified on 2026-12-07 from the distribution, `snes_spc-0.9.0.zip` (sha256
`dbad8273973a26f1b0c2a07b61b68855b2d96526fbc2cdd237f9d4fb91083aed`), the
archive <http://slack.net/~ant/libs/audio.html> links as
`http://blargg.parodius.com/libs/snes_spc-0.9.0.zip`; that host is gone and the
copy is the Internet Archive's
(<https://web.archive.org/web/2011/http://blargg.parodius.com/libs/snes_spc-0.9.0.zip>).
Its `readme.txt` says "License: GNU Lesser General Public License (LGPL)",
`license.txt` is the LGPL version 2.1, and `SPC_DSP.cpp` carries:

> Copyright (C) 2007 Shay Green. This module is free software; you can
> redistribute it and/or modify it under the terms of the GNU Lesser General
> Public License as published by the Free Software Foundation; either version
> 2.1 of the License, or (at your option) any later version. This module is
> distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
> without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
> PARTICULAR PURPOSE. See the GNU Lesser General Public License for more
> details. You should have received a copy of the GNU Lesser General Public
> License along with this module; if not, write to the Free Software
> Foundation, Inc., 51 Franklin Street, Fifth Floor, Boston, MA 02110-1301 USA

So: LGPL-2.1-or-later. Section 3 of the LGPL 2.1 lets a copy be placed under
the GNU GPL version 2, or a later version, instead; the port is used here under
GPL-2.0 by that section. It is **compatible with GPL-2.0-only and with
GPL-3.0**. The copyright notice has to travel with it: each ported file names
it, and this section reproduces it.

### bsnes and higan — byuu (Near)

Cited, not ported file-wide: the SPC700 corner cases in
`crates/slopgb-snes-apu/src/spc700/` (ADDW/SUBW flags after bsnes
`algorithmADW`/`algorithmSBW`, `DIV` "faithful to bsnes `instructionDivide`",
DAA/DAS, BRK, the reset state, and the IPL bytes "verified against" bsnes), and
the echo FIR and feedback in `dsp/echo.rs` ("bsnes `dsp`").

Verified on 2026-12-07 from each repository's `LICENSE.txt`: bsnes
(<https://github.com/bsnes-emu/bsnes> at `4412031b`, "Copyright © 2004-2020
byuu et al") and higan (<https://github.com/higan-emu/higan> at `8f4df010`,
"Copyright © 2004-2020 Near et al") are both under the GNU GPL "either version 3
of the License, or (at your option) any later version": **GPL-3.0-or-later**,
not GPL-3.0-only as the rederivation plans first assumed. Their libco, nall,
ruby and hiro libraries are ISC; none of those is cited. The SPC700 routines
named above are in bsnes's `bsnes/processor/spc700/` and `bsnes/sfc/smp/`,
under GPL-3.0-or-later. bsnes's `bsnes/sfc/dsp/` is snes_spc 0.9.0's
`SPC_DSP.cpp` with Shay Green's LGPL notice, wrapped by GPL-3.0-or-later glue;
higan's `higan/sfc/dsp/` is a separate GPL-3.0-or-later implementation. ares
(<https://github.com/ares-emulator/ares> at `99a40a48`, ISC) has routines of
the same names in `ares/component/processor/spc700/`; that is a fact for a
licence decision, not a grant this project uses.

GPL-3.0-or-later is **compatible with GPL-3.0 and not with GPL-2.0-only**. To
the extent the SPC700 corners are derived from bsnes, they conflict with
slopgb's licence today, independent of the relicense. The echo unit is in the
same position unless it came from the snes_spc file inside bsnes (LGPL, above),
which its citation does not say. The SPC700 corners are pinned by the
SingleStepTests vectors, and the snes-audio plan (tasks 5 and 6) rewrites both
from documents and vectors.

### Nintendo and Sony data: the SPC700 boot ROM and two N-SPC tables

- `IPL_ROM` in `crates/slopgb-snes-apu/src/spc700/ram.rs` is the 64-byte boot
  ROM of the SNES sound CPU (Sony/Nintendo firmware), mapped at `$FFC0-$FFFF`.
  It is under no licence: this project cannot grant GPL-2.0 or GPL-3.0 terms
  for it, and its own licence does not cover it, under either version. It is
  a functional interface (a sound driver uploads itself through it, and
  programs jump into it), and fullsnes prints it as a disassembly. bsnes (at
  `4412031b`) does not embed it: `SMP` reads it from a system file. By the
  user's decision of 2026-12-07 it is being replaced by a clean-room program
  that behaves the same at the sound CPU's boundary (the comm ports, RAM and
  the state handed to uploaded code; the snes-audio plan's IPL task). Until
  that lands, the original 64 bytes remain in the tree under this note.
- `veltab` and `quanttab` in `crates/slopgb-sgb-coprocessor/nspc/engine.asm`
  (24 bytes) are equal to the tables the Super Game Boy system ROM's N-SPC
  engine keeps at APU `$4C10`/`$4C18`, and the per-voice volume chain in
  `nspc/spec/SPEC.md` was taken from a disassembly of that engine's volume
  routine; SPEC.md says both. They are Nintendo's and unlicensed, like the IPL
  ROM. The engine's code is this project's own, written from SPEC.md. By the
  user's decision of 2026-12-07 the chain and the two tables are kept as
  disassembled from the ROM engine, and this note says so; they are not
  re-derived.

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

### Licence status: Apache-2.0-only crates (pending a decision)

The project is GPL-2.0-only, and the Apache License 2.0 is not compatible with
GPL-2.0. These crates in the frontend's dependency tree are licensed under
Apache-2.0 alone (each crate's own manifest, at the version pinned in
`Cargo.lock`):

| Crate | Version | License | Reached through |
|---|---|---|---|
| `winit` | 0.30.13 | Apache-2.0 | `crates/slopgb`, direct |
| `cpal` | 0.16.0 | Apache-2.0 | `crates/slopgb`, direct |
| `dpi` | 0.1.2 | Apache-2.0 AND MIT | `winit`, every platform |
| `ab_glyph`, `ab_glyph_rasterizer`, `owned_ttf_parser` | 0.2.32, 0.1.10, 0.25.1 | Apache-2.0 | `winit` → `sctk-adwaita` (Wayland window decorations), Linux |
| `gethostname` | 1.1.0 | Apache-2.0 | `winit` → `x11rb`, Linux |

No decision has been taken on how to resolve this. Until one is, these are
recorded exceptions to the dependency licence rule in `CLAUDE.md` and
`crates/slopgb/CLAUDE.md`, not approvals of Apache-2.0-only crates. The core,
the plugin crates and `slopcam` have none in their trees.
