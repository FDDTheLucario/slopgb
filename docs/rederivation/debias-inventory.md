# Emulator-source bias inventory

State date: 2026-12-10, taken at `ed0191a8` (`main` and `rederive` were the same
commit); the `landed` marks, the de-bias state and the exemptions table were
updated on 2026-12-11 (task Z2) from the landing commits. Paths and lines in the
tables are as of the first date. Companion: [debias-meta-prompt.md](debias-meta-prompt.md), the task
list that removes what is listed here.

An **emulator-source bias** is a behaviour the tree has because the old port
(the oracle) had it, not because hardware evidence requires it. The clean
room reproduced the oracle wherever no evidence decided, and marked most of
those rules "oracle only". This file lists every one still on `main`, plus
the unmarked ones the scan found.

- [How this was made](#how-this-was-made)
- [Reading a row](#reading-a-row)
- [Counts](#counts)
- [Top ten by value](#top-ten-by-value)
- [State of the de-bias work](#state-of-the-de-bias-work)
- Tables: [APU](#apu) · [Interrupts, HALT, STOP](#interrupts-halt-stop) ·
  [STAT](#stat) · [Window](#window) · [Pipeline](#pipeline) ·
  [VRAM DMA](#vram-dma) · [OAM DMA](#oam-dma) · [Small items](#small-items) ·
  [Boot and power-on data](#boot-and-power-on-data) · [SGB HLE](#sgb-hle) ·
  [SNES audio](#snes-audio) · [Outside the plans](#outside-the-plans)
- [Oracle exemptions on main](#oracle-exemptions-on-main)
- [Left out on purpose](#left-out-on-purpose)
- [Not verified](#not-verified)

## How this was made

Ten Sonnet readers took one plan each with its code, its audit records
(`~/rederive/records/`) and its unmerged branch; an eleventh read the files
no plan names. Two Haiku sweeps listed the oracle exemptions, the branch
state, the plans' TSVs and every "oracle only" comment (118 lines in 33
files under `crates/slopgb-core/src`, 74 of them outside test modules). Nothing was run: no census, no
oracle test, no mutation. Every `file:line` was grepped on `main` by the
reader that reported it; the rows this file ranks in the top ten were
grepped again. Duplicates across readers are merged into one row and the
other IDs are not reused, so the numbering has gaps.

Evidence columns repeat what the plans and audits say unless the row says
"verified". A row is a candidate, not a verdict: the verdict is a task in
the meta prompt.

## Reading a row

Paths are under `crates/slopgb-core/src/` unless they start with `crates/`
or `tests/` (then `crates/slopgb-core/tests/`).

| Column | Meaning |
|---|---|
| Where | file and line on `main` |
| Rule | what the code does |
| Recorded | where a plan or audit records it: P = the subsystem's plan in this directory, A = its audit record, N = `~/rederive/records/NOTES.md`, R = this directory's README (Open evidence); "unmarked" = nowhere |
| Evidence | hardware evidence that speaks to it |
| Could pin it | census rows or ROM sources that exercise it; "none" = no ROM in either bundle |
| Closes | what ends the question: `landed <step> <commit>` = removed or changed by a de-bias pass that is now on `rederive` (was `branch`); `landed FD` = closed by the final pass, with its verdict; `landed FD2` = closed by the second pass ([final-debias.md](final-debias.md#second-pass)), with its verdict; "(FD: ...)" / "(FD2: ...)" after another value = what that pass measured; `now` = decidable from evidence in reach (census, ROM sources, documents, die sheets, boot ROMs); `rom` = needs a new test ROM run on hardware; `hw` = needs an existing ROM or dumper run on a unit nobody has measured; `user` = needs a decision from the user; `never` = not observable on hardware (an emulator choice) |
| D | size of the work that can be done in the tree today: S = a deletion, citation, comment or one census; M = a mutation census, ROM-source reading and a derivation; L = a die-level derivation against conflicting evidence, or a structural rewrite |

For a `rom` or `hw` row the work in the tree is the mutation census, the
keep-or-remove verdict under the user's rule, and the specification of the
ROM that would settle it. D is the size of that work, not of the capture.

## Counts

| Subsystem | Rows | S | M | L | landed | now | rom | hw | user | never |
|---|---|---|---|---|---|---|---|---|---|---|
| APU | 46 | 22 | 21 | 3 | 5 | 4 | 25 | 10 | 1 | 1 |
| Interrupts, HALT, STOP | 19 | 12 | 6 | 1 | 4 | 2 | 8 | 2 | 2 | 1 |
| STAT | 19 | 13 | 6 | 0 | 4 | 4 | 9 | 2 | 0 | 0 |
| Window | 23 | 16 | 5 | 2 | 8 | 8 | 7 | 0 | 0 | 0 |
| Pipeline | 21 | 5 | 12 | 4 | 2 | 5 | 12 | 1 | 1 | 0 |
| VRAM DMA | 20 | 14 | 5 | 1 | 6 | 3 | 10 | 1 | 0 | 0 |
| OAM DMA | 10 | 6 | 3 | 1 | 0 | 4 | 2 | 3 | 0 | 1 |
| Small items | 13 | 8 | 5 | 0 | 0 | 2 | 8 | 3 | 0 | 0 |
| Boot and power-on data | 11 | 6 | 4 | 1 | 0 | 5 | 0 | 4 | 2 | 0 |
| SGB HLE | 15 | 9 | 6 | 0 | 0 | 2 | 9 | 1 | 0 | 3 |
| SNES audio | 18 | 11 | 4 | 3 | 6 | 1 | 0 | 10 | 1 | 0 |
| Outside the plans | 8 | 6 | 2 | 0 | 0 | 4 | 3 | 0 | 1 | 0 |
| **Total** | **223** | **128** | **79** | **16** | **35** | **44** | **93** | **37** | **8** | **6** |

So 79 rows (`landed` and `now`) are settled or can be with what is in reach,
130 wait for a ROM or a capture, 8 for the user, and 6 have no hardware
answer. The final pass ([final-debias.md](final-debias.md), 2026-12-11)
moved 9 rows to `landed FD` and 12 from `now` to `rom`: their mutation
moves no row, so only a new ROM can decide them. The second pass ([final-debias.md](final-debias.md#second-pass),
2026-12-12) moved 17 more rows to `landed FD2` and one (WIN-5) from `now`
to `rom`; the table above still counts as of the first pass.

## Top ten by value

Value = how much oracle-shaped behaviour goes away, how good the evidence
in reach is, and how little the change costs.

1. **The four written de-bias passes** (WIN-1, WIN-2, WIN-3, WIN-4, WIN-6,
   WIN-14; STAT-1 to STAT-4; IHS-3, IHS-4, IHS-6, IHS-12; VDMA-1, VDMA-2,
   VDMA-3, VDMA-6, VDMA-8, VDMA-9). Twenty rows were removed, audited
   and census-identical on branches; they are now landed on `rederive`
   (B1-B4). The WIN-1 against
   the STAT rise question was ruled in B0b and landed with B4.
2. **Rows whose expected result is another emulator's output** (APU-9,
   BOOT-8, BOOT-2, PIPE-14, MISC-21, MISC-22). "Census identical" binds the
   tree to these rows, and through them to an emulator. BOOT-8 is the
   clearest: the code leaves the DMG logo's tile-map rows out of post-boot
   VRAM against a hardware capture in the evidence set, because 14 rows are
   judged against emulator-drawn pictures. Needs a provenance table of
   every row, then the user.
3. **The staged-write debts** (PIPE-19, PIPE-20, PIPE-6). `ppu/regs/stage.rs`
   decides when a mid-line SCX, SCY, WX or palette write reaches the
   pixels, with constants and guards whose comments justify them by the
   rows they keep green. The file is carried over from the oracle tree; the
   clean room replaced only its CGB delays. Every raster effect goes
   through it.
4. **The mode-0 lead** (PIPE-10). `2 + fetched - ds` in
   `ppu/render/mode0.rs:182` is the same expression as line 289 of that file
   at the `rederive-oracle` tag (verified): it was never rederived. It sets
   the HBlank instant on every line with objects, and the plans admit the
   pixel photographs and the interrupt grids disagree by a dot there.
5. **The pulse step rules** (APU-2, APU-3, APU-4). The `$700` step-back and
   the `$400` retrigger shift were fitted from oracle boundary probes, and
   the audit records them as suspected artefacts. No mutation census of
   the APU exists, so nobody knows whether any row needs them.
6. **Envelope and noise state shaped by decoded oracle saves** (APU-13,
   APU-16, with the smear-table rows APU-20, APU-21, APU-22). The audit
   found the port's three-part envelope state and its noise timing state
   one for one; the specification's die reading has a different shape.
7. **APU round 5** (the 12 `oracle_irq_halt_stop` cases; APU-6, APU-38,
   APU-39 are the suspects). No ROM reads PCM12 there and one capture
   backs the hide window at all. The question is whether to fit a fifth
   round to the oracle or to exempt the cases with a signature.
8. **Hand-off values the boot ROMs can check** (BOOT-4, BOOT-5, BOOT-6,
   BOOT-9). `tests/bootrom.rs` runs the dumped DMG0, SGB and SGB2 boot ROMs
   but compares only registers and RAM for them; the colour models also
   get LCD position and DIV. Extending the comparison tests three
   oracle-only values against firmware, with no new hardware.
9. **S-DSP rules both documents contradict** (SNES-3, SNES-5, SNES-8,
   SNES-9, SNES-10, SNES-12). Each is a small change, and anomie's
   document and fullsnes agree with each other against the oracle. Done
   2026-12-11, a0acdcce ([snes-audio](snes-audio.md#six-rules-to-the-documents-2026-12-11)),
   except O8b and the FIR's final mask, where the documents turned out not
   to agree.
10. **Unobserved rules with no evidence either way** (IHS-1, IHS-2,
    SMALL-6, SMALL-7, SMALL-9, ODMA-2, ODMA-3). No row, golden line or
    mooneye case moves without them. README decision 5 is still open:
    reproduce the oracle (today's default) or remove.

## State of the de-bias work

Updated 2026-12-11 (task Z2). Every pass below is on `rederive`, each landed
by a gated fast-forward; census identical (7199 rows, none baselined) at
each. The branches and dirty worktrees the 2026-12-10 version listed are
superseded.

| Work | Landed on `rederive` | State |
|---|---|---|
| VRAM DMA (B1) | 6a40e1e8 | gate PASS outright; golden unchanged; one exemption, `oracle_fuzz` `io_seed3.gbc` on the CGB family (item 1) |
| Interrupts, HALT, STOP (B2) | 525144d3 | gate PASS; audit PASS WITH CHANGES, C1-C3 applied; 218 exact exemptions (items 1, 12, 7); the empty `vram_dma_halt_not_taken` and its call are gone |
| STAT (B3) | bcb821cc | gates PASS; audit PASS WITH CHANGES, C1-C3 applied; golden `lycdisable_ff45_ds_2_xout0` [Cgb]; 33 LYC-cadence exemptions and 13 listed save-state loads |
| Window (B4) | 524f0bf5 | gates PASS; audit PASS WITH CHANGES, C1-C4 applied; golden three [Cgb] lines; window exemptions, each with a signature: D4 on `io_seed7` (5 DMG-family cases) and at 32 `oracle_stat_fuzz` instants (122 case-instants), D6 on 6 cases, groups B-E on 46 cases; the window's D2 against the STAT rise was ruled in B0b and holds on the STAT engine |
| APU round 5 (C) | 5041b708 | `STATE_VERSION` 44; the 12 CPU CGB C `oracle_irq_halt_stop` cases closed; no exemption |
| SGB fuzz (S) | fd8e2091 | 66 cut-packet cases exempt exactly (an evidence decision, `SGB_CUT_EXEMPT`); the exact set is drained |
| Rules citations (K) | 401e1e0a | comments only: R1, R2, R3, R4, R6, T4, T5, W25 re-sourced; D1 cite-only; T3 undecided with oracle parity kept |
| Final pass (FD) | dbc2a135, 2026-12-11 | 60 mutations measured ([final-debias.md](final-debias.md)); APU-28 changed on die evidence; two dead staging arms deleted; comments re-sourced; census identical, golden untouched, no exemption added, no stream change |
| S-DSP to the documents (SNES-3, -5, -8, -9, -10, -12) | a0acdcce, 2026-12-11 | the six rules follow fullsnes and anomie (O8b and the FIR mask kept: not agreed); `dsp_oracle` on streams kept off the triggers, 100 000 equal; recorded traces, fixtures and two plugin blobs listed exactly; gbtr census identical, SGB fuzz unchanged |
| Strict exemptions (B5) | a9cbb9b2 | `RISE_EXEMPT` (83 cases) and `WRITE_COMMIT_LOADS` (102 loads) fail when a listed case stops differing |
| Second final pass (FD2) | `a3f6e6b2` (docs `1b3b3d99`), 2026-12-12 | PIPE-10's object term removed (66 oracle cases exempt by count and hash, `OBJECT_RISE_EXEMPT`); the DMG0 and SGB hand-offs, the DMG flags and FF46's power-on value follow the dumped boot ROMs (every dmg0/sgb/sgb2 oracle case runs from the oracle's state after its first step, `boot_handoff.rs`); 12 more rows measured ([final-debias.md](final-debias.md#second-pass)); census identical, golden untouched, no stream change |

`STATE_VERSION` moved only once, to 44 (APU round 5); no de-bias pass changed
the stream. The old comment-scrub and relicense notes about the branches no
longer apply: the passes were rebuilt on the MIT tree.

## APU

Plan: [apu.md](apu.md) (P; "OO" is its table "Oracle-only and open
behaviours", R3 and R4 its implementation rounds). Audits: `~/rederive/records/apu-audit.md`,
`~/rederive/records/apu-round4-audit.md` (A, A4). No mutation census of the APU is in the
repository, so the "could pin it" column is by name, not by measured
movement. SameSuite's README gives no per-ROM verdict for CPU CGB C ("fails
most") and calls the AGB unverified; the only CPU CGB C capture of the PCM
glitch is `apu/channel_1_freq_change_timing-cgb0BC`.

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| APU-1 | `apu/mod.rs:239` | a period write reaches a tick's reload up to N cycles late: N per revision and speed | P OO, R4 | one SameSuite capture per revision | `apu/channel_1_freq_change_timing-*`; gambatte `speedchange/*pos6_to_pos7*` | rom | M |
| APU-2 | `apu/pulse.rs:136`, `apu/mod.rs:250` | a non-trigger NRx4 write near a tick that takes the period from `$700` or more to below it steps the duty position back | P OO, A §3 (suspected artefact) | none: captures read PCM12, not the position | none | landed FD dbc2a135: re-sourced, 2 rows; the `$700` bound: rom | M |
| APU-3 | `apu/pulse.rs:196` | CPU CGB E: a retrigger steps the duty position when the counter has reached `$400` and the new period has not | P OO, A §3 (suspected artefact) | `apu/channel_{1,2}_restart` fit it | gambatte `sound/ch{1,2}_init_pos_*`; `apu/div_write_trigger*` | rom (FD: nothing moves; ROM named in the code) | M |
| APU-4 | `apu/pulse.rs:174` | the first trigger after boot takes the APU-3 shift, one after an NR52 power cycle does not | P OO | gambatte `sound/ch2_init_pos_*` on E | the APU-3 rows | rom (FD: nothing moves) | M |
| APU-5 | `apu/pulse.rs:203` | a sweep write-back landing on a reload leaves the counter at least one cycle | A §3.8 | none | none | rom | S |
| APU-6 | `apu/pulse.rs:149` | CPU CGB C: PCM12 reads 0 for a rising pulse output in its tick's cycle and the next | P (P5) | one capture | `apu/channel_1_freq_change_timing-cgb0BC` | hw | S |
| APU-7 | `apu/mod.rs:411`, `apu/envelope.rs:96` | CPU CGB C, double speed: PCM12 at an envelope step keeps old bits; channel 4's step masks channel 2's read | P OO, R3, R4 | none | none | hw | S |
| APU-8 | `apu/noise.rs:154` | CPU CGB C: PCM34 hides a rising noise output for 2 cycles (1 in double speed) | P OO | README quirk statement only | `apu/channel_4_*` on C: no hardware verdict | hw | S |
| APU-9 | `tests/gbtr/same_suite.rs:184` | `CGB_C_PASSES`: 43 channel 1, 2 and 4 verdicts on CPU CGB C (11 pass, 32 fail) are the old emulator's | P evidence map, R | README "C fails most" | the 43 ROMs on a CPU CGB C | user | M |
| APU-10 | `apu/envelope.rs:174` | CPU CGB C: NRx2 writes follow Pan Docs' CGB-02/04 rules | P OO | Pan Docs "Obscure Behavior"; SameSuite tables are E only | `apu/channel_1_volume`, `apu/channel_{1,2}_nrx2_glitch` on C | hw | S |
| APU-11 | `apu/envelope.rs:201` | DMG, AGB and E share E's NRx2 table | P OO | E table; gambatte lock writes give one DMG/C case | the same ROMs on a DMG and an AGB | hw | S |
| APU-12 | `apu/envelope.rs:162` | the 4-bit volume wraps through a rail unless the rail latch is set | R4 (fuzz seed 233), A4 change 2 | die sheet 20 stop latch; the cell name in the comment is unverified | none | rom (FD: nothing moves) | M |
| APU-13 | `apu/envelope.rs:118`, `apu/clock.rs:138` | envelopes arm on the sequencer bit's rise and step at the next event; the rail latch is set at arming | P OO, A §2 (shape came from decoded oracle state) | gambatte `sound/ch2_init*_env_counter_timing_*` fit either reading | those rows; `apu/channel_{1,2,4}_volume_div` | rom (FD: a rail stop is pinned by mooneye `boot_hwio-C`; the instant is not) | L |
| APU-14 | `apu/envelope.rs:182` | an NRx2 write leaves the rail latch set; over a railed volume a period of 0 clocks as non-zero | P OO | none | none | rom | S |
| APU-15 | `apu/noise.rs:254`, `apu/envelope.rs:44` | channel 4's restart has no envelope hold; channels 1 and 2 hold 2, channel 1's unmeasured | P OO | the hold rows are channel 2, DMG and C | none | rom | S |
| APU-16 | `apu/noise.rs:34` | the noise timing state (2 MHz countdown, one-shot realign, counted flag, start wait) | P OO, A §2 (the port's state one for one) | die sheet 20: a 3-bit divider on a 512 kHz stage | `apu/channel_4_*` | now | L |
| APU-17 | `apu/noise.rs:329` | E and AGB first-count table per r and phase | P (N1, N2), A §2 (the port's values) | SameSuite ch4 tables on E; none for the AGB | `apu/channel_4_{delay,frequency_alignment,equivalent_frequencies}` | now | M |
| APU-18 | `apu/noise.rs:350` | CPU CGB C first-count phase table | P OO, A §2, R3 | none | `apu/channel_4_{delay,align}` on C: no verdict | hw | S |
| APU-19 | `apu/noise.rs:196` | CPU CGB C, double speed: a trigger with select above 0 counts one cycle later | P OO, R4 | none | none | rom | S |
| APU-20 | `apu/noise.rs:299` | `level_mask`: DMG and C NR43 write clocks when the counter meets a gathered mask (stage 11 for select 10 in 7-bit mode) | R3, R4, A4 #1 (a row of the port's table) | none on C or DMG | `apu/channel_4_lfsr_{15_7,7_15}`, `apu/channel_4_freq_change` (E) | rom (FD: no row; one `[Cgb]` golden line) | M |
| APU-21 | `apu/noise.rs:118` | `write_select`: E compares bit 12 under select 4; the AGB the selected bit alone | R4, A4 #2 (a row of the port's table) | rows do not separate it | `apu/channel_4_freq_change`, `apu/channel_4_lfsr_15_7` | rom (FD: nothing moves) | M |
| APU-22 | `apu/noise.rs:226` | DMG and C: the NR43 clock writes bit 6 in either width | R4, A4 #3 (the port's 7-bit-step rule) | none | `apu/channel_4_lfsr_7_15` on C | rom (FD: no row; one `[Cgb]` golden line) | M |
| APU-23 | `apu/noise.rs:232` | after an NR43 write in a counting cycle the divider reloads on a 512 kHz grid | P (N4), R4 | instants only, no mechanism | `apu/channel_4_freq_change` (E) | landed FD dbc2a135: pinned by `channel_4_freq_change` [CgbE] | L |
| APU-24 | `apu/noise.rs:52` | DMG start wait 6 and its first-count table | A §2 (the port's constant) | die structure; the DMG has no PCM34 | none | rom | M |
| APU-25 | `apu/noise.rs:86` | the DMG noise counter runs from power-up | P OO | die sheet 20 | none | rom | S |
| APU-26 | `apu/sweep.rs:84` | the APU reset leaves the sweep timer at 7 with the write-back armed | R4, A4 #7 (coincides with the port's value) | none | none | rom | S |
| APU-27 | `apu/sweep.rs:51` | the write-back is never disarmed | R4, P OO | none | none | rom | S |
| APU-28 | `apu/sweep.rs:153` | a tick during the restart's own calculation writes back the shifted copy alone | P task 7 | the die gives 0: evidence against the oracle | none | landed FD dbc2a135: changed to the die's sum | M |
| APU-29 | `apu/sweep.rs:209` | a stalled calculation resumes with its old shift count; clearing the direction at step 0 turns the channel off | P task 7 | the die disagrees on the second | none | rom (FD: the stall is pinned by `channel_1_sweep_restart`; the resume is not) | M |
| APU-30 | `apu/sweep.rs:219` | CPU CGB C: an NR10 write during a calculation latches the adder at once | P task 7 | no C capture | `apu/channel_1_sweep_restart` on C | hw | S |
| APU-31 | `apu/clock.rs:260` | CPU CGB C, double speed: sweep trigger lead 5 dots (3 otherwise) | A4 #8 (fitted constant) | none | none | rom | S |
| APU-32 | `apu/clock.rs:18` | sweep restart hold 2 dots (DMG), 6 (CGB); the AGB takes 6 | P (W5) | gambatte and SameSuite rows for DMG, C, E | none for the AGB | hw | S |
| APU-33 | `apu/clock.rs:24` | a sweep write-back reloads a tick within 1 dot (3 on C) | P (K11) | bracketed to a machine cycle | `apu/channel_1_freq_change_timing-*` | rom | M |
| APU-34 | `apu/clock.rs:226` | sweep calculation instant for steps 1 to 6, in double speed and from off | P task 7 (W3, W4) | steps 0 and 7 pinned | `apu/channel_1_sweep*` | rom | M |
| APU-35 | `apu/sweep.rs:164` | pace 0 to non-zero at timer end ticks at once; direction set between calculation and write-back adds 1 | P task 7 | die and Pan Docs | none | rom | M |
| APU-36 | `apu/clock.rs:56` | the single-speed sequencer samples a fall 3 dots before the cycle end (rows fit 1 to 4) | P (K9, W1) | brackets only | `apu/channel_1_sweep*`, `apu/div_write_trigger*` | rom | M |
| APU-37 | `apu/clock.rs:76` | at a speed switch the sampler is re-read and no event added | P OO | gambatte `speedchange/*ch2_nr52*` pin counts only | those rows; age `speed-switch/spsw-ch2-lc-delay-cgbBCE` | landed FD dbc2a135: re-sourced, 3 rows | M |
| APU-38 | `apu/mod.rs:81` | the switch's extra dots fall at fixed places inside the pause | P (K1, K2) | totals pinned, the place is not | none | rom | M |
| APU-39 | `apu/mod.rs:176`, `apu/io.rs:264` | first 1 MHz edge 3 or 4 dots after power-on; C's grid anchored at power-off | P (K6, K7) | bracketed to a machine cycle | `apu/channel_1_align_cpu` on C | rom | M |
| APU-40 | `apu/sequencer.rs:35` | after a power-on that finds the bit high, NRx4's extra length clock reads as not clocking until the second fall | P OO | no ROM writes NRx4 there | none | rom | S |
| APU-41 | `apu/mod.rs:119` | a power-on that moves the 2 MHz grid samples one dot twice or skips one | P OO | none | none: the raw stream is the emulator's | never | S |
| APU-42 | `apu/mod.rs:58` | five DMG-family models share the DMG arms; the AGB shares E's except APU-1, APU-2, APU-21 | unmarked | `dmg08` rows and one AGB ROM | none per model | hw | S |
| APU-43 | `model.rs:313`, `interconnect/boot.rs:156` | post-boot duty advance 860 or 1300 and `apu_div_step` reused across models | unmarked | gambatte `sound/ch1_init_pos_*`, DMG and C only | none for E or the AGB | hw | M |
| APU-44 | `apu/io.rs:257` | NR52 power-on clears the wave sample buffer and keeps the position | unmarked | `apu/channel_3_delay` (E) | `apu/channel_3_*` | landed FD dbc2a135: re-sourced, 16 rows | S |
| APU-45 | `apu/wave.rs:103` | wave trigger delay 6 on every model; DMG access and corruption windows | unmarked (the plan calls the wave channel clean) | blargg `dmg_sound` 09, 10, 12 | those; gambatte `sound/ch3_*` | now | S |
| APU-46 | `apu/output.rs:25` | one high-pass charge factor for every model | unmarked | a DMG measurement | none: affects only the resampled stream | now | S |

**Round 5.** `oracle_irq_halt_stop` differs from the oracle in 12 CPU CGB C
cases (gambatte `speedchange/*ch1*duty0_pos6_to_pos7_timing*_2`): one
M-cycle's PCM12 read is `0C` here and `00` there. The ROMs are judged on
audio and never read PCM12. The path is `Apu::pcm12` through
`pcm_hiding_rise` (APU-6); the suspects are the place of the pause's extra
dots (APU-38), C's power-off anchor (APU-39) and the hide window itself.
No audit covers it and nothing was run for this inventory.

## Interrupts, HALT, STOP

Plan: [interrupts-halt-stop.md](interrupts-halt-stop.md). Audit:
`~/rederive/records/interrupts-halt-stop-debias.md`. The acknowledge window, the FF0F and FF41
write leads, the DMG halt-late masks and `PAUSE_MCYCLES` are pinned
two-sided and are not listed.

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| IHS-1 | `interconnect/speed/stop.rs:92`, `ppu/mod.rs:289` | `lcd_half_dots`: a half-dot count since the LCD enable; every switch adds 4 | P Oracle-only, A item 7; unobserved by the whole corpus | none | none (plan task 8 specifies the ROM) | user | S |
| IHS-2 | `interconnect/speed/stop.rs:143` | leaving double speed with the LCD off moves the CPU by 6 half-dots when that count reads 4, else 2 | same | none | none | user | S |
| IHS-3 | `interconnect/speed.rs:224` | `halt_entry_impl`: HALT entry looks ahead for a mode-0 rise only, in single speed only | P Oracle findings, A item 1 | mode-0 rows pin the rise two-sided; nothing pins the restriction | gambatte `halt/late_m0irq_halt_dec_scx*`; age `halt-m0-interrupt` | landed B2 525144d3 | S |
| IHS-4 | `interconnect/speed.rs:224` | a divider-clocked flag in the prefetch does not stop the halt | P Still open, A item 1 | die order by rule only | none | landed B2 525144d3 | S |
| IHS-6 | `interconnect/tick.rs:48`, `interconnect/speed.rs:212` | the joypad flag has no set point and the acknowledge does not consume it | A item 11 | die sheet 2: the flag sits on the 1 MHz divider clock | none | landed B2 525144d3 | S |
| IHS-7 | `cpu/execute.rs:213`, `interconnect/speed.rs:207` | the vector choice and the PC-low push against the acknowledge use the single-speed rules in double speed | P Oracle-only, A item 4 | die gating by inference | none | rom | M |
| IHS-8 | `interconnect/speed.rs:170` | a halted wake on a timer or serial flag in double speed is taken from L | P Oracle-only, A item 3 | one-sided | gambatte `dma/hdma_late_m0unhalt_ds_{1,2}` | rom | M |
| IHS-9 | `interconnect/speed.rs:171` | the first wake check after the clock gates takes a whole M-cycle on every model | A (citation); test comment says oracle only | gambatte `halt/late_m0i*_halt_m0stat_scx3_{2a,2b}` on `dmg08` | those rows | landed FD2: pinned, 2 rows (already cited) | S |
| IHS-10 | `interconnect/speed.rs:171`, `ppu/line_clock.rs:314` | CPU CGB E and the AGB share CPU CGB C's acknowledge and halt rules | P Still open, A item 6 | age `*-cgbE`; no AGB row | none for the AGB | hw | S |
| IHS-11 | `timer.rs:21` | `STOP_CARRY_REACH`: one carry reach per revision; the E value is the oracle's; the DMG family takes C's with no capture | P speed switch, A item 5 | age `spsw-tima-cgb{BC,E}`; gambatte `speedchange/*tima0*` | those; none on a DMG | hw | M |
| IHS-12 | `interconnect/speed/stop.rs:49` | an immediate leave moves the APU grid a dot but not the PPU | A item 12 (artefact) | Pan Docs KEY1: both run on the dot clock | none | landed B2 525144d3 | S |
| IHS-13 | `interconnect/speed/stop.rs:73`, `apu/mod.rs:79` | where inside the pause the speed changes: the split of the extra dots | P Oracle-only, A item 14 | totals pinned two-sided; the split is not observable | 15 rows move under either variant | rom | L |
| IHS-14 | `interconnect/speed/stop.rs:113` | the pause is cut by IE AND IF in the M-cycle whose tick sets it | P Oracle-only, A item 2 | age `caution/spsw-interrupts-cgb{BC,E}` pin it to the M-cycle | those two ROMs | landed FD2: pinned, 2 age rows (already cited) | S |
| IHS-15 | `interconnect/speed/stop.rs:129` | a pause cut short still changes speed | A item 13 | Pan Docs flowchart | none | rom | S |
| IHS-16 | `interconnect/speed/stop.rs:195` | serial keeps running on the divider tap during the pause | P Oracle-only, A item 8 | die sheet 6 | none | rom | M |
| IHS-17 | `interconnect/speed/stop.rs:19`, `cpu/execute.rs:523` | STOP outside an armed switch follows the Pan Docs flowchart; held-button branches not modelled | P Oracle-only, A items 9, 10 | Pan Docs flowchart | none | rom | M |
| IHS-18 | `cpu/execute.rs:129` | deep STOP wakes on IE AND IF at the step boundary and ignores the P1 lines | P Oracle-only; comment: no ROM pins it | Pan Docs "Using the STOP Instruction" | none | rom | M |
| IHS-19 | `interconnect/speed/stop.rs:35` | an armed STOP with an interrupt pending switches at once whatever IME is | P Oracle-only, A item 10 | the flowchart calls IME = 0 non-deterministic | none possible | never | S |
| IHS-20 | `interconnect/speed/stop.rs:197` | the serial flag from the STOP divider clear bypasses the set point every other source uses | unmarked | none | none | rom | S |

## STAT

Plan: [stat-irq.md](stat-irq.md). Audit: `~/rederive/records/stat-irq-debias.md`. "Thin" means
the plan's own constant census shows one or two runs on one side.

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| STAT-1 | `ppu/stat_engine.rs:143` | `take_lyc`: in double speed the LYC register compares every dot instead of on the 4-dot cadence | P Oracle-only, constant 9; A item 1 | die page 21 (the register's clock); the single-speed cadence | gambatte `m0enable/lycdisable_ff45_ds_{1,2}` (the second has no capture) | landed B3 bcb821cc | S |
| STAT-2 | `ppu/regs.rs:165`, `ppu/stat_write.rs:75` | LCD off freezes the LYC register to the FF41 flag's value, not its own | P Oracle-only; A item 2 | die: one flip-flop feeds both | no row separates them | landed B3 bcb821cc | S |
| STAT-3 | `ppu/render/pipeline.rs:432` | `wx166_irq_latch`: the CGB WX = 166 line raises mode 0 a dot after the bare line | P task 3 table; A item 3 | bracket 3 dots wide | gambatte `window/m2int_wxA6_m0irq*` on `cgb04c` | landed B3 bcb821cc | S |
| STAT-4 | `ppu/render/mode0.rs:160`, `ppu/stat_engine.rs:110` | DMG: the mode-0 level stays up while objects at X = 167 wait for their fetch | P task 3 table; A item 4 | die page 21 gate | gambatte `sprites/10spritesPrLine_10xposA7_m0irq_{1,2}` pin the flag only | landed B3 bcb821cc | S |
| STAT-5 | `ppu/render/mode0.rs:61` | CGB: the level stays up through those fetches | A item 4, required change | no CGB die; the cited rows fit both | none | rom | S |
| STAT-6 | `ppu/render/mode0.rs:126` | the window-line rise also holds in double speed | P task 3 table | the bare-line rule | none (clone `window/m2int_wxA5_m0irq_*`) | rom | S |
| STAT-11 | `ppu/line_clock.rs:307` | `later_revision`: CPU CGB E and the AGB take later dots in single speed; the AGB follows E everywhere | P Oracle-only, Models | age `*-cgbE`; wilbertpol `-C` rows run on an AGS | none below an M-cycle; none on an AGB | hw | S |
| STAT-12 | `ppu/stat_engine.rs:176` | DMG0, MGB, SGB and SGB2 follow the DMG rules, the FF41 write glitch included | P Oracle-only, Models | Pan Docs STAT bug | none | hw | S |
| STAT-13 | `ppu/stat_write.rs:49` | a DMG FF45 write is seen the next dot and taken on the next dot 2 mod 4 | P constant 10 (fits two dots) | die; DMG rows fit either | none possible on the DMG's fixed write phase | now | S |
| STAT-14 | `ppu/stat_engine.rs:203` | a double-speed CGB FF41 write lands after the vblank edge | P constant 6 (one row, one-sided) | thin | gambatte `miscmstatirq/lycstatwirq_trigger_ly00_10_50_ds_lcdoffset1_2` | rom | M |
| STAT-15 | `ppu/stat_engine.rs:184` | DMG runs the LYC register before the mode-0 rise on a shared dot, the CGB after | P constant 11 (one row each) | thin | gambatte `m0enable/lycdisable_ff45_3`, `m0enable/lycdisable_ff45_2` | rom | M |
| STAT-16 | `ppu/stat_engine.rs:66` | the mode-0 source falls at dot 2 of the next line (1 in double speed) | P constant 8 | thin | gambatte `late_enable*lcdoffset1_1` | rom | M |
| STAT-17 | `ppu/stat_engine.rs:222` | a DMG FF41 write has every source enabled for under one dot | P constant 15 | gbmicrotest `stat_write_glitch_*`; thin upper bound | those rows | now | S |
| STAT-18 | `ppu/line_clock.rs:37` | line 153's LYC match ends at dot 7 and 0 starts at dot 10; the double-speed flag end is "taken as 9" | `docs/hardware-state/line-start-timeline.md` "Not derived" | brackets 4 dots wide | gambatte `lycint152_lyc153flag_*` | rom | M |
| STAT-19 | `ppu/line_clock.rs:54` | `LCD_ON_MODE3_DOT` = 79, taken inside (76, 80] | unmarked ("is taken") | bracket 4 wide | gambatte `enable_display/nextstat_*`; gbmicrotest `lcdon_to_stat3_*` | rom | S |
| STAT-20 | `ppu/stat_engine.rs:103` | the DMG OAM pulse falls at dot 4 | P constants 2, 4 | die: a 4-dot pulse | none possible on a DMG's grid | now | S |
| STAT-21 | `ppu/stat_write.rs:66`, `ppu/line_clock.rs:151` | FF41 bit 2 is derived per dot, separately from the engine's 4-dot register | A item 2 (no row separates them) | die: one flip-flop feeds both | none | now | M |
| STAT-22 | `ppu/engine.rs:197` | the mode-0 source level `m0_src` drops on dot 4 of the next line | unmarked | none; possibly vestigial | gambatte `m2int_m0irq/*` | rom (FD: the drop is pinned by 161 rows, its dot by none) | S |
| STAT-23 | `ppu/render/mode0.rs:185` | `m0_unflip`: a late stall write lowers the mode-0 source after its rise | unmarked | die: the source is combinational | none | rom (FD: nothing moves) | M |

## Window

Plan: [ppu-window.md](ppu-window.md). Records: `~/rederive/records/ppu-window-audit.md` (A),
`~/rederive/records/ppu-window-debias.md` (DEB; its items D1 to D16 exist only on the branch).

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| WIN-1 | `ppu/render/window.rs:479`, `ppu/render/mode0.rs:181` | `window_flip_lead_cut`: the visible mode-0 flip leads the pipe end one dot less on a window line, two after a DMG clear past the first tile load | P, A, DEB D2, N | die sheet 21: no window input; gambatte `window/m2int_wxA5_m0irq_{1,2}` (4-dot bracket) | none discriminate | landed B4 524f0bf5 | L |
| WIN-2 | `ppu/render/window/machine.rs:53` | `window_call_off_due`: a CGB start before the first pixel is called off where the clear lands, a later one on the restart's third dot | P, A, DEB D6 | gambatte `window/late_disable_*` on `cgb04c`: 4-dot brackets | those rows | landed B4 524f0bf5 | S |
| WIN-3 | `ppu/render/window/machine.rs:130` | a single-speed CGB reads WX at the match for WX 0 to 7 and a dot later above | P, DEB D3 | gambatte `window/late_wx_*` accept either above 7; die sheet 27: one comparator | none above WX 7 | landed B4 524f0bf5 | S |
| WIN-4 | `ppu/render/window/machine.rs:145` | a CGB start tests LCDC.5 as it stood a dot before the change | A, DEB D13 | gambatte `window/late_reenable_*`; `cgb-acid2` | those rows; the object-fetch case has none | landed B4 524f0bf5 | S |
| WIN-5 | `ppu/render/window/machine.rs:192` | a CGB WX = 0 start reads LCDC.5 a dot old | unmarked (a leftover of the arm D13 removes) | none | none | rom (FD2: nothing moves; marked oracle only with the settling ROM) | S |
| WIN-6 | `ppu/render/window/machine.rs:220` | a WX = 0 window aligns objects on window pixel 7's grid under any fine scroll | P, DEB D4 | Pan Docs "OBJ penalty algorithm", prose | none at SCX 1 to 7 | landed B4 524f0bf5 | M |
| WIN-7 | `ppu/render/window/machine.rs:215` | the restart empties the pipe while the position counter runs on, so a prefill object is fetched during the restart | P, DEB D8 (undecided) | none | none | rom | M |
| WIN-8 | `ppu/render/window.rs:232` | a CGB FF4A read returns the old WY until the write reaches the compare | P, A, DEB D1 (undecided) | die sheet 27 (DMG) | none | rom | S |
| WIN-9 | `ppu/render/window/machine.rs:351` | after a mid-line window end the next BG column carries a lag of 1 (DMG) or 0 (CGB) | P fix session, A, DEB D5 | die sheet 26 gives the form; the lag is oracle probes | none | rom | M |
| WIN-10 | `ppu/render/window.rs:380` | a CGB start whose clear lands on its first dot starts and ends at once | A, N follow-up (a) | gambatte `window/late_disable_early_scx03_wx0f_1` | that row | landed FD dbc2a135: pinned by 5 rows | S |
| WIN-11 | `ppu/render/window.rs:395` | a CGB request is cleared at the last pixel position | A, N (a) | gambatte `window/m2int_wxA6_*` on `cgb04c` | those rows | landed FD dbc2a135: pinned by 30 rows | S |
| WIN-12 | `ppu/render/window/machine.rs:298` | the last WX a start takes is 165 on the DMG, 166 on the CGB | A, N (a) | gambatte `on_screen/wxA5_*`, `on_screen/wxA6_*` | those rows | landed FD2: CGB 166 re-sourced (9 rows); the DMG arm moves nothing: rom | S |
| WIN-13 | `ppu/render/window.rs:316` | outside the pixel transfer a held request sets the window latch as soon as LCDC.5 allows | A, N (a) | gambatte `on_screen/wxA6_late_we_reenable_*` | those rows | landed FD2: re-sourced, 9 rows | S |
| WIN-14 | `ppu/render/window/machine.rs:323` | a match that starts no window on a tile's last pixel holds the next tile load, for WX above 7 only | P, DEB D7 | mealybug DMG photo; no capture at WX 7 or below | none | landed B4 524f0bf5 | M |
| WIN-15 | `ppu/render/window.rs:355` | `window_trigger_step`: on the DMG a held match consumes the dot before the object trigger, so an object at WX + 1 is never fetched | P task 2 (netlist against the oracle), DEB D14 | die sheet 27 says otherwise | gambatte `window/late_disable_spx10_wx0f_{1,2}` accept either | rom | L |
| WIN-16 | `ppu/render/window/machine.rs:13` | a DMG LCDC.5 set inside a carried line's first fetch costs no mode-3 time (the netlist says 4 dots) | P task 2, DEB D15 | netlist only | none | rom | M |
| WIN-17 | `ppu/render/window/machine.rs:84` | the plan says the row counter counts "as the oracle" outside mode 3; the branch's probes show the code counts as the netlist | P task 2, DEB D10, D16 | the claim is stale, not the code | gambatte `on_screen/wxA6_late_we_reenable_3` | now | S |
| WIN-19 | `ppu/render/window.rs:52` | `FIRST_SAMPLE_DOT` = 5 | A, DEB D9 | bracketed both sides (4 fails age and mealybug rows, 6 fails 60 gambatte rows) | those rows | landed FD2: re-sourced, two-sided (4: 11 rows, 6: 88) | S |
| WIN-20 | `ppu/render/window/machine.rs:145` | a DMG LCDC.5 set inside the start's own dot starts the window a dot late | P | one mealybug DMG photo; the other DMG revision's photo differs | mealybug `m3_lcdc_win_en_change_multiple_wx` | landed FD2: re-sourced, 2 rows (mealybug DMG photograph, `late_reenable_scx5_2` [dmg08]) | S |
| WIN-21 | `ppu/render/window/machine.rs:228` | a start drops 8 - H pixels and sets the object grid from H | A | mealybug `m3_window_timing` | those rows | landed FD2: re-sourced, drop 55 rows, grid 11 | S |
| WIN-22 | `ppu/render/window.rs:308` | the VBlank row-counter clear reaches past line 0's start | P | one DMG row | gambatte `on_screen/wxA6_wy00` (DMG only) | rom | S |
| WIN-23 | `ppu/render_tests/window.rs:99` | eight kept unit tests cite no row; `win_en_disable_mid_line_finishes_window_tile_then_bg_resumes` asserts the oracle's BG column untagged | A, N (a) | n/a | cite a row or tag each | now | S |
| WIN-24 | `ppu/render/window/machine.rs:304` | LCD off resets every window element; LCDC.0 does not gate the window machine | P, DEB D11, D12 | age `stat-mode-window-*` pin LCDC.0; die sheet 27 for LCD off | none for CGB-mode LCDC.0 | rom | S |

## Pipeline

Plan: [ppu-pipeline.md](ppu-pipeline.md) (P; "DB n" is item n of its
de-bias section). No unmerged branch. PIPE-19 and PIPE-20 are the largest
unmarked finding of the scan.

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| PIPE-1 | `ppu/render/sprite.rs:121` | an object's tile, attributes and Y are copied at the scan; the fetch never reads OAM | P DB 7 (undecided) | Pan Docs "Object Fetch Canceling" | none | rom | M |
| PIPE-2 | `ppu/render/pipeline/objects.rs:118` | MGB, SGB and DMG0 take the DMG's LCDC arms | P DB 3 to 5, R | Pan Docs (one PPU); MGB and SGB board schematics in the evidence cache, unread | none on those models | hw | S |
| PIPE-3 | `ppu/render/pipeline/objects.rs:136` | an LCDC.1 clear cancels whichever object of the group is fetching and drops the rest | P DB 5, 6 | netlist gate; "stays fetched" has 3 rows; `sprites/late_disable_group_image_{1..9}` have no reference picture | gambatte `sprites/sprite_late_disable_spx1A_1` | rom | M |
| PIPE-4 | `ppu/render/pipeline/objects.rs:53` | object plane reads 3 and 1 dots before the fetch end (DMG), 4 and 2 (CGB), at both CGB speeds | P Open cells | mealybug photos at single speed | none in double speed | rom | M |
| PIPE-5 | `ppu/line_clock.rs:218` | `lcdc_pipe_lag`: CGB LCDC.0, LCDC.1 and LCDC.2 use the single-speed instant in double speed | P DB 2 | `_ds` rows pin bits 3 and 4 only | none | rom | M |
| PIPE-6 | `ppu/render/pipeline.rs:455` | `cgb_pipeline_write_debt`: 8 half-dots in double speed, 12 or 10 for palettes, 14 for SCY and SCX | P clean-room record (totals equal the port's) | 15 gambatte `scx_during_m3/*_ds_*` rows fail at 6; mealybug and age for palettes | those rows | landed FD dbc2a135: re-sourced, two-sided | M |
| PIPE-8 | `ppu/access.rs:155`, `interconnect/hdma.rs:703` | the HBlank-DMA level follows the pipe end, not the interrupt rise, on lines objects lengthen | P DB 8, R; VRAM DMA plan §6 | Pan Docs "during each HBlank"; every `dma/hdma_start` row has both instants equal | none | rom | M |
| PIPE-9 | `ppu/render/pipeline.rs:411` | the CGB palette unlock is at the 160th pixel's dot | P DB 8 | Pan Docs | none on an X = 167 line | rom | M |
| PIPE-10 | `ppu/render/mode0.rs:182` | flip and interrupt lead = 2, plus 1 once any object is fetched, minus 1 in double speed | N follow-up (b); `docs/hardware-state/ppu-timing.md` | mooneye `intr_2_mode0_timing_sprites`; gbmicrotest `hblank_int_scx*`; the docs say photographs and interrupt grids disagree by a dot on object lines. Verified: identical to the `rederive-oracle` tag | those rows pin values at M-cycle resolution | landed FD2: the object term removed on sheet 21 (base and double-speed terms re-sourced by FD); the 66 oracle cases exempt exactly (`OBJECT_RISE_EXEMPT`) | L |
| PIPE-12 | `ppu/render/pipeline.rs:318` | DMG: on the line's first tile, plane reads take SCY from three advances back | P fix table | netlist step pattern; fuzz ROMs (oracle differences, not hardware) | none | rom | M |
| PIPE-13 | `ppu/render/pipeline.rs:313` | the first tile's map column and a fetch during a missed hunt use H = 0 | P fix table | netlist adder; oracle runs | none | rom | M |
| PIPE-14 | `ppu/render/pipeline.rs:30` | the DMG SCX-column, H, SCY and miss-discard cells are fitted to gambatte `_dmg08.png` pictures | P Evidence classes | those pictures are drawn by the suite author's emulator; the hex rows are real captures | none (DMG photographs of mealybug `m3_scx_high_5_bits`) | user | M |
| PIPE-15 | `ppu/render/sprite.rs:195` | an object at X = 0 is matched before the discard with a wait constant of 5 | P Open cells | mooneye X = 0 cases at SCX 0 on a 4-dot grid | none at SCX above 0 | rom | M |
| PIPE-16 | `ppu/render/sprite.rs:104` | the CGB scan's height compare; in double speed a grow's cut-off is taken equal to a shrink's | code comment ("no capture") | gambatte `sprites/late_sizechange*` on a 4-dot grid | none | rom | S |
| PIPE-17 | `ppu/render/sprite.rs:270` | OBP0, OBP1 and an LCDC.1 set also take the DMG pixel-0 latch | P DB 10 | netlist reasoning | none | rom | S |
| PIPE-18 | `ppu/engine.rs:105`, `ppu/regs/stage.rs:31` | LCD-off arms of the write staging | `docs/hardware-state/line-start-timeline.md` | none | possibly unreachable | landed FD dbc2a135: the double-speed SCX arm deleted; the LCDC.4 arm is MISC-7 | S |
| PIPE-19 | `ppu/regs/stage.rs:16` | `stage_write_dots`: per-register stage offsets, with SCY at 2 plus the dot's parity in single speed | unmarked; the comments say which rows a value "fixes" or "holds" | gambatte `scx_during_m3/*`, `scy/*`; mealybug `m3_scy_change` | those rows | now (FD: two dead arms deleted, the rest re-sourced; the single-table rewrite is open) | L |
| PIPE-20 | `ppu/regs/stage.rs:114` | DMG debts: SCY 8, WX 12, SCX 6 under four guards, palettes from the blend lag | unmarked ("calibrated one fetch-step ahead of CGB") | mealybug `m3_scx_*`, `m3_wx_{4,5,6}_change`; the pictures behind the SCX guards are emulator-drawn | those rows | now (FD: every debt re-sourced two-sided; the single-table rewrite is open) | L |
| PIPE-21 | `ppu/access_lock.rs:22` | lock dots picked inside M-cycle-wide brackets (OAM read at dot 0, VRAM at 80 and 84, LCD-on at 78) | the docs say "is taken" | gambatte `oam_access/*`, `vram_m3/*` | none below an M-cycle on a DMG | rom | S |
| PIPE-24 | `ppu/mod.rs:182` | the STAT engine and CPU reads keep the architectural registers; the pixel pipe gets a staged view about 2 dots earlier | unmarked ("every mooneye anchor was calibrated there") | gbctr "Memory access timing" | mooneye `intr_2_mode0_timing*` | now | L |
| PIPE-25 | `ppu/engine.rs:221`, `ppu/mod.rs:133` | the scan runs for dots below 84 and the pipe starts there; the LCD-on line's mode 3 starts at 78 | unmarked | the visible instants are row-cited, these anchors are not | mooneye `lcdon_timing-GS`; gbmicrotest `lcdon_to_stat3_*` | now | M |

## VRAM DMA

Plan: [vram-dma.md](vram-dma.md). Audit: `~/rederive/records/vram-dma-debias.md` (PASS). Every
gambatte `dma` row is a `cgb04c` capture. Pan Docs says the state after a
destination overflow "still needs to be investigated".

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| VDMA-1 | `interconnect/hdma.rs:641` | sources in `8000-9FFF` and `E000-FFFF` copy `$FF` | P §3, R, A item 1 | byte 7 is `$FF` for HRAM; nothing pins bytes 0 and 1 | gambatte `dma/dma_hiram_read_result` | landed B1 6a40e1e8 | S |
| VDMA-2 | `interconnect/hdma.rs:657` | after a destination carry FF55 reads `$FF` for a general-purpose transfer with the LCD off | P §2, A item 2 | none | none | landed B1 6a40e1e8 | S |
| VDMA-3 | `interconnect/hdma.rs:134` | FF55 reads stopped from the first stolen M-cycle of a transfer that will carry | P task 4 | none: the CPU cannot read it then | none | landed B1 6a40e1e8 | S |
| VDMA-4 | `interconnect/hdma.rs:675` | a cancel loads the written low 7 bits | P §2, A item 3 | a zero write is pinned by SameSuite `dma/hdma_lcd_off`, `dma/hdma_mode0` | none for non-zero | rom | S |
| VDMA-5 | `interconnect/hdma.rs:548` | a bit-7 rewrite of an active transfer inside HBlank requests nothing | P §2, A item 3 | one-sided | gambatte `dma/hdma_late_length_{1,2}` | rom | S |
| VDMA-6 | `interconnect/hdma.rs:206` | the LCD-off write serves one block whatever the latch held, then freezes the active state | P §5, §7, R, A item 4 | the first block is pinned; the extra block and the freeze are not | gambatte `dma/hdma_disable_display_*` | landed B1 6a40e1e8 | S |
| VDMA-7 | `interconnect/hdma.rs:716` | LCD back on: the arming survives and the first block comes at the LCD-on line's HBlank | R, P §7, A item 4 | rows read before the LCD returns | none | rom | S |
| VDMA-8 | `interconnect/hdma.rs:259` | STOP's operand tick out of double speed skips the level on the next line's dot 0 | P task 4 ("a positional exception, not a mechanism") | none | none | landed B1 6a40e1e8 | S |
| VDMA-9 | `interconnect/hdma.rs:289`, `interconnect/bus.rs:164` | `unheld_halt`: the tick after the prefetch of a HALT that does not hold requests nothing | P §3, §7, A item 6 | gambatte `dma/hdma_late_if_and_ie_halt_{1,2}` end before it | none | landed B1 6a40e1e8 | S |
| VDMA-10 | `interconnect/hdma.rs:146` | which of a prefetch-latched block's nine M-cycles is not a copy | P §3, A item 7 | total pinned; order moves 3 rows | gambatte `dma/hdma_transition_*halt_late_unhalt_scx1_1` | rom | M |
| VDMA-11 | `interconnect/hdma.rs:395` | entering double speed with the request in STOP's operand cycle: all 16 bytes copy inside the pause | P §4, A item 8 | rows read FF55 and byte 0 only | none for bytes 1 to 15 | rom | S |
| VDMA-12 | `interconnect/hdma.rs:588` | a pause carrying a kept block runs its 17 M-cycles even if an interrupt would end it | P task 4, A item 8 | none | none | rom | S |
| VDMA-13 | `interconnect/hdma.rs:368` | a STOP without a switch keeps nothing; the request waits for the wake | P §4 | none | none | rom | S |
| VDMA-14 | `interconnect/hdma.rs:370` | the speed-switch directions are asymmetric: entering costs no time, leaving 36 dots | P §4 ("no evidence in reach explains the asymmetry") | both outcomes pinned; the mechanism is missing | gambatte `dma/hdma_late_m3speedchange_*` | now | L |
| VDMA-15 | `interconnect/hdma.rs:716` | the level rises at the pixel-pipe end on object and window lines | P §6, A item 9 | no VRAM-DMA row has objects | none | rom | M |
| VDMA-16 | `interconnect/hdma.rs:120` | the `dispatching` guard defers a block during the PC push | A item 10 (unreachable: the mutation moves 0 rows) | the position itself is pinned by 8 rows | gambatte `irq_precedence/hdma_vs_m0_scx*` | rom (FD: nothing moves) | S |
| VDMA-17 | `interconnect/hdma.rs:553` | a rise during a block's trailing M-cycle requests | P analysis §2 | copy cycles pinned; the trailing cycle is not | none | rom | M |
| VDMA-18 | `interconnect/hdma.rs:584` | the source wraps `FFFF` to `0000`; the destination bank is the one current at the write | P §1 | one-sided | gambatte `dma/dma_src_wrap` | landed FD2: the wrap re-sourced (`dma_src_wrap`); the bank half not mutated | S |
| VDMA-19 | `interconnect/hdma.rs:1` | one behaviour for CPU CGB C, CPU CGB E and the AGB | P Open after task 2 | rows are `cgb04c` only | none | hw | M |
| VDMA-20 | `interconnect/hdma.rs:351` | STOP's operand tick out of double speed is taken two dots after the fetch's | unmarked; follows this emulator's structure | pinned two-sided | gambatte `dma/hdma_late_m3speedchange_*_ds_{1,2}` | now | M |

The leftovers of that removal (the empty `vram_dma_halt_not_taken`, its call
and three stale mentions) were deleted by B2.

## OAM DMA

Plan: [oam-dma.md](oam-dma.md) (its de-bias pass is merged). ODMA-4 to
ODMA-6 are pinned two-sided on `dmg08` and `cgb04c`; they are listed
because the code says "measured, not derived".

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| ODMA-1 | `interconnect/oam_dma.rs:175` | an FF46 rewrite reads the old page's byte in the rewrite cycle; the new page applies from the next | P Oracle-only, de-bias 1 | nothing CPU-visible | gambatte `oamdma/oamdma_src8000_srcchange0000_*` bracket only the next cycle | never | S |
| ODMA-2 | `interconnect/oam_dma.rs:371` | a halt wake runs the observing M-cycle as a transfer cycle and stores its byte at once | P de-bias 4 | none ("the specification allows either") | none | rom | M |
| ODMA-3 | `interconnect/oam_dma.rs:243` | the CGB WRAM redirect starts at W+2 and ends at W+161 | R, P de-bias 8 | none | none (the gambatte `oamdma` push and pop generators are the template) | rom | M |
| ODMA-4 | `interconnect/oam_dma.rs:324` | the redirected WRAM bank follows FF46 bit 4 | unmarked; P item 6 ("two mechanisms fit") | 32 rows two-sided | gambatte `oamdma/*busypush*`, `oamdma/*busypop*` | landed FD2: re-sourced, 50 rows | S |
| ODMA-5 | `interconnect/oam_dma.rs:269` | a CGB VRAM-bus conflict stores `$00` | unmarked; P item 4 ("not derivable from the schematics here") | 12 rows two-sided | those rows | landed FD2: re-sourced, 6 rows | S |
| ODMA-6 | `interconnect/oam_dma.rs:301` | the write outcome per source bus | unmarked; P item 4 | two-sided | the `busypush` matrix | landed FD2: re-sourced, 105 rows | S |
| ODMA-7 | `interconnect/oam_dma.rs:41` | conflict rules are the DMG's on four more models and the CGB's on two more | R, P de-bias 13 | mooneye `oam_dma/sources-GS` pins decode only | none on the other models | hw | S |
| ODMA-8 | `interconnect/oam_dma.rs:56`, `interconnect/memory.rs:120` | extra OAM RAM exists only on CPU CGB C | R, P Oracle-only | a `cgb04c` dump; Pan Docs by revision | none on an AGB or a CPU CGB E | hw | S |
| ODMA-9 | `interconnect/oam_dma.rs:350` | three hardware dumps the code does not reproduce | P "Hardware dumps the oracle does not reproduce", de-bias 9 to 11 | the hardware `.dump` files: evidence against the code | gambatte `oamdma/*_oamdumper*` | now | L |
| ODMA-10 | `ppu/render/sprite.rs:134` | the frozen-transfer glitch sprite, on the MGB only | code comment | one hardware-verified ROM, MGB only | mooneye `madness/mgb_oam_dma_halt_sprites` | hw | M |

## Small items

Plan: [small-items.md](small-items.md) (its de-bias pass is merged; "D n"
is its item n).

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| SMALL-1 | `serial.rs:273` | an FF02 write while the toggle is high shifts SB one bit, uncounted | P D1 "Still oracle only" | die trace of the serial link | none read SB afterwards | rom | S |
| SMALL-2 | `serial.rs:274` | an external-to-internal clock switch in the toggle's high half takes no counted edge | P D1 "Left open" | none | none | rom | M |
| SMALL-3 | `serial.rs:162` | a CGB in DMG mode ignores SC bit 1 | P D2 | Pan Docs "Internal Clock" | none | rom | S |
| SMALL-4 | `serial.rs:156` | the fast tap in double speed | P D3 | Pan Docs table; `_ds` rows pin the slow tap | none | rom | S |
| SMALL-5 | `serial.rs:380` | SC masks, an SB write mid-transfer, an external clock with no partner | P D4 | die trace and Pan Docs | gambatte `serial/start_wait_read_if_*` | now | S |
| SMALL-6 | `cpu/execute.rs:755` | CALL, RST and LD SP,HL drive SP on the address bus in their internal cycle (the OAM-bug write pattern) | P D5; mutation moves 0 rows | gbctr address-bus rows; Pan Docs names the call family | none (blargg `oam_bug` does not run them) | rom | M |
| SMALL-7 | `ppu/blocking.rs:118` | the read-during-increase rewrite only on rows 4 to 18 | R, P D6; unobserved | Pan Docs bounds | none | rom | M |
| SMALL-8 | `ppu/blocking.rs:88` | the DMG line-start write glitch's first-word operands; applied to every DMG-family model | P D7 | age `oam-write-dmgC` pins that it exists | that row | rom | M |
| SMALL-9 | `interconnect/memory.rs:84` | no OAM bug while an OAM DMA takes the access | R, P D8; unobserved | die trace | none | rom | M |
| SMALL-10 | `interconnect/memory.rs:118` | FEA0-FEFF reads on the AGB and CPU CGB E | P D9 (adopted from Pan Docs; 16 exemptions) | Pan Docs by revision | none on those models | hw | S |
| SMALL-11 | `interconnect/memory.rs:284` | RP bit 4 reads 0 on CPU CGB E | R, P D10 | one `cgb04c` capture; Pan Docs has no revision split | none | hw | S |
| SMALL-12 | `cartridge.rs:349` | MBC1M when the image is 1 MiB and two of four slot headers hold the logo | P item 9, D11 | none: the wiring is not in the image | mooneye `emulator-only/mbc1/multicart_rom_8Mb` | now | S |
| SMALL-13 | `cartridge.rs:368` | MBC30 when the ROM exceeds 2 MiB or the RAM 32 KiB | unmarked | Pan Docs MBC3 | `mbc3-tester` | hw | S |

## Boot and power-on data

Plan: [boot-and-power-on-data.md](boot-and-power-on-data.md) (its de-bias
pass is merged). `tests/bootrom.rs` compares LCD position and DIV against
the dumped boot ROMs for the colour models only.

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| BOOT-1 | `ram_init.rs:182` | AGB WRAM bit statistics | P S4, de-bias 14 | one capture, published only as an array in another emulator's source | none: no `[Agb]` golden line reads it | hw | S |
| BOOT-2 | `ram_init.rs:189` | CGB OBJ palette RAM statistics, reused on CPU CGB E and the AGB | P S4, de-bias 15 | one array from another emulator's source; a second capture confirms one byte | three gambatte `scx_during_m3/*spx2*` rows whose references are emulator frames | hw | M |
| BOOT-3 | `ram_init.rs:178` | the statistic constants are rounded, not the captures' exact ratios | A ("task 1"; kept because the golden pins them) | three capture files | `golden_fingerprint` | user | M |
| BOOT-4 | `model.rs:276` | `lcd_phase_dots` on the DMG0: the midpoint of the window the rows allow | P S2, de-bias 6 ("artefact: the window's midpoint") | the dumped DMG0 boot ROM, run by `tests/bootrom.rs` but not compared on LCD or DIV | mooneye `boot_hwio-dmg0` (window only) | landed FD2: changed to the DMG0 dump's 66212 (inside the window); oracle cases exempt (`boot_handoff.rs`) | M |
| BOOT-5 | `model.rs:278` | SGB and SGB2 reuse the DMG hand-off position | P S2, de-bias 4 ("artefact") | the dumped SGB boot ROMs | none | landed FD2: changed to the SGB dumps' line 153 dot 136 + send phase | M |
| BOOT-6 | `interconnect/boot.rs:113` | the SGB boot DIV as a function of the header | P S3, de-bias 5 | the boot ROM's send loop; two headers pinned | mooneye `boot_div-S`, `boot_div2-S` | landed FD2: changed to the send phase mod 8 M-cycles (the boot ROM's LY poll), both rows unchanged | S |
| BOOT-7 | `interconnect/boot/palettes.rs:261` | a Nintendo-licensee DMG cart's header-dependent hand-off on the colour models | P S2, de-bias 12 | the colour boot ROM's instruction counts | `tests/bootrom.rs` | landed FD2: re-sourced, pinned by the colour dumps over every palette path | S |
| BOOT-8 | `interconnect/boot.rs:199` | the DMG logo's tile-map rows are left out of post-boot VRAM | R, P de-bias 17; the code comment says why | a hardware VRAM dump contradicts the code; the 14 gambatte `scx_during_m3/old/*` rows that require the clear map are judged against emulator-drawn pictures | writing the map moves those rows and 3858 golden lines | user | L |
| BOOT-9 | `lib.rs:243`, `model.rs:172` | CGB-cart CPU registers, the CGB-cart I/O page on E and the AGB, DMG0's DMA and OBP values, IE bits 1 to 7 | P evidence table, de-bias 7 to 10 | Pan Docs tables; the dumped boot ROMs | none | landed FD2: CGB-cart registers and I/O pinned by the colour dumps; DMA and IE re-sourced to Pan Docs (no dump writes them); OBP oracle only (uninitialised) | S |
| BOOT-10 | `model.rs:222` | `AGB_INC_B_DOTS`: the AGB hands a CGB cart over 4 dots after CPU CGB C; E equals C | P S2, de-bias 1, 3 | Pan Docs footnote; the AGS notes pin the DMG-cart value | mooneye `misc/boot_div-A` (DIV only) | hw | S |
| BOOT-11 | `model.rs:104` | `WAVE_RAM_DMG`, and the DMG duty advance reused for four more models | P S4, de-bias 11 | a published unit pattern; the constant is overwritten on every path | gambatte `sound/ch1_init_pos_*` (DMG and CGB only) | hw | S |

## SGB HLE

Plan: [sgb-hle.md](sgb-hle.md) (its de-bias pass is merged). No census row
runs any SGB command but MLT_REQ, and no row compares an SGB picture.

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| SGB-1 | `joypad.rs:67` | the receiver takes one level per pulse, only when the lines leave Space | P Evidence, de-bias rows 1 to 3 | Pan Docs packet format | SameSuite `sgb/command_mlt_req*` (a mutation moves 0 rows) | rom | M |
| SGB-2 | `joypad.rs:148` | a 1 in the stop slot discards the packet | P, R | Pan Docs, weakly | none | rom | S |
| SGB-3 | `joypad.rs:179` | a length field of 0 counts as one packet | P | Pan Docs says 1 to 7 | none | rom | S |
| SGB-4 | `joypad.rs:172` | any header matching the `$F1` mask is a single packet | P, R | the boot ROM sends six such headers | `tests/sgb_bootrom.rs` | rom | S |
| SGB-5 | `ppu/sgb/hle.rs:223`, `ppu/sgb/hle/attributes.rs:26` | reserved-bit masks of nine command fields | P constants table | Pan Docs gives ranges only; the masks live in the SNES program | none | rom | S |
| SGB-6 | `ppu/sgb/hle/attributes.rs:96` | ATTR_CHR stops at the grid edge and at the end of the received bytes | P | Pan Docs says it wraps: evidence against the oracle | none | now | M |
| SGB-7 | `ppu/sgb/hle/palettes.rs:36` | PAL_SET takes colour 0 of all four palettes from palette 0's ID | P | Pan Docs is silent | none | rom | S |
| SGB-8 | `joypad.rs:196` | a pending multi-packet command survives a malformed packet (already against the oracle) | P de-bias "The change", R | fullsnes: one buffer and one flag | [sgb-hle/pending-cut.asm](sgb-hle/pending-cut.asm) on an SGB | hw | S |
| SGB-9 | `joypad.rs:236` | mode 2 entry from two players and the exit from mode 2 | P Player select | four-player entry is pinned | SameSuite `sgb/command_mlt_req` | rom | M |
| SGB-10 | `ppu/sgb.rs:161`, `ppu/sgb/hle.rs:243` | line-granular colouring; mask sampled at VBlank; ICON_EN bit 2 and OBJ_TRN do nothing | P Composite, de-bias | Pan Docs says ICON_EN bit 2 suppresses packets: evidence against the oracle | none | now | M |
| SGB-11 | `ppu/sgb.rs:39` | `TRN_CAPTURE_DELAY`: the capture window is one frame, one capture per transfer command | P Capture | Pan Docs VRAM transfer | none | rom | M |
| SGB-12 | `ppu/sgb/hle/composite.rs:41` | border map: tiles from `$100` draw nothing, palette bits, priority ignored | P Evidence gap | Pan Docs border command; fullsnes BG format | none ([sgb-hle/capture-rom-border.md](sgb-hle/capture-rom-border.md)) | rom | M |
| SGB-13 | `ppu/sgb/fade.rs:1` | a cross-fade starts on every capture that lands; `FADE_LEN` 24 frames | P Composite | Pan Docs mentions a fade | none | never | S |
| SGB-14 | `ppu/sgb/hle.rs:49` | host-side caps and the power-on palettes | P Implementation choices | fullsnes for the row buffers | none | never | S |
| SGB-15 | `ppu/sgb/hle/palettes.rs:58` | the title-palette seam indexes by the title's byte sum | unmarked (the plan calls it unreachable) | none | none | never | S |

SGB-13 is presentational and SGB-14 host-side: no hardware observable
exists for either. SGB-15 is dead in production.

## SNES audio

Plan: [snes-audio.md](snes-audio.md) ("O n" and "I n" are its de-bias item
labels). Code: `crates/slopgb-snes-apu/src/` (S) and
`crates/slopgb-spc700-plugin/src/lib.rs`. Documents: anomie's S-DSP notes
and fullsnes in `~/.cache/slopgb-evidence/`. Nothing in the tree can check
a change here: there is no hardware vector set for the S-DSP.

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| SNES-1 | `crates/slopgb-snes-apu/src/dsp/mod.rs:167` | a register write reaches the very next sample for every voice; one sample per 32 cycles after the whole instruction | P O1a, O1b, O10e | both documents place each register at its own cycle: against the oracle | none | hw | L |
| SNES-2 | `crates/slopgb-snes-apu/src/dsp/mod.rs:203` | KON and KOFF act every sample | P O2a, O2b | both documents: a 16 kHz poll; its phase is random at power-on | none | hw | M |
| SNES-3 | `crates/slopgb-snes-apu/src/dsp/voice.rs:39` | the envelope runs during the five empty key-on samples | P O2c | both documents: frozen until the fifth | none | documents a0acdcce: frozen to k+5 | S |
| SNES-4 | `crates/slopgb-snes-apu/src/dsp/voice.rs:172` | a whole 9-byte block is decoded when its first sample becomes the newest tap | P O3 | anomie: groups of four on demand | none | hw | L |
| SNES-5 | `crates/slopgb-snes-apu/src/dsp/voice.rs:204` | an end block without the loop bit stops the voice's decoding | P O10a, O10b | both documents: decoding never stops | none | documents a0acdcce: End+Mute loops and decodes on | M |
| SNES-6 | `crates/slopgb-snes-apu/src/dsp/voice.rs:75` | the loop word is read at key-on only; ENDX set after the crossing sample | P O10c, O10d | anomie: loaded when the voice loops | none | hw | M |
| SNES-7 | `crates/slopgb-snes-apu/src/dsp/mod.rs:159` | FLG bit 7 releases every voice once per write, not as a level | P O11a, O11c | the documents disagree with each other | none | hw | S |
| SNES-8 | `crates/slopgb-snes-apu/src/dsp/mod.rs:307` | FLG bit 7 also mutes the output | P O11b ("artefact (both documents)") | both documents: mute is bit 6 only | none | documents a0acdcce | S |
| SNES-9 | `crates/slopgb-snes-apu/src/dsp/mod.rs:242` | the main sum is unclamped; the echo sum clamps once; the echo store keeps bit 0 | P O8a to O8c | both documents: clamp per add, mask bit 0 | none | documents for O8a and O8c a0acdcce; O8b stays: fullsnes gives the echo sum no overflow handling | S |
| SNES-10 | `crates/slopgb-snes-apu/src/dsp/mod.rs:284` | FIR as one 8-term sum of 16-bit words | P O4b | both documents: 15-bit words, per-term shift, seven terms wrap | none | documents a0acdcce; the final `& ~1` stays off: anomie only | S |
| SNES-11 | `crates/slopgb-snes-apu/src/dsp/voice.rs:241` | interpolation in fullsnes's form | P O4a | fullsnes fits 126 of 126 oracle probes, anomie misses 14: the documents disagree | none | hw | S |
| SNES-12 | `crates/slopgb-snes-apu/src/dsp/voice.rs:292` | GAIN modes never move the envelope phase | P O6a ("artefact (both documents)") | both documents: the phase moves | none | documents a0acdcce: the move conditions stay (SNES-13) | S |
| SNES-13 | `crates/slopgb-snes-apu/src/dsp/voice.rs:293` | the decay-to-sustain compare and the bent-increase test | P O6b, O6c | the documents disagree with each other | none | hw | S |
| SNES-14 | `crates/slopgb-snes-apu/src/dsp/mod.rs:225` | the pitch-modulation step cap | P O7b | the documents disagree | none | hw | S |
| SNES-15 | `crates/slopgb-snes-apu/src/dsp/mod.rs:112` | power-on register state; a never-keyed voice reads no block | P O9a to O9c | chip-dependent per both documents | none | hw | S |
| SNES-16 | `crates/slopgb-snes-apu/src/spc700/mod.rs:203` | SPC700 reset values of A, X, Y, SP and PSW | P S1, Open | undocumented | none | hw | S |
| SNES-17 | `crates/slopgb-snes-apu/src/spc700/mod.rs:216` | whole-instruction execution: a port is sampled at the instruction's start and written at its end | P I2 ("artefact") | the single-step vectors' bus logs give the cycle per opcode: evidence in reach | `~/.cache/slopgb-evidence/spc700-singlestep/` | now | L |
| SNES-18 | `crates/slopgb-snes-apu/src/spc700/timers.rs:13` | timers advance per instruction; prescalers start at 0 | unmarked (`docs/hardware-state/spc700.md` says unverified) | anomie: the phase is random per power-on | none | user | M |

Also unmarked and unprobed: a DSP reset zeroes the registers (anomie says
they are kept); KON is applied before KOFF in one sample (both documents
say the reverse); a volume of -128 does not overflow in the master, echo
and FIR multiplies (fullsnes says it does). They belong to the session
that takes SNES-1.

## Outside the plans

Files no plan names, read for unmarked rules. Rows that turned out to be
duplicates of plan rows were merged there (PIPE-6, PIPE-16, PIPE-19,
PIPE-20, PIPE-24, PIPE-25, STAT-11, STAT-18, STAT-22, IHS-11, IHS-18,
BOOT-3, BOOT-4, BOOT-11, SMALL-3).

| ID | Where | Rule | Recorded | Evidence | Could pin it | Closes | D |
|---|---|---|---|---|---|---|---|
| MISC-7 | `ppu/engine.rs:101` | a CGB LCDC.4 flip arms the tile-data glitch only on a clear, in double speed, or with the LCD on | unmarked for the LCD-off arm | mealybug `m3_lcdc_tile_sel_change*` | those rows; age `m3-bg-lcdc` | rom (FD: nothing moves) | S |
| MISC-13 | `interconnect.rs:60` | `EXT_BUS_HOLD_DOTS` = 4: an undriven cartridge-bus read holds the last byte one M-cycle, then `$FF` | unmarked ("a step approximation" of an analog drain); three OAM DMA exemptions follow from it | gbctr §3.1; one measurement cited | mooneye `emulator-only/mbc2/ram` | rom | M |
| MISC-17 | `cartridge/tama5.rs:134` | TAMA5 commands beyond the documented ranges | unmarked ("the game's driver pins the rest") | one game's own code | `tests/tama5_game.rs` | now | S |
| MISC-18 | `cartridge/mmm01.rs:10` | three MMM01 choices Pan Docs leaves open | marked "Unverified" in the file | none | none | rom | S |
| MISC-19 | `cartridge/rtc.rs:15` | MBC3 RTC latch power-on value and counter wrap widths | unmarked | Pan Docs; `rtc3test` | `rtc3test` rows | now | S |
| MISC-21 | `tests/gbtr/smallsuites.rs:59` | `TURTLE_CASES` and the little-things-gb rows are judged against pictures of unstated origin | unmarked | the bundle's howto says it found no hardware information for turtle-tests | the same rows | user | S |
| MISC-22 | `tests/gbtr/acid.rs:63` | `cgb-acid-hell` is judged against a screenshot of unstated origin | unmarked | the howto | the same case | now | S |
| MISC-24 | `cpu/execute.rs:195` | OAM-bug triggers Pan Docs lists but the code leaves out: interrupt dispatch, a PC increment inside OAM | unmarked (small-items D5 files it outside that plan) | Pan Docs OAM corruption bug | none | now | M |

## Oracle exemptions on rederive

Each is on purpose and each fails when its case stops differing. Tables and
signatures live in one module per plan under `tests/oracle/`; counts are the
plans' and the landing commits'.

| Exemption | Where | Cases | Fails when it stops differing |
|---|---|---|---|
| the mode-0 rise on a window line: `RISE_EXEMPT`, `rise_exempt_exact` (B5) | `tests/oracle/window.rs` | 83 cases (27 ROM, 56 `oracle_stat_fuzz`), each with its count of rise steps | yes: a count that moves, or an unlisted case with a rise |
| `WINDOW_DECISION_EXEMPT` (groups B-E) | `tests/oracle/window.rs` | 46 cases of `oracle_window` | yes, with a signature per entry |
| `WINDOW_D6_EXEMPT` | `tests/oracle/window.rs` | 6 cases (2 ROMs, 3 models) | yes, signature |
| `FUZZ_DECISION_EXEMPT` (D4) | `tests/oracle/window.rs` | `io_seed7` on 5 DMG models | yes, signature |
| `STAT_FUZZ_WINDOW_EXEMPT` | `tests/oracle/stat_fuzz.rs` | 3 finding instants and 32 D4 instants of `oracle_stat_fuzz` | yes, signature |
| `ORACLE_DMG0_TILE_19` | `tests/oracle/dmg0_tile.rs` | the DMG0 trademark tile, every DMG0 run | yes |
| `oam_dma_exempt` (the `OamDma` item of `tests/oracle/interrupts_halt_stop.rs`) | `tests/oracle/oam_dma.rs` | seed 11 on the CGB family, with items 1 and 12 | yes: an item never seen fails, and so does an `F` field no item allows |
| `oam_bug_exempt` | `tests/oracle/small_items.rs` | seeds 0 to 7 on two models | yes, same |
| `vram_dma_exempt` with `vram_dma_signature` | `tests/oracle/vram_dma.rs` | `io_seed3.gbc` on the CGB family (B1) | yes, signature |
| `EXEMPT` (items 1, 12, 7) | `tests/oracle/interrupts_halt_stop.rs` | 218 cases of `oracle_irq_halt_stop`, `oracle_irq_fuzz` and `oracle_oam_dma_fuzz` (B2) | yes, exact per case and item |
| `LYC_CADENCE_EXEMPT`, `DEPARTING_LOADS` | `tests/oracle/lyc_cadence.rs` | 33 `oracle_stat_irq` cases and 13 save-state loads (B3) | yes |
| `SGB_CUT_EXEMPT` | `tests/oracle/sgb_hle.rs` | 66 cases (33 ROMs on `sgb`, `sgb2`) of `oracle_sgb_fuzz` (S) | yes, a first-difference frame and kind per entry; an entry matching no ROM fails |
| `WRITE_COMMIT_LOADS` with `write_commit_load` (B5) | `tests/oracle/write_commit.rs` | 102 save-state loads right after an FF0F or FF41 write | yes: a count per case; the signature accepts only the owed run-ahead dot the oracle's v36 state cannot hold |

The window-line rise and the save-state skips did not meet the "fails when it
stops differing" rule before B5; B5 closed them with exact counts per case.

## Left out on purpose

- Rules pinned two-sided by hardware rows and derived in the clean room,
  even where the old port had the same value: the acknowledge window, the
  FF0F and FF41 write leads, the timer and halt-late masks, the OAM DMA
  source decode, the boot palette tables extracted from the boot ROM.
- Save-state conversion code (`window_from_earlier`, the v1 to v38 VRAM DMA
  load path, the APU `old_*` fields): it reconstructs the oracle's old
  layouts on purpose and never runs in emulation.
- Decided departures from the oracle already on `main`: the window groups
  B to E, the DMG0 tile, the CGB `$E0-$FF` OAM DMA source, the locked
  FEA0-FEFF read, the SGB pending command.
- `golden_fingerprint` itself: it is this emulator's own output and no
  evidence. Several comments still count its movement as support (PIPE-6:
  "at 6 the golden moves on 16 runs"); the tasks treat that as a census
  result, not a citation.

## Not verified

- Nothing was run. Every census count, golden count and "moves 0 rows" is
  quoted from a plan, an audit or a branch's TSV.
- Die-sheet readings, gbctr sections and test-ROM asm were not reopened;
  the evidence columns repeat the plans.
- Whether each "none" in "could pin it" is exhaustive: the readers looked
  at file listings of the ROM sources, not at every asm file.
- Z2 changed only the `landed` marks, the de-bias state table and the exemptions table; every other row is as of 2026-12-10.
- The exemption counts in the last table come from the plans and the landing
  commits' messages, and the Z3 audit re-counted every one from its table;
  `WRITE_COMMIT_LOADS` has 30 entries and 102 loads.
- The Closes and D columns are this inventory's judgement from the
  readers' reports, and the counts are tallied from them.
