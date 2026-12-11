# Super Game Boy HLE (packets, commands, border): rederivation plan

Inventory at `433a06a0`. Blocks the relicense: no (SameBoy `Core/sgb.c`,
Expat). Shared rules: [README](README.md).

Paths are under `crates/slopgb-core/src/`.


## Status (2026-12-08): replaced

The SGB command layer is the clean-room HLE; the packet fuzzer and SGB observables (task 1) are in the oracle trace, and the border fade follows the oracle. The 66 undrained fuzz cases that differ from the oracle (a cut or bad-stop packet keeps the pending command here) are an evidence decision, exempt exactly in `SGB_CUT_EXEMPT` (landed on `rederive` as fd8e2091, S; see De-bias). The K rules pass ([carryover](carryover.md)) re-sourced the reset-pulse test to Pan Docs `SGB_Command_Packet.md` and left the stop-bit discard "oracle only" (undecided, parity kept).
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
| A set stop bit discards the packet | oracle only | capture ROM case S1 |
| A reset restarts reception | Pan Docs `SGB_Command_Packet.md` (Transferring Bits) | documented |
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

1. Packet fuzzer and SGB observables in the oracle trace. As built: the
   trace's `--sgb` hashes ([README](README.md#the-oracle)) and
   `oracle_sgb_fuzz` (`tests/oracle/sgb_hle.rs`), which packs
   `SLOPGB_SGB_FUZZ` sequences (default 2000) into 32 KiB ROMs, each an
   interpreter of P1 writes, reads, waits, delays and register writes over
   a random screen, and compares each ROM on `sgb` and `sgb2` with the
   SGB-flagged oracle build. Sequence kinds: any command with every packet
   sent, multi-packet commands cut short, malformed packets (stop slot 1,
   no stop slot, cut mid-packet, no reset pulse), `*_TRN` with BGP, SCX
   and SCY flips in the capture window then PAL_SET or ATTR_SET, MLT_REQ
   with P1 probes, raw P1 writes mostly not returning to `$30`. A
   difference names the first differing line and the sequences that ran
   in its frame, in the Specification's notation. 50 000 sequences are
   805 ROMs and 108 650 frames: 4080 CPU-seconds, re-runs of the
   differing cases included (40 minutes on 24 cores at a load average of
   130-230; about 3 minutes idle). First run (2026-12-08, against the tree at
   `200f0d3b`): 1468 of 1610 cases differ, 1466 in `border=` alone (the
   oracle starts the border cross-fade on every CHR_TRN or PCT_TRN
   capture, this tree only once both have landed) and 2 in a scanline of
   `fb` after a mid-mode-3 SCY write. With `border=` stripped from both
   traces, 18 cases (9 ROMs, both models each) differ, every one in the
   line during whose mode 3 an SCX or SCY write lands, seen in `fb` or,
   under a mask, in the captured shades (`snes=`) and a `*_TRN` capture
   (`sgb=`); the same ROMs differ in the same frame on `dmg`, so that is a
   picture difference outside this plan. Command state and P1 reads agree
   everywhere else. After the fade fix (2026-12-08, probes F01-F18): 2000
   sequences identical on both models; 20 000 sequences (323 ROMs) differ in
   8 of 646 cases, 4 ROMs on both models, each first in `fb` or `snes` after
   a mid-mode-3 SCX or SCY write and in the same frame on `dmg` (fuzz
   sequences #7903, #12472, #16329, #18935): no border-only difference.
2. New modules beside the old (`SLOPGB_SGB=port`), differential clean,
   default flipped, port deleted.
3. Save states: the SGB view's serialized state is the documented SGB state;
   keep the stream layout if the new structs hold the same data, otherwise
   one bump with a one-to-one translation. The four SGB fixtures check it.

## Specification

Written by the specification role on 2026-12-07 (task 2) from Pan Docs
(`SGB_*.md`, `Power_Up_Sequence.md`, Joypad_Input.md, `LCDC.md`), the
fullsnes chapter "SNES Cart Super Gameboy", the SGB-R/SGB-N board schematic
(`SGB-R-xx_SGB-N-xx.pdf` in the evidence cache), the SameSuite `sgb/`
sources and oracle runs. No code under `crates/` was read. Row tables:
[sgb-hle/samesuite-sgb.tsv](sgb-hle/samesuite-sgb.tsv) (the 32 SameSuite
rows) and [sgb-hle/oracle-probes.tsv](sgb-hle/oracle-probes.tsv) (every
probe; ids such as R14 or C29 below refer to it).

### How the probes were run

Each probe is a 32 KiB ROM assembled with rgbds, header unlocked (`$146` =
`$03`, `$14B` = `$33`, checksums fixed), run as
`~/.cache/slopgb-oracle/obs_trace <rom> sgb <frames>` (and `sgb2` where
stated). The screen is one tile repeated over the whole map, each pixel row
holding shades 0,0,1,1,2,2,3,3, BGP `$E4`, LCDC `$91`, so every 8×8 cell and
every line shows all four colours of its palette. P1 is written with
`ld a, n` / `ldh [$00], a`, five M-cycles apart. Observables: the final
`fb` hash and the 144 line hashes; P1 values read by the CPU, taken from
`--dump <frame>` records (`M … r FF00 xx`). A state is identified by
equality with a canonical ROM that reaches the predicted state through
other commands: a full 360-cell ATTR_CHR for an attribute map, PAL01 plus
PAL23 for four palettes. Notation in the tables: `P(…)` a packet (start
`w:00,30`, per bit `w:10,30` for 1 or `w:20,30` for 0, stop `w:20,30`),
`P1(…)` with a 1 in the stop slot, `P-(…)` with no stop slot, `w:` raw P1
writes in hex, `R` a P1 read, `I` the pulse `w:10,30`, `Mv` an MLT_REQ
packet with byte 1 = v, `Wn` a wait for n VBlank starts, `PRE` PAL01 and
PAL23 with four distinct palettes, `PAL01'` a second PAL01 with other
colours.

### Hardware structure

The board schematic (sheet 1) wires the Game Boy SoC to the ICD2 through
P10-P15, LD0, LD1, CP, ST, CPL and S only, and the ICD2 to the SNES bus
through A0-A3, A11-A15, A22 and D0-D7. So the Game Boy reaches the SNES
through exactly two channels: the two joypad select lines P14 and P15
(JOYP bits 4 and 5, SoC outputs), and the LCD pixel stream. The ICD2 in turn
drives P10-P13, the joypad inputs. fullsnes gives the ICD2's SNES-side view:
a 16-byte packet buffer (`$7000-$700F`) with a "new packet available" flag
(`$6002` bit 0), a player-count field (`$6003` bits 4-5: 0, 1, 3 = one, two,
four players), four controller registers (`$6004-$6007`), and four
character-row buffers of 320 bytes that the ICD2 fills from LD0/LD1 already
arranged as 2-bit-plane tiles (`$6000`, `$6001`, `$7800`). Everything above
those registers (counting the packets of a command, the commands, the
colours, the mask and the border) is the SNES BIOS program, which the HLE
replaces.

The specification keeps that split, because it is the hardware's:

| Part | Hardware | Holds |
|---|---|---|
| Receiver | ICD2, clocked by changes of P14/P15 | receive state, bit count, 16-byte shift buffer |
| Player select | ICD2 | player index, player-count field, the P10-P13 drive |
| Command processor | SNES BIOS (software) | the pending multi-packet command, palettes, attribute map, system palettes, attribute files, mask, border data |
| Composite | SNES PPU under the BIOS | the coloured lines, the output picture, the border |
| Capture | ICD2 row buffers read by the BIOS | one 4 KiB transfer per `_TRN` command |

The alternative the plan's Design section names (one state machine whose
packet count comes from the header byte) folds the BIOS's packet counting
into the receiver. The ICD2 latches 16 bytes and raises one flag; it has no
notion of a header or of a packet count (fullsnes `$6002`, `$7000`), so the
count belongs to the command processor, and the receiver does not know which
packet of a command it is receiving.

