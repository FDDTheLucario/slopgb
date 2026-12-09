#!/usr/bin/env python3
"""pdiff.py model frames 'T:REG=VAL ...' [col] [shift]: every machine cycle where a PCM nibble
differs between this tree and the oracle (double speed with DS=1): index, ours, oracle, and the
values 3 cycles either side on the oracle."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from oedges import *
model, F, spec = sys.argv[1], int(sys.argv[2]), sys.argv[3]
col = int(sys.argv[4]) if len(sys.argv) > 4 else 7
sh = int(sys.argv[5]) if len(sys.argv) > 5 else 4
rom = build(parse(spec), bool(os.environ.get('DS')), tail=20)
x, y = both(rom, model, F)
a = [(m[0][col] >> sh) & 15 for m in x]; b = [(m[0][col] >> sh) & 15 for m in y]
d = [i for i in range(min(len(a), len(b))) if a[i] != b[i]]
print(len(d), 'differ')
for i in d[:30]:
    print(i, f'ours {a[i]:X} orcl {b[i]:X}  orcl around', ''.join(f'{v:X}' for v in b[i - 3:i + 4]))
