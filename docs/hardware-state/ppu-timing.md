# PPU — STAT / LY / mode-3 / mode-0 timing

## Mode-3 register write strobe

- `Bus::write` stages rendering-register writes (FF40, FF42/43, FF47-4B) with the PPU **before** ticking.
- The pipeline's register view (`Ppu::eff`) sees them **2 dots** before the architectural commit (**1 dot in ds**).
- DMG palettes read `old|new` on the transition dot (ARCHITECTURE.md §Timing).

| Concern | Routed through `eff`? | Reads from |
|---|---|---|
| Rendering registers (FF40, FF42/43, FF47-4B) | Yes — staged before tick | `Ppu::eff` (2 dots / 1 ds early) |
| STAT / LYC / IRQ / blocking | **No — do NOT route through `eff`** | the architectural registers |

## SCX fine scroll & SCY sampling

- SCX fine scroll is a **live position-comparator hunt** (`Render::hunt_idx`, SameBoy `render_pixel_if_possible` semantics incl. the −9→−16 wrap).
- SCY is **re-sampled at each fetcher VRAM access** (`bg_tile_addr`).
- The discard is **not** latched at mode-3 start — mid-hunt SCX writes change mode-3 length.

## STAT IRQs — per-source events with predicates

STAT IRQs are **per-source events with predicates** (`Ppu::stat_update_tick` in `ppu/stat_irq/reclock.rs`, a function-by-function port of gambatte `mstat_irq.h` `MStatIrqEvent` + `lyc_irq.cpp` `LycIrq` — the truth table is the doc comment there).

- There is **NO wired-OR STAT line on the IRQ side.**

### Event dots (unchanged)

| Source | Dot(s) |
|---|---|
| m2 pulses | line-start dot 0, lines 1-144; line-0 dot 4; DMG dot 12 lines 145-153 |
| m1 | 144:4 |
| LYC | (N,4) / (153,12) |
| m0 | the flip dot |

### Source gating via delayed FF41/FF45 copies

- Each event is gated by the **OTHER** sources' enables through delayed FF41/FF45 copies.
- Staging delays: `stat_ev` / `stat_lyc_ev` staged **6 dots**, `lyc_ev_m` **8 dots**, **ds 2 dots**.
- The m0 event and the CGB pulse write-reach read fresher views — `stat_ev_fresh` / `lyc_ev_m_fresh`.

### Key predicates

- m0 blocked **ONLY** by a matching delayed LYC (never by m2en).
- m1 blocked by delayed `m2en|m0en`.
- Per-line m2 pulses don't exist while m0en is live, and are lyc-blocked against line−1.
- LYC events blocked by m2en for values 1-144, by m1en otherwise.

### Emission masks (unchanged)

- dot-0 pulses second-half commits.
- CGB 144:0 exempt.
- DMG 144:0 is halt-late only, NOT dispatch-late: a running CPU dispatches it at
  the next instruction boundary even though an FF0F read in the same M-cycle
  still reads it clear (gbmicrotest `line_144_oam_int_b` reads `E0` then
  dispatches before its `DI`; `_d` dispatches before its read). SameBoy pokes
  `IF |= 2` two dots into that M-cycle and samples IF only after flushing the
  instruction's last M-cycle (`GB_cpu_run` → `flush_pending_cycles`).
- line-0 dispatch-late.
- m0 half-cycle halt law.

### The FF41 read frame — the polled bare-line mode-0 edge

A polled read on a bare (no sprite, no window, no glitch) line reads mode 0
from **five dots before** the render's flip (`254 + SCX&7`), i.e. the bare arm's
half-dot exit is `2*flip - 2`, not `2*flip + 2` (`read_laws_exit.rs`, `over`).
The arm covers every visible line at both speeds and **both models**, LCD on.

Measured, not swept — SameBoy's own trace of the same ROMs
(`SB_TRACE=1 sameboy_tester`, `SBMODE` visible mode-0 edge vs the `SBREAD ff41`
instant, differenced on the absolute 8 MHz `fp` clock, since `cfl`/`dc` reset
per line):

| | SameBoy, dots from the line's mode-3 entry |
|---|---|
| visible mode-0 edge | `173 + SCX&7` |
| `*dma_cycles_*_1` read (wants mode 3) | 172 |
| `*dma_cycles_*_2` read (wants mode 0) | 176 |

so SameBoy's verdict is `read >= edge`, and the slopgb read (cc+0, +8 hd debt)
lands on that edge exactly at `flip - 5`. The old `+2` put the boundary two dots
late, which only shows where a ROM reads inside those two dots: the
`{g,h}dma_cycles_*_scx{2,3}` pairs read dot 248 (`_1`, want 3) and dot 252
(`_2`, want 0) with the edge at 251/252.
Scores **+10/−0** (6 `dma/*_cycles_*`, 2 `display_startstate/stat_scx{2,3}_2`, 2
wilbertpol `hblank_ly_scx_timing_variant_nops` [Cgb]/[Agb]); golden drift is 13
cases confined to the CGB STAT-read cluster, no verdict changes. Unit test
`polled_bare_cgb_mode0_edge_is_five_dots_before_the_flip`.

