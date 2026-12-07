# Game Boy Camera (cartridge type $FC)

Code: `crates/slopgb-core/src/cartridge/camera.rs` (controller, registers,
capture timer, sensor model), `Mapper::Camera` in `cartridge.rs`, the bank
decode in `cartridge/banking.rs`, `GameBoy::set_camera_image` /
`has_camera` in `lib/camera.rs`. Tests: `cartridge_tests/camera.rs` (mapper,
registers, timing, each processing step, matrix, tiles, battery and
save-state round trips), `lib_tests/camera.rs` (the machine clock drives the
capture). Frontend image sources: [`docs/ui-state/camera.md`](../ui-state/camera.md).

## Sources

| Source | Used for |
|---|---|
| Pan Docs, "Game Boy Camera" | register map, banking, PHI timing in double speed |
| AntonioND, "Game Boy Camera Technical Information" v1.1.1 (2015), `doc/gb_camera_doc_v1_1_1.pdf` in github.com/AntonioND/gbcam-rev-engineer (mirror of codeberg.org/SkyLyrac/gbcam-rev-engineer) | measured on a cart with an Arduino: §2.1 MBC, §2.2 registers, §2.3 capture timing, §3 sensor processing, §4 an emulation model of the analog stage |
| Mitsubishi M64282FP datasheet (same repo, `doc/M64282FP_GBCAM.pdf`) | register bit layout, edge-mode formulas, α table, "exposure 0 reads optical black" |

No emulator source was ported. AntonioND's repo ships no test ROMs, and his
`gbc-hw-tests` has no camera tests, so the unit tests pin the documented
behaviour directly.

## Controller (MAC-GBD)

| Range | Write | Notes |
|---|---|---|
| 0000-1FFF | RAMG | low nibble `$A` enables RAM **writes** only; RAM reads, register reads and register writes are always enabled (§2.1). The low-nibble compare is the MBC3 rule the doc says the chip follows; the doc only names `$0A`/`$00`. |
| 2000-3FFF | ROMB | `value & $3F`; bank 0 maps at 4000 (no 0→1 substitution); initial 1 |
| 4000-5FFF | RAMB | bits 0-3 RAM bank (16 × 8 KiB), bit 4 maps the camera registers. Bits 5-7 are stored masked off (undocumented). |
| 6000-7FFF | — | nothing |

AntonioND §2.1 says "bit 5" selects the registers but §2.2 and Pan Docs say
bit 4 (and the camera ROM uses `$10`); the code follows bit 4.

While a capture runs (A000 bit 0 = 1) every RAM bank reads `$00` and RAM
writes are dropped (§2.2.1). The RAM-chip /CE is tied to PHI on the real
board (§2.1 note); that only matters to cart readers, not to the CPU.

## Registers (RAMB bit 4 set, mirrored every `$80`)

| Reg | Read | Meaning |
|---|---|---|
| A000 | bits 0-2, rest 0 | bit 0: write 1 = trigger, reads 1 while capturing; bits 1-2 pick the 1-D kernel (below) |
| A001 | `$00` | sensor reg 1: N (bit 7), VH (6-5), gain G (4-0) |
| A002/A003 | `$00` | sensor regs 2/3: exposure, A002 high byte |
| A004 | `$00` | sensor reg 7: E3 extraction (7), α E2-E0 (6-4), invert I (3), Vref V (2-0) |
| A005 | `$00` | sensor reg 0: zero calibration Z (7-6), offset O (5-0) |
| A006-A035 | `$00` | 4×4 matrix, 3 thresholds per cell, cell (x, y) at `A006 + (4y + x) * 3` |
| A036-A07F | `$00` | unmapped, writes ignored |

All registers reset to `$00`.

## Capture timing

`CYCLES = 32446 + (N ? 0 : 512) + 16 * exposure` PHI clocks (§2.3). PHI is
the CPU clock, so the interconnect calls `Cartridge::tick_phi` once per
M-cycle in either speed (double speed halves the wall time, same M-cycle
count). A000 bit 0 reads 1 for exactly that many M-cycles after the trigger
write.

