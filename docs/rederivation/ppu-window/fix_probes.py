#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Oracle probes for the ppu-window fix session (implementation role).

Builds small ROMs with rgbasm / rgblink into a work directory, runs the
oracle (`~/.cache/slopgb-oracle/obs_trace`, run only) and this tree's
`obs_trace` example, and compares the per-line framebuffer hashes and the
M-cycle records. Nothing here is hardware evidence.

    python3 -I docs/rederivation/ppu-window/fix_probes.py <workdir> <local obs_trace> <probe> [args]

Every line runs the same STAT mode-2 handler from a NOP sled (its first
M-cycle at p = 38 single speed). The handler writes SCX and WX from two
per-line tables at p = 50 and 66, then the kernel's writes, then sets LCDC
back to `lcdc` in HBlank, preloads the next line's table entries and
returns to the sled. The BG map holds a different tile in each of its 32
columns; the window map one tile of its own.
"""
import os
import subprocess
import sys

ORACLE = os.path.expanduser("~/.cache/slopgb-oracle/obs_trace")

TEMPLATE = """
SECTION "stat", ROM0[$48]
    jp isr
SECTION "entry", ROM0[$100]
    jp main
SECTION "hdr", ROM0[$143]
    db $C0
SECTION "main", ROM0[$150]
main:
    di
    ld sp, $FFFE
    xor a
    ldh [$FFFF], a
{speed}
    ld b, $91
    call waitly
    xor a
    ldh [$FF40], a
    ld hl, $8000            ; tile t (0..63): every row lo = t, hi = t * 37
    ld c, 0
.tl: ld b, 8
.tr: ld a, c
    ld [hl+], a
    ld e, a
    add a
    add a
    add a
    add e                   ; 9t
    ld d, a
    add a
    add a                   ; 36t
    add e                   ; 37t
    ld [hl+], a
    dec b
    jr nz, .tr
    inc c
    ld a, c
    cp 64
    jr nz, .tl
    ld hl, $9800            ; BG map: column c holds tile c + 1
    ld d, 32
.mr: ld c, 1
    ld b, 32
.mc: ld a, c
    ld [hl+], a
    inc c
    dec b
    jr nz, .mc
    dec d
    jr nz, .mr
    ld bc, $0400            ; window map ($9C00): tile 63
.m1: ld a, 63
    ld [hl+], a
    dec bc
    ld a, b
    or c
    jr nz, .m1
    ld a, $E4
    ldh [$FF47], a
    ld a, $80
    ldh [$FF68], a
    ld hl, pal
    ld b, 8
.p: ld a, [hl+]
    ldh [$FF69], a
    dec b
    jr nz, .p
{init}
    ld a, {lcdc}
    ldh [$FF40], a
    ld hl, tab_scx
    ld b, [hl]
    inc h
    ld c, [hl]
    ld a, c
    ldh [$FF4B], a
    ld a, b
    ldh [$FF43], a
    ld d, 3
.w: ldh a, [$FF41]
    and d
    cp d
    jr nz, .w
    ld a, $20
    ldh [$FF41], a
    xor a
    ldh [$FF0F], a
    ld a, 2
    ldh [$FFFF], a
    ei
    jp sled
SECTION "sled", ROM0[$0400]
sled:
    ds $0C00, 0
SECTION "isr", ROM0[$1000]
isr:
    ld a, b
    ldh [$FF43], a
    ld a, c
    ldh [$FF4B], a
{kernel}
    ldh a, [$FF44]
    inc a
    ld l, a
    ld h, HIGH(tab_scx)
    ld b, [hl]
    inc h
    ld c, [hl]
    ld sp, $FFFE
    ei
    jp sled
SECTION "pal", ROM0[$3E00]
pal: db $FF,$7F,$EF,$3D,$E7,$1C,$00,$00
SECTION "sub", ROM0[$3F00]
waitly:
    ld c, $44
.l: ldh a, [c]
    cp b
    jr nz, .l
    ret
SECTION "tab_scx", ROM0[$2000]
tab_scx:
    db {scx}
SECTION "tab_wx", ROM0[$2100]
tab_wx:
    db {wx}
