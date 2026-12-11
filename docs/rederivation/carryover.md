# Carried-over regions: interrupt dispatch, the HALT return, the CGB tile-select read, two OAM corners

A behavioural specification for five small regions that the earlier
rederivation plans left in place, plus one deletion. Each region is a
`todo!("rederive: carryover-<session>")` stub on the preparation branch
`rederive-prep/carryover`; what the rest of the emulator expects from it is
below, tied to the evidence and to the tests and census rows that pin it.
Shared rules: [README](README.md) (Clean-room procedure, Acceptance gate, The
oracle). Paths are under `crates/slopgb-core/src/` unless noted.

| # | Stub | Session | Section |
|---|---|---|---|
| S1 | `cpu/execute.rs` `dispatch_interrupt` (whole body) | carryover-irq | [S1](#s1-interrupt-dispatch) |
| S2 | `cpu/execute.rs` `op_halt`, the branch taken when `Bus::halt_entry_rewind` answers true | carryover-irq | [S2](#s2-halt-with-an-interrupt-already-pending-and-ime-set) |
| S3 | `ppu/render/mode0.rs` `Ppu::tile_data_read`, the read on a `tile_sel_glitch` dot | carryover-ppu | [S3](#s3-the-cgb-tile-select-read) |
| S4 | `interconnect/memory.rs` `prohibited_read`, the CPU CGB E / AGB arm with OAM not locked | carryover-mem | [S4](#s4-fea0-feff-on-cpu-cgb-e-and-the-agb) |
| S5 | `interconnect/memory.rs` FF56 (RP): CPU CGB E bit 4 | deleted, no session | [S5](#s5-ff56-on-cpu-cgb-e-deleted) |
| S6 | `ppu/oam_bug.rs` `oam_bug_write_pattern`, `oam_bug_read_pattern` | carryover-mem | [S6](#s6-the-oam-corruption-patterns) |

## Status (2026-12-11)

The five regions are re-derived and merged; the K rules pass landed on
`rederive` as 401e1e0a (comments only, no code or test line). It re-sourced
R1 (the HALT idle cycles; R1b held by the R1-1b census, 0 rows), R2 (the DMG
FF40 restore), R3 (the WRAM bus read; its AGB arm is "oracle only"), R4 (the
OAM-bug arms), R6 (the line clock's CPU CGB E and AGB arms), T4 (the SGB
reset pulse), T5 (the serial SC rewrite) and W25 (the OAM DMA halt-wake and
pause-exit tests); T3 (the SGB stop-bit discard) stays undecided with oracle
parity kept, and D1 (the frontend's colour formula) is cite-only. The
verdicts are in `~/rederive/records/attack/rules-ruling.md`.

## Common to every session

- **Boundary.** Keep each stubbed function's signature: the callers named in
  each section stay as they are. Everything behind the signature (state,
  helpers, ordering) is yours to design from this file and the evidence.
- **Other sessions' stubs.** The three sessions start from this branch (the
  later ones with the earlier sessions' work committed on it), so the tree
  may hold other sessions' `todo!`s. Leave them; they are not yours.
  [Cross-session panics](#cross-session-panics) lists what reaches each one.
- **Save states.** None of the regions adds or removes a saved field. The one
  byte S3 reads, `sel_glitch_data`, is already in the render stream and stays
  where it is. A design that needs new state follows
  `crates/slopgb-core/CLAUDE.md` (Save states); every older state must keep
  loading.
- **Oracle.** `~/.cache/slopgb-oracle/obs_trace <rom> <model> <frames>
  [--dump <frame>]` is the old emulator as a black box. Its per-M-cycle record
  holds the CPU's access in each M-cycle (read, write or none, address, value)
  and IF/IE as read after the M-cycle's peripherals advanced, so the cycle
  placement below can be checked on any ROM. Run it; never read it.

## S1. Interrupt dispatch

**Called by** `step` (`cpu/execute.rs`) in two places: on the running path,
after the opcode fetch at which `IME` is set and `IE & IF & $1F` is non-zero;
and at a halt wake with `IME` set. Also by `halt_not_entered` (same file)
when the first halted fetch, HALT's prefetch, finds `IE & IF` with IME
set: PC is set back onto the HALT, so the pushed return address is the
HALT's own (Pan Docs halt.md), and the call is wrapped in
`Bus::set_dispatching` as on the running path (the core clock never
gated). The caller has already performed the
opcode fetch that found the interrupt (the fetched byte is discarded and PC
was not advanced past it); on the running path it wraps the call in
`Bus::set_dispatching`. After the call it fetches the opcode at
`cpu.regs.pc` as the first M-cycle of the handler.

**Inputs:** `cpu.regs.pc` = address of the instruction whose fetch was
aborted; `cpu.regs.sp`; `cpu.ime`, `cpu.ime_pending`; IE and IF through the
bus (`Bus::ie`, `Bus::iflags`, both masked to five bits, no time).

**Bus sequence** (the four M-cycles of the call; with the caller's aborted
fetch, the five M-cycles Pan Docs "Interrupt handling" counts, before the
handler's first opcode fetch):

| M-cycle (call-relative) | Access |
|---|---|
| 1, 2 | none: `Bus::tick` each |
| 3 | write `PC >> 8` to `SP - 1` (`Bus::write`) |
| 4 | write `PC & $FF` to `SP - 2` |

On return `SP` = old `SP - 2`. Pinned by `dispatch_trace_priority_and_ack`
(the exact log) and the `ie_push_*` tests.

**IME:** cleared; an EI whose enable has not yet taken effect
(`cpu.ime_pending`) is cancelled too (Pan Docs "Interrupt handling";
`ei_ei_dispatches_after_second_ei`, `reti_sets_ime_immediately`).

**Which interrupt.** The vector is `$40 + 8 × n` for the lowest set bit `n` of
`IE & IF` (Pan Docs "Interrupt priorities"), where the IE and IF that count
are these:

| Observable | Evidence (all verified on hardware by their authors) |
|---|---|
| A high push (M-cycle 3) that writes IE changes the choice: clearing the only pending enable cancels; leaving another pending enable redirects to it | mooneye `acceptance/interrupts/ie_push` rounds 1 and 4 (`SP = $0000`, the high byte `$02` lands in IE: round 1 timer → cancel, round 4 VBlank+STAT → STAT); gambatte `irq_precedence/if_and_ie_0_vector_1` out00, `if_and_ie_0_if_1` outE4 |
| A low push (M-cycle 4) that writes IE is too late to change it | `ie_push` round 3 (`SP = $0001`, serial still dispatched, its IF bit cleared); `if_and_ie_0_vector_2` out50 |
| A high push that writes IF counts: the pushed byte replaces the flags the choice sees | `if_and_ie_0_vector_3` out00 (`SP = $FF10`, timer pending, pushed `$01` → nothing pending and enabled → cancel); `if_and_ie_0_if_2` outE1 (cancelled, IF reads the pushed `$01`) |
| A low push that writes IF does **not** count: the choice uses the flags as they were before that write; the acknowledge then clears the chosen bit out of the pushed byte | `if_and_ie_0_vector_4` out50 (`SP = $FF11`, timer pending, pushed `$80` → IF would be empty, yet the timer handler runs); `late_if_via_sp_if_1` outFD (STAT+serial pending, pushed `$7F`; the STAT handler reads IF = `$FD`: `$7F` less bit 1); `late_if_via_sp_if_2` outE0 (pushed `$80`) |
| A flag a peripheral raises during M-cycle 4 counts; one raised during the caller's vector fetch does not | gambatte `irq_precedence/late_m0irq_vs_tima_scx{2,3}[_halt]_1` out4 (a mode-0 STAT rise inside the low push beats an already-pending timer) against the `_2` siblings, out2 (the rise one M-cycle later loses); `tests/game_quirks.rs` `pinball_stat_rising_during_dispatch_takes_the_vector` (the game crashes otherwise) |

One reading consistent with every row (a hypothesis, yours to confirm or
replace): the choice is made at a single instant inside M-cycle 4, after that
cycle's peripheral flags have been raised and before the CPU's write of that
cycle lands. It gives rows 1-5 without a special case.

**Acknowledge:** when something was chosen, `Bus::ack(n)` is called once,
after M-cycle 4's write and before returning (the IF bit clears; the
interconnect owns when the clear becomes visible). `ie_push` round 3 (IF
cleared), `dispatch_trace_priority_and_ack` (only the chosen bit cleared).

**Cancel:** when nothing is pending and enabled at the choice, nothing is
acknowledged (IF keeps its value), `cpu.regs.pc = $0000` (the caller then
fetches from `$0000`) and IME stays clear (`ie_push` rounds 1-2,
`ie_push_high_byte_cancels_dispatch`).

**Oracle only:**
- M-cycles 1 and 2 put no address on the bus (`Bus::tick`, not
  `Bus::tick_addr`), so they never trigger the DMG OAM corruption. Pan Docs
  "OAM Corruption Bug" lists interrupt handling among the pushes whose
  implied SP decrement corrupts OAM; no ROM in the corpus tests it. Keep
  `Bus::tick` (the oracle and `dispatch_trace_priority_and_ack` require it);
  a DMG ROM that dispatches with SP in `$FE00-$FEFF` during mode 2 would
  settle it.
- A low push onto IF in the same M-cycle as a peripheral raising a flag: the
  oracle chooses from the flags as they stood before that M-cycle. No row
  covers it, and the oracle differentials do not set `SP = $FF11`.

**As derived (carryover-irq session, 2026-12-10).** The one-instant
reading holds against every row above; it is kept. `Bus` shows IE and IF
only between M-cycles, so `dispatch_interrupt` reads the instant's view this
way:

- IE: read after M-cycle 3. Only CPU writes change IE, and M-cycle 4's write
  lands after the choice (`ie_push` rounds 1, 3, 4; `if_and_ie_0_vector_1`
  out00, `_vector_2` out50, `if_and_ie_0_if_1` outE4).
- IF: read after M-cycle 4. Peripherals only set IF bits, so that view holds
  every flag raised up to the instant (`late_m0irq_vs_tima_scx{2,3}[_halt]_1`
  out4 against `_2` out2; `pinball_stat_rising_during_dispatch_takes_the_vector`),
  except when M-cycle 4's write itself landed on IF (SP = `$FF11`): then IF
  read after M-cycle 3 stands for it (`if_and_ie_0_vector_4` out50,
  `late_if_via_sp_if_1` outFD, `_2` outE0). The rows' sources (gambatte
  `irq_precedence/`, file names `dmg08_cgb04c`) were read in this session;
  the high push onto IF (`if_and_ie_0_vector_3` out00, `if_and_ie_0_if_2`
  outE1) needs nothing extra, the pushed byte is the IF that M-cycle 4 starts
  from.
- The second oracle-only item above is what this gives: with the low push
  on IF, a flag raised inside M-cycle 4 is not seen. A ROM with SP = `$FF11`
  and a STAT or timer rise in that M-cycle would settle it.

Checked: the census equals the reference apart from the 123 rows that stop
in `carryover-mem` (100, the S6 list) and `carryover-ppu` (23, the S3 list);
`oracle_irq_fuzz`, `oracle_corpus` and `oracle_save_state` pass;
`oracle_irq_halt_stop` differs only in the 12 CPU CGB C PCM12 cases listed
under [Acceptance](#acceptance); `oracle_fuzz` passes on the five DMG-family
models and AGB, and `oracle_stat_fuzz` on the five DMG-family models, while
their other CGB-family cases stop in `carryover-ppu`.

**Tests that pin it** (each fails against the stub):
`cpu::execute::tests::interrupts` `dispatch_trace_priority_and_ack`,
`ie_push_high_byte_cancels_dispatch`, `ie_push_low_byte_is_too_late_to_cancel`,
`ie_push_high_byte_redirects_to_remaining_interrupt`,
`dispatch_vector_takes_a_flag_raised_during_the_low_push`,
`dispatch_low_push_onto_if_takes_the_vector_from_the_flags_before_it`, and
every other test there that dispatches; `tests/gbtr/gambatte/misc.rs`
`eager_dispatch_samples_if_after_the_low_push`; `tests/game_quirks.rs`
`pinball_stat_rising_during_dispatch_takes_the_vector`; the mooneye matrix
(`ie_push` and every ROM that takes an interrupt); and the census rows listed
under [Cross-session panics](#cross-session-panics).

## S2. HALT with an interrupt already pending and IME set

**Called by** `op_halt` (`cpu/execute.rs`) when HALT executes with IME set or
an EI enable pending (`cpu.ime_pending`; `step` commits it once HALT
returns), and `Bus::halt_entry_rewind` answers true: the interconnect's view
at HALT's entry has an interrupt pending and enabled (the same view the IME =
0 branch uses for the halt bug; that decision stays the interconnect's). When
it answers false the CPU halts as before. With IME already set, a flag that
was up at HALT's opcode fetch dispatches there and HALT never runs, so the
branch is reached by `EI; HALT` with a flag already up, or by a flag the
entry view sees and the fetch's dispatch check did not. The entry view is
`IE AND IF` as it stands when HALT executes; a flag that rises inside HALT's
prefetch M-cycle (the mode-0 rise of gambatte
`halt/late_m0int_halt_m0stat_*`) is decided at that M-cycle's sample by
`halt_not_entered` instead, which returns onto the HALT the same way
([interrupts-halt-stop](interrupts-halt-stop.md), "De-bias" item 1).

**Observable:** the CPU does not halt, and the handler that is dispatched next
returns **onto the HALT itself**, which then executes again (and halts, or
takes the halt bug, by the flags it then sees). Cycle placement, from the
bus: HALT's own opcode fetch (one M-cycle, nothing else); the next `step`
fetches at the HALT's address again, and that fetch is the aborted fetch of
an ordinary dispatch ([S1](#s1-interrupt-dispatch)) whose pushed return
address is the HALT's address.

| Evidence | What it shows |
|---|---|
| Pan Docs halt.md, "`halt` bug": "The `halt` comes immediately after a `ei` instruction ...: the interrupt is serviced and the handler called, but the interrupt returns to the `halt`, which is executed again" | the return address |
| SameSuite `interrupt/ei_delay_halt.asm` (Pan Docs cites it as the source; census row [Cgb]): `EI; HALT` with VBlank and STAT pending, timer later. Expected stack records: VBlank handler, return address `RunTest.halt`; STAT handler, `RunTest.halt`; timer (raised while halted), `RunTest.halt + 1` | onto the HALT when pending at entry; after it when the CPU really halted |
| gambatte `halt/ifandie_ei_halt_sra` out0A: IF = IE = `$11`, `EI; HALT; INC A`. The VBlank handler entered at `$40` runs `SRA A` (`$11` → `$08`) and `RET` (IME stays 0); HALT runs again with joypad pending and IME = 0, so the halt bug runs `INC A` twice: `$0A`. A return after the HALT would give `$09` | the return address, and that the second HALT is an ordinary IME = 0 HALT |

**As derived (carryover-irq session, 2026-12-10).** The branch leaves the
CPU awake and moves PC back by one, onto the HALT (HALT's own fetch advanced
it; a halt bug that would have held PC needs IME clear and no EI pending, so
it cannot be armed here). Nothing else: no M-cycle, no state. The next
`step` fetches the HALT, `pending_dispatch` aborts that fetch and S1 pushes
the HALT's address. This is Pan Docs' reading of the `ei` case as the halt
bug (PC "fails to be normally incremented"), seen through the dispatch.
Sources read in this session: SameSuite `interrupt/ei_delay_halt.asm`
(expected records lines 36-38: `RunTest.halt` twice, then `RunTest.halt + 1`
for the timer raised while halted), gambatte
`halt/ifandie_ei_halt_sra_dmg08_cgb04c_out0A.asm` (`$11` → `SRA` `$08` → two
`INC A`, so `$0A`). All 20 rows of
`~/.cache/slopgb-evidence/carryover/rows-s2.tsv` pass.

Oracle only: that the discarded fetch reads the HALT's address and not the
byte after it (the rows see only the return address; the oracle's M-cycle
record and `ei_halt_with_pending_at_entry_returns_onto_the_halt` fix it). A
bus capture of `EI; HALT` with a flag up would settle it. Open corner: a
HALT run as a held halt prefetch (`Bus::halt_prefetch_held`, PC not
advanced) with IME set would rewind one byte too far; no row or oracle test
reaches it.

**Tests that pin it:** `cpu::execute::tests::interrupts`
`ei_halt_with_pending_at_entry_returns_onto_the_halt` (`EI; HALT`, the bus
log; the test bus answers `halt_entry_rewind` from its `entry_rewind` field);
`tests/gbtr/gambatte/misc.rs` `eager_halt_entry_rewind_passes`; the census
rows under [Cross-session panics](#cross-session-panics).

## S3. The CGB tile-select read

**Called by** the BG/window fetcher (`Ppu::fetcher_step` in
`ppu/render/mode0.rs`) at its low-plane and high-plane read steps:
`tile_data_read(addr, data_lcdc)`. `addr` is the VRAM offset the step formed
from `data_lcdc`, LCDC as the step sampled it when forming the address
(`FetchSamples`); the return value is the byte the fetcher keeps for that
plane. Unchanged and outside the stub:

- `tile_sel_glitch` (`Ppu`) is 1 on exactly the dot on which the pipeline
  takes an LCDC.4 change on a CGB-family model, either direction (and, with
  the LCD off, a single-speed clear or a double-speed change); 0 otherwise.
  Off that dot the read returns the byte at `addr`; that part is kept.
- `sel_glitch_data` (`Render`) is one saved byte. The object fetch
  (`ppu/render/pipeline/objects.rs`) stores in it each object plane it reads.
  The fetcher's own reads no longer store anything there: the preparation
  removed that, and it is part of this task. `tile_data_read` takes
  `&self`; widen it to `&mut self` if your design stores state there (its
  callers are `fetcher_step` and `ds_tile_sel_glitch_reads_by_the_steps_area`).

**Observable on a glitch dot** (CGB, double speed included):

| The step formed its address with | The change that landed | The fetcher keeps |
|---|---|---|
| LCDC.4 clear (`$8800` mode) | a set | the last tile-data byte read in the `$8000` addressing mode: an object plane, or a BG/window plane read while the step's LCDC.4 was set |
| LCDC.4 set (`$8000` mode) | a clear | the tile number (the map byte this fetch read), when it is below `$80`; otherwise the byte at `addr` |

The "last byte read in the `$8000` mode" includes a read caught in a clear:
VRAM is still read at the address the step formed, and that byte is what a
later set returns. Reads in the `$8800` mode leave it unchanged.

| Evidence | What it shows |
|---|---|
| Matt Currie, "The Comprehensive Game Boy PPU Documentation", TILE_SEL (`~/.cache/slopgb-test-rom-src/mealybug-tearoom-tests/the-comprehensive-game-boy-ppu-documentation.md`): a set "on the same T-cycle as a bitplane data read" uses "bitplane 1 data from the most recently drawn sprite" or "from the most recently drawn tile as when TILE_SEL was last reset"; a reset uses "the tile index" (all revisions but CPU CGB D) | both rows of the table |
| mealybug `m3_lcdc_tile_sel_change2.gb` [Cgb] photo `m3_lcdc_tile_sel_change2_cgb_c.png`, writes sampled at `p` = 122 / 130, 146 / 154, 170 / 178, two objects per band moving the tile grid one dot a band. Lines 24-31: the set at 122 lands on tile C's low read, which shows the object's high plane; the clear at 130 on D's low read (the tile number); the set at 146 on F's low read, which shows D's low plane from the `$8000` area; the set at 170 on I's, which shows G's. Lines 40-47: the same on the high reads. Lines 16-23 (a dot earlier): C's low read takes the new area; lines 32-39 (a dot later): the old one | the latch holds BG planes read in the `$8000` mode, both planes, and the glitched clear's own VRAM read; the one-dot window |
| age `m3-bg-lcdc` [Cgb] line 64, writes sampled at `p` = 130 and 146 landing on low reads: the clear gives the tile number `$55` (x 40), the set the last byte read from the `$8000` area, `$00` (x 56) | both rows |
| `docs/hardware-state/line-start-timeline.md`, the LCDC.4 rows (around "LCDC.4 → tile `n`'s low / high read") | the landing dots |

**Oracle only:** the `< $80` condition on the tile number. Currie gives "the
tile index" with no condition, and with the condition removed the census
is identical and `golden_fingerprint` passes (probed 2026-12-10 on the
base). The black-box observable: on CPU CGB C,
an LCDC.4 clear landing on a low-plane read of a tile numbered `$D5` keeps the
`$8000`-area byte, not `$D5` (`tile_sel_glitch_needs_cgb_a_clear_and_a_low_tile_number`;
on the oracle, any ROM making that write: compare the framebuffer line).

**Not in scope:** CPU CGB D's variant (Currie: a reset on the high read
re-reads the low plane's address) is not emulated; no model in this tree is a
CGB D.

**As derived (carryover-ppu session, 2026-12-10).**

- **State.** `sel_glitch_data` is the last tile-data byte read in the
  `$8000` mode. The object fetch writes it (unchanged), and so does the
  fetcher's low and high step, `Ppu::tile_data_step`, whenever the step
  formed its address with LCDC.4 set, the glitch dot included: VRAM is read
  at the formed address whatever the plane keeps. No new saved field.
- **The read.** `tile_data_read` stays `&self` and returns what the plane
  keeps. Off the glitch dot that is the byte at `addr`. On it, the step's
  LCDC.4 as it formed the address decides, and that is the old value: the
  address forms on the step's first dot, the change lands on the read dot.
  Clear (`$8800` mode, so the change is a set): `sel_glitch_data`. Set
  (`$8000` mode, so a clear): the tile number when below `$80`, else the
  byte at `addr`.
- **Why the store sits in the step.** `ds_tile_sel_glitch_reads_by_the_steps_area`
  calls `tile_data_read` twice on one glitch dot and expects the second call
  to see the byte stored before the first, while
  `cgb_tile_sel_clear_on_a_read_dot_returns_the_tile_number` expects the
  glitched read's VRAM byte in `sel_glitch_data` after the dot. The VRAM
  access and the byte the plane takes are two things; the step does both.
- **Rows.** Age `m3-bg-lcdc` [Cgb] (hardware-verified on CPU CGB B, C and
  E, per the source header), read in this session: `m3-bg-lcdc.inc` fills
  `$9550` (tile `$55`, `$8800` mode) with `$FF`, leaves `$8550` blank, starts
  from LCDC `$91` and alternates a clear and a set. Expected
  `m3-bg-lcdc-cgbBCE.png` line 64: x 40-47 alternate colours 2 and 3, the
  tile number `$55` as the low plane over the black `$9000`-area high plane
  (the clear; the DMG image has a black tile there); x 56-63 white, where the
  VRAM byte at `$9550` would give colour 1 (the set returns the blank
  `$8000`-area byte). Mealybug `m3_lcdc_tile_sel{,_win}_change{,2}`: maps
  hold tiles `$00`, `$20`, `$41`-`$58`, no double speed; `change` and
  `win_change` have CPU CGB C hardware photos, `change2` and `win_change2`
  only the expected screenshot. Gambatte `bgtiledata_spx0{8,9,A,B}_*`: map all
  tile `$00`, LCDC `$87` → `$97` → `$87` once per line, object X `$08`-`$0B`,
  `_ds_3` / `_ds_4` in double speed. All 23 rows of
  `~/.cache/slopgb-evidence/carryover/rows-s3.tsv` pass.
- **A second mechanism fits every row and is refuted by the oracle.**
  Selecting by the formed address (A12: `$8000`-`$8FFF` against
  `$9000`-`$97FF`) instead of by the step's mode would make the `< $80`
  condition structural: an LCDC.4 change moves the address only for tiles
  below `$80`; tiles `$80`-`$FF` read `$8800`-`$8FFF` in both modes. It also
  predicts that an `$8800`-mode read of a tile `$80`-`$FF` updates the byte
  and that a set on such a tile reads VRAM. No row draws a tile above `$58`,
  so the rows cannot choose. Probe programs (`carryover/tile_sel_probes.py`,
  six ROMs, 6 frames on `cgb`, three also on `cgbe` and `agb`) match the
  oracle with the mode-based mechanism, and differ in the framebuffer with
  the address-based store, with a set on tiles `$80`-`$FF` reading VRAM, with
  both, and with the `< $80` condition dropped. So the mode-based mechanism
  stays; what it does on tiles `$80`-`$FF` is oracle only. Settled by the same
  programs run on a CPU CGB C and photographed.
- **Checked** in this clone (no stub left in the tree): build, clippy
  `-D warnings`, fmt; core lib 1138 pass; the census sorted equals the
  reference census (7204 lines) and `golden_fingerprint` passes (gbtr:
  232 passed, 2 ignored); mooneye 94; `savestate_migration`; oracle: every
  test passes except `oracle_irq_halt_stop` (exactly the 12 CPU CGB C PCM12
  cases) and `sgb_hle::oracle_sgb_fuzz` with `obs_trace.sgb` (66 of 66 cases
  differ, identically with this stub restored: open before this session).
  `oracle_stat_fuzz` seed 5 runs past 10 minutes (157-1779 exempt window-line
  resyncs per model); it passes on all eight models, the CGB family in three
  pieces with `SLOPGB_STAT_FUZZ_FROM`.

**Tests that pin it:** `ppu::render::tests::cgb` `cgb_tile_sel_clear_reads_the_tile_number`,
`tile_sel_glitch_needs_cgb_a_clear_and_a_low_tile_number`;
`ppu::render::tests::cgb_fetch` `cgb_tile_sel_set_on_a_read_dot_returns_the_latched_byte`,
`cgb_tile_sel_clear_on_a_read_dot_returns_the_tile_number`,
`obj_area_latch_keeps_the_last_8000_mode_read`, `ds_tile_sel_glitch_reads_by_the_steps_area`;
`ppu::tests::stat` `render_lcdc_lands_on_one_dot_of_the_line_clock` (reaches a
glitch dot); the census rows under [Cross-session panics](#cross-session-panics).

## S4. FEA0-FEFF on CPU CGB E and the AGB

**Called by** `Interconnect::read_no_tick` for a CPU read of `$FEA0-$FEFF`,
through `prohibited_read`, on `Model::CgbE` and `Model::Agb` when the PPU does
not have OAM locked (the locked case, `$FF`, is the arm before it and stays).
Returns the byte the CPU reads. Writes there are dropped on these models
(`prohibited_write`, unchanged).

**Observable:** the high nibble of the address's low byte, twice: `$FEAx`
reads `$AA`, `$FEBx` `$BB`, ..., `$FEFx` `$FF`, whatever was written. Pan Docs
Memory_Map.md, "FEA0-FEFF range": "On CGB revision E, AGB, AGS, and GBP, it
returns the high nibble of the lower address byte twice, e.g. FFAx returns
$AA, FFBx returns $BB". No census row reads the area on these models; the
oracle probe table `docs/rederivation/small-items/fexx-reads.tsv` agrees.

**Tests that pin it:** `interconnect::tests::memory`
`prohibited_area_agb_and_cgb_e_echo_high_nibble`; the oracle's
`small_items::oracle_oam_bug_fuzz` (its CPU CGB E and AGB programs read the
area; only the OAM-locked reads are exempt, by exact signature).

**As implemented (carryover-mem, 2026-12-10).** The arm takes the
address's low byte `l` and returns `(l & $F0) | (l >> 4)`, straight from the
Pan Docs sentence above (its "FFAx" is the `$FEAx` the section is about). No
state, nothing on writes. Rows: none, as measured (no census row reads the
area on these models). Evidence beyond Pan Docs is the oracle alone:
`fexx-reads.tsv` (CPU CGB E and AGB rows, LCD off as found and after
writing) and `oracle_oam_bug_fuzz`, which passes. The probe table also
records the oracle reading `$AA` at `$FEA0` in mode 2 or 3 on these models,
where this tree keeps the locked arm's `$FF` (Pan Docs: "returns $FF when
OAM is blocked"; `prohibited_area_agb_and_cgb_e_read_ff_while_oam_blocked`);
that is the fuzz's existing exemption, not part of this arm.

## S5. FF56 on CPU CGB E (deleted)

The CPU CGB E arm that read RP bit 4 as 0 had no evidence: no ROM in the
corpus reads FF56 in CGB mode on that model, and Pan Docs gives `$3E` after
boot for CGB and AGB with no revision split ("Power Up Sequence"; IR.md
"RP Register": bits 2-5 unused). It is deleted, not rederived: every
CGB-mode model now reads `$3E | (RP & $C1)`. Test:
`interconnect::tests::boot` `rp_reads_3e_on_every_cgb_revision` (replaces
the removed CPU CGB E test, which expected `$2E`). Checked on the base with
S5 deleted and nothing stubbed: the census is identical to the reference and
`golden_fingerprint` passes. The oracle differs on every CPU CGB E case in
CGB mode, at frame 0, through the I/O page hash that includes FF56, so the
trace reports FF56 there as the oracle reads it (`io_read` in
`crates/slopgb-core/tests/oracle/trace.rs`, read through the new read-only
`GameBoy::cgb_mode`); with that every oracle test passes on CPU CGB E again.
A program that reads FF56 on CPU CGB E in CGB mode still differs from the
oracle (the value reaches the registers); none of the oracle tests does. One
FF56 read on a CPU CGB E would settle the value ([README](README.md), Open
evidence).

## S6. The OAM corruption patterns

**Called by** `Ppu::oam_bug` (`ppu/blocking.rs`) for an
`OamBugKind::Write` or `OamBugKind::Read` access, and by its
read-during-increase step, which applies the read pattern after its own
change. `row` is the byte base of the row the mode-2 scan is on, `$08..=$98`
(never row 0); the callers guarantee the preceding row exists. Each applies
that access's corruption to `oam` in place; nothing else changes. The
callers decide when (model, scan row, access kind); that stays.

**Observable** (Pan Docs OAM_Corruption_Bug.md, "Corruption Patterns"; OAM
is 20 rows of 8 bytes, operated on as 16-bit words; a = the accessed row's
first word, b = the preceding row's first word, c = the preceding row's
third word):

- **Write corruption:** the accessed row's first word becomes
  `((a ^ c) & (b ^ c)) ^ c`; its last three words are copied from the
  preceding row's last three words.
- **Read corruption:** the same, with `b | (a & c)` as the first word.
- Nothing outside the accessed row changes. In particular a read leaves the
  preceding row intact (Pan Docs: read corruption "works similarly to a
  write corruption"; objects 0 and 1 are never affected).

The formulas are bitwise, so they may be applied byte by byte to the words.

| Evidence | Rows |
|---|---|
| Pan Docs, as above | |
| blargg `oam_bug` (`2-causes`, `3-non_causes`, `4-scanline_timing`, `5-timing_bug`, `6-timing_no_bug`, `7-timing_effect`, `8-instr_effect`): OAM CRCs after each access kind on DMG | the census rows under [Cross-session panics](#cross-session-panics) |
| `3-non_causes`: read corruption on uniform OAM must be invisible (`b \| (a & c)` is the identity there) | `oam_bug_read_pattern_on_uniform_oam_is_invisible` |
| age `oam-read-dmgC-cgbBC` passes on DMG-CPU C with power-on OAM: a read on row 1 must not rewrite row 0 | `oam_bug_read_on_row_one_leaves_row_zero_intact` |

**Tests that pin it:** `ppu::tests::oam_bug` (the pattern formula tests,
`oam_bug_read_increase_*`), `interconnect::tests::oam_bug` (the access
paths), `small_items::oracle_oam_bug_fuzz`, and the census rows below.

**As implemented (carryover-mem, 2026-12-10).** Both functions rewrite the
accessed row only, through one helper (`corrupt_row` in `ppu/oam_bug.rs`):
bytes 0-1 of the row from Pan Docs' expression of `a` (the row's bytes
0-1), `b` (the preceding row's bytes 0-1) and `c` (the preceding row's
bytes 4-5), byte by byte since the expressions are bitwise; bytes 2-7
copied from the preceding row's bytes 2-7. Write: `((a ^ c) & (b ^ c)) ^ c`.
Read: `b | (a & c)`. Everything is from Pan Docs "Corruption Patterns"; the
age `oam/oam-read-dmgC-cgbBC` source (`src/oam/oam-read.inc`, `read.inc`:
zeroes only `$FE00`, reads `$FE00` across lines 0, 1, 143, 144 and expects
`$00` outside the locked windows; header: passes on DMG-CPU C) confirms that
a read leaves the preceding row alone. No constant beyond Pan Docs'.

Mutation census in a scratch copy (this tree's census as the baseline,
`carryover-irq` still stubbed, so the 31 S6 rows listed below are hidden):

| Mutation | Rows that newly fail | `oracle_oam_bug_fuzz` |
|---|---|---|
| write: first word kept (`a`) | blargg `oam_bug.gb`, `8-instr_effect` [Dmg] | not run |
| write: bytes 2-7 not copied | blargg `oam_bug.gb`, `2-causes`, `4-scanline_timing`, `5-timing_bug`, `8-instr_effect`; age `oam-write-dmgC` [Dmg] | not run |
| write uses the read expression | blargg `oam_bug.gb` | not run |
| read: first word kept (`a`) | none | fails |
| read: bytes 2-7 not copied | none | fails |
| read uses the write expression | none | not run |

So the read pattern is held by Pan Docs, the unit tests and the oracle
fuzz only among the rows visible in this tree. The hidden S6 rows (blargg
`cpu_instrs`, `02-interrupts`, `interrupt_time`; gambatte
`oam_access/{midread_1,midwrite_1,prewrite_3}` and 14 `oamdma_src*_busyread*`
[Dmg]; mooneye `acceptance/ppu/intr_2_oam_ok_timing` on the five DMG-family models;
wilbertpol `gpu/intr_2_oam_ok_timing` on six) now stop in `carryover-irq`
instead; the integrated gate should repeat the three read mutations to see
whether any of them pins the read pattern.

Oracle trace comparison (`obs_trace` of this tree against the oracle, 600
frames, `dmg`, `mgb`, `sgb`): byte-identical for blargg `oam_bug.gb` and
`rom_singles/2-8`, age `oam-write-dmgC` and `oam-read-dmgC-cgbBC`.

## Cross-session panics

Measured 2026-12-10 with `SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS`
runs: one on this preparation tree, and one per region on the base with only
that region stubbed. The row lists are in
`~/.cache/slopgb-evidence/carryover/` (readable from the sandbox):

| File | What |
|---|---|
| `~/.cache/slopgb-evidence/carryover/census-reference.tsv` | the reference census, sorted: the base before any stub (7204 lines: 7202 `pass`, the harness's two `demo` self-test rows `fail`). S5's deletion leaves it identical |
| `~/.cache/slopgb-evidence/carryover/prep-tree-stops.tsv` | every row on this preparation tree, with `pass` or the stub it stops in first |
| `~/.cache/slopgb-evidence/carryover/rows-s2.tsv`, `~/.cache/slopgb-evidence/carryover/rows-s3.tsv`, `~/.cache/slopgb-evidence/carryover/rows-s6.tsv` | the rows that reach S2, S3, S6 (S4: none) with only that region stubbed |

| Region | Rows that reach it | Of those, stopping first in another session's stub on this tree |
|---|---|---|
| S1 | nearly every row (5151 rows stop in `carryover-irq` on this tree: S1 or S2) | |
| S2 | 20: SameSuite `interrupt/ei_delay_halt` [Cgb], age `halt/ei-halt-dmgC-cgbBCE` (three models), gambatte `halt/ifandie_ei_halt_*` and `halt/late_m0int_halt_m0stat_*` | 0 |
| S3 | 23: `cgb-acid-hell` [Cgb], mealybug `m3_lcdc_tile_sel{,_win}_change{,2}` [Cgb], age `m3-bg-lcdc{,-nocgb}` [Cgb] [CgbE], 14 gambatte `bgtiledata/bgtiledata_spx0*` [Cgb] | 22 (in `carryover-irq`) |
| S4 | 0 | |
| S6 | 100: blargg `oam_bug`, `cpu_instrs`, `dmg_sound`, `instr_timing`, `interrupt_time`, `halt_bug`, `mem_timing{,-2}` [Dmg]; gambatte `oamdma`, `oam_access`; mooneye `acceptance/ppu` and `timer`; wilbertpol `gpu` and `timer`; gbmicrotest; age `oam/oam-read-dmgC-cgbBC`, `oam/oam-write-dmgC` | 3 (in `carryover-irq`) |

gbtr functions failing with only that region stubbed: S2
`eager_halt_wake_passes`, `eager_halt_entry_m0_rise_passes_dmg`,
`eager_halt_entry_rewind_passes` and the same-suite, age and gambatte
matrices; S3 the acid, mealybug, age and gambatte matrices; S6 the blargg
functions, the age, gbmicrotest, mooneye2022, wilbertpol and gambatte
matrices. `golden_fingerprint` fails under every stub.

So the S3 session cannot see its rows until S1 is in its tree, while S2, S4
and S6 see all but three of theirs; the S1 session cannot see the 98 rows that
stop in `carryover-mem` (97) or `carryover-ppu` (1) first. Order: carryover-irq
and carryover-mem together, then carryover-ppu from the branch with the
carryover-irq work committed on it. The integrated gate below covers every
row either way.

## Acceptance

Each session is done when its stubs are gone and, in its clone:

1. `cargo build --offline -p slopgb-core`, `cargo clippy --offline
   --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` are
   clean.
2. `SLOPGB_REQUIRE_ROMS=1 cargo test --offline -p slopgb-core --lib` passes
   except tests that stop in another session's `todo!`.
3. Census: `SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=<f> cargo test --offline
   -p slopgb-core --test gbtr` and the sorted TSV identical to the reference
   census (`~/.cache/slopgb-evidence/carryover/census-reference.tsv`), apart
   from rows that stop in another session's `todo!`. `golden_fingerprint`
   fails while any stub is in the tree (every stub reaches it); a tree with
   no stub left must pass it, and the file is never recaptured.
4. Oracle: `SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE=$HOME/.cache/slopgb-oracle/obs_trace
   cargo test --offline -p slopgb-core --test oracle -- --ignored` gives the
   same result as on the base with S5 deleted and nothing stubbed: every
   test passes except `oracle_irq_halt_stop`, whose 12 CPU CGB C
   `speedchange*_ch1_duty0_pos6_to_pos7_timing*_2` cases differ in a PCM12
   read (open before this plan), and `sgb_hle::oracle_sgb_fuzz`, which needs
   the `--sgb` oracle build (`SLOPGB_ORACLE=$HOME/.cache/slopgb-oracle/obs_trace.sgb`;
   run it with that). In particular
   `oracle_irq_halt_stop`, `oracle_irq_fuzz`, `oracle_corpus`,
   `oracle_fuzz`, `oracle_save_state` (S1, S2), `oracle_window` (S3) and
   `small_items::oracle_oam_bug_fuzz`, `small_items::oracle_small_items_corpus`
   (S4, S6) report no new divergence.
5. Old save states load: `cargo test --offline -p slopgb-core --test
   savestate_migration` passes; no saved field moves.
6. No upstream names; every constant and rule cites a row, a document section
   or "oracle only".

The parent gate after landing all three: the full gate of the
[README](README.md) (G1-G10) on the integrated tree, census identical to the
reference with no exception.
