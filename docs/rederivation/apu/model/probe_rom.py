"""Tiny ROM builder for oracle probes: CGB-flagged, code at $150, `di` first, `jr -2` last."""
class Asm:
    def __init__(s): s.b = bytearray()
    def raw(s, *bs): s.b += bytes(bs); return s
    def nop(s, n=1): s.b += b'\x00'*n; return s
    def lda(s, v): return s.raw(0x3E, v)
    def wr(s, reg, v): return s.lda(v).raw(0xE0, reg)      # ld a,v ; ldh (reg),a  (2+3 M)
    def sta(s, reg): return s.raw(0xE0, reg)               # ldh (reg),a (3 M)
    def rd(s, reg): return s.raw(0xF0, reg)                # ldh a,(reg) (3 M)
    def stop(s): return s.raw(0x10, 0x00)
    def switch(s): return s.wr(0x4D, 1).stop()
    def delay(s, n):  # n M-cycles, n>=0 (uses nops; long ones via loop: ld b,k(2) + k*(dec b 1 + jr nz 3) -1)
        while n >= 12:
            k = min((n - 1) // 4, 255)
            s.raw(0x06, k, 0x05, 0x20, 0xFD); n -= 2 + 4*k - 1
        return s.nop(n)
    def rom(s, cgb=True):
        r = bytearray(0x8000)
        r[0x100:0x104] = bytes([0x00, 0xC3, 0x50, 0x01])
        r[0x143] = 0xC0 if cgb else 0x00
        code = bytes([0xF3]) + bytes(s.b) + bytes([0x18, 0xFE])
        r[0x150:0x150+len(code)] = code
        return bytes(r)
    def save(s, path, cgb=True):
        open(path, 'wb').write(s.rom(cgb)); return path
