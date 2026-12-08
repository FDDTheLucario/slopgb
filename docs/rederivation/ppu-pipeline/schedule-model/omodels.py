import sys, glob, os
from oprobe import *
from ohash import line_hashes
from dump import ROMS
M = ROMS + 'mealybug-tearoom-tests/ppu/'
names = ['m3_scx_low_3_bits', 'm3_scx_high_5_bits', 'm3_scy_change', 'm3_lcdc_bg_map_change', 'm3_lcdc_tile_sel_change', 'm3_lcdc_bg_en_change',
         'm3_lcdc_obj_en_change', 'm3_lcdc_obj_en_change_variant', 'm3_lcdc_obj_size_change', 'm3_lcdc_obj_size_change_scx', 'm3_bgp_change', 'm3_bgp_change_sprites', 'm3_obp0_change']
omodel = sys.argv[1]; base = sys.argv[2]
P = dict(CGB if base == 'cgb' else DMG)
for kv in sys.argv[3:]:
    k, v = kv.split('='); P[k] = int(v)
for n in names:
    rom = M + n + '.gb'
    oh = line_hashes(rom, omodel, 12)
    st = extract(rom, base)           # CPU side is the base model's (same instants)
    mh = model_hashes(rom, base, P, st=st)
    d = [ly for ly in range(144) if mh[ly] != oh[ly]]
    print('%-32s %s vs %s-schedule: %d lines differ %s' % (n, omodel, base, len(d), d[:10]), len(oh))
