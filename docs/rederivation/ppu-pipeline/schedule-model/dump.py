"""Parse obs_trace --dump output: steps and M-cycles with absolute cycle counts.
Usage as module: events(rom, model, frame) -> list of (t_start, kind, addr, val, rec)"""
import subprocess, sys, struct
import os
O = os.environ.get('SLOPGB_ORACLE', os.path.expanduser('~/.cache/slopgb-oracle/obs_trace'))
ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..', '..'))
ROMS = os.path.join(ROOT, 'test-roms', 'game-boy-test-roms-v7.0') + os.sep
WORK = os.environ.get('SCHEDULE_MODEL_WORK', os.path.join(os.environ.get('TMPDIR', '/tmp'), 'schedule-model'))
def run(rom, model, frames, dump=None):
    a = [O, rom, model, str(frames)]
    if dump is not None: a += ['--dump', str(dump)]
    return subprocess.run(a, capture_output=True, text=True).stdout.splitlines()
def parse(lines):
    """yield M-cycles (t_start, t_len, kind, addr, val, io) for dumped frame; io = bytes of record"""
    out = []; pend = []; prev_end = None; steps = []
    cur = None
    for l in lines:
        if l.startswith('S '):
            b = bytes.fromhex(l[2:])
            cyc = struct.unpack('<Q', b[17:25])[0]
            ds = b[16]
            if cur is not None:
                steps.append(cur)
            cur = {'end': cyc, 'ds': ds, 'pc': b[10] | b[11] << 8, 'a': b[0], 'm': [], 'raw': b}
        elif l.startswith('M ') and cur is not None:
            f = l.split()
            cur['m'].append((f[2], int(f[3], 16), int(f[4], 16), bytes.fromhex(f[1])))
    if cur is not None: steps.append(cur)
    for i, s in enumerate(steps):
        n = len(s['m'])
        if i == 0:
            start = None
        else:
            start = steps[i-1]['end']
        if n == 0: continue
        if start is None:
            # assume uniform m-cycle length from ds flag
            ml = 2 if s['ds'] else 4
            start = s['end'] - ml * n
        ml = (s['end'] - start) / n
        for j, (k, a, v, io) in enumerate(s['m']):
            out.append((start + j * ml, ml, k, a, v, io, s['pc']))
    return out
if __name__ == '__main__':
    rom, model, frame = sys.argv[1], sys.argv[2], int(sys.argv[3])
    for e in parse(run(rom, model, frame + 1, frame)):
        if e[2] == 'w' and e[3] >= 0xFF00:
            print(e[0], e[1], e[2], hex(e[3]), hex(e[4]), 'LY=%02x STAT=%02x IF=%02x' % (e[5][4], e[5][3], e[5][2]))