"""

# The handler's first M-cycle; its kernel starts 8 M-cycles later.
P0 = 38
KSTART = P0 + 32
SPEED = """    ld a, 1
    ldh [$FF4D], a
    stop
    nop"""


def kernel(writes, p0=KSTART, step=4):
    """writes: (reg, value, p), `ld a` + `ldh` with the write's M-cycle at p.
    `step` is dots per M-cycle (2 in double speed)."""
    out, p = [], p0
    for reg, val, want in writes:
        start = want - 4 * step
        assert start >= p and (start - p) % step == 0, (reg, want, p)
        out += ["    nop"] * ((start - p) // step)
        out += [f"    ld a, ${val:02X}", f"    ldh [$FF{reg:02X}], a"]
        p = start + 5 * step
    return "\n".join(out)


def build(work, name, lcdc, scx, wx, writes=(), init="", ds=False):
    step = 2 if ds else 4
    asm = TEMPLATE.format(
        speed=SPEED if ds else "",
        init=init,
        lcdc=f"${lcdc:02X}",
        kernel=kernel(list(writes) + [(0x40, lcdc, 322 if not ds else 320)], P0 + 8 * step if ds else KSTART, step),
        scx=",".join(str(v) for v in scx),
        wx=",".join(str(v) for v in wx),
    )
    base = os.path.join(work, name)
    with open(base + ".asm", "w") as f:
        f.write(asm)
    subprocess.run(["rgbasm", "-o", base + ".o", base + ".asm"], check=True)
    subprocess.run(["rgblink", "-p", "0", "-o", base + ".gb", base + ".o"], check=True)
    return base + ".gb"


def run(binary, rom, model, frames, env=None, dump=None):
    cmd = [binary, rom, model, str(frames)] + (["--dump", str(dump)] if dump is not None else [])
    e = dict(os.environ)
    e.update(env or {})
    return subprocess.run(cmd, capture_output=True, text=True, check=True, env=e).stdout.splitlines()


def frame_lines(trace, n):
    f = [ln for ln in trace if ln.startswith("F ")][n]
    h = f.split("lines=")[1]
    return [h[i:i + 8] for i in range(0, len(h), 8)]


def diff_lines(a, b):
    return [i for i in range(min(len(a), len(b))) if a[i] != b[i]]


def mode0_dots(trace_dump, ds=False):
    """Per LY, the first M-cycle record's T of mode 0 (debug STAT), from a
    dumped frame: returns {ly: T mod 456 of the first mode-0 record after a
    mode-3 one}."""
    out = {}
    prev = None
    t = None
    step = []
    for ln in trace_dump + ["S"]:
        if ln.startswith("S"):
            for i, m in enumerate(step):
                m["T"] = t - (2 if ds else 4) * (len(step) - i)
                if prev and prev["ly"] == m["ly"] and prev["stat"] & 3 == 3 and m["stat"] & 3 == 0:
                    out.setdefault(m["ly"], m["T"])
                prev = m
            step = []
            if len(ln) > 2:
                t = int.from_bytes(bytes.fromhex(ln[2:])[17:25], "little")
        elif ln.startswith("M ") and t is not None:
            r = bytes.fromhex(ln.split()[1])
            step.append(dict(stat=r[3], ly=r[4]))
    return out


def lines_table(n_scx, wxs):
    scx = [(i % n_scx) for i in range(256)]
    wx = [wxs[(i // n_scx) % len(wxs)] for i in range(256)]
    scx[144] = scx[0]
    wx[144] = wx[0]
    return scx, wx


def main():
    work, local, probe = sys.argv[1], sys.argv[2], sys.argv[3]
    args = sys.argv[4:]
    if probe == "column":
        # LCDC.5 cleared at p on every line; SCX 0..15 by line, WX by band.
        model, frames = args[0], 10
        ds = len(args) > 3 and args[3] == "ds"
        ks = [int(k) for k in args[2].split(",")]
        wxs = [7, 8, 11, 15, 16, 20, 23, 30, 40]
        scx, wx = lines_table(16, wxs)
        for p in [int(v) for v in args[1].split(",")]:
            rom = build(work, f"col_{model}_{p}{'_ds' if ds else ''}", 0xF1, scx, wx,
                        [(0x40, 0xD1, p)], ds=ds)
            o = frame_lines(run(ORACLE, rom, model, frames), frames - 1)
            res = []
            for k in ks:
                lo = frame_lines(run(local, rom, model, frames, {"SLOPGB_K": str(k), "SLOPGB_KM": os.environ.get("KM", "0")}), frames - 1)
                d = diff_lines(lo, o)
                res.append(f"k{k}:{len(d)}" + (f"[{','.join(map(str, d[:int(os.environ.get('SHOW', '12'))]))}]" if d else ""))
            print(p, " ".join(res), flush=True)


if __name__ == "__main__":
    main()


def per_line(work, local, model, p, ks, km, ds=False, wxs=(7, 8, 11, 15, 16, 20, 23, 30, 40), n_scx=16, frames=10):
    """For each line, the offsets k whose local picture matches the oracle's."""
    scx, wx = lines_table(n_scx, list(wxs))
    rom = build(work, f"pl_{model}_{p}{'_ds' if ds else ''}", 0xF1, scx, wx, [(0x40, 0xD1, p)], ds=ds)
    o = frame_lines(run(ORACLE, rom, model, frames), frames - 1)
    ok = {i: [] for i in range(144)}
    for k in ks:
        lo = frame_lines(run(local, rom, model, frames, {"SLOPGB_K": str(k), "SLOPGB_KM": str(km)}), frames - 1)
        for i in range(144):
            if lo[i] == o[i]:
                ok[i].append(k)
    for i in range(144):
        print(f"p{p} line {i:3} scx {scx[i]:2} wx {wx[i]:3}: {ok[i]}")


