#!/usr/bin/env python3
"""fsweep.py model frames 'T:REG=VAL ...' lo hi [idx]: move write number idx (default the last)
by lo..hi-1 machine cycles and compare the two sides' frame lines (the raw-audio hash on the
DMG); print this tree's debug lines (SLOPGB_NOISE_DEBUG) for each offset."""
import sys, os, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
from concurrent.futures import ThreadPoolExecutor
model, F, spec, lo, hi = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
ws = parse(spec); idx = int(sys.argv[6]) if len(sys.argv) > 6 else len(ws) - 1
def fl(b, rom, env=None):
    p = subprocess.run([b, rom, model, F], capture_output=True, text=True, env=env)
    return [l for l in p.stdout.splitlines() if l.startswith('F ')], p.stderr
def case(off):
    w2 = list(ws); w2[idx] = (ws[idx][0] + off, ws[idx][1], ws[idx][2])
    rom = build(w2, bool(os.environ.get('DS')))
    a, e = fl(L, rom, dict(os.environ, SLOPGB_NOISE_DEBUG='1')); b, _ = fl(O, rom)
    return off, a == b, [l for l in e.splitlines() if l.startswith(('NR', 'NRx2'))]
with ThreadPoolExecutor(os.cpu_count() // 2) as ex:
    for off, same, dbg in ex.map(case, range(lo, hi)):
        print(f'{off:5} {"same" if same else "DIFF"} ' + ' | '.join(dbg))
