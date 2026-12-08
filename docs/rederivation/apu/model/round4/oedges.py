#!/usr/bin/env python3
"""Helpers: build a ROM from 'T:REG=VAL ...' (seq.py's syntax) and return one side's column
changes after write number `ref` (default the last), as [(offset, value)]."""
import sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'round3'))
from probe import *
import hashlib, threading

def parse(spec):
    ws = []
    for tok in spec.split():
        t, rv = tok.split(':'); r, v = rv.split('=')
        ws.append((int(t), int(r, 16) & 0xFF, int(v, 16)))
    return ws

def build(ws, ds=False, tail=3000):
    a = Asm(); t = 0
    if ds: a.switch()
    for (tt, r, v) in ws:
        gap = tt - t - 5
        assert gap >= 0, (tt, t)
        a.delay(gap).wr(r, v); t = tt
    a.nop(tail)
    r = a.rom(True); h = hashlib.md5(r).hexdigest()[:12]
    p = os.path.join(D, h + '.gb')
    if not os.path.exists(p):  # written whole, then renamed: parallel runs share files
        tmp = f'{p}.{os.getpid()}.{threading.get_ident()}'
        open(tmp, 'wb').write(r); os.replace(tmp, p)
    return p

def changes(binary, spec, model, frames, col=7, ref=None, ds=False):
    ws = parse(spec)
    rom = build(ws, ds)
    z = mlines(binary, rom, model, frames)
    ref = len(ws) - 1 if ref is None else ref
    n = 0; w = None
    for i, m in enumerate(z):
        if m[1] == 'w' and m[2] == 0xFF00 | ws[n][1] and m[3] == ws[n][2]:
            if n == ref: w = i; break
            n += 1
    return [(k - w, z[k][0][col]) for k in range(w + 1, len(z)) if z[k][0][col] != z[k - 1][0][col]]
