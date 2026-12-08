# Old save-state formats (ppu-window)

### Frozen save-state layouts (old versions)

Parent-side record (2026-12-08), read off the writers of the last commit of
each version (`docs/ui-state/save-states-and-link.md` § Format versions; v2's
BGB-UI-line variant has v1's layout) and checked by walking every fixture of
`crates/slopgb-core/tests/savestate_fixtures/window/` to the frame buffer
that follows the render block. Encodings: `u8`; `bool` one byte, 0 or 1;
`u16` little-endian. The window bytes of an old stream sit at five places:
the PPU block's head and tail, and three places in the render block.

**PPU block.** The head follows the open-palette dot (`u16`, from v2; in v1
the HBlank-DMA lead flag); the tail follows the double-speed flag:

| Versions | Head | Between head and double-speed flag | Tail |
|---|---|---|---|
| v1 | 3: `bool` sampled WY latch, `u8` lagged WY copy, `u8` dots until the copy catches up | `bool` retired speed-staging flag | `u8` row counter, `bool` carried request |
| v2-v13 | 7: as v1, then `bool` lagged-compare latch, `u8` its line, `u16` its dot | 5 retired STOP bytes, `bool` immediate-compare latch, `bool` cross-line latch, `u8` + `u16` retired VRAM-write line / dot, the staging flag | as v1 |
| v14-v15 | 2: `bool` WY latch, `u8` pending compare | 5 STOP bytes, 3 VRAM-write bytes, the staging flag | as v1 |
| v16-v35 | 4: `bool` WY latch, `u16` the dot it set on, `u8` pending compare (v25 on: the CGB lag) | as v14-v15 | as v1 |
| v36-v37 | 4: as v16-v35 | nothing | as v1 |

**Render block.** After the tile column counter (`u8`), before the prefill
position (`u8`), after it:

| Versions | After the column | Before the prefill position | After it |
|---|---|---|---|
| v1 | 1: `bool` window fetch flag | 4: `bool` line-activation flag, `bool` restart flag, `bool` call-off flag, `bool` comparator on the previous dot | 0 |
| v2-v13 | 1 | 15: the activation, restart and call-off flags, `bool` pre-draw abort, `u16` its dot (retired), `u16` LCDC.5 re-enable dot, `u16` LCDC.5 enable dot (retired), `u16` WX write dot, `u16` SCX write dot, `bool` comparator on the previous dot | 3: `u16` WX match dot, `u8` its SCX |
| v14 | 1 | 15 | 5: v2-v13's, then `u16` WY-catch deadline |
| v15-v24 | 1 | 16: v14's with `bool` LCDC.5-cleared-on-this-line after the re-enable dot | 5 |
| v25-v35 | 2: then `bool` window-end flag | 16 | 5 |
| v36-v37 | 2 | 12: v15-v35's without the two retired `u16` | 4: `u16` WX match dot, `u16` WY-catch deadline |

Meanings, and what a v38 reader sets (anything not named keeps the fresh
machine's value, as the branch's reader does for the whole window today):

| Field | Meaning | v38 |
|---|---|---|
| WY latch (v14-v37) | the frame's window-Y latch (element 1), set by a compare that saw LY = WY with LCDC.5 on, cleared for the next frame | the latch = byte |
| its dot (v16-v37) | the dot of the line the latch set on. From late v25 (the derived clock, default from v26) it reads 0 for a latch set on an earlier line; v16-v25 keep the dot of whatever line set it | the latch's line = the current line; its dot: v26-v37 the byte; v16-v25 the byte when it is not past the current dot, else 0; v14-v15 0 (an earlier line). A 0 dot is seen from dot 2, before any start can use it |
| sampled latch (v1-v13) | the window-Y condition sampled at three points a line (line 0 dot 2, dots 450 / 454 against this LY and the next), plus a live match against the lagged WY copy | the latch = sampled latch OR (v2-v13) the immediate-compare latch; its dot 0. Not exact: the old sample points are not the 4-dot compare cadence, so a state taken between a matching compare and the old engine's next sample differs by that line |
| immediate-compare latch (v2-v13) | sticky, set on the first dot LCDC.5 is on with WY = LY (WY as written), cleared at line 0 | used for the latch, above |
| lagged WY copy, catch-up dots, lagged-compare latch and its line / dot, cross-line latch (v1-v13) | the earlier engine's WY-write lag and its shadow latches | nothing |
| pending compare (v14-v24, and a v25 byte below `0x40`) | half-dots until the extra compare a WY or LCDC write scheduled | nothing (the 4-dot cadence compares again within 8 half-dots) |
| CGB lag (v25-v37: a byte with bit 7 or 6 set) | bit 7: a CGB WY write on its way to the compare, bit 6: an LCDC.5 enable on its way; bits 0-5 the half-dots left. The written WY is the render copy's WY byte (the PPU's own WY byte still holds the old value) | bit 7: the WY write due = (render-copy WY, bits 0-5); bit 6: the LCDC.5 change due = (on, bits 0-5) with the compare's LCDC.5 off; neither: the compare's LCDC.5 = LCDC bit 5 |
| row counter (v1-v37) | the window row counter (element 5): `0xFF` from the frame top, stepped at each window start | the row = byte |
| carried request (v1-v37) | DMG: a WX = 166 match's start request carried past the line end (element 3); the next line's mode 3 starts in the window, the row stepped then | the request = byte. Saved after the line start and before mode 3 (the line's dot below 80), v38's line start already set the window-mode latch and stepped the row: the latch = set, the row = row byte + 1. Saved in the HBlank after the match: the request alone |
| window fetch flag | the fetch in progress reads the window map and row | the fetch-reads-window flag = byte |
| window-end flag (v25-v37) | an LCDC.5 clear reached a window fetch past its first dot: that fetch still draws the window, the next one reads the background | the fetch-returns-to-background flag = byte |
| line-activation flag | the window started on this line (cleared at the line wrap) | with the fetch flag set, mode 3 inside a window: the episode (window-mode latch, started flag) = byte. Its output position, mode-3 dot, tile grid and the pixel counter are in no old stream (for WX ≥ 7 they follow from WX: output position WX − 7, grid 7 − WX); not verified, see below |
| restart flag, call-off flag, pre-draw abort and its dot, re-enable / enable / WX / SCX write dots, LCDC.5-cleared-on-this-line, comparator on the previous dot, WX match dot and its SCX, WY-catch deadline | per-line bookkeeping of the earlier engine, all cleared at the next line start | nothing (one line's mode-3 length and pixels can differ when the state is taken inside mode 3 after such a write) |

**The branch's reader against this** (`ppu/render/window/state.rs`): the byte
counts at all five places match the table for every version. It converts
only v36-v37 (latch, its dot, the row). For v14-v35 it drops the latch, its
dot and the row (the window disappears until the next frame and the rows
restart from `0xFF`); for every version it drops the carried request (the
tail's second byte, "a byte this machine has no use for"), the CGB lag (a WY
write in flight never reaches the compare: the PPU's WY stays the old value
until the program writes WY again), and the in-window mode-3 state.

**Checked** (2026-12-08) by loading every fixture of
`crates/slopgb-core/tests/savestate_fixtures/window/` into this branch's
build, and into a scratch copy of it whose reader applies the v38 column
above for the latch, its dot, the row, the carried request and the CGB lag
(the copy is not kept): with the rules, every v26-v37 `wy_latched*`,
`wx166_*` and `wy_lag_cgb` fixture continues as the old build did, and so
does `v24-wy_latched`; the branch as it is fails all of them except
v36-v37's `wy_latched*`. The `*-win_mode3*` fixtures still fail on the
in-window line (steps 64-512 and the first frame after the load) with those
rules, so the in-window episode needs a conversion of its own, to be checked
against them. v1-v15 and the other v16-v24 fixtures are not a check of the
window bytes: the current engine run natively already differs from those
builds, or the stream lacks fields later versions added.

Fixtures: `crates/slopgb-core/tests/savestate_fixtures/window/` (its README
lists them, what each pins, and what a loader test checks).
