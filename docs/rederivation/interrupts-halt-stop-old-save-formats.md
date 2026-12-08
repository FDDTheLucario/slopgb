# Old save-state formats (interrupts-halt-stop)

### Frozen save-state layouts (old versions)

Parent-side record (2026-12-08), read off the writers of the last commit of
each version (`docs/ui-state/save-states-and-link.md` § Format versions; v2's
BGB-UI-line variant has v1's layout). It covers the stream bytes of this
plan's state in every older version: the interconnect's span between IE and
the OAM DMA portion, and three places in the PPU block. Encodings: `u8`;
`bool` one byte, 0 or 1; `u16` / `u32` / `u64` little-endian; `opt<u8>` a
tag byte, 0 (absent, nothing follows) or 1 followed by the `u8`. The v38 state
named in the last column: the run-ahead steps and their IF rises, the
first-gated-M-cycle flag, the HBlank-DMA gate, the deferred divider clear
(the interconnect's five bytes) and the LCD half-dot count (the PPU's). Any
v38 state an older stream does not set keeps the fresh machine's value; no
older stream holds a run-ahead step or its rises, so those two stay 0.

**Interconnect span** (right after IE; from v30 IE follows the cart bus byte
and its `u64` stamp):

| Versions | Bytes | Layout (byte: width, meaning) |
|---|---|---|
| v1 | 8 + 0-3 | 0: `u8` second-half IF bits; 1: `u8` second-half STAT bit (line-0 OAM rise); 2, 3, 4: `opt<u8>` OAM/VRAM unblock, palette unblock, FF41 mode-bit flip instants; then `u8` acknowledged bit, `u8` M-cycle window, `u8` dot window |
| v2-v18 | 40 + 0-3 | 0: `u8` second-half IF bits; 1: `u8` HALT byte A; 2-9: `u64`, 10-13: `u32`, 14-21: `u64`, 22: `bool`, 23-30: `u64` (clock stamps); 31: `u8` HALT byte B; 32: `u8` second-half STAT bit; 33-: the three `opt<u8>` instants; then `u8` acknowledged bit, `u8` M-cycle window, `u8` dot window, `u8` latched squash |
| v19-v27 | 39 + 0-3 | v2-v18 without byte 32: the instants start at byte 32 |
| v28-v35 | 40 + 0-3 | v19-v27 with byte 32 the pending divider clear (`u8`); the instants start at byte 33. The last v35 writer leaves the first and third instants absent; the palette unblock instant stays live through v35 |
| v36-v37 | 7 | 0: second-half IF bits; 1: HALT byte A; 2: HALT byte B; 3: pending divider clear; 4: acknowledged bit; 5: M-cycle window; 6: dot window |

The option fields make the span's length depend on its content: a reader
walks the three tags, it never skips a fixed count. Meanings, and what a v38
reader sets:

| Field | Meaning | v38 |
|---|---|---|
| second-half IF bits | the IF bits the last M-cycle raised in its second half (the timer's reload, and on the DMG the line-start OAM pulse and a second-half mode-0 rise; on CGB every STAT and VBlank rise of the M-cycle), which that M-cycle's halted check did not see. Rewritten at the start of every M-cycle's tick, before any check reads it, so dead at an instruction boundary | nothing |
| second-half STAT bit (v1-v18) | the STAT bit a line-0 OAM rise set in the last M-cycle's second half, hidden from that M-cycle's interrupt sample | nothing |
| HALT byte A | v2-v5: a mode-0 halt-wake hold count of the alternative clock mode (0 in the default one). v6-v24 and early v25: 0 (nothing sets it). Late v25-v37 (DMG only; 0 on CGB): the HALT-entry IF snapshot, `0x80` OR the IF bits standing when the core clock gated at the end of `P`; the next halted check (`P+1`) wakes only on those bits | v25-v37: the first-gated flag = byte ≠ 0. On CGB the flag is redundant with `L` (a bit that rose in `P+1` waits a cycle anyway), so 0 there is exact. v2-v24: nothing |
| HALT byte B | v2-v5: a one-shot LY back-date (dots) after a mode-0 halt wake, alternative clock mode only. v6-v24 and early v25: 0. Late v25-v37 (CGB): the HBlank-DMA gate, in M-cycle ends: set to 2 by a HALT that did not hold with IME = 0 (an interrupt pending), and from v27 to 1 at the end of a switch's pause; stepped down at each M-cycle's end; the M-cycle that starts with it at 1 takes no HBlank trigger | v25-v37: the gate = byte. v2-v24: nothing |
| clock stamps (v2-v35) | the earlier engine's deferred-commit clock: an acknowledge deadline, a wake skew, the machine T-cycle, a VRAM-DMA request flag at a deferred write, a mode-0 wake-visibility deadline | nothing |
| pending divider clear (v28-v37) | M-cycles until the divider clear of a switch taken with an interrupt pending (no pause); stepped at each M-cycle's end, the clear on reaching 0 | the deferred clear = byte |
| the three instants (v1-v35) | the eighth of the last M-cycle at which the OAM/VRAM block, the palette block and the FF41 mode bits flipped at mode 3's end; absent when none flipped in it. Reset at every M-cycle's start | nothing (walk the tags) |
| acknowledged bit, windows | the bit the last acknowledge cleared and the M-cycles / dots left in which a re-set of it is consumed | nothing (the windows close inside the dispatch's step) |
| latched squash (v2-v35) | the timer/serial squash of the earlier engine's deferred M-cycle; 0 in the default clock | nothing |

"Dead at an instruction boundary" is measured as well as read off the code:
over 20 001 step boundaries of the `halt_gate` fixture ROM on the v18 and the
v37 build, no acknowledge window and no IF-group halt flag was open, and the
second-half IF bits were set at 115 of them, none of 100 tested changing what
the build does in the next 2000 steps when zeroed in the stream.

In v2-v5 the two clock-mode flags (interconnect, before the double-speed flag,
and PPU) say whether the alternative clock wrote the stamps and HALT bytes; the
v38 reader drops them either way. A HALT byte that only a v2-v5 stream in
the alternative clock made non-zero is carried unchanged by later builds that
loaded it (nothing rewrote HALT byte B before v25), which is why v2-v24 are
dropped, not converted.

**PPU block.** Three places, after the LCD-enabled byte, the line (`u8`)
and the line dot:

| Versions | After the line dot (`u16`) | After the pending-IF byte | After the LYC line (`bool`) |
|---|---|---|---|
| v1 | nothing | `bool` late STAT flag, `bool` IF-group halt flag, then the line-rendered flag, the mode-0 source flag, a retired mode-0 dot flag, `bool` mode-0 halt flag, then the three access flags | (no LYC line; the mode-0 halt flag sits as listed) |
| v2-v4 | `u8` half-dot phase, `u16` retired, `u8` count, `u16` retired | `bool` late STAT flag, `bool` IF-group halt flag | `bool` ×2 clock-mode flags, `bool` mode-0 halt flag |
| v5 | as v2-v4 | as v2-v4 | `bool` ×2 (a clock-mode flag, the eager-value flag), `bool` mode-0 halt flag |
| v6-v18 | as v2-v4 | as v2-v4 | `bool` mode-0 halt flag |
| v19-v35 | as v2-v4 | `bool` IF-group halt flag | `bool` mode-0 halt flag |
| v36-v37 | `u8` half-dot phase, `u8` count | `bool` IF-group halt flag | `bool` mode-0 halt flag |

- **Count:** the LCD alignment count, mod 8: +2 per dot with the LCD on, 0 at
  the LCD enable, +4 after every switching pause; leaving double speed with
  the LCD off moves the CPU 6 half-dots when it reads 4, else 2. v38: the LCD
  half-dot count = byte AND 7, v2-v37 (v1 has none: fresh value). The
  half-dot phase before it is 0 at every instruction boundary.
- **IF-group halt flag:** the STAT bit the PPU's last dot raised was a
  second-half rise (DMG halt-late mask). **Mode-0 halt flag:** that bit came
  from the mode-0 rise. The interconnect drains both on every completed dot,
  so both are 0 at an instruction boundary. v38: skip; mind that in v2-v5 the
  mode-0 flag follows the two clock-mode flags.
- **Late STAT flag (v1-v18):** not this plan's (already skipped).

**Today's reader against these layouts** (v38 at `4851c9e7`):

- Interconnect: v1 reads none of its 8-11 bytes; v2-v35 skip a fixed 40
  (v19-v27: 39) bytes where the span holds 40-43 (39-42), so a state with an
  instant present reads the OAM DMA portion and everything after it 1-3 bytes
  early; v25-v35 drop the snapshot, the gate and the divider clear; v36-v37
  drop the snapshot.
- PPU, v2-v35: 3 bytes skipped where the count is 1, so the bytes up to the
  pending-IF byte read 2 late; the IF-group flag, not skipped, leaves the
  rest 1 late up to the LYC line, where the unskipped mode-0 flag realigns
  it; the count is dropped. v1: neither flag is read, the block ends 2 bytes
  short.

Fixtures: `crates/slopgb-core/tests/savestate_fixtures/irq/` (its README
lists them and what a loader test checks). Each `sensitive=yes` field there
changes, when zeroed in the stream, what the build that wrote it does in the
next 2000 steps.

### Open

- Task 2 (fable recommended, not attempted): deriving `A`, `W` and `L` as one
  instant per family from the rows; the implementation states each per
  family as the rows bracket it.
- Task 8 (the LCD-off test ROM), task 9's 500-instant cross-version measure,
  task 10 (default flip is moot: no port remains; `docs/hardware-state/
  cpu-interrupts.md` still describes the port).
- The `v37` save-state fixtures are a stand-in (see the save-state doc).
- `tests/savestate_migration.rs` fails on the `v01` / `v02f` fixtures inside
  the APU's v1 output-queue read, before this plan's spans; not caused here.
