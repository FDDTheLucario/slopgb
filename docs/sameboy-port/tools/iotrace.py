#!/usr/bin/env python3
"""Collapsed I/O trace of a test ROM's kernel, on the CPU clock.

Wraps the `probe_iotrace` example: poll loops collapse to their last read
(`x<count>`), and each access is printed with the dots elapsed since the last
interrupt vector fetch (`i+k`) or LCD-enable write (`e+k`) — the `k` that
docs/hardware-state/line-start-timeline.md places every rung with.

    cargo build --release -p slopgb-core --example probe_iotrace
    python3 iotrace.py <dmg|cgb> [-n MAX_EVENTS] [-k] rom...

`-k` prints the kernel only: from just before the first interrupt/HALT to the
print routine's LCD-off write. Token format:
    <R|W><reg>[x<polls>]@<t>(<i|e>+<k>)/<mcycle dots>=<value>[<our ly>:<our dot>]
The value and `[ly:dot]` are this emulator's answer, not evidence; `t`, `k`
and the M-cycle length are the CPU-side instants.
"""
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
PROBE = os.environ.get('PROBE', os.path.join(REPO, 'target', 'release', 'examples', 'probe_iotrace'))


def trace(rom, model, frames=16, maxev=400000):
    out = subprocess.run([PROBE, rom, model, str(frames), str(maxev)], capture_output=True, text=True).stdout
    ev = []
    for line in out.splitlines():
        f = line.split()
        if f[0] in 'RWrw':
            t, ml, ly, dot = int(f[1]), int(f[2]), int(f[6]), int(f[7])
            # The probe reports the scan position at the access M-cycle's end.
            dot -= ml
            if dot < 0:
                dot += 456
                ly = (ly - 1) % 154
            ev.append(dict(k=f[0], t=t, ml=ml, a=f[3], v=f[4], pc=f[5], ly=ly, dot=dot))
        elif f[0] == 'IRQ':
            ev.append(dict(k='IRQ', vec=f[1], t=int(f[2]), tisr=int(f[3])))
        elif f[0] in ('HALT', 'WAKE'):
            ev.append(dict(k=f[0], t=int(f[1])))
        elif f[0] == 'STOP':
            ev.append(dict(k='STOP', t=int(f[1]), t1=int(f[2]), ds=f[3]))
        elif f[0] == 'RES':
            ev.append(dict(k='RES', v=f[1:]))
    return ev


def collapse(ev):
    out = []
    for e in ev:
        if out and e['k'] in 'Rr' and out[-1]['k'] == e['k'] and out[-1].get('pc') == e['pc'] and out[-1]['a'] == e['a']:
            out[-1] = dict(e, n=out[-1].get('n', 1) + 1)
        else:
            out.append(e)
    return out


def fmt(ev):
    s, anchor, tag = [], None, ''
    for e in ev:
        k = e['k']
        if k == 'IRQ':
            anchor, tag = e['tisr'], 'i'
            s.append(f"IRQ{e['vec']}@{e['t']}/isr{e['tisr']}")
        elif k in ('HALT', 'WAKE'):
            s.append(f"{k}@{e['t']}")
        elif k == 'STOP':
            s.append(f"STOP@{e['t']}..{e['t1']}{e['ds']}")
        elif k == 'RES':
            s.append('RES=' + ','.join(e['v']))
        else:
            if k == 'W' and e['a'] == 'FF40' and int(e['v'], 16) & 0x80:
                anchor, tag = e['t'], 'e'
            rel = f"({tag}+{e['t'] - anchor})" if anchor is not None else ''
            n = f"x{e['n']}" if e.get('n') else ''
            s.append(f"{k}{e['a'][2:]}{n}@{e['t']}{rel}/{e['ml']}={e['v']}[{e['ly']}:{e['dot']}]")
    return ' '.join(s)


def kernel(ev):
    i0 = next((i for i, e in enumerate(ev) if e['k'] in ('IRQ', 'HALT')), 0)
    i1 = next((i for i, e in enumerate(ev)
               if i > i0 and e['k'] == 'W' and e['a'] == 'FF40' and not int(e['v'], 16) & 0x80), len(ev))
    return ev[max(0, i0 - 6):i1]


if __name__ == '__main__':
    args = sys.argv[1:]
    model, n, kern = args.pop(0), 40, False
    while args and args[0] in ('-n', '-k'):
        if args.pop(0) == '-n':
            n = int(args.pop(0))
        else:
            kern = True
    for rom in args:
        ev = collapse(trace(rom, model))
        if kern:
            ev = kernel(ev)
        print(os.path.basename(rom).rsplit('.', 1)[0], '::', fmt(ev[:n]))
