# Final de-bias pass

State date: 2026-12-11. One clean-room session on the `rederive` tree (the
clone's single commit `5565be1`). Inventory: [debias-inventory.md](debias-inventory.md).

- [Result](#result)
- [Method](#method)
- [Baseline](#baseline)
- [Mutation census](#mutation-census)
- [Candidates handled](#candidates-handled)
- [Behaviour changes](#behaviour-changes)
- [Decided by evidence, not landed](#decided-by-evidence-not-landed)
- [Not reached](#not-reached)
- [Gates on the final tree](#gates-on-the-final-tree)
- [Commands relied on](#commands-relied-on)

## Result

- 63 mutations and two probes measured (numbered 1-75; the tables list every
  one kept) against the gbtr census (the APU had none before), covering 34
  inventory rows and the CGB single-speed WY total.
- Behaviour changed in one place, on die evidence: a sweep tick inside the
  restart's own calculation (APU-28). Two staging arms that no input can
  reach with an effect were deleted (PIPE-18, PIPE-19).
- Census identical to the baseline, golden untouched, no oracle exemption
  added, no save-state change.
- One more rule is decided by the die against the oracle and is **not**
  landed (PIPE-10, the object term of the mode-0 lead): 66 oracle cases
  differ and their exemptions were not built.

## Method

Per candidate: read the ROM sources that exercise it, look for the hardware
document behind it, then switch the rule off (or to the alternative the
evidence names) in a scratch copy of the clone and compare the gbtr census
with the baseline. The scratch copy carries one switch per mutation (an
environment variable read by a module that exists only there; see
[Commands relied on](#commands-relied-on)), so one build serves every
mutation; the control run (no switch) equals the baseline. "Golden"
is `golden_fingerprint` in the same run: it is this emulator's own output,
so a moved line is a census result (the rule is exercised), never evidence.

Verdicts: **re-sourced** (the mutation moves hardware-sourced rows; the
comment now cites them), **changed** (the evidence decides against the
oracle and the census stays identical), **deleted**, **oracle only kept**
(nothing moves and no document decides; the comment says what would settle
it).

Row provenance used below: gambatte rows tagged `dmg08` / `cgb04c` with an
out value in the file name are hardware-labelled hex results; gambatte picture rows are
judged against the suite's PNGs; age rows are verified on the devices in
their file names; mooneye rows on the devices in the suite's README;
SameSuite rows on a CPU CGB E, and the `-cgb0BC` ROM on a CPU CGB C;
mealybug `[Cgb]` references are drawn by the author's emulator.

## Baseline

`SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=<file> cargo test --offline -p
slopgb-core --test gbtr` on the untouched clone: 232 functions pass, 2
ignored; the census has 7204 lines: 7199 `pass` rows and the harness's five
`demo` self-test rows (3 pass, 2 fail by design). `fingerprint.txt`: 9020
lines, md5 `57b41f4f0b3f2bb690bbf6480e67af19`.

## Mutation census

"Rows" is the number of census rows that fail; "golden" the number of
drifted lines (same = none). `-` / `+` is one dot (two half-dots) sooner or
later.

### APU

| # | ID | Mutation | Rows | Golden | Rows that fail |
|---|---|---|---|---|---|
| 1 | APU-2 | no duty step-back on a non-trigger NRx4 write | 2 | 3 | SameSuite `channel_1_freq_change_timing-cgb0BC` [Cgb], `-cgbDE` [CgbE] |
| 2 | APU-3 | no CPU CGB E retrigger step | 0 | same | |
| 3 | APU-4 | the first trigger after power-on takes the step too | 0 | same | |
| 4 | APU-12 | an unlatched volume holds at a rail instead of wrapping | 0 | same | |
| 5 | APU-13 | the arming never sets the rail latch | 8 | 8328 | mooneye `misc/boot_hwio-C`, `misc/bits/unused_hwio-C` [Cgb, CgbE, Agb]; wilbertpol `misc/boot_hwio-C` |
| 6 | APU-14 | an NRx2 write over a railed volume reads the old period as 0 | 0 | same | |
| 7 | APU-20 | `level_mask` is the selected stage alone | 0 | 1 | (golden: `channel_4_lfsr_15_7` [Cgb]) |
| 8 | APU-21 | CPU CGB E compares the selected bit alone | 0 | same | |
| 9 | APU-22 | the DMG / C NR43 clock does not force bit 6 | 0 | 1 | (golden: `channel_4_lfsr_7_15` [Cgb]) |
| 10 | APU-23 | no divider reload on an NR43 write in a counting cycle | 1 | 2 | SameSuite `channel_4_freq_change` [CgbE] |
| 11 | APU-28 | a tick inside the restart's calculation writes the cleared latches' sum | 0 | same | |
| 12 | APU-29 | step 0 does not stall a running calculation | 1 | same | SameSuite `channel_1_sweep_restart` [CgbE] |
| 13 | APU-26 | the APU reset leaves the sweep timer at 0 | 0 | same | |
| 14 | APU-27 | the APU reset leaves the write-back disarmed | 0 | same | |
| 15 | APU-15 | channel 4's restart keeps the envelope hold | 0 | same | |
| 16 | APU-24 | DMG start wait 2 instead of 6 | 0 | 1 | (golden: gbmicrotest `audio_testbench` [Dmg], audio) |
| 17 | APU-25 | the DMG noise counter does not run from power-on | 0 | 1 | (golden: the same line) |
| 18 | APU-19 | no CPU CGB C double-speed trigger lag | 0 | same | |
| 19 | APU-8 | no PCM34 hide on CPU CGB C | 0 | 5 | (golden: `channel_4_{align,delay,equivalent_frequencies,frequency_alignment,lfsr_7_15}` [Cgb]) |
| 20 | APU-6 | no PCM12 hide on CPU CGB C | 1 | 22 | SameSuite `channel_1_freq_change_timing-cgb0BC` [Cgb] |
| 21 | APU-5 | a write-back on a reload leaves 2 cycles | 0 | same | |
| 22 | APU-44 | NR52 power-on keeps the wave sample buffer | 16 | 8 | SameSuite `channel_3_{and_glitch,delay,first_sample,freq_change_delay,restart_during_delay,restart_stop_delay,shift_skip_delay,wave_ram_sync}` [CgbE, Cgb] |
| 23 | APU-37 | the speed switch's select move counts as a sampler edge | 3 | 3 | gambatte `speedchange/{speedchange_ch2_nr52_ds_2b,speedchange2_ch2_nr52_2b,speedchange4_ch2_nr52_2b}` [cgb04c] |

### PPU write staging (PIPE-6, PIPE-18, PIPE-19, PIPE-20)

Totals are half-dots from the stage (the write M-cycle's start) to the
pipeline view.

| # | Rule | Total | Rows at `-` | Rows at `+` |
|---|---|---|---|---|
| 30, 31 | CGB double speed, every register but WX and LCDC | 8 | 15: gambatte `scx_during_m3/*/scx_during_m3_ds_*`, `scy/scy_during_m3_spx08_ds_{1..4}` (pictures) | 88: `m2int_m3stat/scx/late_scx4_ds_1` [cgb04c] and the `_ds` pictures |
| 32, 33 | CGB single speed, SCY and SCX | 14 | 22: gambatte `scy/*` and `scx_during_m3/*spx1` pictures, mealybug `m3_scy_change{,2}`, `m3_scx_high_5_bits{,_change2}` [Cgb] | 19: `scx_during_m3/scx_m3_extend_1` [cgb04c], pictures, the same mealybug rows |
| 34, 35 | CGB single speed, palettes (12 on CPU CGB C, 10 on E and AGB) | 12 / 10 | 8: age `m3-bg-bgp` [Cgb, CgbE]; mealybug `m3_bgp_change{,_sprites}`, `m3_obp0_change`, `m3_lcdc_obj_en_change_variant`, `m3_window_timing{,_wx_0}` [Cgb] | the same 8 |
| 38, 39 | DMG SCY | 12 | 25: gambatte `scy/*` [Dmg] pictures, mealybug `m3_scy_change` [Dmg] | 7: the same families |
| 40, 41 | DMG WX | 14 | 3: gambatte `window/late_wx_scx2_2` [dmg08], mealybug `m3_wx_{5,6}_change` [Dmg] | 2: `window/late_wx_scx3_2` [dmg08], `m3_wx_6_change` |
| 42, 43 | DMG SCX where the write cannot change the line's length | 12 | 54: age `m3-bg-scx` [Dmg], `scx_during_m3/scx_m3_extend_1` [dmg08], mealybug `m3_scx_high_5_bits` [Dmg], gambatte pictures | 12: gambatte pictures, `m3_scx_high_5_bits` |
| 44 | the same, after-lock guard off (total 6 there) | | 55: the same families | |
| 45 | the same, before-lock guard off | | 28: `m2int_m3stat/scx/late_scx4_2`, `scx_m3_extend_1`, `window/late_scx_late_disable_0`, `window/arg/late_scx_late_wy_FFto4_ly4_wx20_3` [dmg08]; mealybug `m3_scx_low_3_bits` [Dmg] | |
| 46 | SCY stage without the dot-parity term (2 fixed) | | 0, golden same | |
| 47 | SCY stage 3 fixed | | 7: gambatte `scy/*` [Dmg], `m3_scy_change` [Dmg] | |
| 48, 49 | CGB single speed WX | 14 | 1: `window/late_wx_scx3_2` [cgb04c] | 5: `window/late_wx_{1,ff_07_1,ff_0f_1,wx03_1,wx0f_1}` [cgb04c] |
| 50, 51 | CGB single speed, WY, SCY on the LCD-on line, LCDC with the LCD off | 12 | 0, golden same | 0, golden same |
| 52, 53 | CGB SCX on the LCD-on line | 8 | 1: `enable_display/ly0_late_scx7_m3stat_scx0_2` [cgb04c] | 1: `ly0_late_scx7_m3stat_scx1_1` [cgb04c] |
| 54, 55 | CGB double speed WX | 10 | 3: `window/late_wx_ds_2` [cgb04c], two `window/on_screen` pictures | 1: `window/late_wx_scx5_ds_1` [cgb04c] |
| 56, 57 | the double-speed SCX stage arm at 1 / 3 dots | | 0, golden same | 0, golden same |
| 58 | its LCD-off arm at 2 | | 0, golden same | |
| 73 | probe: panic on an odd dot at a single-speed SCY stage | | 1: blargg `cpu_instrs` [Cgb] panics; no DMG-family row does | |
| 75 | probe: panic when the bus's and the PPU's speed flags differ at a staged write | | 0 | |

### Mode 0, STAT, window, VRAM DMA

| # | ID | Mutation | Rows | Golden | Rows that fail |
|---|---|---|---|---|---|
| 59 | PIPE-10 | lead 1 instead of 2 | 135 | 125 | age `halt-m0-interrupt`, `stat-int` [Dmg, Cgb, CgbE]; gambatte `halt`, `irq_precedence`, `enable_display`, `lcd_offset`, `lyc0int_m0irq` |
| 60 | PIPE-10 | lead 3 | 288 | 244 | those, and age `stat-mode-sprites`, `oam-read-{cgbE,ncmE}`; mooneye and wilbertpol; gbmicrotest |
| 61 | PIPE-10 | no extra dot after an object fetch | 0 | same | |
| 62 | PIPE-10 | two extra dots after an object fetch | 164 | 134 | age `stat-mode-sprites`; gambatte `sprites/*` (107), `oamdma/late_sp*`; mooneye `intr_2_mode0_timing_sprites` on seven models; wilbertpol `intr_2_mode0_timing_sprites*` |
| 63 | PIPE-10 | no double-speed term | 123 | 120 | age `stat-int`, `stat-mode-sprites-ds` [Cgb, CgbE]; gambatte `m0enable/*_ds_*`, `sprites/*_ds_*`, `halt/*_ds_*` [cgb04c] |
| 64, 67 | STAT-22 | the mode-0 source drops on dot 3 / 5 instead of 4 | 0 / 0 | same | |
| 65 | STAT-22 | it never drops | 161 | 150 | age `halt-m0-interrupt`, `stat-int`; gambatte `halt`, `irq_precedence`, `enable_display`, `dma/hdma_vs_m0int_pc_scx1_2` |
| 66 | STAT-23 | `m0_unflip` does nothing | 0 | same | |
| 68 | MISC-7 | a CGB LCDC.4 set with the LCD off arms the tile-data glitch too | 0 | same | |
| 70 | VDMA-16 | no dispatch guard on the VRAM DMA service | 0 | same | |
| 71 | WIN-11 | a CGB request is not cleared at the last pixel position | 30 | 24 | age `stat-mode-window-{cgbBCE,ds-cgbBCE,ncmBCE}` [Cgb, CgbE]; gambatte `window/m2int_wxA6_*` [cgb04c] (24) |
| 72 | WIN-10 | a CGB start whose clear lands on its first dot restarts the fetch | 5 | 7 | gambatte `window/late_disable_early_scx00_wx{0f,11}_ds_1`, `late_disable_early_scx03_wx0f_1`, `late_disable_late_scx03_wx0f_1`, `late_disable_scx3_0` [cgb04c] |

## Candidates handled

| ID | Rule | ROM sources read | Evidence | Mutation | Verdict |
|---|---|---|---|---|---|
| APU-2 | duty step-back on a non-trigger NRx4 write near a tick | SameSuite `channel_1_freq_change_timing-{cgbDE,cgb0BC}.asm`: NR14 = `$87` at period `$7FC`, then NR14 = `$00` N cycles on, PCM12 read at once and 16 cycles later; single and double speed | the ROM's table (CPU CGB E; `-cgb0BC` on CPU CGB C) | 1: 2 rows | **re-sourced** (`apu/pulse.rs` `write_period`). The `$700` bound stays oracle only: the ROM writes only `$7xx` to `$0xx` |
| APU-3, APU-4 | CPU CGB E retrigger step; first-trigger exception | SameSuite `channel_1_restart.asm`: every retrigger at period `$7FC`, so the `$400` condition never holds; its header says the phase does not reset | Pan Docs `Audio_details.md`: the duty step counter moves with its timer and is reset only by APU off | 2, 3: nothing moves | **oracle only kept**, comment now says no row exercises it and names the ROM (`apu/pulse.rs` `retrigger_shift`) |
| APU-5 | a write-back on a reload leaves at least one cycle | none exercises it | none | 21: nothing | oracle only kept (already marked) |
| APU-6 | PCM12 hide on CPU CGB C | `channel_1_freq_change_timing-cgb0BC.asm` | its table | 20: 1 row | pinned, already cited |
| APU-8 | PCM34 hide on CPU CGB C | SameSuite `channel_4_*` | the `[Cgb]` verdicts are `CGB_C_PASSES` (APU-9), not hardware | 19: golden only | oracle only kept (hw) |
| APU-12, APU-13, APU-14 | rail latch: wrap, set at arming, NRx2 over a railed volume | mooneye `boot_hwio-C`, `unused_hwio-C` (the boot's envelope must stop at 0) | die sheet 20 stop latch (cited in the code) | 4, 6: nothing; 5: 8 rows | a rail stop is pinned by the mooneye rows; **the arming instant, the wrap and the NRx2 rule stay oracle only** (already marked) |
| APU-15, APU-19, APU-24, APU-25, APU-26, APU-27 | noise restart hold; C double-speed lag; DMG start wait and free-running counter; sweep reset state | none exercises them | none (die sheet 20 for APU-25) | 15, 18, 16, 17, 13, 14: no row | oracle only kept (already marked) |
| APU-20, APU-21, APU-22 | NR43 write rules | SameSuite `channel_4_lfsr_{15_7,7_15}`, `channel_4_freq_change` | E tables only | 7, 8, 9: no row; 7 and 9 move one `[Cgb]` golden line each | oracle only kept (already marked) |
| APU-23 | divider reload after an NR43 write in a counting cycle | SameSuite `channel_4_freq_change` | its table (E) | 10: 1 row | pinned, already cited |
| APU-28 | a sweep tick inside the restart's calculation | SameSuite `channel_1_sweep_restart{,_2}.asm`: no tick there | DMG-CPU B sheets 12 and 13, read in this session: the adder latches load only on `ADAD` (from `BYTE`, the shift counter's end, reset by the tick `BEXA`), the restart clears them (`KYLY`), and `BEXA` clocks the adder's sum into the frequency register (`CH1_FREQ_UPD`) | 11: nothing moves | **changed**: see [Behaviour changes](#behaviour-changes) |
| APU-29 | step 0 stalls a calculation; the resume | `channel_1_sweep_restart.asm` rounds 3, 7 | die `NO_SWEEP` gate | 12: 1 row | the stall is pinned (cited); the resume's shift count stays oracle only |
| APU-37 | the sampler across a speed switch | gambatte `speedchange/*ch2_nr52*` (NR52 after a length count) | the rows (`cgb04c`) | 23: 3 rows | **re-sourced** (`apu/clock.rs`, both comments); the leave's no-event rule (`Apu::div_write_switching`): 3 rows with the sampler's last view high, 14 in all (measured in the final-pass audit) |
| APU-44 | NR52 power-on clears the wave sample buffer | SameSuite `channel_3_*` | the tables (E) | 22: 16 rows | **re-sourced** (`apu/io.rs`); "the position survives" stays oracle only |
| PIPE-6 | CGB write totals | gambatte `scx_during_m3`, `scy`, `m2int_m3stat/scx`; age `m3-bg-bgp`; mealybug `m3_*` | the rows | 30-35: two-sided | **re-sourced** (`Ppu::cgb_pipeline_write_debt`): the comment's golden count is replaced by the rows; the lower side of the SCY/SCX and double-speed totals rests on picture rows |
| PIPE-18 | LCD-off arm of the double-speed SCX stage | none | none | 58: nothing; algebra: the CGB debt subtracts the stage again | **deleted** with PIPE-19's arm |
| PIPE-19 | `stage_write_dots`: the double-speed SCX arm; SCY's dot-parity term | gambatte `scx_during_m3/*_ds_*`, `scy/*` | none for either; the totals are pinned (above) | 56, 57, 46: nothing; probe 73: a DMG never stages on an odd dot (lines are 456 and 452 dots, an M-cycle 4) | **deleted** both; the remaining arms are re-sourced. The two-term shape (stage plus debt) remains: see [Not reached](#not-reached) |
| PIPE-20 | DMG debts | gambatte `scy`, `window/late_wx_*`, `scx_during_m3`; age `m3-bg-scx`; mealybug `m3_scy_change`, `m3_wx_{5,6}_change`, `m3_scx_{high_5,low_3}_bits` | the rows | 38-45: two-sided; both SCX guards needed | **re-sourced** (`ppu/regs/stage.rs`) |
| (new) | CGB single-speed total for WY, SCY on the LCD-on line, LCDC with the LCD off | none exercises it | none | 50, 51: nothing either way | **oracle only**, now marked, with the settling ROM |
| PIPE-10 | mode-0 lead `2 + fetched - ds` | mooneye `intr_2_mode0_timing_sprites`, gambatte `sprites/*m0irq*`, `*m3stat*`, age `stat-mode-sprites` | DMG-CPU B sheet 21, read in this session: `WODU = AND(NOT FEPO, XUGU)`, `TARU` (INT_HBL) from `WODU`, FF41's mode latch reset through `VOGA` one clock later; nothing remembers an object fetch | 59-63: base and double-speed terms two-sided; the object term bounded above only | base and `ds` **re-sourced**; the object term **decided, not landed**: see below |
| STAT-22 | the mode-0 source drops on dot 4 | none times it | none | 64, 65, 67 | the drop is pinned (161 rows); **the dot is oracle only**, now marked |
| STAT-23 | `m0_unflip` | none | sheet 21: `WODU` is a level | 66: nothing | **oracle only**, now marked |
| MISC-7 | LCD-off arm of the CGB LCDC.4 glitch | none writes LCDC.4 with the LCD off | none | 68: nothing | **oracle only**, now marked |
| VDMA-16 | dispatch guard | gambatte `irq_precedence/hdma_vs_m0_scx*` pass either way | none | 70: nothing | **oracle only**, now marked |
| WIN-10 | a CGB start called off on its first dot | gambatte `window/late_disable_*` | the rows (`cgb04c`) | 72: 5 rows | pinned by five rows (the comment in `ppu/render/window.rs` is unchanged; the rows are listed here) |
| WIN-11 | a CGB request cleared at the last pixel position | gambatte `window/m2int_wxA6_*`; age `stat-mode-window-*` | the rows; age verified on CPU CGB B, C, E | 71: 30 rows | pinned by 30 rows (listed here) |
| SNES-3, 5, 8, 9, 10, 12 | S-DSP rules both documents contradict | none exists | [snes-audio](snes-audio.md#de-bias-rom-source-analysis) | none possible: gbtr does not link the DSP | **not changed**: the DSP's only check is sample-exact equality with the oracle on random streams (`dsp_oracle`), which every one of these changes breaks on most streams; no exact exemption is possible. Needs the user's decision to replace that differential |
| BOOT-4, 5, 6, 7, 9 | hand-off values against the dumped boot ROMs | n/a | `bootroms/` is not in the clone (the tests skip) | n/a | **blocked**: needs the dumped boot ROMs |

## Behaviour changes

**APU-28, `Sweep::tick`.** A sweep tick while the restart's own calculation
is still shifting now writes back the adder's sum of the latches as they
stand: the carry-in alone (0, or 1 when NR10's direction bit is set). The
oracle writes `copy >> step`, as if the shifts were done and A were 0.

- Evidence: sheets 12 and 13 as in the table. The B latch has no path from
  the shift register but `ADAD`, and the tick resets the flip-flop that
  raises it.
- Check: census identical, golden untouched, and every oracle test passes
  unchanged (the fuzzers never put a tick there), so no exemption.
- Test: `a_tick_inside_the_restarts_calculation_writes_the_cleared_latches_sum`
  (`apu/tests/sweep.rs`); it failed before the change (`Some(8)`).
- `Sweep::from_restart` is no longer read; it stays for the save-state
  layout.
- A hand-made probe of this case now differs from the oracle. On CPU CGB C
  an NR10 write during that calculation latches the adder at once (APU-30,
  oracle only): there the write-back sums those latches.

**PIPE-18 / PIPE-19, `Ppu::stage_write_dots`.** Deleted: the double-speed
SCX arm with its LCD-off case, and SCY's `+ (dot & 1)`. Neither changes
what any program sees:

- the arm set a stage offset that `Ppu::cgb_pipeline_write_debt` subtracts
  again, so the total is 8 half-dots with or without it (mutations 56-58,
  and the oracle tests on the changed tree);
- the parity term reaches the total only on a DMG (a CGB subtracts it
  likewise, and the LCD-on line does not take that arm), and a DMG stages
  every write on the same dot parity.

## Decided by evidence, not landed

**PIPE-10, the object term.** `lead = 2 + (an object was fetched on this
line) - ds` in `Ppu::projection`. The die has one source for the interrupt
and for FF41's mode, with no input that depends on an earlier fetch, so
their relation cannot differ between a bare line and an object line. FF41's
mode-0 read is `proj <= 3 - ds` on every line, the interrupt `proj <= 2` on
a bare line and `proj <= 3` on an object line: the oracle's term moves the
interrupt a dot against the mode on object lines. Without the term the
census and the golden are identical (mutation 61); with one more dot 164
rows fail (62).

Not landed because the oracle tests differ without it:

- `oracle_stat_fuzz`: 64 cases (`stat_seed0`..`7` on the eight models), the
  first difference IF bit 1 clear here and set in the oracle on an object
  line with the mode-0 source enabled;
- `oracle_fuzz`: `io_seed1.gbc` on `dmg` and `mgb`, frame 4, the same record
  shape;
- every other oracle test passes unchanged.

What landing needs: the change (`lead = 2 - ds`), and for those 66 cases an
exemption of the kind `RISE_EXEMPT` / `window_rise` give the window-line
rise (`tests/oracle/window.rs`): a record is exempt when IF differs only in
bit 1, set in the oracle and set here within the next record, with FF41 bit
3 set on a visible line that fetched an object; a count per case; the
stat-fuzz resynchronisation for the cases whose CPU sees the later rise.
The code comment at the term says the same.

## Not reached

- **The single-table rewrite of the write staging** (PIPE-19, PIPE-20): one
  table of totals per model, speed and register in place of stage plus
  debt. The totals and their rows are in the census above; probe 75 shows
  the two speed flags the present code reads never differ at a staged
  write.
- **PIPE-24, PIPE-25, PIPE-21, STAT-13, STAT-17, STAT-20, STAT-21**: not
  mutated.
- **Window**: WIN-5, WIN-12, WIN-13, WIN-17, WIN-19, WIN-20, WIN-21, WIN-23.
- **APU**: APU-16, APU-17 (the noise state's shape), APU-45, APU-46, and
  every `rom` / `hw` row not in the table.
- **Interrupts**: IHS-9, IHS-14 (citation rows).
- **VRAM DMA**: VDMA-14, VDMA-18, VDMA-20. **OAM DMA**: ODMA-4, 5, 6, 9.
- **Small items, SGB, outside the plans**: SMALL-5, SMALL-12, SGB-6,
  SGB-10, MISC-17, MISC-19, MISC-22, MISC-24.
- **SNES-17** and every `rom`, `hw`, `user` and `never` row not named above.
- "oracle only" comments not in the inventory: not swept.

## Gates on the final tree

| Check | Result |
|---|---|
| gbtr census | 232 passed, 2 ignored; identical to the baseline (sorted diff empty; 7199 `pass` rows and the five `demo` rows) |
| `golden_fingerprint` | passes; `fingerprint.txt` md5 unchanged (`57b41f4f0b3f2bb690bbf6480e67af19`): no line moved |
| mooneye | 94 passed |
| `cargo test -p slopgb-core --lib` | 1151 passed |
| `source_size`, `savestate_migration` | 2 passed; 11 passed |
| clippy `--workspace --all-targets -D warnings`, `cargo fmt --all --check` | clean |
| oracle: `oracle_stat_irq`, `oracle_stat_irq_save_state`, `oracle_stat_irq_save_state_line_start`, `oracle_window`, `oracle_oam_dma`, `oracle_oam_dma_fuzz`, `oracle_oam_dma_save_state`, `oracle_small_items_corpus`, `oracle_serial_fuzz`, `oracle_oam_bug_fuzz`, `oracle_apu_state_runs_on`, `oracle_corpus`, `oracle_save_state`, `oracle_fuzz`, `oracle_apu_fuzz`, `oracle_apu_fuzz_double_speed`, `oracle_irq_halt_stop`, `oracle_irq_fuzz` | pass, no exemption added |
| oracle: `oracle_stat_fuzz` | passes, run in pieces: seeds 0-2, 3-4, 6 and 7 each in one run; seed 5 (a chain of several thousand window-rise resyncs, over 20 minutes on the untouched tree too) on the five DMG-family models in one run, and on `cgb`, `cgbe` and `agb` in three pieces resumed at the last verified instant (to T-cycle 2 432 058, then 3 766 314, then the end). No case differs |
| `oracle_sgb_fuzz` | not run (no SGB code touched) |
| `provenance` | fails in this clone on `.claude/settings.local.json` alone (the sandbox's own settings file names the quarantined sources); no source file is reported |
| `doc_symbols` | cannot run here; every code name in this file and in the edited plan lines was grepped in the tree |
| `cargo test -p slopgb --bins` | 793 passed, 1 failed: `recovery_save_state_restores_a_crashed_session_and_clears_on_clean_quit`. It asserts WRAM `C000` = 0 on a freshly loaded machine and reads `F1`: the test loads the user's own settings (its log shows their boot ROM path, in the checkout this sandbox denies), and with them a power-on RAM pattern. Neither changed area writes WRAM, and no frontend file is changed; not re-run on an untouched tree (the scratch disk filled) |

## Commands relied on

```sh
# baseline and final census (clone), 232 passed, 2 ignored each
SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=<file> cargo test --offline -p slopgb-core --test gbtr
sort <final> | diff - <(sort <baseline>)          # empty
md5sum crates/slopgb-core/tests/gbtr/golden/fingerprint.txt

# one mutation (scratch copy with the switch module), then the census diff
SLOPGB_MUT=<n> SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=<file> \
  CARGO_TARGET_DIR=<scratch target> cargo test --offline -p slopgb-core --test gbtr

# oracle differential, in two groups (each under ten minutes)
SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE=$HOME/.cache/slopgb-oracle/obs_trace \
  cargo test --offline -p slopgb-core --test oracle -- --ignored --skip oracle_sgb_fuzz \
  oracle_stat_irq oracle_window oracle_oam_dma oracle_small_items oracle_serial_fuzz \
  oracle_oam_bug_fuzz oracle_apu_state_runs_on
#   ... and: oracle_stat_fuzz oracle_fuzz oracle_apu_fuzz oracle_irq_halt_stop \
#            oracle_irq_fuzz oracle_corpus oracle_save_state
# the same two groups in the scratch copy with SLOPGB_MUT=61 and SLOPGB_MUT=11
# oracle_stat_fuzz in pieces (the whole test exceeds a session's time limit)
SLOPGB_STAT_FUZZ=3 SLOPGB_STAT_FUZZ_FIRST=0 ... -- --ignored oracle_stat_fuzz      # also 2 from 3, 1 from 6, 1 from 7
SLOPGB_STAT_FUZZ=1 SLOPGB_STAT_FUZZ_FIRST=5 timeout 500 ... oracle_stat_fuzz --nocapture
SLOPGB_ORACLE_MODEL=<m> SLOPGB_STAT_FUZZ_FROM=<last instant printed> SLOPGB_STAT_FUZZ=1 SLOPGB_STAT_FUZZ_FIRST=5 ... oracle_stat_fuzz
```
