#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-only
"""Oracle probes for ppu-window analysis task 2.

Builds small ROMs with rgbasm / rgblink into $TMPDIR (or the directory given as
the first argument), runs the oracle (`~/.cache/slopgb-oracle/obs_trace`, run
only) and prints one TSV row per measurement. Nothing here is hardware
evidence: it records what the oracle does where no row decides.

    python3 -I docs/rederivation/ppu-window/task2_probes.py [workdir] > task2-probes.tsv

Reading a dump: an `S` line is the CPU state after a step (bytes 17..24 the
T-cycle count, little endian) and the `M` lines after it are that step's
M-cycles (10 debug-read bytes: DIV TIMA IF STAT LY ..., then the access). An
M-cycle's start dot is `T - 4 * (n - i)` for the i-th of n. `p` is anchored on
the ROM's own LCD enable: line 1's p = 0 is 450 dots after the enabling
M-cycle starts (line-start-timeline.md, "Rung -> p").
"""
import os
import subprocess
import sys

ORACLE = os.path.expanduser("~/.cache/slopgb-oracle/obs_trace")
WORK = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("TMPDIR", ".")

# The first M-cycle of the mode-2 handler at $1000 (reached by `jp` from $48
# out of a NOP sled) is sampled at p = 38 on lines 1..143, both models
# (gambatte window/late_disable_1: 11 NOPs, `ld a`, `ldh` -> the write at 98).
P0 = 38

TEMPLATE = """
SECTION "stat", ROM0[$48]
    jp isr
SECTION "entry", ROM0[$100]
    jp main
SECTION "hdr", ROM0[$143]
    db $C0
SECTION "main", ROM0[$150]
main:
    xor a
    ldh [$FFFF], a
    ld b, $91
    call waitly
    xor a
    ldh [$FF40], a          ; LCD off in VBlank: VRAM and OAM set-up
    ld hl, $8000            ; tile 0 blank
    ld b, 16
.c0: xor a
    ld [hl+], a
    dec b
    jr nz, .c0
    ld a, 1                 ; tile 1: row k has one dark pixel, at column 7 - k
    ld b, 8
.t: ld [hl+], a
    inc hl
    add a
    dec b
    jr nz, .t
    ld hl, $9800            ; BG map: tile 0
    ld bc, $0400
.m0: xor a
    ld [hl+], a
    dec bc
    ld a, b
    or c
    jr nz, .m0
    ld bc, $0400            ; window map ($9C00): tile 1
.m1: ld a, 1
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
    ld c, $41
    ld b, 3
.w: ldh a, [c]
    and b
    cp b
    jr nz, .w
    ld a, {stat}
    ldh [c], a
    xor a
    ldh [$FF0F], a
    ld a, {ie}
    ldh [$FFFF], a
    ei
SECTION "isr", ROM0[$1000]
isr:
{kernel}
.spin: jr .spin
SECTION "pal", ROM0[$3E00]
pal: db $FF,$7F,$EF,$3D,$E7,$1C,$00,$00
SECTION "sub", ROM0[$3F00]
waitly:
    ld c, $44
.l: ldh a, [c]
    cp b
    jr nz, .l
    ret
"""


def setreg(pairs):
    return "\n".join(f"    ld a, ${v:02X}\n    ldh [$FF{r:02X}], a" for r, v in pairs)


def oam(y, x):
    return f"    ld hl, $FE00\n    ld a, {y}\n    ld [hl+], a\n    ld a, {x}\n    ld [hl+], a\n    xor a\n    ld [hl+], a\n    ld [hl+], a\n"


