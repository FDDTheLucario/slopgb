# Floor history (archive)

Every gbtr case passes and every baseline file under
`crates/slopgb-core/tests/gbtr/baselines/` is empty; the ratchet still fails a
run on an unlisted failure or a stale entry
(`harness::assert_against_baseline`). This file keeps the dated notes those
baseline headers carried while rows were floored: the floor classes, their
lift conditions, and the approaches each sweep refuted. They were measured
on line clocks and code paths that have since been deleted, so their row
counts are stale and many symbols they name no longer exist. Read them for
what was tried and why it failed, not as a description of the code.

Archived verbatim from the headers of `baselines/gambatte.txt` and
`baselines/wilbertpol.txt` at commit 433a06a0.

## gambatte.txt

```text
---------------------------------------------------------------------
ROW COUNTS HERE ARE STALE — use docs/hardware-state/floor-census.tsv.
The per-class tallies below are a 2026-06 census of a 976-row file; the
2026-07-12 eager flip cut it to 548 rows and changed the class mix (the
`_ds`/lcdoffset population is 202, not 397, and single-speed rows are now
the majority). What stays authoritative here: the class *definitions*,
their *lift conditions*, the "never chase one-sidedly" rule, and the dated
do-not-retry results. Counts come from the census.

2026-12-06: the hardware-derived line clock
(docs/hardware-state/line-start-timeline.md) became the default. 143 rows
passed and were removed, none was added; 64 were left, 47 since the dma
rows went (see the note at the dma swap block), 43 since the derived
STAT / LYC write rules (two lycEnable rows, one each in m0enable and
miscmstatirq) and 16 since line 0's mode-0 dot on CPU CGB C (one row each
in enable_display and ly0), the render-register-write rules (two sprites
rows, one each in bgtiledata and window) and the derived APU event timing
(ten sound and eleven speedchange rows, docs/hardware-state/apu.md), and
4 since the twelve DMG palette rows left the matrix, their reference not
being what a DMG shows (tests/gbtr/gambatte/dmg_palette.rs judges them):
scx_during_m3 4, and none since the superseded scx picture left the matrix
and the suite starts CGB carts on the reference unit's OBJ palette RAM
(the three scx_during_m3 spx2 rows). The dated blocks
below were written against the line clock that preceded it (since
deleted): their row counts and "rows below" lists describe the file as it
stood on their date, and their sweep verdicts are that clock's
measurements.

FLOOR-CLASS INDEX. The class letters are shared by every suite's baseline
header; the dated swap blocks at the end of this file carry the
per-cluster A/B evidence. Common rule for ALL classes: each cluster
was A/B-swept and the kept configuration maximizes the corpus — every
sweep flipped sibling rows green at the cost of the rows kept here,
so re-flipping any single row regresses its now-passing siblings
(often in other suites). Never chase a row one-sidedly; lift a class
by meeting its stated precondition, then re-run the whole matrix.

A. CGB double-speed / lcd-offset sub-cycle phase — 397 rows here
   (the *_ds / *lcdoffset* keys, incl. the 106 remaining sprites
   m3stat_ds rows and the ds residue inside every other cluster),
   (no age row is left in this class). In double speed one CPU M-cycle = 2
   dots; where a second-half commit (STAT pulse + its masks, mode-0
   flip, palette/VRAM/OAM access edge, OAM-DMA latch) sits inside
   that 2-dot cell is below the whole-dot timing contract's
   resolution (gambatte resolves 2 cc per ds dot). Lift: re-clock
   observable event commits to a half-dot (8 MHz) grid or phase-tag
   every PPU/APU event — a core timing-contract revision
   (ARCHITECTURE.md §Timing model), only worth attempting after the
   class-H sub-dot IF-flop proves the pattern. Gating the pulse
   masks off in ds was A/B-tested net-worse (~60 sibling
   regressions). INC-DS-1 (2026-06) lifted 43 sprites m3stat_ds_1
   rows via the cc+2 MID STAT mode-bit read — see the dated
   INC-DS-1 swap note at the end of this file.
   UPDATE 2026-06 (cc-reclock): the EVENT-layer half of "re-clock to a
   half-dot grid" is now built (the cc-granular `for cc in 1..=4` tick
   loop + `dot_phase`, net-zero — commit 22ee6fc), but a phase set at
   the speed switch was MEASURED to lift 0 of these rows: the m3stat/speedchange `_2`
   reads ride the cc-invariant END_PHASE StatMode/PalAccess overrides, and
   their answer needs the pixel-pipe END *dot* to move, not the M-cycle
   sample phase. The remaining lift is the full PIXEL-PIPE reclock
   (recalibrates ~6028 green dot-level cases incl. mealybug photos / the
   mode-3 fetch grid / the window machine) — separate architecture, not a
   revert-on-regression increment.
   UPDATE 2026-06-20 (R3 single-speed MID read CLOSED, end-to-end): the
   single-speed FF41 mode-bit read at cc+2 MID was re-measured + classified
   across the FULL battery (global spike + a DMG-gated attempt, both reverted)
   — NOT a harvestable lift on either model. The gambatte +19/−23 splits by
   model (model IS a read-site discriminator), so a !is_cgb gate isolates a
   DMG slice = gambatte +4/−1; but that DMG slice is the CROSS-ORACLE swap
   this project rejects: it also lifts +16 wilbertpol intr_2_mode0_*_nops
   (class E, 2016-era) while REGRESSING 4 currently-green gbmicrotest
   ppu_sprite0_scx{1,2,5,6}_b [Dmg] (class H — "don't chase one-sidedly"),
   i.e. dropping SameBoy-aligned hardware rows (forbidden). The CGB slice is
   the −22 class-A/B flip-POSITION swap m0_flip_events carries no render state
   to correct → the pixel-pipe reclock above. Golden drift stayed confined to
   the STAT/mode-0 cluster (zero photo/game/fetch-grid drift). Pinned closed
   by the unit test single_speed_ff41_keeps_end_view_under_every_edge (both
   models).
B. Speed-switch / HDMA sub-M-cycle seam — the dma/ + speedchange/ +
   oamdma *speedchange* rows (~165 here) plus mealybug hdma_timing-C.
   A/B sweeps over the pause constant
   (0x7FFE..0x8000 M), the DIV-reset cell, the trigger lead (0..3
   dots) and the service seam each flip one _1/_2 sibling per family
   at the cost of the other (see the speed-switch swap block below);
   the remainder is PPU dot parity / APU 2 MHz grid phase inside the
   pause — same precondition as class A.
C. APU 2 MHz write-grid phase — the sound/ rows (21 here) plus
   same-suite channel_1_freq_change_timing-cgb0BC. gambatte
   channel1.cpp anchors units at cc+2+cgb_*2: a model-specific
   sub-M-cycle write phase against the 128/512 Hz grids. Lift:
   per-model <4-dot write-phase modeling on top of tick-then-access;
   whole-M-cycle ordering tweaks break the same-suite
   channel_1_sweep* DIV-event schedule (see the
   ch1_init_reset_sweep_counter comment below).
E. 2016-era wilbertpol expectation chains — lives entirely in
   baselines/wilbertpol.txt (the intr_2_mode0 *_nops + -C families).
F. Asset/build defects + hardware-faithful divergences. No row of this
   class is baselined; its ROMs are exempt or leg-dropped, with the
   evidence at each suite's list:
   (1) EXEMPT 2026-12 (cannot pass on hardware as built): blargg oam_bug
   7-timing_effect (the single overruns its own text buffer; the
   howto-verified combined oam_bug.gb passes) → DEFECTIVE in blargg.rs;
   gbmicrotest dma_basic (stores no verdict) → TESTBENCHES, and
   halt_op_dupe_delay + stat_write_glitch_l154_d (unreachable expected
   values) → STALE_EXPECTATIONS in gbmicrotest.rs, whose corrected builds
   run from roms/gbmicrotest-fixed/.
   (2) TOSSED 2026-06 (exempted/leg-dropped, no longer run — defective
   Hacktix suites + defective reference-PNG assets, not in SameBoy's
   pass-all set): bully ×2 (real DMG fails its own reference; CGB
   downstream-timing) and strikethrough ×2 (undocumented glitch-sprite
   residue) → whole-suite exempt in smallsuites.rs; scribbltests scxly
   [Cgb] (green-LCD reference colors unreachable) and mbc3-tester [Cgb]
   (reference contradicts its own howto) → defective-asset CGB leg dropped,
   [Dmg] leg still runs. See each suite's own comments.
G. Upstream-tie-break-needed — dma/hdma_transition_speedchange_oamdma
   here (halted-block OAM-DMA +1; neither gambatte nor SameBoy
   models it — see its comment below). Keep asserted; lift on upstream
   evidence.
   REMOVED from this class 2026-08-06: same-suite channel_4_align and
   channel_4_freq_change. They were held here as "NR43 LFSR-corruption
   tables upstream documents as revision/unit-specific and partly
   non-deterministic", but SameBoy 1.0.2 PASSES both (verified with
   a mooneye runner built on SameBoy), so a second accurate emulator
   reproduces them and they are deterministic, chaseable rows.
H. One-dot conflicts / sub-dot event phase under the whole-dot
   contract (CONDITIONAL floor — exactly the population a sub-dot
   IF-flop model would arbitrate; re-probe all of it then):
   * the single-speed scx2/scx5 m2-dispatch-chained reads
     (m2int_m0irq, m2int_m3stat, oam_access, vram_m3, vramw_m3end,
     halt late_m0irq) vs the gbmicrotest hblank_int_scx*_if DMG-
     hardware FF0F races that pin the very dots we use;
   * the halt/ rows: halt-wake sampler staleness (the CGB/AGB
     start-of-cycle view of first-half PPU commits, unmodelled
     pending a per-model widening of the halt-wake mask) and its
     DMG second-half-commit law siblings. PROBED 2026-06 (AXIS-1, a
     per-model halt-wake sample phase: CGB/AGB mask the *whole* current
     M-cycle's IF commits, not just the second half — if_cycle vs
     if_late): it correctly lifts 15 halt/ rows (m1int_ly_2,
     lycirq_m2stat_2, late_m0int/m0irq_halt_m0stat_scx3_1b-4b,
     m0int/m0irq_m0stat_scx2_ds_2/scx3_2/scx4_2) AND ~24 dma/ *_2-round
     rows, but REGRESSES 13 green dma/ rows — 9 class-A ds
     (gdma/hdma_cycles_scx5_ds_1, hdma_late_disable_*_ds_1/2,
     hdma_late_enable_ds_lcdoffset1_1) and 4 class-B HDMA-seam single-
     speed (hdma_late_destl/length/wrambank_1, hdma_start_scx2_1). All
     four seam rows HALT to align then trigger HDMA, so the one-cycle
     wake shift moves their service seam: AXIS-1 is INSEPARABLE from
     classes A (ds) and B (HDMA seam) because gambatte's dma cycle/seam
     tests share the halt-wake alignment path. Net +27 but it grows the
     floor by 13 — reverted (hold-floor policy). RE-PROBED 2026-06 with
     a single-speed + no-HDMA gate (excludes the 9 ds) + a g-anchor
     attempt: the 4 single-speed seam rows STILL regress and CANNOT be
     gated — they have hdma_mode=Disabled/hdma5=$FF at the wake (the
     HDMA is armed by POST-wake handler code: LY=152→LYC1 STAT wake→
     ldff(55),$80→a late FF54/55/70 write racing line 1's mode-0 dot,
     a fixed PPU-anchored seam). The halt-HDMA re-fire (vram_dma_unhalt)
     already re-samples hdma_period at the shifted wake and is a no-op
     here, so NO re-fire/g-anchor patch can move them (verified vs
     gambatte memory.cpp intevent_unhalt). gambatte's CGB wake is +1
     M-cycle unconditionally (memory.cpp:301 cc+=4) yet renders out0;
     our whole-M-cycle AXIS-1 +1 lands the post-wake stream at out1 —
     same +1, different seam sub-phase. CORRECTED DIAGNOSIS 2026-06
     (workflow wcwot9hvs, measure→derive→verify, instrumented vs the
     real gambatte ROMs on CGB): AXIS-1 is the WRONG fix — a DOUBLE-COUNT
     of gambatte's CGB cc+=4. Our natural CGB wake already lands the
     post-wake stream at gambatte's POST-+4 phase (the seam $8000 read is
     dot-for-dot identical: our read at line1 dot256, trigger dot257,
     out0 = gambatte). AXIS-1 adds a SECOND +4 with no gambatte
     counterpart → seam out1. So do NOT pursue any halt-wake-phase fix.
     The 13 rows actually fail on the READ side (CGB, halt-independent):
     m1int_ly wants gambatte getLyReg (video.h:124-146 ly+1 when ≤6+4*ds
     cc remain in the line); m0int/m0irq_m0stat want getStat's line-start
     mode-2 window (video.cpp:811-813); lycirq_m2stat_2 wants mode 3
     (video.cpp:814-816, the PARKED CGB mode-3 +1-dot = hblank_ly_scx_
     timing-C). NOT cleanly liftable: a faithful getLyReg fires in every
     CGB line's last 6 dots and getStat changes every CGB line-start STAT
     read — both A/B-swept clusters (the 74-row CGB-C LY/STAT timeline,
     age/wilbertpol ly). late_m0int/m0irq_halt_m0stat_scx3 is a CGB-vs-
     CGB 3-step sweep: _1a/_2a(out0) + _1c-4c(out2) GREEN bracket the
     floored _1b-4b; widening the mode-2 read window drags the green _a
     reads in. Lift only by re-deriving the whole CGB-C LY/STAT read
     lattice jointly with the parked mode-3 +1-dot (sub-dot resolution),
     with the full gbtr matrix as the A/B gate — not a wake-phase patch.
   * cgbpal_m3 residue: the m3end *_3 (out0) rounds + plain _1/_2/_3 +
     m3start/read/write_m3start rows (the m3end scx2_1/scx5_1/scx5_ds_1
     out7 rounds were LIFTED by the whole-M-cycle palette block — INC-G3
     task 5, see the swap note at the end of this file);
     lyc/lycEnable/m1/m2enable enable-edge *_1 rounds, window/
     late_* sub-dot rounds and
     scx/scy_during_m3 single-dot write-cell residue;
   * gbmicrotest win*_b + ppu_sprite0_scx3/7_b (one-dot stalled-
     window flip lead, see baselines/gbmicrotest.txt).

(Census class D — the dot-serial OAM scan — was LIFTED by the
2026-06 scan rewrite: the single-speed oamdma late_sp*/halt_stat
family passes; its remaining _ds rows are class A half-dot races and
strikethrough's glitch sprite is class F.)
---------------------------------------------------------------------
oamdma/ residuals after the gambatte-core bus-conflict model landed
(write-side conflicts, CGB WRAM redirect, CGB invalid >=E0 sources,
CGB-C FEA0-FEFF extra RAM, FF46 mid-flight retarget), clustered by
mechanism:
* late_sp* _ds rows (+ late_sp39x_4, oamdma_late_speedchange_stat_2):
  two causes, both whole-cycle (re-measured 2026-12-05). (1) These ROMs
  never set LCDC.1 and CGB fetches objects regardless of it (SameBoy
  display.c `|| GB_is_cgb`); that alone lifts the x_ds_2 rows,
  late_sp39x_4 and speedchange_stat_2 but drops the x_ds_1 rows.
  (2) The double-speed pairs need the scan disconnect one ds M-cycle
  earlier at both edges than the single-speed pairs do (y_ds_1 too) —
  the late double-speed write that also parks late_sizechange*_ds_1.
  Both together are +10/−0 only with a speed-keyed DMA window, so they
  wait on the write frame. docs/hardware-state/ppu-render.md "CGB
  fetches with LCDC.1 clear".
* (resolved 2026-06: the srcFE00_* [Dmg] rows passed once DMG-family
  WRAM got its power-on stripe pattern — now ram_init.rs `dmg_wram`,
  the gambatte hwtests wram_dumper_dmg08 structure.)
* oamdmasrcC000_hdmasrc0000: the OAM-DMA x VRAM-DMA bus capture itself
  is modelled (interconnect.rs oam_dma_bus_capture; the
  hdma_transition_oamdma and oamdmasrc80_halt_*_read8000 siblings
  pass), but this ROM races the steal against the *end* of the OAM DMA:
  our block lands one M-cycle later on the OAM-DMA position grid, so
  the last capture (block offset $0B) is cut off by the transfer's end
  - the same M0-trigger/steal dot parity the dma/hdma_start_*_1 rows
  pin (see the mode-3 swaps block below).
scx_during_m3: the single-speed half of this cluster is CLOSED (the DMG
pre-output map lead + the never-matched prefill hunt not advancing the map
column; docs/hardware-state/ppu-render.md). The `_ds_*` rows below are NOT
class A — the "sub-cycle phase" reason was measured false 2026-07-30 (the
rotation legs commit on eight distinct whole dots, all the same half), and
34 of them were recovered 2026-07-31 on whole-dot terms: the double-speed
map lead is 2 like single speed on EVERY line, a write landing ON the
fine-scroll comparator lock takes the post-lock commit debt, and line 0's
double-speed FF43 write defers nothing (its STAT handler starts one
double-speed M-cycle later than on lines 1-143, having no prior-line OAM
carryover). The holdback runs at double speed too.

Moving the line-0 OAM pulse itself is REFUTED: it scores 1000 of the
1259-ROM double-speed corpus against 1019 for the tree it was measured on.
The pulse dot is bracketed within one double-speed M-cycle by
m2enable/disable_ly0_ds_{1,2} and the line-0 mode-1 carry's end is pinned to
the same dot by lycEnable/lycwirq_trigger_ly00_stat50_ds_1 and
m2enable/m2_late_m1disable_ly0_ds_1 (kernels disassembled). `lcdoffset` is
not a discriminator — both its legs are satisfied by the landed term.
See docs/hardware-state/ppu-render.md. Re-measured 2026-12-05: the move to
dot 1 with the FF43 line-0 arm removed scores +21/−29: 24 LYC-synced
streams co-instant with the line-0 rise, five line-0 double-speed write rows
(docs/hardware-state/cpu-interrupts.md "Line-start event placement
against SameBoy").

The three `spx2` rows [Cgb] show OBJ palette 0 colour 2, which their ROM
never writes: power-on palette RAM, per unit. They pass over the reference
unit's colour for that entry, which the suite starts CGB-flagged carts with
(`SHOWN_OBJ_COLOURS`; docs/hardware-state/power-on-ram.md).
`scx_m3_extend_1 [Dmg]` was recovered 2026-07-30; `scx_0761c0/_ds_5/_6`
[Cgb] by SameBoy's double-speed SCX instant with the map column formed on the
fetch step's first dot.
`old/offset_3/scx_during_m3_ds_3` [Cgb] is no longer a case: its bare picture
is a 2007 drawing superseded by the `_cgb04c` capture of the same kernel,
`scx_0360c0/scx_during_m3_ds_3`, which passes (`SUPERSEDED_BARE_PNG` in
gbtr/gambatte.rs; docs/hardware-state/line-start-timeline.md,
"Render-register writes").
The `scy_during_m3_*_ds_*` [Cgb] rows (spx09_ds_1/_2 lifted by the 6-dot CGB
object fetch): five missed by exactly ONE TILE
(8 px) and the rest by a few, so the mid-mode-3 SCY write reaches the map row
one fetch off. It is NOT the sampling lead: `map_scy_formed` gives double speed
d = 0 against single speed's 1-2, and raising it to 1 or 2 breaks five rows that
pass today (ds_1, ds_4, ds_7, spx08_ds_1, spx08_ds_2) without fixing any of
these. Note the ring is indexed per FETCHER STEP, not per tile — eight steps
wrap a slot, so a lead of 1-2 moves the sample inside the same tile fetch.
Re-tested with the ring WIDENED to 16 entries so a lead can reach past a whole
tile (verified equivalent at lead 0): leads 4, 6, 8, 10 and 12 all leave the
set at 15 failures with no recoveries. So it is not a shallow-ring artefact
either — the mid-mode-3 SCY sample is not the mechanism at all, and the
one-tile error lives somewhere else (the map column or the destination, not
the row).
The speedchange TIMA family passes (`Timer::stop_div_reset`). The STOP's DIV
reset lands on the divider's step at the end of the M-cycle after the operand
read, and the edge detector sees a tap that step raises only as far up the
ripple counter as the step's carry has come: the 16 kHz tap on CPU CGB C, not
the 4 kHz one (`timer::STOP_CARRY_REACH`; the `tima0{1,2,3}` rows against
`tima00_{1a,2a}`, and age-test-roms/speed-switch/spsw-tima-cgbBC).
docs/hardware-state/cpu-interrupts.md, "The switch's DIV reset", has the
rows.
late_sizechange*_ds_1: the reference has the FF40 write visible to the
scan from the start of its double-speed M-cycle, ours from the end — the
late double-speed write the oamdma late_sp* _ds block above also waits on
(docs/hardware-state/ppu-render.md, "Parked, measured").
(tima/ + div/ + serial/trigger_int8 cleared 2026-06: the late_retrigger
DMG/CGB splits are the dispatch-ack source sync-ahead — gambatte
Memory::ackIrq, see Interconnect::ack — and tc00_start_2/div/start_inc
were never a timer-tap quirk but the CGB-cart boot hand-off: the boot
ROM hands a DMG cart off later, so $143=$C0 carts get DIV $1E9C while
mooneye's DMG carts keep $2674 — see
Interconnect::apply_post_boot_state.)
Class W (window-Y) is EMPTY — every row it held has been recovered.
The three SameBoy-FAIL rows went first: they were floored on SameBoy's
verdict, but gambatte's `_outN` expectations come from hardware and SameBoy is
only a reference implementation, so the ROM was right. The CGB line-0
window-Y compare dot recovered them. The rest followed once the compare and
the activation instant were pinned properly:
  * the window-Y compare runs one dot earlier in double speed on EVERY line
    (`Ppu::wy_check`, dot 8 on CGB line 0 / 4 elsewhere, minus one in double
    speed), not just on line 0 — `late_wy_1toFF_ds_lcdoffset1_2`;
  * a WX < 7 window's `7 - WX` cut columns eat that much of the discard the
    activation waits out, so its lead is not a flat SCX&7
    (`Ppu::win_activation_lead`) — `late_scx_late_wy_FFto4_ly4_wx00_2`;
  * a mid-line SCX rewrite the fine-scroll hunt never absorbed leaves the
    window's screen position ahead of slopgb's WX match, so a compare firing
    inside that gap arrived after the real instant (`Ppu::wy_trig_dot`) —
    `late_scx_late_wy_FFto4_ly4_wx20_2`.
The last two are CGB-scoped: the same correction on DMG un-triggers those
rows' DMG siblings, which pass today. Moving the WX >= 8 MATCH by the skew
instead of the instant is REFUTED — it costs 3 other rows.
Class W2: the window line now pays the SCX fine-scroll discard it activates
into (see docs/hardware-state/ppu-window-wy.md), which moves these `scx5_ds`
pairs one rung. `late_disable_scx5_ds_1` is SameBoy-FAIL (sb=3, want=0) —
Re-measured with failures and recoveries separated (two earlier verdicts this
session were misread counts). These hold: extending the DMG re-enable pending
rule to CGB double speed recovers nothing, and `late_wx_ds_2` fails with the
WX un-catch disabled as well as enabled, so that rule is not implicated in it.
The `m2int_wxA6_*_m0irq_2` rows are SOLVED, and they were never a
window-length question: the sibling pair differs by one inserted NOP shifting
`LDH A,(FF0F)`, so the wanted 2 is the STAT interrupt FLAG. The ROM clears IF
at ly1 dot 69 and reads it at dot 252 or 256, and slopgb raised at 261 — the
window-extended flip — so both legs read 0. A WX = 0xA6 window renders
nothing, so its IRQ latch belongs at the bare-line end (254 + SCX&7) while the
visible mode bits keep the extension: SameBoy's two-latch split, now built as
`Ppu::irq_done` feeding `mode_for_interrupt`'s `prev_done`. Recovered the four
m0irq rows plus m0enable/enable_wxA6_2x_spxA7_ds_{1..4}. `spxA7_m3stat_4`
below does NOT follow — it reads a STAT mode, not the flag.
`late_disable_late_scx03_wx0f_2` [Cgb] lifted: a clear sampled up to four
dots past the stop cut-off calls a decided window start off
(`Ppu::window_start_called_off`).

--- mode-3 write-effect wave swaps -------------------------------------
These entries regressed when the mode-3 write strobe, the SCX position-
comparator hunt (SameBoy render_pixel_if_possible) and the line-0 OAM
IRQ event rules (gambatte mstat_irq.h doM2Event) replaced the previous
test-fitted models, and stayed after the window-machine + prefill-
sprite wave (which removed most of the original block and netted ~+100
more legs) and the fetch-grid wave (eff-sampled fetch reads, free-
running fetcher through sprite stalls, DMG 6-dot OBJ fetch base —
which flipped 24 rows of this file: bgtiledata/bgtilemap spx [Dmg],
scx_during_m3 spx0-2, scy spx08/0A [Dmg], sprites/space wx7_ds,
window/late_disable_spx10). What remains is sub-dot residue of those
models; documented as swaps rather than reverted.

Speed-switch / HDMA rework residuals (documented strictly-more-accurate
swaps): the STOP pause (gambatte cc+0x20000+4), the gambatte-shaped
HBlank-DMA engine (M-cycle bus steal, halt deferral, 16-bit dest
counter) and the DIV-reset cell flipped 101 rows green in this file
(plus age spsw-stop-prefetch, mealybug hdma_during_halt-C, same-suite
gdma_addr_mask/hdma_lcd_off) at the cost of the rows below, all
adjacent-cycle (_1/_2/_3 or a/b) siblings of rows that now pass. A/B
sweeps over the pause constant (0x7FFE..0x8000 M), the DIV-reset cell
(entry vs post-read), the trigger lead (0..3 dots) and the service seam
(instruction vs M-cycle, read-yield vs write-commit) each flipped one
sibling per family at the cost of the other: the remainder needs sub-
M-cycle phase (PPU dot parity / APU 2 MHz grid vs the 2-dot double-
speed M-cycle), unrepresentable under the whole-dot timing contract.

* ch2_nr52 *a phases + late_m3speedchange/tima/read_hdmadst00/_hdma5 +
  m3wakeup/late_enable/oamdma speedchange rows: pause-end and
  wake alignment, one half-cell off.
* hdma_vs_m0int_pc_scx1_1: bus steal inside an opcode-fetch cycle vs
  the interrupt dispatch sample (traded for the hdma_start_2 family).
* lcd_offset/offset3_lyc99int_m0stat_count_scx1_2: traded for its
  offset1_*_scx2_2 sibling.
(2026-12-06: no dma/ row is left here. The HBlank-DMA request meeting the
M-cycle after a HALT or STOP opcode, the opcode-fetch-only block seam and
the first M-cycle after the pause are derived in docs/hardware-state/dma.md,
"An HBlank request in the M-cycle after HALT or STOP".)

--- window-machine wave swaps ------------------------------------------
These entries regressed when the gambatte window machine landed (WX
comparator incl. prefill matches, winYPos counting, LCDC.5 abort with
live BG column, DMG WX=166 carryover, discrete weMaster sampling +
delayed wy2, WX pipeline commit one dot after the palette strobe,
prefill sprite fetches pausing the SCX hunt). The wave nets +106 legs
in this suite alone (and 11 mealybug legs, 6 of them pixel-perfect
ROMs); each row below is a sub-dot race the same families' sibling
rounds now pin green:
* late_wy ds/lcdoffset1 _1 rounds: the wy2 catch-up delay in double
  speed / with the LCD phase offset by one T-cycle is between our dot
  grid points (the _2/_3 rounds and all normal-speed rounds pass with
  wy2 = +6 dots CGB / +5 ds / +2 DMG); fixing one round flips its
  sibling (A/B swept over wy2 in 2..=10).
* late_wy_FFto2_ly2_scx5_2 / late_disable_1 [Cgb]: same sub-dot class,
  the scx5/disable variants move the comparator dot one cycle across
  our wy2/abort commit (their _1/_3 siblings pass).
* sprites/space/10spritesPrLine_wx6_m3stat_ds_2: WX=6 prefill window +
  10-sprite pile-up in double speed; round _1 (previously failing)
  passes with the prefill walk, round _2 needs the ds sub-dot grid.

--- documented swaps: STAT mode-2 pulse wave (2026-06) -------------------
The line-start OAM IRQ event model (pulse at dot 0, second-half-commit
dispatch/halt masks, mode-3 OAM blocking level — see ppu/mod.rs docs)
flipped 162 rows of this suite to pass (miscmstatirq, m2enable,
lycEnable, m1, m2int_m3stat, window, lycm2int, enable_display, ...) and
regressed the 51 rows below. A/B evidence: the pre/post matrix sweeps in
the wave's commit. Clusters:
* *_ds rows (38): the CGB double-speed sub-cycle phase of the pulse and
  its masks is not separately modelled — the dot-0 commit's position
  within the 2-dot ds M-cycle differs from the single-speed second-half
  geometry; gating the masks off in ds was A/B-tested and is net worse
  (it breaks ~60 *_ds_2 phase siblings).
* m2int_m2irq (4 non-ds + late_retrigger_ds_1): IF-read visibility in
  the handler one cycle after dispatch — needs the exact gambatte
  doM2Event IF-ack ordering. late_retrigger_ds_1 joined 2026-06 as the
  flip side of the dispatch-ack sync-ahead's double-speed window
  (Interconnect::ack): the whole-ds-tick LCD window flipped six other
  *_late_retrigger_ds_2 rows (m1/ly0/lyc153int/irq_precedence) but
  reaches this family's anchor-shifted pulse one round early; a 1-dot
  ds window was A/B-tested and un-flips all six for this one row.
* m2enable disable/late_enable_m0disable + m0enable/lcdirq_precedence/
  lycm2int (9 non-ds): enable/disable-edge corners where gambatte's
  conditional blocking predicates differ from the plain blocking level
  (e.g. m0irq_ly44_lcdstat28 expects the m0 IRQ to fire with the m2
  enable set) — needs the per-source doM0Event/doM2Event predicates.
(`wx17_weoff_wxA5_weon` [Cgb] lifted: the clear landed on a window fetch's
tile-number read, and that fetch still draws the window — SameBoy decides
window-or-BG on the fetch's first dot.)

--- mode-0 event-grid re-derivation: documented swaps (2026-06) ---
The joint flip/IRQ re-derivation (visible flip + IRQ at pipe end - 2,
see ppu/render.rs m0_flip_events) flipped 117 rows of this suite to
pass (window/, m0enable/, bgtiledata/, bgtilemap/, enable_display/,
speedchange/, scy/, dma/ and others) plus 46 gbmicrotest, 6 wilbertpol,
2 mealybug and 2 age rows, with mooneye 439/439 and the mealybug
photographs intact. The rows below are the documented residue:
 - m2int_m0irq/m2int_m3stat/oam_access/vram_m3/vramw_m3end scx2/scx5
   rows: their m2-dispatch-chained reads see our IF/flip one dot
   earlier than these references, while the gbmicrotest
   hblank_int_scx*_if_b/c FF0F races (DMG hardware) pin the very dots
   we use — a one-dot conflict through two different measurement
   chains that needs sub-dot IF-flop modeling to arbitrate.
 - *_ds_* rows: the CGB double-speed sub-cycle phase of the flip/IRQ
   (we model a 1-dot lead in ds) — same class as the pre-existing
   documented ds swaps.
 - window/late_* + enable_display/bgtilemap edge rows: one-dot
   placement of the un-flip refire and the lcd-enable line-1 grid.

--- per-source STAT predicate port: documented swaps (2026-06) ---
The gambatte mstat_irq.h / lyc_irq.cpp predicate port (per-source
events with delayed FF41/FF45 copies, the DMG STAT-write glitch and
CGB write-trigger branch tables, the line-start pulse write-reach —
see Ppu::stat_update_tick) flipped 78 rows of this suite to PASS
(m1, m0enable, lycEnable, miscmstatirq, m2enable, lcdirq_precedence)
plus gbmicrotest oam_int_if_level_c-consistency and scribbltests
scxly [Dmg]. The 10 rows below are the flip side: every one is a
double-speed or lcd-offset *_1 round whose *_2 sibling (and the whole
single-speed ladder) now passes — the delayed-copy guard windows are
machine-cycle quantities (`cc + 2*cgb`, `time_ - cc > 2`) whose ds
sub-cells fall between our dot-grid write cells, same class as the
pre-existing "*_ds rows" swap blocks above. A/B: halving the ds
staging (3 -> 2 dots) flipped the eight *_ds_1 disable rows green at
the cost of these enable rounds; no constant satisfies both without
sub-dot write phase.

--- INC-DS-1: sub-dot STAT mode-bit read (2026-06) -----------------------
[Deleted 2026-12-07 with the FF41 read-law table, together with the INC-G3
task 6 block below: once FF41 was read from the derived timeline the CPU
never took this view, and `Ppu::derived_stat` answers these rows.]
First class-A double-speed lift of the sub-dot event-phase ladder. The
CGB double-speed FF41 mode bits read at the cc+2 MID phase: a third PPU
edge `Ppu::m0_stat_flip` (set in m0_flip_events on SPRITE-extended lines,
`r.fetched != 0`) → `Interconnect::stat_mode_edge` (the flip's dot-END
commit eighth; `stamp_blocks` vs the MID observer = the old half-split
`2*(i+1) > dots`) forces the FF41 low mode bits to 3 (the pre-flip mode 3)
when a sprite-line m3→m0 flip lands in the read M-cycle's second half AND
double_speed AND lcd_enabled. Removed 43 sprites m3stat_ds_1 rows from this
file (961 -> 918) at zero regression — the conservative half-split endpoint.
The half-split axis was SUPERSEDED by INC-G3 task 6 (whole-M-cycle block, see
its note below): the dot-END half-split caught only the 2nd-half flips; the
whole-M-cycle block adds the 1st-half-flip rows. The remaining sprite-line
gate (dropping it floors 5 bare-line reads — dma gdma/hdma_cycles_scx5_ds_2,
lcd_offset m0stat_count_scx1_ds_2, a different chain offset) is kept. The bare
leaks reach FF41 through the m2-dispatch / DMA / lcd-offset chains at a
different sub-cycle offset than the sprites direct poll — the parked
multi-chain CPU↔PPU sub-cycle-phase problem (CLAUDE.md sub-dot bullet).

--- INC-G3 task 5: whole-M-cycle CGB palette block (2026-06) --------------
First lift driven by the eighth-grid `event_phase(kind,...)` seam (INC-G3
scaffold): the CGB palette-RAM unblock commits at the M-cycle END, not its
midpoint. `event_phase(EdgeKind::PalAccess, ..)` returns phase 8 (cc+4) so a
cc+2 MID FF69/FF6B read stays $FF for the ENTIRE straddle M-cycle and the
palette reads back only next M-cycle — one observer grid later than the
OAM/VRAM dot-split (the palette unblock physically lags the pixel-pipe end,
gambatte cgbpAccessible vs m0Time). The earlier half-split under-blocked the
geometries where the lx==160 pipe-end lands in the M-cycle's FIRST half.
Removed 3 rows from this file: cgbpal_m3end scx2_1 / scx5_1 / scx5_ds_1
(out7). NOT an A/B swap — full gbtr confirmed zero cross-suite regression
(mealybug photos, age/wilbertpol, every CGB palette read green). Residual
cgbpal_m3end floored here: the *_3 (out0) rounds + plain _1/_2/_3 +
m3start/read/write_m3start rows (a different read offset / write cell, not
the straddle-M-cycle block).

--- INC-G3 task 6: whole-M-cycle double-speed FF41 STAT-mode block (2026-06) -
Second lift on the `event_phase(kind,...)` seam: `event_phase(StatMode)` now
returns phase 8 (cc+4 = END), like PalAccess. INC-DS-1's dot-END half-split
held mode 3 only when the sprite-line m3->m0 flip landed in the read
M-cycle's SECOND half (+43); the whole-M-cycle block holds it regardless of
which dot the flip lands on, lifting the +84 residual sprite `m3stat_ds_1`
(out3) rows whose flip lands in the FIRST half. Net-positive A/B trade
(half-dot-grid branch policy): removed 87 rows (84 `sprites[/space]
*_m3stat_ds_1` + the 3 `late_sizechange_sp00/01/39_ds_2` out3), added the 3
`late_sizechange_sp00/01/39_ds_1` (out0) — a net-neutral in-cluster swap
(whole-M-cycle forces both the _1 and _2 size-change reads to mode 3; the _2
siblings want it, the _1 do not, and no `event_phase` offset separates them).
Net floor -84 (915->831). ZERO cross-suite cascade (age/mealybug/gbmicrotest/
mooneye2022/blargg/wilbertpol all green; mooneye 439 + 600 lib green). Kept
gates: sprite-line (`m0_stat_flip = r.fetched != 0`) and `double_speed` — the
latter load-bearing, not belt-and-braces (single-speed m3stat shares this one
stamp but wants the mode-0 end view: probe LIFT 0/REGRESS 30, cross-oracle;
see interconnect.rs `stat_mode_override_requires_double_speed`). Residual
m3stat_ds still floored: the window `wx` cases (a different stall-flip phase
via the silent advance_lx pipe-end path, `m0_stat_flip` never set), the
m2int/speedchange dispatch reads (per-read-chain sub-cycle offset), and the
speedchange `_2` (dot-+/-1-off, needs the cc-granular pixel-pipe reclock).

--- INC-G3 task 7: IF-flop set/read race — OUT OF SCOPE (cross-oracle) -------
The single-speed m2int_m0irq / wilbertpol intr_2_mode0_*_nops cluster is an
irreducible cross-oracle swap, not a missing calibration. gbmicrotest
hblank_int_scx*_if pins the very FF0F dots gambatte's m2int reads contradict
(siding with gambatte forfeits 46 gbmicrotest + 117 gambatte + 2 mealybug +
2 age rows — see wilbertpol.txt intr_2_mode0 note), and the G2c ack-countdown
tag that lifted the gambatte side broke the canonical `intr_2_mode0_timing`
mooneye test. Lifting needs a real sub-cc IF flip-flop set/read race model or
a full cc-granular pixel-pipe reclock (recalibrates ~5944 green dot-level
cases incl. mealybug photos), not an `event_phase` offset. Not attempted; the
ceiling was pinned by `stat_mode_override_requires_double_speed` (deleted
2026-12-07 with the stamp it tested).

--- C3 FLIP swap block (2026-07-12) ---
The eager-value clock became the production default (interconnect.rs
eager clock is now the only path). 327 rows above now pass and
were removed; the 44 rows below are the eager-flip's SameBoy-FAIL trades —
gambatte cgb04c/dmg08 reference values SameBoy also does not produce
(classify_cgb_regr.py 37/37 BUG=0, classify_dmg.py 6/6 BUG=0, scy PNG row
SameBoy non-black). Floor classes: A (CGB ds/lcdoffset sub-dot),
B (m1/lycEnable/m0enable/m2enable dispatch-frame cgb04c-vs-SameBoy),
window render-length.
--- polled bare-line mode-0 read edge (2026-08-06) ---
The CGB polled bare-line FF41 exit moved from `2*flip + 2` to `2*flip - 2`
half-dots: SameBoy's own trace of these ROMs puts its visible mode-0 edge at
`173 + SCX&7` dots from the mode-3 entry and its read at 172 (`_1`, mode 3) /
176 (`_2`, mode 0), which the slopgb read frame reaches at `flip - 5`. Lifted
8 rows here (dma/{g,h}dma_cycles_*_scx{2,3}_2, display_startstate/
stat_scx{2,3}_2) + 2 in wilbertpol.txt, no row lost. DMG polled reads and
post-STOP shifted frames keep their old constants. [All of it deleted
2026-12-07 with the FF41 read-law table: FF41 is the post-tick
`Ppu::derived_stat`, docs/hardware-state/ppu-timing.md "FF41 reads".]
--- CGB line-start dispatch-ack widening (2026-08-06) ---
The 6-dot line-start `ack_squash_dots` widening now applies on CGB too,
except when the ack lands on line 0 — CGB decouples its line-0 emission to
dot 4, a full M-cycle past a dot-0 ack, so that rise is delivered. Lifted the
[Cgb] legs of ly0/lycint152_lyc{0,153}irq_late_retrigger_2 and
m1/lycint{143_m1irq,_vblankirq}_late_retrigger_2 (+4/-0); an unscoped CGB
widening costs lyc153int_m2irq_late_retrigger_1 [Cgb] instead. See
docs/hardware-state/cpu-interrupts.md "Dispatch-ack source sync-ahead".
--- CGB single-speed map-select fetch view (2026-08-06) ---
A CGB fetch step forms its address on its first dot, so a mid-mode-3 LCDC
write must land a dot ahead of the read to reach it (`Ppu::fetcher_step`,
`line_clock::lcdc_pipe_lag`). Lifted bgtilemap_spx09_{1..4} [Cgb] here plus
the four mealybug m3_lcdc_{bg,win}_map_change{,2} [Cgb] photos.
--- SS window+sprite exit arm (2026-08-06) ---
m2int_wxA6_spxA7_m3stat_4 [Cgb] lifted by arm 8-spr-SS, the single-speed twin
of the DS window+sprite exit: a WX>=$A0 window WITH sprites matched no arm at
all and fell back to the raw native mode. The offset is bracketed, not pinned
— `_4` needs >4 and `_5` needs <14 (6/8/10/12 all score +1/-0). See
docs/hardware-state/ppu-timing.md "The single-speed window+sprite exit".
```

