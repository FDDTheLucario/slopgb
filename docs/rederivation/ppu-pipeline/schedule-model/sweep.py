import sys, glob, os, re
from cmp import score, load_png
from model import DEF, DMG, CGB
from ext import extract, place
from dump import ROMS as R
def rows(pattern):
    """yield (rom, model, png) for image rows under pattern"""
    for rom in sorted(glob.glob(R + pattern, recursive=True)):
        if not rom.endswith(('.gbc', '.gb')): continue
        stem = rom.rsplit('.', 1)[0]
        for tag, model in (('_dmg08.png', 'dmg'), ('_cgb04c.png', 'cgb'), ('_dmg_blob.png', 'dmg'), ('_cgb_c.png', 'cgb')):
            if os.path.exists(stem + tag):
                yield rom, model, stem + tag
def writes(rom, model):
    st = extract(rom, model)
    seen = {}
    for (t, ml, a, v) in st['events']:
        ln, p = place(st, t, ml)
        ly = ln % 154
        if 1 <= ly <= 143: seen[(p, a, v)] = 1
    by = {}
    for (p, a, v) in sorted(seen): by.setdefault((p, a), []).append(v)
    return ' '.join(('%02X=%02X@%d' % (a & 0xFF, vs[0], p)) if len(vs) == 1 else ('%02X=*@%d' % (a & 0xFF, p)) for (p, a), vs in sorted(by.items()))
if __name__ == '__main__':
    pat = sys.argv[1]
    base = {'dmg': dict(DMG), 'cgb': dict(CGB)}
    sweepk = None
    for kv in sys.argv[2:]:
        if kv.startswith('sweep='): sweepk = kv[6:].split(','); continue
        m, kv2 = kv.split(':'); k, v = kv2.split('=')
        for mm in (['dmg', 'cgb'] if m == '*' else [m]): base[mm][k] = int(v)
    lines = [0, 1, 2, 77, 143] if not os.environ.get('ALL') else range(144)
    for rom, model, png in rows(pat):
        P = dict(base[model])
        name = rom[len(R):]
        if sweepk:
            res = []
            for k in sweepk:
                ok = []
                for dv in range(-3, 4):
                    Q = dict(P); Q[k] = P[k] + dv
                    bad, mp, inj, img = score(rom, model, Q, png, lines=lines)
                    if not bad: ok.append(Q[k])
                res.append('%s∈%s' % (k, ok))
            print(name, model, ' '.join(res), '|', writes(rom, model))
        else:
            bad, mp, inj, img = score(rom, model, P, png, lines=lines)
            bl = sorted(set(l for l, x in bad))
            print('%-60s %s bad=%d lines=%s %s' % (name, model, len(bad), (bl[:3] + ['..'] + bl[-1:]) if len(bl) > 4 else bl, '' if not bad else writes(rom, model)))
