#!/usr/bin/env python3
"""recheck.py file.txt [frames]: rerun each shrunk program a *_min.txt lists (its ROM path is
the line's last field) on ours and the oracle; print the seeds that still differ."""
import sys, os, subprocess
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'round3'))
from probe import O, L
F = sys.argv[2] if len(sys.argv) > 2 else '24'
rows = [l.split() for l in open(sys.argv[1]) if ' kept ' in l]
def fl(b, rom, model): return [l for l in subprocess.run([b, rom, model, F], capture_output=True, text=True).stdout.splitlines() if l.startswith('F ')]
def case(r):
    model, seed, rom = r[0], r[1], r[-1]
    return model, seed, fl(L, rom, model) == fl(O, rom, model)
res = list(ThreadPoolExecutor(os.cpu_count()).map(case, rows))
bad = [f'{m}:{s}' for m, s, ok in res if not ok]
print(sys.argv[1], 'still differ', len(bad), 'of', len(res), ' '.join(bad))
