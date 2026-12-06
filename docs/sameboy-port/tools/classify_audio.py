"""Ground-truth gambatte `_outaudio0/1` rows against SameBoy.

The glyph and pixel classifiers read the screen; the sound rows' verdict is
whether the unfiltered output over the final frame is constant (`audio0`) or
varying (`audio1`), so they sat `unknown` in the census. `sbaudio.c` runs a ROM
headless well past boot with the high-pass filter off and reports SOUND/SILENT
over one frame.

Same contract as the other classifiers: `rowlist.txt outprefix`, writing
`<outprefix>_bug/_floor/_unk.txt`. Build the runner first (see the README) and
point `SBAUDIO=` at it. CGB rows run at CPU CGB C (`--cgbc`), DMG rows at DMG-B.
"""
import os
import re
import subprocess
import sys

RUN = os.environ.get('SBAUDIO', '/tmp/s7/sbaudio')
_REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__)))))
ROOT = os.environ.get('SLOPGB_GBTR_ROOT',
                      os.path.join(_REPO, 'test-roms', 'game-boy-test-roms-v7.0'))
CWD = os.path.join(os.environ.get('SBBUILD', os.path.expanduser('~/.cache/sbbuild')),
                   'SameBoy-1.0.2')


def want(rel, model):
    """The `audio0/1` the filename asks of `model`, or None (x-marked/absent)."""
    stem = os.path.basename(rel)
    tag = 'cgb04c' if model == 'Cgb' else 'dmg08'
    m = re.search(tag + r'(?:_cgb04c)?_out(audio[01])', stem) if model == 'Dmg' \
        else re.search(r'cgb04c_out(audio[01])', stem)
    return m.group(1) if m else None


def main():
    if not os.path.exists(RUN):
        sys.exit(f"sbaudio not found at {RUN} — build it (see the README) or set SBAUDIO=.")
    bug, floor, unk = [], [], []
    for line in (l.strip() for l in open(sys.argv[1])):
        if not line:
            continue
        rel, _, model = line.rpartition(' [')
        model = model.rstrip(']')
        w = want(rel, model)
        rom = os.path.join(ROOT, rel)
        if w is None or model not in ('Cgb', 'Dmg') or not os.path.exists(rom):
            unk.append(line)
            continue
        flag = '--cgbc' if model == 'Cgb' else '--dmg'
        out = subprocess.run([RUN, flag, rom], cwd=CWD, text=True, stdin=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL, stdout=subprocess.PIPE).stdout
        m = re.search(r'(SOUND|SILENT)$', out.strip())
        if not m:
            unk.append(line)
        elif (m.group(1) == 'SOUND') == (w == 'audio1'):
            bug.append(line)
        else:
            floor.append(f"{line}\tsb={m.group(1)}\twant={w}")
    print(f"BUG(sb passes)={len(bug)}  FLOOR(sb fails too)={len(floor)}  UNK={len(unk)}")
    pref = sys.argv[2]
    for suffix, rows in (('_bug.txt', bug), ('_floor.txt', floor), ('_unk.txt', unk)):
        open(pref + suffix, 'w').write('\n'.join(rows) + '\n')


if __name__ == '__main__':
    main()
