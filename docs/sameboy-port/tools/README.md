# SameBoy ground-truth tooling

These tools answer one question: does SameBoy 1.0.2 pass a row slopgb
baseline-fails? How to ask depends on how the ROM reports its result — HRAM
verdict, on-screen glyphs, or a pixel reference — so there is one tool per shape:

| File | Ground-truths |
|---|---|
| `build_sameboy_tracers.sh` | builds `sameboy_tester` (with the SBMODE/SBREAD/SBLEVEL/STAT_IRQ tracers, gated on `SB_TRACE`) into `$SBBUILD/SameBoy-1.0.2`, default `~/.cache/sbbuild`. Every tool below needs it first. |
| `hramdump.c` | gbmicrotest's `$FF80-82` HRAM verdict (below) |
| `classify_cgb_regr.py` | gambatte glyph rows, CGB: OCRs the tester's BMP and compares against the `cgb04c_out<hex>` want in the filename |
| `classify_dmg.py` | the same for DMG (`dmg08_out<hex>` / the shared `dmg08_cgb04c_out<hex>` form), with the +1px DMG glyph x-shift trial |
| `classify_pixel.py` | pixel-reference legs (gambatte/mealybug, and age's `m3-bg-*` screenshots by their `-dmgC` / `-ncmBC` / `-ncmE` references; a `[CgbE]` row runs the tester at `--cgb`): palette-quantized diff of the tester's BMP against the sibling reference PNG. Needs `numpy` + `Pillow`. |
| `mooneyerun.c` + `classify_fib.py` | the MOONEYE-protocol rows (`fib:` wants — the wilbertpol and age legs). Those ROMs report in REGISTERS at `LD B,B`, so no screen reader can reach them; the runner reports B,C,D,E,H,L and the classifier turns that into the usual verdict files. |
| `age_decode.py` | names the failing RUNG of an age ladder (their exit registers are all the same opaque signature). Probes the suite's shared checker at its `cp b`, where the measured and expected bytes are both live; `--all` sweeps every chaseable age row in the census. Needs the `probe_statread` example built. |
| `iotrace.py` | not a SameBoy tool: collapses the `probe_iotrace` example's output into one line per ROM with every register access placed on the CPU clock (`i+k` dots after the interrupt vector fetch, `e+k` after the LCD-enable write) — the rung instants `docs/hardware-state/line-start-timeline.md` is derived from |
| `apu_switch_fit.py` | not a SameBoy tool: brackets how long a speed switch lasts for the APU from the gambatte `ch1_duty0_pos6_to_pos7_timing` rows and their `probe_iotrace` instants alone, by exhaustive search of a real-time model (`docs/hardware-state/apu.md`, "The pulse step clock") |
| `sbaudio.c` + `classify_audio.py` | the gambatte `_outaudio0/1` rows: runs the ROM past boot with the high-pass filter off and reports whether the final frame's raw output is constant (SILENT) or varying (SOUND). Build like `mooneyerun.c`; point `SBAUDIO=` at it. |
| `pixel_gate.py` | splits OUR failing pixel rows into GEOMETRY misses (chaseable) and COLOUR-only ones (an unwritten palette entry — class F). Same rank metric, applied to our own frame; needs `DUMP=` pointing at the `dump_gambatte_frame` example. |

**Pixel verdicts are an exact palette bijection (2026-12-05).** `classify_pixel.py`
now asks whether ONE one-to-one colour map turns SameBoy's frame into the
reference (`bijection_mismatch`); the old luminance-rank metric
(`quantized_mismatch`, kept for `pixel_gate.py`) forgave any adjacent-shade
error and called SameBoy exact on 7+ rows it misses — age `m3-bg-lcdc` [Cgb]
(SameBoy draws colour-1 tiles the photo shows white), the three
`scx_during_m3*_spx2*` class-F rows, `scy_during_m3_ds_3`,
`m3_lcdc_obj_size_change_scx` [Cgb]/[Dmg] and `m3_lcdc_win_en_change_multiple_wx`
[Dmg]. The note below describes the old metric's failure mode.

**All classifiers default to CPU CGB C** for `[Cgb]` rows (`--cgb-c` /
`--cgbc`); `classify_fib.py` used to run mooneyerun's `--cgb`, which is CGB E.

**A pixel row's `sameboy` verdict is weaker than a glyph row's.** `classify_pixel.py`
maps each SameBoy pixel to the *nearest* reference-palette entry, which is what
lets it compare emulators whose shades differ — but it therefore checks
GEOMETRY, not colour identity. A row whose only fault is a wrong colour at the
right position reads `PASS` even when SameBoy's frame plainly differs from the
reference. Measured case: `gambatte/scx_during_m3/scx_during_m3_spx2` [Cgb],
where SameBoy renders `(0,0,0)` against the reference's `(33,146,108)` and still
classifies PASS (see the class-F note in
[`../../hardware-state/ppu-render.md`](../../hardware-state/ppu-render.md)).
Before investing in a pixel row, diff the actual colours.

All three take `rowlist.txt outprefix` and write `<outprefix>_bug/_floor/_unk.txt`
(`classify_cgb_regr.py` defaults the prefix to `/tmp/s7/cls` when it is run by
hand) — that is the contract `census.py` reads them through, so a classifier that
writes elsewhere silently leaves every one of its rows `unknown`. All three
refuse to run without a
`sameboy_tester` (`SBT=` overrides the path) — classifying with a missing tester
is a vacuous result, not a bar.

**Always run the tester at `--length 4`,** the length the classifiers use. At
`--length 3` or less it can cut its own boot ROM (`Boot ROM did not finish` in
the `.log`, no kernel events in the trace), which reads as "SameBoy fails this
row too" when SameBoy in fact passes it.

**Always classify CGB rows at `--cgb-c`, not `--cgb`.** The stock tester's
`--cgb` is `GB_MODEL_CGB_E`, but `Model::Cgb` is CPU **CGB C**, and SameBoy
splits real behaviour on `model <= GB_MODEL_CGB_C` in `apu.c` (12 sites),
`display.c` (8 — the fetcher-Y, the `ly_for_comparison` law, a `GB_SLEEP` of 2
vs 4 dots), `memory.c` (6) and `sm83_cpu.c`. A `--cgb` verdict is therefore the
WRONG revision for any such row, in BOTH directions: it calls rows chaseable
that CGB-C hardware also fails, and floors rows CGB-C hardware passes. It also
mismatches the assets — the CGB reference PNGs are `_cgb04c` / `_cgb_c`.
Re-grounding the census at CGB-C flipped 28 of the 229 `[Cgb]` rows (7/29 fib,
2/39 pixel, 19/161 glyph): 19 went from "floor" to chaseable — most of them in
the `lcd_offset`, `ly0`, `lycEnable` and `m1` clusters — and 9 the other way. `sameboy_tester` and `mooneyerun` take `--cgb-c` / `--cgbc`;
`classify_pixel.py` and `classify_cgb_regr.py` take `SB_CGB_FLAG=--cgb-c`.

## `mooneyerun.c` — mooneye-protocol register reader

Same shape as `hramdump.c`, for the 62 census rows that report a Fibonacci
register signature instead of a screen. Two traps it had to work around, both
worth knowing for any new SameBoy harness:

* the debugger's software breakpoint must stay DISABLED (a trapped `LD B,B`
  freezes the run), and `GB_safe_read_memory` — the obvious way to spot the
  opcode at PC instead — **segfaults on the CGB models**. The runner polls the
  register signature per step instead, so it answers "does SameBoy pass" rather
  than "what did SameBoy print", which is exactly what a gate needs;
