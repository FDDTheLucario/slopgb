import sys; sys.path.insert(0, '.')
from oedges import *
base = '24223:FF26=68 26397:FF26=F8 63405:FF10=CC 65008:FF12=3C 100000:FF11=C0 102755:FF14=B4'
# kill by overflow first: freq 7FF, NR10=11 (pace1 inc step1), NR12=F0, trigger -> overflow at restart calc
kill = '10000:FF10=11 10100:FF12=F0 10200:FF13=FF 10300:FF14=87 '
for name, spec in [('kill+cycle', kill + base), ('cycle-only', base),
                   ('kill no cycle', kill + '63405:FF10=CC 65008:FF12=3C 100000:FF11=C0 102755:FF14=B4')]:
    for m in ('cgbe', 'agb', 'cgb'):
        print(name, m, 'orcl', changes(O, spec, m, 7)[:2], 'ours', changes(L, spec, m, 7)[:2])
