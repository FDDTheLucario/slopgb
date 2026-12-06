"""Bracket how long a speed switch lasts for the APU from the gambatte
`ch1_duty0_pos6_to_pos7_timing` rows (docs/hardware-state/apu.md, "The pulse
step clock").

Each row freezes channel 1's duty position with a retrigger and says, by its
`_outaudio0` / `_outaudio1` name, whether that was position 6 or 7. The CPU
side of every row — the power-on, trigger, STOP and retrigger instants — comes
from `examples/probe_iotrace`; nothing of this emulator's APU is used.

The model, in half-dots (8 per single-speed machine cycle):

- the APU counts real time; an entering / leaving STOP lasts `a_e` / `a_l`
  more than the probe's cycle count for it (which holds the PPU's own two
  extra dots entering and none leaving);
- duty steps land on a 1 MHz grid anchored `g_s` / `g_d` after the machine
  cycle of a single- / double-speed power-on write;
- the first step is the first grid point at least a period plus `k` after the
  trigger write's machine cycle.

Every combination is tried; the script prints the `(a_e, a_l)` pairs for which
some grid and delay satisfy all rows.

Usage: python3 apu_switch_fit.py <probe_iotrace binary> <gambatte rom dir>
"""
import glob
import itertools
import os
import subprocess
import sys


def trace(probe, rom):
    """(write and STOP events of one ROM on CPU CGB C)"""
    out = subprocess.run([probe, rom, "cgb", "16", "4000"], capture_output=True, text=True).stdout
    events = []
    for line in out.splitlines():
        p = line.split()
        if p[0] == "W" and p[3] in ("FF26", "FF14", "FF13"):
            events.append(("W", int(p[1]), int(p[2]), p[3], p[4]))
        elif p[0] == "STOP":
            events.append(("S", int(p[1]), 0, p[3], ""))
    return events


def row(probe, rom):
    ev = trace(probe, rom)
    writes = [e for e in ev if e[0] == "W"]
    pon = [e for e in writes if e[3] == "FF26" and e[4] == "80"][-1]
    nr13 = [e for e in writes if e[3] == "FF13"][-1][4]
    trig = [e for e in writes if e[3] == "FF14" and e[4] == "87"][0]
    retrig = [e for e in writes if e[3] == "FF14" and e[4] == "80" and e[1] > trig[1]][0]
    stops = [e for e in ev if e[0] == "S"]

    def switches(until):
        between = [s for s in stops if pon[1] < s[1] < until]
        return (sum(s[3] == "ds=1" for s in between), sum(s[3] == "ds=0" for s in between))

    return {
        "period": (2048 - (0x700 | int(nr13, 16))) * 2,
        "want": 7 if "outaudio1" in os.path.basename(rom).split("cgb04c")[1] else 6,
        "pon": pon[1] + pon[2],
        "pon_single": pon[2] == 4,
        "trig": (trig[1] + trig[2], switches(trig[1])),
        "retrig": (retrig[1] + retrig[2], switches(retrig[1])),
    }


def position(r, a_e, a_l, g_s, g_d, k):
    def at(event):
        end, (entered, left) = event
        return 2 * (end - r["pon"]) + entered * a_e + left * a_l

    step = 4 * r["period"]
    first = at(r["trig"]) + step + k
    first += ((g_s if r["pon_single"] else g_d) - first) % 8
    t = at(r["retrig"])
    return 0 if t < first else ((t - first) // step + 1) % 8


def main():
    probe, roms = sys.argv[1], sys.argv[2]
    paths = sorted(
        glob.glob(roms + "/sound/ch1_duty0_pos6_to_pos7_timing*cgb04c*.gbc")
        + glob.glob(roms + "/speedchange/*duty0_pos6*.gbc")
    )
    rows = [row(probe, p) for p in paths]
    print(len(rows), "rows")
    for a_e, a_l in itertools.product(range(-8, 9), repeat=2):
        fits = [
            (g_s, g_d, k)
            for g_s, g_d, k in itertools.product(range(8), range(8), range(24))
            if all(position(r, a_e, a_l, g_s, g_d, k) == r["want"] for r in rows)
        ]
        if fits:
            print(f"a_e={a_e:+d} a_l={a_l:+d} half-dots: (g_s, g_d, k) in {fits}")


if __name__ == "__main__":
    main()
