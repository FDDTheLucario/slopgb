# APU

## Post-boot warmup

- The APU is warmed ~1 emulated second post-boot so the boot beep's envelope is decayed at hand-off: PCM12/FF76 reads `$00`, and NR52 keeps the ch1 status bit.
- Parked: "simplifying" the warmup away — it is load-bearing for the post-boot PCM12/NR52 state. Do keep the ~1 s warmup.

### The beep is still running, at `$7C1`, mid-duty-cycle (2026-08-02)

The decayed beep is not silent state: channel 1 is enabled with its frequency
unit free-running, and a game that retriggers it inherits both the frequency and
the duty position. Two constants carry that, and `gambatte/sound/ch1_init_pos_1..8`
pins them.

**NR13 = `$C1`, not `$83`.** Every boot ROM plays *two* chime notes through one
helper, and the post-boot table must hold the second. Original Nintendo
`dmg_boot.bin`: `$0070` sets `c = $13`, then `ld e,$83` / `cp h,$62` / `ld
e,$C1` / `cp h,$64` before `ld a,e; ld (ff00+c),a; inc c; ld a,$87; ld
(ff00+c),a` — `h` counts up, so the `$C1` pass is the last one. SameBoy's DMG
and CGB replacements have the same shape (`ld a,$83; call` then `ld a,$C1; call`
into `ldh ($13),a; ld a,$87; ldh ($14),a`). Hand-off therefore leaves `freq =
$7C1`: **252 T (63 M-cycles) per duty step**, 2016 T per full cycle. NR13 is
write-only and NR14 reads back bit 6 only, so `boot_hwio` cannot see this — the
ladder is the only oracle.

**`PostBootState::beep_duty_advance`** (2 MHz cycles, applied to channel 1 alone
after the warmup; the DMG-cart value on CGB, half of `cgb_cart_cut` subtracted
for a CGB-flagged cart, as the whole is from `lcd_phase_dots`). DMG 860,
CGB/AGB 1300: the ladder's CGB rows are CGB-flagged carts and pin
`1300 - 0x7DC / 2 = 294`.

