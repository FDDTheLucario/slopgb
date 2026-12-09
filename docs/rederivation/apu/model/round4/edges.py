#!/usr/bin/env python3
"""edges.py model frames 'T:REG=VAL ...' [col] [ref] : like seq.py, but print every change of
column `col` (default 7, PCM12) on both sides as (M-cycle offset from write number `ref`,
default the last write) : value, ours then the oracle, and the first offset where they differ."""
import sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'round3'))
from probe import *
model = sys.argv[1]; F = int(sys.argv[2]); ws = []
for tok in sys.argv[3].split():
    t, rv = tok.split(':'); r, v = rv.split('=')
    ws.append((int(t), int(r, 16) & 0xFF, int(v, 16)))
col = int(sys.argv[4]) if len(sys.argv) > 4 else 7
ref = int(sys.argv[5]) if len(sys.argv) > 5 else len(ws) - 1
a = Asm(); t = 0
if os.environ.get('DS'): a.switch()
for (tt, r, v) in ws:
    gap = tt - t - 5
    assert gap >= 0, (tt, t)
    a.delay(gap).wr(r, v); t = tt
a.nop(int(os.environ.get('TAIL', '3000')))
rom = save(a)
x, y = both(rom, model, F)
def wr_index(z, k):
    n = 0
    for i, m in enumerate(z):
        if m[1] == 'w' and (m[2] & 0xFF) == ws[n][1] and m[2] >> 8 == 0xFF and m[3] == ws[n][2]:
            if n == k: return i
            n += 1
    raise SystemExit('write not found')
w = wr_index(y, ref)
lim = int(os.environ.get('N', '40'))
for nm, z in (('ours', x), ('orcl', y)):
    ch = [(k - w, z[k][0][col]) for k in range(1, len(z)) if z[k][0][col] != z[k - 1][0][col] and k > w - int(os.environ.get('BEFORE', '0'))]
    print(nm, ' '.join(f'{k}:{v:02X}' for k, v in ch[:lim]))
i = next((i for i in range(min(len(x), len(y))) if x[i][0] != y[i][0]), None)
print('first differing record at', None if i is None else i - w, rom)
