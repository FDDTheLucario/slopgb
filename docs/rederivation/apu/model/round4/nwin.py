#!/usr/bin/env python3
"""nwin.py model frames 'T:REG=VAL ...' [before] [after] [ref]: PCM34 high nibble (channel 4) on
both sides per M-cycle from `before` cycles before write `ref` (default the last) to `after`
cycles past it, as '.' for 0 and the hex digit otherwise."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
model, F, spec = sys.argv[1], int(sys.argv[2]), sys.argv[3]
bef = int(sys.argv[4]) if len(sys.argv) > 4 else 10
aft = int(sys.argv[5]) if len(sys.argv) > 5 else 60
ws = parse(spec); ref = int(sys.argv[6]) if len(sys.argv) > 6 else len(ws) - 1
rom = build(ws, bool(os.environ.get('DS')))
col = int(os.environ.get('COL', '8')); sh = 4 if col == 8 else 0
for nm, b in (('ours', L), ('orcl', O)):
    z = mlines(b, rom, model, F); n = 0
    for i, m in enumerate(z):
        if m[1] == 'w' and m[2] == 0xFF00 | ws[n][1] and m[3] == ws[n][2]:
            if n == ref: w = i; break
            n += 1
    s = ''.join('.' if (z[k][0][col] >> sh) & 15 == 0 else f'{(z[k][0][col] >> sh) & 15:X}' for k in range(w - bef, w + aft))
    print(nm, s)
print('     ' + ''.join('|' if k == 0 else (str((k // 10) % 10) if k % 10 == 0 else ' ') for k in range(-bef, aft)))
