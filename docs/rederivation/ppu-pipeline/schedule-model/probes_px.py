import itertools, sys, os
from dump import WORK
from mkrom import *
from sweep import writes
import oprobe
from model import DMG, CGB
solid = bytes([0xFF, 0xFF] * 8)
t4 = bytes([0xFF, 0x00] * 8); t5 = bytes([0x00, 0xFF] * 8)
OBJP = bytes([0xFF, 0x7F, 0x1F, 0x00, 0xE0, 0x03, 0x00, 0x7C])
def run(name, model, ds, oam, wr, grid, lcdc=0x93, extra=()):
    ns = at([w[0] for w in wr], ds)
    p = build(os.path.join(WORK, 'probes', '%s_%s_%s.gbc') % (name, model, 'ds' if ds else 'ss'), cgbflag=0x80 if model == 'cgb' else 0, ds=ds, lcdc=lcdc,
              blocks=std_blocks() + [(0x8030, solid), (0x8040, t4), (0x8050, t5)] + list(extra), oam=oam, bgpal=GREY, objpal=OBJP,
              io=[(0x47, 0xE4), (0x48, 0xE4)], writes=[(n, w[1], w[2]) for n, w in zip(ns, wr)])
    keys = list(grid)
    ok = []
    for combo in itertools.product(*[grid[k] for k in keys]):
        P = dict(CGB if model == 'cgb' else DMG); P.update(zip(keys, combo))
        if not oprobe.diff(p, model, P, lines=LINES): ok.append(combo)
    print('%-10s %s %s | %s | oracle = model for %s in %s' % (name, model, 'ds' if ds else 'ss', writes(p, model), keys, ok))
LINES = range(0, 80, 2)
only = [a for a in sys.argv[1:] if a.startswith('only=')]
which = sys.argv[1:]
for model, ds in (('cgb', True), ('cgb', False), ('dmg', False)):
    if only and only[0] != 'only=%s%s' % (model, 'ds' if ds else 'ss'): continue
    o = 1 if ds else 0
    if 'l1' in which:
        for pw in ((141, 171), (143, 173)) if ds else ((142, 174),):
            oam = b''.join(bytes([16 + 8 * i, 40 + i, 3, 0]) for i in range(10))
            run('l1px%d' % pw[0], model, ds, oam, [(pw[0], 0x40, 0x91), (pw[1], 0x40, 0x93)], dict(l1px=[0, 1, 2, 3, 4]))
    if 'l0' in which and model == 'cgb':
        for pw in ((141, 171), (143, 173)) if ds else ((142, 174),):
            oam = b''.join(bytes([16 + 8 * i, 40 + i, 3, 0x80]) for i in range(10))
            run('l0_%d' % pw[0], model, ds, oam, [(pw[0], 0x40, 0x92), (pw[1], 0x40, 0x93)], dict(l0=[0, 1, 2, 3, 4]))
    if 'l2' in which:
        for pw in ((133, 163), (135, 165), (137, 167)) if ds else ((134, 166), (138, 170)):
            oam = b''.join(bytes([16 + 8 * i, 43 + i, 5, 0]) for i in range(10))
            run('l2_%d' % pw[0], model, ds, oam, [(pw[0], 0x40, 0x97), (pw[1], 0x40, 0x93)], dict(obj_lo=[1, 2, 3, 4, 5], obj_hi=[3, 4, 5, 6, 7]))
