"""Check the SPC700 corner formulas of docs/rederivation/snes-audio.md against
the SingleStepTests SPC700 vectors (hardware-traced, one JSON per opcode).

    python3 -I spc700_corners_check.py [vector dir]
    python3 -I spc700_corners_check.py --div-exhaustive [vector dir]

Prints, per opcode, how many of the file's cases each formula reproduces
(registers, PSW, RAM written, cycle count). --div-exhaustive instead checks
DIV's divider against the fullsnes text on every input (a few minutes). No
emulator is involved."""
import json, os, sys

ARGS = [a for a in sys.argv[1:] if not a.startswith('--')]
VEC = ARGS[0] if ARGS else os.path.expanduser('~/.cache/slopgb-evidence/spc700-singlestep/v1')
N, V, P, B, H, I, Z, C = 0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01


def nz16(r):
    return (N if r & 0x8000 else 0) | (Z if r & 0xFFFF == 0 else 0)


def nz8(r):
    return (N if r & 0x80 else 0) | (Z if r & 0xFF == 0 else 0)


def word_dp(ram, psw, dp):
    page = 0x100 if psw & P else 0
    return ram[page | dp] | ram[page | ((dp + 1) & 0xFF)] << 8


def addw(s, ram, op):
    ya, w = s['y'] << 8 | s['a'], word_dp(ram, s['psw'], op[1])
    r = ya + w
    f = s['psw'] & (P | B | I)
    f |= C if r > 0xFFFF else 0
    f |= H if (ya & 0xFFF) + (w & 0xFFF) > 0xFFF else 0
    f |= V if ~(ya ^ w) & (ya ^ r) & 0x8000 else 0
    r &= 0xFFFF
    return dict(a=r & 0xFF, y=r >> 8, psw=f | nz16(r))


def subw(s, ram, op):
    ya, w = s['y'] << 8 | s['a'], word_dp(ram, s['psw'], op[1])
    r = (ya - w) & 0xFFFF
    f = s['psw'] & (P | B | I)
    f |= C if ya >= w else 0
    f |= H if (ya & 0xFFF) >= (w & 0xFFF) else 0
    f |= V if (ya ^ w) & (ya ^ r) & 0x8000 else 0
    return dict(a=r & 0xFF, y=r >> 8, psw=f | nz16(r))


def cmpw(s, ram, op):
    ya, w = s['y'] << 8 | s['a'], word_dp(ram, s['psw'], op[1])
    r = (ya - w) & 0xFFFF
    f = s['psw'] & ~(N | Z | C) & 0xFF
    return dict(psw=f | (C if ya >= w else 0) | nz16(r))


def divide(ya, x):
    """The specification's divider: a 17-bit register r starts as YA; X sits
    against r's top eight bits (9-16). Nine steps, each: rotate r left one
    place inside 17 bits; the quotient bit is (the bit that left bit 16) XOR
    (r's top eight bits >= X); it replaces r's bit 0, and when it is 1, X * 512
    is subtracted from r modulo 2^17. Returns (A, V, Y) = (r bits 0-7, bit 8,
    bits 9-16)."""
    r = ya
    for _ in range(9):
        out = r >> 16
        r = (r << 1 | out) & 0x1FFFF
        q = out ^ (r >> 9 >= x)
        r = r & ~1 | q
        if q:
            r = (r - (x << 9)) & 0x1FFFF
    return r & 0xFF, r >> 8 & 1, r >> 9


def div(s, ram, op):
    a, v, y = divide(s['y'] << 8 | s['a'], s['x'])
    f = s['psw'] & ~(N | V | H | Z) & 0xFF
    f |= H if (s['y'] & 0xF) >= (s['x'] & 0xF) else 0
    f |= V if v else 0
    return dict(a=a, y=y, psw=f | nz8(a))


def div_fullsnes_text(ya, x):
    """fullsnes "SPC700 Division Overflow/Result", line by line, kept apart
    from divide() as the independent model. Returns (A, V, Y)."""
    temp = ya
    for i in range(1, 10):
        temp = temp * 2
        if temp & 0x20000:
            temp = temp ^ 0x20001
        if temp >= x * 0x200:
            temp = temp ^ 1
        if temp & 1:
            temp = (temp - x * 0x200) & 0x1FFFF
    return temp & 0xFF, temp >> 8 & 1, temp // 0x200


