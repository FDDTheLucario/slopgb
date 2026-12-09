"""Extract a ROM run's static state and per-line register writes from oracle dumps.
Only CPU instants (write M-cycle starts) and written values are taken from the oracle."""
import os, pickle, hashlib, sys
from dump import run, parse, WORK
CACHE = os.path.join(WORK, 'cache')
os.makedirs(CACHE, exist_ok=True)
PPU_REGS = set(range(0xFF40, 0xFF4C)) | {0xFF4F, 0xFF68, 0xFF69, 0xFF6A, 0xFF6B}

FRAME = 14
def extract(rom, model, frame=None):
    return boot_vram(extract0(rom, model, frame))

def extract0(rom, model, frame=None, setup_frames=None):
    frame = FRAME if 'mealybug' not in rom else 9
    key = hashlib.md5(('%s|%s|%d|v5' % (rom, model, frame)).encode()).hexdigest()
    cp = os.path.join(CACHE, key + '.pkl')
    if os.path.exists(cp):
        st = pickle.load(open(cp, 'rb'))
        if st['W'] is None and 'anchor' not in st:
            st['anchor'] = find_anchor(rom, model, frame)
            pickle.dump(st, open(cp, 'wb'))
        return st
    vram = [bytearray(0x2000), bytearray(0x2000)]
    oam = bytearray(0xA0)
    io = {}
    bgpal = bytearray([0xFF] * 64); objpal = bytearray([0xFF] * 64)
    vbk = 0; ds = 0
    W = None; Wds = 0
    lcd_on = True if model.startswith('dmg') else True  # post-boot LCD is on (LCDC 91)
    io[0xFF40] = 0x91; io[0xFF47] = 0xFC; io[0xFF42] = 0; io[0xFF43] = 0
    io[0xFF48] = 0xFF; io[0xFF49] = 0xFF; io[0xFF4A] = 0; io[0xFF4B] = 0
    linew = {}
    def apply(a, v, t, ml, rec, tgt):
        nonlocal vbk, W, Wds, ds
        if 0x8000 <= a < 0xA000:
            vram[vbk][a - 0x8000] = v
        elif 0xFE00 <= a < 0xFEA0:
            oam[a - 0xFE00] = v
        elif a == 0xFF4F:
            vbk = v & 1
        elif a == 0xFF46:
            io[a] = v; io['dma'] = io.get('dma', []) + [(t, v)]
        elif a == 0xFF69:
            i = io.get(0xFF68, 0)
            bgpal[i & 63] = v
            if i & 0x80: io[0xFF68] = 0x80 | ((i + 1) & 63)
        elif a == 0xFF6B:
            i = io.get(0xFF6A, 0)
            objpal[i & 63] = v
            if i & 0x80: io[0xFF6A] = 0x80 | ((i + 1) & 63)
        elif a == 0xFF40:
            old = io.get(a, 0)
            if (v & 0x80) and not (old & 0x80):
                W = t; Wds = 1 if ml == 2 else 0
            io[a] = v
        elif a >= 0xFF00:
            io[a] = v
    events = []
    # frames before target: replay everything (state); remember all events with time for the target
    for f in range(0, frame + 1):
        ms = parse(run(rom, model, f + 1, f))
        for (t, ml, k, a, v, rec, pc) in ms:
            if k != 'w': continue
            if f == frame and (a in PPU_REGS):
                events.append((t, ml, a, v))
            if f < frame:
                apply(a, v, t, ml, rec, None)
            else:
                # target frame: only apply non-PPU-register writes immediately (vram/oam setup); regs go to events
                if a not in PPU_REGS or a in (0xFF4F,):
                    apply(a, v, t, ml, rec, None)
    st = dict(vram=[bytes(vram[0]), bytes(vram[1])], oam=bytes(oam), io=dict(io), bgpal=bytes(bgpal),
              objpal=bytes(objpal), W=W, Wds=Wds, events=events)
    if W is None: st['anchor'] = find_anchor(rom, model, frame)
    pickle.dump(st, open(cp, 'wb'))
    return st

REG_TILE = bytes([0x3C, 0x42, 0xB9, 0xA5, 0xB9, 0xA5, 0x42, 0x3C])
def boot_vram(st):
    """the boot ROM's (R) tile ($8190, low plane only) where the test ROM left tile $19 untouched: the
    mealybug ROMs draw it as their marker (its bitmap is the one their reference pictures show)"""
    v = st['vram'][0]
    if not any(v[0x190:0x1A0]):
        v = bytearray(v)
        for r in range(8): v[0x190 + 2 * r] = REG_TILE[r]
        st['vram'] = [bytes(v), st['vram'][1]]
    return st

def find_anchor(rom, model, frame):
    """no LCD-on write in the run: anchor the line clock on the first M-cycle whose record shows a new
    LY (1..143); that M-cycle samples p = 2 in single speed and p = 1 in double speed (measured on the
    ROMs that do enable the LCD, aligned grid)."""
    ms = parse(run(rom, model, frame + 1, frame))
    prev = None
    for (t, ml, k, a, v, rec, pc) in ms:
        ly = rec[4]
        if prev is not None and ly != prev and 1 <= ly <= 143:
            return (t, ly, ml)
        prev = ly
    return None

def place(st, t, ml):
    """(line index since LCD on [1-based line 1 = first full line], p) for an M-cycle starting at t"""
    W = st['W']
    if W is None:
        t0, ly, ml0 = st['anchor']
        P = t - t0 + (1 if ml0 == 2 else 2) + ly * 456 + 154 * 456 * 4
        return int(P // 456), int(P % 456)
    P = t - W - (451 if st['Wds'] else 450)
    line = 1 + P // 456
    return int(line), int(P % 456)

if __name__ == '__main__':
    rom, model = sys.argv[1], sys.argv[2]
    st = extract(rom, model)
    print('W', st['W'], 'ds', st['Wds'], 'io', {hex(k): hex(v) for k, v in st['io'].items() if isinstance(k, int) and 0xFF40 <= k <= 0xFF4B})
    seen = {}
    for (t, ml, a, v) in st['events']:
        ln, p = place(st, t, ml)
        ly = (ln % 154)
        seen.setdefault((p, a, v), []).append(ly)
    for (p, a, v), ls in sorted(seen.items()):
        print('p=%3d %04X=%02X lines %s' % (p, a, v, (ls if len(ls) < 6 else '%d..%d (%d)' % (min(ls), max(ls), len(ls)))))