One scope is load-bearing: a **post-STOP shifted frame** (`lcd_shift_dots != 0`)
keeps `+2` — its flip sits a half-dot past the whole-dot sample and the
shifted-frame arms in `read_laws.rs` already compensate; dropping that scope
costs `lcd_offset/offset{1,2}_lyc99int_m0stat_count_scx{1,2}_1` (+10/−2 instead
of +10/−0). Carried (ISR) reads are untouched — `isr_read_carry_hd` owns them.

**DMG takes the same constant (2026-08-06, +6/−0).** It was first landed
CGB-only, on the reading that `gbmicrotest/ppu_sprite0_scx{2,6}_b` [Dmg] pinned
DMG at `2*flip`; they do not — they read exactly at `2*flip` and pass at `-2`
as well, so they bound `over` from ABOVE, not to `0`. Measured once the
mooneye-protocol gate (`classify_fib.py`) showed the DMG-family
`hblank_ly_scx_timing_variant_nops` legs were SameBoy-passing and therefore
chaseable: `-2` takes all four of them plus `ppu_sprite0_scx{3,7}_b` [Dmg], and
`+2` is what actually breaks `scx{2,6}_b`. The model split is gone — `over` is
now `2` for carried or shifted-frame reads and `-2` otherwise. Pin:
`polled_bare_mode0_edge_is_five_dots_before_the_flip_on_both_models`.

The other two arms were then re-measured rather than assumed, since the DMG one
had been a misread: dropping the **carried** arm (letting ISR reads take `-2`
too) costs **47** rows — the whole `m0int_m3stat` / `m2int_m3stat` / `late_scx4`
/ `scx_m3_extend` `_1` population on both models — and dropping the
**shifted-frame** arm costs the two `lcd_offset` count rows. Both are real; only
the model split was not.

One caveat on the derivation. The `{g,h}dma_cycles_*` reads sit **9** dots
before SameBoy's equivalent instant, not the +4 read debt every other family
shows (the `lcd_offset` polls measure exactly +4): our GDMA of 128 blocks
retires in 4100 dots (1024 stolen M-cycles + the gambatte teardown M-cycle)
against SameBoy's 4104 between its `SBWHDMA run` and `end` markers. That
M-cycle is a gambatte-vs-SameBoy model disagreement, not a row this port drops
— every `*_cycles_*` row passes with the gambatte length — but it means the
constant above rests on the non-DMA members of the +10 (display_startstate,
wilbertpol), and a future DMA-length change must re-check the six DMA rows.

### The shifted (post-STOP) frame's mode-0 edge — MEASURED FLOOR

`lcd_offset/offset{1,2,3}_lyc99int_m0stat_count_*` poll FF41 once per line and
must read mode 3 (`_1`) / mode 0 (`_2`) on every visible line to VBlank, so each
(offset, SCX) pair brackets the exit to one M-cycle. In the shifted frame those
brackets **contradict each other** at whole-dot resolution — with the exit
written `2*flip + K` (K folding `over` and `lcd_phase_hd`):

| row | want | read dot | flip | needs |
|---|---|---|---|---|
| `offset1_…_scx3_1` | 3 | 259 | 257 | `K > 12` |
| `offset2_…_scx2_1` | 3 | 258 | 256 | `K > 12` |
| `offset3_…_scx0_2` | 0 | 255 | 254 | `K <= 10` |

Swept end to end: `over` 4 → +0/−1, 6 → **+2/−1**, 8 → +2/−3. Every setting is a
trade, so the family stays baselined (`over = 2`). Separating it needs the
sub-dot poll phase the whole-dot flip cannot carry — the same precondition as
floor class A.

### Line 153's LY hold in a shifted frame — MEASURED FLOOR

`lcd_offset/offset{1,2}_lyc98int_ly_count_1` fail one step earlier, on LY, not
STAT: their kernel reads FF44 at line-153 dot 6/7 and requires `$99`. slopgb
holds LY = 153 from 152:454 through 153:3 (`engine.rs`), so those reads get 0;
SameBoy still returns `$99` 8 dots into line 153 (`SBREAD ff44 … val=99`, 16 hd
after the line-153 boundary). Widening the hold is a two-sided trade, swept:
wrap 8 → **+6/−18**, wrap 12 → +1/−19. The casualties include the
hardware-captured `age/ly-dmgC-cgbBC` + `ly-ncmBC` and the whole DMG
`wilbertpol ly_lyc_0-GS` / `ly_new_frame-GS` matrix, which the cross-oracle rule
forbids dropping. Unchanged; lift needs the sub-M-cycle vblank-LY-load skew
model the wilbertpol baseline header already names.

### The DMG line-wrap OAM entry — REFUTED, do not retry

`halt/late_m0{int,irq}_halt_m0stat_scx3_2b` [Dmg] read line 1 dot **452** and
want mode 2; their `_2a` siblings read dot **448** and want 0. SameBoy separates
the pair by exactly one M-cycle at the line boundary (`SBREAD ff41 ly=2 cfl=0`
at fp 11772800 → mode 0 vs fp 11772808 → mode 2), and with the +4-dot read debt
our dot 452 lands in line 2's OAM scan, so the naive reading is that the DMG
line-start back-date needs a mirror arm for a read in a line's last 4 dots.

