"""bracket.py <model> <speed> <patterns,comma> <param,param,...> [lines=a:b] [k=v ...]
For each parameter, move it by -2..+2 from the schedule's value (others fixed) and list the rows whose
reference picture the model no longer draws."""
import sys, os
from joint import group_rows
from cmp import score
from model import DMG, CGB
def short(r): return os.path.basename(os.path.dirname(r)) + '/' + os.path.basename(r).rsplit('.', 1)[0]
def main():
    model, speed, pats, params = sys.argv[1], sys.argv[2], sys.argv[3].split(','), sys.argv[4].split(',')
    base = dict(CGB if model == 'cgb' else DMG)
    lines = list(range(0, 24)) + [77, 143]
    for kv in sys.argv[5:]:
        k, v = kv.split('=')
        if k == 'lines':
            a, b = v.split(':'); lines = list(range(int(a), int(b)))
        else: base[k] = int(v)
    rws = group_rows(pats, model, speed)
    def fails(P):
        return [short(r[0]) for r in rws if score(r[0], r[1], P, r[2], lines=lines)[0]]
    f0 = fails(base)
    print('%s %s: %d rows; schedule fails: %s' % (model, speed, len(rws), f0))
    for k in params:
        for dv in (-2, -1, 1, 2):
            P = dict(base); P[k] = base[k] + dv
            f = [x for x in fails(P) if x not in f0]
            print('  %-8s %+d (=%d): %d fail %s' % (k, dv, P[k], len(f), ' '.join(f[:4]) + (' …' if len(f) > 4 else '')))
main()
