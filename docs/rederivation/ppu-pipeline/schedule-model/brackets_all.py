"""brackets_all.py <out.tsv> <group>... : per consumer offset, the picture rows that exclude the value one
below and one above the schedule's (all other offsets at the schedule's values)."""
import sys, os
from joint import group_rows
from cmp import score
from model import DMG, CGB
MB = 'mealybug-tearoom-tests/ppu/'
SCX = ['gambatte/scx_during_m3/scx_0*/*.gbc', 'gambatte/scx_during_m3/*.gbc', MB + 'm3_scx*.gb']
GROUPS = {
 'scx':  (SCX, ['hunt', 'col', 'dH'], list(range(0, 20))),
 'scy':  (['gambatte/scy/**/*.gbc'], ['scy_map', 'scy_lo', 'scy_hi'], list(range(0, 24)) + [77, 143]),
 'scy_mb': ([MB + 'm3_scy_change*.gb'], ['scy_map', 'scy_lo', 'scy_hi'], list(range(144))),
 'l3':   (['gambatte/bgtilemap/*.gbc'], ['l3'], list(range(0, 24)) + [77, 143]),
 'l3_mb': ([MB + 'm3_lcdc_bg_map_change*.gb'], ['l3'], list(range(144))),
 'l4':   (['gambatte/bgtiledata/*.gbc'], ['l4_lo', 'l4_hi'], list(range(0, 24)) + [77, 143]),
 'l4_mb': ([MB + 'm3_lcdc_tile_sel_change*.gb'], ['l4_lo', 'l4_hi'], list(range(144))),
 'l0':   ([MB + 'm3_lcdc_bg_en_change*.gb'], ['l0', 'px0'], list(range(144))),
 'pal':  ([MB + 'm3_bgp_change*.gb', MB + 'm3_obp0_change.gb'], ['pal', 'obp', 'palor'], list(range(144))),
 'l1':   ([MB + 'm3_lcdc_obj_en_change*.gb'], ['l1', 'l1px'], list(range(144))),
 'l2':   ([MB + 'm3_lcdc_obj_size_change*.gb'], ['l2', 'obj_lo', 'obj_hi'], list(range(144))),
}
def short(r): return os.path.basename(os.path.dirname(r)) + '/' + os.path.basename(r).rsplit('.', 1)[0]
out = open(sys.argv[1], 'a')
for spec in sys.argv[2:]:
    g, model, speed = spec.split(':')
    pats, params, lines = GROUPS[g]
    rws = group_rows(pats, model, speed)
    if not rws: continue
    base = dict(CGB if model == 'cgb' else DMG)
    def fails(P): return [short(r[0]) for r in rws if score(r[0], r[1], P, r[2], lines=lines)[0]]
    f0 = fails(base)
    for k in params:
        if model == 'cgb' and k == 'palor': continue
        res = []
        for dv in (-1, 1):
            P = dict(base); P[k] = base[k] + dv
            res.append(fails(P))
        line = '\t'.join([model, speed, g, k, str(base[k]), str(len(rws)), str(len(f0)),
                          str(len(res[0])), ' '.join(res[0][:3]), str(len(res[1])), ' '.join(res[1][:3])])
        print(line); out.write(line + '\n'); out.flush()