It is not: `m == 0 && dot + 4 >= LINE_DOTS` on visible DMG lines scores
**+2/−61**. Most DMG mode-0 reads at a line end legitimately read 0 — the whole
`halt/m0{int,irq}_m0stat_scx*`, `lycint_*`, `m2int_m0stat` and `lcdon_timing-GS`
population reads exactly there and wants 0, and rows at the *same* dot 452 want
both answers. The split is the halt-wake sub-M-cycle phase this frame does not
carry (floor class H — see the AXIS-1 note in `baselines/gambatte.txt`).

### The single-speed window+sprite exit (2026-08-06, +1/−0)

A WX >= `$A0` window with sprites on a CGB single-speed line matched NO exit
arm: arm 1 excludes sprite-laden off-screen windows (`wx < 0xA0 || n_sprites ==
0`), the bare arm requires `bare_sprite_free`, and the window+sprite arm was
double-speed only. The read therefore fell back to the raw native mode and read
0 four dots before the flip. `window/m2int_wxA6_spxA7_m3stat_4` [Cgb] is the
row: a carried ISR read at line 1 dot 264 with the projected flip at 266,
wanting mode 3.

Arm 8-spr-SS mirrors its DS twin — the render's flip already carries the
window+sprite cost, so the exit is emergent (`2*flip + K`). **The corpus pins K
only to a range:** `m3stat_4` needs `K > 4` (its read is rp 536 against
2·266 = 532) and its `_5` sibling one M-cycle later needs `K < 14`; 6, 8, 10 and
12 all score +1/−0 and 14 flips `_5`. The landed value is the middle of that
bracket, not a measurement — a ROM reading inside it would fix it properly.

### The CGB `getLyReg` +1 window — MEASURED FLOOR

`halt/m1int_ly_2` [Cgb] (ours `90`, want `91`) is the clean statement of the
gambatte `getLyReg` law (video.h:124-146: a CGB LY read in the line's last
cycles already reads the next line). Its ladder pins the dot exactly — the three
rungs read line 144 at dots **448 / 452 / 456** and want `90 / 91 / 91`, so the
CGB LY increment must be visible from dot 452, four dots before the boundary.
Its [Dmg] leg wants `90` there and passes, so the law is CGB-only.

Implemented faithfully it is a heavy net loss, now measured rather than
predicted: a `dot + 6 >= LINE_DOTS` window scores **+6/−49** and `+4` scores
**+6/−47**, the casualties being the `dma/*_ly_*` halt/unhalt ladders' `_1`/`_5`
rungs plus the hardware-captured `age/ly-dmgC-cgbBC` and `ly-ncmBC` [Cgb].
Scoping it to the VBlank-entry line alone still scores **+1/−9**
(`enable_display/frame{0,1}_ly_count_1`, `lcd_offset/…_ly_count_ds_1`,
wilbertpol `ly143_144_145` and `vblank_if_timing` all read line 144's last dots
and want the OLD LY).

So rows at the SAME dot want both answers, which is the class-H signature: the
split is sub-dot, not a window width. Floor confirmed for `m1int_ly_2`.

### FF41 reads — the line-144 VBlank-entry hold

The line-144 dots-0..3 mode-0 hold in `vis_mode` is raw FSM state no read ever
observes: reads sample cc+4, which is already VBlank. The read law back-dates a
cc+0 read of the hold to mode 1 (CGB), and that arm is **speed-independent**
(2026-08-02) — the hold is 4 dots at single speed and 2 in double (the DS
mode-bits lag), while the read debt is the matching +4 / +2, so every cc+0 read
inside the hold lands past the boundary either way. The former `dot + debt >= 4`
guard left double-speed dots 0..1 on the raw mode 0:
`enable_display/frame{0,1}_m1stat{,_ds}_2` all read line 144 dot 0 and all want
the VBlank bit, their `_1` siblings read the previous line's dot 452/454 and
want mode 0 (excluded by `line == 144`). Scores **+2/−0**; unit test
`cgb_line144_hold_reads_vblank_at_both_speeds`, which also asserts the raw
`vis_mode` stays 0 so the back-date remains read-scoped.

**Refuted, measured — do not retry:** giving the *line-0* OAM-entry back-date the
same treatment. Its `dot + debt >= 4` guard looks identically vacuous, and the
DMG analogue carries no debt term at all, but dropping it scores **0/−1**:
`ly0/lycint152_ly0stat_ds_2` (want `C1`) reads a double-speed line-0 dot 0/1 and
pins it to the raw VBlank mode **1**, so that hold is genuinely still 4 dots
wide on the read grid at both speeds. The line-144 and line-0 arms are not
mirror images. The visible-line arm (lines 1..143) was left alone for the same
reason — its `_1`-rung siblings poll dot 0 of every line and currently pass.

The `enable_display/frame{0,1}_m2stat_count_ds_2` rows are the **third** arm, and
they are blocked. Disassembled: the kernel enables the LCD, delays, then spins on
`ldh a,(41); cp $86; jp nz` and on the first mismatch prints **LY** — so the
reference holds mode 2 + coincidence until VBlank (`$90`) and ours bails at the
first poll. `frame1` polls (ly 0, dot 0) and needs mode 2 from the LINE-0 arm;
`frame0` polls (ly 1, dot 0) and needs it from the VISIBLE-LINE arm. Both are
refuted:

