#!/usr/bin/env python3
"""sweeplast.py model frames 'T:REG=VAL ...' lo hi: move the last write by lo..hi-1 machine
cycles; for each offset print whether ours and the oracle's PCM34/PCM12/NR52 differ (first
differing record after the write, and this tree's noise state at its last NR43 write)."""
import sys, os, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
from concurrent.futures import ThreadPoolExecutor
model, F, spec, lo, hi = sys.argv[1], int(sys.argv[2]), sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
ds = bool(os.environ.get('DS'))
ws = parse(spec)

def case(off):
    w2 = ws[:-1] + [(ws[-1][0] + off, ws[-1][1], ws[-1][2])]
    rom = build(w2, ds)
    e = subprocess.run([L, rom, model, str(F)], capture_output=True, text=True,
                       env=dict(os.environ, SLOPGB_NOISE_DEBUG='1')).stderr
    st = ([l for l in e.splitlines() if l.startswith('NR43')] or [''])[-1]
    x, y = both(rom, model, F)
    n = 0
    for i, m in enumerate(y):
        if m[1] == 'w' and m[2] == 0xFF00 | w2[n][1] and m[3] == w2[n][2]:
            if n == len(w2) - 1: w = i; break
            n += 1
    d = next((i for i in range(w, min(len(x), len(y))) if x[i][0] != y[i][0]), None)
    return off, None if d is None else d - w, st

with ThreadPoolExecutor(os.cpu_count() // 2) as ex:
    for off, d, st in ex.map(case, range(lo, hi)):
        print(f'{off:4} {"same" if d is None else f"diff@{d}":10} {st}')
