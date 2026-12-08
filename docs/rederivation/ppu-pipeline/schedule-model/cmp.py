import sys, os
from PIL import Image
from ext import extract
from model import render, DEF, DMG, CGB
_PNG = {}
def load_png(path):
    if path in _PNG: return _PNG[path]
    im = Image.open(path).convert('RGB')
    d = list(im.getdata())
    _PNG[path] = [d[y * 160:(y + 1) * 160] for y in range(144)]
    return _PNG[path]
def compare(img, png, lines=range(144)):
    """consistent-mapping compare; returns (nbad, badlist[(ly, x)])"""
    # mapping key->rgb by majority
    from collections import Counter, defaultdict
    cnt = defaultdict(Counter)
    for i, ly in enumerate(lines):
        for x in range(160):
            cnt[img[i][x]][png[ly][x]] += 1
    mp = {k: c.most_common(1)[0][0] for k, c in cnt.items()}
    # mapping must be injective to be meaningful; report
    bad = []
    for i, ly in enumerate(lines):
        for x in range(160):
            if mp[img[i][x]] != png[ly][x]: bad.append((ly, x))
    inj = len(set(mp.values())) == len(mp)
    return bad, mp, inj
def score(rom, model, P, png=None, frame=None, lines=range(144)):
    st = extract(rom, model, frame)
    cgb = model.startswith('cgb')
    if png is None:
        png = rom.rsplit('.', 1)[0] + ('_cgb04c.png' if cgb else '_dmg08.png')
    img = render(st, P, cgb, lines, cgbmode=(cgb and rom.endswith('.gbc')))
    bad, mp, inj = compare(img, load_png(png), lines)
    return bad, mp, inj, img
if __name__ == '__main__':
    rom, model = sys.argv[1], sys.argv[2]
    P = dict(CGB if model == 'cgb' else DMG)
    for kv in sys.argv[3:]:
        k, v = kv.split('='); P[k] = int(v)
    bad, mp, inj, img = score(rom, model, P)
    print(len(bad), 'bad; injective', inj, mp)
    from collections import Counter
    c = Counter(ly for ly, x in bad)
    for ly in sorted(c)[:6]:
        print(ly, sorted(x for l, x in bad if l == ly)[:40])
