#!/usr/bin/env python3
"""Drive the oracle (run only) and turn its --dump output into per-machine-cycle records.

Each record: T (the oracle's T-cycle count at the end of the machine cycle), ml (its length in
T-cycles), the CPU's access that cycle (k: r / w / -, a, v) and DIV, NR52, PCM12, PCM34 as the
oracle shows them after the cycle. A speed-switch `stop` step is one record with k = 'STOP'.
"""
import subprocess, sys, os
O = os.path.expanduser('~/.cache/slopgb-oracle/obs_trace')
def records(rom, model, frames):
    """yield (Tend, mlen, rec10bytes, kind, addr, val, ds) for each M-cycle"""
    prevT = 0
    from concurrent.futures import ThreadPoolExecutor
    def one(f): return subprocess.run([O, rom, model, str(f+1), '--dump', str(f)], capture_output=True, text=True).stdout.splitlines()
    ex = ThreadPoolExecutor(max_workers=min(frames, os.cpu_count() or 4))
    def chunks():
        for c0 in range(0, frames, 24):
            for o in list(ex.map(one, range(c0, min(frames, c0+24)))): yield o
    for out in chunks():
        pend = []; cur = None
        def flush():
            nonlocal prevT
            if cur is None: return
            T, ds = cur
            n = len(pend)
            if n:
                span = T - prevT
                ml = span // n if span % n == 0 else None
                for i,(rec,k,a,v) in enumerate(pend):
                    te = T - (n-1-i)*ml if ml else None
                    yield (te, ml, rec, k, a, v, ds, T, span, n)
            prevT = T
        for ln in out:
            if ln.startswith('M '):
                p = ln.split()
                pend.append((bytes.fromhex(p[1]), p[2], int(p[3],16), int(p[4],16)))
            elif ln.startswith('S '):
                yield from flush()
                b = bytes.fromhex(ln[2:])
                cur = (int.from_bytes(b[17:25], 'little'), b[16])
                pend = []
        yield from flush()
def trace(rom, model, frames):
    """list of dict per M-cycle; STOP steps appear as one dict kind='STOP' with t0,t1,n,ds"""
    out = []; instop = None
    for te, ml, rec, k, a, v, ds, T, span, n in records(rom, model, frames):
        if te is None:
            if instop != T:
                instop = T
                out.append(dict(k='STOP', t0=T-span, T=T, span=span, n=n, ds=ds))
            continue
        out.append(dict(k=k, T=te, ml=ml, a=a, v=v, div=rec[0], nr52=rec[6], p12=rec[7], p34=rec[8], ds=ds))
    return out

def trace_iter(rom, model, frames):
    instop = None
    for te, ml, rec, k, a, v, ds, T, span, n in records(rom, model, frames):
        if te is None:
            if instop != T:
                instop = T
                yield dict(k='STOP', t0=T-span, T=T, span=span, n=n, ds=ds)
            continue
        yield dict(k=k, T=te, ml=ml, a=a, v=v, div=rec[0], nr52=rec[6], p12=rec[7], p34=rec[8], ds=ds)