def kernel(writes):
    """writes: (reg, value, p). `ld a` + `ldh` with the write M-cycle at p."""
    out, p = [], P0
    for reg, val, want in writes:
        start = want - 16
        assert start >= p and (start - p) % 4 == 0, (reg, want, p)
        out += ["    nop"] * ((start - p) // 4)
        out += [f"    ld a, ${val:02X}", f"    ldh [$FF{reg:02X}], a"]
        p = start + 20
    return "\n".join(out)


SKIP_FRAME = "    ld b, $91\n    call waitly\n"   # handler one frame later: its frame is drawn


def build(name, regs, lcdc, writes=(), obj=None, after=""):
    init = (oam(*obj) if obj else "") + setreg(regs) + f"\n    ld a, ${lcdc:02X}\n    ldh [$FF40], a\n" + after
    asm = TEMPLATE.format(init=init, kernel=kernel(writes), stat="$20" if writes else "$00", ie="2" if writes else "0")
    base = os.path.join(WORK, name)
    with open(base + ".asm", "w") as f:
        f.write(asm)
    subprocess.run(["rgbasm", "-o", base + ".o", base + ".asm"], check=True)
    subprocess.run(["rgblink", "-p", "0", "-o", base + ".gb", base + ".o"], check=True)
    return base + ".gb"


def oracle(rom, model, frames, dump=None):
    cmd = [ORACLE, rom, model, str(frames)] + (["--dump", str(dump)] if dump is not None else [])
    return subprocess.run(cmd, capture_output=True, text=True, check=True).stdout.splitlines()


def mcycles(rom, model, frames):
    """M-cycles of frames 0..frames-1 with start dot T, line clock p, debug STAT and LY."""
    seen, out = set(), []
    for fr in range(frames):
        step = []
        t = None
        for ln in oracle(rom, model, frames, fr) + ["S"]:
            if ln.startswith("S"):
                for i, m in enumerate(step):
                    m["T"] = t - 4 * (len(step) - i)
                    if m["T"] not in seen:
                        seen.add(m["T"])
                        out.append(m)
                step = []
                if len(ln) > 2:
                    t = int.from_bytes(bytes.fromhex(ln[2:])[17:25], "little")
            elif ln.startswith("M ") and t is not None:
                f = ln.split()
                r = bytes.fromhex(f[1])
                step.append(dict(stat=r[3], ly=r[4], kind=f[2], addr=int(f[3], 16), val=int(f[4], 16)))
    out.sort(key=lambda m: m["T"])
    c, on = None, False
    for m in out:
        if m["kind"] == "w" and m["addr"] == 0xFF40:
            if m["val"] & 0x80 and not on:
                c = -(m["T"] + 450) % 456
            on = bool(m["val"] & 0x80)
        m["p"] = None if c is None else (m["T"] + c) % 456
    return out


def mode0_at(rom, model, ly=1, frames=4):
    """p of the first M-cycle record on line `ly` (first frame after the LCD enable
    in which the mode-2 handler, if any, ran) whose debug STAT shows mode 0."""
    ms = [m for m in mcycles(rom, model, frames) if m["p"] is not None]
    prev = None
    for m in ms:
        if m["ly"] == ly and prev is not None and prev["ly"] == ly and prev["stat"] & 3 == 3 and m["stat"] & 3 == 0:
            return m["p"]
        prev = m
    return None


def lines(rom, model, frames=10):
    h = [ln for ln in oracle(rom, model, frames) if ln.startswith("F ")][-1].split("lines=")[1]
    return [h[i:i + 8] for i in range(0, len(h), 8)]


_ref = {}


def decode(rom, model):
    """Per line: 'b' (all BG), a digit (tile 1's row + x offset, mod 8, over the whole
    line: the reference is tile 1 as the BG at SCX = j, where row k at offset j
    equals row k + j at offset 0), or '?'."""
    if model not in _ref:
        t = {}
        ref = lines(build("ref_bg1", [(0x43, 0), (0x42, 0)], 0x99), model)
        for n in range(8, 16):
            t[ref[n]] = str(n & 7)
        t[lines(build("ref_bg0", [(0x43, 0)], 0x91), model)[20]] = "b"
        _ref[model] = t
    return "".join(_ref[model].get(h, "?") for h in lines(rom, model))


def kernel_frame(rom, model, frames=6, ly=1):
    """(p of the first mode-0 record after the handler's first FF40 write on line `ly`,
    that frame's decoded lines). Needs after=SKIP_FRAME so the frame is drawn."""
    ms = [m for m in mcycles(rom, model, frames) if m["p"] is not None]
    tw = next(m["T"] for m in ms if m["kind"] == "w" and m["addr"] == 0xFF40 and m["ly"] == ly and m["stat"] & 0x20)
    e = next(m["p"] for m in ms if m["T"] > tw and m["stat"] & 3 == 0)
    fr = next(ln for ln in oracle(rom, model, frames) if ln.startswith("F ") and int(ln.split()[2]) > tw + 456)
    h = fr.split("lines=")[1]
    decode(build("ref_warm", [(0x43, 0)], 0x91), model)
    return e, "".join(_ref[model].get(h[i:i + 8], "?") for i in range(0, 8 * 6, 8))


def row(probe, model, setup, result, note):
    print("\t".join([probe, model, setup, str(result), note]), flush=True)


def main():
    print("probe\tmodel\tset-up\toracle\treading")
    for model in ("dmg", "cgb"):
        # 1. WX = 0 against SCX: mode-3 end on the 4-dot M-cycle grid, and the window pixel at x 0.
        for wx in (None, 0, 7):
            ends = []
            for s in range(8):
                regs = [(0x43, s), (0x4A, 0), (0x4B, 7 if wx is None else wx)]
                ends.append(mode0_at(build(f"len_{wx}_{s}", regs, 0xD1 if wx is None else 0xF1), model, ly=5))
            row("mode0-record", model, f"WX={wx} SCX=0..7 (None: window off)", ends,
                "a record at p shows mode 0 iff the line's mode-0 instant E <= p; bare E = 255 + SCX")
        for s in range(8):
            d = decode(build(f"wx0_{s}", [(0x4A, 0), (0x4B, 0), (0x43, s)], 0xF1), model)
            row("wx0-pixel", model, f"WX=0 WY=0 SCX={s}", d[8:16], "line n shows row n + x offset: offset = digit - (n & 7)")
        # 2. WX = 166: rows per line; WY in VBlank.
        for wy, s in ((0, 0), (1, 0), (5, 0), (0, 3)):
            d = decode(build(f"a6_{wy}_{s}", [(0x4A, wy), (0x4B, 0xA6), (0x43, s)], 0xF1), model)
            row("wxA6-rows", model, f"WX=A6 WY={wy} SCX={s}", d[:12] + ".." + d[136:], "digit = window row + SCX, b = BG line")
        for wy in (143, 144, 148, 153):
            d = decode(build(f"wy_{wy}", [(0x4A, wy), (0x4B, 7), (0x43, 0)], 0xF1), model)
            row("wy-vblank", model, f"WX=07 WY={wy}", d[:4] + ".." + d[140:], "a WY latch set in VBlank does not reach line 0")
        # 3. LCDC.5 cleared at p = 74 of line 1 and set again at p: is a held request met by a late set?
        for ox in (None, 16):
            obj = (17, ox) if ox else None
            base = [(0x4A, 0), (0x4B, 0x0F), (0x43, 0)]
            r = [mode0_at(build(f"set_{ox}_c", base, 0xF3, [(0x40, 0xD3, 74)], obj), model)]
            for pset in (98, 102, 106, 110, 114):
                r.append(mode0_at(build(f"set_{ox}_{pset}", base, 0xF3, [(0x40, 0xD3, 74), (0x40, 0xF3, pset)], obj), model))
            row("late-set", model, f"WX=0F (T=105) object X={ox}; clear only, then set at 98,102,106,110,114", r,
                "no object: window iff set at p <= 102 (rows: p <= T). An object on the pixel after the match does not extend it")
        # 4. An object on the pixel after a WX match that starts no window.
        for ox in (15, 16, 17):
            base = [(0x4A, 0), (0x4B, 0x0F), (0x43, 0)]
            a = mode0_at(build(f"obj_{ox}_off", base, 0xD3, [(0x40, 0xD3, 74)], (17, ox)), model)
            b = mode0_at(build(f"obj_{ox}_clr", base, 0xF3, [(0x40, 0xD3, 74)], (17, ox)), model)
            row("object-after-match", model, f"WX=0F object X={ox}: LCDC.5 clear all frame / cleared at p=74 of the line", [a, b],
                "DMG X=16: the object costs nothing once the WY latch is set and LCDC.5 is clear at the match")


    # 5. DMG WX = 166 carry line (line 1): LCDC.5 cleared at p1 and set at p2. Rows on lines 0..5
    #    (the netlist counts every fall of window mode; see the analysis), and the line's length.
    base = [(0x4A, 0), (0x4B, 0xA6), (0x43, 3)]
    for p1, p2 in ((54, 86), (54, 90), (54, 150), (54, 302), (150, 198), (150, 302), (230, 302), (270, 302), (302, 338)):
        e, d = kernel_frame(build(f"cnt_{p1}_{p2}", base, 0xF1, [(0x40, 0xD1, p1), (0x40, 0xF1, p2)], after=SKIP_FRAME), "dmg")
        row("wxA6-row-count", "dmg", f"WX=A6 WY=0 SCX=3, line 1: clear at {p1}, set at {p2}", d,
            "digit = row + 3" + (f"; mode-0 record of line 1 at {e} (bare at SCX 3: 258)" if p1 < 250 else ""))


if __name__ == "__main__":
    main()
