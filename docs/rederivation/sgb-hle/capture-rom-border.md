# Capture ROM spec: the border's reserved map bits and backdrop

The gap (`docs/rederivation/sgb-hle.md`, Evidence map): whether border map
entries with bits 8-9 set are skipped, and which colour shows behind
transparent border pixels. The oracle's trace carries no border surface, so
nothing but a real SGB (or a SNES with the SGB cart) can settle it. The
composite is `ppu/sgb/hle/composite.rs`; today it draws nothing for a tile
number above `$FF` and uses the shared colour 0 for the backdrop, both
unobservable choices.

## Hardware and capture

An SGB or SGB2, a flash cart, a capture card on the SNES video output (the
border is outside the Game Boy window, so a photograph of a TV works too).
Record the console, revision and region. Unlocked header (`$146 = $03`,
`$14B = $33`).

## ROM

One 32 KiB cart, assembled with rgbds, that uploads a border and holds.

1. PAL01 sets four GB palettes with shared colour 0 = green (`$03E0`).
2. CHR_TRN (both halves): tile `$00` all colour 0 (empty); tile `$01`
   solid colour 1; tile `$02` solid colour 2; the rest empty. Pan Docs
   `SGB_Command_Border.md` layout: SNES 4bpp, 32 bytes a tile.
3. PCT_TRN: border palette 4 = colour 0 red (`$001F`), colour 1 white,
   colour 2 blue, colour 3 black. The map is built from the cases below.
4. Hold the screen.

Map entries are 16 bits: tile in bits 0-7, bits 8-9 reserved (the question),
palette in bits 10-12, priority bit 13, X flip bit 14, Y flip bit 15. The
map is a grid of 8x4 cell blocks, one case per block, labelled by a row of
tiles above it (use tile `$01` and `$02` shapes for digits if wanted):

| Block | Entry | What it shows |
|---|---|---|
| B0 | `$1001` (tile 1, palette 4) | reference: white square on the border |
| B1 | `$1101` (bit 8 set) | white = bit 8 ignored; backdrop colour = tile skipped; another tile = bit 8 is a tile-number bit |
| B2 | `$1201` (bit 9 set) | as B1 for bit 9 |
| B3 | `$1301` (both set) | as B1 |
| B4 | `$1000` (tile 0, empty) | the backdrop colour: red = palette colour 0, green = the shared GB colour 0, black = other |
| B5 | `$1401`, `$2001` | palette-bit and X-flip controls |
| B6 | cells not in the map's visible 32x28 area, and the 29th row (`$700-$73F`) | whether the 29th row shows |

Two screens: the first as above; the second repeats B1-B3 with tile `$01`
replaced by a tile whose pixels spell an asymmetric mark, so a bit that
selects a different tile or a flip is visible.

## Result record

Per block: the colour seen, the console and revision, the capture file. The
rows that differ from the code (tiles above `$FF` drawing nothing,
`entry >> 10 & 3` as the palette, shared colour 0 as the backdrop) become
the new contract of `composite.rs`, each with a unit test.