### Receiver

The lines are `(P14, P15)` = (JOYP bit 4, bit 5) as last written; only those
two bits of a write matter (R30). The four levels are Space `(1,1)`, Start
`(0,0)`, Data0 `(0,1)` (P14 low) and Data1 `(1,0)` (P15 low), as Pan Docs
`SGB_Command_Packet.md` assigns them. The receiver is either Waiting (at
power-on and after every stop slot) or Receiving with n bits taken
(0 ≤ n ≤ 128), and either free or held: taking a level holds it, and only
the lines at Space free it (free at power-on).

| State | Write | Effect |
|---|---|---|
| any | the lines become Space | free |
| held | any other write | none |
| Waiting, free | the lines become `(0,0)`, from any level | Receiving, n = 0; held |
| Waiting, free | a data level | none (the receiver stays free) |
| Receiving, free | Start | n = 0; held (the oracle also drops the pending multi-packet command if n ≥ 1; not kept, see [De-bias](#de-bias-rom-source-analysis)) |
| Receiving, free, n < 128 | Data | bit n of the buffer = 1 for Data1, 0 for Data0 (byte n / 8, bit n mod 8: LSB first); n + 1; held |
| Receiving, free, n = 128 | Data0 | the 16 bytes go to the command processor; Waiting; held |
| Receiving, free, n = 128 | Data1 | the bytes are discarded; Waiting; held (the oracle also drops the pending command; not kept) |

While Receiving every level taken holds the receiver, so "free" there is
"the previous write was Space": a level is taken on the write that leaves
Space and on no other.

The mechanism in hardware terms: a set-reset latch, set by taking a level
and reset by both lines high, lets the receiver take one level per pulse.
While Receiving a level is taken at the instant the line pair leaves Space,
that is on the edge of "either line low" (a NAND of the two lines), into a
two-bit latch decoded as start, 0 or 1; a 7-bit counter and a 128-bit shift
register take the data, and the 129th level is compared with 0. Why this
structure: taking
every change would take bits on Data1 → Data0 and Data0 → Data1 and on
leaving Start, and R14, R15, R17 and R18 show it does not; taking the return
to Space would not accept a stop slot held low, and R16 does. While Waiting
the receiver takes only Start, as a level: a data level is not taken, the
latch stays free, and Data → Start starts (R23-R28); the stop slot is taken,
so a start written straight after it with no Space between is not, however
long the lines stay low (R32). The oracle saves the latch (R33), so the hold
is state, not a by-product of comparing old and new levels. It agrees with
Pan Docs' note that pulses and spaces of two M-cycles are received. The
ICD2's internals are not documented (no die image is in the evidence set),
so this is the structure the rows force, not one read from silicon.

So a start is "both lines low" taken while free: while Waiting from Data as
well as from Space (R23-R28) but not from the stop slot's own level (R32);
while Receiving only on leaving Space (R19, R20, R29). Pan Docs documents
only the start from Space ("setting JOYP bits 4 and 5 both to 0; this will
reset and start the ICD2 packet receiving circuit"); which other
transitions start a packet is oracle only.

The drop of the pending command on a start after one or more bits (A10-A13,
A17; not after zero bits, A14, A16) and on a 1 in the stop slot (A09) is
oracle only, and the hardware structure argues against it: the BIOS sees
only completed packets through `$6002`, so it cannot know that a malformed
one was abandoned. A hardware run could show either that the pending command
keeps counting (the malformed packet is invisible) or the oracle's drop. The
implementation follows the structure and keeps the command
([De-bias](#de-bias-rom-source-analysis), with the probe ROM that settles it).

### Player select

State: player index i (0-3) and mode F (0-3, the ICD2's player-count field),
both 0 at power-on.

- Every write that takes P15 from 0 to 1 sets i = (i + 1) AND F, whatever
  the receiver is doing (Pan Docs `SGB_Command_Multiplayer.md`: the next
  joypad is selected when P15 goes from low to high). A packet's own rises
  count: one for the start, one per 1 bit (the P15_rises column of
  `samesuite-sgb.tsv`). Whether the rise or the fall advances the index is
  not observable without input on players 2-4; Pan Docs says the rise.
- When an MLT_REQ completes (at its last packet's stop slot), with
  F' = byte 1 AND 3 (M10-M13): i = (i + 1) AND 2 if F' = 2, otherwise
  i = i AND F'; then F = F'. A rise just after the stop slot already counts
  in the new mode (M01), and the rises inside the MLT_REQ packet count in
  the old one (`command_mlt_req` row 1).
- A P1 read with both lines high returns `$F` − i in bits 0-3 (Pan Docs
  table: `$xF`, `$xE`, `$xD`, `$xC` for players 1-4). With a line low it
  returns controller i's buttons or directions (Pan Docs; fullsnes
  `$6004-$6007`); the oracle has no input for players 2-4, so that is
  unobserved here.
- On a locked cart there are no packets and no increments (M17).

"AND F" rather than "modulo the player count": Pan Docs states the AND, and
`command_mlt_req` rows 10-13 (entering two players from index 1, 2, 3, 0
gives 1, 0, 1, 0) pin it. Mode 2 is undocumented (Pan Docs lists 0, 1 and 3;
fullsnes the same). `command_mlt_req` rows 16-19 give the full table of the
entry into mode 2 from four players (index 1, 2, 3, 0 → 2, 2, 0, 0), which is
(i + 1) AND 2 and nothing else; rows 5 and 20-24 show the increments inside
mode 2 follow the general rule ((i + 1) AND 2 keeps 0 and 2). The
SameSuite comment "glitched player 3" is that table. Where the extra
increment comes from (the BIOS's handler or the ICD2) is not knowable from
the rows. The entry from two players (M15, M16) and the exit from mode 2
keeping the stored index (M02-M06) are oracle only.

### Command processor

Packet assembly. With no command pending, a delivered packet's byte 0 is the
header h: command c = h >> 3, packet count L = h AND 7, with 0 counting as 1
(A04), and L = 1 whenever (h AND `$F1`) = `$F1` (A05, A06). With a command
pending, the packet is its next packet, whatever its byte 0 is (A07). The
command runs when its L-th packet arrives; there is no timeout (A03). Every
code honours L (A08). The command sees 16 × L received bytes, header at
byte 0; a data set runs only if all its bytes were received, so nothing from
an earlier command is ever read (C09-C11, C14, C22). On a locked cart (header
`$146` ≠ `$03` or `$14B` ≠ `$33`, Pan Docs `SGB_Unlocking.md`) nothing is
processed (U01).

The single-packet rule: Pan Docs `Power_Up_Sequence.md` says the SGB boot
ROMs send the cartridge header as six packets with header bytes `$F1`, `$F3`,
`$F5`, `$F7`, `$F9`, `$FB` and wait four VBlanks after each. `$F3` reads as
command `$1E` with three packets; for the six to arrive as six commands each
must count as one packet. That fixes the six documented headers; the mask
`$F1` (so `$FD` and `$FF` are single too, and `$F2`, `$FA`, `$E3`, `$D2` are
not) is oracle only. Commands `$1E` and `$1F` do nothing (Pan Docs
SGB_Command_Undocumented.md).

Commands (byte numbers from the header = byte 0; "cell" = one of the 20×18
character positions; colours are little-endian RGB555, Pan Docs
`SGB_Color_Palettes.md`):

| Code | Name | Behaviour | Source |
|---|---|---|---|
| `$00`-`$03` | PAL01, PAL23, PAL03, PAL12 | bytes 1-2 become colour 0 of all four palettes (the last written wins, C23); bytes 3-8 colours 1-3 of the first palette, bytes 9-14 of the second; pairs (0,1), (2,3), (0,3), (1,2) (C24) | Pan Docs `SGB_Command_Palettes.md`, `SGB_Color_Palettes.md` "Color 0 Restriction" |
| `$04` | ATTR_BLK | byte 1 = N; set k at bytes 2 + 6k … 7 + 6k, applied in order. ctrl = byte 0 AND 7 (C02); palettes in = byte 1 AND 3, line = bits 2-3, out = bits 4-5 (C03); x1, y1, x2, y2 = bytes 2-5 AND `$1F` (C05, C06). box = x1 ≤ x ≤ x2 and y1 ≤ y ≤ y2 (an inverted range is empty, C04); border = box cells with x ∈ {x1, x2} or y ∈ {y1, y2}; inside = box minus border; outside = not box. ctrl 1: inside and border ← in; ctrl 4: outside and border ← out; any other ctrl: bit 0 inside ← in, bit 1 border ← line, bit 2 outside ← out (ctrl 5 leaves the border, C01) | Pan Docs `SGB_Command_Attribute.md` |
| `$05` | ATTR_LIN | byte 1 = N; set k = byte 2 + k: line = bits 0-4, palette = bits 5-6, bit 7 = 1 a row, 0 a column; a row ≥ 18 or a column ≥ 20 does nothing (C13); later sets win (C12) | same |
| `$06` | ATTR_DIV | byte 1: bits 0-1 below/right, 2-3 above/left, 4-5 the line, bit 6 = 1 divides rows, 0 columns; d = byte 2 AND `$1F` (C17); cells with coordinate < d, = d, > d take above/left, line, below/right (C16) | same |
| `$07` | ATTR_CHR | x = byte 1, y = byte 2, N = byte 3 + 256 × byte 4, style = byte 5 AND 1 (C21); cells from byte 6, four per byte, bits 7-6 first; each written at (x, y), then style 0 steps x (x = 20 → x = 0, y + 1), style 1 steps y (y = 18 → y = 0, x + 1); stops after N cells, at the end of the received bytes, or at the first position off the grid, the start included (C19, C20, C22) | same |
| `$08`, `$09`, `$0F`, `$10`, `$12` | SOUND, SOU_TRN, DATA_SND, DATA_TRN, JUMP | handed to the SNES-side queues, which stay as they are; nothing observable in this oracle (C44) | Pan Docs `SGB_Command_Sound.md`, `SGB_Command_System.md` |
| `$0A` | PAL_SET | palette p (0-3) colours 1-3 ← system palette ID_p, ID_p = bytes 1 + 2p, 2 + 2p little-endian AND `$1FF` (C25, C26); colour 0 of all four ← system palette ID_0's colour 0 (C27); byte 9 bit 7: apply attribute file (byte 9 AND `$3F`) if < 45; bit 6: cancel the mask (C29, C38) | Pan Docs `SGB_Command_Palettes.md` |
| `$0B` | PAL_TRN | capture → system palettes, 512 × 4 colours, palette n colour k at byte 8n + 2k | same |
| `$0C`, `$0D`, `$0E`, `$19` | ATRC_EN, TEST_EN, ICON_EN, PAL_PRI | no observable effect; ICON_EN bit 2 does not suppress later packets (C43) | Pan Docs `SGB_Command_System.md`, `SGB_Command_Palettes.md` |
| `$11` | MLT_REQ | [Player select](#player-select) | Pan Docs `SGB_Command_Multiplayer.md` |
| `$13` | CHR_TRN | capture → border tiles `$00-$7F` (byte 1 bit 0 = 0) or `$80-$FF` (= 1); byte 1 bit 1 (BG/OBJ) has no documented effect | Pan Docs `SGB_Command_Border.md` |
| `$14` | PCT_TRN | capture → border map (`$000-$6FF` 32×28 entries, `$700-$73F` the 29th row) and palettes 4-6 (`$800-$85F`) | same |
| `$15` | ATTR_TRN | capture → attribute files: 45 × 90 bytes from offset 0; file n row r = bytes 90n + 5r … + 4, cell 0 in bits 7-6 (C30) | Pan Docs `SGB_Command_Attribute.md` |
| `$16` | ATTR_SET | n = byte 1 AND `$3F`; n < 45: attribute map ← file n (C30-C32); bit 6: cancel the mask, also when n ≥ 45 (C37) | same |
| `$17` | MASK_EN | mask = byte 1 AND 3 (C36) | Pan Docs `SGB_Command_System.md` |
| `$18` | OBJ_TRN | no observable effect (C42) | Pan Docs SGB_Command_Prototype.md |
| `$1A`-`$1F` | none | no effect | Pan Docs SGB_Command_Undocumented.md; fullsnes |

Power-on state: no command pending; the attribute map, the system palettes
and the attribute files all 0 (C46, C28, C37); mask 0; the screen
palettes are the default palette (kept code).

### Capture

A `_TRN` transfer is 4096 bytes taken from the picture the PPU outputs, in
character rows of 20 tiles × 16 bytes, rows 0-11 whole and the first 16
tiles of row 12. A tile's pixel row r gives byte 2r (bit 0 of each pixel's
shade, leftmost pixel in bit 7) and byte 2r + 1 (bit 1). The shade is the
2-bit value after BGP or OBP: with BGP `$1B` the transfer is the bitwise
complement of the `$E4` one (X01). With tiles `$00-$FF` shown in order and
BGP `$E4`, the 4096 bytes equal VRAM `$8000-$8FFF` (C25, C30; Pan Docs
`SGB_VRAM_Transfer.md`; fullsnes `$7800`). Every `_TRN` command gets its own
transfer: two in flight both land, each with the rows it saw (X03, X04).
Which frames and rows a transfer reads is the capture clock's, which this
plan keeps (X02 records what the oracle does).

### Composite

- A pixel of shade s in cell (x / 8, y / 8) takes colour 0 (shared) if
  s = 0, else colour s of the palette the attribute map gives the cell (Pan
  Docs "Translation of Grayshades into Colors").
- Line y takes the palettes, colour 0 and attribute map as they are when its
  mode 3 ends: a command whose stop slot falls in line 50's mode 3 colours
  line 50, one in its mode 0 colours from line 51 (T01, T02).
- At each VBlank start (LY = 144) the output picture is chosen by the mask
  at that instant, for the whole frame (T03, T04, T06): 0 the 144 coloured
  lines; 1 the previous output picture again, colours included (a black or
  colour-0 picture stays that, T05, C39-C41); 2 all `$0000` (black); 3 all
  the shared colour 0 as it is then (C35).
- The border (Pan Docs `SGB_Command_Border.md`, `SGB_Functions.md`; fullsnes):
  a 256×224 SNES screen with the 160×144 picture at (48, 40); 32×28 map
  entries of 16 bits (bits 0-7 tile, 8-9 "use 0", 10-12 palette, 13 priority,
  14 X flip, 15 Y flip); tiles 32 bytes of 4 bits per pixel (planes 0-1
  interleaved by row, then planes 2-3); colour 0 transparent, showing the
  backdrop. The oracle's `fb` is the 160×144 picture and does not change with
  a border (C45); its `border=` hash (the `--sgb` build) is the bordered frame.
- The border cross-fade (kept code, `FADE_LEN` frames from the surface shown
  to the new composite) restarts at the first frame boundary (LY = 144) after
  any CHR_TRN or PCT_TRN capture lands: at its window's end or run early by
  the next `*_TRN` command (F07), either half alone, before the other half has
  landed (the built-in border still shows, so only the inset moves: F01-F03),
  and again for a repeated half (F15, F17, F18). No other capture fades
  (F09-F13). The command's arrival does not start it: a fade from there
  starts one frame boundary early on every border row. Pan Docs
  `SGB_Command_Border.md` has
  the SNES program "fading out the border's palette" while it processes
  packets; which packets is oracle only.

### Constants

In "Bracketed by", the rows before the slash hold one side of the value and
the rows after it the other.

| Constant | Value | Bracketed by | Status |
|---|---|---|---|
| Data bits per packet | 128, then one stop slot | R01 (128 + stop 0 accepted) / R03 (128, no stop: not), R31 (127 + a 0: not) | Pan Docs; two-sided |
| Stop slot value | 0 accepts, 1 discards | R01 / R02 | 0 documented; the discard two-sided, oracle only |
| Packet count field | h AND 7, 0 → 1 | A01, A02 (2 counts two) / A04 (0 counts one) | 1-7 documented; 0 oracle only |
| Single-packet headers | (h AND `$F1`) = `$F1` | A05 (`$F1`, `$F3`, `$FB`, `$FD`, `$FF` single) / A06 (`$F2`, `$FA`, `$E3`, `$D2` counted) | six headers documented; the mask oracle only |
| Bits before a start drops the pending command | 1 | A12 (1 bit drops) / A14, A16 (0 bits keep) | oracle only; not kept: no start drops it ([De-bias](#de-bias-rom-source-analysis)) |
| MLT_REQ field | byte 1 AND 3 | M10, M11, M13 / M12 | 0, 1, 3 documented; the mask oracle only |
| Joypad ID | `$F` − i | `command_mlt_req` rows 7-9 (FE, FD, FC) | Pan Docs + SameSuite |
| Mode-2 entry | (i + 1) AND 2 | `command_mlt_req` rows 16-19 (all four i) | SameSuite, two-sided |
| Grid | 20 × 18 cells | C13 (column 20, row 18 ignored), C19, C20 / C12 (columns ≤ 19, rows ≤ 17 apply) | Pan Docs; two-sided |
| ATTR_BLK, ATTR_DIV coordinate mask | `$1F` | C05, C17 (40 → 8, 36 → 4) / C06, C16 (25, 30 literal) | oracle only |
| ATTR_BLK ctrl mask | 7 | C02 (`$09` = 1, `$F4` = 4) | oracle only (Pan Docs: "bits 3-7 zero") |
| ATTR_BLK palette mask | `$3F` | C03 | oracle only |
| Attribute files | 45 (`$00-$2C`) | C30, C29 (44 applies) / C31, C29 (45 ignored) | Pan Docs; two-sided |
| Attribute file number mask | `$3F` | C32 (`$85` = 5) / C31 (`$7F`, `$FF` = `$3F`, ignored) | oracle only |
| System palette ID mask | `$1FF` | C25 (511 is its own palette) / C26 (`$FE00` set changes nothing) | 512 documented; the mask oracle only |
| MASK_EN mask | 3 | C36 (4 = 0, 5 = 1, 6 = 2) | oracle only |
| ATTR_CHR style mask | 1 | C21 (2 = 0, 3 = 1, `$FF` = 1) | oracle only |
| Line colouring instant | end of mode 3 | T01, T02 (mode 3 of line 50 → line 50; mode 0 → line 51) | oracle only |
| Mask sampling instant | VBlank start | T06 (stop at LY 143 counts for the output at the next LY 144; stop at LY 144 not for the one just made) | oracle only |

### Evidence

| Behaviour | Evidence | Status |
|---|---|---|
| Levels, start, LSB-first bits, stop 0 | Pan Docs `SGB_Command_Packet.md`; R01 | documented |
| Sampling on leaving Space only | R13-R20 | oracle only (two-sided over the rows) |
| Level start while Waiting; no start after a stop slot until Space | R23-R29, R32, R33 | oracle only |
| Stop 1 discards; no stop, no delivery | R02-R04, R21, R22 | oracle only |
| Packet count from the header, no timeout | Pan Docs packet format; A01-A03, A08 | documented, pinned by the oracle |
| Length 0 = 1 | A04 | oracle only |
| Single-packet rule | Pan Docs `Power_Up_Sequence.md` (six headers); A05-A07 | the six documented; the mask oracle only |
| Pending command dropped by a malformed packet | A09-A17 | oracle only; the structure argues against it, and the implementation keeps the command (De-bias) |
| Player index on P15 rise, AND with the mode | Pan Docs; SameSuite 32 rows | pinned (SameSuite verified on hardware) |
| Mode-2 entry and increments | SameSuite `command_mlt_req` rows 4, 5, 16-24 | pinned |
| Mode-2 entry from 2 players, exit from mode 2 | M02-M06, M15, M16 | oracle only |
| MLT timing at the stop slot | `command_mlt_req` row 1; M01 | pinned one side, oracle the other |
| Locked cart | Pan Docs `SGB_Unlocking.md`; U01, M17 | documented |
| PAL01-PAL12, shared colour 0 | Pan Docs; C23, C24 | documented |
| PAL_SET colour 0 from palette 0's ID | C27 | oracle only (Pan Docs silent) |
| PAL_SET, ATTR_SET flags | Pan Docs; C29, C31, C32, C37, C38 | documented; the masks oracle only |
| ATTR_BLK, ATTR_LIN, ATTR_DIV, ATTR_CHR fields | Pan Docs; C01, C12, C16, C18 | documented |
| ATTR_CHR stops at the grid edge (Pan Docs: wraps to the next row or column, silent at the end) | C19, C20 | oracle only |
| Sets limited to received bytes | C09-C11, C14, C22 | oracle only |
| Capture = post-BGP shades as 2bpp tiles | Pan Docs `SGB_VRAM_Transfer.md`; fullsnes `$7800`; X01, C25, C30 | documented |
| One capture per `_TRN` command | X03, X04 | oracle only |
| Line-granular colouring | T01, T02 | oracle only |
| Mask per output frame; held = last output | T03-T06, C39-C41 | oracle only |
| Mask values | Pan Docs `SGB_Command_System.md`; C33-C36 | documented |
| ICON_EN bit 2 suppresses packets | Pan Docs | contradicted by the oracle (C43) |
| OBJ_TRN masks the bottom row | Pan Docs | contradicted by the oracle (C42) |
| SGB keeps the picture while the LCD is off | Pan Docs `LCDC.md`, MASK_EN tip | contradicted by the oracle (T07: white); PPU path, not this plan |
| Border format | Pan Docs; fullsnes | documented; unobservable here |
| Cross-fade on every CHR_TRN / PCT_TRN capture that lands | F01-F18; Pan Docs `SGB_Command_Border.md` (a border palette fade during packet processing) | oracle only (two-sided over the rows) |
| Map bits 8-9, palettes outside 4-6, priority, backdrop colour, the 29th row | Pan Docs (29th row); SameBoy only for the rest | unobservable here |

### Oracle-only behaviours and what would settle them

| Behaviour | What would settle it |
|---|---|
| Sampling only on leaving Space; level start while Waiting; the hold after a stop slot | an SGB run of a ROM sending R14-R20, R23-R29 and R32 style sequences, then a visible PAL01 |
| Stop 1 discards; length 0 = 1; the `$F1` mask | an SGB run: P1(PAL01) then nothing; a length-0 PAL01; `$FD`/`$F2` headers before a PAL01 |
| Drop of the pending command on a malformed packet | an SGB run: a 2-packet ATTR_BLK's first packet, a malformed packet, then a PAL01 (both outcomes are visible), or [sgb-hle/pending-cut.asm](sgb-hle/pending-cut.asm), which reads the outcome back through MLT_REQ |
| Mode-2 entry from 2 players and exit | MLT_REQ reads on an SGB, extending `command_mlt_req` with M02-M06, M15, M16 |
| Field masks (coordinates, ctrl, palette byte, file number, ID, MASK_EN, style) | per-command SGB runs with the high bits set |
| PAL_SET colour 0 source | a PAL_SET of four system palettes with different colour 0 on an SGB |
| ATTR_CHR at the grid edge; sets past the received bytes | ATTR_CHR from (15, 17), and an ATTR_BLK with N larger than its packets hold, on an SGB |
| Line-granular colouring, per-frame mask, held picture | none on hardware: the SNES shows frames a frame or more late and through its own buffers, so these are the emulator's choices; the oracle is the reference |
| Border details | the plan's task 1 (a bordered-frame observable in the oracle), then an SGB photo of a border with those bits set |
| ICON_EN bit 2, OBJ_TRN, LCD-off picture | the oracle departs from Pan Docs; keeping the oracle's behaviour is the gate, changing it is a separate decision |
| Which captures start the border fade, and when | an SGB video capture of F01, F03, F04 and F09: a fade per border half, none for PAL_TRN (the fade's length and curve too) |

### Test-ROM families

- SameSuite `sgb/command_mlt_req` (24 rows) and
  `sgb/command_mlt_req_1_incrementing` (8 rows): the receiver and player
  select laws above predict every row (`samesuite-sgb.tsv`, replayed by a
  model of this specification), and the oracle produces the same values on
  `sgb` and `sgb2`. No row is unpredicted.
- mooneye `boot_regs-sgb`, `boot_regs-sgb2`, `boot_hwio-S`, `boot_div-S`,
  `boot_div2-S`: post-boot state. This specification touches only
  `boot_hwio-S`'s `$FF00` row (`$FF`: the ID nibble `$F` at index 0; the
  cartridge is locked, `$146` = `$00`). The oracle passes all of them on
  `sgb` and `sgb2` (Fibonacci registers in the `--dump` step records).

### Against the plan's evidence map

The gaps it lists stand, now measured: the stop-bit discard (R02) and the
`$F1` rule (A05, A06) are oracle only; the border's bits 8-9 and backdrop are
not observable with this oracle. Added to the open list: the drop of a
pending command, the level start while Waiting, ICON_EN, OBJ_TRN, the LCD-off
picture, line-granular colouring and the per-frame mask. The Design
section's receiver ("packet count taken from the first packet's header
byte") moves the count to the command processor, as above.

## Implementation (as built)

Written by the implementation role on 2026-12-07 from the specification,
Pan Docs and oracle runs; no port text read. Tasks 3-5 in one change:
`joypad.rs` (`Receiver`, `SgbPort`: receiver, player select, command
assembly, mailbox) and `ppu/sgb/hle.rs` with `hle/{palettes, attributes,
capture, composite}.rs`; tests in `joypad_tests.rs` and `ppu/sgb/hle_tests.rs`.

Choices the specification left open, all unobservable in the oracle's
picture or settled by oracle state files:

| Item | Choice | Status |
|---|---|---|
| A start clears the 16-byte buffer | Pan Docs: a start "will reset" the receiver | the oracle's saved buffers agree byte for byte |
| Power-on screen palettes | `POWER_ON_PALETTE`, the grey ramp | oracle only (its saved palettes) |
| Only a `_TRN` command runs a pending capture early | a PAL_SET straight after a PAL_TRN reads the old system palettes | oracle only |
| SOUND / DATA_SND queues | `SNES_QUEUE` = 64, oldest dropped (100 commands keep the newest 64) | oracle only |
| Character rows kept with no reader | `CHAR_ROW_BUFFERS` = 4, the ICD2's row buffers | fullsnes; unobservable |
| Border | over the picture (Pan Docs "will cover the Game Boy window"); backdrop = shared colour 0 ("Color 0 Restriction"); tiles past $FF draw nothing; palette number AND 3 (4-7 are the uploaded four; `enhanced_game_border_loads_and_renders_end_to_end` draws with 0) | unobservable here |
| The game's border shows and snapshots | once both CHR_TRN and PCT_TRN have landed | border-identical to the oracle (F01-F18, the fuzz) |
| The border cross-fade starts | on every CHR_TRN or PCT_TRN capture that lands (`run_pending_transfer`; test `every_border_capture_lands_with_a_fade`) | F01-F18 two-sided; fixed 2026-12-08, the first version waited for both halves |
| A border installed from a user BIOS (`install_border`) | starts a cross-fade, as a border transfer does (`docs/hardware-state/sgb.md`, Boot intro & cross-fade) | unobservable: `obs_trace` takes no BIOS, the BIOS border locator finds nothing, and the fade draws only on the border surface (a CHR_TRN + PCT_TRN run and the same run with no-op headers give the same 40 frames of picture and line hashes, oracle and this tree, `sgb` and `sgb2`) |

Save state: the SGB portions keep their layout, recovered from oracle
`--save-at` files (probe ROMs diffed field by field). Joypad port: a
112-byte command buffer (assembled packets, then the packet being
received), its `u16` bit index, two bytes this port does not need (0 and 0), the
receiver's latch (1 free, 0 held: R33), receiving, waiting for the stop
slot (the oracle leaves it 1 after a bad stop, which the reader ignores), the player count 1-4, the player, then from v8 a `u8` mailbox
count and its packets. View: 16 `u32` palette colours, the 360-byte
attribute map, the mask, 23 040 shades, the pending capture as an optional
`u8` (`Transfer`'s tags 0-7), the `u32` capture window (v9 on), system
palettes, attribute files, border tiles, the 2176-byte map, the two landed
flags, the OBJ / SOU / DATA seams as optional 4 KiB blocks, DATA_SND
(`u32` count, each `u32` length + bytes), SOUND (`u32` count, 4 bytes each),
the four flags, JUMP as an optional `u32`. The v4, v7, v9 and v10 SGB
fixtures load and run on.

Differential (the trace carries the picture, P1 reads and state files, not
the border surface): 161 fuzz ROMs of random valid, cut and malformed
packets, multi-packet commands, `_TRN` transfers with BGP flips, raw P1
writes and reads, each on `sgb` and `sgb2`, trace-identical to the oracle
and state-identical apart from port bytes the reader ignores; 122 oracle
states saved at random instants of 61 of them load and trace on
identically for 20 frames. After the R32 fix: the R32 probe ROMs (29, both
models), 250 further fuzz ROMs whose packets are followed half the time by
0-3 raw writes with no Space first, trace-identical on `sgb` and `sgb2`;
in the oracle's states saved after each of R33's 1050 writes the port's
portion (buffer, index, the three bytes, flags, players, mailbox count)
equals this tree's but for that stop-slot byte after the bad stop; oracle states saved at
the stop slots of R32 and R33 and at 240 random instants of the fuzz ROMs
load and trace on identically.


### Clean-room record

Specification (f681dbfc) and implementation (dcdf785a) ran as separate sandboxed sessions; their transcripts show reads only inside their own clones, the evidence cache, the SameSuite and mooneye sources and runs of the oracle, with no access to the ported receiver, commands or composite, their history or any emulator source tree. The implementer's base (the preparation branch at f681dbfc) carried no upstream quote in the code it kept. It did carry upstream function names and port hints in this plan's inventory (`command_ready`, `load_attribute_file`, the even-count gate, the `0x300` skip, `table[checksum % len]`), the port's 16-packet mailbox cap in a kept joypad test, and the save stream's tail order in the kept `SgbView` fields. Of these, only the cap and the title-table index reached the new code, the index without the port's 8-bit wrap. The save-state layout was recovered from oracle state files and is the port's, field for field. The structures follow the specification, not the port or SameBoy `sgb.c`: a receiver that samples when the lines leave Space, a player-count field ANDed into the player index, packet assembly outside the receiver, and a tile-number range check in place of the `0x300` skip. The coincidences are those the command tables force: the PAL pairings, the Pan Docs command names, the `$F1` mask, `entry >> 10 & 3` and the SNES 4bpp plane layout. The audit (2026-12-07) found no copied expression, comment or test. It found one divergence from the oracle (a start written straight after the stop slot, with no return to Space, opens a packet in the new receiver but not in the oracle) and a BIOS border install that does not cross-fade. Verdict PASS-WITH-CHANGES, the changes being this record, the receiver's probe row and fix, and the install fade.

A second sandboxed implementation session (5c5ee161) made both changes. The receiver now holds a latch that takes one level per pulse and releases at Space, derived from the oracle's saved states after each of 1050 writes (probe rows R32, R33); 250 new fuzz ROMs and 330 loaded states match the oracle on sgb and sgb2. The BIOS border cross-fade cannot be observed through the oracle (no BIOS load, no border surface in the trace), so the session followed the kept `docs/hardware-state/sgb.md`, which describes the replaced code's behaviour: a recorded exposure, limited to that one flag.

Task 6 is done (the port was deleted by the enforced clean room; the remaining comments, `docs/hardware-state/sgb.md` and the two capture ROM specs are written). Task 1 (SGB observables in the oracle trace, sgb_fuzz_matches_oracle) is open, so this plan is not yet marked replaced.

### De-bias: ROM-source analysis

Written by an implementation session on 2026-12-08: every oracle-only item
above, checked against the test ROMs that could pin it. Method: each item
switched off or changed in a scratch copy (environment-switched mutations,
one build), the gbtr census of the functions that run SGB models diffed
against an unmodified census of this tree (7202 `pass` rows and the two
`demo` self-test rows).

**What the census can see.** Exactly two ROMs in the bundles unlock SGB
functions (header `$146` = `$03`, `$14B` = `$33`, scanned over all 4625
ROMs): same-suite `sgb/command_mlt_req.gb` and
`sgb/command_mlt_req_1_incrementing.gb`, both run on `Sgb` by
`same_suite_breakpoint_matrix`. Every other SGB-model row (188 wilbertpol,
130 mooneye2022, of 320 `[Sgb]`/`[Sgb2]` rows) runs a locked cart, so it
has no packet port, only the view's colouring, and every SGB-model row is
judged on CPU registers (the Fibonacci signature); `golden_fingerprint` runs
`Dmg` and `Cgb` only. Two reachability probes in the scratch build make this
exact: panicking whenever a command reaches the view (`SgbView::sgb_command`)
leaves the census unchanged (and fails `sgb_boot_rom_converges_to_post_boot`
at once, so it does fire when reached), and panicking on any delivered packet
whose header is not `$89` leaves it unchanged. So no census row executes any
command other than MLT_REQ, and no row looks at an SGB picture. A positive
control: dropping the `+ 1` of the mode-2 entry fails `command_mlt_req`.

**What the two ROMs measure** (`~/.cache/slopgb-test-rom-src/SameSuite/sgb/`).
`SendSgbPacket` writes P1 `$00,$30` (start), `$10,$30` or `$20,$30` per bit,
`$20,$30` (stop): Space between every level, no malformed packet. Every
packet is `$89, v, 0 × 14` (MLT_REQ, one packet, v = 0-3). After each packet
`SgbWait` spins 7000 × 10 M-cycles (about four frames, the wait Pan Docs
"Command Packet Transfers" recommends); `Increment` is `$10,$30`, one P15
rise; results are P1 reads with `$30` written. `command_mlt_req` (24 reads)
chains MLT_REQ 0-3 and increments; `_1_incrementing` (8 reads) sends raw
`$10`/`$20`/`$00` sequences after one MLT_REQ 1. The expected values are the
ROMs' `CorrectResults` tables; SameSuite's purpose is documenting hardware
behaviour, and the bundle's howto lists no verifying device for the non-apu
tests; Pan Docs "SGB Command $11" states the AND rule and the P15 rise from a
separate hardware test ROM. Replayed by hand, they pin:

- the index advances on every write that takes P15 from 0 to 1, whatever P14
  or the receiver does: `_1_incrementing` row 3 (`$10,$20,$30`, the rise on
  `$20`) and row 4 (`$10,$20,$10,$30`, two rises, so not "on the return to
  Space");
- entering modes 0, 1, 3 gives i AND F (`command_mlt_req` rows 1-15),
  entering 2 from four players gives (i + 1) AND 2 for all four i (rows
  16-19), and mode 2 holds the index (rows 20-24);
- the packet's own rises (start and each 1 bit: five for `$89,$01`, six for
  `$89,$03`, as the ROM's comments count) are counted in the old mode (rows
  10-13, 15-19): the mode takes effect after the packet's last rise and
  before the next `Increment`, about 70 000 M-cycles later;
- the ID read `$F` − i (rows 7-9).

| Item | Mutation: rows that fail | What the ROM source exercises | How the port got there | Verdict | Change |
|---|---|---|---|---|---|
| One level per pulse, taken on leaving Space (R13-R20) | every change of level taken: none | Space between every level, so both rules read the same bits | the ported pulse decoder (inventory: "P14/P15 pulse decoder") | undecided | none |
| Start from a data level while waiting (R23-R28) | a data level holds while waiting: none | raw data/start sequences only after the last packet (`_1_incrementing` rows 3-8); nothing they open completes | the ported decoder | undecided | none |
| No start after the stop slot until Space (R32, R33) | the stop slot does not hold: none | every stop slot is followed by `$30` | the ported decoder; the latch was fitted to the oracle's saved states (R33) | undecided, oracle only | none |
| A 1 in the stop slot discards (R02-R04, R21, R22) | a 1 accepted as a 0: none | every stop slot is `$20` | the ported stop-bit check | undecided (Pan Docs: "a `0` bit must be transferred") | none |
| A cut or bad-stop packet drops the pending command (A09-A17) | never dropped: none | no multi-packet command, no malformed packet | the port assembled commands inside the receiver: one 7-packet buffer under one bit index (the stream layout above; the Design section's "packet count taken from the first packet's header byte"), so a restart off a packet boundary rewound the whole command | **artefact**: the ICD2 hands the SNES program one 16-byte buffer and one flag, "New 16-byte Packet Available", reset by reading `$7000` (fullsnes "SGB Port 6002h", "7000h-700Fh"), and a start resets "the ICD2 packet receiving circuit" (Pan Docs); the program that counts a command's packets never sees a packet that did not complete | **changed** (below) |
| Length 0 counts one packet (A04) | 0 counts two: none | header `$89` only | the ported accumulator | undecided (Pan Docs: 1-7) | none |
| Headers with `$F1` set are one packet (A05-A07) | rule removed: none; only the six documented headers: none | `$89` AND `$F1` = `$81`: never single | the ported rule | the six headers documented (Pan Docs "Power Up Sequence") and sent by this repo's boot ROM (`tests/sgb_bootrom.rs`), not by the census; the mask beyond them undecided | none |
| MLT_REQ byte 1 AND 3 (M10-M13) | byte 1 > 3 ignored: none | byte 1 is 0-3 | Pan Docs: "Multiplayer Control (0-3) (Bit0=Enable, Bit1=Two/Four Players)" | documented field width; what bits 2-7 do undecided | none |
| Mode-2 entry from two players (M15, M16), exit from mode 2 (M02-M06) | entry from mode 1 as i AND 2: none; exit keeping the index: none | mode 2 is entered only from mode 0 (index 0) and mode 3; it is left only by MLT_REQ 0 followed by another packet, whose start rise in mode 0 zeroes the index whatever the exit kept | the code has no case for either: they follow the rule rows 1-19 pin | hardware rule; the outcomes in these probes oracle only | none |
| MLT_REQ takes effect at its stop slot (M01) | applied one write later, after that write's rise: none | the rows bracket the instant between the packet's last rise and the next `Increment` (about four frames) | the HLE runs every command at its stop slot | artefact in kind: the SNES program polls for packets ("may not check for packets for 4 frames", Pan Docs warning), so the mode lands some time after the stop slot; no row fixes the latency | none |
| Command field masks: coordinates `$1F`, ATTR_BLK control 7 and palette byte, file number `$3F`, ID `$1FF`, MASK_EN 3, ATTR_CHR style 1 (C02-C06, C17, C21, C26, C31, C32, C36) | each widened or ignored past the mask, together: none | no command but MLT_REQ (view probe) | the ported command decoding | undecided: Pan Docs gives value ranges, not what larger values do | none |
| PAL_SET colour 0 from palette 0's ID (C27) | colour 0 left alone: none | none | the port | undecided | none |
| ATTR_CHR stops at the grid edge; sets read only received bytes (C19-C22, C09-C11, C14) | wraps; sets padded with zeros: none | none | the port | undecided | none |
| One capture per `_TRN`; only a `_TRN` runs a pending capture early (X03, X04) | a later `_TRN` supersedes; every command runs it: none | none | the HLE runs commands at their stop slot and keeps one pending capture | artefact in kind (the SNES program reads the screen on its own schedule); undecided | none |
| Line-granular colouring, mask at VBlank start, held picture (T01-T06, C39-C41) | colouring off; mask off: none (same-suite, wilbertpol, mooneye2022) | no row compares an SGB-model picture | the kept PPU path (`Ppu::dmg_shade` per pixel, `Ppu::start_line` at line 144) and the HLE's instant commands | artefact in kind: the SNES shows frames late, through its own buffers; undecided | none |
| ICON_EN bit 2, OBJ_TRN (C42, C43) | bit 2 suppressing later commands, as Pan Docs says: none | none | the port stores the flags only | Pan Docs documents both, so the oracle's behaviour is an artefact relative to it; no row decides, the suppression would need a new saved field, OBJ_TRN is a feature, so they stay this plan's separate decision | none |
| Power-on screen palettes (the grey ramp) | other colours: none (all SGB-model rows) | none | the oracle's saved palettes | undecided | none |
| `SNES_QUEUE` = 64 | one entry: none | none | host plumbing; nothing on hardware queues commands | artefact, unobservable | none |
| Border composite choices (backdrop, tile range, palette AND 3, both halves landed, the install fade) | the default border always: none | none (golden is `Dmg`/`Cgb`; the trace has no border surface) | the port and `docs/hardware-state/sgb.md` | undecided | none |

**The change.** `SgbPort::write` no longer clears the command being
assembled when a start cuts a packet or a 1 fills the stop slot; `Received`
lost its `cut` flag and its bad-stop case (the receiver delivers complete
packets or nothing). One consequence: the start that cuts a packet inside a
command no longer reports a transfer start (`Joypad::write`'s return, the
debugger's "SGB transfer start" edge), since the command is still being
assembled. Test first: `sgb_a_malformed_packet_leaves_the_pending_command`
(replacing the test that asserted the drop, and also asserting that edge) fails on the dropping code and passes on this.
Census of the full battery identical to the unmodified tree; golden
untouched (it runs no SGB model). The oracle corpus carries no unlocked SGB
cart, so G8 does not see it. The fuzz ROMs do unlock SGB functions
(`sgb_fuzz_rom`: `$146` = `$03`, `$14B` = `$33`) and see it: the cause (A) dates from `7ce6dfd4` and
today's 66 cases from `e43f5026`; the undrained 2000 sequences differ from the oracle in 66 of 66 cases (33
ROMs on `sgb` and `sgb2`), one cause, this row. `oracle_sgb_fuzz` therefore
runs two sets. The exact set is `SLOPGB_SGB_FUZZ` sequences with a drain (seven
one-packet `$1A` commands, no effect) before every sequence of the malformed,
MLT_REQ and raw-write kinds: whatever command was pending completes, and the
set matches the oracle with no exemption (107 ROMs, 214 cases at 2000, measured
with the drain applied by a scratch edit). The exempt set is the undrained
`sgb_fuzz_roms(2000)`, whatever `SLOPGB_SGB_FUZZ` says, listed by its first sequence number in
`SGB_CUT_EXEMPT` (`tests/oracle/sgb_hle.rs`): each case, on `sgb` and `sgb2` only, must still
differ, and its first difference must fall in the frame and kind listed there
(a CPU line, pinned to its line number, or the first differing field `fb=`,
`sgb=` or `snes=`); an entry matching no ROM fails. The
frames and kinds are the ruling of task S3 (model of the receiver replayed
over each script). Against the oracle by hand,
[sgb-hle/pending-cut.asm](sgb-hle/pending-cut.asm) (a two-packet ATTR_BLK,
then a start after N bits or a 1 in the stop slot, then MLT_REQ 1, one P15
rise, the P1 read stored at `$C000`): with no pending command, or a start
after 0 bits, the 20-frame traces are identical on `sgb` and `sgb2`; after 1,
64 or 128 bits, or a bad stop, the oracle stores `$FE` (the MLT_REQ ran: the
ATTR_BLK was dropped) and this tree `$FF` (the MLT_REQ packet completed the
ATTR_BLK), first differing at that frame. On an SGB the same ROM settles the
item: `$FF` confirms the change, `$FE` restores the drop.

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
  <task id="6" model="sonnet" deps="5" status="done: the port and switch were deleted by the enforced clean room; comments and docs/hardware-state/sgb.md rewritten; capture ROM specs in sgb-hle/capture-rom-receiver.md and capture-rom-border.md">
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
