import sys, os; sys.path.insert(0, '.')
from oedges import *
from concurrent.futures import ThreadPoolExecutor
model = sys.argv[1]; step = int(sys.argv[2]); retrig = sys.argv[3] == '1'
def case(d):
    pre = '100:FF26=00 110:FF26=80 120:FF12=F0 130:FF13=00 '
    if retrig: pre += '140:FF14=80 '   # running channel, NR10 = 0
    spec = pre + f'{300 + d}:FF10={0x10 | step:02X} 320:FF14=87'.replace(f'{300+d}:FF10', f'{150}:FF10')
    spec = pre + f'150:FF10={0x10 | step:02X} {300 + d}:FF14=87'
    r = []
    for b in (L, O):
        ch = changes(b, spec, model, 4, col=6, ds=True)
        r.append(next((k for k, v in ch if not v & 1), None))
    return d, r
with ThreadPoolExecutor(os.cpu_count()) as ex:
    for d, (a, b) in ex.map(case, range(0, 8)):
        print(f'trig+{d}: ours kill {a} oracle {b}' + ('' if a == b else '  DIFF'))
