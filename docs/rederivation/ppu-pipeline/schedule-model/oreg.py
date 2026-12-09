"""oreg.py <out.tsv> <model> <frames> <rom>... : model frame against the oracle's frame (line hashes)."""
import sys, os
from oprobe import diff
from sweep import writes, R
out = open(sys.argv[1], 'a'); model = sys.argv[2]; frames = int(sys.argv[3])
for rom in sys.argv[4:]:
    try:
        d = diff(rom, model, None, frames)
        line = '\t'.join([rom[len(R):], model, writes(rom, model), str(len(d)), ','.join(map(str, d[:8]))])
    except Exception as e:
        line = '\t'.join([rom[len(R):], model, 'ERR ' + repr(e)[:80]])
    print(line); out.write(line + '\n'); out.flush()
