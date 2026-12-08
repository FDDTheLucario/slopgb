"""regress.py <out.tsv> <pattern>... : draw every picture row with the schedule (all 144 lines) and
write rom, model, speed, writes (reg=value@p on lines 1..143), differing pixels."""
import sys, os
from sweep import rows, writes, R
from cmp import score
from model import DMG, CGB
out = open(sys.argv[1], 'a')
for pat in sys.argv[2:]:
    for rom, model, png in rows(pat):
        bad, mp, inj, img = score(rom, model, dict(CGB if model == 'cgb' else DMG), png, lines=range(144))
        sp = 'ds' if '_ds' in os.path.basename(rom) else 'ss'
        line = '\t'.join([rom[len(R):], os.path.basename(png), model, sp, writes(rom, model), str(len(bad))])
        print(line); out.write(line + '\n'); out.flush()
