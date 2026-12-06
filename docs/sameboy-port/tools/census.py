"""Build the floor census from a gbtr harness dump.

The gbtr battery is green only in the sense that every failure sits in a
known-failure baseline. This joins that baseline into one table that says, per
row, what we produce, what the ROM wants, what SameBoy produces, and how
trustworthy the want is — so the floor can be attacked by evidence instead of
by prose.

Input: the TSV written by `SLOPGB_GBTR_CENSUS=<path> cargo test -p slopgb-core
--test gbtr` (`suite \t key \t verdict \t detail`).

Output: `docs/hardware-state/floor-census.tsv`, one row per FAILING case:

    key suite cluster model ours want sameboy provenance bucket evidence

`sameboy` comes from the existing classifiers, which run SameBoy 1.0.2 and OCR
its framebuffer; rows no classifier covers stay `unknown`. `bucket` and
`evidence` come from `adjudicate`, which decides on provenance and the SameBoy
verdict alone — it never guesses a mechanism. A mechanism that HAS been derived
is carried by the curated `DERIVED` table, which also overrides the
directory-shaped `cluster` so triage points at the right subsystem.

Usage: python3 census.py <dump.tsv> [-o docs/hardware-state/floor-census.tsv]
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile

TOOLS = os.path.dirname(os.path.abspath(__file__))
# TOOLS is <repo>/docs/sameboy-port/tools, so the root is three levels up.
REPO = os.path.dirname(os.path.dirname(os.path.dirname(TOOLS)))

# Suites the battery actually ratchets. blargg and smallsuites label their rows
# per sub-suite (`blargg/oam_bug`, `smallsuites/rtc3test`), so the match is on
# the leading component. The harness dump also carries rows from harness.rs's
# own unit tests (suite "demo"): those are not cases and must not be counted
# into the floor.
SUITES = {
    'gambatte', 'wilbertpol', 'mealybug', 'gbmicrotest', 'age',
    'same-suite', 'acid', 'blargg', 'mooneye2022', 'smallsuites',
}

# --- provenance -------------------------------------------------------------
#
# How much a row's *expectation* is worth. Only `hw-*` rows are safe to treat
# as ground truth; `weak`/`defect` rows are candidates for exemption, never for
# chasing.

def provenance(rel, model, detail):
    """Where this row's expected value came from, most specific first."""
    if 'age-test-roms/' in rel:
        # age encodes the verified silicon in the stem: dmgC, cgbBCE, ncmBC.
        m = re.search(r'-(dmg[A-E]+|cgb[A-E]+|ncm[A-E]+)', rel)
        return f"hw-age:{m.group(1)}" if m else 'hw-age'
    if 'mealybug-tearoom-tests/' in rel:
        return 'hw-photo:mealybug-png'
    if rel.startswith('gambatte/'):
        # The captured unit is in the filename next to the expected value.
        if 'dmg08_cgb04c_out' in rel:
            return 'hw-capture:dmg08+cgb04c'
        if 'cgb04c_out' in rel and model == 'Cgb':
            return 'hw-capture:cgb04c'
        if 'dmg08_out' in rel and model == 'Dmg':
            return 'hw-capture:dmg08'
        if '.png' in detail or 'frame' in detail.lower():
            return 'hw-capture:png'
        return 'gambatte:untagged'
    if 'mooneye-test-suite-wilbertpol/' in rel:
        if 'madness' in rel:
            return 'defect:build-sensitive'
        return 'weak:wilbertpol-2016'
    if 'gbmicrotest/' in rel:
        if 'dma_basic' in rel:
            return 'defect:self-overwriting-result'
        # Reads DIV 63 M-cycles after resetting it and wants $55: only 00 or
        # 01 is reachable there.
        if 'halt_op_dupe_delay' in rel:
            return 'defect:unreachable-expectation'
        # Wants VBlank's IF bit clear a frame after its only FF0F write, with
        # IE 0 and DI; `vblank2_int_if_b` and its own sibling `_c` (the same
        # write after an FF0F clear) both read the bit set.
        if 'stat_write_glitch_l154_d' in rel:
            return 'defect:contradicts-vblank2_int_if_b'
        return 'hw-verdict:gbmicrotest-hram'
    if 'oam_bug' in rel and '7-timing' in rel:
        return 'defect:single-build'
    if 'mts-' in rel or 'mooneye-test-suite/' in rel:
        return 'hw-mooneye'
    if rel.startswith(('dmg-acid2/', 'cgb-acid2/', 'cgb-acid-hell/')):
        return 'hw-capture:png'
    if rel.startswith('same-suite/'):
        # SameBoy's own suite: using SameBoy as the oracle here would be
        # circular, so these are adjudicated on upstream evidence only (the
        # NR43 LFSR tables upstream documents as revision-specific).
        return 'upstream:same-suite'
    return 'unknown'


