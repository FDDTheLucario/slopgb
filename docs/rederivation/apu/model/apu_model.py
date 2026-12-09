#!/usr/bin/env python3
"""Executable form of docs/rederivation/apu.md, "Analysis: task 3" and "Analysis: task 7":
clock tree, sequencer, pulse period counters and the sweep unit, in real dots.

It consumes the CPU side of an oracle trace (oracle_trace.py) and predicts, per machine cycle,
whether each pulse output is high (PCM12) and NR52 bits 0-1. Envelopes, the wave and noise
channels and the boot hand-off state are not modelled: comparison starts at the first power-off
write, and kernels must use envelope period 0.

  apu_model.py <rom> <model> <frames>     prints (mismatching cycles, cycles compared, first mismatches)
"""
import math, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
DUTY = {0:{7}, 1:{0,7}, 2:{0,5,6,7}, 3:{1,2,3,4,5,6}}
class Rev:
    def __init__(s, model):
        s.model = model
        s.cgb_c = model == 'cgb'
        s.dmg = model in ('dmg','mgb','sgb','sgb2')
        s.enter, s.leave = 65548, 131077            # real dots of a pause
        s.pulse_early = 2 if s.cgb_c else 0         # C: pulse counters run on the opposite 1 MHz phase
        s.capture = 3                                # first 1 MHz edge >= write + capture
        s.read_late = 4 if s.cgb_c else 0            # C: PCM12 shows a rise this late
        s.w3 = 3 if s.cgb_c else 1                   # NRx3 reload window, dots after the tick
        s.w4 = {'agb':1,'cgb':3}.get(model, 2)       # NRx4 reload window
        s.sweep_hold = 2 if s.dmg else 6             # restart holds the sweep timer this long from the capture edge
        s.fall_lead = 3                              # single speed: the divider bit falls this many dots before the cycle end at which FF04 shows it
        s.dE, s.dL = 65544, 262152                   # divider counts through a pause
class Pulse:
    def __init__(s): s.reset()
    def reset(s):
        s.on=False; s.dac=False; s.per=0; s.duty=0; s.pos=0; s.latch=False; s.next=None; s.vol=0; s.nr2=0
        s.rise_at=-10**12; s.last=None; s.len=0; s.len_en=False
class Sweep:
    def __init__(s): s.reset()
    def reset(s):
        s.pace=0; s.neg=False; s.step=0; s.timer=0; s.shadow=0; s.count=0; s.adad=None; s.a=0; s.b=0; s.neg_calc=False; s.hold_until=-10**12; s.frozen=0; s.from_restart=False