Stop/resume (§2.2.1): writing A000 with bit 0 clear stops a running capture
(RAM readable again, remaining time kept); writing bit 0 set resumes it with
the old parameters even if the registers changed. A fresh capture starts only
when none is pending.

## Sensor model (`sensor_output`)

Pipeline, on a signal centred on 0 in the controller's comparator scale
(code `$00` ≈ 0.8 V, `$FF` ≈ 4.1 V, §2.2.6):

1. **Exposure** (§4): `v = clamp(128 + (L * exposure / 0x300 - 128) / 8, 0, 255)`
   for scene luminance `L`. Linear in exposure from a dark level of 112;
   exposure 0 reads optical black (datasheet 11.6.6).
2. **Invert** (A004 bit 3): `255 - v`, before any edge processing (§3.2.1).
3. **3×3 kernel** (§3.2.1 table 1): VH bit 0 adds the west/east neighbours,
   bit 1 north/south (both = 2-D). Enhancement `P + {kP - sum} × α`,
   extraction (E3) `{kP - sum} × α`, k = number of neighbours, α from the
   E2-E0 table (50-500 %), clamped to the signal range, borders clamp to the
   array edge.
4. **1-D kernel**, only with N clear (§3.1.3): A000 bits 1-2 = 00 negative
   (P=0 M=1), 01 positive (P=1 M=0, what the camera ROM uses), 1x edge
   (P=1 M=2). P adds and M subtracts this row (bit 0) and the row below
   (bit 1).
5. **Crop**: the controller keeps sensor rows 8-119 (§2.3.1).
6. **Matrix** (§2.2.6): below the cell's first threshold is black (colour 3),
   then dark grey, light grey, white (colour 0); a reversed or repeated
   threshold skips its shade. 2bpp tiles, 16 per row, 14 rows, written to
   RAM bank 0 at A100-AEFF when the capture ends.

The whole photo is processed at the trigger from the image the frontend set
and held in `pending` until the capture ends (the sensor starts exposing about
90 sensor clocks after the trigger, once its registers are loaded, §2.3.1).

Default image with none set: a flat `$80` field. It is deterministic, lets a
camera program's auto-exposure settle, and shows the matrix's dither pattern
instead of a blank frame.

## Approximate or unknown

- **Gain, zero calibration, offset, Vref** (A001 G, A005, A004 V) are stored
  but not applied. AntonioND §3.2.2 calls their behaviour guesswork and §4
  leaves them out; the absolute exposure scale (the `/0x300`, `/8`, dark
  level 112) is his emulation model, not a measurement. A camera program's
  auto-exposure loop absorbs the scale; the offset terms would shift it.
- **Double speed**: the exposure is a count of sensor clocks, so on hardware
  a double-speed capture integrates light for half the wall time (Pan Docs:
  double the exposure in double speed). The model uses the register count
  only, so a double-speed photo is as bright as a single-speed one.
- **Partial readout**: hardware writes each pixel as it is read, so a capture
  stopped during the read period leaves a mix of the new and the previous
  photo (§2.3.1). Here the photo lands whole when the capture ends; a stopped
  capture leaves RAM untouched.
- **Matrix latch**: the matrix is taken at the trigger with the sensor
  registers. Hardware compares during readout, so a matrix written mid-capture
  might apply; no documented program does that.
- **Undefined edge modes** (§3.2.1: N=0 with VH 1x, N=1 with VH 0x):
  the kernel follows VH and the 1-D filter follows N, as in the defined
  rows. Extraction with VH=00 outputs a constant (AntonioND's cart shows one
  colour, §4). AntonioND's sample code clamps the horizontal-enhancement
  result to 0..255 on a signed signal; the model clamps every mode to the
  signal range.
- **Sensor noise, infrared response, per-pixel non-uniformity**: not modelled.

## Checks

- Unit tests above (28 cartridge-level, 2 machine-level).
- Homebrew smoke run (not committed): "Photo!" v1.12 (untoxa/gb-photo, MIT,
  type `$FC`) boots on DMG and CGB, its automatic mode settles the exposure
  for a test scene at full, 1/8 and 1/32 brightness, and the viewfinder and a
  shot show the scene (gradient, dark disc, bright square, checkerboard)
  dithered through all four shades. No dump of the original camera ROM was
  run.
