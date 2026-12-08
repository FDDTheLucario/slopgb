#!/usr/bin/env python3
"""seq.py model frames 'T:REG=VAL ...' [col=7] : build a ROM that writes REG=VAL at (approximately)
M-cycle T (ascending), then compare ours vs oracle (first differing M-cycle after the first write,
printing that column's values around it)."""
import sys, os; sys.path.insert(0, os.path.dirname(__file__))
from probe import *
model = sys.argv[1]; F = int(sys.argv[2]); ws = []
for tok in sys.argv[3].split():
    t, rv = tok.split(':'); r, v = rv.split('=')
    ws.append((int(t), int(r, 16) & 0xFF, int(v, 16)))
col = int(sys.argv[4]) if len(sys.argv) > 4 else 7
a = Asm(); t = 0
if os.environ.get('DS'): a.switch()
for (tt, r, v) in ws:
    gap = tt - t - 5
    assert gap >= 0, (tt, t)
    a.delay(gap).wr(r, v); t = tt
a.nop(3000)
rom = save(a)
x, y = both(rom, model, F)
i = next((i for i in range(min(len(x), len(y))) if x[i] != y[i]), None)
if i is None: print('identical', rom); sys.exit()
# index of first write
w0 = next(k for k, m in enumerate(y) if m[1] == 'w' and m[2] == 0xFF00 | ws[0][1] and m[3] == ws[0][2])
names = 'DIV TIMA IF STAT LY H5 NR52 P12 P34 IE'.split()
print(f'first diff at M {i - w0} after the first write ({rom})',
      ', '.join(f'{n} {p:02X}/{q:02X}' for n, p, q in zip(names, x[i][0], y[i][0]) if p != q))
s = lambda v: ' '.join(f'{c:02X}' for c in v)
print('ours', s([m[0][col] for m in x[i - 8:i + 24]])); print('orcl', s([m[0][col] for m in y[i - 8:i + 24]]))
if os.environ.get('EDGES'):
    for nm, z in (('ours', x), ('orcl', y)):
        ch = [(k - w0, z[k - 1][0][col], z[k][0][col]) for k in range(w0 + 1, len(z)) if z[k][0][col] != z[k - 1][0][col]]
        print(nm, ' '.join(f'{k}:{b:02X}' for k, a, b in ch[:int(os.environ['EDGES'])]))
