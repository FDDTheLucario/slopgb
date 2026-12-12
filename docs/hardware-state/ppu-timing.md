# PPU — STAT / LY / mode-3 / mode-0 timing

## Mode-3 register write strobe

- `Bus::write` stages rendering-register writes (FF40, FF42/43, FF47-4B) with the PPU **before** ticking.
- The pipeline's register view (`Ppu::eff`) sees them before the architectural commit, on a per-register, per-model, per-speed dot (`Ppu::stage_write_dots`, `line_clock::lcdc_pipe_lag`; the instants in [`ppu-render.md`](ppu-render.md)).
- DMG palettes read `old|new` on the transition dot (ARCHITECTURE.md §Timing).

| Concern | Routed through `eff`? | Reads from |
|---|---|---|
| Rendering registers (FF40, FF42/43, FF47-4B) | Yes — staged before tick | `Ppu::eff` |
| STAT / LYC / IRQ / blocking | **No — do NOT route through `eff`** | the architectural registers |

## SCX fine scroll & SCY sampling

- SCX fine scroll (the discard) is being rederived ([ppu-pipeline](../rederivation/ppu-pipeline.md)).
- SCY is **re-sampled at each fetcher VRAM access** (`bg_tile_addr`).
- The discard is **not** latched at mode-3 start — mid-line SCX writes before the discard ends change mode-3 length (gambatte `scx_during_m3`, `late_scx4`, `scx_m3_extend` rows).

## STAT IRQs — one line, rising edge

There is one STAT line with rising-edge detection (`ppu/stat_engine.rs`,
being re-derived: [`docs/rederivation/stat-irq.md`](../rederivation/stat-irq.md)).
Where its sources rise and how a register write meets it are in
[`line-start-timeline.md`](line-start-timeline.md) ("The timeline", "The CPU
side" D3-D5).

### Emission masks

What a halted CPU's wake sees of a STAT rise (the second-half commits of the
line-start OAM pulses and the mode-0 rise) is being re-derived
([`interrupts-halt-stop.md`](../rederivation/interrupts-halt-stop.md)); the
running CPU's dispatch reads plain IF & IE. The DMG 144:0 OAM pulse is
dispatched at the next instruction boundary even though an FF0F read in the
same M-cycle still reads it clear (gbmicrotest `line_144_oam_int_b` reads `E0`
then dispatches before its `DI`; `_d` dispatches before its read).

### FF41 reads

FF41 is sampled after the M-cycle's ticks, like every other register, and
comes from the derived line timeline (`Ppu::derived_stat`;
[`line-start-timeline.md`](line-start-timeline.md)): the line-start modes
from `line_clock::line_start_mode`, mode 0 from three dots before the pixel
pipe ends (two in double speed), the LYC flag from `line_clock::lyc_flag`.
The debugger's FF41 view is the same function. There is no per-scope read
correction: a row FF41 gets wrong is a render-length or timeline fault.

### Line 153's LY and the line-144 LY read

FF44 is `line_clock::ly`: LY = 153 lasts 6 dots, and a CGB read on the change
dot returns `old & new` (rules and evidence in
[`line-start-timeline.md`](line-start-timeline.md)). That passes the
`lcd_offset/offset{1,2}_lyc98int_ly_count_*` rows, which read FF44 at line-153
dot 6/7, without widening the hold: on the earlier clock widening it traded
both ways (wrap 8 +6/−18, wrap 12 +1/−19) against `age/ly-dmgC-cgbBC`,
`ly-ncmBC` and the DMG wilbertpol `ly_lyc_0-GS` / `ly_new_frame-GS` matrix.

`halt/m1int_ly_2` [Cgb] (want `91` where its [Dmg] leg wants `90`) is gambatte's
LY-read +1 window (a CGB LY read in the line's last cycles
already reads the next line). Hardware gets it from the HALT wake instead: a
halted CGB wakes a whole M-cycle after the flag it wakes on
(the halt-wake rule, being re-derived), so its LY read lands after the
change. A CGB LY read window measured as a heavy loss (`dot + 6 >=
LINE_DOTS` +6/−49, VBlank-entry line only +1/−9): rows at the same dot want
both answers, which only the wake separates.

