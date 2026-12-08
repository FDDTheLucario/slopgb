#!/usr/bin/env python3
"""Random programs around a sweep clock, model against oracle.

  random_sweep.py <models,comma> <kinds: trig,nr10,nr13> <seed lo> <seed hi> [ds]
"""
import random, sys
from probe_rom import Asm
from oracle_trace import trace
from apu_model import Apu
def gen(seed, kinds, ds=False):
    r = random.Random(seed)
    nr10 = r.choice((0x10,0x11,0x12,0x17,0x19,0x1F,0x21,0x27,0x00,0x07,0x71))
    F = r.choice((0x7F0,0x7FF,0x7E0,0x7C1,0x787,0x71C,0x700,0x7AA))
    a = Asm()
    if ds: a.switch().nop(r.randrange(2))
    a.sta(0x04).nop(r.randrange(2) if ds else 0).wr(0x26,0).wr(0x26,0x80).wr(0x10,nr10).wr(0x11,0x80).wr(0x12,0xF0).wr(0x13,F&0xFF).wr(0x14,0x80|(F>>8))
    used = 5*6 + 5 + 0  # M-cycles after the DIV write so far (approx; exact value does not matter)
    a.delay((12288 if ds else 6144) - used - r.randrange(4, 40))
    for i in range(r.randrange(1, 6)):
        k = r.choice(kinds)
        if k == 'nr10': a.wr(0x10, r.choice((0x00,0x10,0x11,0x17,0x18,0x1F,0x27,0x07,0x08,0x71,0x79)))
        elif k == 'trig': a.wr(0x14, 0x87)
        elif k == 'nr13': a.wr(0x13, r.choice((0xF0,0xFF,0x00,0x55)))
        elif k == 'nr14': a.wr(0x14, r.choice((7,3,4,0)))
        a.nop(r.randrange(0, 12))
    a.delay((16384 if ds else 8192) + 300)
    return a
if __name__ == '__main__':
    models = sys.argv[1].split(','); kinds = sys.argv[2].split(','); lo, hi = int(sys.argv[3]), int(sys.argv[4]); ds = len(sys.argv) > 5
    tot = 0
    for seed in range(lo, hi):
        gen(seed, kinds, ds).save('rsw.gbc')
        for m in models:
            t = trace('rsw.gbc', m, 5 if ds else 3)
            bad, n, first = Apu(m).check(t, verbose=1, pcm_mask=0x0F if m != 'dmg' else 0)
            if bad: tot += 1; print(seed, m, bad, first)
    print('runs with mismatch:', tot, 'of', (hi-lo)*len(models))
