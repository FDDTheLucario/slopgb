"""Compare the model's frame with the oracle's own frame through the per-line hashes (for probe ROMs
that have no reference picture). to_u32 maps the model's pixel keys to the oracle's framebuffer words."""
import sys
from ohash import fnv_line, line_hashes
from ext import extract
from model import render, DMG, CGB
def e5(x): return (x << 3) | (x >> 2)
def c15(c): return e5(c & 31) << 16 | e5((c >> 5) & 31) << 8 | e5((c >> 10) & 31)
SH = [0xFFFFFF, 0xAAAAAA, 0x555555, 0x000000]
CB = [0xFFFFFF, 0x7BFF31, 0x0063C6, 0x000000]
CO = [0xFFFFFF, 0xFF8484, 0x943939, 0x000000]
def to_u32(k):
    if k[0] == 'd': return SH[k[1]]
    if k[0] == 'c': return c15(k[1])
    if k[0] == 'co': return c15(k[2])
    if k[0] == 'b': return CB[k[1]]
    if k[0] == 'o': return CO[k[1]]
def model_hashes(rom, model, P=None, lines=range(144), st=None):
    cgb = model != 'dmg'
    st = st or extract(rom, model)
    P = P or dict(CGB if cgb else DMG)
    img = render(st, P, cgb, lines, cgbmode=(cgb and rom.endswith('.gbc')))
    return [fnv_line([to_u32(k) for k in row]) for row in img]
def diff(rom, model, P=None, frames=15, lines=range(144)):
    oh = line_hashes(rom, model, frames)
    mh = model_hashes(rom, model, P, lines)
    return [ly for i, ly in enumerate(lines) if mh[i] != oh[ly]]
if __name__ == '__main__':
    rom, model = sys.argv[1], sys.argv[2]
    P = dict(CGB if model != 'dmg' else DMG)
    for kv in sys.argv[3:]:
        k, v = kv.split('='); P[k] = int(v)
    d = diff(rom, model, P)
    print(len(d), 'lines differ', d[:20])
