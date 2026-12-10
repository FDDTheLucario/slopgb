#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Oracle probes for the CGB tile-select read (docs/rederivation/carryover.md, S3).

Writes a 32 KiB CGB-mode ROM: maps $9800 with `even`/`odd` tiles by column,
fills tile rows $8550 = lo $11 / hi $22 ($8000-area tile $55), $8D50 = $44 / $88
(tile $D5, the same bytes in both modes), $9550 = $EE / $77 ($9000-area tile
$55) and $8010 = $3C / $C3 (object tile 1), puts one object per 8-line band
(Y 16 + 8i, X 8 + 5i, `obj` = 1 enables them), sets distinct BG and OBJ palette
0 colours, then on every line: HALT on the STAT mode-2 source (IME 0),
SCX = (LY >> 4) & 7, a 0-15 NOP sled by LY & 15, then LCDC = `first` and,
five M-cycles later, `base` again (LCDC.1 follows `obj` in both).

    python3 -I tile_sel_probes.py out.gb even odd obj base first
    ~/.cache/slopgb-oracle/obs_trace out.gb cgb 6

The probes run on 2026-12-10: setD5 (D5 D5 1 81 91), set55D5 (55 D5 1 81 91),
clr55D5 (55 D5 1 91 81), clrD5 (D5 D5 1 91 81), setD5_noobj and
set55D5_noobj (obj 0). This tree's `obs_trace` matched the oracle on all of
them on cgb (setD5, clrD5, set55D5 also on cgbe and agb). Each alternative
differed in the framebuffer: storing by address line A12 instead of by the
step's mode, a set on a tile $80-$FF reading VRAM, both, or dropping the
`< $80` condition on the clear.
"""
import sys

out, te, to, obj, base, setv = sys.argv[1], int(sys.argv[2],16), int(sys.argv[3],16), int(sys.argv[4]), int(sys.argv[5],16), int(sys.argv[6],16)
code = bytearray(); labels = {}; fix = []
def e(*b): code.extend(b)
def lab(n): labels[n] = 0x150 + len(code)
def jr(op, n): e(op, 0); fix.append((len(code)-1, n, 'rel'))
def ab(op, n): e(op, 0, 0); fix.append((len(code)-2, n, 'abs'))
e(0xF3, 0x31, 0xFE, 0xFF)
lab('vbl'); e(0xF0, 0x44, 0xFE, 0x90); jr(0x20, 'vbl')
e(0xAF, 0xE0, 0x40)                       # LCD off
def fill(addr, count, val):               # ld hl,addr; ld bc,count; loop ld a,val; ld (hl+),a; dec bc; ld a,b; or c; jr nz
    e(0x21, addr & 0xFF, addr >> 8, 0x01, count & 0xFF, count >> 8)
    n = 'f%d' % len(code); lab(n); e(0x3E, val, 0x22, 0x0B, 0x78, 0xB1); jr(0x20, n)
e(0x3E, 1, 0xE0, 0x4F); fill(0x9800, 0x800, 0); e(0xAF, 0xE0, 0x4F)   # bank-1 maps: attr 0
# map 9800: even/odd tiles
e(0x21, 0x00, 0x98, 0x01, 0x00, 0x02)
lab('m'); e(0x3E, te, 0x22, 0x3E, to, 0x22, 0x0B, 0x78, 0xB1); jr(0x20, 'm')
def tile(addr, lo, hi):
    e(0x21, addr & 0xFF, addr >> 8, 0x06, 8)
    n = 't%d' % len(code); lab(n); e(0x3E, lo, 0x22, 0x3E, hi, 0x22, 0x05); jr(0x20, n)
tile(0x8550, 0x11, 0x22)   # $8000-area tile $55
tile(0x8D50, 0x44, 0x88)   # shared tile $D5
tile(0x9550, 0xEE, 0x77)   # $9000-area tile $55
tile(0x8010, 0x3C, 0xC3)   # object tile 1
fill(0xFE00, 0xA0, 0)
# objects: i in 0..18: Y=16+8i, X=8+5i, tile 1, attr 0
for i in range(18):
    a = 0xFE00 + 4*i
    e(0x21, a & 0xFF, a >> 8, 0x3E, 16+8*i, 0x22, 0x3E, (8+5*i) & 0xFF, 0x22, 0x3E, 1, 0x22, 0x3E, 0, 0x22)
# palettes
e(0x3E, 0x80, 0xE0, 0x68)
for b in (0xFF,0x7F,0x1F,0x00,0xE0,0x03,0x00,0x00): e(0x3E, b, 0xE0, 0x69)
e(0x3E, 0x80, 0xE0, 0x6A)
for b in (0xFF,0x7F,0x00,0x7C,0x1F,0x7C,0x00,0x00): e(0x3E, b, 0xE0, 0x6B)
e(0x3E, 0x20, 0xE0, 0x41, 0x3E, 0x02, 0xE0, 0xFF)
e(0x3E, base | (2 if obj else 0), 0xE0, 0x40)
lab('main'); e(0xAF, 0xE0, 0x0F, 0x76, 0x00, 0xF0, 0x44, 0x47, 0xCB, 0x3F, 0xCB, 0x3F, 0xCB, 0x3F, 0xCB, 0x3F, 0xE6, 0x07, 0xE0, 0x43,
              0x78, 0xE6, 0x0F, 0x4F, 0x06, 0x00)
ab(0x21, 'sled'); e(0x09, 0xE9)
lab('sled'); e(*([0x00]*16))
o = 2 if obj else 0
e(0x3E, setv | o, 0xE0, 0x40, 0x3E, base | o, 0xE0, 0x40); ab(0xC3, 'main')
for pos, n, kind in fix:
    t = labels[n]
    if kind == 'rel':
        d = t - (0x150 + pos + 1); assert -128 <= d < 128; code[pos] = d & 0xFF
    else:
        code[pos] = t & 0xFF; code[pos+1] = t >> 8
rom = bytearray(0x8000)
rom[0x100:0x104] = bytes([0x00, 0xC3, 0x50, 0x01]); rom[0x143] = 0x80
rom[0x150:0x150+len(code)] = code
open(out, 'wb').write(rom)
print(out, len(code))