| arm | drop the `dot + debt >= 4` guard | why |
|---|---|---|
| line 0 | **0/−1** | `ly0/lycint152_ly0stat_ds_2` (want `C1`) reads the IDENTICAL state — ly 0, dot 0, DS, `line_render_done` false, `read_carried` false, not the glitch line — and demands mode **1** where the count row demands **2**. Co-temporal at whole-dot resolution; `line_render_done` (the DMG arm's discriminator) and `read_carried` both fail to separate them. |
| lines 1..143 | **+5/−6** | trades 5 `halt/m0*_m0stat_*_ds_2` + `m0int_m0stat_scx5_ds_2` for 6 `lyc*`/`m0int_m0stat` `_ds_1` rows — **and does not recover `frame0` either**. |

So the two surviving guards are load-bearing and two-sided; only the line-144 arm
was vacuous. Separating these needs sub-dot read positions, not another arm.

### Line 0's dots 0-3 are VBLANK for a DMG STAT write (2026-08-06, +1/−0)

`stat_write_trigger_dmg` classified a write in any line's dots 0-3 as the
PREVIOUS line's hblank. That is right for lines 1-143 but wrong for line 0,
whose predecessor is line **153** — vblank. `miscmstatirq/
lycstatwirq_trigger_ly00_10_50_1` [Dmg] is the pin: STAT `$50` over `$10` (so
the VBlank source was already enabled and only LYC is newly enabled) at line 0
dot 0 with LYC = LY = 0. Under the hblank branch the glitch fired (`E2`); under
the vblank branch the already-enabled VBlank source suppresses it (`E0`, what
hardware gives). Its `_2` sibling writes four dots later, in mode 2, and still
fires. Pin `dmg_stat_write_at_line0_start_is_classified_as_vblank`.

The row's [Cgb] leg still fails through a different path, now measured: on CGB
the write instant is owned by the engine's two-phase FF41 view (`eng_boundary`
in `stat_write_trigger_cgb`), and the two rungs stage at line 0 dot **5**
(fails, wants no fire) and dot **9** (passes, fires) — both with
`pre_high=false`, `mfi=NONE` and `lyc_interrupt_line=true`, i.e. identical
except the dot. So on CGB a fresh LYC-source enable is silent for a few dots
after the line-0 LYC event at dot 4 and fires beyond it; the engine currently
fires at both.

Where that fire actually comes from is NOT yet known. The obvious candidate —
the `k >= 4` continuity arm of `stat_update_tick` — is refuted: suppressing a
line-0 fresh-LYC rise there (windows `dot < 12` and `dot < 16`, unshifted CGB
SS) changes nothing at all, so the level is being raised on some other path.
Find the raise before proposing a window.

Note also that the family pulls BOTH ways, so no single window can serve it:
`_1` [Cgb] over-fires (we give `E2`, want `E0`) while `lcdoffset3_2` and
`ds_lcdoffset1_2` under-fire (we give `E0`, want `E2`).

### FF41 writes — DMG vs CGB

The tables of this section and the next two are the legacy line clock's
(`ppu/regs/legacy_stat.rs`, `SLOPGB_LINE_CLOCK=legacy`). The default
`LineClock::Derived` has no write-instant trigger table: see
[`line-start-timeline.md`](line-start-timeline.md), "The CPU side" D3-D5
and "LCD off" (`ppu/stat_write.rs`).

