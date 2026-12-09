import sys
from cmp import *
from model import DMG, CGB
def show(rom, model, lines, P=None, png=None, width=160):
    cgb = model == 'cgb'
    st = extract(rom, model)
    P = P or dict(CGB if cgb else DMG)
    dbg = {}
    img = render(st, P, cgb, lines, cgbmode=(cgb and rom.endswith('.gbc')), debug=dbg)
    png = load_png(png or (rom.rsplit('.', 1)[0] + ('_cgb04c.png' if cgb else '_dmg08.png')))
    cols = {}
    def ch(c):
        if c not in cols: cols[c] = 'abcdefghijklmnopqrstuvwxyz'[len(cols)]
        return cols[c]
    bad, mp, inj = compare(img, png, lines)
    print('bad', len(bad), 'inj', inj)
    for i, ly in enumerate(lines):
        a = ''.join(ch(mp[k]) for k in img[i]); b = ''.join(ch(c) for c in png[ly])
        print('%3d M %s' % (ly, a[:width])); print('    R %s' % b[:width])
        print('      ' + ''.join('^' if x != y else ' ' for x, y in zip(a, b))[:width])
        print('   ', [e for e in dbg[ly][0] if e[1] != 'map'][:6], [e[:6] for e in dbg[ly][0] if e[1] == 'map'][:5], 'end', dbg[ly][1])
if __name__ == '__main__':
    P = None
    rom, model = sys.argv[1], sys.argv[2]
    lines = [int(x) for x in sys.argv[3].split(',')]
    P = dict(CGB if model == 'cgb' else DMG)
    for kv in sys.argv[4:]:
        k, v = kv.split('='); P[k] = int(v)
    show(rom, model, lines, P)
