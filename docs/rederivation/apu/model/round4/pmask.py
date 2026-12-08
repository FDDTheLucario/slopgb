#!/usr/bin/env python3
"""pmask.py model ch reg [frames]: CPU CGB C double-speed PCM12 reads at envelope steps. Channel
`ch` (1 or 2) plays period $7FF, duty 75 %, NRx2 = reg, triggered once after a switch to double
speed; every machine cycle's PCM12 nibble for the channel is read on both sides. Prints each
read that is neither 0 nor the volume the channel settles at in the next cycles (a masked read):
(cycle, volume before, read, volume after), for the oracle and for this tree."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
model, ch, reg = sys.argv[1], int(sys.argv[2]), int(sys.argv[3], 16)
F = int(sys.argv[4]) if len(sys.argv) > 4 else 12
base = 0x10 if ch == 1 else 0x15
PRE = os.environ.get('PRE', '')
spec = f'{PRE} 100:FF{base + 1:02X}=C0 110:FF{base + 2:02X}={reg:02X} 120:FF{base + 3:02X}=FF 130:FF{base + 4:02X}=87'
rom = build(parse(spec), True, tail=20)
sh = 0 if ch == 1 else 4
for nm, b in (('orcl', O), ('ours', L)):
    z = [(m[0][7] >> sh) & 15 for m in mlines(b, rom, model, F)]
    nz = [(i, v) for i, v in enumerate(z) if v]
    runs = []  # (start cycle, value, length) of runs of equal non-zero reads
    for i, v in nz:
        if runs and runs[-1][1] == v: runs[-1][2] += 1
        else: runs.append([i, v, 1])
    print(nm, f'{reg:02X}', ' '.join(f'{a}:{v:X}x{n}' for a, v, n in runs[:60]))