# --- value extraction -------------------------------------------------------

_WANT_SHOWS = re.compile(r'want "([^"]*)", screen shows "([^"]*)"')
_PIXELS = re.compile(r'(\d+) pixel\(?s?\)? differ')
_REGS = re.compile(r'regs at breakpoint ([^,]*), want Fibonacci (\S+)')
_AUDIO = re.compile(r'expected (\w+), got (\w+ \w+) over')
_HRAM = re.compile(r'actual \$FF80=(\S+), expected \$FF81=(\S+)')


def ours_want(detail):
    """(ours, want) parsed out of a failure message, best effort.

    Four protocols produce the floor: gambatte's hex glyph screen, the
    frame-vs-PNG comparators, the Fibonacci register signature, and the
    audio activity checks.
    """
    m = _WANT_SHOWS.search(detail)
    if m:
        # The harness reports the whole 20-glyph screen but only compares the
        # leading `len(want)` digits, so trim to the compared span — otherwise
        # every row looks wrong by 16 trailing zeros it was never judged on.
        want, screen = m.group(1), m.group(2)
        return screen[:len(want)], want
    m = _PIXELS.search(detail)
    if m:
        return f"{m.group(1)}px-diff", 'reference-png'
    m = _REGS.search(detail)
    if m:
        return m.group(1).replace(' ', ','), f"fib:{m.group(2)}"
    m = _AUDIO.search(detail)
    if m:
        return m.group(2).replace(' ', '-'), m.group(1)
    m = _HRAM.search(detail)
    if m:
        # gbmicrotest reports its verdict in HRAM: $FF80 actual, $FF81 expected.
        return m.group(1), m.group(2)
    if ('no LD B,B' in detail or 'timeout' in detail.lower()
            or 'condition not reached' in detail):
        return 'timeout', 'protocol-exit'
    return '', ''


# --- SameBoy oracle ---------------------------------------------------------

def _run_classifier(script, rows, workdir, tag, suffixes):
    """Run one classifier over `rows`; return {rel: 'PASS'|'FAIL'|'unknown'}.

    The two OCR classifiers name their outputs `_bug` (SameBoy matched the
    ROM's want, so a row we fail there is our bug) / `_floor` (SameBoy missed
    it too); the pixel classifier calls the same two `_pass` / `_fail`. Both
    mean the same thing, so the caller passes the suffix map.
    """
    if not rows:
        return {}
    listfile = os.path.join(workdir, f'{tag}_rows.txt')
    with open(listfile, 'w') as f:
        f.write('\n'.join(rows) + '\n')
    pref = os.path.join(workdir, tag)
    try:
        subprocess.run(
            [sys.executable, os.path.join(TOOLS, script), listfile, pref],
            check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True,
        )
    except (subprocess.CalledProcessError, OSError) as e:
        # A classifier that cannot run must leave rows `unknown`, never
        # silently mark them SameBoy-FAIL — an unmeasured row would otherwise
        # look exemptible.
        print(f"  {tag}: classifier unavailable ({e}) — rows stay unknown",
              file=sys.stderr)
        return {}
    out = {}
    for suffix, verdict in suffixes:
        path = pref + suffix
        if not os.path.exists(path):
            continue
        for line in open(path):
            line = line.strip()
            if not line:
                continue
            f = line.split('\t')
            # The pixel classifier echoes the model back as a second field;
            # without it the Dmg and Cgb legs of one ROM would collide.
            m = re.match(r'\[(\w+)\]$', f[1]) if len(f) > 1 else None
            out[(f[0], m.group(1)) if m else f[0]] = verdict
    return out