## wilbertpol.txt

```text
Discovered 2026-06-11 by running the full 561-case matrix; every protocol
failure below still exits via the 0xED protocol with non-Fibonacci
registers (no timeouts). This fork carries ~40 LY/STAT-edge tests beyond
the modern mooneye suite with 2016-era expectations, so many of these are
expected to be legitimately hard; shrinking this list is the tracked
progress, growing it is a regression.

Floor classes (letters per the index in baselines/gambatte.txt): the
whole file is class E (2016-era expectation chains rejected in favor of
the modern corpus — lift condition: a sub-dot IF-flop model, class H's
precondition, may reconcile both grids; re-probe every row then). Do
not chase any -C or _nops
row one-sidedly: each cluster below names the modern rows that pin the
opposite side of its trade.

Failure clusters (re-baselined 2026-06: the STAT mode-2 pulse wave
flipped intr_2_timing ×6 and stat_write_if-GS ×4 to pass):
 - acceptance/gpu, CGB-only -C variants: run on CgbE and Agb, not Cgb
   (CPU CGB C). Their LY/LYC expectations are the later revisions':
   SameBoy fails ly_lyc-C, ly_lyc_144-C, ly_lyc_153-C, ly_lyc_0-C,
   ly_new_frame-C and ly_lyc_153_write-C at CGB C and passes all six at
   CGB E and on the AGB, and the CPU-CGB-C captures (gambatte cgb04c,
   age ly-dmgC-cgbBC) pin the opposite values at the same M-aligned dots
   (the previous line's LYC flag already clear, one M-aligned 153-read).
   All -C rows pass on CgbE and Agb, hblank_ly_scx_timing-C included: its
   per-SCX ladder is the halted CGB waking one whole M-cycle after the
   mode-0 rise (docs/hardware-state/line-start-timeline.md, D2).

--- acceptance/timer ---
```
