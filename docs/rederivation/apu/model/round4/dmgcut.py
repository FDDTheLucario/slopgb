#!/usr/bin/env python3
"""dmgcut.py model frames 'T:FFrr=vv ...': rebuild the ROM (seq.py style, DMG header), then bisect the
smallest M-cycle C at which an extra NR52=00 write makes ours and the oracle F lines differ.
Prints C - last kept T (first differing audio M-cycle)."""
import sys, os, subprocess, hashlib
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from probe_rom import Asm
from concurrent.futures import ThreadPoolExecutor
O = os.path.expanduser('~/.cache/slopgb-oracle/obs_trace')
L = os.path.expanduser('~/rederive/apu-impl/target/debug/examples/obs_trace')
D = os.path.join(os.environ.get('TMPDIR', '/tmp'), 'dmgcut'); os.makedirs(D, exist_ok=True)
model, F0 = sys.argv[1], int(sys.argv[2])
ws = []
for tok in sys.argv[3].split():
    t, rv = tok.split(':'); r, v = rv.split('=')
    ws.append((int(t), int(r, 16) & 0xFF, int(v, 16)))
FM = 17556  # M-cycles per frame
F = max(F0, ws[-1][0] // FM + 4)
ex = ThreadPoolExecutor(2)
def build(shift, cut=None):
    a = Asm(); t = 0
    for (tt, r, v) in ws:
        a.delay(tt + shift - t - 5).wr(r, v); t = tt + shift
    if cut is not None: a.delay(cut + shift - t - 5).wr(0x26, 0)
    a.nop(3000)
    rom = a.rom(cgb=False)
    p = os.path.join(D, hashlib.md5(rom).hexdigest()[:12] + '.gb'); open(p, 'wb').write(rom); return p
def fl(b, rom):
    return [l for l in subprocess.run([b, rom, model, str(F)], capture_output=True, text=True).stdout.splitlines() if l.startswith('F ')]
def differs(shift, cut=None):
    rom = build(shift, cut); x, y = ex.map(lambda b: fl(b, rom), [L, O]); return x != y
for shift in (0, -1, -2, -3):
    if differs(shift): break
else:
    print(model, sys.argv[2], 'NOREPRO', sys.argv[3]); sys.exit()
last = ws[-1][0]; lo = last + 5; hi = F * FM - 3000  # lo: earliest legal cut
if not differs(shift, hi): print(model, sys.argv[2], 'shift', shift, 'cut at end does not differ', sys.argv[3]); sys.exit()
if differs(shift, lo): hi = lo
while lo < hi:
    mid = (lo + hi) // 2
    if differs(shift, mid): hi = mid
    else: lo = mid + 1
print(model, sys.argv[2], 'shift', shift, 'C', hi, 'dC', hi - last, 'last', last, sys.argv[3])