# Suffix -> verdict, per classifier flavour.
_OCR_SUFFIXES = (('_bug.txt', 'PASS'), ('_floor.txt', 'FAIL'),
                 ('_unk.txt', 'unknown'))
_PIXEL_SUFFIXES = (('_pass.txt', 'PASS'), ('_fail.txt', 'FAIL'),
                   ('_unk.txt', 'unknown'))


def sameboy_verdicts(rows, workdir):
    """{(rel, model): verdict} for every row a classifier can measure."""
    cgb, dmg, pixel, fib, audio = [], [], [], [], []
    for rel, model, detail in rows:
        # gambatte `_outaudioN` rows judge the final frame's raw audio, which
        # no screen reader can see (`classify_audio.py` runs them instead).
        if 'outaudio' in rel:
            audio.append(f"{rel} [{model}]")
            continue
        # Mooneye-protocol rows report in REGISTERS, not on screen, so neither
        # OCR classifier can reach them (`classify_fib.py` runs them instead).
        if 'fib:' in detail or 'Fibonacci' in detail:
            fib.append(f"{rel} [{model}]")
            continue
        # The pixel classifier resolves reference PNGs for the gambatte and
        # mealybug trees; acid ships its references the same way.
        is_png = '.png' in detail or 'pixel(s) differ' in detail
        if is_png:
            pixel.append(f"{rel} [{model}]")
        elif model == 'Cgb' and 'cgb04c_out' in rel:
            cgb.append(rel)
        elif model == 'Dmg' and 'dmg08' in rel:
            dmg.append(rel)
    print(f"  SameBoy: {len(cgb)} cgb, {len(dmg)} dmg, {len(pixel)} pixel, "
          f"{len(fib)} fib, {len(audio)} audio rows", file=sys.stderr)
    by_model = {
        'Cgb': _run_classifier('classify_cgb_regr.py', cgb, workdir, 'cgb',
                               _OCR_SUFFIXES),
        'Dmg': _run_classifier('classify_dmg.py', dmg, workdir, 'dmg',
                               _OCR_SUFFIXES),
    }
    pix = _run_classifier('classify_pixel.py', pixel, workdir, 'pixel',
                          _PIXEL_SUFFIXES)
    fibv = _run_classifier('classify_fib.py', fib, workdir, 'fib', _OCR_SUFFIXES)
    audv = _run_classifier('classify_audio.py', audio, workdir, 'audio',
                           _OCR_SUFFIXES)
    out = {}
    for rel, model, _ in rows:
        key = f"{rel} [{model}]"
        v = (by_model.get(model, {}).get(rel) or pix.get((rel, model))
             or fibv.get(key) or audv.get(key))
        out[(rel, model)] = v or 'unknown'
    return out


# --- adjudication -----------------------------------------------------------
#
# Clusters where two hardware-captured suites demand opposite dots, documented
# in the baseline headers. These can never be chased one-sidedly: satisfying
# either side regresses the other, so they stay baselined until the pair is
# re-derived jointly. Matched as substrings of the collection-relative path.
CONFLICT_MARKS = (
    # single-speed scx2/scx5 m2-dispatch-chained reads vs the gbmicrotest
    # hblank_int_scx*_if DMG-hardware FF0F races that pin the same dots
    ('gambatte/m2int_m0irq/', 'scx2'), ('gambatte/m2int_m0irq/', 'scx5'),
    ('gambatte/m2int_m3stat/', 'scx2'), ('gambatte/m2int_m3stat/', 'scx5'),
    ('gambatte/oam_access/', 'scx2'), ('gambatte/oam_access/', 'scx5'),
    ('gambatte/vram_m3/', 'scx2'), ('gambatte/vram_m3/', 'scx5'),
    # gambatte's hardware-captured bgtiledata/bgtilemap spx0B columns vs the
    # mealybug _cgb_c photos: a rising-late LCDC view fits one and breaks the
    # other (see docs/hardware-state/ppu-render.md).
    ('gambatte/bgtiledata/', 'spx0B'), ('gambatte/bgtilemap/', 'spx0B'),
)


