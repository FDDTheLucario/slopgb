#!/usr/bin/env python3
"""minim.py model seed [frames]: shrink fuzz program apu_seed<seed>.gbc to a minimal set of writes
that still makes ours differ from the oracle (removed writes become 5 NOPs: timing kept).
Prints the kept writes with their M-cycle offsets from the program start."""
import subprocess, sys, os, hashlib
O = os.path.expanduser('~/.cache/slopgb-oracle/obs_trace')
L = os.path.expanduser('~/rederive/apu-impl/target/debug/examples/obs_trace')
D = os.path.join(os.environ.get('TMPDIR', '/tmp'), 'slopgb-apu-fuzz')
model, seed = sys.argv[1], sys.argv[2]
F = int(sys.argv[3]) if len(sys.argv) > 3 else 24
PFX = os.environ.get('PFX', 'apu')
src = open(os.path.join(D, f'{PFX}_seed{seed}.gbc'), 'rb').read()
p = 0x150; prog = []
head = b''
if PFX == 'ds':
    head = src[0x150:0x156]; p = 0x156
while src[p] != 0x18:
    assert src[p] == 0x06; d = src[p + 1]; p += 5; n = 0
    while src[p] == 0: n += 1; p += 1
    assert src[p] == 0x3E and src[p + 2] == 0xE0
    prog.append((d, n, src[p + 3], src[p + 1])); p += 4
def build(keep):
    b = bytearray(head)
    for i, (d, n, r, v) in enumerate(prog):
        b += bytes([0x06, d, 0x05, 0x20, 0xFD]) + bytes(n)
        b += bytes([0x3E, v, 0xE0, r]) if i in keep else bytes(5)
    b += bytes([0x18, 0xFE])
    rom = bytearray(0x8000); rom[0x100:0x104] = bytes([0, 0xC3, 0x50, 0x01]); rom[0x143] = 0x80
    rom[0x150:0x150 + len(b)] = b
    path = os.path.join(D, 'min_' + hashlib.md5(bytes(rom)).hexdigest()[:10] + '.gbc')
    open(path, 'wb').write(rom); return path
def frames(b, rom):
    return [l for l in subprocess.run([b, rom, model, str(F)], capture_output=True, text=True).stdout.splitlines() if l.startswith('F ')]
from concurrent.futures import ThreadPoolExecutor
ex = ThreadPoolExecutor(2)
def differs(keep):
    rom = build(keep)
    a, b = ex.map(lambda x: frames(x, rom), [L, O])
    return a != b
keep = set(range(len(prog)))
assert differs(keep), 'no difference to start with'
n = 2
while len(keep) >= 2:
    ks = sorted(keep); chunk = max(1, len(ks) // n); done = False
    for i in range(0, len(ks), chunk):
        cand = keep - set(ks[i:i + chunk])
        if cand and differs(cand):
            keep = cand; n = max(n - 1, 2); done = True; break
    if not done:
        if chunk == 1: break
        n = min(len(keep), n * 2)
t = 0; out = []
for i, (d, n, r, v) in enumerate(prog):
    t += 2 + (4 * d - 1 if d else 4 * 256 - 1) + n  # ld b + loop
    t += 2  # ld a,n
    if i in keep: out.append(f'{t + 3}:FF{r:02X}={v:02X}')
    t += 3
print(model, seed, 'kept', len(keep), ' '.join(out), build(keep))