| Model | FF41-write behavior |
|---|---|
| DMG | the STAT-write glitch branch table (`stat_write_trigger_dmg`: hblank/vblank levels + held compare, old-enable suppression) **+** a dots-0/4 pulse re-decide (`m2_pulse_fires` retro; gbmicrotest `oam_int_if_level_d` is AGS-verified and reads the opposite way from the DMG-verified gambatte cell; it is no longer baselined — both sides pass) |
| CGB | `stat_write_trigger_cgb` (newly-enabled bits only: m0 enables fire in hblank but defer to a pending in-line m0 event; m1 in vblank except mode-1's last M-cycle; m2 only in the last M-cycle before a pulse; lyc anywhere the held compare matches) **+** a dot-0 retro |

### FF45 writes — DMG vs CGB

Both port `lycRegChangeTriggersStatIrq` (held-compare target tables, m0/m1 blocking, the simultaneous-inc exception).

| Model | FF45-write entry point | Extra |
|---|---|---|
| DMG | `write_lyc_dmg` | — |
| CGB | `write_lyc_cgb` | keeps the **+1 M-cycle IF** |

### Documented swaps & wired-OR survival

- 10 ds/lcdoffset `_1` rounds are **documented swaps** (see the 2026-06 block in `baselines/gambatte.txt`).
- The wired-OR level survives **only** for LCD-off writes (`legacy_level_edge`, `stat_lyc_onoff`).

## Post-boot LCD phase

The scan position when the cart's first instruction starts
(`PostBootState::lcd_phase_dots`, less `0x7DC` for a CGB-flagged cart, plus
the palette choice's tail for a DMG cart — "The palette choice" below):

| Model, cart | Position | Pinned by |
|---|---|---|
| DMG / MGB / SGB | exactly **70164 dots** (60 before line-0 start) | gbmicrotest `poweron_stat`/`ly`/`oam`/`vram` tables, inside mooneye's `boot_hwio` window |
| CGB, CGB-flagged cart | line 144 dot 164 | gambatte `initstate` videoCycles (its DMG value equals 70164 exactly, anchoring the unit conversion); the `display_startstate` cgb04c rows pin it |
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

(`ppu/mod.rs` §CGB-C deltas; 2026-06)

- Readable LYC flag holds the **previous line's** compare through dots 0-3 (no invalid gaps; line 153 holds 153 through dot 11).
- The IRQ side (`cmp_irq` vs the delayed `lyc_event` FF45 copy) keeps DMG windows, event-clocked.
- FF45 writes follow gambatte `lycRegChange` (4-dot event protection, boundary writes compare against the upcoming line, +1 M-cycle IF at single speed).
- line-0 dots 0-3 read **mode 1** with the vblank level extended.
- VRAM read block starts **dot 83**.
- CGB OAM writes blocked at line-start dots 0-3 of lines whose predecessor was visible; the DMG dots-80-83 writable gap does not exist.
- LY=153 loads **2 dots early at SS** / wraps at **dot 6 in ds**.
- FF41 m2-enable writes fire **only in the last M-cycle before a visible line**.

### Rows flipped

- 16 wilbertpol -C rows + age `ly`/`ly-ncm` + same-suite `hdma_mode0` + 74 gambatte rows.
- The 16 gambatte sub-cycle/lcd-offset/ds rows that were this timeline's documented swaps have all been lifted since (the last two, `enable_display/frame1_m2stat_count_1` and `ly0/lycint152_ly0stat_2` [Cgb], by the derived clock's line-0 mode read).

### Parked

- **Parked:** wilbertpol `ly_lyc_0-C` / `ly_new_frame-C` — cross-suite LY=153-window contradiction with age (see the wilbertpol baseline note).
- `hblank_ly_scx_timing-C` [CgbE, Agb] passes on the derived line clock: its ladder is the halted CGB's wake, one whole M-cycle after the mode-0 rise ([`line-start-timeline.md`](line-start-timeline.md), D2).

## The ly00 mode-2 STAT byte — early at offset 0, late at offset 3

The `lycEnable/lycwirq_trigger_ly00_stat50*` and
`miscmstatirq/lycstatwirq_trigger_ly00_10_50*` families read STAT right across
the line-0 mode-2 rise: the `_1` rows want `E0` (still mode 0) and the `_2`
rows want `E2` (mode 2). Almost all pass; four do not, and they fail in BOTH
directions, which is the useful part:

| row | want | ours |
|---|---|---|
| `miscmstatirq/…_10_50_1` [Cgb] (base, SS) | `E0` | `E2` — we rise one M-cycle EARLY |
| `miscmstatirq/…_10_50_lcdoffset3_2` | `E2` | `E0` — LATE |
| `miscmstatirq/…_10_50_ds_lcdoffset1_2` | `E2` | `E0` — LATE |
| `lycEnable/…_stat50_ds_lcdoffset1_2` | `E2` | `E0` — LATE |

So our rise sits ~1 step early at lcd offset 0 and ~1 step late at offset 3 — a
two-step skew developing across the offset range, in single AND double speed,
with every `[Dmg]` leg passing. A single constant cannot produce that: the
defect is in how the LCD-enable offset scales the mode-2 rise relative to the
read frame (`lcd_shift_dots` vs `read_pos_hd`), not in the rise position
itself. Any fix has to move the two together — the offset-0 and offset-3 rows
pin opposite ends and will trade against each other otherwise.

## The age OAM access cluster — one sample position per period

All six age `oam/` rows are chaseable (SameBoy passes every one, at CGB-C and
CGB-E both). A rung is one 12-access `_TEST` run compacted by the suite's
`compact_results` (age-test-roms `src/_include/utilities.inc`): `$FF` means all
12 accesses matched, anything else is the index of the FIRST mismatching
access. Rung `8*row + i` is SCX `row` (rows 8-15: double speed) at the `i`-th
`DELAY`. Decoded with `age_decode.py` (indices as of the first census):

| rom | rungs | bad | bad indices |
|---|---|---|---|
| `oam-write-cgbBCE` | 128 | 29 | 2, 10, 18, 26, 34, 42, 50 … (≡2 mod 8) + 43 |
| `oam-write-ncmBCE` | 64 | 10 | same |
| `oam-write-dmgC` | 64 | 10 | same |
| `oam-read-dmgC-cgbBC` | 128 | 16 | 10, 26, 43, 59 … (≡10 mod 16) |
| `oam-read-ncmBC` | 64 | 4 | 10, 26, 43, 59 |

Exactly ONE sample position per period is wrong, on every repeat, so this is a
single boundary dot, not a scattered defect — and it reproduces on DMG as well
as CGB, which rules out the CGB-only levers (`cgb_linestart_oam_open`,
`ds_lineend_open`). We are OPEN where hardware BLOCKS, so our blocked window is
one step too narrow; since it already locks from dot 0, the suspect end is the
mode-3→mode-0 release, i.e. `blocking.rs::oam_read_blocked`'s
`!line_render_done` / `eager_access_released` terms or the interconnect's
`stamp_blocks(m0_access_edge, ACCESS_PHASE)` MID-phase view.

Do NOT sweep those blind: each is pinned by the `oam_access/pre*`/`post*`
gambatte rows it was added for.

The ladder's accesses are now measurable: `GameBoy::ppu_scan_pos` (read-only
`&self`) plus `SLOPGB_OAMHL=1` on the `probe_statread` example prints every
OAM load/store through `(bc)`/`(de)`/`(hl)` with the byte it actually returned
and the `(line, dot)` it landed on. The ladder walks each boundary one M-cycle
at a time; our CGB grid comes out as:

