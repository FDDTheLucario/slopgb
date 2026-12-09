"""Per-dot model of one mode-3 line following the DMG netlist structure (fetch counter restarted
at each shifter load, tile number latched a0 dots after the restart, planes at a0+2 / a0+4, X counter H
held by the fine-scroll gate, map column from the adder H+SCX, objects stalling the shifter clock).
All dots are line-clock p. Each register -> consumer path has an offset D: a write sampled at p is
seen by a consumer acting on dot d iff p + D <= d."""
import bisect
from ext import extract, place

class Regs:
    wrap = True
    def __init__(self, st):
        self.tl = {}
        self.init = dict(st['io'])
        for (t, ml, a, v) in st['events']:
            ln, p = place(st, t, ml)
            self.tl.setdefault(a, []).append((ln * 456 + p, v))
        for a in self.tl: self.tl[a].sort()
        self.keys = {a: [x[0] for x in l] for a, l in self.tl.items()}
    def at(self, a, absd, D):
        l = self.tl.get(a)
        if not l: return self.init.get(a, 0)
        i = bisect.bisect_right(self.keys[a], absd - D)
        if i == 0:
            return l[-1][1] if self.wrap else self.init.get(a, 0)
        return l[i - 1][1]

# D per consumer; a0 = dot after the fetch restart on which the map address is taken (DMG: the dot the
# tile-number latch closes on); obj_lo / obj_hi the same for an object's planes, from the fetch's first dot.
# hunt: the rows allow 1 or 2 on the DMG and on the single-speed CGB; 2 is the oracle's (and the
# double-speed rows'). px0: the DMG's first pixel takes LCDC.0, LCDC.1 and BGP as the write of its own
# dot leaves them (px0_l1=0: the oracle's MGB and SGB, which have no such rule for LCDC.1).
DMG = dict(col=1, hunt=2, scy_map=1, scy_lo=1, scy_hi=1, l3=1, l4_lo=1, l4_hi=1, l0=1, pal=1, palor=0,
           l1=0, l1px=1, l2=1, obp=1, dH=0, R1=81, a0=1, obj_lo=4, obj_hi=6, px0=1)
CGB = dict(col=2, hunt=2, scy_map=2, scy_lo=2, scy_hi=2, l3=2, l4_lo=2, l4_hi=2, l0=2, pal=1, palor=99,
           l1=0, l1px=2, l2=2, obp=1, dH=0, R1=81, a0=0, obj_lo=2, obj_hi=4, px0=0)
DEF = DMG

def tile_addr(tileno, row, l4):
    if l4 or tileno >= 128: base = tileno * 16
    else: base = 0x1000 + tileno * 16
    return base + row * 2
def rev(b): return int('{:08b}'.format(b)[::-1], 2)

def scan(st, regs, ly, base_abs, P, cgb):
    """ten objects of the line in OAM order: (X, Y, tile, attr, oam index)"""
    oam = st['oam']; out = []
    h = 16 if (regs.at(0xFF40, base_abs + 40, P['l2']) & 4) else 8
    for i in range(40):
        y, x, t, a = oam[4 * i:4 * i + 4]
        if y <= ly + 16 < y + h:
            out.append((x, y, t, a, i))
            if len(out) == 10: break
    return out