if __name__ == "__main__" and len(sys.argv) > 3 and sys.argv[3] == "perline":
    a = sys.argv[4:]
    per_line(sys.argv[1], sys.argv[2], a[0], int(a[1]), range(-16, 17), int(a[2]), ds=len(a) > 3 and a[3] == "ds")


def records(binary, rom, model, frame, ds=False, env=None):
    """The dumped frame's M-cycle records with start T, debug STAT and LY."""
    out, step, t = [], [], None
    for ln in run(binary, rom, model, frame + 1, env, dump=frame) + ["S"]:
        if ln.startswith("S"):
            for i, m in enumerate(step):
                m["T"] = t - (2 if ds else 4) * (len(step) - i)
                out.append(m)
            step = []
            if len(ln) > 2:
                t = int.from_bytes(bytes.fromhex(ln[2:])[17:25], "little")
        elif ln.startswith("M ") and t is not None:
            f = ln.split()
            r = bytes.fromhex(f[1])
            step.append(dict(stat=r[3], ly=r[4], kind=f[2], addr=int(f[3], 16), val=int(f[4], 16)))
    return out


def m0_per_line(recs):
    """Per LY: (first mode-0 record after a mode-3 one, relative to the LY change record)."""
    start, out, prev = {}, {}, None
    for m in recs:
        if prev is not None and m["ly"] != prev["ly"]:
            start[m["ly"]] = m["T"]
        if prev is not None and m["ly"] == prev["ly"] and prev["stat"] & 3 == 3 and m["stat"] & 3 == 0 \
                and m["ly"] in start and m["ly"] not in out:
            out[m["ly"]] = m["T"] - start[m["ly"]]
        prev = m
    return out


def m0_probe(work, local, model, writes, ds, wxs, n_scx, frame=9, tag="m0"):
    scx, wx = lines_table(n_scx, list(wxs))
    rom = build(work, tag, 0xF1, scx, wx, writes, ds=ds)
    o = m0_per_line(records(ORACLE, rom, model, frame, ds))
    lo = m0_per_line(records(local, rom, model, frame, ds))
    return scx, wx, o, lo


if __name__ == "__main__" and len(sys.argv) > 3 and sys.argv[3] == "m0":
    # m0 <model> <clear p list> <ds|ss> <wx list> [n_scx]
    a = sys.argv[4:]
    ds = a[2] == "ds"
    wxs = [int(v) for v in a[3].split(",")]
    n = int(a[4]) if len(a) > 4 else 8
    for p in [int(v) for v in a[1].split(",")]:
        scx, wx, o, lo = m0_probe(sys.argv[1], sys.argv[2], a[0], [(0x40, 0xD1, p)], ds, wxs, n, tag=f"m0_{a[0]}_{p}_{a[2]}")
        rows = []
        for ly in range(1, 1 + n * len(wxs)):
            if ly in o or ly in lo:
                mark = "" if o.get(ly) == lo.get(ly) else " *"
                rows.append(f"s{scx[ly]}w{wx[ly]}:{o.get(ly)}/{lo.get(ly)}{mark}")
        print(f"p{p}", " ".join(rows), flush=True)


