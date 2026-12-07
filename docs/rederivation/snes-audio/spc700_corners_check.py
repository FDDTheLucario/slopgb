"""Check the SPC700 corner formulas of docs/rederivation/snes-audio.md against
the SingleStepTests SPC700 vectors (hardware-traced, one JSON per opcode).

    python3 -I spc700_corners_check.py [vector dir]

Prints, per opcode, how many of the file's cases each formula reproduces
(registers, PSW, RAM written, cycle count). No emulator is involved."""
import json, os, sys

VEC = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser('~/.cache/slopgb-evidence/spc700-singlestep/v1')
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


def div(s, ram, op):
    ya, x = s['y'] << 8 | s['a'], s['x']
    f = s['psw'] & ~(N | V | H | Z) & 0xFF
    f |= H if (s['y'] & 0xF) >= (x & 0xF) else 0
    f |= V if s['y'] >= x else 0
    if s['y'] < x << 1:
        q, rem = ya // x, ya % x
    else:
        q = 255 - (ya - (x << 9)) // (256 - x)
        rem = x + (ya - (x << 9)) % (256 - x)
    q &= 0xFF
    return dict(a=q, y=rem & 0xFF, psw=f | nz8(q))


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
    total = 0
    for op, name, fn, cycles, length in CASES:
        ok, n, fails = check(op, fn, cycles, length)
        total += n - ok
        print(f'{op}.json {name:11} {ok}/{n}' + (f'  first failures {fails}' if fails else ''))
    sys.exit(1 if total else 0)
