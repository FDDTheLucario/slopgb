#!/usr/bin/env python3
"""sel.py model [news...]: which counter bits make an NR43 write clock the LFSR (CPU CGB C,
single speed). Channel 4 runs with NR43 = $00 (r = 0: one count per machine cycle, the LFSR
shifting on every odd count); NR43 = new (r = 0) is written when this tree's counter reads `c`,
then NR43 = $00 again 8 cycles later. The oracle's PCM34 after the second write shows the whole
LFSR; it is matched against this tree's LFSR at the first write run forward with 0 or 1 shifts
(7-bit style, as the write clocks) at each write. Prints the shift count of the first write
per (select, counter bit): 1, 0, '?' (ambiguous) or 'x' (no match)."""
import sys, os, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
from nsim_core import shift, run
from concurrent.futures import ThreadPoolExecutor
model = sys.argv[1]
news = [int(x, 16) for x in sys.argv[2:]] or [s << 4 for s in range(14)]
GAP = 8
OLD = os.environ.get("OLD", "00")

def ours_state(rom, idx):
    e = subprocess.run([L, rom, model, '2'], capture_output=True, text=True,
                       env=dict(os.environ, SLOPGB_NOISE_DEBUG='1')).stderr
    ln = [l for l in e.splitlines() if l.startswith('NR43')][idx].split()
    return int(ln[3], 16), int(ln[5]), int(ln[9], 16)

def probe(args):
    new, c = args
    at = c + 1 + int(os.environ.get("CAL", "0")) + (16384 if c < 16 else 0)  # the 14-bit counter wraps
    spec = f"100:FF21=F0 200:FF22={OLD} 300:FF23=80 {300 + at}:FF22={new:02X} {300 + at + GAP}:FF22=00"
    ws = parse(spec); rom = build(ws, False, tail=200)
    cc, dv, lfsr = ours_state(rom, -2)
    if cc != c: return new, c, f'?c{cc:X}'
    z = mlines(O, rom, model, 2); n = 0
    for i, m in enumerate(z):
        if m[1] == 'w' and m[2] == 0xFF00 | ws[n][1] and m[3] == ws[n][2]:
            if n == len(ws) - 1: w = i; break
            n += 1
    orc = ''.join('1' if z[k][0][8] >> 4 else '0' for k in range(w + 1, w + 120))
    hits = set()
    for a in (0, 1):
        l = lfsr
        for _ in range(a): l = shift(l, model == 'cgb' or new & 8)
        # the GAP cycles under the new select: counts happen, a rise of bit s shifts
        s = new >> 4; cnt = cc
        for _ in range(GAP):
            o = cnt; cnt = (cnt + 1) & 0x3FFF
            if s < 14 and (cnt & ~o) >> s & 1: l = shift(l, new & 8)
        for b in ([1] if cnt & 0x181 else [0]) if os.environ.get("PIN") else (0, 1):
            l2 = l
            for _ in range(b): l2 = shift(l2, model == 'cgb')
            if run(cnt, 2, l2, 0x00, 119, model == 'cgb') == orc: hits.add((a, b))
    firsts = {a for a, b in hits}
    v = 'x' if not firsts else ('?' if len(firsts) > 1 else str(firsts.pop()))
    return new, c, v

cs = [1 << k for k in range(14)]
with ThreadPoolExecutor(os.cpu_count()) as ex:
    res = list(ex.map(probe, [(n, c) for n in news for c in cs]))
print('new  bit: ' + ' '.join(f'{k:>2}' for k in range(14)))
for n in news:
    print(f'{n:02X}       ' + ' '.join(f'{v:>2}' for nn, c, v in res if nn == n))