| boundary | measured |
|---|---|
| mode-3 end (lines 143, 0) | `240=FF 244=FF` then `248=00 252=00 256=00` — we open at dot **248** |
| line end / next mode-2 (line 0) | `440=00 444=00` then `448=FF 452=FF`, `1:0=FF` — we lock at dot **448** |

SameBoy at CGB-C was then traced at the same two boundaries (`SBOAM` in
`display.c`, on the mode-2 entry and mode-3 end blocks): for every line >= 1 it
releases OAM reads at `cfl=256` and writes at `cfl=257`, and re-blocks writes
then reads at the next line's `cfl=0`. Note CGB-C takes the EARLY release —
`display.c:2124` is `oam_read_blocked = model >= GB_MODEL_CGB_D`, false at our
revision — so CGB-C opens one cycle before CGB-E does.

That release is not a constant: on line 1 it spreads `cfl=256..263`, i.e.
**`256 + (SCX & 7)`** — the ladder walks SCX to move the mode-3 end, which is
what made our own dot-248 result look unstable (4 repeats open then 4 blocked;
it is SCX rising, NOT state pollution).

Our side is linear in SCX too. Instrumenting the gate shows every other input
constant at that instant (`nspr=0`, no window, `wy=false`, `rphd=504`) with
`projected_flip_dot` running `254 + SCX`, so `eager_access_released`'s
`read_pos_hd >= 2*flip + 6` is a release at read position `257 + SCX`. Same
slope as SameBoy's; only a CONSTANT offset separates the two, and that constant
is exactly what the gambatte `_1`/`_2` pairs pin — forcing the release to
`dot >= 248 + (SCX & 7)` (the naive reading of the `cfl` numbers) is 0 fixed,
**56 broken** across `oam_access` and `vram_m3`.

An earlier note here claimed the `cfl` origin is our `dot + 8` and that both
boundaries therefore already agree. That was inferred from the SCX=0 case
alone and is NOT independently established — the SCX sweep above shows the two
sides share a slope, not a verified origin. Treat the offset as unknown until
it is measured against a ROM that pins it.

Two A/Bs confirm the open windows are load-bearing and innocent here:

| probe | score |
|---|---|
| drop `eager_access_released` on CGB (hold to `line_render_done`) | 0 fixed, 1 broken (`oam_access/postread_scx3_2`) |
| drop `cgb_linestart_oam_open` | 0 fixed, 3 broken (`oam_access/preread{,_ds,_ds_lcdoffset1,_lcdoffset1}_1`) |

