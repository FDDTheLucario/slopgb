"""Hand-assembled probe ROMs for the oracle (no reference picture: the model is compared with the
oracle's frame through its line hashes). Mode-2 interrupt handler in a NOP sled, as the gambatte kernels."""
import os
def build(path, cgbflag=0x80, ds=False, lcdc=0x93, blocks=(), oam=b'', io=(), bgpal=None, objpal=None, writes=(), bank1=()):
    """writes: [(nops, reg, value)] -> ld a,value ; nops ; ldh (reg),a   (first write samples p = 58 + 4n
    single speed, 29 + 2n double speed; each later one (n + 5) M-cycles after the one before)"""
    rom = bytearray(0x8000)
    rom[0x48:0x4C] = bytes([0xFB, 0xC3, 0x00, 0x10])
    rom[0x100:0x104] = bytes([0x00, 0xC3, 0x50, 0x01])
    rom[0x143] = cgbflag
    c = bytearray()
    data = bytearray(); dbase = 0x2000
    def e(*b): c.extend(b)
    def copy(dst, payload):
        src = dbase + len(data); data.extend(payload)
        e(0x21, src & 0xFF, src >> 8, 0x11, dst & 0xFF, dst >> 8, 0x01, len(payload) & 0xFF, len(payload) >> 8)
        e(0x2A, 0x12, 0x13, 0x0B, 0x78, 0xB1, 0x20, 0xF8)
    def clear(dst, n):
        e(0x21, dst & 0xFF, dst >> 8, 0x01, n & 0xFF, n >> 8, 0xAF, 0x22, 0x0B, 0x78, 0xB1, 0x20, 0xF9)
    def out(reg, v): e(0x3E, v, 0xE0, reg)
    e(0xF3, 0x31, 0xFE, 0xFF)
    e(0xF0, 0x44, 0xFE, 0x90, 0x20, 0xFA)
    e(0xAF, 0xE0, 0x40)
    if ds: e(0x3E, 0x30, 0xE0, 0x00, 0x3E, 0x01, 0xE0, 0x4D, 0x10, 0x00)
    if cgbflag:
        out(0x4F, 1); clear(0x8000, 0x2000)
        for dst, payload in bank1: copy(dst, payload)
        out(0x4F, 0)
    clear(0x8000, 0x2000)
    for dst, payload in blocks: copy(dst, payload)
    clear(0xFE00, 0xA0)
    if oam: copy(0xFE00, oam)
    if cgbflag:
        if bgpal:
            out(0x68, 0x80)
            for b in bgpal: out(0x69, b)
        if objpal:
            out(0x6A, 0x80)
            for b in objpal: out(0x6B, b)
    for reg, v in io: out(reg, v)
    out(0x41, 0x20); out(0xFF, 0x02); e(0xAF, 0xE0, 0x0F)
    out(0x40, lcdc); e(0xFB)
    assert 0x150 + len(c) < 0x1000
    rom[0x150:0x150 + len(c)] = c
    rom[dbase:dbase + len(data)] = data
    h = bytearray()
    for n, reg, v in writes:
        h.extend([0x3E, v]); h.extend([0] * n); h.extend([0xE0, reg])
    h.append(0xE1)
    rom[0x1000:0x1000 + len(h)] = h
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, 'wb').write(rom)
    return path
def at(ps, ds=False):
    """nops list for writes sampled at the given p values"""
    M = 2 if ds else 4
    first = 29 if ds else 58
    out = []; prev = None
    for p in ps:
        n = (p - first) // M if prev is None else (p - prev) // M - 5
        assert n >= 0 and ((p - first) % M == 0), (p, n)
        out.append(n); prev = p
    return out
# a common picture: BG map alternating two striped tiles, an object tile
STRIPE_A = bytes([0x55, 0x33] * 8)          # colours 0 1 2 3 0 1 2 3
STRIPE_B = bytes([0x0F, 0x3C] * 8)          # colours 0 0 2 3 3 1 1 0 ... (differs from A at every phase)
def std_blocks():
    m = bytes((1 + ((i + (i // 32)) & 1)) for i in range(0x400))
    return [(0x8010, STRIPE_A), (0x8020, STRIPE_B), (0x9800, m)]
GREY = bytes([0xFF, 0x7F, 0xB5, 0x56, 0x4A, 0x29, 0x00, 0x00])