def div_exhaustive():
    """divide() against div_fullsnes_text() on all 65536 x 256 inputs, the
    in-range identity, and div_fullsnes_text() against every 9E vector."""
    differ = in_range_bad = 0
    for x in range(256):
        for ya in range(0x10000):
            got = divide(ya, x)
            differ += got != div_fullsnes_text(ya, x)
            if x and ya >> 8 < x << 1:   # Y < 2X: quotient below $200
                q = ya // x
                in_range_bad += got != (q & 0xFF, q >> 8, ya % x)
    print(f'divide vs fullsnes text: {(1 << 24) - differ} equal, {differ} differ')
    print(f'Y < 2X: V:A = YA / X and Y = YA mod X fails on {in_range_bad}')
    tests = json.load(open(os.path.join(VEC, '9e.json')))
    bad = 0
    for t in tests:
        i, f = t['initial'], t['final']
        a, v, y = div_fullsnes_text(i['y'] << 8 | i['a'], i['x'])
        h = (i['x'] & 0xF) <= (i['y'] & 0xF)
        psw = i['psw'] & ~(N | V | H | Z) | (V if v else 0) | (H if h else 0) | nz8(a)
        bad += (f['a'], f['y'], f['psw']) != (a, y, psw)
    print(f'fullsnes text vs 9e.json: {len(tests) - bad}/{len(tests)}')
    return differ + in_range_bad + bad


def daa(s, ram, op):
    a, f = s['a'], s['psw']
    if f & C or a > 0x99:
        a += 0x60
        f |= C
    if f & H or (a & 0xF) > 9:
        a += 6
    a &= 0xFF
    return dict(a=a, psw=(f & ~(N | Z) & 0xFF) | nz8(a))


def das(s, ram, op):
    a, f = s['a'], s['psw']
    if not f & C or a > 0x99:
        a -= 0x60
        f &= ~C
    if not f & H or (a & 0xF) > 9:
        a -= 6
    a &= 0xFF
    return dict(a=a, psw=(f & ~(N | Z) & 0xFF) | nz8(a))


def brk(s, ram, op):
    ret = (s['pc'] + 1) & 0xFFFF
    sp = s['sp']
    writes = {0x100 | sp: ret >> 8, 0x100 | ((sp - 1) & 0xFF): ret & 0xFF, 0x100 | ((sp - 2) & 0xFF): s['psw']}
    return dict(pc=ram[0xFFDE] | ram[0xFFDF] << 8, sp=(sp - 3) & 0xFF,
                psw=(s['psw'] | B) & ~I & 0xFF, writes=writes)


# (file, mnemonic, formula, cycles, length in bytes)
CASES = [('7a', 'ADDW YA,dp', addw, 5, 2), ('9a', 'SUBW YA,dp', subw, 5, 2), ('5a', 'CMPW YA,dp', cmpw, 4, 2),
         ('9e', 'DIV YA,X', div, 12, 1), ('df', 'DAA A', daa, 3, 1), ('be', 'DAS A', das, 3, 1), ('0f', 'BRK', brk, 8, 1)]


def check(op, fn, cycles, length):
    tests = json.load(open(os.path.join(VEC, op + '.json')))
    ok = 0
    fails = []
    for t in tests:
        i, f = t['initial'], t['final']
        ram = [0] * 0x10000
        for a, v in i['ram']:
            ram[a] = v
        pc = i['pc']
        opbytes = [ram[(pc + k) & 0xFFFF] for k in range(3)]
        got = fn(i, ram, opbytes)
        # every register the formula does not name keeps its value; PC moves past the opcode
        want = {k: i[k] for k in ('a', 'x', 'y', 'sp', 'psw')}
        want['pc'] = (pc + length) & 0xFFFF
        want.update((k, v) for k, v in got.items() if k != 'writes')
        # RAM: unchanged except the formula's writes
        mem = dict((a, v) for a, v in i['ram'])
        mem.update(got.get('writes', {}))
        good = len(t['cycles']) == cycles
        good &= all(f[k] == v for k, v in want.items())
        good &= all(mem.get(a) == v for a, v in f['ram'])
        if good:
            ok += 1
        elif len(fails) < 3:
            fails.append(t['name'])
    return ok, len(tests), fails


if __name__ == '__main__':
    if '--div-exhaustive' in sys.argv:
        sys.exit(1 if div_exhaustive() else 0)
    total = 0
    for op, name, fn, cycles, length in CASES:
        ok, n, fails = check(op, fn, cycles, length)
        total += n - ok
        print(f'{op}.json {name:11} {ok}/{n}' + (f'  first failures {fails}' if fails else ''))
    sys.exit(1 if total else 0)