# --- derived mechanism ------------------------------------------------------
#
# `cluster` is computed from the ROM's directory, so a row whose failing
# mechanism has been derived to live in a different subsystem sends the next
# triage pass at the wrong target. These rows carry the derived classification
# instead. Keyed on the exact collection-relative path: only rows actually
# measured (disassembly + a SameBoy SB_TRACE run) appear here.

# The {g,h}dma_cycles `_2` rows read STAT&3 after a transfer whose span is
# exact (measured 36 dots for 16 bytes, 4100 for 2048, both matching SameBoy).
# The three variants anchor on three different LYC lines ($99 / $90 / $01) and
# SameBoy lands every variant's read at the same cfl while ours splits by
# anchor line, so the residual is that anchor's dispatch dot, not the DMA.
_LYC_ANCHOR = (
    'gambatte/dma/gdma_cycles_long_2_cgb04c_out0.gbc',
    'gambatte/dma/gdma_cycles_long_scx2_2_cgb04c_out0.gbc',
    'gambatte/dma/gdma_cycles_long_scx3_2_cgb04c_out0.gbc',
    'gambatte/dma/gdma_cycles_long_scx5_2_cgb04c_out0.gbc',
    'gambatte/dma/gdma_cycles_short_scx2_2_cgb04c_out0.gbc',
    'gambatte/dma/gdma_cycles_short_scx3_2_cgb04c_out0.gbc',
    'gambatte/dma/hdma_cycles_2_cgb04c_out0.gbc',
    'gambatte/dma/hdma_cycles_scx2_2_cgb04c_out0.gbc',
    'gambatte/dma/hdma_cycles_scx3_2_cgb04c_out0.gbc',
    'gambatte/dma/hdma_cycles_scx5_2_cgb04c_out0.gbc',
)

# RECOVERED on feat/hdma-trigger-phase: `ours = 7` was `$FF & 7`, a BLOCKED read
# — the block was stealing the read's own M-cycle. Anchoring the steal to the
# opcode fetch (`Bus::run_dma`) fixed both; kept only so a regression is
# recognisable. See dma.md "Where the HBlank block actually copies".
_BLOCKED_VRAM = ()

DERIVED = {}
for _rel in _LYC_ANCHOR:
    DERIVED[_rel] = ('gambatte/lyc-anchor',
                     'derived: the LYC anchor dispatch dot, not the DMA (the '
                     'transfer span is exact) — a pure-LYC STAT rise carries no '
                     'second-half halt-late mask, so the ordinary-line anchors '
                     'wake one M-cycle early — see cpu-interrupts.md')
for _rel in _BLOCKED_VRAM:
    DERIVED[_rel] = ('gambatte/hdma-service-lag',
                     'derived: the block stole the read\'s own M-cycle; the '
                     'steal is anchored to the opcode fetch — see dma.md')

# Rows of the render-register-write pass that are not write timing. See
# line-start-timeline.md, "Render-register writes" and "Not derived in this
# pass", and ppu-render.md, "two pixel rows decide on an unwritten palette
# entry".
for _rel in (
    'gambatte/scx_during_m3/scx_during_m3_spx2.gbc',
    'gambatte/scx_during_m3/scx_during_m3_spx2_ds.gbc',
    'gambatte/scx_during_m3/scx_attrib_during_m3_spx2_ds.gbc',
):
    DERIVED[_rel] = ('gambatte/obj-palette-power-on',
                     'derived: not timing — pixel 0 is OBJ palette 0 colour 2, '
                     'which the ROM never writes; the capture shows $4261, '
                     'bytes 4-5 of gambatte initstate.cpp cgbObjpDump (that '
                     "unit's power-on OBJ palette RAM), ours the $FF fill")