The ladder's kernel runs from the entry point: `NR51 = 0`, `NR10 = 0`, `NR11 =
NR12 = $80` (duty 2, volume 8, envelope period 0), a `dec b` delay, then `NR50 =
$77`, `NR51 = $11`, and a loop that alternates `NR12` between `$80` and `$C0`
and retriggers `NR14 = $80` every ~134 M-cycles. That retrigger period is far
shorter than the 63-M-cycle duty step's reload, so the duty position **freezes**
at whatever the delay left it on, for the whole run. The volume then alternates
8/12 per trigger, which the harness's raw-sample comparator reads as sound — but
only if the frozen duty bit is 1. `_outaudio1` ⇔ frozen on a high position.

The eight rungs are four pairs one machine cycle wide, at delays 88/89, 119/120,
340/341 and 371/372 M-cycles, so each model gets two boundaries pinned to a
single machine cycle:

| model | sound rungs | rising | falling |
|---|---|---|---|
| DMG | 2-5 | 88→89 | 340→341 |
| CGB | 8-3 | 371→372 | 119→120 |

Both spans are 252 M-cycles — four duty steps, which is what fixes the step at
63 M-cycles and so the frequency at `$7C1` independently of the phase.

Do **not** carry the advance by lengthening the warmup instead: that also moves
the frame sequencer's hand-off phase, which the `ch2_init_env_counter_timing`
rows pin separately (below). Measured — a warmup long enough to place the duty
phase scores +11/−3, winning three `ch2_init_env_counter_timing` rows on DMG and
losing the same three on CGB; advancing channel 1 alone scores **+8/−0**.

### The frame sequencer is mid-round at hand-off (2026-08-02)

`PostBootState::apu_div_step` — DMG-family **1**, CGB/AGB **0**. The DIV-APU
divider counts from the boot ROM's own NR52 power-on write, so the hand-off step
is not 0, and the warmup cannot supply it: its synthetic DIV runs 512 falling
edges, a whole number of eight-step rounds, leaving the divider exactly where the
hwio replay's NR52 write put it.

`gambatte/sound/ch2_init_env_counter_timing_1..4` pins it two-sided on each
model. The kernel triggers channel 2 with `NR22 = $09` (volume 0, *increasing*,
period 1), runs a nested `dec b`/`dec c` delay, then writes `NR22 = $08` —
period 0, which locks the envelope where it stands — and spins forever. Volume 0
gives a constant stream, volume 1 a varying one, so `_outaudio1` ⇔ the envelope's
step beat the locking write. The four rungs are one machine cycle apart, and the
period-1 envelope's step lands between two frame-sequencer events (`divider & 7
== 7` decrements the countdown, the next event applies the volume), so a
step-value error of one moves the whole race a full 8192 T:

| model | step | sound rungs | neighbouring step values |
|---|---|---|---|
| DMG | 1 | 2-4 | 0 → no rung sounds · 2 → rung 1 sounds too |
| CGB | 0 | 4 | 1 → rungs 1-3 sound, 4 does not · 7 → none sound |

Only the two values above satisfy their model, and each is bracketed on both
sides. Scores **+3/−0** (the DMG rungs; CGB was already right at 0).
### The `_reset_` variant is a zombie-write race, not a phase (2026-08-02)

`ch2_init_reset_env_counter_timing_1..16` (4 rows left: `5`/`11` on DMG,
`7`/`15` on CGB) is the same kernel with an `NR52 = $00; NR52 = $80` power
cycle in front, so the frame sequencer restarts there and `apu_div_step` above
cannot reach it. The sixteen rungs are **eight pairs**, each pair one machine
cycle apart, over two knobs: the delay before the power cycle (`ld b,c` at
`$0151`) and the delay before the locking `NR22 = $08` after the trigger.

| pair | pre-cycle | post-trigger | lock | DMG want | DMG ours | CGB want | CGB ours |
|---|---|---|---|---|---|---|---|
| 1,2 | `3E,01` | `EB,0F` | `$186` | 0,1 | 0,1 | 0,0 | 0,0 |
| 3,4 | `10,02` | `EB,0F` | `$186` | 0,0 | 0,0 | 0,1 | 0,1 |
| 5,6 | `3E,01` | `E9,11` | `$188` | 0,1 | **1,1** | 1,1 | 1,1 |
| 7,8 | `10,02` | `E9,11` | `$188` | 1,1 | 1,1 | 0,1 | **1,1** |
| 9,10 | `E0,3E` | `FC,02` | `$186` | 0,1 | 0,1 | 0,0 | 0,0 |
| 11,12 | `E0,3E` | `F0,12` | `$186` | 0,1 | **1,2** | 1,1 | 1,1 |
| 13,14 | `E0,3E` | `FC,02` | `$189` | 0,0 | 0,0 | 0,1 | 0,1 |
| 15,16 | `E0,3E` | `F0,12` | `$189` | 1,1 | 1,1 | 0,1 | **1,2** |

0 = `_outaudio0`; the "ours" columns are channel 2's volume at the lock write,
probed, where volume 0 is the silent stream.

Each model fails exactly two pairs, in two shapes: the low rung one too high
(DMG 5,6 · CGB 7,8) and *both* rungs one too high (DMG 11,12 · CGB 15,16).
Every failure is our volume one step further along than the reference's, so a
single "step later" lever would move all four — and the twelve correct pairs
are what it has to survive.

The mechanism is **not** the divider phase. Probed on DMG 9-12, which share a
pre-cycle delay and therefore a power-on (`prev_div = $ABFC`, DIV bit 12 clear,
no skip glitch) and differ only in the post-trigger delay: the envelope's step
lands between events 7 and 8 for both, while the two pairs' locks land at event
7 and event 15. A step time fixed by the power-on cannot give pair 9,10 a
straddle at event 7 and pair 11,12 one at event 15, so what the reference reads
at the later lock is produced by the locking `NR22` write itself — NRx2 zombie
mode — not by the frame-sequencer step. Start there, not on the divider.


## SameBoy countdown model

The APU follows SameBoy 1.0.2's countdown model (`src/apu/`):

- Pulse/noise step on a machine 2 MHz grid (`Apu::phase`, bit 1 = `lf_div`); triggers anchor to that grid.
- The duty bit / LFSR sample is LATCHED at expiries.
- NR52 power-on resets the divider chain (with the DIV-event skip glitch when the DIV-APU bit is high).
- Envelopes use the countdown + rising-edge-arming + lock scheme.
- Noise runs a 14-bit counter that triggers do NOT reset; on CGB it only counts while the channel is on, on the DMG family always (and the LFSR steps with it).

## CGB revisions: CPU CGB C (`Model::Cgb`) vs CPU CGB E (`Model::CgbE`) (2026-12-05)

Every `CGB_C`/`CGB_D`/`CGB_E` split in SameBoy 1.0.2's `apu.c` and the APU
sites in `memory.c`/`sm83_cpu.c`, and which branch each model takes. `<= C` in
SameBoy includes the DMG family; `Model::Agb` takes SameBoy's AGB side unless
noted.

| SameBoy site | Split | `Cgb` | `CgbE` | Notes |
|---|---|---|---|---|
| memory.c:647/652 PCM12/PCM34 `& pcm_mask` | `<= C` | masked | unmasked | the glitch below |
| apu.c:892/973 square/noise step on the batch's last 2 MHz cycle from a 0 sample | (mask source) | ported | — | `Apu::run_granule`, the tick's last granule |
| apu.c:517/520/547 double-speed envelope step masks PCM12 by the pre-step volume | (mask source) | ported | — | noise masks PCM12 too, as upstream |
| timing.c:458 mask reset per `GB_advance_cycles` | — | per `Apu::tick` | — | |
| apu.c:499 `nrx2_glitch` | `<= C`: old→$FF→value | twice | once | DMG family keeps once (pre-CGB $x0 writes are per-unit non-deterministic upstream) |
| apu.c:1187 `nr10_write_glitch` | `<= C` / `> C` branch | C branch (its double-speed corruption-table cell, instance-specific upstream, unmodelled) | D/E branch | DMG: C branch |
| apu.c:1327 NR10 `old_negate = true` | `<= C` | forced | written bit | DMG keeps the written bit |
| apu.c:1389 NRx4 freq-high step-back | `== D/E \|\| countdown & 1` | odd countdown | always | Agb: odd countdown |
| apu.c:1413 inactive trigger: position +1, unsuppressed | `== D/E` | no | yes | needs `Pulse::delay`; power-on countdown -1 |
| apu.c:1425 active trigger: position +1, or +2 start delay onto $7FF | `== D/E` | no | yes | |
| apu.c:1469 sweep reload timer 3 | `<= C` | yes | no | |
| apu.c:1485 restart hold `+2` | `!= D` | +2 | +2 | C = E |
| apu.c:1063 `effective_channel4_counter` | per revision | C table | E table | DMG: C table; Agb: none |
| apu.c:1656 NR43 countdown reload `{2,1,4,3}` / `{2,1,0,3}` | `> C` | `{2,1,4,3}` | `{2,1,0,3}` | |
| apu.c:1667 NR43 LFSR step | `!old_bit \|\| <= C` (7-bit on C) | ported | ported | |
| apu.c:1694-1723 NR44 countdown corrections | `<= C` / `> C` | ported | ported | |
| apu.c:1517 NR30 stale byte from `pc & 0xF` | `<= E` | — | — | C = E; unported (the wave engine is the gbdev-wiki one, no `wave_form_just_read`) |
| apu.c:1520 NR30 stale byte from wave RAM $3A | `<= C` | unported | — | no test pins it |
| apu.c:1491/1595 length-enable glitch | `<= B` | — | — | C = E |
| apu.c:126/172/258/267/279/299/408/662/753/931/1055/1269 | `<= E` / `> E` | — | — | AGB vs CGB (digital mixing, wave RAM reads $FF, ...); unported for Agb |
| sm83_cpu.c:310 NR10 double-speed `square_sweep_disable_stepping` | `<= C` | — | — | set, never read in 1.0.2 |

**The PCM12/PCM34 read glitch** (same-suite apu/README "To Do": PCM12/PCM34
report a glitched amplitude for channels 1, 2 and 4 when read in the M-cycle
they change, CGB C and older). SameBoy's model: `pcm_mask` resets to $FF at
every `GB_advance_cycles`; a square or noise step that lands on the last 2 MHz
cycle of that advance, from a 0 sample, clears the channel's nibble; a
double-speed envelope step clears volume bits. A read in the same M-cycle ANDs
the mask in. Under tick-then-access a read's advance is the read's own
`Apu::tick`, whose last granule holds the last 2 MHz cycle.

**The noise channel is a port of SameBoy 1.0.2** (counter, `delta`, NR43
effective counter, NR44 corrections), replacing a port of a later SameBoy whose
trigger corrections land the first counter increment 2 MHz cycles away from
1.0.2's (a divisor-2 trigger: 1.0.2-C 4 cycles, 1.0.2-E 6, the later port 6 on
every revision). Without the read glitch the two are indistinguishable on the
CGB-E rows (the LFSR state at each read matches); with it, the step lands on
the read's own M-cycle in one and the M-cycle before in the other. Measured
with a SameBoy 1.0.2 PCM-read tracer (the read's raw value, mask, countdown,
counter, LFSR) against ours.

### Test status (same-suite apu)

All 70 APU ROMs match SameBoy 1.0.2's verdict at both revisions (`mooneyerun
--cgbc` / `--cgb`): `Cgb` passes channel 3, the top-level tests and
`-cgb0BC`, plus 11 unsuffixed channel 1/2/4 rows, and fails the other 32 (and
`-cgbDE`) like SameBoy-C
(`same_suite_cgb_c_matches_sameboy` pins it); `CgbE` passes every unsuffixed
ROM and `-cgbDE`, including `channel_4_align`/`channel_4_freq_change` (the
NR43 effective-counter tables) and `channel_1_sweep_restart_2`.

## Ch1 sweep (`pulse.rs`)

Ch1 sweep is SameBoy's calculation-countdown machinery:

- The 128 Hz fire writes the frequency at once, but the shadow/addend refresh + overflow check complete only `reload_timer + shift` 1 MHz cycles later (this kills trail fires/triggers by several M-cycles).
- NR10 writes hit the live machinery: zombie step, cleared-shift pause, and the completed-addend negate-clear kill (CGB C forces the old negate bit — see the revision table).
- Triggers hold shadow refreshes for `channel_1_restart_hold` 2 MHz cycles.

### Test status / residual

- Same-suite `channel_1_sweep` + `restart` + `restart_2` (the README's "even SameBoy-E fails it" ROM) pass on `CgbE`; on `Cgb` they fail, as on SameBoy-C.
- Residual: gambatte `ch1_init_reset_sweep_counter_timing` rows need the 128 Hz grid phase pinned <4 dots against the instruction stream per model — see the baseline comment.
- Parked: whole-M-cycle ordering tweaks — they break same-suite.

## Speed switch

- The DIV reset of a STOP that **leaves** double speed restarts the counter but
  emits **no** frame-sequencer edge (`Apu::div_write_switching`, called from
  `Interconnect::stop_impl`): the DIV-APU tap is moving from bit 13 back to bit
  12 in that instant and neither tap explains the corpus alone. The gambatte
  `speedchange*_ch2_nr52` `a` rungs stop on the two adjacent DIV values `1FFC`
  (one below the bit-13 boundary) and `2000` (exactly on it) and both must leave
  the length counter unclocked — bit 12 fires on the first, bit 13 on the second.
  Entering double speed, and a non-switching (deep) STOP, keep the ordinary
  `Apu::div_write` falling-edge test. Unit test:
  `leaving_double_speed_restarts_div_without_a_frame_event`.
- Residual in that family, measured and two-sided — do not retry a uniform
  shift. The `a`/`b` pair brackets the expiry to one M-cycle, so the demanded
  off-cycle is exactly the `b` read. Probing the ch2-off cycle against the NR52
  read cycle: every single-speed rung lands on it, and so do
  `speedchange3_ch2_nr52_{1,2}` in double speed, but the six double-speed rungs
  of `speedchange{,5}` and `speedchange2_ds` land one M-cycle early (their `a`
  read shows delta 0 where the correct rungs show +2). Shifting the
  double-speed length clock one M-cycle later fixes those six and breaks
  `speedchange3_ch2_nr52_{1,2}b`, which already sit on the boundary — +6/−2. The
  split is not the switch count either (1 and 5 are early, 3 is correct), so it
  is the sub-M-cycle phase the pause end lands on, which the whole-M-cycle pause
  quantises per configuration. All six are bucketed EXCEED; SameBoy misses them
  too.

### Entering double speed re-paces the APU one machine cycle late (2026-08-02)

`Apu::set_double_speed_lag`, raised by `Interconnect::stop_impl` on a switching
STOP that **enters** double speed: the frequency units keep dividing for single
speed across the first machine cycle of the pause, so that pause hands the 2 MHz
grid one extra cycle. The CPU and PPU switch on the cycle before, unchanged —
the pause length, the leave direction and the deep (non-switching) STOP are all
untouched, so this moves audio only. Scores **+6/−0**; unit test
`entering_double_speed_lags_the_frequency_units_one_machine_cycle`.

`gambatte/{sound,speedchange}/*ch1_duty0_pos6_to_pos7_timing*` pins it. The
kernel powers the APU off and on (which resets the duty position to 0), sets
duty 0 and `NR13 = $C0`/`$E0`, triggers `NR14 = $87` (frequency `$7C0`/`$7E0`),
runs a `dec b` delay across zero or more `ldh (4D),a; stop` speed switches, then
retriggers `NR14 = $80` in a loop. `$80` drops the frequency high bits, so the
reloaded period is far longer than the ~272-machine-cycle loop and the duty
position **freezes** at whatever the delay left it on. Duty 0 is high on
position 7 only, so `_outaudio1` ⇔ frozen on 7 and `_outaudio0` ⇔ frozen on 6.

The rungs come in `_1`/`_2` pairs one machine cycle apart, and the whole family
reduces to one invariant: **the duty step's expiry must fall in the machine
cycle immediately after the `_1` rung's retrigger write.** (In single speed that
is 1-2 2 MHz cycles after the write, in double speed exactly 1 — the same
statement either way.) Measured over all 44 ROMs before the fix, the expiry sat
one 2 MHz cycle late per *entering* switch and correct otherwise.

Residual: 12 rows, measured, do **not** re-sweep per-switch pause corrections.
Writing each ROM's error as a sum of per-switch corrections keyed on direction
plus the APU's 2 MHz phase (and the leave's `k`) is **refuted two-sided**:
`speedchange2_..._nop` and `speedchange_..._nop_ds` demand opposite-sign
corrections from leaves that are identical in both keys, while
`speedchange3_nop_ch1` and `speedchange2_nop_ch1_ds` demand 2 and 0 from the
same enter/leave pair. A full sweep of pause length (whole machine cycles and
odd dots, both directions, phase-keyed) tops out at 14 of the 22 pairs, and
every configuration past that regresses an `_1` rung. The lever left is finer
than one dot.

Refuted separately: re-reading the inactive pulse trigger's delay as `base + 4 +
lf_div` (or the flat `base + 5`) instead of `base + 6 - lf_div`. Both are forced
by the *zero-switch* rungs `ch1_duty0_pos6_to_pos7_timing_ds_{5,6}` and
`speedchange_ch1_nr4init_...`, which have no pause between trigger and
retrigger, and both score `+6/−6` and `+10/−5` on the corpus: they take
same-suite `channel_1/2_align{,_cpu}` with them. The `- lf_div` term stays.

## The granule grid (2026-08-05)

The APU does not advance a machine cycle at a time. It advances in whole 2 MHz
**granules** — 2 CPU cycles at single speed, 4 at double, 4 CPU cycles being one
machine cycle at either speed — off a grid that can sit one cycle away from the
CPU's own counter. `Apu::lag` holds that remainder (0 or 1), and whatever falls
inside the unfinished granule is not observable yet.

This is gambatte's model, `sound.cpp` `PSG::generateSamples`:

```cpp
unsigned long const cycles = (cpuCc - lastUpdate_) >> (1 + doubleSpeed);
lastUpdate_ += cycles << (1 + doubleSpeed);
```

gambatte calls it lazily — from the `0xFF10..=0xFF3F` access sites in
`memory.cpp` — but the call sites are not the mechanism. The advance is monotone
in `cc` and idempotent, so running it once per machine cycle (as
`Interconnect::tick_machine` already does) hands every observer at a
machine-cycle boundary the same state a per-access advance would, and under
tick-then-access every slopgb access is at one. The truncation is the mechanism.

**A DIV-APU edge is deferred to a granule boundary.** `Apu::pending_edge` holds
the edge with how far ahead of the APU's clock it was raised; `Apu::run_granule`
fires it at the first boundary at or past that point. In double speed a granule
*is* a machine cycle, so an edge raised on a trailing grid lands in the next
machine cycle — which is how two FF26 reads a machine cycle apart straddle the
length clock that disables channel 2 (`gambatte/speedchange/*ch2_nr52_1a` reads
the channel still on, `_1b` reads it off). All six of those rows pass, and
age `spsw-ch2-lc-delay-cgbBCE` comes with them.

The deferral is scoped to **double speed** (`Apu::raise_edge`). At single speed
both granules of a machine cycle sit inside the cycle that raised the edge, so
moving the step from the first to the second changes no observation the machine
can make — but it does move the step against the channels, and that costs
same-suite `channel_1_sweep_restart_2`. SameBoy passes that row, so it outranks
a gambatte-derived intra-cycle order (never drop a row SameBoy passes).

**Two events move the grid**, both from gambatte `sound.cpp`:

| event | effect | source |
|---|---|---|
| NR52 power-on | grid trails by one cycle in single speed, in step in double | `PSG::reset`: `lastUpdate_ = ((lastUpdate_ + 3) & -4) - !ds` |
| STOP *leaving* double speed | grid moves one cycle across the CPU's counter | `PSG::speedChange`: `lastUpdate_ -= ds` (leaving only) |

Entering double speed moves the grid's remainder not at all; its re-pace is the
whole extra granule of `Apu::set_double_speed_lag` (above). With both re-anchors
disabled the whole model is byte-identical to the eager clock — that is how it
was verified, by running the gambatte matrix with the grid pinned in step.

Save state carries `lag` and the pending edge; `STATE_VERSION` is 26.

### Residual: the twelve `ch1_duty0_pos6_to_pos7_timing` rows

Eleven in `speedchange/` plus `sound/ch1_duty0_pos6_to_pos7_timing_ds_6`.

**Measured, per ROM** (probe: run the suite's 16 frames on CGB, read
`ch1.duty_pos` at the end — the kernel freezes it, so it *is* the verdict; duty 0
is high on position 7 only, `_outaudio1` ⇔ 7):

- all 22 `_1` rungs sit on 6 and all of them are correct;
- every `_2` rung is on 7 (pass) or 6 (fail) — nothing else, on any row.

So each failure is the same one 2 MHz cycle: the duty expiry lands *after* the
`_2` rung's retrigger instead of between the two rungs. That kills every uniform
shift a priori, without running one — advancing the duty unit a granule
everywhere puts all 22 `_1` rungs on 7 and fails them. The fix has to move the
expiry in the twelve failing configurations only, and the `_1` rungs are the
two-sided bracket that says how far: one machine cycle, no more.

The twelve are not separated by any single structural key. Ends-in-double-speed
holds for ten of them but `sound` `ds_2`/`ds_4` and all three `speedchange5`
rungs end there and pass; switch count splits 1/2/3 failing against 4/5 passing;
the `nop` position, the frequency ($C0 vs $E0) and the final grid parity each cut
across both sets.

The enter-side pace IS a live lever on this family — measured, not argued
(an earlier derivation here claimed otherwise and was wrong).
`Apu::set_double_speed_lag` gives the entering STOP one granule more than
gambatte's `generateSamples(cc + 8, old speed)` jump does. Moving it:

| entering pace | score | what moves |
|---|---|---|
| one granule less (gambatte's literal jump) | −6 / +0 | fails `speedchange{2,4,5}*_2` |
| shipped | — | — |
| one granule more | +9 / −8 | fixes `speedchange{,2,3}*_2`, fails `speedchange{3,4,5}*_1` |
| one granule more + the leave debt | +9 / −9 | — |

Read the +9/−8 row against the position data and the per-enter accounting comes
out exactly: an extra granule per entering switch moves the expiry one granule
earlier, and a family flips only when that crosses one of its rungs. `k` = 1 and
2 (one enter) move the expiry from "after `_2`" to "between the rungs" — a pure
fix. `k` = 3 (two enters) moves it two, from "after `_2`" to "before `_1`" —
`_2` gains, `_1` loses. `k` = 4 and 5 were already between their rungs, so any
advance only costs them.

So the corpus wants **+1 granule for `speedchange` 1/2/3 and 0 for 4/5**, and no
per-switch accumulating term generates that: `k` = 3 and `k` = 4 have the same
two entering switches and differ only by a trailing leave, while `k` = 2 and
`k` = 3 differ by an entering switch yet want the same delta. Every combination
of a per-enter and a per-leave term was tried against those five values and none
fits.

The frame that is probably wrong is "delta per switch count" itself. Each rung
carries its own `dec b` delay constant, tuned so the expiry lands between the
rungs on hardware, so two families with the same switch structure need not want
the same correction. **Disassemble the kernels and compare their delay constants
before fitting another term** (`/rom-disasm-gaps`); the twelve failures may not
share one cause at all.

The leave-side debt is the one lever that moves rows, and it is bracketed:

| leave re-anchor | score |
|---|---|
| moves the grid only (shipped) | +6 / −0 |
| with the debt (literal `lastUpdate_ -= 1`) | +10 / −4 |
| debt alternating in sign per leave | +10 / −1, no source, NOT shipped |

The debt form takes speedchange2/3 `_2` and breaks speedchange{4,5} `_1`: a
`_1`/`_2` pair is two granules apart in single speed, so one granule flips only
one of them. No constant (enter, leave, power-on) shift satisfies both families
— the nr52 rows force the leave to flip the grid's parity, and every
parity-flipping shift gives speedchange2..5 the same granule delta while the
duty rows want +1 for 2/3 and 0 for 4/5. Swept enter 0..4 x leave 0..3 (20
points): best net +6, and only the shipped shape is regression-free.

#### The kernel, disassembled

Every rung is the same code at `$0150`, so the family's only free variables are
the delay constant, the switch sequence and the rung padding:

```
AF        xor a          ; NR52 = 0  — power the APU off...
E0 26     ldh ($26),a
3E 80/E0 26              ; ...and on: the duty position resets to 0
3E 77/E0 24              ; NR50 = $77
3E 11/E0 25              ; NR51 = $11
3E 00/E0 11              ; NR11 = 0  — duty 0 (high on position 7 only)
3E 80/E0 12              ; NR12 = $80
3E C0/E0 13              ; NR13 = $C0 (or $E0)
3E 87/E0 14              ; NR14 = $87 — TRIGGER, frequency $7C0/$7E0
   [ 3E xx E0 4D 10 00 ] ; ...ldh ($4D),a + STOP, once per switch
06 NN/05/20 FD           ; ld b,NN + dec b/jr nz — THE DELAY
00 00 ...                ; rung padding: the `_1`/`_2` rungs differ by one NOP
3E 80/EE 40/E0 12        ; NR12 alternates $80/$C0 — the volume that makes sound
3E 80/E0 14              ; NR14 = $80 — RETRIGGER, high bits dropped, so the
                         ; position freezes: the reload outlasts the loop
78/06 20/05/20 FD/18 EF  ; ~134 M-cycle loop, forever
```

The `10 00` count is the switch count, so `speedchangeN` really is N switches.
The delay constants are per family, tuned so the expiry lands between that
family's two rungs on hardware — which is why they all differ:

| family | delay `NN` | switches | family | delay `NN` | switches |
|---|---|---|---|---|---|
| `sound` (dmg08, ds) | 108 | 0 | `speedchange3` | 95 / 94 | 3 |
| `speedchange` | 99 / 105 (`_ds`) | 1 | `speedchange4` | 100 | 4 |
| `speedchange2` | 102 / 103 | 2 | `speedchange5` | 91 / 90 | 5 |

Two consequences. The delay loop itself cannot drift — it runs at a fixed
granules-per-machine-cycle rate in whichever speed it sits in — so the whole
error has to come from the switches. And a family's correction is not a function
of its switch count alone, because each family also sits at a different distance
from its own expiry to start with.

#### Differential trace against gambatte (2026-08-05)

gambatte builds standalone and can be instrumented, which turns this family from
a fitting problem into a differencing one. Recipe:

```sh
git clone --depth 1 https://github.com/pokemon-speedrunning/gambatte-core   # outside the tree
g++ -O1 -fno-exceptions -fno-rtti -DHAVE_STDINT_H \
    -I libgambatte/include -I libgambatte/src -I common -o gbprobe main.cpp \
    $(find libgambatte/src -name '*.cpp' | grep -vE 'cinterface|file_zip')
```

SameBoy builds the same way — `make tester -j4 CONF=release`, which needs RGBDS
for its boot ROMs (`rgbasm`/`rgblink`) and produces a headless
`build/bin/tester/sameboy_tester <rom>`. Printing
`square_channels[0].current_sample_index` in the `Core/apu.c` NRx4 trigger gives
its frozen duty position directly.

`main.cpp` is a dozen lines against `gambatte.h` (`GB::load`, `runFor` in a
loop). Counting granules in `PSG::generateSamples` and printing in
`DutyUnit::nr4Change` + `PSG::speedChange` gives the reference timeline;
counting in `Apu::run_granule` and printing in `Pulse::trigger` gives ours.
Compare INTERVALS, not absolutes — the two have different origins (slopgb's
post-boot warmup runs ~2.1 M granules before the ROM starts).

What that found, on `speedchange3` (a failing family):

- the granule counts agree **exactly** at every switch (trigger→enter2 = 98322
  granules in both) and over the whole trigger→retrigger span (131523 in both),
  so the granule grid built above is right and the clock is not the bug;
- the alignment bit agrees (`lf_div` 1 / 0 on the `_1` / `_2` rungs, matching
  gambatte's `(cc - ref) % 2`);
- the duty position at the deciding retrigger is 7 in gambatte and 6 in slopgb.

The whole difference is the **inactive trigger's reload**. gambatte
(`duty_unit.cpp`): `nextPosUpdate_ = cc - (cc - ref) % 2 + period + 4 -
(master << 1)`, so the first step lands `period + 4 - align` granules after an
inactive trigger. slopgb loads `base + 6 - lf_div` and an expiry consumes
`countdown + 1`, so ours lands at `period + 5 - lf_div` — **one cycle later,
uniformly**, in both alignment phases (confirmed on a ROM with `align` 0 and one
with `align` 1).

`base + 5 - lf_div` — gambatte's exact value, and NOT one of the previously
refuted forms (`base + 4 + lf_div`, flat `base + 5`) — scores **+11 / −6** on
gambatte but breaks seven same-suite rows (`channel_1/2_align`,
`_align_cpu`, `_duty`, `channel_1_freq_change_timing-A`). SameBoy passes those,
so the uniform change is out under the cross-oracle rule.

Tracing the six gambatte rows it breaks separates two further defects, and they
are NOT the same bug:

| row | interval vs gambatte | `lf_div` vs gambatte `align` |
|---|---|---|
| `sound/…_ds_1`, `_ds_3` | equal (451) | **1 where gambatte has 0** |
| `speedchange5*_1` | **229827 vs 229826** | equal |

So the family is three separable defects: the inactive reload is one cycle long
everywhere; `lf_div` disagrees with gambatte's alignment in some
double-speed configurations; and the granule accounting gains a cycle in
five-switch configurations. The uniform reload change only looked wrong before
because its +1 error was cancelling the `lf_div` disagreement on exactly the
rows that broke. Fix them in that order, re-measuring between each — and settle
the reload against SameBoy first, since same-suite pins it and gambatte does
not get to overrule that.

#### CLOSED: the twelve rows are a three-way reference disagreement (2026-08-05)

Both references were built, instrumented and run on the same ROMs. On
`speedchange3`, the frozen channel-1 duty position (duty 0 is high on index 7
only, and all three use the same duty table):

| | `_1` rung (wants pos != 7) | `_2` rung (wants pos == 7) |
|---|---|---|
| gambatte | 6 — pass | 7 — pass |
| **SameBoy** | **7 — FAIL** | 7 — pass |
| slopgb | 6 — pass | **6 — FAIL** |

**SameBoy does not pass these ROMs either.** It misses the `_1` rung by being
one 2 MHz cycle *ahead* of gambatte, exactly as we miss `_2` by being one
*behind*. So the family is not a slopgb defect to chase: it is a disagreement
between the two references, with gambatte's hardware-verified cgb04c
expectation sitting between them. Class G (upstream tie-break needed), not a
timing floor.

Our value is already SameBoy's, and that is now provable rather than empirical.
SameBoy (`Core/apu.c`, NRx4 trigger) uses

```c
delay = 6 + lf_div * (model < GB_MODEL_CGB_D && cgb_double_speed ? 1 : -1);
```

— the `+lf_div` sign on CGB <= C in double speed that this port deliberately
drops. Both SameBoy and gambatte sample the write at the machine cycle's
START (SameBoy's `cycle_write` advances 3, writes, then advances 1;
gambatte's `FF_WRITE` timestamps at `cc` before `cc += 4`), while
tick-then-access samples at the END — one `lf_div` toggle later in double
speed, where the APU advances one granule per machine cycle. Substituting
`lf_div_start = 1 - lf_div_end` and removing the granule already run:

```
SameBoy   base + 6 + lf_div_start - 1  ==  base + 6 - lf_div_end   <- what we ship
gambatte  base + 4 - align_start  + 1  ==  base + 4 + lf_div_end
```

So the dropped sign flip is not a fudge, it is the exact compensation for the
observation point, and the two references differ by `2 - 2*lf_div` — zero when
`lf_div` is 1, two granules when it is 0. Measured, that difference is worth
+5/−4 on the family and −5 same-suite rows.

Every lever below was measured against both oracles before this was understood;
the table stands as the record of what each costs.

#### The measurement table

Every lever that moves the twelve rows was measured against both oracles. The
gambatte column is the duty family only (`SLOPGB_GBTR_FILTER=duty0_pos6`); the
same-suite column counts rows that SameBoy passes and this change would drop:

| lever | duty fixed | duty broken | same-suite broken |
|---|---|---|---|
| inactive trigger delay −1, single speed only | 6 | 4 | 1 (`freq_change_timing-A` [Agb]) |
| inactive trigger delay −1, double speed only | 5 | 2 | **7** |
| both speeds | 11 | 6 | **7** |
| `lf_div` sign flipped in double speed (SameBoy's own CGB ≤ C rule) | 4 | 2 | **7** |
| gambatte's full alignment form (grid-offset term + sign) | 4 | 2 | **7** |
| granule-accounting corrections (below) | 0 | 0 | 0 |
| double-speed PCM read offset (one granule back) | 0 | 0 | 0 |
| double-speed flip WITH the delay compensated back | — | — | 4 |

The last row is the diagnosis. Compensating the inactive delay after flipping
`lf_div` recovers three of the seven, leaving `channel_1/2_align` and
`channel_1/2_duty` — so what those rows pin is the trigger DELAY in double
speed, active and inactive, and not any other consumer of `lf_div`. That is
exactly the quantity gambatte's duty rows want one cycle shorter.

Both suites are hardware-verified on the same CGB revision family, so one of
them is being read wrong through some *other* part of this model — but not
through the two candidates that were testable: the alignment bit (flipping it
and compensating leaves the same four rows red) and the register-read
observation point (a double-speed PCM read offset is exactly neutral, and does
not rescue same-suite when the delay moves). Until that third quantity is
found, the repo's cross-oracle rule keeps SameBoy's value and the twelve rows
stay baselined.

#### The granule accounting is now known-exact, and known-compensating

Differencing per switch-segment against gambatte on `speedchange5` shows our
segments off in two places that cancel:

| segment | gambatte | slopgb | delta |
|---|---|---|---|
| enter → leave (double speed) | 32771 | 32772 | **+1** |
| first leave → enter (single speed) | 65551 | 65550 | **−1** |
| second leave → enter (single speed) | 65550 | 65550 | 0 |

The +1 is the extra granule `Apu::set_double_speed_lag` grants that gambatte's
`generateSamples(cc + 8, old speed)` jump does not; the −1 is the granule
gambatte's leave debt (`lastUpdate_ -= ds`) pays back and our parity-only
re-anchor does not. They cancel over one enter+leave pair, which is why
three-switch ROMs come out exact and five-switch ROMs are one granule long.

Correcting both — dropping the extra enter granule, giving the leave its debt,
and taking gambatte's `ref = !(lastUpdate_ & ds)` into `lf_div` (which needs
the grid's `lag`, so it was not expressible before) — makes every segment match
gambatte exactly and is **precisely neutral** on gambatte, same-suite and
blargg. It is not shipped: it buys no row, and it would churn every audio hash
in the golden fingerprint. It is the right substrate for the next attempt,
though, because it removes the two compensating errors that make any single
lever read as a trade.

One trap it explains: `lf_div` derives from the APU's granule parity, so
changing the clock by one granule flips it and moves the trigger delay by one
in the opposite direction. Lever combinations therefore do NOT compose — the
delay fix plus the clock fix scores worse than either alone. Always re-measure
a combination; never add up two separately measured deltas.

The remaining candidate named in gambatte's source is the frame-sequencer
re-base on the *entering* side — `cycleCounter_ = cc - divCycles/2 -
lastUpdate_ % 2` (`PSG::speedChange`) — but read it before spending a session on
it: the DIV reset immediately preceding it leaves `divCycles` at the four
granules the `cc + 8` jump just ran, so the whole expression reduces to pulling
the PSG counter back two granules plus the grid's parity, and it moves the frame
sequencer *relative to the channels*. The duty rows measure the channels alone,
so it is unlikely to be their lever — it belongs to the length/envelope side,
which is already green.

### What is already ruled out

Do not retry these; each is measured, with numbers in the baseline notes:
deferring the length clock a machine cycle, deferring the whole APU step,
snapshotting pre-clock bits at the read (plain, cycle-keyed, speed-scoped and
granule-scoped), shifting the APU's divider view, moving the div_write edge,
suppressing the entering-side div event, and stepping the frame sequencer at
T-cycle granularity. The last of those is the useful negative: resolution is not
the problem, the observation point is.
