#!/usr/bin/env python3
"""rdiv.py model old new d0 d1: for NR43 = new written d cycles after a trigger with NR43 = old,
on a write whose cycle counted (this tree's debug line says so), find the divider values (2 MHz
cycles to the next count) that make this tree's PCM34 equal the oracle's (a temporary
SLOPGB_FORCE_DIV override in Noise::write_nr43). Env DS=1, M2=1 pass through."""
import sys, os, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
from concurrent.futures import ThreadPoolExecutor
model, old, new, d0, d1 = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
ds = bool(os.environ.get('DS')); F = '4' if ds else '2'
def col(b, rom, env=None):
    p = subprocess.run([b, rom, model, F, '--dump', '0'], capture_output=True, text=True, env=env)
    out = []
    for f in range(int(F)):
        o = subprocess.run([b, rom, model, str(f + 1), '--dump', str(f)], capture_output=True, text=True, env=env).stdout
        out += [ln.split()[1][16:18] for ln in o.splitlines() if ln.startswith('M ')]
    return out, p.stderr
def case(d):
    T = int(os.environ.get('TRIG', '300')); rom = build(parse(f'100:FF21=F0 200:FF22={old} {T}:FF23=80 {T + d}:FF22={new}'), ds, tail=600)
    orc, _ = col(O, rom)
    mine, e = col(L, rom, dict(os.environ, SLOPGB_NOISE_DEBUG='1'))
    st = [l for l in e.splitlines() if l.startswith('NR43')][-1]
    if 'counted false' in st: return d, st, 'n/a', mine == orc
    hits = [n for n in range(1, 40) if col(L, rom, dict(os.environ, SLOPGB_FORCE_DIV=str(n)))[0] == orc]
    return d, st, hits, mine == orc
with ThreadPoolExecutor(os.cpu_count()) as ex:
    for d, st, hits, same in ex.map(case, range(d0, d1)):
        print(d, st.split('phase')[1].strip(), 'counted' if hits != 'n/a' else '', 'same' if same else 'DIFF', hits)