def render_line(st, regs, ly, base_abs, P, cgb, cgbmode, debug=None, last8000=[0]):
    vram = st['vram']
    A = lambda a, d, cls: regs.at(a, base_abs + d, P[cls])
    out = [None] * 160
    objs = scan(st, regs, ly, base_abs, P, cgb)
    R = P['R1']; first_load = R + 8; a0 = P['a0']
    H = 0; gate = True; c = 0; pending = True
    tile = attr = lo = hi = 0
    sh_lo = sh_hi = sh_attr = 0
    stall = 0; fetched = {}; cur = None; cur_start = 0; objreads = []
    d = R
    while H < 168 and d < 456 + 400:
        active = False
        for (cu, cs) in list(objreads):
            od = d - cs
            if od == P['obj_lo'] or od == P['obj_hi']:
                o = objs[cu]
                h16 = (A(0xFF40, d, 'l2') >> 2) & 1
                row = ly + 16 - o[1]
                if o[3] & 0x40: row = (15 if h16 else 7) - row
                t = ((o[2] & 0xFE) | ((row >> 3) & 1)) if h16 else o[2]
                adr = t * 16 + (row & 7) * 2
                bank = (o[3] >> 3) & 1 if cgbmode else 0
                b = vram[bank][adr + (1 if od == P['obj_hi'] else 0)]
                last8000[0] = b
                if o[3] & 0x20: b = rev(b)
                fetched[cu][1 if od == P['obj_hi'] else 0] = b
                if od == P['obj_hi']: objreads.remove((cu, cs))
        if d >= first_load:
            if stall > 0 and not cgb and P.get('abort', 1) and not (A(0xFF40, d, 'l1') & 2):
                # DMG: LCDC.1 gates the comparators' output; a clear landing during the stall ends it
                stall = 0
                objreads[:] = [x for x in objreads if x[0] != cur]
                if debug is not None: debug.append((d, 'abort', cur))
            if stall > 0:
                stall -= 1
            else:
                if pending:
                    # the shifter load (and the fetch restart) comes before the object match of its dot
                    sh_lo, sh_hi, sh_attr = lo, hi, attr
                    if attr & 0x20: sh_lo = rev(sh_lo); sh_hi = rev(sh_hi)
                    R = d; pending = False
                hit = None
                en = True if cgb else bool(A(0xFF40, d, 'l1') & 2)
                if en:
                    for i, o in enumerate(objs):
                        if i not in fetched and o[0] == H and o[0] < 168:
                            hit = i; break
                if hit is not None:
                    w = max(0, R + 5 - d)
                    stall = w + 6 - 1
                    cur = hit; cur_start = d + w; fetched[hit] = [0, 0]; objreads.append((hit, d + w))
                    if debug is not None: debug.append((d, 'obj', hit, H, w))
                    if w == 0:
                        pass
                else:
                    active = True
        # BG fetch latches (fetch counter runs free from the restart R)
        k = d - R
        if k == a0:
            scx = A(0xFF43, d, 'col'); scy = A(0xFF42, d, 'scy_map'); l3 = (A(0xFF40, d, 'l3') >> 3) & 1
            hv = H + P['dH'] if not gate else 0
            col = ((hv + scx) >> 3) & 31
            row = ((ly + scy) & 0xFF) >> 3
            ma = 0x1800 + (0x400 if l3 else 0) + row * 32 + col
            tile = vram[0][ma]; attr = vram[1][ma] if cgbmode else 0
            if debug is not None: debug.append((d, 'map', col, row, hv, scx, tile))
        elif k == a0 + 2 or k == a0 + 4:
            hi_ = k == a0 + 4
            scy = A(0xFF42, d, 'scy_hi' if hi_ else 'scy_lo'); l4 = (A(0xFF40, d, 'l4_hi' if hi_ else 'l4_lo') >> 4) & 1
            r = (ly + scy) & 7
            if attr & 0x40: r = 7 - r
            b = vram[(attr >> 3) & 1][tile_addr(tile, r, l4) + (1 if hi_ else 0)]
            if cgb and P.get('glitch', 1):
                # CGB: the address is taken on this dot and the byte a dot later; an LCDC.4 change landing
                # on that second dot is caught in the read (timeline, "LCDC.4, a write sampled on the dot
                # after the cut-off")
                l4n = (A(0xFF40, d + 1, 'l4_hi' if hi_ else 'l4_lo') >> 4) & 1
                if l4n != l4:
                    if l4n: b = last8000[0]
                    else: last8000[0] = b; b = tile
                    if debug is not None: debug.append((d, 'caught', l4n, b))
                elif l4: last8000[0] = b
            elif l4: last8000[0] = b
            if hi_: hi = b
            else: lo = b
        if active:
            px = ((sh_lo >> 7) & 1) | (((sh_hi >> 7) & 1) << 1)
            if H >= 8:
                out[H - 8] = (d, px, sh_attr)
            sh_lo = (sh_lo << 1) & 0xFF; sh_hi = (sh_hi << 1) & 0xFF
            if gate:
                if c == (A(0xFF43, d, 'hunt') & 7):
                    gate = False
                    if debug is not None: debug.append((d, 'match', c))
            if not gate:
                H += 1
            c = (c + 1) & 7
            if c == 0: pending = True
        d += 1
    return out, d, objs, fetched

