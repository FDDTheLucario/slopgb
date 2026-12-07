# SNES audio (S-DSP, SPC700 corners, BRR in the SF2 codec): rederivation plan

Inventory at `433a06a0`. Blocks the relicense: no (see "Licences", verified
in task 1). It is in scope
because the user's bar is no ports at all, and because the README and
`THIRD_PARTY_LICENSES.md` call these cores clean-room while their own
comments say otherwise. Shared rules: [README](README.md).

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| BRR block decode: four predictor filters, the shift ≥ 13 case, half-scale arithmetic | `crates/slopgb-snes-apu/src/dsp/brr.rs:13-18, 36-93` | "a **verbatim port** of Blargg's `SPC_DSP.cpp` decode loop" | port |
| Gaussian interpolation and its 512-entry table | `crates/slopgb-snes-apu/src/dsp/gaussian.rs:14-72` | "verbatim port" of `gauss[512]` + `SPC_DSP::interpolate`; the table is the DSP's mask-ROM data | port + data |
| Envelope rate/offset tables and the ADSR/GAIN step arithmetic | `crates/slopgb-snes-apu/src/dsp/envelope.rs:13-41, 116-186` | Blargg `counter_rates` / `counter_offsets` | data + port |
| Key-on re-arm, pitch counter, loop/end flags | `crates/slopgb-snes-apu/src/dsp/voice.rs:13-15`; `dsp/mod.rs:24-25, 134-140` | Blargg (`new_kon`) with fullsnes | derived |
| Echo FIR and feedback | `crates/slopgb-snes-apu/src/dsp/echo.rs:15-17, 87-144` | bsnes `dsp` with fullsnes | derived |
| SPC700 ADDW/SUBW flags, DIV overflow, DAA/DAS, BRK, reset state | `crates/slopgb-snes-apu/src/spc700/ops_alu.rs:181-212, 269-319`; `ops_branch.rs:62-74`; `mod.rs:189-191` | "Faithful to bsnes `instructionDivide`" and siblings | derived (DIV borders on port) |
| BRR decode and rate table in the SoundFont codec | `crates/slopgb-sf2/src/brr.rs:12-62`; `src/mapping/adsr.rs:11-23` | copies of the two above | port (second hand) |

Not a port but mis-described, recorded here: `crates/slopgb-sgb-coprocessor/nspc/spec/SPEC.md:181-243`
says the N-SPC volume chain was "disassembled from the ROM engine's volume
routine" and its two tables are "verified identical to the reference tables"
in Nintendo's SGB ROM, while `nspc/engine.asm:4-5` claims no reference to any
ROM or disassembly. The 64-byte IPL boot ROM in
`crates/slopgb-snes-apu/src/spc700/ram.rs:18-31` is Sony/Nintendo firmware.
Neither is emulator code; both belong in `THIRD_PARTY_LICENSES.md`.

Clean (documents and test vectors only): the SPC700 decode and cycle table
(fullsnes, the SingleStepTests vectors), `slopgb-w65c816`, `slopgb-snes-ppu`,
the ICD2 bridge, MSU-1, the SF2 container code.

Live: whenever the `spc700.wasm` plugin is loaded on an SGB model, and in
the SF2 import/export path.

## Licences

Verified on 2026-12-07 against the upstream distributions (task 1, done);
sources, notices and wording in `THIRD_PARTY_LICENSES.md`.