DERIVED['gambatte/scx_during_m3/old/offset_3/scx_during_m3_ds_3.gbc'] = (
    'gambatte/evidence-conflict',
    'conflict: same kernel as scx_0360c0/scx_during_m3_ds_3, whose _cgb04c '
    'capture changes map column at x 144 and passes; this untagged one at '
    'x 141, in #FFFFFF, which gambatte cannot output (429 px differ under '
    "upstream's $F8F8F8 mask)")
# The DMG palette pass: line-start-timeline.md, "Palette writes on the DMG".
for _rel in (
    'gambatte/dmgpalette_during_m3/dmgpalette_during_m3_3.gb',
    'gambatte/dmgpalette_during_m3/dmgpalette_during_m3_4.gb',
    'gambatte/dmgpalette_during_m3/dmgpalette_during_m3_5.gb',
    'gambatte/dmgpalette_during_m3/dmgpalette_during_m3_scx1_4.gb',
    'gambatte/dmgpalette_during_m3/lycint_dmgpalette_during_m3_3.gb',
    'gambatte/dmgpalette_during_m3/lycint_dmgpalette_during_m3_4.gb',
    'gambatte/dmgpalette_during_m3/scx3/dmgpalette_during_m3_4.gb',
    'gambatte/dmgpalette_during_m3/scx3/dmgpalette_during_m3_5.gb',
):
    DERIVED[_rel] = ('gambatte/evidence-conflict',
                     'conflict: differs by the old|new blend pixel of the '
                     '$FF -> $00 BGP write and nothing else; the mealybug '
                     'm3_bgp_change DMG-blob photograph shows that pixel, and '
                     "a _dmg08.png is gambatte's own single-instant frame "
                     'checked by eye, not a capture')
for _n in '1234':
    DERIVED[f'gambatte/halt/lycint_dmgpalette_during_m3_{_n}.gb'] = (
        'gambatte/cgb-picture',
        'revision: no _dmg08 reference; the untagged .png is a CGB picture '
        '(Model::Cgb draws it pixel for pixel: CGB HALT wake, CGB palette '
        "instant), which upstream's runner never opens")
DERIVED['mealybug-tearoom-tests/ppu/m3_lcdc_win_en_change_multiple_wx.gb'] = (
    'mealybug/dmg-window-start',
    'not derived: the DMG window start against LCDC.5 and WX writes below one '
    'dot (four cases on ten lines, bracketed in line-start-timeline.md)')


def adjudicate(rel, prov, sb):
    """(bucket, evidence) for one row.

    Hardware provenance decides whether a row is worth chasing; SameBoy only
    decides whether fixing it ties us with SameBoy or puts us ahead of it.
    """
    for prefix, mark in CONFLICT_MARKS:
        if rel.startswith(prefix) and mark in rel:
            return 'CONFLICT', 'two hardware-captured suites pin opposite dots'
    if prov.startswith('defect:'):
        return 'JUNK', f'defective asset ({prov.split(":", 1)[1]})'
    if prov.startswith('weak:'):
        # 2016-era chains with no capture provenance, already contradicting
        # age (2022, CPU-CGB-04-verified) and gbmicrotest at the same dots.
        # No classifier reads their 0xED protocol, so SameBoy cannot vouch
        # either way — and a row nobody measured must not be dropped on
        # provenance alone. Exemptible only once Pan Docs is cited against the
        # specific expectation.
        if sb != 'FAIL':
            return 'JUNK', 'weak provenance, SameBoy unmeasured — NOT exemptible yet'
        return 'JUNK', 'no capture provenance; contradicts hardware-verified suites'
    if prov.startswith('upstream:'):
        return 'CONFLICT', 'upstream-documented revision/unit-specific behavior'
    if sb == 'PASS':
        return 'BUG', 'SameBoy reproduces the captured value; we do not'
    if sb == 'FAIL':
        return 'EXCEED', 'hardware-captured want that SameBoy also misses'
    return 'BUG', 'hardware-captured want; SameBoy verdict unmeasured'


