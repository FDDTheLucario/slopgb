import sys; sys.path.insert(0, '.')
from oedges import *
from concurrent.futures import ThreadPoolExecutor
P = '100:FF26=00 110:FF26=80 '
B = '120:FF12=F0 130:FF11=C0 140:FF13=00 150:FF10=11 '
R = lambda t: f' {t}:FF10=00 {t + 10}:FF14=84'
cases = {
 'S3 restart kill, increase': P + B + '300:FF14=86' + R(20000),
 'S1 restart kill, subtract': P + B + '300:FF14=86 400:FF10=19' + R(20000),
 'S5 tick kill, increase':   P + B + '300:FF14=85' + R(30000),
 'S6 = S5 no power cycle':   B + '300:FF14=85' + R(30000),
 'S7 = S3 no power cycle':   B + '300:FF14=86' + R(20000),
}
def run(a):
    name, spec, model = a
    return name, model, [changes(b, spec, model, 3, col=7)[:1] for b in (L, O)]
with ThreadPoolExecutor(15) as ex:
    for name, model, (x, y) in ex.map(run, [(n, s, m) for n, s in cases.items() for m in ('cgbe', 'agb', 'cgb')]):
        f = lambda c: f'{0x800 - (c[0][0] - 2) & 0xFF:02X}' if c else '-'
        print(f'{name:28} {model:5} ours {x} low {f(x)} orcl {y} low {f(y)}' + ('' if x == y else '  DIFF'))