class Apu:
    def __init__(s, model):
        s.r = Rev(model); s.ch = {1:Pulse(), 2:Pulse()}; s.sw = Sweep()
        s.power=True; s.g1=3; s.g2=3; s.E=0; s.D=None; s.drift=0; s.ev=[]; s.log=[]
    # grids
    def edge1(s, t): return s.g1 + 4*math.ceil((t - s.g1)/4)           # 1 MHz edge >= t
    def edge2(s, t): return s.g2 + 2*math.ceil((t - s.g2)/2)           # 2 MHz edge >= t
    def opp(s, t):  g = s.g1 + 2; return g + 4*math.ceil((t - g)/4)    # opposite-phase edge >= t
    def bit(s, D, ds): return (D >> (13 if ds else 12)) & 1
    # time
    def run_to(s, R):
        while True:
            c1 = [(c.next, 0, n) for n, c in s.ch.items() if c.next is not None and c.next <= R]
            c2 = [(t, 1, 0) for t in s.ev[:1] if t <= R]
            c3 = [(s.sw.adad, 2, 0)] if s.sw.adad is not None and s.sw.adad <= R else []
            q = sorted(c1 + c2 + c3)
            if not q: break
            t, kind, n = q[0]
            if kind == 0:
                if s.ch[n].on: s.tick(s.ch[n], t)
                else: s.ch[n].next = None       # the period counter stops with the channel
            elif kind == 1: s.ev.pop(0); s.event(t)
            else: s.sw.adad = None; s.calc(t)
    def tick(s, c, t):
        c.pos = (c.pos + 1) & 7; new = c.pos in DUTY[c.duty]
        if new and not c.latch: c.rise_at = t
        c.latch = new; c.next = t + 4*(2048 - c.per); c.last = t
    def event(s, t):
        if not s.power: return
        s.E = (s.E + 1) & 7
        if s.E % 2 == 0:
            for c in s.ch.values():
                if c.len_en and c.len > 0:
                    c.len -= 1
                    if c.len == 0: c.on = False
        if s.E % 4 == 0: s.sweep_clock(t)
    # sweep
    def sweep_clock(s, t):
        w = s.sw
        if t < w.hold_until: return
        if w.timer == 0: w.timer = 7                 # the 3-bit timer wraps: pace 0 counts as 8
        else: w.timer -= 1
        if w.timer == 0 and w.pace != 0: s.sweep_tick(t)
    def adder(s):
        w = s.sw
        return w.a + w.b + (1 if w.neg else 0)       # the carry-in is NR10's live direction bit
    def overflow(s):
        return (not s.sw.neg) and s.adder() > 0x7FF
    def sweep_tick(s, t):
        w = s.sw; c = s.ch[1]
        w.timer = w.pace
        if w.adad is not None and w.from_restart:     # the trigger's calculation still in flight (oracle only)
            b = w.shadow >> w.count
            w.a = 0; w.b = (b ^ 0x7FF) if w.neg else b
        if w.step != 0 and c.on and not s.overflow():
            c.per = s.adder() & 0x7FF
            if c.last is not None and t <= c.last + s.r.w3: c.next = c.last + 4*(2048 - c.per)   # as a register write: the tick's reload window
        w.shadow = c.per; w.count = w.step; w.frozen = 0; w.from_restart = False
        w.adad = s.opp(t + 1) + 4*w.count
    def calc(s, t):
        w = s.sw; c = s.ch[1]
        b = w.shadow >> w.count
        w.a = c.per; w.b = (b ^ 0x7FF) if w.neg else b; w.neg_calc = w.neg_calc or w.neg
        if s.overflow(): c.on = False
    def out(s, c, R):
        if not (s.power and c.on and c.latch): return 0
        if R < c.rise_at + s.r.read_late: return 0
        return c.vol
    # CPU side
    def write(s, a, v, R, ds):
        r = s.r
        if a == 0x04:
            if s.D is not None and s.bit(s.D, ds): s.ev.append(s.edge2(R - (0 if ds else s.r.fall_lead))); s.ev.sort()   # the clear is a fall like any other
            s.D = 0; return
        if a == 0x26:
            on = bool(v & 0x80)
            if on and not s.power:
                s.power = True; s.E = 0
                s.g2 = R + (4 if ds else 3)
                if not r.cgb_c: s.g1 = s.g2
                if s.D is not None and not s.bit((s.D + 4) & 0xFFFF, ds): s.event(R)
            elif not on and s.power:
                s.power = False; s.ev = []
                for c in s.ch.values():
                    l = c.len; c.reset()
                    if r.dmg: c.len = l
                s.sw.reset()
                if r.cgb_c: s.g1 = R + (4 if ds else 3)
            return
        if not s.power:
            return
        if a == 0x10:
            w = s.sw
            pace = (v >> 4) & 7; neg = bool(v & 8); step = v & 7
            if w.adad is not None and step == 0 and w.step != 0:
                w.frozen = 1; w.adad = None                 # step 0 gates the shift clock: the calculation stalls
            elif w.frozen and step != 0:
                w.frozen = 0; w.adad = s.edge2(R + 1)       # and completes at once when the step is not 0 again (oracle only)
            was0 = w.pace == 0
            w.pace = pace; w.step = step
            if w.neg and not neg and w.neg_calc: s.ch[1].on = False
            w.neg = neg
            if s.overflow(): s.ch[1].on = False
            if was0 and pace != 0 and w.timer == 0 and R >= w.hold_until:
                s.sweep_tick(s.edge2(R + 1))                # a timer waiting at its end fires as soon as the pace is not 0
            return
        for n, base in ((1, 0x10), (2, 0x15)):
            c = s.ch[n]
            if a == base+1: c.duty = v >> 6; c.len = 64 - (v & 63)
            elif a == base+2:
                c.nr2 = v; c.dac = bool(v & 0xF8)
                if not c.dac: c.on = False
            elif a == base+3:
                c.per = (c.per & 0x700) | v
                if c.last is not None and R <= c.last + r.w3: c.next = c.last + 4*(2048 - c.per)
            elif a == base+4:
                c.per = (c.per & 0xFF) | ((v & 7) << 8)
                if c.last is not None and R <= c.last + r.w4: c.next = c.last + 4*(2048 - c.per)
                was = c.len_en; c.len_en = bool(v & 0x40)
                if c.len_en and not was and s.E % 2 == 0 and c.len > 0:
                    c.len -= 1
                    if c.len == 0 and not v & 0x80: c.on = False
                if v & 0x80:
                    if c.len == 0:
                        c.len = 64
                        if c.len_en and s.E % 2 == 0: c.len = 63
                    e = s.edge1(R + r.capture)
                    start = e + (0 if c.on else 4)
                    c.next = start + 4*(2048 - c.per) - r.pulse_early; c.last = None
                    if not c.on: c.latch = False        # from off the output is low until the first tick
                    c.on = c.dac; c.vol = c.nr2 >> 4
                    if n == 1:
                        w = s.sw
                        w.timer = w.pace; w.a = 0; w.b = 0; w.neg_calc = False; w.shadow = c.per; w.count = w.step; w.frozen = 0
                        w.hold_until = e + r.sweep_hold
                        w.adad = (s.opp(start + 1) + 4*w.count) if w.step else None; w.from_restart = True
    def step(s, e, prev):
        R = e['T'] - s.drift; ds = e['ds']
        if s.D is not None:
            nD = (s.D + 4) & 0xFFFF
            if s.bit(s.D, ds) and not s.bit(nD, ds): s.ev.append(s.edge2(R - (0 if ds else s.r.fall_lead))); s.ev.sort()
            s.D = nD
        elif prev is not None and e['div'] == ((prev['div'] + 1) & 0xFF):
            s.D = e['div'] << 8
            if s.bit((s.D - 4) & 0xFFFF, ds) and not s.bit(s.D, ds): s.ev.append(s.edge2(R - (0 if ds else s.r.fall_lead)))
        s.run_to(R)
        pcm = (s.out(s.ch[1], R) & 15) | (s.out(s.ch[2], R) << 4)
        nr = (1 if s.ch[1].on and s.power else 0) | (2 if s.ch[2].on and s.power else 0)
        if e['k'] == 'w' and e['a'] >= 0xFF00: s.write(e['a'] & 0xFF, e['v'], R, ds)
        return pcm, nr
    def stop(s, e):
        ds_before = 1 - e['ds']
        t0 = e['t0'] - s.drift
        s.run_to(t0)
        real = s.r.enter if e['ds'] else s.r.leave
        s.drift += e['span'] - real
        if s.D is not None:
            n = s.r.dE if e['ds'] else s.r.dL
            sh = 13 if ds_before else 12
            D0 = s.D; D1 = D0 + n
            per = 1 << (sh + 1); rate = 2 if ds_before else 1
            k = (D0 // per + 1) * per
            while k <= D1:
                s.ev.append(s.edge2(t0 + (k - D0) // rate)); k += per
            if (D1 >> sh) & 1: s.ev.append(s.edge2(t0 + real - 2))
            s.ev.sort()
        s.D = 0
    def check(s, tr, verbose=3, pcm_mask=0xFF, lo=None):
        bad = 0; first = []; prev = None; n = 0; armed = False
        for e in tr:
            if e['k'] == 'STOP': s.stop(e); prev = None; continue
            pcm, nr = s.step(e, prev); prev = e
            if not armed:
                if e['k'] == 'w' and e['a'] == 0xFF26 and not e['v'] & 0x80: armed = True
                continue
            n += 1
            gp = e['p12']; gn = e['nr52'] & 3
            p_ok = all((((pcm >> sh) & 15) != 0) == (((gp >> sh) & 15) != 0) for sh in (0, 4) if (pcm_mask >> sh) & 15)
            if not p_ok or nr != gn:
                bad += 1
                if len(first) < verbose: first.append((e['T'], e['ml'], f"pcm {pcm:02X}/{gp:02X} nr52 {nr}/{gn}"))
        return bad, n, first
if __name__ == '__main__':
    from oracle_trace import trace_iter
    rom, model, frames = sys.argv[1], sys.argv[2], int(sys.argv[3])
    print(Apu(model).check(trace_iter(rom, model, frames)))