# --- main -------------------------------------------------------------------

def parse_dump(path):
    """Failing cases from the harness dump as (suite, rel, model, detail)."""
    rows = []
    for line in open(path):
        parts = line.rstrip('\n').split('\t')
        if len(parts) < 3:
            continue
        suite, key, verdict = parts[0], parts[1], parts[2]
        detail = parts[3] if len(parts) > 3 else ''
        if verdict != 'fail' or suite.split('/')[0] not in SUITES:
            continue
        m = re.match(r'^(.*) \[(\w+)\]$', key)
        if not m:
            print(f"  unparseable key, skipped: {key}", file=sys.stderr)
            continue
        rows.append((suite, m.group(1), m.group(2), detail))
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('dump')
    ap.add_argument('-o', '--out', default=os.path.join(
        REPO, 'docs', 'hardware-state', 'floor-census.tsv'))
    ap.add_argument('--no-sameboy', action='store_true',
                    help='skip the SameBoy oracle (every row stays unknown)')
    args = ap.parse_args()

    rows = parse_dump(args.dump)
    print(f"{len(rows)} failing cases in {args.dump}", file=sys.stderr)
    if not rows:
        sys.exit("no failing rows parsed — a census of nothing is not a bar")

    triples = [(rel, model, detail) for _, rel, model, detail in rows]
    if args.no_sameboy:
        sb = {}
    else:
        with tempfile.TemporaryDirectory(prefix='census_') as wd:
            sb = sameboy_verdicts(triples, wd)

    header = ['key', 'suite', 'cluster', 'model', 'ours', 'want', 'sameboy',
              'provenance', 'bucket', 'evidence']
    lines = ['\t'.join(header)]
    for suite, rel, model, detail in sorted(rows):
        ours, want = ours_want(detail)
        # Suites that already label per sub-suite (blargg, smallsuites) are
        # their own cluster; the flat ones cluster by the ROM's first dir,
        # which is what the baselines' prose groups by (`dma/`, `window/`, …).
        parts = rel.split('/')
        cluster = suite if '/' in suite else (
            f"{suite}/{parts[1]}" if len(parts) > 2 else suite)
        verdict = sb.get((rel, model), 'unknown')
        prov = provenance(rel, model, detail)
        bucket, evidence = adjudicate(rel, prov, verdict)
        # A derived mechanism overrides the directory-shaped cluster and
        # appends its finding to the evidence (see DERIVED).
        mech_cluster, mech_note = DERIVED.get(rel, (None, None))
        if mech_cluster:
            cluster = mech_cluster
        if mech_note:
            evidence = f'{evidence}; {mech_note}'
        lines.append('\t'.join([
            f"{rel} [{model}]", suite, cluster, model, ours, want,
            verdict, prov, bucket, evidence,
        ]))
    with open(args.out, 'w') as f:
        f.write('\n'.join(lines) + '\n')

    n_sb = sum(1 for v in sb.values() if v != 'unknown')
    print(f"wrote {args.out}: {len(rows)} rows, {n_sb} with a SameBoy verdict",
          file=sys.stderr)
    tally = {}
    for line in lines[1:]:
        tally[line.split('\t')[8]] = tally.get(line.split('\t')[8], 0) + 1
    for bucket in ('BUG', 'EXCEED', 'CONFLICT', 'JUNK'):
        print(f"  {bucket:9} {tally.get(bucket, 0)}", file=sys.stderr)
    # A JUNK row SameBoy passes would mean exempting a test we simply fail.
    bad = [l.split('\t')[0] for l in lines[1:]
           if l.split('\t')[8] == 'JUNK' and l.split('\t')[6] == 'PASS']
    if bad:
        sys.exit("JUNK rows that SameBoy PASSES (never exempt these):\n  "
                 + '\n  '.join(bad))


if __name__ == '__main__':
    main()