* `GB_set_rgb_encode_callback` is REQUIRED. Leaving it unset segfaults every CGB
  run (the stock tester installs one, `Tester/main.c`); `hramdump.c` gets away
  without it only because it is used on DMG.

### Build + run

```sh
docs/sameboy-port/tools/build_sameboy_tracers.sh   # once, from the repo root
cd ~/.cache/sbbuild/SameBoy-1.0.2
cp <repo>/docs/sameboy-port/tools/mooneyerun.c .
clang -I. -std=gnu11 -D_GNU_SOURCE -DGB_VERSION='"1.0.2"' -DGB_COPYRIGHT_YEAR='"2025"' \
      -D_USE_MATH_DEFINES -fPIC -O2 -Wno-deprecated-declarations \
      mooneyerun.c build/obj/Core/*.c.o -lm -o /tmp/s7/mooneyerun
/tmp/s7/mooneyerun --cgb <rom.gb>     # boot ROMs resolve relative to the CWD
```

Output: `<rom> B=03 C=05 D=08 E=0D H=15 L=22 PASS`. `census.py` drives it through
`classify_fib.py`; run the census with `MOONEYERUN=` set if it lives elsewhere.

## `hramdump.c` — gbmicrotest HRAM verdict reader

The stock SameBoy `sameboy_tester` is built for *games*: it mashes Start/A to
navigate menus and dumps the final-frame BMP. For **gbmicrotest** that is useless
— the verdict lives in HRAM (`$FF82` = `$01` pass / `$FF` fail; `$FF80` actual,
`$FF81` expected), the button-mashing perturbs the test, and gbmicrotest's
on-screen font is not the gambatte glyph font the classifiers' `ocr()` decodes.

`hramdump.c` loads a ROM headless (no input), runs ~400 frames (enough for the
DMG boot animation + the test), and prints `$FF80/$FF81/$FF82`. It disables the
debugger (`GB_debugger_set_disabled`) so the `LD B,B` software breakpoint that
SameBoy normally traps doesn't freeze the run.

### Build + run

```sh
docs/sameboy-port/tools/build_sameboy_tracers.sh   # once, from the repo root
cd ~/.cache/sbbuild/SameBoy-1.0.2          # its source tree + `make tester` build
cp <repo>/docs/sameboy-port/tools/hramdump.c .
clang -I. -std=gnu11 -D_GNU_SOURCE -DGB_VERSION='"1.0.2"' -DGB_COPYRIGHT_YEAR='"2025"' \
      -D_USE_MATH_DEFINES -fPIC -O2 -Wno-deprecated-declarations \
      hramdump.c build/obj/Core/*.c.o -lm -o /tmp/hramdump
/tmp/hramdump --dmg <rom.gb>          # or --cgb; boot ROM defaults to build/bin/tester/{dmg,cgb}_boot.bin
```

Output: `<rom> FF80=62 FF81=62 FF82=01 PASS`.

### Verified ground-truths (this tool, 2026-06-23)

`int_hblank_halt_scx0..7` (DMG) all **PASS** in SameBoy — `$FF80` = 62,62,62,63,
63,63,63,64 = the baked expected. A slopgb reading that lands under those values
is therefore a **port bug, not a hardware contradiction**.

## Note on game/visual ROMs

Tests whose result is the *screen* (gambatte glyph rows) use the stock
`sameboy_tester` BMP plus the classifiers above, which carry the glyph OCR inline
(the `RAW` table + `ocr()` in `classify_cgb_regr.py` / `classify_dmg.py`); tests
that run code from HRAM (e.g. `dma_basic`) are not valid `hramdump.c` targets
(`$FF80-82` are reused as code there — only the `$FF82 ∈ {01,FF}` verdict tests
are).
