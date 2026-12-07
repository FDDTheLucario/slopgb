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
`1300 - 0x7DC / 2 = 294`. The beep is the hwio
replay's own trigger, so on CPU CGB C it runs the one 2 MHz cycle ahead that
every trigger does there ("The pulse step clock" below); the ladder's
machine-cycle brackets hold both.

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

`PostBootState::apu_div_step` — DMG-family **1**. The DIV-APU divider counts from
the boot ROM's own NR52 power-on write, so the hand-off step is not 0, and the
warmup cannot supply it: its synthetic DIV runs 512 falling edges, a whole number
of eight-step rounds, leaving the divider exactly where the hwio replay's NR52
write put it.

On CGB / AGB the step is DIV's top three bits: the boot ROM writes NR52 at DIV
below `$2000` and DIV bit 12 clocks the steps, so a CGB cart (`$1E9C`) hands off
at **0** and a DMG cart (`$2674`) at **1**, and a Nintendo-licensed DMG cart,
whose palette choice moves DIV ([`ppu-timing.md`](ppu-timing.md), "The palette
choice"), at whatever its DIV says. The dumped boot ROMs run from power-on agree
for every cart `tests/bootrom.rs` uses; no census or golden line moved (the DMG
cart's step was 0).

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

## Derived instants: power-on and trigger restart (2026-12-06)

Derived from the gambatte `dmg08` / `cgb04c` captures alone; SameBoy 1.0.2
fails every row lifted here. These rules and the pulse step clock's below ride
the derived line clock (`Apu::derived`, set by `GameBoy::set_line_clock`): the
legacy clock keeps the rules it was measured with, so its census does not
move. Instants are CPU-side: "a write ending at DIV = x" is a write whose
machine cycle ends with the internal counter at x (the tick-then-access
sample; `examples/probe_iotrace` prints the write's cycle). The DIV-APU bit
(bit 12, bit 13 in double speed) falls at every multiple of `$2000` (`$4000`).

### The frame sequencer first samples the DIV-APU bit one machine cycle after power-on

`Apu::power_on`. The sequencer's edge detector leaves reset holding "bit
high": powered on with the bit low the release itself is its first event,
powered on with the bit high the first falling edge is (SameBoy's
`skip_div_event` counts the same thing from the other side). The level it
starts from is the counter **after its next increment**, and that increment is
no edge to it. Unit tests
`power_on_samples_the_div_apu_bit_after_the_counters_next_increment`,
`power_on_a_cycle_before_the_falling_edge_starts_from_bit_low`.

| rows | NR52 write ends at | bit after the next increment | captured |
|---|---|---|---|
| `sound/ch2_late_reset_nr52_1{a,b}` dmg08, cgb04c | `$0FF8` | low (`$0FFC`) | a length of 3 expires on the fifth falling edge: the FF26 read ending `$9FFC` returns 2, the one ending `$A000` returns 0 |
| `ch2_late_reset_nr52_2{a,b}` dmg08, cgb04c | `$0FFC` | high (`$1000`) | on the fourth: `$7FFC` returns 2, `$8000` returns 0 |
| `ch2_late_reset_nr52_ds_1{a,b}` cgb04c | `$1FF8` | low | fifth edge |
| `ch2_late_reset_nr52_ds_2{a,b}` cgb04c | `$1FFC` | high (`$2000`) | fourth edge |
| `ch2_init_reset_env_counter_timing_{1,2}` dmg08, `_{3,4}` cgb04c | `$AFF8`, `$2FF8` | low | the period-1 envelope's first step is on the eighth falling edge: the locking `NR22 = $08` ending `$9FFC` (dmg08) leaves volume 0, the one ending `$A000` volume 1 |
| `ch2_init_reset_env_counter_timing_{5,6}` dmg08, `_{7,8}` cgb04c | `$AFFC`, `$2FFC` | high | on the ninth (`$BFFC` / `$C000` on dmg08) |

The `_1` / `_2` rungs are one machine cycle apart, so the sample is bracketed
to exactly one increment on both models and both speeds: after the first, not
after the second. The length ladder and the envelope ladder agree on it
through two different consumers (the 256 Hz and the 64 Hz clock).

Not pinned: no ROM powers on one cycle before the bit *falls*. The same sample
then reads "low", and the fall is not an event; the previous rule read "high"
and consumed the fall as the skipped event. The two differ only in whether an
NRx4 length enable written before the next event takes the extra length
clock.

### A trigger's restart holds the envelope and sweep counters

`Apu::div_event` (`Pulse::envelope_hold`, `Pulse::sweep_restart_hold`). An
NRx4 trigger loads the envelope's period counter and the sweep's 128 Hz counter, and holds
them at that load until its restart completes: a frame-sequencer clock
landing inside the hold is lost. Unit tests
`an_envelope_clock_inside_the_trigger_restart_hold_is_lost`,
`a_sweep_clock_inside_the_trigger_restart_hold_is_lost`.

| rows | trigger write ends at | clock | captured |
|---|---|---|---|
| `ch2_init_reset_env_counter_timing_{9,10}` dmg08 | `$7FF8` | 64 Hz at `$8000`, 8 T later: counted | `NR22 = $09` (period 1) steps on the next event: the lock ending `$9FFC` leaves volume 0, `$A000` volume 1 |
| `_{11,12}` dmg08 | `$7FFC` | 4 T later: **lost** | steps eight events later: the locks ending `$9FFC` / `$A000` of the next round |
| `_{13,14}`, `_{15,16}` cgb04c | `$FFF8`, `$FFFC` | counted, lost | as on dmg08 |
| `ch1_init_reset_sweep_counter_timing_{1,2,3}` dmg08 | `$FFF8` | 128 Hz at `$0000`, 8 T later: counted | `NR10 = $20` (period 2, shift 0) overflows on the next sweep clock, `$8000`: `NR10 = 0` ending `$7FFC` saves the channel, ending `$8004` is too late |
| `_{4,5,6}` dmg08 | `$FFFC` | 4 T later: **lost** | overflows one sweep clock later: `$FFFC` saves, `$0004` too late |
| `_{7,8,9}` cgb04c | `$7FF4` | 12 T later: counted | overflows at `$0000` |
| `_{10,11,12}` cgb04c | `$7FF8` | 8 T later: **lost** | overflows at the following `$8000` |

So the hold covers the sequencer clock 4 T after the write's cycle and not the
one 8 T after — the first 2 MHz cycle after the write, `2 - lf_div` — for the
envelope on both models and for the sweep on the DMG, and two 2 MHz cycles
more for the sweep on CPU CGB C. Those are the lengths
`Pulse::trigger_sweep` already gave `sweep_restart_hold` (from the same-suite
`channel_1_sweep_restart` shadow-register behaviour): the gambatte ladders
bracket each to one machine cycle on hardware, and the sweep clock now honours
the hold it sits in. The envelope's hold is `Pulse::envelope_hold`.

The write's *own* sample of the sequencer is not late:
`ch2_init_reset_length_counter_timing_{1..4}` dmg08 take the NRx4 extra length
clock from a write ending `$DFFC` (the event at `$E000` is not a length step)
and not from one ending `$E000`. The lost clocks are the restart's, not a
shifted write.

Not measured: channel 1's envelope (the ladder is channel 2; channel 1 is given
the same hold), a retrigger of a running channel, the noise channel (untouched)
and double speed.

## Derived instants: the pulse step clock (2026-12-06)

Derived from the 44 gambatte `cgb04c` rows
`{sound,speedchange}/*ch1_duty0_pos6_to_pos7_timing*` (22 `_1` / `_2` pairs one
machine cycle apart) and the same-suite captures
`channel_1_freq_change_timing-cgb0BC` (CPU CGB 0/B/C), `-cgbDE`, `-A`,
`channel_1_align` and `channel_1_align_cpu` (CPU CGB E). SameBoy 1.0.2 fails
twelve of the gambatte rows. A "cycle" below is a 2 MHz cycle: half a machine
cycle in single speed, a whole one in double.

**The gambatte kernel.** Power the APU off and on (duty position 0), duty 0
(high on position 7 only), `NR13 = $C0` / `$E0`, trigger `NR14 = $87` (a step
every 128 / 64 cycles), a `dec b` delay across zero to five
`ldh (4D),a; stop` switches, then `NR14 = $80` in a loop. The retrigger drops
the frequency's high bits, so the position freezes where the delay left it:
`_outaudio0` ⇔ 6, `_outaudio1` ⇔ 7. Each pair says the seventh (15th, …) step
lies after the `_1` retrigger write and not after the `_2` one.

### The APU keeps real time through a speed switch

`Apu::set_double_speed_lag`, `Apu::leave_double_speed`. With every CPU instant
taken from `probe_iotrace`, the 44 rows were searched exhaustively at half-dot
resolution (`docs/sameboy-port/tools/apu_switch_fit.py`) over a model with
five free quantities: how much longer than its machine cycles an entering and
a leaving STOP last for the APU, where the 1 MHz step grid sits after a
single- and after a double-speed power cycle, and the trigger's start delay
(the first step is the first grid point at least that long after the trigger
write). Every solution has

| quantity | bracket | the PPU's value (`Ppu::derived_switch_hd`) |
|---|---|---|
| entering STOP | 1.5 … 2.5 dots longer than its machine cycles | 2 dots longer |
| leaving STOP | 0.5 … 1.5 dots shorter | 1 dot shorter |

So the APU counts the same real time across a switch as the PPU, whose values
come from the `lcd_offset` and `speedchange` mode-3 rows: nothing about the
pause is APU-specific. In this model's dots the entering pause's first cycle
hands the 2 MHz grid one extra cycle, and the leaving STOP moves the grid a
dot against the CPU's (`Apu::lag`) — with the two in step that dot comes out
of a whole cycle. `speedchange2_…_ds_1` (three rows),
`speedchange_…_nop_ds_1`, `speedchange4_…_nop_1` and `speedchange5_…_1`
(three) need the lost cycle; their `_2` siblings bracket it. Unit test
`leaving_double_speed_takes_a_dot_off_the_apu_clock`.

Not measured: the wave and noise units across a switch (they share the grid),
and a switch taken with an interrupt pending (it has no pause; the leave moves
the grid all the same).

### The step grid, and CPU CGB C one cycle ahead of CPU CGB E

`Apu::trigger_ahead`, `Apu::phase_runs_while_off`. A triggered pulse takes its
first step on a 1 MHz grid, so a trigger written a cycle later steps on the
same grid point. Double-speed captures, in machine cycles:

| capture | power-on after power-off | trigger after power-on | first step after the trigger |
|---|---|---|---|
| gambatte `sound/…_ds_{1,2}`, `_ds_{3,4}` (cgb04c) | 5 | 30 | 68 at `$7E0`: the seventh step lies between the retriggers 451 and 452 after the trigger |
| `sound/…_ds_{5,6}` (cgb04c) | 5 | 31 | 67: between 450 and 451 |
| same-suite `channel_1_align` (CPU CGB E) | 4 | 19, 20, 22 | 7, 6, 6 at `$7FF` (69, 68, 68 at `$7E0`): duty 2's fifth step shows in the PCM12 read 15, 14 and 14 after the trigger |
| `channel_1_align_cpu` (CPU CGB E) | 4, 5, 7 | 19 | 7 each time |
| `channel_1_freq_change_timing-cgb0BC` | 4 | 25 | 12 at `$7FC` (68 at `$7E0`), read through the write race below |

- CPU CGB E's grid restarts at the **power-on** write: `channel_1_align_cpu`
  moves the power-off and reads the same.
- CPU CGB C's two captures disagree when counted from the power-on write
  (gambatte: the odd distance 31 has the shorter delay; same-suite: the odd
  distance 25 the longer one) and agree from the **power-off** write (36,
  even: shorter; 29, odd: longer). So on CPU CGB C the 1 MHz phase restarts at
  the power-off write and runs on while the APU is off.
- Counted that way CPU CGB C is one cycle ahead of CPU CGB E at both phases: a
  start delay of `5 - lf_div` against `6 - lf_div`.

In single speed the cycle is invisible — both instants lie in the machine
cycle every access sees whole — until a switch into double speed, where a
cycle is a machine cycle: with CPU CGB E's delay 18 of the 44 rows fail,
`speedchange4_…_2` and the three `speedchange5_…_2` among them.

Unit tests `the_power_off_write_anchors_the_pulse_step_grid`,
`cgb_c_frequency_change_rows_match_the_capture`.

**Not pinned on CPU CGB C itself:** no CPU CGB C capture moves the power-off
against the power-on inside one kernel. The power-off anchor is what makes the
gambatte and same-suite captures agree while the write race and the PCM12 hide
below keep CPU CGB E's reach; keeping the power-on anchor instead needs both
to reach three cycles on CPU CGB C. A CPU CGB C capture of
`channel_1_align_cpu` would settle it. Also not measured: a retrigger of a
running channel on CPU CGB C (given the same cycle), channel 2 (the captures
are channel 1's) and the AGB (it keeps CPU CGB E's delay, which its `-A` row
fits).

### The frequency-high write race and the PCM12 hide

`Apu::step_back_any_parity`, `Apu::read_mask`. Same-suite
`channel_1_freq_change_timing` triggers at `$7FC` (a step every 8 cycles),
clears the frequency's high bits with a second NR14 write `d + 2` machine
cycles later, and reads PCM12 two machine cycles after that write (high
nibble) and 21 after that (low nibble). The low nibble is `$F` when the write
found the position on 6: the running period still ends, on 7, and the new one
is too long to leave it. Double-speed rows, `d` = 50 … 57:

| capture | bytes | sixth, seventh step after the trigger | reading |
|---|---|---|---|
| `-cgb0BC` | `00 00 0F 0F 0F 0F 0F 0F` | 52, 60 | the writes at 52 and 53 leave 5; the reads at 60 and 61 hide the rise |
| `-cgbDE` | `00 00 00 0F 0F 0F 0F FF` | 53, 61 | the writes at 53 and 54 leave 5; the read at 61 shows the rise |
| `-A` | `00 00 0F 0F 0F 0F 0F FF` | 53, 61 | only the write at 53 leaves 5; the read at 61 shows the rise |

- A write in either of the two cycles after a step undoes the step: CPU
  CGB E's row has it at 53 and 54, and CPU CGB C's, with its steps a cycle
  earlier, at 52 and 53 — one rule. The AGB has it in the first cycle only.
  The DMG cannot tell: its countdown is odd at every write.
- CPU CGB C's PCM12 hides a pulse's rising step for two cycles: 0 at 60, the
  step's own cycle, and at 61. Its single-speed row
  (`00 00 00 0F 0F FF FF F0`) reads 0 in the step's machine cycle and `$F` in
  the next, three cycles after the step, so the hide is two or three cycles;
  two is the read's own machine cycle in single speed, which is how the
  suite's README states the glitch.

With the same-suite power cycle (4 machine cycles) this model and the one it
replaces read alike through PCM12 — a step a cycle earlier, hidden a cycle
longer — so no same-suite verdict moves.

## SameBoy countdown model

The APU follows SameBoy 1.0.2's countdown model (`src/apu/`):

- Pulse/noise step on a machine 2 MHz grid (`Apu::phase`, bit 1 = `lf_div`); triggers anchor to that grid.
- The duty bit / LFSR sample is LATCHED at expiries.
- NR52 power-on restarts the frame sequencer (with the DIV-event skip glitch when the DIV-APU bit is high) and, except on CPU CGB C, the 1 MHz phase (see "The pulse step clock").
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
| apu.c:892/973 square/noise step on the batch's last 2 MHz cycle from a 0 sample | (mask source) | noise as upstream; pulse hidden for two cycles (`Apu::pulse_rise`) | — | `Apu::run_granule`; see "The pulse step clock" |
| apu.c:517/520/547 double-speed envelope step masks PCM12 by the pre-step volume | (mask source) | ported | — | noise masks PCM12 too, as upstream |
| timing.c:458 mask reset per `GB_advance_cycles` | — | per `Apu::tick` | — | |
| apu.c:499 `nrx2_glitch` | `<= C`: old→$FF→value | twice | once | DMG family keeps once (pre-CGB $x0 writes are per-unit non-deterministic upstream) |
| apu.c:1187 `nr10_write_glitch` | `<= C` / `> C` branch | C branch (its double-speed corruption-table cell, instance-specific upstream, unmodelled) | D/E branch | DMG: C branch |
| apu.c:1327 NR10 `old_negate = true` | `<= C` | forced | written bit | DMG keeps the written bit |
| apu.c:1389 NRx4 freq-high step-back | `== D/E \|\| countdown & 1` | always | always | Agb: odd countdown (`Apu::step_back_any_parity`) |
| trigger start delay | — | `5 - lf_div` (retrigger `3 - lf_div`) | `6 - lf_div` (`4 - lf_div`) | `Apu::trigger_ahead`; not in SameBoy 1.0.2 |
| the 1 MHz phase restarts | — | at the NR52 power-off write, running on while off | at the power-on write | `Apu::phase_runs_while_off`; not in SameBoy 1.0.2 |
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
`Apu::tick`, whose last granule holds the last 2 MHz cycle. The noise channel
keeps that rule; a pulse channel's rising step is hidden for two 2 MHz cycles
(`Apu::pulse_rise`, "The pulse step clock" above).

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
- gambatte `ch1_init_reset_sweep_counter_timing_{1..12}` pass on both models: a sweep clock inside the trigger's restart hold is lost (see "A trigger's restart holds the envelope and sweep counters").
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

- How long a switch lasts for the APU — two dots longer than its machine
  cycles entering, one dot shorter leaving — is derived under "The pulse step
  clock" above.

## The granule grid (2026-08-05)

The APU does not advance a machine cycle at a time. It advances in whole 2 MHz
**granules** of two dots — two per single-speed machine cycle, one per
double-speed one — off a grid that can sit a dot away from the CPU's own.
`Apu::lag` holds that remainder (0 or 1 dot at a machine-cycle boundary), and
whatever falls inside the unfinished granule is not observable yet.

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
same-suite `channel_1_sweep_restart_2`.

**Three events move the grid:**

| event | effect | from |
|---|---|---|
| NR52 power-on | the grid trails by a dot in single speed, is in step in double | gambatte `PSG::reset` (`lastUpdate_ = ((lastUpdate_ + 3) & -4) - !ds`). The power-on does it, not the power-off: `sound/ch2_late_reset_nr52_ds_{1,2}b` (off in single speed, on in double) fail on a grid carried over from the power-off |
| STOP *entering* double speed | one extra granule (`Apu::set_double_speed_lag`) | "The pulse step clock" |
| STOP *leaving* double speed | the grid moves a dot, and gives up a granule when it was in step (`Apu::leave_double_speed`) | "The pulse step clock" |

Save state carries `lag`, the pending edge and `pulse_rise`.

### What is already ruled out

Do not retry these; each was measured against the `speedchange*_ch2_nr52` rows
before the granule grid lifted them: deferring the length clock a machine cycle, deferring the whole APU step,
snapshotting pre-clock bits at the read (plain, cycle-keyed, speed-scoped and
granule-scoped), shifting the APU's divider view, moving the div_write edge,
suppressing the entering-side div event, and stepping the frame sequencer at
T-cycle granularity. The last of those is the useful negative: resolution is not
the problem, the observation point is.
