#!/usr/bin/env python3
"""winbat.py [models...]: the pulse reload window battery. Channel 1 triggered at period $700
(NR14 cases: $600), a period write (NR13 = $80 / NR14 = $07) at each machine cycle from 3 before
to 3 after the second tick; single speed, double speed after a switch, and double speed with the
APU powered on after the switch. Prints, per case, the offsets where ours and the oracle differ."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
from concurrent.futures import ThreadPoolExecutor
models = sys.argv[1:] or ['cgbe', 'agb', 'cgb']
def first_ticks(b, spec, model, ds):
    return changes(b, spec, model, 2, col=7, ref=-1 if False else None, ds=ds)
def case(a):
    try:
        return case1(a)
    except Exception as e:
        return a, f'ERR {e}'
def case1(a):
    model, reg, mode, d = a
    ds = mode != 'ss'
    pre = '50:FF26=00 60:FF26=80 ' if mode == 'ds-on' else ''
    init, val = ('87', 'FF13=80') if reg == 'nr13' else ('86', 'FF14=07')
    # the second tick: from the first rise (period $700: 512 DS / 256 SS cycles per tick)
    spec0 = f'{pre}100:FF11=80 110:FF12=F0 120:FF13=00 300:FF14={init}'
    ref = 5 if pre else 3
    t1 = changes(O, spec0, model, 2, col=7, ref=ref, ds=ds)[0][0]
    per = (2048 - (0x700 if reg == 'nr13' else 0x600)) * (2 if ds else 1)
    at = t1 + per + d
    spec = f'{spec0} {300 + at}:{val}'
    r = [changes(b, spec, model, 2, col=7, ref=ref, ds=ds)[:5] for b in (L, O)]
    return a, r[0] == r[1]
cases = [(m, r, mo, d) for m in models for r in ('nr13', 'nr14') for mo in ('ss', 'ds', 'ds-on') for d in range(-4, 4)]
with ThreadPoolExecutor(os.cpu_count()) as ex:
    res = list(ex.map(case, cases))
for m in models:
    for r in ('nr13', 'nr14'):
        for mo in ('ss', 'ds', 'ds-on'):
            bad = [a[3] if ok is False else (a[3], ok) for a, ok in res if a[:3] == (m, r, mo) and ok is not True]
            print(f'{m:5} {r} {mo:6} differ at {bad}')
