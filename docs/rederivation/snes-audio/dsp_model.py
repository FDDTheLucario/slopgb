"""The S-DSP specification of docs/rederivation/snes-audio.md, executable.

Whole-sample granularity, the same boundary as `SDsp::write` / `SDsp::sample`:
the writes of a stream are applied, then `sample()` produces one stereo
sample, then ENVX, OUTX and ENDX are read. Written from fullsnes and anomie;
every place the oracle disagrees with them is marked "oracle:" and listed in
the plan. Not emulator code: no emulator source was read to write it.

    python3 -I dsp_model.py [streams...]     # one `dsp_trace --hash` line per stream (stdin if none)
    python3 -I dsp_model.py --fuzz <dsp_trace> <first> <last>   # compare seeds first..last

Its lines equal `~/.cache/slopgb-oracle/dsp_trace --hash` on every stream in
oracle-traces/ and in this directory, and on `dsp_trace --fuzz <seed>` for
every seed tried (see the plan's evidence table).
"""
import os
import re
import sys

# fullsnes "SNES APU DSP BRR Pitch" / anomie "PITCH ADJUSTMENTS": the 512-entry
# Gaussian table. Taken from anomie's file (the same values as fullsnes'
# table; the plan's check compares the two).
_doc = open(os.path.expanduser('~/.cache/slopgb-evidence/anomie-apudsp-jwdonal.txt')).read()
_tab = _doc[_doc.index('gauss_coeffs[512] = {'):]
GAUSS = [int(v, 16) for v in re.findall(r'0x([0-9A-F]{3})', _tab[:_tab.index('};')])]
assert len(GAUSS) == 512

# fullsnes "ADSR/Gain (and Noise) Rates"; anomie "COUNTERS" (periods and offsets)
PERIOD = [0, 2048, 1536, 1280, 1024, 768, 640, 512, 384, 320, 256, 192, 160, 128, 96, 80,
          64, 48, 40, 32, 24, 20, 16, 12, 10, 8, 6, 5, 4, 3, 2, 1]
OFFSET = [0, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536,
          0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 0, 0]
COUNTER_PERIOD = 0x7800   # any multiple of 30720 behaves the same (every PERIOD divides it)

ATTACK, DECAY, SUSTAIN, RELEASE = range(4)


def s8(v):
    return v - 0x100 if v & 0x80 else v


def s16(v):
    v &= 0xFFFF
    return v - 0x10000 if v & 0x8000 else v


def clamp16(v):
    return -0x8000 if v < -0x8000 else 0x7FFF if v > 0x7FFF else v


class Voice:
    def __init__(self):
        self.keyed = False       # keyed on since power-on
        self.wait = 0            # samples left before the first output after key-on
        self.stopped = False     # oracle: an end-without-loop block stops the decoder
        self.env = 0             # 11-bit envelope level
        self.phase = RELEASE
        self.pos = 0             # interpolation position: integer part = decoded-sample index
        self.dec = [0] * 4       # decoded 15-bit samples since key-on, after four zeros
        self.addr = 0            # address of the next block to read
        self.loop = 0            # oracle: loop address, read once at key-on
        self.hdr = 0             # header of the block being played
        self.p1 = self.p2 = 0    # filter history
        self.out = 0             # post-envelope sample, 16-bit
        self.envx = 0
        self.outx = 0