Three further A/Bs came back empty: a CGB mode-2 write pre-lock at dot 448 is
0/-2 (`oam_access/prewrite{,_ds}_1` want the write to land, so our write tail is
right and SameBoy's `cfl=0` maps later for writes), and relaxing the eager
gate's `n_sprites == 0` for OBJ-disabled lines is 0/0.

So the mode-3-end release tracks SCX with the correct slope and its offset is
pinned; the age ladder's failing instant was elsewhere — **line 0 and the
LCD-enable line**. Aligning the two traces read by read (SameBoy: a
`read_vram`/`read_high_memory` tracer; ours: a `Bus::read` trace, both keyed by
read index — the program flow is identical) puts every miss on line 0: the
ladder's line-0 read at the line-1 open position (SCX 3, our dot 256, SameBoy
`cfl=260`) is open in SameBoy and was blocked here, and the LCD-enable line's
SCX 1 read (our dot 252, SameBoy `cfl=260` with the line's `+8` augment) the
same. `eager_access_released` was scoped to lines 1..143 and off the
LCD-enable line, so both fell through to the later `line_render_done` release.
SameBoy runs one render end for every line 0..143, the LCD-enable line jumping
into it at `mode_3_start`, so the release now covers both. That lifted
`vram-read-dmgC` [Dmg], `vram-read-ncmBCE` [Cgb], `oam-read-dmgC-cgbBC` [Dmg]
and `oam-read-ncmBC` [Cgb].

The `oam-write` rows miss on line 0 the same way, from the write side
(SameBoy `write_high_memory` trace vs ours, write by write, on
`oam-write-cgbBCE`):

* the next frame's line-0 write at the line start (our dot 0) is dropped by
  SameBoy — its line loop raises `oam_write_blocked` at every CGB line start,
  line 0 included — where a gambatte-derived exception
  (`oamWritable`'s `ly >= 143` arm) let it land here;
* the LCD-enable line's mode-0-edge write (SCX 1, our dot 252) lands in
  SameBoy; our LCD-enable write lock held to `line_render_done` instead of
  lifting at the shared render-end release.

Both fixed; that lifted `oam-write-ncmBCE` [Cgb]. `oam-write-dmgC` [Dmg] was
not a timing miss at all: every write landed or dropped where SameBoy's did,
but SameBoy's line-start write ALSO copied the written row into row 0 (the
scan's row-0 glitch, see `ppu-render.md` § DMG OAM corruption bug), and the
ladder reads the whole OAM block back.

Double speed repeated the line-0 story on its own release,
`ds_lineend_open`: a closed form (`dot >= 254 + SCX&7`) scoped to lines
1..143. Re-expressed against the render's flip (`read_pos_hd >=
2 * projected_flip_dot() + 2` — identical on a steady bare line, whose DS flip
is `255 + SCX&7`) it covers line 0 and the LCD-enable line, whose DS release
sits at dot `252 + SCX&7` in our frame (SameBoy `cfl` 261 with the line's `+8`
augment). That lifted `vram-read-cgbBCE` [Cgb] and `oam-write-cgbBCE` [Cgb],
and retired the DS half of the CGB `254 + SCX&7` VRAM closed form.

Still open:

* `oam-read-dmgC-cgbBC` [Cgb] missed two double-speed accesses per SCX, both
  where our OAM lock started early. The LCD-enable line's mode-3-edge read
  (our dot 78; SameBoy `cfl=78`, still inside `GB_SLEEP(34, 2)` with
  `oam_read_blocked = false`): SameBoy raises the lock at one PPU instant at
  both speeds, and a double-speed cc+0 read samples 2 dots later than a
  single-speed one, so the lock now compares `read_pos_hd` against
  `2 * GLITCH_MODE3_START + 8` — dot 78 single speed, 80 double (this also
  lifted gambatte `enable_display_ly0_oambusy_read_ds_1` [Cgb]). And the next
  frame's line-0 line-start read (our dot 0): SameBoy's line loop raises
  `oam_read_blocked` only after `GB_SLEEP(35, 2)` + `(6, 1)` on every line,
  line 0 included, which `cgb_linestart_oam_open` modelled for lines 1..143
  only.
* `stat-mode-dmgC-cgbBC` [Dmg] fails three FF41 rungs on the LCD-enable line
  (SCX 1 +1, SCX 5 +2, SCX 9 +1): SameBoy's STAT mode bits drop to 0 at the
  same render end as the access release above, but arm 8 of `vis_exit_hd`
  (`bare_sprite_free`) excludes the LCD-enable line, so the read falls back to
  the native mode. Letting arm 8 cover that line passes the row but trades
  `gambatte/enable_display/ly0_late_scx7_m3stat_scx1_2` [Dmg]+[Cgb] (fixed)
  against `..._scx1_1` [Cgb] (broken): on the CGB LCD-enable line our render
  does not catch a mid-line SCX=7 write that SameBoy catches (SameBoy CGB
  catches the write at `cfl=92`, misses it at 96; DMG catches 91, misses 94 —
  ours catches neither on CGB, the SS CGB SCX commit carries an 8 hd render
  debt where DMG's LCD-enable line carries 0). The write-commit debt that
  separates all seven `ly0_late_scx7_*` rows on both models is not derivable
  from SameBoy's conflict class (`GB_CONFLICT_READ_OLD` CGB vs
  `SCX_DMG_AND_CGB_DOUBLE` DMG, plus DMG's 1-dot LCD-enable sleep, gives 6 hd,
  which breaks `scx1_1` [Cgb]), so it is parked rather than swept.

## Frame-0 m2 pulse count — one edge where hardware has 144

Six `*_count_*` rows that SameBoy **at CGB-C** passes miss their expected value
by exactly `0x90` = 144, one per visible line: `ours 01 want 91`,
`ours 00 want 90`. The screen shows our counter stuck at its first value, so we
are not off by an edge — we emit a SINGLE m2 pulse for the whole frame where
hardware emits one per line.

Which round fails is keyed to the sub-dot phase the LCD is enabled at, and it
inverts with speed: in single speed round 1 fails and round 2 passes
(`enable_display/frame0_m2stat_count_{1,2}`), in double speed round 1 passes
and round 2 fails (`..._ds_{1,2}`). The `[Dmg]` legs all pass, so it is CGB-only.

Rows: `enable_display/frame0_m2stat_count_1`,
`lcd_offset/offset1_lyc99int_{m0stat_count_scx2,m2stat_count}_ds_2`,
`lcd_offset/offset3_lyc99int_{m0stat_count_scx1,m2stat_count,m3stat_count}_2`.

Start at `stat_irq.rs::m2_pulse_fires`: the per-line pulse requires
`en & STAT_SRC_HBLANK == 0`, so a run with both sources enabled routes every
per-line event away and can leave only the one edge the level itself produces.
Confirm against each ROM's own enable setup before touching it — the same
predicate is what pins the `m2int_m0irq_*` and `lycm2int` rows.

## The CGB-C LYC invalid-gap read law (measured, NOT adopted)

SameBoy's `GB_STAT_update` runs its LY=LYC branch when `ly_for_comparison` is
valid **or** `model <= GB_MODEL_CGB_C && !double_speed`. In that extra CGB-C
single-speed case the comparison is against the invalid `-1`, so it takes the
else branch and **clears STAT bit 2** while leaving `lyc_interrupt_line` alone
— a read-side-only gap. Our CGB readable table
(`ppu/lyc.rs::compare_ly_shift`) has no such gap: it holds `L-1` through the
line-start dots.

The gap is real — it is exactly the +0x04 by which we miss four rows that
SameBoy **at CGB-C** passes (the census had them floored because the stock
tester runs CGB-E; see `docs/sameboy-port/tools/README.md`). But it is an A/B
trade, not a free lift. Measured over the full matrix, with the gap applied in
the shifted read frame:

| gap window (shifted `(l, d)`) | fixed | broken |
|---|---|---|
| mid-frame `l∉{0,153}`, `d < 4` | 3 | 6 |
| `l == 153`, `d ∈ 0..3, 8..11`   | 1 | 2 |
| both of the above               | 4 | 8 |
| `l == 0`, `d < 4`               | 0 | 0 |

Fixed: `ly0/lycint152_lyc0flag_4`, `ly0/lycint152_lyc153flag_3`,
`lycint_lycflag/lycint_lycflag_4`, `lcd_offset/offset3_lyc8fint_m1stat_1`.
Broken: the wilbertpol `ly_lyc-C` / `ly_lyc_144-C` / `ly_lyc_153-C` trio
(×[Cgb]+[Agb]) and `lcd_offset/offset{1,2}_lyc8fint_m1stat_1`.

Both sides of the trade were re-checked against SameBoy **at CGB-C**, and it
fails every one of the broken rows too: the wilbertpol trio outright, and on
offset1/2 it returns `C0` where gambatte's own hardware reference wants `C4`.
So the broken rows are ones we currently pass without reference support, and
the trade is 4 reference-backed rows for 8 unsupported ones — net baseline
growth, so it is NOT adopted. The lift condition is the same as the rest of
class E: once the wilbertpol 2016 trio is retired or re-derived (its header
already records age winning that tie-break), re-run the "both" variant — it is
a +4 with the trio removed. The offset1/2 pair is a separate
gambatte-vs-SameBoy disagreement and needs its own resolution.

Re-measured 2026-12-05 (CPU CGB C, single speed only, unshifted table): +4/−5;
running the wilbertpol `-C` ROMs on `CgbE`+`Agb` instead of `Cgb`+`Agb`
leaves +4/−2 (the trio passes on CGB E, as SameBoy does, and
`ly_lyc_0-C`/`ly_new_frame-C` pass there too). The two left are the
offset1/2 pair, and they are a stream-placement problem, not a read law:
SameBoy's ISR for the three lcd_offset ROMs reads FF41 at 144:3 / 144:2 /
144:1 (the LYC=143 rise at 143:4 is seen on a grid of phase 3 / 2 / 1), but
ours dispatches offset3 on the same phase as offset1 (rise at cc 1, read at
144:3 for both), so no read-side table can return `C4` for one and `C0` for
the other. Hardware's `C4`/`C4`/`C0` is also not monotonic in SameBoy's
read order, so SameBoy's post-STOP CPU phase is not the hardware's either.

## Mode-0 end-of-line event grid

(The formerly **PARKED** flip/IF split, re-derived jointly.)

- The visible flip **AND** the mode-0 IRQ source rise together, via a stall/refill projection over committed renderer state that can **un-flip** when a late write arms a new stall (`m0_flip_events` / `m0_unflip` in `render/mode0.rs`).
- `pipe end = 256 + SCX%8 + penalties` stays the HDMA/palette anchor.

### Flip / m0-IRQ-rise offset from pipe end

| Line type | Offset |
|---|---|
| default / bare lines | pipe end −2 (bare lines flip 2 early) |
| double speed, window-stalled lines | pipe end −1 |
| DMG window-aborted lines | pipe end −0 |
| sprite-laden DMG lines | pipe end −3 |

- Sprite-line flips stay on their **mooneye-frozen dots** while the pop grid sits one dot later (mealybug `bgp_change_sprites`/`obp0_change` pin the pixels).

### First OBJ fetch cost

| Target | Cost |
|---|---|
| DMG blob | 6 dots |
| CGB-C | 5 dots |

### LCD-enable glitch line

- Starts its pipe at **dot 82** (VRAM/OAM blocking still 78): flip/IRQ at **252+SCX%8**.
- **CGB palette RAM locks at 81, not 78** (2026-08-02) — the anchor plus the same
  `PAL_M3START_OPEN` grace the normal dot-84 anchor gets on shifted frames
  (`Ppu::pal_ram_blocked`). `enable_display/ly0_late_cgbp{r,w}{,_ds}_1` access at
  dot 80 and want the palettes OPEN (read `$55` / write landed); their `_2`
  siblings access at 84 single speed and 82 double speed and want them locked.
  That brackets the lock to **81..=82** and only 81 is a derived value; a ROM
  accessing at exactly 81 would split it. Scores **+4/−0**; unit test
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

- The rise is dispatch-visible in its own M-cycle (no law) but **halt-late** when committed in the second half (`take_m0_rise` → `if_late`).

### Pinned by

- gbmicrotest `hblank_int`/`int_hblank`(+`halt`)/`ppu_sprite0`/`win*`/`sprite4` grids (+63 rows).
- mooneye `intr_2_mode0_timing`(+sprites)/`hblank_ly_scx-GS`/`lcdon-GS`.
- gambatte `window`/`m0enable`/`bgtile*` (+117 rows net of documented residuals).
- mealybug photos untouched (+2 legs).

### Parked / documented swaps

- Residual ±1-dot conflicts (gambatte `m2int_m0irq_scx2`/`5`-chained reads vs the gbmicrotest `_if` grid, DS sub-phase rows, wilbertpol 2016 `_nops` chains) are **documented swaps** in the baselines — **do not chase** them without sub-dot IF-flop modeling.
- **Parked:** the wilbertpol `_nops` chains in particular flip canonical `intr_2_mode0_timing` when chased.