if __name__ == "__main__" and len(sys.argv) > 3 and sys.argv[3] == "m0w":
    # m0w <model> <ss|ds> <wx list> <n_scx> <reg:val:p,...> [<reg:val:p,...> ...]: one ROM per write set
    a = sys.argv[4:]
    ds = a[1] == "ds"
    wxs = [int(v) for v in a[2].split(",")]
    n = int(a[3])
    for spec in a[4:]:
        writes = [tuple(int(x, 16) if i < 2 else int(x) for i, x in enumerate(w.split(":"))) for w in spec.split(",")]
        tag = "m0w_" + a[0] + "_" + spec.replace(":", "_").replace(",", "-") + "_" + a[1]
        scx, wx, o, lo = m0_probe(sys.argv[1], sys.argv[2], a[0], writes, ds, wxs, n, tag=tag)
        rows = []
        for ly in range(1, 1 + n * len(wxs)):
            if ly in o or ly in lo:
                mark = "" if o.get(ly) == lo.get(ly) else " *"
                rows.append(f"s{scx[ly]}w{wx[ly]}:{o.get(ly)}/{lo.get(ly)}{mark}")
        print(spec, " ".join(rows), flush=True)


def oam_init(xs, tile=2):
    out = ["    ld hl, $FE00"]
    for k, x in enumerate(xs):
        out += [f"    ld a, {16 + 8 * k}", "    ld [hl+], a", f"    ld a, {x}", "    ld [hl+], a",
                f"    ld a, {tile}", "    ld [hl+], a", "    xor a", "    ld [hl+], a"]
    return "\n".join(out) + "\n"


if __name__ == "__main__" and len(sys.argv) > 3 and sys.argv[3] == "obj":
    # obj <model> <ss|ds> <wx list> <object X list (10)> [env K=V]: band k (lines 8k..8k+7) has one object
    # at X_k, SCX 0..7 by line. Prints lines whose record or picture differs from the oracle.
    a = sys.argv[4:]
    ds = a[1] == "ds"
    xs = [int(v) for v in a[3].split(",")]
    env = dict(kv.split("=") for kv in a[4:] if "=" in kv and ":" not in kv)
    writes = [tuple(int(x, 16) if i < 2 else int(x) for i, x in enumerate(w.split(":")))
              for spec in a[4:] if ":" in spec for w in spec.split(",")]
    for w in [int(v) for v in a[2].split(",")]:
        scx, wx = lines_table(8, [w])
        tag = "_".join(f"{r:x}{v:x}{q}" for r, v, q in writes)
        rom = build(sys.argv[1], f"obj_{a[0]}_{w}_{a[1]}_{tag}", 0xF3, scx, wx, writes, init=oam_init(xs), ds=ds)
        ro, rl = records(ORACLE, rom, a[0], 9, ds), records(sys.argv[2], rom, a[0], 9, ds, env)
        o, lo = m0_per_line(ro), m0_per_line(rl)
        po = frame_lines(run(ORACLE, rom, a[0], 10), 9)
        pl = frame_lines(run(sys.argv[2], rom, a[0], 10, env), 9)
        bad = [f"{ly}(x{xs[ly // 8]}s{scx[ly]}:{o.get(ly)}/{lo.get(ly)}{'' if po[ly] == pl[ly] else 'P'})"
               for ly in range(1, 80) if o.get(ly) != lo.get(ly) or po[ly] != pl[ly]]
        print(f"wx{w}", len(bad), " ".join(bad[:24]), flush=True)


def save_compare(work, loader, rom, model, at, frames=30):
    """The oracle saves at T-cycle `at` and traces on; `loader` (a scratch example,
    not kept in the tree: `obs_trace`'s `trace::machine`, `GameBoy::load_state` of
    argv[4], then `trace::trace` for argv[3] frames) loads that state and traces
    `frames` frames. Returns the first differing line index (None if equal)."""
    f = os.path.join(work, "st.state")
    o = run(ORACLE, rom, model, frames, None) if False else subprocess.run(
        [ORACLE, rom, model, str(frames), "--save-at", str(at), f], capture_output=True, text=True, check=True).stdout.splitlines()
    i = next(k for k, ln in enumerate(o) if ln.startswith("save "))
    theirs = [o[0]] + o[i + 1:]
    pr = subprocess.run([loader, rom, model, str(frames), f], capture_output=True, text=True, check=True)
    ours = pr.stdout.splitlines()
    o[i] = o[i] + " " + pr.stderr.strip().replace("LOADED ", "")
    d = next((k for k in range(max(len(ours), len(theirs))) if (ours[k:k + 1] or [None]) != (theirs[k:k + 1] or [None])), None)
    return d, o[i]
