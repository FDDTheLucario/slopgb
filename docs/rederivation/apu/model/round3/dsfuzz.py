import sys, os, subprocess
from concurrent.futures import ThreadPoolExecutor
O = os.path.expanduser('~/.cache/slopgb-oracle/obs_trace')
L = os.path.expanduser('~/rederive/apu-impl/target/debug/examples/obs_trace')
D = os.path.join(os.environ.get('TMPDIR', '/tmp'), 'slopgb-apu-fuzz')
model = sys.argv[1]; seeds = range(int(sys.argv[2]))
def mk(seed):
    src = open(os.path.join(D, f'apu_seed{seed}.gbc'), 'rb').read()
    rom = bytearray(src)
    sw = bytes([0x3E, 0x01, 0xE0, 0x4D, 0x10, 0x00])
    body = src[0x150:0x8000 - len(sw)]
    rom[0x150:0x150 + len(sw)] = sw; rom[0x150 + len(sw):0x8000] = body
    p = os.path.join(D, f'ds_seed{seed}.gbc'); open(p, 'wb').write(rom); return p
def fl(b, rom): return [l for l in subprocess.run([b, rom, model, '30'], capture_output=True, text=True).stdout.splitlines() if l.startswith('F ')]
def case(seed):
    r = mk(seed); a, b = fl(L, r), fl(O, r)
    return seed, a == b
bad = [s for s, ok in ThreadPoolExecutor(os.cpu_count()).map(case, seeds) if not ok]
print(model, 'ds differ', len(bad), bad)
