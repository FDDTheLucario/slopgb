"""Oracle line hashes (tests/oracle/trace.rs: FNV-1a 64 over each pixel's u32 little-endian bytes, low
32 bits printed per line). line_hashes(rom, model, frames) -> list of 144 ints for the last frame."""
import subprocess
from dump import O, ROMS
def fnv_line(pixels_u32):
    h = 0xCBF29CE484222325
    for p in pixels_u32:
        for b in p.to_bytes(4, 'little'):
            h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h & 0xFFFFFFFF
def line_hashes(rom, model, frames):
    out = subprocess.run([O, rom, model, str(frames)], capture_output=True, text=True).stdout.splitlines()
    last = [l for l in out if l.startswith('F ')][-1]
    s = last.split('lines=')[1].strip()
    return [int(s[i:i + 8], 16) for i in range(0, len(s), 8)]
if __name__ == '__main__':
    from cmp import load_png
    G = ROMS + 'gambatte/scx_during_m3/scx_0060c0/scx_during_m3_1'
    for model, tag in (('cgb', '_cgb04c.png'), ('dmg', '_dmg08.png')):
        png = load_png(G + tag)
        for nf in (14, 15, 16):
            oh = line_hashes(G + '.gbc', model, nf)
            for name, pack in (('0RGB', lambda c: c[0] << 16 | c[1] << 8 | c[2]), ('ARGB', lambda c: 0xFF000000 | c[0] << 16 | c[1] << 8 | c[2]),
                               ('ABGR', lambda c: 0xFF000000 | c[2] << 16 | c[1] << 8 | c[0]), ('RGBA', lambda c: c[0] << 24 | c[1] << 16 | c[2] << 8 | 0xFF), ('0BGR', lambda c: c[2] << 16 | c[1] << 8 | c[0])):
                n = sum(1 for y in range(144) if fnv_line([pack(c) for c in png[y]]) == oh[y])
                if n: print(model, nf, name, n)
        print(model, set(png[5]))