### Line 0's dots 0-3 are VBLANK for a DMG STAT write (2026-08-06, +1/−0)

A STAT write in line 0's dots 0-3 meets the VBlank source, not an hblank:
line 0's predecessor is line **153**. `miscmstatirq/
lycstatwirq_trigger_ly00_10_50_1` [Dmg] is the pin: STAT `$50` over `$10` (so
the VBlank source was already enabled and only LYC is newly enabled) at line 0
dot 0 with LYC = LY = 0. The already-enabled VBlank source suppresses the
glitch (`E0`, what hardware gives); its `_2` sibling writes four dots later, in
mode 2, and still fires. Both models pass. Pin
`dmg_stat_write_at_line0_start_is_classified_as_vblank`.

## Post-boot LCD phase

The scan position when the cart's first instruction starts
(`PostBootState::lcd_phase_dots`, less `0x7DC` for a CGB-flagged cart, plus
the palette choice's tail for a DMG cart — "The palette choice" below). On
CGB-family models it is built in `Model::cgb_lcd_phase_dots` from
`CGB_CART_HANDOFF_DOT`, `DMG_CART_TAIL_DOTS` and `AGB_INC_B_DOTS`
(`model.rs`, each with the rows that pin it):

| Model, cart | Position | Pinned by |
|---|---|---|
| DMG / MGB | exactly **70164 dots** (60 before line-0 start) | gbmicrotest `poweron_stat`/`ly`/`oam`/`vram` tables, inside mooneye's `boot_hwio` window; the dumped boot ROMs run from power-on (`tests/bootrom.rs`) |
| DMG0 | line 145 dot 92 (66212) | the dumped DMG0 boot ROM, inside the `boot_hwio-dmg0` window ([final-debias](../rederivation/final-debias.md#boot-4-5-6-7-9-the-hand-off-against-the-dumped-boot-roms)) |
| SGB / SGB2 | line 153 dot 136 + 4 × the header's send phase (`SGB_HANDOFF_DOT`, `sgb_send_phase`) | the dumped SGB boot ROMs over 600 headers; `boot_hwio-S` masks LY/STAT |
| CGB, CGB-flagged cart | line 144 dot 164 | the `display_startstate` cgb04c rows pin it |
| AGB, CGB-flagged cart | line 144 dot 168 | same as CGB |
| CGB, DMG cart (any but a Nintendo licensee) | line 148 dot 352 | the boot ROM (below); mooneye `ppu/stat_irq_blocking` [Cgb] |
| AGB, DMG cart (any but a Nintendo licensee) | line 148 dot 356 | the AGS readings in the gbmicrotest sources (below); the AGB boot ROM |

The CGB and AGB positions are on the aligned CPU grid (`p = 2 mod 4`): the
boot ROM enables the LCD in single speed and never executes `stop`.

### A DMG cart on a CGB or AGB (2026-12-06)

The position had been built as "CGB-cart position plus the DIV difference
of the two `boot_div` captures, `$2674 - $1E9C = $7D8`": line 148 dot 348
(352 on the AGB). It is four dots further on. Three things say so.

**An AGS, read directly.** The gbmicrotest sources carry the author's AGS
readings beside the DMG ones (`.ifdef AGS` blocks, "`<nops>` - `<value>`").
The kernel is `nop; jp $0150`, that many `nop`s, one read; the header is a
DMG cart with old licensee `$00`; the LCD is never switched off. Each pair
of adjacent rungs brackets one line-start event of the first line 153 /
line 0 after the hand-off, whose `p` the timeline gives — for the first
three from the AGS-verified wilbertpol `-C` rows
([`line-start-timeline.md`](line-start-timeline.md), "CGB E and the AGB"):

| source | rungs (`nop`s: value) | event, sample `p` | the read's M-cycle ends, dots after the hand-off |
|---|---|---|---|
| `tests/002-vram_locked.s` | FF44 474: 153, 475: 0 (0: 148) | line 153 reads LY 0 from `(6, 7]`: 6 / 10 | 1928 / 1932 |
| `tests/002-vram_locked.s` | FF41 475: `81`, 476: `85` | line 153's LYC=0 flag, `(10, 14]`: 10 / 14 | 1932 / 1936 |
| `tests/002-vram_locked.s` | FF41 587: `85`, 588: `86` | line 0 reads mode 2 (mode 1 at 2): 2 / 6 | 2380 / 2384 |
| `tests/000-oam_lock.s` | `$FE00` 585: white, 586: black; 649: black, 650: white (`00` open, `FF` locked, shown as a tile row) | OAM reads lock at line 0's `(1, 2]` and open past 254: -2 / 2, 254 / 258 | 2376 / 2380, 2632 / 2636 |
| `tests/004-tima_boot_phase.s` | TIMA at 262 kHz from the hand-off, four reads three M-cycles apart, summed: 11 (10 on a DMG) | DIV = 12 mod 16 | — |

Every LCD row puts the hand-off on **line 148 dot 356** (a sample at `p` is
our dot `p - 2`: line 153 dot 4 less 1928 dots), and each to one M-cycle:
four dots earlier the second rung of every pair reads the first one's value.
The TIMA sum is DIV `$267C`, four T-cycles on from mooneye `misc/boot_div-A`'s
`$2678` — a DMG cart with old licensee `$33`.
`tests/bootrom.rs` (`agb_hand_off_of_a_dmg_cart_matches_the_ags_notes`)
runs the thirteen rungs.

**A CGB, one bit.** Mooneye `ppu/stat_irq_blocking` (verified on CPU CGB C)
never switches the LCD off either. It polls FF41 for mode 0 every 32 dots
with every STAT source enabled and a held LYC match, and fails if a poll
reads mode 0 at line 0's `p = 2` — which is what single-speed CPU CGB C
reads there. Of the eight hand-off phases mod 32 an M-cycle grid has, dot
348 is the one that puts a poll on that sample; from dot 352 the polls
sample `p = 6`.

**The boot ROM itself.** `examples/probe_handoff.rs` runs the dumped ROM
(`bootroms/cgb_boot.bin`, md5 `dbfce9db9deaa2567f6a84fde55f9680`, and the
AGB one) from power-on to its `FF50` write — instruction timing being the
part of this core that hardware pins hardest — and prints where it leaves
the LCD and DIV:

| cart | T-cycles to hand-off | LCD | next FF04 increment, T after hand-off |
|---|---|---|---|
| CGB-flagged, licensee `$00` (gambatte) | 13049496 | line 144 dot 164 | 104 (captured `$1E9C`: 100) |
| DMG, old licensee `$33`, new `ZZ` (mooneye) | 13051504 | line 148 dot 352 | 144 (captured `$2674`: 140) |
| DMG, licensee `$00` (age `-ncm`, gbmicrotest) | 13051508 | line 148 dot 352 | 140 |
| the same three on the AGB boot ROM | 4 more each | dot 168 / 356 / 356 | 4 fewer each |

The run reproduces every captured LCD position — a CGB cart's (gambatte
`display_startstate/*` [cgb04c]) and the AGS readings above — and trails
every captured DIV (both `boot_div` rows and the AGS TIMA sum) by the same
four T-cycles (the counter's phase out of reset, which is not modelled), so
it reproduces their differences, the `$7D8` included. On `dmg_boot.bin` the
same probe lands on the
gbmicrotest-pinned 70164 dots, DIV again four T-cycles behind
`boot_div-dmgABCmgb`'s. What it shows about the CGB boot ROM:

- **The licensee check moves DIV, not the LCD.** `$0479-$048F` picks the
  compatibility palette for every cart, before `LCDC = $91` at `$00C0`. From
  its first branch to `$04CE` it takes 12 M-cycles for old licensee `$33`
  with a new code not starting `0`, 13 for an old code other than `$33` and
  `$01`, 21 for `$33` with a new code `0x`; a Nintendo code (`$01`, or `$33`
  with `01`) goes on to sum the title and search the palette table ("The
  palette choice" below).
- **Every frame is synchronised** by the loop at `$0211` (`res 0,(hl)`, then
  `bit 0,(hl)` / `jr z` on FF0F: a VBlank-flag poll every 24 dots). A DMG
  cart's 68 animation frames also run the joypad check at `$0589`, which
  leaves its polls 8 dots earlier in the frame: the last wait returns with
  the poll that sampled `p = 14` of line 144 for a DMG cart and `p = 22` for
  a CGB cart, both well clear of the VBlank flag's rise at `p (3, 4]`.
- **The tail after the last wait** (`$05D0`) is 136 dots for a CGB cart
  (`ldh ($4C),a`, the return, `ldh ($50),a`) and 2156 for a DMG cart
  (`KEY0 = $04`, `OPRI = $01`, the compatibility palettes through `$024A`,
  the title-checksum compare at `$05FE`).

So a DMG cart is handed off `2156 - 136 - 8 = 0x7DC` dots after a CGB cart,
and the two `boot_div` captures differ by `0x7DC - 4` because their headers
take the 12- and the 13-M-cycle licensee path.
`Interconnect::apply_post_boot_state` applies the two terms separately
(`palettes::Choice::select_cycles`, `tail_cycles`).

### The palette choice (2026-12-06)

A Nintendo-licensed cart takes the rest of the boot ROM's palette choice
([`ppu-render.md`](ppu-render.md), "Frame skip and CGB boot palettes"), and
the choice moves the hand-off in two places (`interconnect/boot/palettes.rs`).

**Before the LCD is on** (`$0475-$04E8`, for every cart, CGB-flagged ones
too): DIV moves, the LCD does not. M-cycles from `$047B` to `$04D0`, where
every path meets; the mooneye header's 14 (12 + 2) is the table's base:

| path | M-cycles |
|---|---|
| `$33` with a new code not `0x` / an old code not `$33` or `$01` / `$33` with `0x` but not "01" | 12 / 13 / 21, + 2 (`$04CE`) |
| `$01` / `$33` "01" | 12 / 20, + 141 (`$0490-$04A2`: sum the title, store it at `$D000`, start the search) + the search |
| search: entry `e` below 65 | `12e + 12` |
| search: checksum not listed | 952 |
| search: entry `e` from 65, letter in row `r` | `12e + 6 + 13 + 23r + 11` |
| search: entry `e` from 65, letter in none of its `n` rows | `12e + 6 + 13 + 23(n - 1) + 22 + 2` |

and then `$04E9` shuffles the chosen ID's sets: over its 30 sets, 6 M-cycles
each for bits 5 and 6 of the ID's byte clear and 9 for bit 7 set (ID 0,
`$7C`, costs none).

**After the last frame wait** (`$05D0` on, DMG carts only): DIV and the LCD
move together.

- `$057B` steps to the chosen set 8 M-cycles at a time: `8 × (set - 28)`,
  28 being ID 0's set.
- The logo-map compare (`$05F5`) calls `$03DA` for checksum `$58` (+350
  M-cycles) or `$43` (+360, compared second). `$03DA` returns with C = 12,
  so the compare loop reads on through `$990F-$9919`.
- Held keys: `$0589` runs every logo frame, and the frame waits poll IF in a
  6-M-cycle loop (`$0217`) with a frame a whole 2926 polls, so the extra
  work moves the hand-off by its length modulo 6 M-cycles: +1 for one of the
  twelve combinations (the search, `$04E9`, the 30-frame lock-in on
  `$D002`), +3 for any other held button (the failed search).
- Channel 1's duty advance moves by half the tail; the frame sequencer's
  step is DIV's top three bits ([`apu.md`](apu.md)).

On the CGB boot ROM, with the mooneye header at DIV `$2674`, line 148 dot 352:

| cart | DIV | LCD |
|---|---|---|
| `$01`, checksum not listed | `$3780` | line 148 dot 352 |
| "TETRIS" (`$01`, entry 5, set 7) | `$2CC0` | line 147 dot 136 |
| `$01`, checksum `$58` (entry 12, set 22, logo map) | `$3568` | line 151 dot 192 |
| licensee `$00`, Up+A held (set 16) | `$24FC` | line 147 dot 428 |

No capture runs a Nintendo header from boot, so these rest on the boot ROM
run, which reproduces every captured position above. `tests/bootrom.rs`
(`cgb_boot_rom_hands_off_like_the_direct_install`) holds the direct install
to the dumped CGB, CGB E and AGB boot ROMs' hand-off for a cart down each
path, and on the CGB for every palette ID and held combination: registers,
LCD position, DIV, I/O, VRAM, OAM and palette RAM.

**The boot ROM revisions.** `cgbE_boot.bin` differs from `cgb_boot.bin` at
`$0409-$040A` only (it draws the big logo from the HRAM copy at `$FF80`, not
the cart's `$0104`), the AGB ROMs at `$00F2-$00FB` (three `nop`s for
`jr $00F6`, the same length, and `inc b` before the hand-off: 4 more dots and
B + 1). `cgb0_boot.bin` writes no wave RAM, copies the big logo's tiles in
a nested loop (the same bytes, more M-cycles) and also stores the ID's set
and shuffle at `$D006`/`$D009` (8 M-cycles); no model runs it. Every table sits at the same address in all five.

No census or golden line moved: none of the 4625 test ROMs carries a
Nintendo licensee.

**What moved.** No census verdict on either clock, beyond the four rows the
line-0 mode read lifts (`line_clock::line_start_mode`). The golden
fingerprint moved on 44 `[Cgb]` lines, each by one of three changes alone
(each was switched on by itself and the 44 fingerprints compared):

| change | lines | what they show |
|---|---|---|
| line 0 reads mode 0 at `p = 2` on single-speed CPU CGB C | 5 | the two lifted gambatte rows (`enable_display/frame1_m2stat_count_1`, `ly0/lycint152_ly0stat_2`) print their captured value; gbmicrotest `lcdon_to_stat1_d`, `line_153_lyc0_stat_timing_f`, `line_153_lyc153_stat_timing_e` — DMG captures of that dot, unscored on `Cgb` — go from `85` / `C5` / `C1` to the DMG values `84` / `C4` / `C0` |
| DIV four T-cycles on for a DMG cart with licensee `$00` | 29 | gbmicrotest ROMs that count M-cycles with TIMA at 262 kHz and do not reset DIV, unscored on `Cgb`: `004-tima_boot_phase`, `004-tima_cycle_timer`, `halt_bug`, `timer_tima_write_e`, `int_hblank_{halt,nops}_scx{0..7}`, `int_{lyc,oam,vblank1,vblank2}_{halt,nops}`. `$2678` is in the DMG's own `$ABC8` phase mod 16, so every running-CPU row now reads the DMG capture's count, and the `halt` rows read one more exactly where a halted CGB wakes an M-cycle after a halted DMG (D2 of [`line-start-timeline.md`](line-start-timeline.md): LYC, VBlank, and the mode-0 rise at SCX 1, 2, 5, 6; not the OAM rise or SCX 0, 3, 4, 7) |
| the LCD four dots on for a DMG cart | 10 | gbmicrotest `flood_vram` (VRAM writes from the hand-off with the LCD left on: the blocked ones move); mooneye `halt_ime0_nointr_timing` and wilbertpol `hblank_ly_scx_timing-C`, `hblank_ly_scx_timing_nops`, `ly00_01_mode0_2`, `ly143_144_145`, `ly143_144_152_153`, `ly143_144_mode0_1`, `ly143_144_mode3_0`, `vblank_stat_intr-GS`, `misc/gpu/vblank_stat_intr-C` change only in the audio hash, which covers the sample count of the frame-16 window: these ROMs wait on the LCD there, so their instruction boundaries sit one or two M-cycles elsewhere against the cycle count the window is cut by (70216 to 70232 samples) |

The channel-1 duty advance (`beep_duty_advance`, 1300: the CGB-cart value
unchanged at `1300 - 0x7DC / 2`) moved no line.

## CGB-C LY/STAT line timeline

(`ppu/mod.rs` §CGB-C deltas, each cited at its implementation site)

- Readable LYC flag: the previous line's flag clears inside `p (1, 2]` (`line_clock::lyc_flag`).
- FF45 writes take effect two dots after the write's sample, with no write-time trigger (`line_clock::cgb_lyc_lag_dots`).
- Line 0's mode 1 ends inside `p (1, 2]`, a dot later on the later revisions, running into mode 2 (`line_clock::line_start_mode`).
- VRAM read block starts **dot 83**.
- CGB OAM writes blocked at line-start dots 0-3 of lines whose predecessor was visible; the DMG dots-80-83 writable gap does not exist.
- LY=153 loads **2 dots early at SS** / wraps at **dot 6 in ds**.
- FF41 writes take effect two dots after the write's sample (one in double speed), between two dots' events (`Ppu::derived_stat_write`).

### Rows flipped

- 16 wilbertpol -C rows + age `ly`/`ly-ncm` + same-suite `hdma_mode0` + 74 gambatte rows.
- The 16 gambatte sub-cycle/lcd-offset/ds rows that were this timeline's documented swaps have all been lifted since (the last two, `enable_display/frame1_m2stat_count_1` and `ly0/lycint152_ly0stat_2` [Cgb], by the derived clock's line-0 mode read).

### CPU CGB C against the later revisions

- wilbertpol `ly_lyc_0-C` / `ly_new_frame-C` and the other `-C` builds run on `CgbE` and `Agb`, where they pass; their LY/LYC expectations are the later revisions', and the CPU CGB C captures (gambatte cgb04c, age `ly-dmgC-cgbBC`) pin the opposite values.
- `hblank_ly_scx_timing-C` [CgbE, Agb] passes: its ladder is the halted CGB's wake, one whole M-cycle after the mode-0 rise ([`line-start-timeline.md`](line-start-timeline.md), D2).

## The age OAM / VRAM access ladders

Every age `oam/`, `vram/` and `stat-mode/` row passes. The locks are
`ppu/access_lock.rs`: each is a first dot and the one release instant
`Ppu::m3_over`, the dot FF41 starts reading mode 0, and the LCD-enable line
releases the same way as lines 0-143. What the same ladders show on CGB C (on the
mode-2 entry and mode-3 end):

- for every line >= 1 OAM reads release at `cfl=256` and writes at `cfl=257`,
  and both re-block at the next line's `cfl=0`; the release is
  **`256 + (SCX & 7)`**, which is why an age ladder that walks SCX looks
  unstable at a fixed dot;
- CGB-C takes the early release, one cycle before CGB-E (the late release is
  CGB-D and later);
- the line loop raises `oam_write_blocked` at every CGB line start, line 0
  included, so the next frame's line-0 line-start write is dropped;
- `oam-write-dmgC` [Dmg] is not a timing row: the line-start write also
  glitches row 0 (see `ppu-render.md` § DMG OAM corruption bug), and the
  ladder reads the whole OAM block back.

The ladder's accesses are measurable with `GameBoy::ppu_scan_pos` (read-only
`&self`) plus `SLOPGB_OAMHL=1` on the `probe_statread` example, which traces
every instruction executed while HL points into OAM (the ladders reach OAM
through `(hl)`). Rungs decode from the two buffers.

## The CGB-C LYC invalid-gap (resolved by the derived timeline)

The earlier read-law LYC table had no read-side gap for the invalid `-1` LY on
CPU CGB C at single speed (STAT bit 2 clear); adding one there was a 4-for-8
trade and was not adopted. The derived timeline places the previous
line's flag clear at `p (1, 2]` (`line_clock::lyc_flag`) and runs the
wilbertpol `-C` LY/LYC builds on the later revisions, which resolves the
conflict ([`line-start-timeline.md`](line-start-timeline.md), "Contradictions
found while implementing").

## Mode-0 end-of-line event grid

- The visible flip and the mode-0 IRQ source rise come from one stall/refill projection over committed renderer state that can **un-flip** when a late write arms a new stall (`m0_flip_events` / `m0_unflip` in `render/mode0.rs`); the rise takes it without objects on X 167; neither has a window term (`Ppu::rise_projection`).
- `pipe end = 256 + SCX%8 + penalties` stays the palette anchor.

### Flip / m0-IRQ-rise offset from pipe end

| Line type | Flip | IRQ rise |
|---|---|---|
| default / bare lines | pipe end −2 | pipe end −2 |
| double speed | −1 | −2 |
| window-stalled lines (a window started) | −1 (double speed −0) | −2: `260 + SCX%8` on a WX ≤ 165 line (`window/m2int_wxA5_m0irq_{1,2}`; `rederivation/stat-irq.md`, task 5) |
| DMG window-aborted lines | −0 | −2 (no row reads it) |
| sprite-laden lines, either model | −2 (double speed −1) | −2, as on a bare line ([`rederivation/final-debias.md`](../rederivation/final-debias.md), PIPE-10: DMG-CPU B sheet 21 has one source, `WODU`, with no input that remembers an object fetch) |

- FF41 reads mode 0 three dots before the pipe end on every line (`Ppu::m3_over`), which is where mooneye `intr_2_mode0_timing_sprites` reads it; the pop grid sits one dot later (mealybug `m3_bgp_change_sprites`/`m3_obp0_change` pin the pixels).

### OBJ fetch cost

Every object fetch costs 6 dots on both families, the line's first included
(`OBJ_FETCH_DOTS`; [`ppu-render.md`](ppu-render.md), "CGB single speed:
the object fetch").

### LCD-enable glitch line

- Starts its pipe at **dot 82** (VRAM/OAM blocking still 78): flip/IRQ at **252+SCX%8**.
- **CGB palette RAM locks two dots before another line's lock**, as its mode 3
  starts (`Ppu::derived_pal_blocked`).
  `enable_display/ly0_late_cgbp{r,w}{,_ds}_1` access at dot 80 and want the
  palettes OPEN (read `$55` / write landed); their `_2` siblings access at 84
  single speed and 82 double speed and want them locked. Unit test
  `cgb_glitch_line_palette_lock_trails_the_anchor`. The VRAM and
  OAM predicates keep 78 — `ly0_late_vramr_{1,2,3}` and `ly0_late_oamw_{1,2}`
  pass on both speeds with the unchanged anchor, so the grace is palette-only.
- **VRAM locks carry the CGB grace too, and the DS grid drops one dot of it**
  (2026-08-02) — the glitch-line read and write locks were both the bare dot-78
  anchor. `enable_display/ly0_late_vram{r,w}_{1,2,3}` put a CGB read *and* write
  at dots 76/80 (both land) and 84 (both dropped), so the CGB lock is
  `78 + 3` like the normal line's read grace; the DMG legs block at 80 already
  and keep the bare anchor. `ly0_late_vramr_ds_{1,2}` open at 78 and block at
  80, one dot below the SS lock — the same relation the non-glitch DS lock (82)
  has to its SS twin (83). No ROM separates read from write on this line, so
  both take the identical anchor + grace (unlike the normal line, where the
  write lock trails at 84). Scores **+2/−0**; unit test
  `cgb_glitch_line_vram_locks_carry_the_grace` pins each arm. OAM is unaffected
  (`ly0_late_oamw_{1,2}{,_ds}` pass at the bare anchor on both speeds).

### IF rise timing

- The rise is dispatch-visible in its own M-cycle (no law); what a halted CPU's wake sees of it is being re-derived.

### Pinned by

- gbmicrotest `hblank_int`/`int_hblank`(+`halt`)/`ppu_sprite0`/`win*`/`sprite4` grids (+63 rows).
- mooneye `intr_2_mode0_timing`(+sprites)/`hblank_ly_scx-GS`/`lcdon-GS`.
- gambatte `window`/`m0enable`/`bgtile*` (+117 rows).
- mealybug photos untouched (+2 legs).
