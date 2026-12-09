#!/usr/bin/env python3
"""romdiff.py rom model frames: first differing M record of a ROM on both sides, with context."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
rom, model, F = sys.argv[1], sys.argv[2], int(sys.argv[3])
x, y = both(rom, model, F)
i = next((i for i in range(min(len(x), len(y))) if x[i][0] != y[i][0]), None)
print('first diff record', i)
if i is not None:
    for k in range(i - 4, i + 6): print(k, x[k][0].hex(), y[k][0].hex(), x[k][1:])
    ws = [k for k in range(i) if y[k][1] == 'w' and y[k][2] >> 8 == 0xFF and 0x10 <= y[k][2] & 0xFF <= 0x26 or y[k][1] == 'w' and y[k][2] == 0xFF04]
    print('apu writes before:', [(k, f'{y[k][2]:04X}={y[k][3]:02X}') for k in ws[-8:]])
