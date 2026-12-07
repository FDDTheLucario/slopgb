# Super Game Boy HLE (packets, commands, border): rederivation plan

Inventory at `433a06a0`. Blocks the relicense: no (SameBoy `Core/sgb.c`,
Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/`.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| P14/P15 pulse decoder, 1-7 packet accumulator, stop-bit check, reset restart, the `$F1`-family single-packet rule | `joypad.rs:58-61, 68-91, 117-128, 150-272` | "Faithful port of SameBoy" `GB_sgb_write` | port |
| MLT_REQ: player count 1/2/4 and the glitched 3, P15-rise increment gated on an even count, ID read | `joypad.rs:160-167, 274-316, 455-467` | `command_ready` MLT_REQ case | port |
| Command dispatch and state shape | `ppu/sgb.rs:50-60, 87-113, 230-279` | `command_ready`, `transfer_dest`, `screen_buffer`, `border.raw_data` | port |
| PAL01/23/03/12 shared colour 0; PAL_SET selectors and flags | `ppu/sgb.rs:281-295`; `ppu/sgb/commands.rs:181-208` | `pal_command`, `PAL_SET` | port |
| ATTR_BLK, ATTR_LIN, ATTR_DIV, ATTR_CHR, ATTR_SET and attribute files | `ppu/sgb/commands.rs:11-179` | the matching `sgb.c` cases, `load_attribute_file` | port |
| Screen shades packed to 2bpp for the `_TRN` transfers | `ppu/sgb/transfer.rs:16-37, 77-111` | `GB_sgb_render` `pixel_to_bits` | port |
| Border composite: 32×28 tilemap, 4bpp tiles, palettes 4-7, flips, the `0x300` skip, colour-0 transparency | `ppu/sgb/border.rs:40-95` | `GB_sgb_render` border loop | port |
| User-BIOS palette seam (`table[checksum % len]`) | `ppu/sgb/bios.rs:32-93` | by analogy with `GB_sgb_load_default_data` | derived; unreachable in production |

Clean already: the key matrix and joypad interrupt, the capture window
timing (`ppu/sgb/transfer.rs:39-71`), the sound/data/jump queues, the default
palette and the procedurally drawn default border (`ppu/sgb/defaults.rs`: no
Nintendo or SameBoy artwork), the fade, the coprocessor traits
(`sgb/mod.rs`). No SameBoy data table is present anywhere.

Live: on `Model::Sgb` / `Sgb2` with an SGB-flagged cart.

## Preparation boundary

The preparation branch keeps `joypad.rs` `Sgb` (entry points for the packet
port, the joypad ID and the save-state pair) and `ppu/sgb/hle.rs` (the
`SgbView` entry points: command dispatch, shade record and lookup, mask,
capture routing, character-row streaming, border composite, snapshot,
BIOS seams, save-state pair). The capture-window clock, the SNES-side
queues, the fade and the default border stay as they are.

## Behaviour to preserve

For any P1 write sequence: the packets accepted, the command state after
each, the joypad ID read back, and the composed 256×224 frame.

## Acceptance

The [gate](README.md#acceptance-gate). The census holds little SGB evidence
(same-suite `sgb/*` on `Model::Sgb`, mooneye `boot_regs-sgb`, `boot_hwio-S`,
`boot_div-S`), so the differential carries this plan: a packet fuzzer that
sends valid and malformed packets (every command code, random payloads,
missing stop bits, resets mid-packet, multi-packet commands cut short),
interleaved with `_TRN` transfers of random VRAM, and compares command
state, joypad reads and the bordered frame against the oracle. 50 000
packet sequences on `Sgb` and `Sgb2`. `tests/sgb_bootrom.rs` and
`lib_tests/sgb.rs` keep passing.

## Clean-room procedure

Allowed: Pan Docs `SGB_Functions.md`, `SGB_Unlocking.md`,
`SGB_Command_Packet.md`, `SGB_VRAM_Transfer.md`, `SGB_Color_Palettes.md`,
`SGB_Command_Palettes.md`, `SGB_Command_Attribute.md`,
`SGB_Command_Border.md`, `SGB_Command_Multiplayer.md`,
`SGB_Command_System.md`, `SGB_Command_Sound.md`; fullsnes "SGB" chapters
(already this project's source for the coprocessor side); SameSuite `sgb/`
test sources; oracle runs. Forbidden: SameBoy `Core/sgb.c`; the text of
`ppu/sgb/commands.rs`, `ppu/sgb/border.rs`, the ported ranges of
`ppu/sgb.rs`, `ppu/sgb/transfer.rs` and `joypad.rs`.

## Evidence map

| Behaviour | Evidence | Status |
|---|---|---|
| Packet framing: reset pulse, 128 bits LSB first, stop bit | Pan Docs `SGB_Command_Packet.md` | documented |
| A set stop bit discards the packet; where a reset restarts reception | SameBoy only | **gap** |
| Single-packet commands in the `$F1` family | SameBoy only (exercised with this repo's own boot ROM) | **gap** |
| MLT_REQ player count, ID sequence, glitched 3-player mode | Pan Docs `SGB_Command_Multiplayer.md`; SameSuite `sgb/command_mlt_req`, `command_mlt_req_1_incrementing` | pinned (hardware-verified suite) |
| PAL01..PAL12, PAL_SET, PAL_TRN layouts | Pan Docs `SGB_Command_Palettes.md` | documented |
| ATTR_BLK including the inside-only / outside-only rule, ATTR_LIN, ATTR_DIV, ATTR_CHR, ATTR_SET, ATTR_TRN | Pan Docs `SGB_Command_Attribute.md` | documented; each edge case to be checked against the text by task 2 |
| `_TRN` data = the displayed screen read as 2bpp tiles | Pan Docs `SGB_VRAM_Transfer.md` | documented |
| Border tilemap format, palettes 4-7, the transparent colour | Pan Docs `SGB_Command_Border.md`; fullsnes | documented |
| Border entries with bits 8-9 set are skipped; the backdrop colour choice | SameBoy only | **gap** |
| Unlock = header `$146 == $03` and `$14B == $33` | Pan Docs `SGB_Unlocking.md` | documented |

The gaps have no test ROM and no capture. Closing them needs an SGB run of a
small ROM per gap (send the malformed packet, then a PAL01 whose effect is
visible; draw a border with the reserved bits set). Until then they are
oracle-only.

## Design

Written from the command reference, command by command:

- **Receiver**: a bit-serial state machine on P14/P15 edges with the packet
  count taken from the first packet's header byte.
- **Commands**: one function per command taking the 16-byte packets, with
  the Pan Docs field table as its doc comment. State is the documented SGB
  state: four palettes, the 20×18 attribute map, 512 system palettes, 45
  attribute files, mask mode, the border tile and map data.
- **Composite**: SNES-format 4bpp tile decode and a 32×28 map walk, the GB
  picture placed at (48, 40).

The data layouts are fixed by the SNES-side format, so the new code will
resemble any correct implementation in outline; the clean-room rule is that
it is written from the documents and that the fuzzer, not a reading of the
port, establishes the edge cases.

## Migration

1. Packet fuzzer and SGB observables in the oracle trace.
2. New modules beside the old (`SLOPGB_SGB=port`), differential clean,
   default flipped, port deleted.
3. Save states: the SGB view's serialized state is the documented SGB state;
   keep the stream layout if the new structs hold the same data, otherwise
   one bump with a one-to-one translation. The four SGB fixtures check it.

## Tasks

```xml
<plan goal="SGB packet receiver, commands and border composite written from Pan Docs and fullsnes">
  <task id="1" model="opus" deps="none">
    <do>packet fuzzer and SGB observables (command state hash, joypad ID reads, bordered frame hash) in the oracle trace</do>
    <test>sgb_fuzz_matches_oracle on the unmodified tree, 500 sequences</test>
    <done>50 000 sequences run in minutes on Sgb and Sgb2</done>
  </task>
  <analysis id="2" model="opus" deps="none">
    <do>write the specification from Pan Docs and fullsnes: receiver, each command's fields and edge cases, composite; list every behaviour the documents leave open</do>
    <done>specification; the open list matches or extends the gaps above</done>
    <why>specification role; the documents are complete enough that no deep derivation is needed</why>
  </analysis>
  <task id="3" model="opus" deps="2,1">
    <do>implement the packet receiver and MLT_REQ</do>
    <test>receiver tests from the packet-format page; same-suite sgb rows; fuzzer restricted to P1 writes</test>
    <done>differential clean on packets and joypad reads</done>
  </task>
  <task id="4" model="opus" deps="3">
    <do>implement the palette and attribute commands and the _TRN transfers</do>
    <test>one test per command built from its Pan Docs field table</test>
    <done>differential clean on command state</done>
  </task>
  <task id="5" model="opus" deps="4">
    <do>implement the border composite</do>
    <test>border tests from the border-format page (flips, palette select, transparency)</test>
    <done>differential clean on the bordered frame; open behaviours asserted against the oracle and tagged</done>
  </task>
  <task id="6" model="sonnet" deps="5">
    <do>flip the default, delete the port and the switch, rewrite upstream-quoting comments and tests; update docs/hardware-state/sgb.md; write the two capture ROM specs for the gaps</do>
    <test>the full gate; the provenance check finds no upstream identifier under ppu/sgb or joypad.rs</test>
    <done>gate green</done>
  </task>
</plan>
```

6 steps: 5 opus, 1 sonnet; no fable. Critical path 2 → 3 → 4 → 5 → 6.

## Risks and size

- Low evidence, high documentation: the result is as accurate as today by
  the differential, and exactly as unverified on hardware as today.
- Size: **M**. About 600 ported lines across five files.