class Dsp:
    def __init__(self):
        self.r = [0] * 128
        self.r[0x6C] = 0xE0          # power-on FLG (fullsnes, anomie)
        self.v = [Voice() for _ in range(8)]
        self.counter = 0             # anomie: the global counter starts at 0
        self.noise = 0x4000          # anomie / fullsnes: initial noise value
        self.endx = 0
        self.kon_new = 0             # KON bits written since the last sample
        self.kon_due = 0             # KON bits acted on at the start of the next sample
        self.reset_due = False       # oracle: FLG bit 7 acts once per write
        self.echo_off = 0
        self.echo_len = 0
        self.fir = [[0] * 8, [0] * 8]

    # --- the register port ---
    def write(self, a, val):
        if a & 0x80:
            return
        self.r[a] = val
        if a == 0x7C:
            self.endx = 0
        elif a == 0x4C:
            self.kon_new |= val      # oracle: writes within one sample accumulate
        elif a == 0x6C and val & 0x80:
            self.reset_due = True

    def read(self, a):
        a &= 0x7F
        if a == 0x7C:
            return self.endx
        if a & 0xF == 8:
            return self.v[a >> 4].envx
        if a & 0xF == 9:
            return self.v[a >> 4].outx
        return self.r[a]

    # --- stages ---
    def fires(self, rate):
        return rate != 0 and (self.counter + OFFSET[rate]) % PERIOD[rate] == 0

    def read_block(self, x, ram):
        """fullsnes "BRR Samples": nine bytes read at once, sixteen samples decoded."""
        a = x.addr
        x.hdr = hdr = ram[a]
        shift, filt = hdr >> 4, hdr >> 2 & 3
        for k in range(16):
            byte = ram[(a + 1 + k // 2) & 0xFFFF]
            n = s8((byte if k % 2 else byte >> 4) << 4 & 0xF0) >> 4
            s = (n << shift) >> 1 if shift <= 12 else (-0x800 if n < 0 else 0)
            p1, p2 = x.p1, x.p2
            if filt == 1:
                s += p1 + ((-p1) >> 4)
            elif filt == 2:
                s += 2 * p1 + ((-3 * p1) >> 5) - p2 + (p2 >> 4)
            elif filt == 3:
                s += 2 * p1 + ((-13 * p1) >> 6) - p2 + ((3 * p2) >> 4)
            s = ((clamp16(s) & 0x7FFF) ^ 0x4000) - 0x4000      # clamp 16, keep 15
            x.p2, x.p1 = p1, s
            x.dec.append(s)
        x.addr = (a + 9) & 0xFFFF

    def gauss(self, x):
        """fullsnes "4-Point Gaussian Interpolation" (anomie's form disagrees with the oracle)."""
        j, i = x.pos >> 12, x.pos >> 4 & 0xFF
        oldest, older, old, new = x.dec[j:j + 4]    # the four samples before position j
        t = (GAUSS[0xFF - i] * oldest >> 10) + (GAUSS[0x1FF - i] * older >> 10) \
            + (GAUSS[0x100 + i] * old >> 10)
        t = clamp16(s16(t) + (GAUSS[i] * new >> 10))
        return t & ~1

    def envelope(self, x, k):
        """fullsnes "ADSR/Gain Envelope", anomie VxADSR/VxGAIN."""
        adsr1, adsr2, gain = self.r[k | 5], self.r[k | 6], self.r[k | 7]
        if x.phase == RELEASE:
            x.env = max(0, x.env - 8)
            return
        if adsr1 & 0x80:
            if x.phase == ATTACK:
                rate = (adsr1 & 0xF) * 2 + 1
                new = x.env + (1024 if rate == 31 else 32)
            elif x.phase == DECAY:
                rate = (adsr1 >> 4 & 7) * 2 + 16
                new = x.env - (((x.env - 1) >> 8) + 1)
            else:
                rate = adsr2 & 0x1F
                new = x.env - (((x.env - 1) >> 8) + 1)
        elif not gain & 0x80:
            x.env = (gain & 0x7F) * 16
            return
        else:
            rate, mode = gain & 0x1F, gain >> 5 & 3
            new = x.env + (-32, -(((x.env - 1) >> 8) + 1), 32, 32 if x.env < 0x600 else 8)[mode]
        if not self.fires(rate):
            return
        x.env = min(max(new, 0), 0x7FF)
        if adsr1 & 0x80:                         # oracle: GAIN never moves the phase
            if x.phase == DECAY and x.env >> 8 <= adsr2 >> 5:     # oracle: <=, not ==
                x.phase = SUSTAIN
            if x.phase == ATTACK and new > 0x7FF:
                x.phase = DECAY

    def key_on(self, vi, ram):
        x = self.v[vi]
        ent = (self.r[0x5D] * 0x100 + self.r[vi << 4 | 4] * 4) & 0xFFFF
        word = lambda a: ram[a & 0xFFFF] | ram[(a + 1) & 0xFFFF] << 8
        x.keyed, x.stopped, x.wait = True, False, 5
        x.env, x.phase, x.pos = 0, ATTACK, 0
        x.dec, x.p1, x.p2 = [0] * 4, 0, 0
        x.addr, x.loop = word(ent), word(ent + 2)
        self.endx &= ~(1 << vi)
        self.read_block(x, ram)

    # --- one output sample ---
    def sample(self, ram):
        r = self.r
        self.counter = (self.counter - 1) % COUNTER_PERIOD
        if self.fires(r[0x6C] & 0x1F):
            n = self.noise
            self.noise = n >> 1 | ((n << 14) ^ (n << 13)) & 0x4000
        if self.reset_due:
            self.reset_due = False
            for x in self.v:
                x.phase, x.env = RELEASE, 0
        kon, self.kon_due, self.kon_new = self.kon_due, self.kon_new, 0
        for vi in range(8):
            if kon >> vi & 1:
                self.key_on(vi, ram)

        main_l = main_r = echo_l = echo_r = 0
        prev_out = 0
        for vi, x in enumerate(self.v):
            k = vi << 4
            step = (r[k | 2] | r[k | 3] << 8) & 0x3FFF
            if vi and r[0x2D] >> vi & 1:
                step = min(step + ((prev_out >> 5) * step >> 10), 0x3FFF)
            ended = 0
            if x.keyed and not x.wait and not x.stopped:
                x.pos += step
                if (x.pos >> 12) + 3 >= len(x.dec):        # newest tap enters the next block
                    ended = x.hdr & 3
                    if ended == 1:
                        x.addr = (x.addr - 9) & 0xFFFF       # oracle: the ended block again
                    elif ended == 3:
                        x.addr = x.loop
                    self.read_block(x, ram)
            if r[0x5C] >> vi & 1:
                x.phase = RELEASE
            if not x.keyed or x.wait:
                src = 0
            elif r[0x3D] >> vi & 1:
                src = s16(self.noise << 1)
            else:
                src = self.gauss(x)
            self.envelope(x, k)
            x.out = out = src * x.env >> 11
            prev_out = out
            vl, vr = out * s8(r[k]) >> 7, out * s8(r[k | 1]) >> 7
            main_l += vl                                      # oracle: no clamp here
            main_r += vr
            if r[0x4D] >> vi & 1:
                echo_l += vl
                echo_r += vr
            if ended & 1:
                self.endx |= 1 << vi
                if not ended & 2:
                    x.phase, x.env, x.stopped = RELEASE, 0, True
            if x.wait:
                x.wait -= 1
            x.envx, x.outx = x.env >> 4, out >> 8 & 0xFF

        base = (r[0x6D] * 0x100 + self.echo_off) & 0xFFFF
        taps = [s8(r[n << 4 | 0xF]) for n in range(8)]
        fir = []
        for ch in (0, 1):
            a = (base + 2 * ch) & 0xFFFF
            h = self.fir[ch]
            h.pop(0)
            h.append(s16(ram[a] | ram[(a + 1) & 0xFFFF] << 8))
            fir.append(clamp16(sum(h[n] * taps[n] for n in range(8)) >> 7))   # oracle: one sum
        out_l = clamp16((main_l * s8(r[0x0C]) >> 7) + (fir[0] * s8(r[0x2C]) >> 7))
        out_r = clamp16((main_r * s8(r[0x1C]) >> 7) + (fir[1] * s8(r[0x3C]) >> 7))
        if not r[0x6C] & 0x20:
            for ch, mix in ((0, echo_l), (1, echo_r)):
                val = clamp16(clamp16(mix) + (fir[ch] * s8(r[0x0D]) >> 7))
                a = (base + 2 * ch) & 0xFFFF
                ram[a], ram[(a + 1) & 0xFFFF] = val & 0xFF, val >> 8 & 0xFF
        if self.echo_off == 0:
            self.echo_len = (r[0x7D] & 0xF) * 0x800
        self.echo_off += 4
        if self.echo_off >= self.echo_len:
            self.echo_off = 0
        if r[0x6C] & 0xC0:                                   # oracle: bit 7 mutes too
            out_l = out_r = 0
        return out_l, out_r


# --- the stream format of crates/slopgb-snes-apu/tests/dsp_oracle/stream.rs ---
def parse(text):
    streams = []
    for raw in text.splitlines():
        f = raw.split('#')[0].split()
        if not f:
            continue
        if f[0] == 'stream':
            streams.append((f[1], int(f[2]), []))
        else:
            streams[-1][2].append((f[0], int(f[1]), int(f[2], 16), f[3]))
    return streams


def run(stream):
    name, n, events = stream
    ram = bytearray(0x10000)
    d = Dsp()
    rows = []
    e = 0
    for i in range(n):
        while e < len(events) and events[e][1] == i:
            kind, _, a, b = events[e]
            if kind == 'reg':
                d.write(a, int(b, 16))
            else:
                for q, byte in enumerate(bytes.fromhex(b)):
                    ram[(a + q) & 0xFFFF] = byte
            e += 1
        left, right = d.sample(ram)
        rows.append((i, left, right, [d.read(v << 4 | 8) for v in range(8)],
                     [d.read(v << 4 | 9) for v in range(8)], d.read(0x7C)))
    return rows, ram


def fnv(h, data):
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def hash_line(stream):
    rows, ram = run(stream)
    h = 0xCBF29CE484222325
    for _, left, right, envx, outx, endx in rows:
        h = fnv(h, (left & 0xFFFF).to_bytes(2, 'little') + (right & 0xFFFF).to_bytes(2, 'little')
                + bytes(envx) + bytes(outx) + bytes([endx]))
    return f'{stream[0]} {h:016x} {fnv(0xCBF29CE484222325, ram):016x}'


def fuzz_seed(args):
    import subprocess
    oracle, seed = args
    text = subprocess.run([oracle, '--fuzz', str(seed)], capture_output=True, text=True, check=True).stdout
    want = subprocess.run([oracle, '--hash', '-'], input=text, capture_output=True, text=True,
                          check=True).stdout.strip()
    return seed, hash_line(parse(text)[0]) == want


if __name__ == '__main__' and sys.argv[1:2] == ['--fuzz']:
    import multiprocessing
    oracle, first, last = sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    with multiprocessing.get_context('fork').Pool(os.cpu_count()) as pool:
        res = pool.map(fuzz_seed, [(oracle, n) for n in range(first, last + 1)], chunksize=8)
    bad = [n for n, ok in res if not ok]
    print(f'seeds {first}-{last}: {len(res) - len(bad)} equal, {len(bad)} differ {bad[:20]}')
    sys.exit(1 if bad else 0)
elif __name__ == '__main__':
    texts = [open(p).read() for p in sys.argv[1:]] or [sys.stdin.read()]
    for text in texts:
        for st in parse(text):
            print(hash_line(st))
