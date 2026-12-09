"""Joint parameter sweep: for a group of rows (rom, model, png) find every parameter tuple on a grid
for which the model draws each row's reference picture exactly (on the sampled lines), then report
per parameter the surviving values and, for each neighbouring value, the rows that exclude it."""
import sys, itertools, glob, os
from cmp import load_png, compare
from model import render, DEF, DMG, CGB
from ext import extract, place
from sweep import rows, writes, R

def group_rows(pats, model, speed):
    out = []
    for pat in pats:
        for rom, m, png in rows(pat):
            if m != model: continue
            isds = '_ds' in os.path.basename(rom)
            if (speed == 'ds') != isds: continue
            out.append((rom, m, png))
    return out

def passes(rom, model, png, P, lines, cache={}):
    st = extract(rom, model)
    if png not in cache: cache[png] = load_png(png)
    img = render(st, P, model == 'cgb', lines, cgbmode=(model == 'cgb' and rom.endswith('.gbc')))
    bad, mp, inj = compare(img, cache[png], lines)
    return not bad

def joint(rws, base, grid, lines):
    keys = list(grid)
    surv = []
    fails = {}
    for combo in itertools.product(*[grid[k] for k in keys]):
        P = dict(base); P.update(dict(zip(keys, combo)))
        bad = [r for r in rws if not passes(r[0], r[1], r[2], P, lines)]
        fails[combo] = bad
        if not bad: surv.append(combo)
    return keys, surv, fails

def report(keys, surv, fails, grid, base):
    if not surv:
        print('  NO surviving tuple; best:')
        best = sorted(fails.items(), key=lambda kv: len(kv[1]))[:5]
        for c, b in best: print('   ', dict(zip(keys, c)), len(b), [os.path.basename(x[0]) for x in b][:6])
        return
    for i, k in enumerate(keys):
        vals = sorted(set(c[i] for c in surv))
        print('  %-8s ∈ %s' % (k, vals))
        # neighbours: take a surviving tuple and move k by one step outside
        for nv in (vals[0] - 1, vals[-1] + 1):
            if nv not in grid[k]: continue
            killers = None
            for c in surv:
                c2 = list(c); c2[i] = nv; c2 = tuple(c2)
                kl = set(os.path.basename(os.path.dirname(x[0])) + '/' + os.path.basename(x[0]) for x in fails[c2])
                killers = kl if killers is None else (killers & kl)
            print('     %s=%d excluded by: %s' % (k, nv, sorted(killers)[:8]))

if __name__ == '__main__':
    model, speed = sys.argv[1], sys.argv[2]
    pats = sys.argv[3].split(',')
    base = dict(CGB if model == 'cgb' else DMG); grid = {}
    lines = [0, 1, 2, 77, 143]
    for kv in sys.argv[4:]:
        k, v = kv.split('=')
        if k == 'lines': lines = [int(x) for x in v.split(',')]
        elif ':' in v:
            a, b = v.split(':'); grid[k] = list(range(int(a), int(b) + 1))
        else: base[k] = int(v)
    rws = group_rows(pats, model, speed)
    print(model, speed, len(rws), 'rows', 'lines', lines)
    keys, surv, fails = joint(rws, base, grid, lines)
    report(keys, surv, fails, grid, base)