| Upstream | Licence | GPL-2.0-only | GPL-3.0 |
|---|---|---|---|
| snes_spc 0.9.0 (`SPC_DSP.cpp`, Shay Green), from `snes_spc-0.9.0.zip` | LGPL-2.1-or-later (the file header and the archive's licence file) | compatible (LGPL-2.1 section 3) | compatible |
| bsnes (`4412031b`) and higan (`8f4df010`) | GPL-3.0-or-later (each repository's licence file), not -only | **not compatible**: the SPC700 corners and the echo, to the extent derived, conflict today | compatible |
| SPC700 IPL boot ROM (64 bytes, `IPL_ROM`) | none: Sony/Nintendo firmware | not covered by either | not covered by either |
| N-SPC volume chain and `VELTAB`/`QUANTTAB` (`nspc/spec/SPEC.md`, `engine.asm`) | none: from Nintendo's SGB ROM engine | not covered by either | not covered by either |

The snes_spc copyright notice now travels with the ported files (a header
line each) and `THIRD_PARTY_LICENSES.md`. bsnes's own `sfc/dsp` is the same
snes_spc file under its LGPL notice; whether `dsp/echo.rs` came from that or
from higan's GPL-3.0-or-later rewrite, its citation does not say. ares
(`99a40a48`, ISC) has SPC700 routines of the same names as bsnes. Decided
by the user on 2026-12-07: the N-SPC volume chain and tables are kept, the
disassembly accepted and recorded in `THIRD_PARTY_LICENSES.md`; the IPL ROM
is replaced by a clean-room program with the same behaviour at the SPC700's
boundary, and stays in the tree until that lands.

SPC700 SingleStepTests baseline on `rederive` `1cd500b3`:
`SPC700_TESTS_DIR=~/.cache/slopgb-evidence/spc700-singlestep/v1 cargo test -p
slopgb-snes-apu --lib -- --ignored singlestep` reports 256000/256000 (the
vectors are SingleStepTests/spc700 at `67d15f49`, MIT).

## Behaviour to preserve

The DSP's stereo output sample for sample, the SPC700's state after every
instruction, and the SF2 codec's decoded PCM, for any register and sample
data.

## Acceptance

The gbtr gate does not exercise these crates. The bar here is:

- `cargo test -p slopgb-snes-apu -p slopgb-sf2 -p slopgb-sgb-coprocessor
  -p slopgb-spc700-plugin` green; the SPC700 SingleStepTests sweep at
  256 000 of 256 000 (it is `#[ignore]`d and not run in CI today; run it
  explicitly, before and after).
- An oracle differential on the DSP: seeded register-write streams with
  random BRR data (all four filters, every shift, loop and end flags,
  ADSR and GAIN in every mode, echo with random FIR taps and feedback, pitch
  modulation, noise), 100 000 streams of 4096 samples, output identical.
- The same for `slopgb-sf2`'s decoder against the DSP's.
- `plugin-host` wasm round-trip tests green and failing on a build error
  (they skip today).
- The gate in the README still runs, to show core is untouched.

## Clean-room procedure

Allowed: nocash fullsnes ("SNES APU DSP" chapters: BRR samples, the Gauss
table, ADSR/GAIN, echo; "SPC700" chapters); anomie's S-DSP and SPC700
documents; the SingleStepTests SPC700 vectors (MIT, per
`spc700_tests/harness.rs:20`); oracle runs. Forbidden: Blargg's `snes_spc`,
bsnes/higan/ares, snes9x and Mesen sources; the text of the ported ranges
above; the DSP unit tests whose expected values were "computed by hand from
the Blargg decode rules" (they are regenerated from the documents).

The Game Boy oracle (`obs_trace`) does not see the S-DSP. Its oracle is
`~/.cache/slopgb-oracle/dsp_trace` (task 2, done), which runs register and
RAM write streams through the current `SDsp` and prints every sample's
stereo output, ENVX, OUTX and ENDX; reference traces per stage are in
[snes-audio/oracle-traces](snes-audio/oracle-traces/README.md), and
`SLOPGB_DSP_ORACLE=$HOME/.cache/slopgb-oracle/dsp_trace cargo test -p
slopgb-snes-apu --test dsp_oracle -- --ignored` is the differential.

## Evidence map

| Behaviour | Evidence | Status |
|---|---|---|
| BRR block layout, filter coefficients, the shift ≥ 13 case, clamp and 15-bit wrap | fullsnes "SNES APU DSP BRR Samples" | documented |
| Gaussian table values | fullsnes "SNES APU DSP Gauss Table" (the mask-ROM contents) | documented data |
| Interpolation taps and the overflow behaviour of the sum | fullsnes; anomie | documented; the exact wrap order needs the oracle to confirm |
| ADSR/GAIN rates and step formulas | fullsnes "SNES APU DSP ADSR/Gain"; anomie | documented |
| Key-on/key-off timing, ENDX, pitch counter | fullsnes; anomie | documented; per-sample ordering is **weak** (no vector suite for the DSP in this tree) |
| Echo buffer, FIR, feedback, write-disable | fullsnes "SNES APU DSP Echo"; anomie | documented; ordering **weak** |
| SPC700 arithmetic corner flags (ADDW, SUBW, DIV, DAA, DAS), BRK, reset | SingleStepTests vectors | pinned by vectors: the bsnes citations are unnecessary |
| N-SPC volume chain and tables | Nintendo's ROM engine, by the spec's own account | not clean-room; kept by the user's decision of 2026-12-07 and said so in `THIRD_PARTY_LICENSES.md` |

The DSP has no hardware test suite here: "documented" plus "identical to
the oracle" is the strongest claim available, and the plan does not claim
more. A DSP test-vector set (register log and expected samples from
hardware) would be the way to raise it.

## Design

The S-DSP is a fixed-function pipeline and the documents describe it stage
by stage: BRR decoder → four-point Gaussian interpolator on the pitch
counter → envelope → voice mix → echo FIR → main output. Each stage is
written from its fullsnes section as a pure function of documented inputs,
with the document's formula as the doc comment and its worked examples as
unit tests. The Gaussian table is generated into the source by a build-time
check against the documented values, cited as hardware data. `slopgb-sf2`
calls the DSP crate's decoder instead of holding a copy.

## Migration

1. Verify the upstream licences; add the missing notices now, whatever
   happens next.
2. DSP fuzzer and oracle hook (a trace example in `slopgb-snes-apu`).
3. Stage-by-stage replacement behind a cargo feature kept only until the
   differential is clean; then the ported files and the feature go.
4. SPC700 corners: delete the bsnes citations and re-anchor each on the
   vectors that pin it; rewrite any routine the vectors alone do not
   justify line by line.
5. Coprocessor save-state tail: unversioned today (the review's finding);
   this plan must not make that worse, so the DSP's serialized fields keep
   their order and meaning.

## Tasks

```xml
<plan goal="S-DSP stages and SPC700 corner cases written from fullsnes, anomie and the SingleStepTests vectors">
  <task id="1" model="sonnet" deps="none">
    <do>verify the snes_spc and bsnes licences from their upstream distributions; add the notices they require and the IPL ROM and N-SPC notes to THIRD_PARTY_LICENSES.md; correct the clean-room wording in README and the crate docs</do>
    <test>doc_symbols passes; the SPC700 SingleStepTests sweep is run and its count recorded as the baseline</test>
    <done>licences recorded with their source; baseline 256000/256000 confirmed</done>
  </task>
  <task id="2" model="opus" deps="none">
    <do>DSP register-stream fuzzer and a sample-trace example; record oracle traces</do>
    <test>dsp_fuzz_matches_oracle on the unmodified tree, 1000 streams</test>
    <done>100 000 streams run in minutes</done>
  </task>
  <task id="3" model="opus" deps="2">
    <do>write the BRR decoder from fullsnes and make slopgb-sf2 use it</do>
    <test>brr tests from the documented filter formulas and the shift>=13 rule; sf2 round-trip</test>
    <done>differential clean on decoded samples for every filter and shift</done>
  </task>
  <task id="4" model="opus" deps="2">
    <do>Gaussian table check and interpolator; envelope rates and ADSR/GAIN steps</do>
    <test>table equals the documented 512 values; envelope tests from the documented rate table</test>
    <done>differential clean on voice output with echo off</done>
  </task>
  <task id="5" model="opus" deps="3,4">
    <do>voice sequencing (key-on, key-off, ENDX, pitch modulation, noise) and the echo stage</do>
    <test>stage tests from the fullsnes descriptions; the full fuzzer</test>
    <done>differential clean on the stereo output over 100 000 streams; weak-ordering cases tagged oracle-only</done>
  </task>
  <task id="6" model="opus" deps="none">
    <do>SPC700 corners: for each bsnes-cited routine, find the vectors that pin it; rewrite where the routine is not justified by vectors and fullsnes</do>
    <test>the SingleStepTests sweep, plus named vector subsets as non-ignored unit tests for ADDW, SUBW, DIV, DAA, DAS, BRK</test>
    <done>256000/256000; no emulator name under src/spc700</done>
  </task>
  <task id="7" model="sonnet" deps="5,6">
    <do>delete the ported files and the feature; regenerate hand-computed DSP test values from the documents; make the wasm round-trip tests fail on a build error</do>
    <test>all four crates' tests; the provenance check finds no emulator name in slopgb-snes-apu or slopgb-sf2</test>
    <done>green</done>
  </task>
</plan>
```

7 steps: 5 opus, 2 sonnet; no fable. Critical path 2 → 3/4 → 5 → 7.

## Risks and size

- Without a hardware vector set, sample-exact equality with a Blargg port is
  equality with Blargg's reading of the hardware. The plan reproduces it
  from documents and says which orderings only the oracle fixed.
- Size: **M**. About 500 ported lines; the Gaussian table is data.
