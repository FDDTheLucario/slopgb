#!/usr/bin/env python3
"""Decode an NR43 write on CPU CGB C, single speed: this tree's noise state at the write (from
SLOPGB_NOISE_DEBUG, a temporary eprintln in Noise::write_nr43) is run forward in Python under
candidate write actions, and the actions whose PCM34 string equals the oracle's are printed.

nsim.py model old new d0 d1 [pre...]  (same program as nr43.py)"""
import sys, os, subprocess, itertools
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
from concurrent.futures import ThreadPoolExecutor
model, old, new = sys.argv[1], int(sys.argv[2], 16), int(sys.argv[3], 16)
d0, d1 = int(sys.argv[4]), int(sys.argv[5]); pre = ' '.join(sys.argv[6:])
B, A = 4, 76

def shift(l, narrow):
    bit = ~(l ^ (l >> 1)) & 1
    l = (l >> 1) | (bit << 14)
    if narrow: l = (l & ~0x40) | (bit << 6)
    return l

def run(c, dv, lfsr, reg, n):
    """n machine cycles after the write: 2 edges each, then a read (rise hidden 1 cycle)."""
    out = []; since = 9
    r = reg & 7; period = 2 if r == 0 else 4 * r; s = reg >> 4
    for _ in range(n):
        for _ in range(2):
            since += 1
            dv -= 1
            if dv == 0:
                dv = period
                o = c; c = (c + 1) & 0x3FFF
                if s < 14 and (c & ~o) >> s & 1:
                    was = lfsr & 1; lfsr = shift(lfsr, reg & 8)
                    if not was and lfsr & 1: since = 0
        out.append('1' if lfsr & 1 and since >= 2 else '0')
    return ''.join(out)

def state(d):
    spec = f'100:FF21=F0 200:FF22={old:02X} {pre} 300:FF23=80 {300 + d}:FF22={new:02X}'
    ws = parse(spec); rom = build(ws, False, tail=400)
    e = subprocess.run([L, rom, model, '1'], capture_output=True, text=True,
                       env=dict(os.environ, SLOPGB_NOISE_DEBUG='1')).stderr
    ln = [l for l in e.splitlines() if l.startswith('NR43')][-1].split()
    z = mlines(O, rom, model, 1); n = 0
    for i, m in enumerate(z):
        if m[1] == 'w' and m[2] == 0xFF00 | ws[n][1] and m[3] == ws[n][2]:
            if n == len(ws) - 1: w = i; break
            n += 1
    orc = ''.join('1' if z[k][0][8] >> 4 else '0' for k in range(w + 1, w + A))
    return d, int(ln[3], 16), int(ln[5]), int(ln[9], 16), orc

def candidates(c, dv, lfsr):
    """(name, counter, divider, lfsr) after the write."""
    fb = ~(lfsr ^ (lfsr >> 1)) & 1
    for ns in range(3):
        l = lfsr
        for _ in range(ns): l = shift(l, old & 8)
        for extra, l2 in (('', l), ('+b7fb', (l & ~0x80) | (fb << 7)), ('+b7=1', l | 0x80),
                          ('+b6fb', (l & ~0x40) | (fb << 6))):
            for cname, c2 in (('', c), ('c&~1', c & ~1), ('c|1', c | 1), ('c-1', c - 1), ('c+1', c + 1)):
                for dname, dv2 in (('', dv), ('dv1', 1), ('dv3', 3), ('dv4', 4)):
                    yield f'{ns}sh{extra} {cname} {dname}'.strip(), c2 & 0x3FFF, dv2, l2

with ThreadPoolExecutor(os.cpu_count()) as ex:
    rows = list(ex.map(state, range(d0, d1)))
for d, c, dv, lfsr, orc in rows:
    ok = [n for n, c2, dv2, l2 in candidates(c, dv, lfsr) if run(c2, dv2, l2, new, A - 1) == orc]
    plain = [n for n in ok if ' ' not in n]
    kinds = sorted({n.split()[0] for n in ok})
    print(d, f'c {c:04X} lfsr {lfsr:04X}', ('plain ' + ','.join(plain)) if plain else '', 'any ' + ','.join(kinds) if ok else 'NONE ' + orc)
