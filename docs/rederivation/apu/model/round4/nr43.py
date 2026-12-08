#!/usr/bin/env python3
"""nr43.py model old new D0 D1 [pre...]: channel 4 (NR42 = $F0) triggered with NR43 = old, then
NR43 = new written D machine cycles after the trigger, for D in D0..D1-1. For each D, print
whether ours and the oracle differ and both output strings (PCM34 high nibble != 0 as 1, per
machine cycle) from 4 cycles before the write to 76 after. Extra 'T:REG=VAL' tokens in `pre`
are written before the trigger (T < 300). Env DS=1: double speed. TRIG=t moves the trigger."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
from concurrent.futures import ThreadPoolExecutor
model, old, new = sys.argv[1], int(sys.argv[2], 16), int(sys.argv[3], 16)
d0, d1 = int(sys.argv[4]), int(sys.argv[5])
pre = ' '.join(sys.argv[6:])
trig = int(os.environ.get('TRIG', '300'))
ds = bool(os.environ.get('DS'))
B, A = 4, int(os.environ.get('AFTER', '76'))

def outs(b, d):
    spec = f'100:FF21=F0 200:FF22={old:02X} {pre} {trig}:FF23=80 {trig + d}:FF22={new:02X}'
    ws = parse(spec); rom = build(ws, ds, tail=400)
    z = mlines(b, rom, model, 1 if not ds else 4); n = 0
    for i, m in enumerate(z):
        if m[1] == 'w' and m[2] == 0xFF00 | ws[n][1] and m[3] == ws[n][2]:
            if n == len(ws) - 1: w = i; break
            n += 1
    return ''.join('1' if z[k][0][8] >> 4 else '0' for k in range(w - B, w + A))

def case(d):
    return d, outs(L, d), outs(O, d)

with ThreadPoolExecutor(os.cpu_count()) as ex:
    res = list(ex.map(case, range(d0, d1)))
for d, a, b in res:
    if a == b:
        print(f'{d:5} same {a}')
    else:
        i = next(k for k in range(len(a)) if a[k] != b[k])
        print(f'{d:5} DIFF ours {a}\n      @{i - B:<3} orcl {b}')
