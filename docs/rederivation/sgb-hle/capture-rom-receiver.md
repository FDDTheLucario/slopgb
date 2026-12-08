# Capture ROM spec: the packet receiver's malformed-packet gaps

The gaps (`docs/rederivation/sgb-hle.md`, Evidence map): where a stop bit of
1 goes, where a restart cuts a packet, and the single-packet `$F1` family.
Today the oracle (`oracle-probes.tsv`) is the only reference; this ROM
measures the same rows on a real Super Game Boy.

## Hardware and capture

An SGB or SGB2 (note which), a flash cart, and either a capture card on the
SNES video output or a photograph per case. The cart header is unlocked
(`$146 = $03`, `$14B = $33`, checksums fixed). Record the console revision
and region (SGB-R / SGB-N board; the 50 Hz and 60 Hz units differ in clock).

## ROM

One 32 KiB cart, assembled with rgbds. The screen is one tile repeated over
the whole map, each pixel row holding shades 0, 0, 1, 1, 2, 2, 3, 3, with
BGP `$E4` and LCDC `$91`, so every cell shows all four colours of its
palette.

Cases are chosen from a table; Up and Down step the case number shown as
digits on screen, A runs it, B resets the SGB state. A run is:

1. `PRE`: PAL01 and PAL23 with four distinct palettes (so any later
   palette change is visible), packets sent as Pan Docs
   the SGB command packet page describes: start `w:00,30`, per bit `w:10,30` for 1
   and `w:20,30` for 0, LSB first, stop `w:20,30`.
2. The case's packets and raw P1 writes, five M-cycles apart.
3. A probe PAL01' with colours different from `PRE`'s palette 0.
4. Wait four VBlanks, then hold the screen.

The result is read from the colours: PAL01' colours = applied; `PRE`'s =
not applied; an ATTR_BLK's attribute change visible beside it = the
pending command ran.

## Cases

| Case | Sequence after `PRE` | The oracle says | Question |
|---|---|---|---|
| S1 | PAL01' packet with a `1` in the stop slot | not applied (R02) | does a set stop bit discard the packet |
| S2 | PAL01' packet with no stop slot, then a start and a full PAL01' | applied once | no stop slot, no delivery (R21, R31) |
| S3 | `$F1`, `$F3`, `$FB`, `$FD`, `$FF` header (one packet each) then PAL01' | PAL01' applied (A05) | the single-packet rule `(h & $F1) == $F1` |
| S4 | `$F2`, `$FA`, `$E3`, `$D2` header then PAL01' | PAL01' swallowed (A06) | other headers count by length |
| S5 | PAL01' with length 0 | applied on the first packet (A04) | length 0 reads as 1 |
| S6 | 2-packet ATTR_BLK's first packet, then a packet with a `1` stop, then PAL01' | PAL01' alone (A09) | a bad stop drops the pending command |
| S7 | 2-packet ATTR_BLK's first packet, start plus 1 bit, then PAL01' | PAL01' alone (A10, A12) | a restart after at least one bit drops it |
| S8 | 2-packet ATTR_BLK's first packet, then raw `w:20,00,30` (a start while waiting), then PAL01' | PAL01' alone (A17) | a start between packets |
| S9 | PAL01' written `w:10,20,30` where the 34th bit is Data1 then Data0 with no Space between | the packet with that bit dropped (R14) | one level per pulse |
| S10 | PAL01' straight after a stop slot with no Space (R32), then with Space | not applied, then applied | the hold after the stop slot |

S1, S3 and S6 settle the plan's three named gaps; the rest are the oracle's
other receiver rows, cheap to include once the harness exists.

## Result record

Per case: console, revision, the photograph or capture file, and "applied"
or "not applied". A row that differs from the oracle column is a
discrepancy to fix in `joypad.rs` (`Receiver`, `SgbPort`) with a unit test
naming the row.