def render(st, P, cgb, lines=range(144), cgbmode=None, debug=None):
    regs = Regs(st)
    if cgbmode is None: cgbmode = cgb
    allp = [x[0] for l in regs.tl.values() for x in l]
    k = (sorted(allp)[len(allp) // 2] // 456) // 154 if allp else 0
    img = []
    for ly in lines:
        base = (k * 154 + ly) * 456
        dbg = [] if debug is not None else None
        row, dend, objs, fetched = render_line(st, regs, ly, base, P, cgb, cgbmode, dbg)
        if debug is not None: debug[ly] = (dbg, dend)
        fin = []
        for x, px in enumerate(row):
            if px is None: fin.append(None); continue
            d, v, attr = px
            lcdc = lambda cls: regs.at(0xFF40, base + d, P[cls])
            # object pixel at x: first in priority order with a non-zero pixel
            ob = None
            cands = [(i, objs[i]) for i in fetched if objs[i][0] - 8 <= x < objs[i][0]]
            if not cgbmode: cands.sort(key=lambda io: (io[1][0], io[0]))
            else: cands.sort(key=lambda io: io[0])
            for i, o in cands:
                bit = 7 - (x - (o[0] - 8))
                pv = ((fetched[i][0] >> bit) & 1) | (((fetched[i][1] >> bit) & 1) << 1)
                if pv: ob = (pv, o[3]); break
            l1v = regs.at(0xFF40, base + d, P['l1px'] - (P.get('px0_l1', P['px0']) if x == 0 else 0))
            if ob and not (l1v & 2): ob = None
            if cgbmode:
                master = lcdc('l0') & 1
                bgkey = ('c', (lambda pi: st['bgpal'][pi] | (st['bgpal'][pi + 1] << 8))((attr & 7) * 8 + v * 2) & 0x7FFF)
                if ob and (v == 0 or not master or not ((ob[1] & 0x80) or (attr & 0x80))):
                    pi = (ob[1] & 7) * 8 + ob[0] * 2
                    fin.append(('co', pi, (st['objpal'][pi] | (st['objpal'][pi + 1] << 8)) & 0x7FFF))
                else: fin.append(bgkey)
            else:
                l0 = lcdc('l0') & 1
                if x == 0 and P['px0']:
                    l0 = regs.at(0xFF40, base + d, P['l0'] - P['px0']) & 1
                bgp = regs.at(0xFF47, base + d, P['pal'])
                if P['palor'] != 99: bgp |= regs.at(0xFF47, base + d, P['palor'])
                if x == 0 and P['px0']: bgp = regs.at(0xFF47, base + d, P['palor'])
                vv = v if l0 else 0
                if ob and (vv == 0 or not (ob[1] & 0x80)):
                    reg = 0xFF49 if ob[1] & 0x10 else 0xFF48
                    obp = regs.at(reg, base + d, P['obp'])
                    if P['palor'] != 99: obp |= regs.at(reg, base + d, P['palor'])
                    fin.append(('o' if cgb else 'd', (obp >> (ob[0] * 2)) & 3))
                else:
                    fin.append(('b' if cgb else 'd', (bgp >> (vv * 2)) & 3))
        img.append(fin)
    return img
