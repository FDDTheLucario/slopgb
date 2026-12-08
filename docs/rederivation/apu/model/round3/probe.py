#!/usr/bin/env python3
"""Probe helpers: build a ROM with probe_rom.Asm, run ours and the oracle dumping frames 0..F-1,
return per-M-cycle records after a marker write."""
import subprocess, sys, os, hashlib
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from probe_rom import Asm
from concurrent.futures import ThreadPoolExecutor
O = os.path.expanduser('~/.cache/slopgb-oracle/obs_trace')
L = os.path.expanduser('~/rederive/apu-impl/target/debug/examples/obs_trace')
D = os.path.join(os.environ.get('TMPDIR', '/tmp'), 'probes'); os.makedirs(D, exist_ok=True)
def mlines(b, rom, model, frames):
    out = []
    for f in range(frames):
        o = subprocess.run([b, rom, model, str(f + 1), '--dump', str(f)], capture_output=True, text=True).stdout
        for ln in o.splitlines():
            if ln.startswith('M '):
                p = ln.split(); out.append((bytes.fromhex(p[1]), p[2], int(p[3], 16), int(p[4], 16)))
    return out
def save(asm, cgb=True):
    r = asm.rom(cgb); h = hashlib.md5(r).hexdigest()[:12]
    p = os.path.join(D, h + '.gb'); open(p, 'wb').write(r); return p
def both(rom, model, frames=1):
    return mlines(L, rom, model, frames), mlines(O, rom, model, frames)
def after(ms, addr, val=None, nth=0, n=64, col=8):
    """column `col` of the n records starting with the nth write to addr (value val if given)"""
    k = 0
    for i, (rec, kind, a, v) in enumerate(ms):
        if kind == 'w' and a == addr and (val is None or v == val):
            if k == nth: return [r[0][col] for r in ms[i:i + n]]
            k += 1
    return None
def pmap(fn, items):
    with ThreadPoolExecutor(os.cpu_count()) as ex: return list(ex.map(fn, items))
