# Power-on RAM dumper ROMs and capture checklist

Two small carts that read the memories the power-on model
(`crates/slopgb-core/src/ram_init.rs`, `docs/hardware-state/power-on-ram.md`)
describes statistically, right after the boot ROM hands off, and leave them in
battery-backed cart RAM. The sources are written here from the hardware
description (Pan Docs "Power-Up Sequence", the palette registers); they are
not the capture tooling of another project.

| ROM | Header | Dumps | SRAM image |
|---|---|---|---|
| `wram_dump.asm` | MBC5+RAM+battery (`$147 = $1B`), 32 KiB RAM (`$149 = $03`), CGB-compatible (`$143 = $80`) | WRAM: `C000-CFFF`, then `D000-DFFF` of banks 1-7 (CGB, AGB) or bank 1 only (DMG family) | 32 KiB, 4 KiB per WRAM bank in that order; a DMG leaves the rest as the SRAM was |
| `palette_dump.asm` | MBC1+RAM+battery (`$147 = $03`), 8 KiB RAM (`$149 = $02`), CGB-only (`$143 = $C0`) | OBJ palette RAM (64 bytes) then BG palette RAM (64 bytes) | `$A000-$A03F` OBJ, `$A040-$A07F` BG |

The WRAM dump writes nothing to WRAM before reading it (the stack is HRAM).
The palette dump switches the LCD off first (the palette ports are blocked in
mode 3), then reads each byte and writes it back so the auto-increment index
steps.

## Build

Needs RGBDS (`rgbasm`, `rgblink`, `rgbfix`).

```sh
rgbasm -o wram.o wram_dump.asm
rgblink -o wram_dump.gb wram.o
rgbfix -v -p 0xFF -c -m 0x1B -r 3 -t WRAMDUMP wram_dump.gb

rgbasm -o pal.o palette_dump.asm
rgblink -o palette_dump.gbc pal.o
rgbfix -v -p 0xFF -C -m 0x03 -r 2 -t PALDUMP palette_dump.gbc
```

Check in the emulator before using hardware: run either ROM for 60 frames
(`GameBoy::run_frame`) and read `battery_sram()`. On a CGB model the WRAM
image holds `1C` at `$2008` and `03` at `$200B` (WRAM bank 2 after the CGB
boot ROM, for a cart with palette ID 0); the palette image holds `FF 7F` x32
from `$A040`, and byte 0 is `00`.

## Capture checklist

Record one row per power-up, in a text file next to the images:

| Field | Note |
|---|---|
| Unit | Model and board: DMG-CPU-0x, MGB, CPU CGB 0/A/B/C/D/E, AGB / AGS (Game Boy Player: say so) |
| Revision | The CPU chip revision as printed, plus the boot ROM revision if known |
| Cart | The flash cart or repro used, its mapper and RAM size |
| Power-cycle count | Number of power-ons since the unit was last off for at least a minute; the first image after a long rest is the one of interest |
| Off time before | How long the unit was off, and the ambient temperature (Pan Docs: the patterns depend on "factors such as the ambient temperature") |
| Batteries / supply | Fresh cells or a bench supply and its voltage |
| Dumper | ROM name and `sha256sum` of the built ROM |
| Image | File name and `sha256sum` of the SRAM image read back |

Procedure: power the unit with the dumper cart, wait a few seconds (the ROM
halts when done), power off, read the SRAM back from the cart, repeat. Take
several power-ups per unit (at least 3, ideally 10), alternating short (a few
seconds) and long (minutes) off times, so what is per-unit and what is
per-power-up can be told apart. Keep the images unmodified.

## Using a capture

A new WRAM image for the AGB (or any model) replaces the density constants in
`ram_init.rs`: recompute the statistics in `docs/rederivation/boot-and-power-on-data/capture-stats.tsv`
form from the image, then run `golden_fingerprint` and re-pin it as an
explained recapture (the AGB WRAM and CGB OBJ palette lines are the only ones
that move).
