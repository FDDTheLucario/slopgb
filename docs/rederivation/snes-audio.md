# SNES audio (S-DSP, SPC700 corners, BRR in the SF2 codec): rederivation plan

Inventory at `433a06a0`. Blocks the relicense: no (see "Licences", verified
in task 1). It is in scope
because the user's bar is no ports at all, and because the README and
`THIRD_PARTY_LICENSES.md` call these cores clean-room while their own
comments say otherwise. Shared rules: [README](README.md).

## Status (2026-12-08): replaced

No ported file or feature switch remains; the wasm round-trip tests fail on a
build error; the DSP tests assert values from the specification tables
(`gauss-table.tsv`, `envelope-rates.tsv`) and the documented formulas.

2026-12-11: six S-DSP rules (SNES-3, -5, -8, -9, -10, -12 of
[debias-inventory](debias-inventory.md#snes-audio)) follow fullsnes and
anomie where both agree against the oracle, by the user's decision; the
oracle differential runs on streams kept off those rules' triggers
([Six rules to the documents](#six-rules-to-the-documents-2026-12-11)).
O8b and the FIR's final `& ~1` stay with the oracle: the documents do not
agree there.

## What is ported today

| Mechanism | Where | From | Class |
|---|---|---|---|
| BRR block decode: four predictor filters, the shift ≥ 13 case, half-scale arithmetic | `crates/slopgb-snes-apu/src/dsp/brr.rs:13-18, 36-93` | "a **verbatim port** of Blargg's `SPC_DSP.cpp` decode loop" | port |
| Gaussian interpolation and its 512-entry table | crates/slopgb-snes-apu/src/dsp/gaussian.rs:14-72 | "verbatim port" of `gauss[512]` + SPC_DSP::interpolate; the table is the DSP's mask-ROM data | port + data |
| Envelope rate/offset tables and the ADSR/GAIN step arithmetic | `crates/slopgb-snes-apu/src/dsp/envelope.rs:13-41, 116-186` | Blargg `counter_rates` / `counter_offsets` | data + port |
| Key-on re-arm, pitch counter, loop/end flags | crates/slopgb-snes-apu/src/dsp/voice.rs:13-15; `dsp/mod.rs:24-25, 134-140` | Blargg (`new_kon`) with fullsnes | derived |
| Echo FIR and feedback | `crates/slopgb-snes-apu/src/dsp/echo.rs:15-17, 87-144` | bsnes `dsp` with fullsnes | derived |
| SPC700 ADDW/SUBW flags, DIV overflow, DAA/DAS, BRK, reset state | `crates/slopgb-snes-apu/src/spc700/ops_alu.rs:181-212, 269-319`; `ops_branch.rs:62-74`; `mod.rs:189-191` | "Faithful to bsnes `instructionDivide`" and siblings | derived (DIV follows the fullsnes divider) |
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

The boot ROM has its own task and sessions, [IPL clean room](#ipl-clean-room):
no other session reads fullsnes's "Boot ROM Disassembly" table or writes
code into `ipl_rom`. Its oracle is `~/.cache/slopgb-oracle/spc_trace`, run,
never read or disassembled (the binary holds the original bytes).

## Evidence map

| Behaviour | Evidence | Status |
|---|---|---|
| BRR block layout, filter coefficients, the shift ≥ 13 case, clamp and 15-bit wrap | fullsnes "SNES APU DSP BRR Samples" | documented |
| Gaussian table values | fullsnes "SNES APU DSP Gauss Table" (the mask-ROM contents) | documented data |
| Interpolation taps and the overflow behaviour of the sum | fullsnes; anomie | documented; the exact wrap order needs the oracle to confirm |
| ADSR/GAIN rates and step formulas | fullsnes "SNES APU DSP ADSR/Gain"; anomie | documented |
| Key-on/key-off timing, ENDX, pitch counter | fullsnes; anomie | documented; per-sample ordering is **weak** (no vector suite for the DSP in this tree) |
| Echo buffer, FIR, feedback, write-disable | fullsnes "SNES APU DSP Echo"; anomie | documented; ordering **weak** |
| SPC700 arithmetic corner flags (ADDW, SUBW, DIV, DAA, DAS), BRK, reset | SingleStepTests vectors; DIV's divider: fullsnes "SPC700 Division Overflow/Result" | pinned by vectors: the bsnes citations are unnecessary |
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

## Specification

Second pass, 2026-12-07, by the specification role in a clean room on
`rederive-prep/snes-audio`. It replaces the first pass, which had neither
the documents nor an S-DSP oracle and marked every DSP value as recalled.
Every value below is now read from a document, measured on the oracle, or
both; "oracle:" marks a behaviour the oracle shows and the documents do not
(or contradict). The acceptance bar is the oracle (exact equality of every
sample), so an "oracle:" item is part of the specification, not an option.

Files beside this one, all in [snes-audio/](snes-audio/):

| File | Holds |
|---|---|
| `docs/rederivation/snes-audio/dsp_model.py` | this specification as an executable model (Python, whole-sample); prints `dsp_trace --hash` lines |
| `docs/rederivation/snes-audio/probes/*.stream` | the streams written to settle O1-O11, one file per item, each stream commented |
| `docs/rederivation/snes-audio/probes/*.oracle-hash` | `dsp_trace --hash` of each probe file (116 lines) |
| `docs/rederivation/snes-audio/probes/results.tsv` | what each probe measured, what the documents say, the verdict |
| `docs/rederivation/snes-audio/gauss-table.tsv` | the 512 Gaussian values, with their two sources |
| `docs/rederivation/snes-audio/envelope-rates.tsv` | the 32 rate periods and phase offsets, with each rate's measured step samples |
| `docs/rederivation/snes-audio/dsp-registers.tsv` | the register map: what each holds, when a write takes effect, status |
| `docs/rederivation/snes-audio/spc700-corners.tsv` | the SPC700 corner formulas, their vector files and results |
| `docs/rederivation/snes-audio/spc700_corners_check.py` | the script that checks those formulas against the vectors |
| `docs/rederivation/snes-audio/oracle-sgb-sound-probe.tsv` | the first pass's probe: the Game Boy oracle `obs_trace` does not see the S-DSP |

### What the session had

| Source | In the session | Identity |
|---|---|---|
| fullsnes (nocash): "SNES APU Memory and I/O Map", "Block Diagram", "SPC700 CPU" chapters, "DSP BRR Samples", "BRR Pitch", "ADSR/Gain Envelope", "Volume Registers", "Control Registers", "Echo Registers", "Low Level Timings" | yes | `~/.cache/slopgb-evidence/fullsnes.htm`, sha256 `3853b65a...79f6c6` (as SHA256SUMS there) |
| anomie's S-DSP document, revision 1212 (2015) with jwdonal's corrections | yes | `~/.cache/slopgb-evidence/anomie-apudsp-jwdonal.txt`, sha256 `21b793b1...0361bc` |
| anomie's SPC700 document | no | not on disk; fullsnes' SPC700 chapters and the vectors stand in |
| SingleStepTests SPC700 vectors | yes, 256 files × 1000 | `~/.cache/slopgb-evidence/spc700-singlestep/v1/<opcode>.json` |
| The S-DSP oracle `dsp_trace` | yes | `~/.cache/slopgb-oracle/dsp_trace`, sha256 `a054f766...4afb768b`, as recorded in [the trace set](snes-audio/oracle-traces/README.md) |
| The Game Boy oracle `obs_trace` | yes, blind to the S-DSP | the first pass's probe: one SOUND packet with effect `$0E` or `$00`, `au` equal on 60/60 frames (`oracle-sgb-sound-probe.tsv`) |

### The boundary the oracle observes

The emulator calls the DSP through `SDsp::write`, `SDsp::read` and
`SDsp::sample`, one stereo sample per call. `dsp_trace` applies a stream's
writes, calls `SDsp::sample` once, then reads ENVX, OUTX (all eight voices)
and ENDX; at the end it hashes the 64 KiB RAM. Consequences:

- Only whole-sample behaviour is observable. The documents describe a
  32-step frame (anomie's cycle table, fullsnes' T0-T31 chart): every write
  in that frame lands at some step, and each register is read at one step.
  Through this boundary a write before sample n either reaches sample n or
  sample n+1, and the probes show the same latency for voice 0 and voice 7
  (O1). So the frame's step order is not part of the specification; the
  per-sample stage order below is.
- Not observable by the trace, so not specified by it: what `SDsp::read`
  returns between a write and the next sample (a CPU write to ENVX or OUTX,
  KON read-back), and `SDsp::regs` (the `.spc` dump). These follow the
  boundary's own contract (registers read back as written, except ENVX,
  OUTX and ENDX, which return the DSP's values) and stay open below.

### Mechanism

The S-DSP is one fixed-function datapath that produces a stereo sample from
the register file and the 64 KiB RAM it shares with the SPC700 (fullsnes
"APU Block Diagram"). Per sample it runs, in this order (each step's source
in brackets; "oracle:" where only the oracle fixes it):

1. **Global counter** [anomie "COUNTERS"]. One counter shared by the eight
   envelopes and the noise generator, 0 at power-on, decremented by one
   (modulo 30720 = `$7800`) at the start of every sample. Rate r fires in
   this sample when (counter + offset(r)) mod period(r) = 0, i.e. on samples
   n (counting from 0 at power-on) with (n + 1 − offset(r)) mod period(r) = 0.
   Periods and offsets: [envelope-rates.tsv](snes-audio/envelope-rates.tsv).
   Every period is 1, 3 or 5 times a power of two and divides 30720, so the
   counter's own period is not observable beyond that.
2. **Noise** [fullsnes "Control Registers" NON; anomie $3D]. A 15-bit
   register, `$4000` at power-on. When the rate FLG & `$1F` fires:
   N ← (N >> 1) | ((N ⊕ (N >> 1)) & 1) << 14.
3. **Soft reset** (oracle). If FLG was written with bit 7 set since the last
   sample, every voice enters release with level 0. It acts once per write:
   a voice keyed on afterwards plays while the bit stays set (O11).
4. **Key-on** (oracle: every sample, one sample late). The KON bits written
   before the previous sample (writes within one sample OR together) key
   their voices on now, voice 0 first. A key-on reads the directory entry at
   DIR·`$100` + SRCN·4 (wrapping at 16 bits): the start word and, oracle,
   the loop word, both kept until the next key-on; clears the voice's ENDX
   bit; sets level 0, phase attack, position 0, filter history 0 and the
   decoded-sample buffer to zeros; reads and decodes the first block; and
   starts a 5-sample wait.
5. **Voices**, x = 0 to 7 in order:
   1. *Step* [fullsnes "BRR Pitch"; anomie $2D]. step = PITCH & `$3FFF`. If
      PMON bit x (x ≥ 1): step += ((out(x−1) >> 5) · step) >> 10, where
      out(x−1) is voice x−1's output of this sample (5.6); then, oracle,
      step = min(step, `$3FFF`) (fullsnes: "cropped to 128 kHz").
   2. *Position and block read* (oracle for the timing). A voice that has
      been keyed on and is past its wait adds step to its position. The interpolator's four taps are the decoded samples
      d[j−4] … d[j−1], j = position >> 12 (counted from the key-on, d[<0]
      = 0). When d[j−1] lies past the decoded samples, the block just played
      ends here: header flags 3 (end, loop) or 1 (end, no loop): read the
      block at the loop address (documents, SNES-5; the oracle read the same
      block again for flags 1); 0 or 2: read the next block (+9). A block read takes the header and all eight
      data bytes from RAM in this sample and decodes 16 samples (BRR decode,
      below).
   3. *Key-off*: KOFF bit x set (as it is now; oracle: every sample) → phase
      release.
   4. *Source*. Never keyed on, or waiting: 0. NON bit x: the noise value
      as a 15-bit signed number, doubled to 16 bits. Otherwise the Gaussian
      interpolation (below).
   5. *Envelope* (below), except in key-on samples k+1 to k+4 (wait 5 to
      2): documents, SNES-3 (the oracle stepped it from k+1).
   6. *Output*: out = (source · level) >> 11 (16-bit; OUTX = out >> 8).
      Left = (out · VOLL) >> 7, right = (out · VOLR) >> 7, added to the main
      sums and, with EON bit x, to the echo sums. The main sum clamps to 16
      bits after each voice (documents, SNES-9; the oracle did not clamp
      it); the echo sum does not (oracle: fullsnes is silent on it).
   7. *End flags* of a block that ended in 5.2 with the end bit: ENDX bit x
      = 1 (after the output, so the output of this sample is still heard);
      without the loop bit also release and level 0. The voice decodes on
      (documents, SNES-5; the oracle stopped it, with no further block
      reads or ENDX until key-on).
   8. *Wait* decremented. ENVX = level >> 4.
6. **Echo** [fullsnes "Echo Registers"; anomie $6D-$7D, $xF]. Address A =
   (ESA·`$100` + offset) mod `$10000`, ESA as written (oracle: no delay).
   Read the left word at A and the right word at A + 2 (little-endian, each
   byte address wrapping), 16 bits each, into an 8-entry history per side.
   With w[k] = h[k] >> 1 (15 bits) and C0 on the oldest, C7 on the newest:
   FIR = clamp16(wrap16(Σ_{k<7} (w[k] · C_k) >> 6) + ((w[7] · C7) >> 6))
   (documents, SNES-10; the oracle: clamp16((Σ h[k] · C_k) >> 7)). No final
   `& ~1` (anomie only).
7. **Main output**: clamp16(((main · MVOL) >> 7) + ((FIR · EVOL) >> 7)) per
   side.
8. **Echo write**, unless FLG bit 5: clamp16(clamp16(echo sum) +
   ((FIR · EFB) >> 7)) with bit 0 cleared (documents, SNES-9; the oracle
   kept it) to A (left) and A + 2 (right); the EON sum clamped once
   (oracle). The voices' RAM reads of this
   sample come before these writes.
9. **Offset**: if offset = 0, length = (EDL & `$F`) · `$800` bytes (0 → 4
   bytes: offset stays 0). offset += 4; offset ≥ length → 0.
10. **Mute**: FLG bit 6 → output (0, 0) (documents, SNES-8; the oracle
    muted on bit 7 too).

**BRR decode** [fullsnes "BRR Samples"; anomie "BRR DECODING", agreeing].
Block: header (bits 7-4 shift, 3-2 filter, 1 loop, 0 end), then 8 bytes,
high nibble first, signed. s = (n << shift) >> 1 for shift 0-12; for 13-15,
s = −`$800` if n < 0 else 0. With p1, p2 the previous two decoded samples
(the filter history, carried across blocks): filter 1: s + p1 + ((−p1) >> 4);
filter 2: s + 2p1 + ((−3p1) >> 5) − p2 + (p2 >> 4); filter 3: s + 2p1 +
((−13p1) >> 6) − p2 + ((3p2) >> 4). Clamp to 16 bits signed, keep the low
15 bits as a signed 15-bit value: that is the decoded sample and the next
history. All shifts are arithmetic.

**Gaussian interpolation** [fullsnes "4-Point Gaussian Interpolation"].
i = (position >> 4) & `$FF`; with the taps oldest … new:
t = (g[`$FF`−i]·oldest >> 10) + (g[`$1FF`−i]·older >> 10) +
(g[`$100`+i]·old >> 10), wrapped to 16 bits signed; t = clamp16(t +
(g[i]·new >> 10)); the source is t with bit 0 cleared (fullsnes' final
"SAR 1", kept in the 16-bit scale). anomie's form (>> 11 per term, wrap and
clamp at 15 bits) disagrees with the oracle on 14 of 126 output-chain
probes. g: [gauss-table.tsv](snes-audio/gauss-table.tsv).

**Envelope** [fullsnes "ADSR/Gain Envelope"; anomie $x5-$x7]. An 11-bit
level and a phase (attack, decay, sustain, release). Each sample:

| Mode | Rate | New value |
|---|---|---|
| Release | every sample | level − 8, floor 0 (no rate, no phase change) |
| ADSR attack | 2A+1 | level + 32; + 1024 at rate 31 |
| ADSR decay | 2D+16 | level − (((level − 1) >> 8) + 1) |
| ADSR sustain | SR | the same |
| GAIN direct (bit 7 = 0) | every sample | level = (GAIN & `$7F`) · 16 directly |
| GAIN 0 / 1 | GAIN & `$1F` | level − 32 / level − (((level − 1) >> 8) + 1) |
| GAIN 2 / 3 | GAIN & `$1F` | level + 32 / level + (32 if level < `$600` else 8) |

When the rate fires (direct GAIN: every sample), level = the new value
clamped to 0..`$7FF`; then, in every mode (documents, SNES-12; the oracle
moved the phase only with ADSR1 bit 7 set), decay → sustain if level >> 8
≤ SL (oracle: ≤; anomie says =, fullsnes level ≤ (SL+1)·`$100`), attack →
decay if the new value exceeded `$7FF` (signed). SL is ADSR2 bits 7-5 with
ADSR1 bit 7 set, else GAIN bits 7-5. The phase is kept when ADSR1 bit 7
changes. The bent increase decides on the level
(anomie's "pre-clamp" value gives the same result; fullsnes' "clipped"
value does not, and the oracle rejects it).

**Key-on timeline** (oracle, settled by O2/O3), for a KON written before
sample k: sample k unchanged; k+1 key-on (step 4); k+5 the first envelope
step (documents, SNES-3); k+1 … k+5 source 0; k+6 the first source sample, with position =
step (so at pitch `$1000` the taps are 0, 0, 0, d0 and the output is still
0); k+7 the first audible sample at pitch `$1000`. The documents give
5 empty samples and a frozen envelope until the 5th (anomie "BRR
DECODING"), which the code now follows; the oracle ran the envelope from
k+1.

**Why this structure.** The documents describe one shared datapath stepped
through a 32-step frame, and its observable effect at the sample boundary
is a fixed order of stages; the order above is the one the oracle fixes
(where a step's place matters it is pinned by a probe in results.tsv), and
it keeps the hardware's dependencies: voices in index order (PMON reads
voice x−1's same-sample output), voices before echo (RAM reads before echo
writes), one counter shared by envelopes and noise (anomie's structure; the
fuzz confirms one phase per rate across voices and noise). Alternatives the
evidence rejects: per-voice rate counters (phases would depend on key-on
time; o5-rates and the fuzz, with key-ons at random samples, show one
phase), a 2-sample KON/KOFF poll (o2 shows none), a register-file snapshot
taken once per sample (KON's one-sample latency and FLG bit 7's per-write
action are not snapshot behaviour).

**SPC700 corners** (vectors, not any emulator): formulas, files and fields
in [spc700-corners.tsv](snes-audio/spc700-corners.tsv), each 1000/1000 by
`spc700_corners_check.py`, which compares every register, PC, SP, the RAM
the vector lists and the cycle count. fullsnes gives the flag sets, DIV's
divider step by step ("SPC700 Division Overflow/Result (DIV YA,X opcode)"),
H for ADDW/SUBW ("carry from bit11 to bit12"), BRK's vector and flags
("Push $+1,PSW,PC=[FFDE] ...1.0..") and the reset ("PC=[FFFEh] ..00.0..");
the vectors pin the rest:

- ADDW: YA + word(dp), no carry in; C out of bit 15, H out of bit 11, V
  signed overflow, N Z on 16 bits.
- SUBW: YA − word(dp), no borrow in; C = no borrow, H = (YA & `$FFF`) ≥
  (word & `$FFF`), V signed overflow, N Z on 16 bits. CMPW: the same flags N
  Z C only, no store.
- DIV YA,X is one shift-and-subtract divider for every input, overflow
  included (fullsnes "SPC700 Division Overflow/Result (DIV YA,X opcode)").
  Its working register R is 17 bits wide and starts as YA (bit 16 clear);
  the divisor X lines up with R's top eight bits (9-16), so one subtraction
  takes X · `$200`. Nine steps, each:
  1. rotate R left one place within its 17 bits: the bit leaving bit 16
     comes back in at bit 0;
  2. the step's quotient bit is that returning bit XOR (R's bits 9-16 ≥ X),
     and it replaces bit 0;
  3. if the quotient bit is 1, R −= X · `$200` modulo 2¹⁷ (bit 0 is
     unaffected: the subtrahend's low nine bits are 0).

  Then A = R bits 0-7, V = R bit 8, Y = R bits 9-16; N = A bit 7 and Z =
  (A = 0), though the division is unsigned; H = (Y & `$F`) ≥ (X & `$F`) on
  the inputs (fullsnes: "odd dirt effect"); P B I C unchanged. 12 cycles
  (fullsnes "16bit ALU Operations"): the opcode read, a read of the next
  address whose value is unused, then 10 internal cycles (all 1000 vectors).
  What follows from the steps, checked on every input rather than added as
  rules: V is the first step's quotient bit, Y ≥ X, since bit 16 starts
  clear. If X ≠ 0 and Y < 2X, the quotient is below `$200`, each step's
  partial remainder stays below X, and V:A = YA / X, Y = YA mod X
  (fullsnes' "A=YA/X, Y=YA MOD X" below `$100`, its "intact 9bit result" in
  V:A below `$200`). Otherwise (Y ≥ 2X, X = 0 included) A and Y are still
  the steps' values, which fullsnes calls "useless garbage". The 1000
  vectors split 491 Y < X, 275 X ≤ Y < 2X, 234 Y ≥ 2X (5 of them X = 0); in
  609 of them a bit leaves bit 16 at some step, and the divider without the
  XOR term in step 2 fails exactly those 609.
- DAA: if C or A > `$99`: A += `$60`, C = 1; then if H or (A & `$F`) > 9:
  A += 6. DAS: if not C or A > `$99`: A −= `$60`, C = 0; then if not H or
  (A & `$F`) > 9: A −= 6. N Z from A; H unchanged.
- BRK (8 cycles): push the address after the opcode (high, low), then PSW;
  B = 1, I = 0; PC = word at `$FFDE`.
- Reset: PC = word at `$FFFE`, P = B = I = 0 (fullsnes). Nothing else is
  documented, and no vector starts from reset; the IPL ROM leaves A = X =
  Y = 0, SP = `$EF`, PSW = `$02` at its jump to the uploaded program
  (fullsnes "Boot ROM Disassembly").

**SF2 codec.** Its BRR decoder is the decoder above; its ADSR mapping reads
the periods of envelope-rates.tsv (seconds per step = period / 32 000).
Equality with the DSP decoder is by construction, not a hardware claim.

### Constants

| Constant | Value | Source | Status |
|---|---|---|---|
| Sample rate | 32 SPC700 clocks, 32 000 Hz | fullsnes "Low Level Timings"; anomie | documented |
| Gaussian table | 512 values `$000`…`$519`, non-decreasing; each four-tap sum `$7FF`…`$801` | fullsnes "BRR Pitch" = anomie gauss_coeffs (all 512 equal) | documented; oracle-confirmed (gauss-table.tsv) |
| Rate periods | 2048 … 1 (32 entries, rate 0 never) | fullsnes "ADSR/Gain (and Noise) Rates" = anomie | documented; oracle-confirmed for all 31 (envelope-rates.tsv) |
| Rate offsets | 0 / 1040 / 536 for periods 1·2ⁿ / 3·2ⁿ / 5·2ⁿ; 0 for rates 30, 31 | anomie "COUNTERS" | documented; oracle-confirmed |
| Global counter | 0 at power-on, −1 per sample before use, modulo 30720 | anomie | documented; oracle-confirmed (period unobservable beyond 30720) |
| Noise | 15 bits, `$4000` at power-on, bit 14 ← bit 0 ⊕ bit 1 | fullsnes, anomie | documented; oracle-confirmed (o9 noise-seed) |
| BRR block, shift rule, filters, 15-bit store | as above | fullsnes "BRR Samples" = anomie | documented; oracle-confirmed (brr-filter0-3, fuzz) |
| Interpolation | >> 10 per term, wrap 16 on three, clamp 16 on four, bit 0 cleared | fullsnes | documented; oracle-confirmed; anomie's form rejected |
| Envelope steps, modes | the table above | fullsnes = anomie | documented; oracle-confirmed |
| Sustain boundary | level >> 8 ≤ SL, on a fired step, in every mode; SL from GAIN bits 7-5 outside ADSR | the compare: none exactly; every mode and the GAIN SL: fullsnes "Gain Notes" = anomie (SNES-12) | the compare oracle (o6); the rest documented |
| Envelope multiply | (source · level) >> 11, 16-bit; OUTX = out >> 8; ENVX = level >> 4 | fullsnes ("upper 8bit"), anomie | documented scale; oracle-confirmed (126/126 chain probes) |
| Voice, main, echo-return, feedback volumes | (x · vol) >> 7, signed, floor | anomie, fullsnes ("sample·vol/128") | documented; oracle-confirmed |
| Voice sums | main clamped to 16 bits after each voice; echo sum clamped once | main: fullsnes Output Mixer = anomie (SNES-9); echo: anomie only | main documented; echo oracle (o8) |
| FIR | 15-bit words (>> 1), each term >> 6, the oldest seven wrapped to 16 bits, the newest added with a clamp; C0 oldest; no final mask | fullsnes FIR formula = anomie FFCx (SNES-10); anomie alone masks bit 0 | documented; the absent mask oracle (o4) |
| Echo buffer | EDL·`$800` bytes (EDL 0: 4), latched at offset 0; 4-byte L/R entries; 16-bit wrap | fullsnes, anomie | documented; oracle-confirmed |
| Echo store | 16 bits, bit 0 cleared | fullsnes `& $FFFE` = anomie (SNES-9) | documented |
| Key-on wait | 5 samples of source 0, first source at k+6 | anomie (5 empty samples) | documented count; oracle timing |
| PMON | step + ((out(x−1) >> 5)·step >> 10), min `$3FFF` | anomie formula = fullsnes product; fullsnes notes a crop | documented; clamp oracle (o7) |
| Power-on | registers 0, FLG `$E0`; ENDX 0; voices released, level 0, never keyed; echo offset 0, length 0, history 0 | fullsnes, anomie: FLG `$E0` behaviour, ENDX 0 (anomie) or `$FF` (fullsnes) | oracle for the rest (o9) |

### Evidence table

| Behaviour | Evidence | Status |
|---|---|---|
| BRR layout, shift rule, filters, 15-bit store | fullsnes "BRR Samples"; anomie; brr-filter0-3 traces | documented, oracle-confirmed |
| Gaussian table and interpolation form | fullsnes; anomie (table only); 126 output-chain probes; gaussian-pitch | documented (fullsnes form), oracle-confirmed |
| Interpolation taps, position update, block read instant | o3-brr-timing (impulses at three pitches, RAM rewrites) | oracle only (documents: 4-sample groups) |
| Envelope steps, modes, rates, phases | fullsnes; anomie; o5-rates (all 31 rates) | documented, oracle-confirmed |
| Phase transitions (attack end, sustain boundary, GAIN) | o6-envelope; fullsnes "Gain Notes", anomie $x5-$x7 | GAIN modes move the phase: documented (SNES-12); the compares oracle only |
| KON/KOFF: poll, latency, accumulation, envelope after key-on | o2-key-on, o1-latency; anomie "BRR DECODING" | the envelope frozen to k+5: documented (SNES-3); poll, latency, accumulation oracle only |
| Register write latency | o1-latency; fuzz | oracle (whole-sample granularity) |
| End flags, ENDX, End+Mute, loop address at key-on | o10-end; fullsnes "BRR Samples", anomie | End+Mute loops and decodes on: documented (SNES-5); the ENDX instant and the loop latch oracle only |
| FLG bit 7 per write; mute on bit 6 only | o11-flg7; fullsnes FLG, anomie FLG | per write: oracle (fullsnes' change-flag note fits, anomie's level does not); the mute documented (SNES-8) |
| Mixing: main sum, echo sum clamp, FIR, echo store | o4-sums, o8-mix, echo, echo-fir; fullsnes, anomie | main clamp per add, FIR, store mask documented (SNES-9, SNES-10); the echo sum's single clamp oracle only |
| Pitch modulation | fullsnes; anomie; o7-pmon, pmon | documented formula, clamp oracle |
| Noise generator | fullsnes; anomie; noise trace; o9 noise-seed | documented, oracle-confirmed |
| Power-on state | o9-power-on | oracle (hardware: registers are garbage per fullsnes and anomie) |
| Whole DSP | 13 hand streams + 20 recorded seeds + 116 probe streams + fuzz seeds 0-22 999 (`dsp_trace --fuzz`): `dsp_model.py` equals the oracle on every one (samples, ENVX, OUTX, ENDX, final RAM) | the specification reproduces the oracle |
| SPC700 ADDW, SUBW, CMPW, DIV, DAA, DAS, BRK | SingleStepTests 7a, 9a, 5a, 9e, df, be, 0f: 1000/1000 each; DIV also fullsnes "SPC700 Division Overflow/Result", equal to its text on all 65 536 × 256 inputs | pinned by vectors; DIV documented, vector-confirmed |
| SPC700 reset | fullsnes "/RESET" row; IPL listing | documented for PC, P, B, I; open for the rest |
| S-DSP output reaches no Game Boy test row | the first pass's `obs_trace` probe | settled for this tree |
| SF2 decode = DSP decode | construction | n/a |

### Oracle-only behaviours and what settles each

Each was open in the first pass; each is now fixed by a probe file (all
recorded in `probes/`, results in `probes/results.tsv`) and reproduced by
`dsp_model.py`. "Oracle only" here means the oracle fixes it and no hardware
evidence in this tree does; for the ones where the documents disagree, a
hardware run decides whether the oracle (and so this specification) is
right. A hardware test for any of them: an SPC700 program that writes the
registers at known cycles and reads ENVX, OUTX, ENDX through `$F2`/`$F3`,
or a digital capture of the output.

| # | Behaviour | Settled by | Oracle says | Documents say |
|---|---|---|---|---|
| O1 | when a write takes effect | o1-latency | the same sample for every register except KON (next sample), SRCN/DIR/loop word (key-on only), EDL (next offset wrap); no per-voice difference | per-cycle read steps; ESA a sample late |
| O2 | KON/KOFF poll, wait, read-back | o2-key-on | every sample; KON one sample late, writes OR; wait 5, envelope runs from k+1; read-back unobservable | 2-sample poll; last write wins; envelope frozen 5 samples (followed since 2026-12-11, SNES-3) |
| O3 | block read instant, taps, KON buffer | o3-brr-timing | whole block read when its first sample becomes the newest tap (block 0 at k+1); taps before the integer position; buffer and history zero at key-on; header from the read | 4-sample groups, 2 bytes each; history from the ring's end |
| O4 | interpolation and FIR overflow | o4-sums | fullsnes' interpolation; FIR one sum, clamp, no mask | FIR: first 7 wrap, last clamps (followed, SNES-10); & ~1 (anomie only) |
| O5 | rate phases, counter | o5-rates | anomie's offsets on a counter that starts at 0 and steps before use | anomie (same) |
| O6 | phase transitions, bent | o6-envelope | ADSR only; sustain at level >> 8 ≤ SL; bent on the level | both: GAIN moves the phase, SL from GAIN (followed, SNES-12); anomie: == SL; fullsnes: ≤ (SL+1)·`$100`, clipped bent value |
| O7 | pitch modulation | o7-pmon | same-sample out(x−1), step clamped to `$3FFF` | anomie: index clamp `$7FFF`; fullsnes: "cropped somewhere" |
| O8 | mix saturation | o8-mix | main sum unclamped; echo sum clamped once; echo store keeps bit 0 | clamp after each addition (main: both, followed, SNES-9; echo sum: anomie only); store & `$FFFE` (followed, SNES-9) |
| O9 | power-on | o9-power-on | registers 0, FLG `$E0`, ENDX 0, noise `$4000`, counter 0, echo offset 0; unkeyed voices silent | garbage registers; ENDX 0 or `$FF` |
| O10 | end without loop, ENDX, loop address | o10-end | ENDX after the output of the crossing sample; End+Mute re-decodes the ended block for that sample, then stops the voice; loop word read at key-on | jump to the loop address and keep decoding (followed since 2026-12-11, SNES-5); loop word read at loop time |
| O11 | FLG bit 7 | o11-flg7 | acts per write (before that sample's key-ons); mutes the output while set | level, held; mute is bit 6 only (followed, SNES-8) |

### Families

| Family | Rows | The specification predicts |
|---|---|---|
| SingleStepTests SPC700 (the plan's sweep) | 256 files × 1000 = 256 000 | the 7 000 rows of the corner files, checked here by script (not by the emulator); the other 249 000 are outside this plan's corners |
| DSP differential (`dsp_oracle` test, `SLOPGB_DSP_FUZZ_N`) | any number of seeds | every seed, as `dsp_model.py` does on seeds 0-22 999 |
| Hand streams and probes | 13 + 116 streams, 20 recorded seeds | all, by hash |
| SF2 vs DSP decoder | none yet | all, by construction |
| gbtr, mooneye (the README gate) | 7199 + 559 | untouched: no row drives these crates |

### Frozen save-state layout

User rule (2026-12-07): every old save state keeps loading and the
frontend does not change. Every Game Boy save state from format v10 on
that carries an SGB coprocessor tail holds the S-DSP as the 828-byte block
below, written by the ported DSP (the same layout from the plugin's first
save state, `a2345bb7`, to `40b8931f^`; the oracle's S-DSP is that one).
The block has no version and no length of its own, so it is a file format:
`SDsp::write_state` writes exactly these 828 bytes and `SDsp::read_state`
reads them, whatever the implementation keeps inside. Written by the
preparation role from the port's serializer at `40b8931f^`; sizes are
counted from it, not measured.

**Where it sits.**

| Layer | Layout | Version or length |
|---|---|---|
| Game Boy state | magic, u16 format version, …, one byte "coprocessor tail follows", the tail | the version stays in the core; the tail never sees it |
| SGB coprocessor tail | u32 length L, then the SPC700 plugin's blob (L bytes); then the 65C816 plugin's blob and the host's fields | L is the only length around the DSP |
| SPC700 plugin blob (`crates/slopgb-spc700-plugin/src/lib.rs`) | SPC700 state, 65 717 bytes (the 64 KiB RAM first); **the DSP block, bytes 65 717 to 66 544**; the host's counters, 20 bytes: cycles (u64), cycles toward the next sample (u32), samples (u64) | L = 66 565 in every old state |

The plugin receives the blob alone and loads it best-effort: a short or
shifted blob restores part of the chip and reports nothing. L is the only
thing that tells two layouts apart today; a later layout change needs a
version inside the blob.

**Encoding.** Little-endian. Signed values are two's complement; a 32-bit
field holds its value sign-extended. A flag is one byte, 0 or 1 (a reader
takes non-zero as set). "×2" marks a decoded sample (the 15-bit value of
BRR decode above) stored doubled, so its low bit is 0: a reader halves it
(arithmetic shift), a writer doubles it.

**Global part** (offsets in the block).

| Offset | Width | Field | Range; power-on | Reader / writer |
|---|---|---|---|---|
| 0 | 128 | register file: byte i is register $i as last written through the port | power-on 0, FLG ($6C) `$E0`. The ENVX and OUTX bytes ($x8, $x9) hold written values, not live ones; $7C is always 0 (an ENDX write stores 0 there) | read all 128 as the register file; write 0 at $7C |
| 128 | 4 | global counter (Mechanism 1), the value the most recent sample used | 0 … `$77FF`; 0 | as is |
| 132 | 4 | noise register (Mechanism 2) | 0 … `$7FFF`; `$4000` | as is |
| 136 | 1 | KON bits written since the most recent sample (writes OR together); they key on at the start of the sample after next | 0 | as is |
| 137 | 1 | KON bits written before the most recent sample; they key on at the start of the next sample (Mechanism 4) | 0 | as is |
| 138 | 1 | the last value written to KON | 0 | redundant, equals register byte $4C: read ignores it, write copies $4C |
| 139 | 1 | ENDX (the live end flags) | 0 | as is; ENDX reads come from here, not from $7C |
| 140 + 77·x | 77 | voice x, x = 0 … 7 in order | | table below |
| 756 | 72 | echo | | table below |

**Voice record** (offsets in the record). The record keeps the block read
last (at the key-on, or when its first sample became the newest tap,
Mechanism 5.2), "the buffer" here, and how far into it the position is.

| Offset | Width | Field | Range; power-on | Reader / writer |
|---|---|---|---|---|
| 0 | 2 | address the buffer's block was read from | 0 | the next read, when one more sample is needed with b = 16: this + 9 (end flag clear), the loop address (end and loop set), this same address (end set, loop clear: the oracle's 5.2 re-read, then the voice stopped; since SNES-5 the loop address as for end and loop) |
| 2 | 2 | loop address, read from the directory at the key-on | 0 | as is |
| 4 | 32 | the buffer: the block's 16 decoded samples, first to last, ×2, 16 bits each | 0 | as is |
| 36 | 1 | b: how many buffer samples have entered the interpolator taps | 0 … 16; 16 | 0 only from a key-on until the first sample enters, then 1 … 16: the position's integer part, counted from the key-on, is 16·(blocks read since the key-on − 1) + b. Read clamps to 16 |
| 37 | 1 | end flag (header bit 0) of the buffer's block | 0 | the other header bits are neither kept nor needed |
| 38 | 1 | loop flag (header bit 1) | 0 | as is |
| 39 | 4 | filter history, newest: the last sample decoded, ×2 | 0 | redundant: buffer sample 15 |
| 43 | 4 | filter history, older, ×2 | 0 | redundant: buffer sample 14 |
| 47 | 16 | the four interpolator taps, oldest first, ×2, 32 bits each: d[j−4] … d[j−1] in 5.2's terms, 0 before the first decoded sample | 0 | with b ≥ 4 they equal buffer samples b−4 … b−1; with b < 4 the first 4 − b are the previous block's last samples, kept only here |
| 63 | 2 | position fraction: the position's low 12 bits | 0 … `$FFF`; 0 | the Gaussian index is fraction >> 4 |
| 65 | 4 | envelope level | 0 … `$7FF`; 0 | no separate ENVX is kept: until the next sample a reader's ENVX is level >> 4 |
| 69 | 1 | envelope phase: 0 attack, 1 decay, 2 sustain, 3 release | 3 | read takes any other value as release |
| 70 | 1 | key-on wait: samples still to come with source 0 and no position step | 0 … 4 between samples (the key-on's own sample takes 5 to 4); 0 | as is |
| 71 | 1 | stopped: never keyed on since power-on, or (written by the oracle only, before SNES-5) stopped by an end-without-loop block (5.7) | 1 | the format does not tell the two apart and nothing observable does. When set, level and wait are 0; the phase byte may hold 0-2 (the phase at the stop, kept unless a key-off or soft reset followed): read it as release, write 3. Buffer, b, taps and fraction are frozen at the stop and unused until the next key-on |
| 72 | 1 | OUTX: out >> 8 as a signed byte | 0 | redundant: from the next field |
| 73 | 4 | out (5.6), the voice's output in the most recent sample | −32 768 … 32 767; 0 | needed only for OUTX reads before the next sample (PMON reads the same sample's out) |

A voice never keyed on is all zero but b = 16, phase 3, stopped 1.

**Echo** (offsets in the block).

| Offset | Width | Field | Range; power-on | Reader / writer |
|---|---|---|---|---|
| 756 + 8·n | 4 + 4 | FIR history entry n, n = 0 (oldest, C0) … 7 (newest, C7): the left, then the right 16-bit word read from the echo buffer | each −32 768 … 32 767; 0 | Mechanism 6's per-side history, interleaved |
| 820 | 4 | echo offset: bytes from ESA·`$100` to the entry the next sample reads and writes | a multiple of 4 below the latched length; 0 | as is |
| 824 | 4 | latched echo length in bytes (Mechanism 9) | EDL·`$800` for EDL 1-15, 4 for EDL 0, 0 before the first sample | used only while the offset is non-zero (at offset 0 the next sample latches it again); write 4 for an EDL-0 latch |

**Not in the block.** A soft reset (FLG bit 7) written since the last
sample: the port applied it at the write, so the block's voices already
show it. A writer with a reset pending writes every voice in phase 3 at
level 0; a reader starts with none pending. Steps 1-2 of the next sample
do not touch the voices, so that sample comes out the same. Anything else
an implementation keeps (a latched ENVX or OUTX, the whole header byte, a
separate "keyed" flag, the next block's address) is derived on read from
the fields above.

**Fixtures.** docs/rederivation/snes-audio/state-fixtures/ (its README
says how they were made and lists every cut): 364 DSP blocks cut from the
13 oracle-traces streams, fuzz seeds 0-19 and five streams written for
them, and three whole SPC700 plugin blobs. A throwaway example beside
`dsp_trace` at the oracle's commit `64ca78d8` (its S-DSP is `40b8931f^`'s
but for comments) runs a stream the same way and stops at cut n: after the
stream's items for sample n, before sample n, so bytes 136 and 137 and a
just-written FLG bit 7 are caught. A line holds the stream, n, the RAM
hash at the cut, the record hash of samples n to the end and the final
RAM hash (both as `dsp_trace --hash` computes them), and the block in
1 656 hex digits. In the port, `SDsp::read_state` of every fixture writes
back the same bytes and runs on to the same hashes. The written streams
cover what the oracle streams miss: KON pending in both slots; voices
stopped by an end-without-loop block in sustain, decay and attack; b = 1-3
(pitch `$3FFF` alone mostly lands on b = 3, so pitches `$2800`, `$3555`
and `$1800` join it); EDL 15 at non-zero offsets, and EDL written 0
mid-buffer (a latched EDL 0 keeps the offset at 0 between samples, so that
is the only EDL-0 cut at a non-zero offset); FLG `$80` written for the cut
sample. Port output, data like the oracle traces, so the clean room may
read it.

The clean-room test over them runs the stream on the new `SDsp` to the
cut (RAM hash equal), then checks (a) its `SDsp::write_state` equals the
fixture byte for byte, except the phase byte of a stopped voice; (b) a
fresh `SDsp` given the fixture by `SDsp::read_state` and the same RAM,
run to the stream's end, gives every later sample, ENVX, OUTX, ENDX and the
final RAM that `dsp_trace --voices` gives for the whole stream.

As built (implementation role, 2026-12-07): `SDsp::write_state` and
`SDsp::read_state` write and read this block; that test is
`state_fixtures_load_and_write_back` (`crates/slopgb-snes-apu/tests/dsp_oracle.rs`,
all 364 lines, plus each stream's `# whole` line), and
`old_save_state_blobs_load_and_run_on` (`crates/slopgb-spc700-plugin/src/lib_tests.rs`)
loads the three plugin blobs, saves them back unchanged and matches their
PCM (each pair L then R, little-endian, FNV-1a 64) and RAM hashes. To keep
the conversion lossless the implementation holds the block's own terms
where they differ from a derived form: the address the buffer's block was
read from (not the next one), its end and loop bits, a power-on position of
16, an EDL-0 latch of 4 bytes, and the soft reset applied at the FLG write
(the block has no pending flag; ENVX then reads 0 before the next sample,
as the ported DSP's did).

### Open

- No task in the plan is marked "fable recommended"; none was skipped.
- Not observable by `dsp_trace`, so specified only by the boundary's
  contract: `SDsp::read` between a write and the next sample (ENVX/OUTX
  after a CPU write, KON read-back), and `SDsp::regs` for ENVX, OUTX, ENDX
  and KON. A trace that reads registers between writes would settle them.
- Save-state layout: frozen as the port wrote it (Frozen save-state layout,
  above); the coprocessor tail stays unversioned as the Migration section
  says.
- O2c, O4b, O6a, O8a, O8c, O10a, O10b and O11b follow the documents since
  2026-12-11, against the oracle; no hardware capture checks either side.
- Hardware truth where the oracle and the documents disagree (O1-O4,
  O6-O11; O5 agrees with anomie): no hardware capture exists in this tree.
  Until one does, the oracle is the bar and these stay "oracle only". No
  test ROM drives these crates either; the verdict on each item, and the
  documents against the oracle where it is an artefact, are in
  [De-bias: ROM-source analysis](#de-bias-rom-source-analysis).
- SPC700 reset: A, X, Y, SP and N V H Z C at reset are undocumented and
  unobserved by an IPL-booted program.

Commands this section relies on (run from the repository root unless
noted; `O=~/.cache/slopgb-oracle/dsp_trace`, `S=docs/rederivation/snes-audio`):

```sh
sha256sum ~/.cache/slopgb-oracle/dsp_trace ~/.cache/slopgb-evidence/fullsnes.htm \
  ~/.cache/slopgb-evidence/anomie-apudsp-jwdonal.txt       # the identities above
python3 -I $S/spc700_corners_check.py                       # 7 lines, each 1000/1000
python3 -I $S/spc700_corners_check.py --div-exhaustive      # "16777216 equal, 0 differ", "fails on 0", "1000/1000"
for f in $S/probes/*.stream; do                             # 116 streams, no diff
  python3 -I $S/dsp_model.py $f | diff - ${f%.stream}.oracle-hash; done
for f in $S/oracle-traces/streams/*.stream $S/oracle-traces/fuzz/*.stream; do
  $O --hash $f | diff - <(python3 -I $S/dsp_model.py $f); done   # 33 streams, no diff
python3 -I $S/dsp_model.py --fuzz $O 0 22999               # "23000 equal, 0 differ"
$O --voices $S/probes/<file>.stream                         # the values in results.tsv
CARGO_TARGET_DIR=target/spec cargo test --offline -p slopgb-core --test doc_symbols
```

### Clean-room record

Specification (1c86eea3, 73bd4065), implementation (e3db4afd) and the save-state implementation (87b6a199) ran as separate sandboxed sessions; the two implementation sessions had no access to the ported code, its history, fullsnes or any emulator source. Their transcripts show no read outside the clone, the SingleStepTests vectors, oracle runs and the session's own task output; the specification sessions read fullsnes and anomie's S-DSP document, as allowed. The implementer's base (40b8931f, rebased as 2beee9fc) kept the snes_spc notice line in `dsp/mod.rs` and in slopgb-sf2's `brr.rs` and `mapping/adsr.rs`, which the session removed; its kept tests assert behaviour only. The plan's inventory names upstream identifiers (`counter_rates`, `new_kon`, `instructionDivide`); none reappears in the new code. The audit (2026-12-07) compared the new code with the port at 40b8931f^ and with snes_spc 0.9.0's `SPC_DSP.cpp` (bsnes is not on disk; its SPC700 routines were compared as published). The S-DSP follows neither: it has no per-cycle voice steps, no BRR ring buffer and no mirrored echo history; BRR decode uses fullsnes's 15-bit formulas; the envelope follows the specification's mode table. The Gaussian table is generated from `gauss-table.tsv` and the rate periods and offsets come from `envelope-rates.tsv`, both documented hardware data. ADDW and SUBW compute their 16-bit flags directly where bsnes chains two 8-bit adds; DAA, DAS and BRK are the textbook forms the vectors pin. DIV's overflow branch was bsnes's closed form, written by the specification session from recall while it called fullsnes silent; fullsnes's "SPC700 Division Overflow/Result" divider gives the same A, Y and V on all 65 536 × 256 inputs, and the audit asks that the specification cite it and `op_div` implement it. slopgb-sf2 now decodes through the DSP's decoder and times envelopes from its rate table; nothing of the old codec remains. The frozen save-state layout (555b1882, 23d22357), written by a role that read the port's serializer, gives offsets, widths and meanings in specification terms, with no port field names. The state session made each voice hold its current block's address and end and loop bits, which a lossless conversion needs, and applied the soft reset at the FLG write as the port did; the format does not force the latter, which shows only in ENVX reads before the next sample. Verdict PASS-WITH-CHANGES, the changes being this record, DIV rewritten from the fullsnes divider, and the README, `THIRD_PARTY_LICENSES.md`, `sgb-audio.md` and `spc700.md` brought up to date with the code. DIV was then rewritten from the fullsnes divider by a second specification/implementation pair (commits 2a068b84, 46c9a3da).

### De-bias: ROM-source analysis

Implementation role, 2026-12-08, in a clean room on this branch. The method
per oracle-only item: switch it off and run the gbtr census, read the
source of every test ROM whose row moves, and decide from what those ROMs
measure whether the oracle's behaviour is hardware or an artefact of how the
port was built. The session could read anomie's S-DSP document, the
SingleStepTests vectors, this plan and its probe files. fullsnes was denied,
so its statements here are taken from this plan and `probes/results.tsv`.

**Rows: none, for every item.** One mutation covers them all. In a scratch
copy, `SDsp::read`, `SDsp::write`, `SDsp::sample`, `Spc700::step` and
`ipl_rom` panic on entry. Its gbtr census is identical to the unmodified
tree's (7204 lines: 7202 `pass`, plus the harness's two `demo` self-test
`fail`s), `golden_fingerprint` passes, and so do mooneye (94/94),
`tests/savestate_migration.rs` (8/8) and `tests/sgb_bootrom.rs` (1/1). The gbtr binary does
not even link those functions: the scratch `slopgb_snes_apu` rlib holds all
five panic strings and the test binary holds none. slopgb-core uses only
the crate's `state` module (`crates/slopgb-core/src/lib.rs:36-49`). The
SPC700 and the S-DSP run only inside `slopgb-spc700-plugin`.

**ROM sources: none.** No test ROM in the evidence drives the SNES side.
`test-roms/` and `~/.cache/slopgb-test-rom-src/` hold Game Boy suites only.
Their one SGB directory, SameSuite `sgb/`, tests `MLT_REQ`
(`command_mlt_req.asm`, `command_mlt_req_1_incrementing.asm`), and there is
no `.sfc`, `.smc` or `.spc` file on disk. Step 2 therefore has nothing to
read. Each entry below gives the closest hardware-level evidence instead:
anomie's document (cited by line of
`~/.cache/slopgb-evidence/anomie-apudsp-jwdonal.txt`, whose sha256 is given
above) and, for the SPC700, the SingleStepTests vectors.
Each vector lists one bus access or wait per cycle of the instruction. How
the vectors were generated is not recorded in this tree.

**How the port got there, in general.** The table "What is ported today"
says the port took snes_spc's per-sample formulas verbatim: the BRR decode
loop, the Gaussian table and interpolation, and the rate tables. Its key-on
and loop/end handling were derived from snes_spc with fullsnes, and its echo
from bsnes with fullsnes. The frozen save-state layout, written from the
port's serializer, shows how it sequenced them:

- the DSP is called once per sample. The plugin applies each `$F3` write
  inside the instruction that makes it, and calls `SDsp::sample` after the
  instruction that completes 32 cycles
  (`crates/slopgb-snes-apu/src/spc700/ports.rs:72-83`,
  `crates/slopgb-spc700-plugin/src/lib.rs:107-120`);
- each voice holds one whole 16-sample decoded block;
- KON has two slots;
- there is no pending soft-reset flag.

anomie credits blargg, snes_spc's author, with "most of the timing data"
(lines 26-27). It describes a 32-cycle loop in which each register is
loaded at its own cycle (lines 127-195, 565-567), and a 12-sample ring that
is decoded 4 samples at a time (lines 380-384). Where the oracle's timing
departs from that description, the departure therefore comes from the
port's whole-sample, whole-block sequencing and not from that timing data.
This is an inference from the inventory, the layout and anomie; the port's
text was not read.

**Why the code stays** (as decided on 2026-12-08; on 2026-12-11 the user
ruled that the items where both documents agree against the oracle follow
the documents: O2c, O4b, O6a, O8a, O8c, O10a, O10b, O11b, in [Six rules to
the documents](#six-rules-to-the-documents-2026-12-11)). No ROM decides any
item, so the rule for that case
applies: record the item and leave the code. The items marked "artefact"
have document evidence against the oracle. No row or capture could check a
replacement, though, and the plan's bar for these crates is sample-exact
equality with the oracle plus the frozen 828-byte block (Acceptance, Open).
Replacing an artefact means deciding to take the documents over the oracle
with nothing to check the result against; each entry records what the
documents give for that decision. Every DSP item would be settled by the
hardware test of the oracle-only table above: an SPC700 program that reads
ENVX, OUTX and ENDX at known cycles, or a digital capture. The IPL items
need a capture of the port bus.

| # | Item | Rows | Closest evidence (no ROM source exists) | How the port got there | Verdict | Change |
|---|---|---|---|---|---|---|
| O1a | A write before sample n reaches sample n, for every voice and global register (VOL, PITCH, ADSR, GAIN, MVOL, EVOL, EFB, FIR, NON, EON, PMON), voice 0 and voice 7 alike | 0 | anomie loads each register once per loop, at a cycle of its own and per voice (VOLL: voice 0 at cycle 31, voice 7 at cycle 20; lines 601-604). On hardware a write therefore reaches the next output or the one after, depending on its cycle in the loop and on the voice | One sample call per 32 cycles, so every write of the window lands before all the loads. A `$F3` write in an instruction that straddles the boundary also lands before that sample | artefact of the whole-sample boundary: no single latency is the hardware's, and any whole-sample model has to pick one | none |
| O1b | ESA takes effect with no delay | 0 | anomie `$6D`: ESA is loaded 32 cycles before it is used for a write, so writes "appear to be delayed by at least a full sample" (lines 993-997). fullsnes: 1-2 samples on the old page | The same whole-sample call | artefact (both documents) | none |
| O1c | EDL is taken when the offset is 0; SRCN and DIR are used at key-on | 0 | anomie agrees: EDL lines 1008-1015, SRCN lines 633-635, DIR lines 972-974. The loop exception is O10c | n/a | hardware (documented) | none |
| O2a | KON and KOFF act on every sample | 0 | anomie polls both every other sample (lines 187-195, 799-811, 841-843), and so does fullsnes (results.tsv). anomie adds that the poll's phase against the timers is chosen at power-on or reset (lines 192-195), so a 2-sample poll has no fixed phase on hardware either | Two KON slots (block bytes 136-137), stepped once per sample call | artefact (both documents) | none |
| O2b | KON writes within one sample OR together | 0 | anomie: of two close writes, "usually but not always only the second value will have an effect" (lines 799-806) | Slot byte 136 ORs the writes (layout) | artefact (both documents) | none |
| O2c | KON acts one sample late, and the envelope runs from k+1 | 0 | anomie "BRR DECODING" #0-#6 (lines 423-445): no envelope update until #5, and the first data sample at #6. The oracle keeps that count of 5 empty samples | The key-on is applied at the start of the next sample call | the latency is the boundary artefact of O1a; the envelope from k+1 is an artefact (anomie) | documents since 2026-12-11 (SNES-3): no envelope step until k+5; the one-sample latency stays |
| O3 | A block's 9 bytes are read, and its 16 samples decoded, when its first sample becomes the newest tap. The header is taken at that read, and the filter history is 0 at key-on | 0 | anomie: a 12-sample ring whose 4-sample groups are decoded at S4 only when needed (lines 101-104, 380-384); the header is loaded every sample at S3b (lines 88-89); the first block's history comes from the ring's physical end (lines 401-404) | A whole 16-sample decoded block per voice (layout, voice record offsets 4-36) | artefact (anomie). It shows only when RAM under a playing block is rewritten, or when the first filter is non-direct after an earlier sound | none |
| O4a | Interpolation: >> 10 per term, the first three summed with a 16-bit wrap, the fourth added with a 16-bit clamp, bit 0 cleared | 0 | fullsnes matches the oracle on 126/126 chain probes. anomie's form (>> 11, wrap and clamp at 15 bits; lines 549-559) misses 14 of them | snes_spc's interpolation, ported verbatim (inventory) | hardware per fullsnes; undecided against anomie | none |
| O4b | FIR: one 8-term sum of 16-bit words, >> 7, one clamp, no mask | 0 | anomie: 15-bit words (the 16-bit word >> 1), >> 6 per term, the first seven terms wrap at 16 bits, the newest clamps, then `& ~1` (lines 1029-1048). fullsnes gives the same (results.tsv) | The echo came from bsnes with fullsnes and is marked "derived" (inventory); the port's text was not read | artefact (both documents) | documents since 2026-12-11 (SNES-10): 15-bit words, `>> 6` per term, seven-term wrap, clamped eighth add; anomie's final `& ~1` is not in fullsnes and stays off |
| O5 | Rate periods and offsets; the counter starts at 0 and steps before use | 0 | anomie "COUNTERS" (lines 198-245) matches the oracle for all 31 rates | snes_spc's rate tables (inventory) | hardware (documented); not oracle-only | none |
| O6a | GAIN modes never move the phase | 0 | anomie: the attack → decay → sustain moves "happen even when ADSR mode is not selected" (line 697). fullsnes says the same (results.tsv) | Not determinable without the port's text | artefact (both documents) | documents since 2026-12-11 (SNES-12): the phase moves in every GAIN mode, SL from GAIN bits 7-5; the compares stay (O6b) |
| O6b | Decay moves to sustain when level >> 8 ≤ SL | 0 | anomie uses = SL (lines 694-695). Its = and the oracle's ≤ agree while the level decays from above: a step of at most 8 cannot skip a 256-wide band. They differ only when SL is raised above the level mid-decay (`sl-raised-at-200`). fullsnes's "level ≤ (SL+1)·`$100`" also stops on a level of exactly (SL+1)·`$100` | n/a | undecided (the documents disagree with each other) | none |
| O6c | The bent increase is decided on the level | 0 | anomie decides on the pre-clamp value (lines 708-709), which is equivalent. fullsnes uses the clipped value (results.tsv) | n/a | hardware per anomie; undecided against fullsnes | none |
| O7a | PMON: step + ((out(x−1) >> 5)·step >> 10), using voice x−1's output from the same sample | 0 | anomie lines 455-461 and 921, with the S3c output at line 92; fullsnes's product is the same | n/a | hardware (documented) | none |
| O7b | The modulated step is capped at `$3FFF` | 0 | anomie caps the position at `$7FFF` instead (lines 459-461). fullsnes: "cropped" somewhere | n/a | undecided | none |
| O8a | The main voice sum is not clamped | 0 | anomie clamps to 16 bits after each addition (line 55), and fullsnes does the same | Not among the inventory's rows; the port's text was not read | artefact (both documents) | documents since 2026-12-11 (SNES-9): clamp after each voice |
| O8b | The echo input clamps the EON sum once, adds the feedback, then clamps | 0 | anomie clamps after each addition (lines 63-67) | As O4b | artefact (both documents) | none: fullsnes gives no overflow handling for the echo sum, so the documents do not agree here (re-read 2026-12-11) |
| O8c | The echo store keeps bit 0 | 0 | anomie writes a 15-bit sample left-aligned and drops the low bit (lines 68-71). fullsnes: `& $FFFE` | As O4b | artefact (both documents) | documents since 2026-12-11 (SNES-9): bit 0 cleared |
| O9a | At power-on the register file is 0, except FLG `$E0` | 0 | anomie: most registers are uninitialized, the values differ between chips, and they are kept over reset (lines 574-576) | n/a | undecided: no value is the hardware's, and the oracle's zeros are a choice | none |
| O9b | FLG acts as `$E0`; ENDX 0; noise `$4000`; counter 0 | 0 | anomie lines 578-583, 938-939 and 203-204. fullsnes gives ENDX `$FF` | n/a | hardware per anomie | none |
| O9c | A voice never keyed on reads no BRR and never sets ENDX | 0 | anomie: voices run even when keyed off, so after power-on ENDX bits "may have been set by BRR decoding" (lines 406, 581-583) | The "stopped" byte is 1 at power-on (layout, voice offset 71) | artefact (anomie) | none |
| O10a | An end block without the loop bit stops the voice's decoding | 0 | anomie: decoding never stops. A block with the end bit always continues at the loop address, and a clear loop bit only releases the envelope (lines 406-420). fullsnes says the same | The "stopped" byte (voice offset 71) is set by an end-without-loop block | artefact (both documents) | documents since 2026-12-11 (SNES-5): End+Mute releases at level 0 and decoding goes on |
| O10b | The crossing sample re-decodes the ended block | 0 | This follows from O10a's stop inside a whole-block buffer. In anomie the next block is the loop block | The layout's "this same address" rule (voice offset 0) | artefact | documents since 2026-12-11 (SNES-5): the loop block, as for End+Loop |
| O10c | The loop word is read from the directory at key-on only | 0 | anomie: SRCN and DIR are used when the voice "afterwards loops or is keyed on" (lines 633-635, 972-974), and S2 loads the pointer on a loop (lines 81-83) | Each voice keeps its loop address (voice offset 2) | artefact (both documents) | none |
| O10d | ENDX is set after the output of the sample that plays past the end block | 0 | anomie sets ENDX when the end block is decoded, "at the START of decoding" (line 892), readable at S7 (line 898). Decoding runs ahead of playback through the ring (lines 417-420) | With a whole-block buffer, the end is known only at the crossing | artefact (anomie) | none |
| O10e | An ENDX write before a sample loses to that sample's crossing | 0 | anomie: a write up to 2 cycles before S7 wins (lines 900-901) | The whole-sample call (O1a) | the boundary artefact of O1a | none |
| O11a | FLG bit 7 acts once per write | 0 | anomie treats it as a level that acts every sample at each voice's S3c until it is rewritten (lines 814-826, 879-880). fullsnes's change-flag note fits the oracle (results.tsv) | Applied in `SDsp::write`; the layout has no pending flag | undecided (the documents disagree) | none |
| O11b | FLG bit 7 mutes the output | 0 | anomie: under a soft reset, "echo processing still continues, and any remaining echo data will continue to echo and generate samples" (lines 848-851), and the mute is bit 6 (lines 857-858). fullsnes also mutes on bit 6 only | n/a | artefact (both documents) | documents since 2026-12-11 (SNES-8): bit 6 alone mutes |
| O11c | The soft reset zeroes every level at the write, so ENVX reads 0 before the next sample. Only `SDsp::read` sees this | 0 | anomie checks FLG bit 7 at each voice's S3c (lines 879-880) and updates ENVX at S9 (lines 728-729) | The port applied it at the write ("Not in the block" above) | artefact, kept because the frozen block has no pending-reset field | none |
| S1 | At SPC700 reset, A = X = Y = SP = 0 and N V H Z C = 0 | 0 | fullsnes gives only P = B = I = 0. V and H reach uploaded code through the IPL handoff ("as found"). No vector starts from reset | n/a | undecided | none |
| I1 | IPL protocol: the kick bounds; the second sample; the acknowledgement as port 0 resampled; the zero-fill order, with `$0001` cleared then overwritten and `$0000` kept; C = 1 at the handoff; SP kept through `$FFC9`; the registers at a store | 0 | The program equals the original firmware byte for byte ([IPL clean-room record](#ipl-clean-room-record)), and the core's instruction results match all 256 000 SingleStepTests vectors. Each behaviour follows from the listing in `ipl_rom`'s comment: the bounds from `bpl` on y − p, the resample from `movw ya,$F4` | The oracle ran the original bytes on that core | hardware (the firmware's own behaviour) | none |
| I2 | The IPL cycle figures: every "at or before" bound and every latency | 0 | Sampling instant: the oracle applies a CPU-side write before the first step that starts at or after it, so a port is sampled at the start of the reading instruction. The vectors' bus logs (1000/1000 per opcode) put the read on the instruction's 3rd cycle for `mov y,dp` (EB), `cmp y,dp` (7E) and `mov a,dp` (E4), on the 4th for `cmp dp,#imm` (78), and on the 3rd and 5th for `movw ya,dp` (BA): two instants where the specification has one. Writes land on the last cycle (8F, CB, C4, D7), as the oracle prints them, except `movw dp,ya` (DA), which writes the low byte one cycle before the high. Absolute figures: the SPC700 clock comes from the S-DSP's input clock, observed between 24 592 800 and 24 645 600 Hz (anomie lines 8-13), so the SPC700 cycle on which a CPU-side write lands is not a hardware constant. Distances inside the SPC700 (C+12, C+19, the 7-, 9- and 11-cycle loops) are fixed by the firmware and the cycle table | `Spc700::step` executes one whole instruction, and the trace driver applies writes before it | artefact for the sampling instants (each bound moves later by the read's offset) and for `movw`'s split; the loop distances are hardware-derived | none: a bus-cycle core would change `Spc700::step`'s contract and every step table, with no row to check it |

Not listed: what the SingleStepTests vectors pin (the SPC700 corners), and
what the documents and the oracle agree on (the Constants table marked
"documented; oracle-confirmed"). Neither is oracle-only.

### Six rules to the documents (2026-12-11)

Implementation role, in a clean room on `rederive`, with fullsnes and
anomie's document open. The user's rule: where both documents agree against
the oracle, follow the documents. Lines are of
`~/.cache/slopgb-evidence/fullsnes.htm` (F) and
`~/.cache/slopgb-evidence/anomie-apudsp-jwdonal.txt` (A). For every part
below, both texts were read in full at the cited lines; where they do not
in fact agree, that part keeps the oracle's rule and says why.

| Item (O-items) | fullsnes | anomie | Verdict | Change |
|---|---|---|---|---|
| SNES-3 (O2c) | "Control Registers", KON, F 3053-3054: "there are 5 'empty' samples before envelope updates and BRR decoding actually begin" | the same sentence at A 796-797; "BRR DECODING" A 426-445: #1-#4 "No ... envelope updating", "#5 = Envelope updating begins. The sample output is still '0x0000'", #6 the first data sample | agree: the envelope does not move in the empty samples. Only anomie's table gives the instant (#5); fullsnes' sentence is anomie's, and its loose "before ... BRR decoding" (decoding starts at #2) does not fix it more finely | changed: no envelope step in key-on samples k+1 to k+4 (wait 5 to 2); the first at k+5, the fifth empty sample. KOFF still acts in the wait (F "KON/KOFF Notes": a KON under KOFF "is turned off again 2 samples later") |
| SNES-5 (O10a, O10b) | "BRR Samples" F 2712: "Code 1 = End+Mute (jump to Loop-address, set ENDx flag, Release, Env=000h)"; ENDX F 3093-3094: "BRR processing, and therefore the setting of bits in this register, continues even for voices in the Release state"; NON F 3111: "the hardware keeps decoding BRR sample blocks" | A 406-409: "BRR decoding never stops for a voice ... it always loops after reaching a block with 'e' set ('l' clear again just sets the envelope)" | agree: an End+Mute block is followed by the loop block and decoding goes on | changed: End+Mute reads the loop block as End+Loop does, releases at level 0, sets ENDX, and the voice keeps decoding (later end blocks set ENDX again). Unchanged: the instant (after the crossing sample's output, O10d) and the loop word read at key-on (O10c), both SNES-6 |
| SNES-8 (O11b) | FLG F 3075-3076: "6 Mute Amplifier"; "7 Soft Reset (0=Normal, 1=KeyOff all voices, and set Envelopes=0)"; F 3079: "Mute affects only the external amplifier"; Output Mixer F 3033: "if FLG.MUTE then sum = 0000h" | FLG A 846-858: 'r' "acts as if KOFF=$ff and forces all envelopes to 0; echo proccessing still continues, and any remaining echo data will continue to echo and generate samples"; 'm' "When set, no sound will be output" | agree | changed: only bit 6 mutes |
| SNES-9 (O8a) | Output Mixer F 3023-3030: the eight voice terms summed "with 16bit overflow handling (after each addition)" | A 55: "Mix all voices in order, clamping to 16 bits after each addition" | agree | changed: the main sum clamps to 16 bits after each voice |
| SNES-9 (O8b) | FIR formula F 3281: "echo_input=EchoVoices+((sum*EFB) SAR 7)", with no overflow handling given for EchoVoices or for this addition | A 63-67: EON voices "clamping to 16 bits after each addition", then the EFB term added "and clamp to 16 bits" | **not in agreement**: fullsnes is silent on the echo sum's overflow, so the inventory's "both documents" overstates it | none: the echo sum still clamps once, before the feedback is added (oracle) |
| SNES-9 (O8c) | F 3282: "echo_input=echo_input AND FFFEh ;-isolate 15bit/bit0=0"; ESA F 3214-3216: "(bit0=unused/zero)" | A 68-71: "Write to the echo buffer (15-bit stereo sample, left-aligned in 16 bits)"; "from 16- to 15-bits by dropping the low bit" | agree | changed: the echo store clears bit 0 |
| SNES-10 (O4b) | FIR formula F 3270-3279: `EchoRAM[addr] SAR 1` ("input 15bit"), each term `SAR 6`, the oldest seven "without overflow handling" into a 16-bit sum, the newest "with overflow handling": "saturate to min/max" | A 1029-1048: "the 16-bit value read must be right-shifted by one bit"; seven terms `>> 6` summed as `(int16)`; `clamp16(FIR + S(x-0) * FFC7 >> 6)`; then "FIR = FIR & ~1" | agree on the 15-bit words, the per-term shift, the seven-term 16-bit wrap and the saturating eighth add. The final `& ~1` is anomie's alone: fullsnes feeds `sum` to EVOL and EFB unmasked | changed: the agreed form. The FIR output keeps bit 0 (oracle), the documents disagreeing |
| SNES-12 (O6a) | "Gain Notes" F 2977-2980: "Even in Gain modes, the hardware does internally keep track of whether it is in Attack/Decay/Sustain phase", switching to Decay and to Sustain, "reading a garbage boundary value from VxGAIN.Bit7-5 instead of from VxADSR2.Bit7-5" | A 697: "CRITICAL NOTE: These updates happen even when ADSR mode is not selected"; A 656-657: the sustain level is "lll" "only when bit 'e' is set. If 'e' is clear, the top 3 bits of VxGAIN are used instead" | agree that the phase moves in every GAIN mode, direct included, with the sustain level from GAIN bits 7-5. The move conditions themselves differ between them (attack ends at level ≥ `$7E0` in F, at a new value > `$7FF` in A, negative values included; sustain at ≤ boundary in F, = SL in A: SNES-13) | changed: the phase moves in GAIN modes on the conditions the ADSR modes already use (new value > `$7FF`, signed; level >> 8 ≤ SL), SL = GAIN >> 5 when ADSR1 bit 7 is clear; direct GAIN moves it every sample |

No item needs a save-state field: the 828-byte block is unchanged and
`STATE_VERSION` is not touched. One reading changes meaning: the "stopped"
byte (voice offset 71) is now set only for a voice never keyed on, since no
block stops a voice. An old state holding a voice stopped by an End+Mute
block loads as stopped and stays silent, without further ENDX bits, until
its next key-on, as the oracle would have run it.

The oracle differential, generator restrictions and test results:
[below](#six-rules-differential-and-results) (filled in as the work
lands).

#### Six rules: differential and results

**TDD.** Each item first got a unit test written from the sentences above
that failed on the oracle's rule, then the change: SNES-3
`key_on_timeline`, `key_on_holds_the_attack_until_the_fifth_empty_sample`,
`key_on_writes_accumulate`; SNES-5 `end_without_loop_releases_and_keeps_decoding`,
`block_end_bits_choose_the_next_block`; SNES-8
`soft_reset_acts_per_write_and_does_not_mute`; SNES-9
`main_sum_clamps_after_each_voice`, `echo_store_clears_bit_0`; SNES-10
`fir_takes_15_bit_words_and_wraps_the_oldest_seven`; SNES-12
`gain_modes_step_on_their_rate_and_move_the_phase`,
`gain_decay_ends_on_the_gain_sustain_level`,
`gain_direct_moves_the_phase_every_sample`,
`adsr_continues_the_phase_reached_in_gain` (`src/dsp/dsp_tests.rs`,
`src/dsp/voice_tests.rs`).

Rewritten, with their assertions inverted to the documents (old name, then
the test that covers it now): main_sum_is_not_clamped_before_main_volume →
`main_sum_clamps_after_each_voice`; echo_store_keeps_bit_0 →
`echo_store_clears_bit_0`; end_without_loop_sets_endx_and_stops_the_voice →
`end_without_loop_releases_and_keeps_decoding`;
soft_reset_acts_per_write_and_mutes_while_set →
`soft_reset_acts_per_write_and_does_not_mute`;
gain_modes_step_on_their_rate_and_never_move_the_phase →
`gain_modes_step_on_their_rate_and_move_the_phase`;
adsr_continues_the_phase_kept_through_gain →
`adsr_continues_the_phase_reached_in_gain`. `key_on_timeline` and
`key_on_writes_accumulate` changed their expectations (SNES-3).
`recorded_oracle_traces_reproduce`, `state_fixtures_load_and_write_back` and
the plugin's `old_save_state_blobs_load_and_run_on` now accept exactly the
differences `rules.rs` and `RULE_CHANGED` list.

**The differential's streams** (`tests/dsp_oracle/restrict.rs`).
`dsp_fuzz_matches_oracle` now runs `restricted(seed)`: the seed's
`fuzz::stream`, run on the in-tree `SDsp`, with the save-state block read
before and after every sample. Where a rule would make the oracle's
observable output differ, the one write behind it changes and the run
restarts from a checkpoint (every 128 samples) before that write. Each
restriction acts only at its rule's trigger; a stream that never reaches one
is unchanged. The output, echo-store and FIR values are recomputed from the
block both ways, and the recomputation is asserted equal to the sample the
DSP returned.

| Restriction | Trigger (the oracle's output would differ) | Change | Changes in 100 000 streams |
|---|---|---|---|
| SNES-3 | an envelope step in key-on samples k+1 to k+4 that changes the level (ADSR attack or GAIN increase whose rate fires there, direct GAIN above 0) | the voice's bit leaves the KON writes that keyed it | 2 735 551 (about a third of all KON bits: 5 297 of 14 617 over seeds 0-199) |
| SNES-5, crossing | an End+Mute crossing whose output differs from the oracle's re-read (the sample run again from the block before it, the voice's loop address set to the ended block's own) | the header gets its loop bit, by a RAM write just before the block was read | 50 066 |
| SNES-5, ENDX | an end block crossed, after an End+Mute one and before the next key-on, while the voice's ENDX bit is clear | the ENDX write that cleared it is dropped | 108 012 |
| SNES-8 | FLG bit 7 set, bit 6 clear, output not (0, 0) | that FLG write gets bit 6 | 13 595 |
| SNES-9, main | the output with the sum unclamped differs | the latest VOLL/VOLR write of that side among the voices summed is halved | 8 276 |
| SNES-9, store | a store with bit 0 set | the EON write is zeroed if the voices' echo sum is not 0, else the EFB write | 133 038 |
| SNES-10 | an output or store that differs with the oracle's FIR | the latest write of a non-zero FIR tap is zeroed | 583 161 |
| SNES-12 | an ADSR1 write setting bit 7 while the phase differs from the one the oracle would have kept | that write keeps bit 7 clear | 378 |

SNES-3 and the echo rules are broad by nature: a direct GAIN or a fast
attack keys nearly every voice in the fuzz, and once the echo buffer holds
data almost every FIR sum rounds differently and almost every store has a
random bit 0. Measured over seeds 0-299, the restricted streams keep 63% of
the KON bits, 69% of the samples with output and 0.2% of the samples that
store a sounding EON voice in echo RAM (469 of 207 848). The echo store and
the FIR on voice data are checked by the unit tests alone; everything else is
still compared sample by sample.

**Checks that the restrictions are needed.** `restrictions_are_needed`
(ignored, oracle): for each restriction, the first seed it changes,
generated without it (the others kept), must differ from the oracle; it
fails, and the restriction should go, once a rule matches the oracle again.
In the non-ignored suite, `recorded_oracle_traces_reproduce` checks every
recorded oracle output (`probes/`, `oracle-traces/`) and fails on any
difference not listed and on any listed item that matches again:
`DOCUMENT_RULE_CHANGES` (`tests/dsp_oracle/rules.rs`) lists 142 of the 150
recorded items, each with the items that make it differ on their own
(SNES-3: 130, SNES-10: 31, SNES-9: 25, SNES-5: 18, SNES-8: 8, SNES-12: 1).
The attribution came from scratch builds with every other rule set back to
the oracle's; no item differs only through a combination, and with all six
set back the scratch build reproduced all 150 and 3 000 fuzz streams. No
recorded stream showed SNES-12 in its output, so
`probes/snes12-gain-phase.stream` was written for it (GAIN increase past
`$7FF`, then ADSR mode), with its `dsp_trace --hash` line recorded.
`state_fixtures_load_and_write_back` keeps asserting, for all 364 cuts,
that each fixture loads, is read whole and writes back unchanged, and that
the block the in-tree `SDsp` writes at each cut loads into a fresh one that
runs on identically (so the frozen layout holds the new rules losslessly);
the cuts where the written block or the run-on differ from the fixture
(172 and 265 of 364, in all 38 files) are listed exactly per file with
their items (`FIXTURE_RULE_CHANGES`). The plugin's
`old_save_state_blobs_load_and_run_on` still loads all three old blobs and
saves them back byte for byte; `plugin-voice-a` and `plugin-voice-b` must
now differ in PCM and RAM (SNES-9 and SNES-10 each alone, from their echo:
`RULE_CHANGED` in `crates/slopgb-spc700-plugin/src/lib_tests.rs`),
`plugin-ipl` must match.

`dsp_model.py` and the recorded traces stay the oracle's record; they are
not regenerated.

**Results** (before the change / after; default profile, `--offline`).

| Check | Before | After |
|---|---|---|
| `cargo test -p slopgb-snes-apu` | lib 124 passed, `dsp_oracle` 4, `spc_oracle` 2 | lib 128, `dsp_oracle` 4, `spc_oracle` 2 |
| SingleStepTests sweep | 256000/256000 | 256000/256000 |
| `ipl_matches_oracle` | ok | ok |
| `dsp_fuzz_matches_oracle` | 1 000 and 20 000 raw streams equal | 100 000 restricted streams equal; `restrictions_are_needed` ok |
| plugin, SF2, SGB coprocessor, plugin host | all green | all green (two blobs listed as above) |
| `oracle_sgb_fuzz` (`SLOPGB_SGB_FUZZ=2000`, `obs_trace.sgb`) | ok: 2000 sequences in 107 ROMs and 33 exempt ROMs, 12 786 frames | identical; no exemption added. It cannot see the S-DSP: `slopgb-core`'s tests install no coprocessor |
| gbtr census | 7204 lines (7202 pass, the two `demo` fails); 232 passed, 2 ignored | identical (`diff` of the sorted TSVs empty); `golden_fingerprint` passes |
| mooneye, `savestate_migration`, `source_size`, core lib | | 94, 11, 2, 1151 passed |
| clippy `-D warnings` (workspace, all targets), `cargo fmt --check` | | clean |
| `cargo test -p slopgb --bins` | | 793 passed, 1 failed: `recovery_save_state_restores_a_crashed_session_and_clears_on_clean_quit` (left 241), the same with this session's DSP and plugin sources swapped back for the originals: it reads this machine's settings and boot-ROM paths |
| `provenance` | | fails only on the sandbox's untracked `.claude/settings.local.json` |

Commands (`O=~/.cache/slopgb-oracle`, each with its own `CARGO_TARGET_DIR`):

```sh
cargo test --offline -p slopgb-snes-apu
SLOPGB_DSP_ORACLE=$O/dsp_trace SLOPGB_SPC_ORACLE=$O/spc_trace \
  SPC700_TESTS_DIR=~/.cache/slopgb-evidence/spc700-singlestep/v1 \
  cargo test --offline -p slopgb-snes-apu -- --ignored --nocapture
SLOPGB_DSP_FUZZ_N=100000 SLOPGB_DSP_ORACLE=$O/dsp_trace \
  cargo test --offline -p slopgb-snes-apu --test dsp_oracle -- --ignored --nocapture
cargo test --offline -p slopgb-spc700-plugin -p slopgb-sf2 -p slopgb-sgb-coprocessor -p slopgb-plugin-host
SLOPGB_REQUIRE_ROMS=1 SLOPGB_SGB_FUZZ=2000 SLOPGB_ORACLE=$O/obs_trace.sgb \
  cargo test --offline -p slopgb-core --test oracle -- --ignored --nocapture oracle_sgb_fuzz
SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=after.tsv cargo test --offline -p slopgb-core --test gbtr
diff <(sort before.tsv) <(sort after.tsv)
SLOPGB_REQUIRE_ROMS=1 cargo test --offline -p slopgb-core --test mooneye --test savestate_migration --test source_size
cargo test --offline -p slopgb-core --lib
cargo test --offline -p slopgb --bins
cargo clippy --offline --workspace --all-targets -- -D warnings && cargo fmt --all -- --check
$O/dsp_trace --hash docs/rederivation/snes-audio/probes/snes12-gain-phase.stream
```

Commands this section relies on (`D` is the scratch copy's
`target/debug/deps`):

```sh
cargo tree --offline -i slopgb-snes-apu                     # slopgb-core is a dependent
grep -n slopgb_snes_apu crates/slopgb-core/src/lib.rs        # 36, 44, 49: state, StateError, Reader/Writer only
SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=base.tsv \
  cargo test --offline -p slopgb-core --test gbtr            # 232 passed, 2 ignored
# scratch copy: panic!() first in SDsp::{read,write,sample}, Spc700::step, ipl_rom
SLOPGB_REQUIRE_ROMS=1 SLOPGB_GBTR_CENSUS=mut.tsv \
  cargo test --offline -p slopgb-core --test gbtr            # 232 passed, 2 ignored
diff <(sort base.tsv) <(sort mut.tsv)                        # empty
SLOPGB_REQUIRE_ROMS=1 cargo test --offline -p slopgb-core \
  --test mooneye --test sgb_bootrom --test savestate_migration   # 94, 1, 8 passed
for f in $D/gbtr-<hash> $D/libslopgb_snes_apu-*.rlib; do   # 0, then 5
  python3 -I -c "import sys; print(open(sys.argv[1], 'rb').read().count(b'census mutation'))" $f; done
find test-roms ~/.cache/slopgb-test-rom-src -iname '*.sfc' -o -iname '*.smc' -o -iname '*.spc'   # nothing
ls ~/.cache/slopgb-test-rom-src/SameSuite/sgb                # command_mlt_req*.asm only
python3 -I -c "
import json, collections
for op in ['78', 'eb', '7e', 'e4', 'ba', '8f', 'cb', 'c4', 'd7', 'da']:
    d = json.load(open(f'$HOME/.cache/slopgb-evidence/spc700-singlestep/v1/{op}.json'))
    print(op, collections.Counter(tuple(c[2] for c in t['cycles']) for t in d))
"                                                            # one bus pattern per opcode, 1000 each
```

## IPL clean room

The SPC700's 64-byte boot ROM (the IPL) is Sony/Nintendo firmware under no
licence. By the user's decision of 2026-12-07 it is replaced by a program
written here, in a clean room. The preparation commit removed the bytes:
`ipl_rom` in `crates/slopgb-snes-apu/src/spc700/ram.rs` is
`todo!("rederive: ipl")`, so anything that boots the SPC700 panics until the
replacement lands (the opcode, timer and `.spc` tests start from
`Spc700::blank` and still run).

**The bar.** Exactly today's behaviour as seen from outside the SPC700, for
any port-write script: every value the SNES side can read from
`$2140-$2143` at the same SPC cycle, every RAM byte written, every I/O and
S-DSP write, and the registers when control passes to uploaded code. The
oracle is `~/.cache/slopgb-oracle/spc_trace`, built from
`rederive-tools/spc-oracle`; formats, the trace set and what the bar leaves
out (writes of an unchanged value, execution outside the ROM and uploaded
stubs, ROM entries other than `$FFC0` and `$FFC9`, executes inside the ROM,
reads of the ROM's own bytes) are in [snes-audio/ipl-traces](snes-audio/ipl-traces/README.md). The
differential:

```sh
SLOPGB_SPC_ORACLE=$HOME/.cache/slopgb-oracle/spc_trace SLOPGB_SPC_FUZZ_N=100000 \
  cargo test -p slopgb-snes-apu --test spc_oracle -- --ignored
```

**Roles.** Two sessions, never one, launched as their own clean rooms (not
the plan's other snes-audio sessions).

| Role | May read and run | Writes |
|---|---|---|
| Specification | fullsnes (`~/.cache/slopgb-evidence/fullsnes.htm`): the boot protocol and its notes ("SNES APU Main CPU Communication Port": the uploader, the caution, the entries at `$FFC0` and `$FFC9`, the fall from `$FFBF`) and the IPL listing there; `spc_trace` on any script, with the traces under `snes-audio/ipl-traces/` | a behavioural specification in this file, "### IPL specification" below: the reset state, the protocol per port and per cycle (each port change and how many cycles after which CPU-side write it comes, as a function of when the write lands), the RAM effects (what is cleared, where the destination is kept and when it changes), the I/O effects, and the state at each handoff (entry from reset, `$FFC0`, `$FFC9`, the fall from `$FFBF`). Behaviour only: no instruction listing, no opcode bytes, no addresses inside the ROM other than the documented entries and the reset vector's place, and nothing copied from the listing |
| Implementation | the specification, the traces, `spc_trace` runs, the SPC700 core in the clone (its opcode table and cycle counts are the instruction reference) and the SingleStepTests vectors; **not** fullsnes: its settings deny `Read(~/.cache/slopgb-evidence/fullsnes.htm)` | the 64 bytes as `ipl_rom`'s body, with its own assembly listing as the comment, and tests: the trace set's seven scripts and the fuzz hashes reproduced, `ipl_matches_oracle` clean over 100 000 scripts |

Launch notes for the parent session. The implementation clone's settings
(`<clone>/.claude/settings.local.json` and `<clone>.settings.json`) get the
fullsnes denial added before the session starts, plus a `Read` denial for
every other clone under `~/rederive/`: any clone of another plan's
preparation branch holds `ram.rs` with the original bytes, and the kit
leaves those clones readable to every session. The specification clone is
deleted before the implementation session starts, and the specification
session keeps no excerpt of the listing in its clone. Until task 6 lands,
`ADDW`, `SUBW`, `DIV`, `DAA`, `DAS` and `BRK` panic on this branch: the
program cannot use them.

**Similarity.** Equivalent behaviour at instruction-granular cycle
equality, in 64 bytes, may force code close to the original: every polling
loop's reaction to a write landing at any cycle fixes the loop's cycle
shape, the RAM writes fix where the destination lives and when it moves,
and the documented entries fix what must start at `$FFC0` and `$FFC9`. That
is expected and is not by itself a finding. The audit (README, Clean-room
procedure) compares the new bytes with the original byte by byte and
instruction by instruction, and reports each stretch that matches together
with the constraint of the bar that forced it, or "not forced" where the
specification allowed another encoding with the same behaviour.

### IPL specification

Written 2026-12-07 by the specification role, in a clean room on
`rederive-prep/snes-audio`. Read: fullsnes "SNES APU Main CPU
Communication Port" (the uploader, its caution, the boot listing and the
notes on `$FFC0`, `$FFC9` and the fall from `$FFBF`), "SNES APU SPC700 I/O
Ports" and "APU RAM"; `spc_trace` runs. Behaviour only: every cycle figure
below is a measurement, made with the scripts in
[snes-audio/ipl-spec](snes-audio/ipl-spec/) (each script's header says what
it varies and which lines to read). Script names such as `rk2404` are the
`script` names inside those files.

#### Reading the timing

A *cycle* is an SPC700 clock as `spc_trace` counts it, 0 at power-on. A
*step* is what one `Spc700::step` runs: one instruction of the core, with
the core's cycle count. The oracle applies a CPU-side port write before the
first step that starts at or after the write's cycle, so a step that
*samples* a port sees exactly the writes landed at or before the step's
start. Every trace line carries the cycle at which the step that caused it
ends.

The step boundaries themselves are part of the bar. A port write's `io` line
is printed at the end of the step that starts where the write landed, so
every boundary inside a wait shows in a trace; and a sample shows as the
boundary after which a write is no longer seen. The tables below therefore
give every step: its start as an offset from the phase's anchor, its length,
and what it samples or changes. A row with no effect still fixes two
boundaries. Which instruction meets a row is the implementation's choice,
within the register constraints of
[Registers during a transfer](#registers-during-a-transfer) and
[Handoff](#handoff).

Where one row samples two ports, both are taken at that step's start (no
boundary between them); where one row writes two RAM bytes, both lines carry
the same cycle.

**Accesses.** The program reads only the four input latches (`$F4-$F7`, the
values the CPU side wrote to ports 0-3) and RAM `$0000-$0001`. It writes only
output latches 0 and 1 (`$F4`, `$F5`), RAM `$0001-$00EF` (the zero-fill), RAM
`$0000-$0001` (the address word, the page step) and each data byte's
destination. It reads no other I/O register (a read of `$FD-$FF` clears a
timer counter, one of `$F3` reads the S-DSP), never writes `$F1`, `$F2`,
`$F3`, `$F6` or `$F7` itself, never uses the stack (a push is a visible RAM
write in page 1), and leaves the PSW bits V, H, I, B and P as it found them.

What the CPU side reads, per port (output latches are `$00` at power-on):

| Port | Shows |
|---|---|
| 0 | `$AA` from each `$FFC9` entry (F+5); then each command's acknowledgement (T+19) and each data byte's index (C+12) |
| 1 | `$BB` from each `$FFC9` entry (F+10) |
| 2, 3 | never written by the program |
| any | a data byte stored to `$00F4-$00F7` ([Data destination](#data-destination)) |

#### Reset and the restart entry

Reset reads the vector at `$FFFE-$FFFF` (little-endian) and must start the
same behaviour as an entry at `$FFC0`; a vector pointing at `$FFC0` does
that. Entering `$FFC0` by a jump from uploaded code, by an execute command,
or by running on from `$FFBF` (ROM mapped) behaves identically. The program
and its vector share the 64 bytes, so the code has `$FFC0-$FFFD`: 62 bytes,
with the `$FFC9` behaviour starting at `$FFC9`.

The core's reset state is A = X = Y = SP = 0, PSW = 0 (`Spc700::reset`); the
program needs none of it. Anchor t0: the cycle at which the step that reached
`$FFC0` ends (0 at reset).

| Start | Length | Samples / effect |
|---|---|---|
| t0, t0+2, t0+4 | 2 each | SP ← `$EF` by the end of the third |
| t0+6+10i, i = 0..238 | 4 | RAM `$00EF`−i ← `$00` (`ram` line at t0+10+10i) |
| t0+10+10i | 2 | |
| t0+12+10i | 4 for i < 238, 2 for i = 238 | |
| t0+2394 | | the `$FFC9` behaviour starts: F = t0+2394 |

So 239 bytes, `$00EF` down to `$0001`, one every 10 cycles, the last at
t0+2390; `$0000`, `$00F0-$00FF` and the rest of RAM are not touched. A byte
already zero gives no line (the hand trace `zero-fill`, random RAM).
Measured: `reset-steps.script` (boundaries 0, 2, 4, 6, 10, 12, 16, 20, …,
2386, 2390, 2392, 2394, 2399, 2404, then 2409, 2413, … alternating 5 and 4);
`entries.script` `en-ffc0` (the jump ends at 3157, last zero-fill write at
5547, `$AA` at 5556) and `en-fall` (`$FFBF` ends at 2980, last write 5370).

#### The ready announcement and the wait for `$CC`

Anchor F: the cycle at which the step that reached `$FFC9` ends (the
zero-fill's last step, an execute command's, or uploaded code's jump).
Nothing is required of the registers; SP is kept.

| Start | Length | Samples / effect |
|---|---|---|
| F | 5 | port 0 ← `$AA` (line at F+5) |
| F+5 | 5 | port 1 ← `$BB` (F+10; no line when it already shows `$BB`) |
| R = F+10+9k | 5 | samples port 0 |
| R+5 | 4 | value ≠ `$CC`: next sample at R+9 |
| R+5 | 2 | value = `$CC` |
| R+7 | 4 | a command begins at T = R+11 |

Only `$CC` starts a command here; every other value, any number of times, is
ignored (`ready-kick.script` `rk-wrong`: `$CD`, `$CB`, `$00`, then `$CC`).
From reset: `$AA` at 2399, `$BB` at 2404, samples at 2404 + 9k. A `$CC`
landing in (2404 + 9(k−1), 2404 + 9k] gives RAM `$0000-$0001` at 2425 + 9k
and the acknowledgement at 2434 + 9k (`rk2395`-`rk2440`). A `$CC` written
before the ready signal, even during the zero-fill, is taken by the first
sample, after the announcement (`rk-early`).

#### A command

Anchor T.

| Start | Length | Samples / effect |
|---|---|---|
| T | 5 | samples port 2 (address low) and port 3 (address high) |
| T+5 | 5 | RAM `$0000` ← address low, `$0001` ← address high (lines at T+10) |
| T+10 | 5 | samples port 0 (v) and port 1 (the command byte m) |
| T+15 | 4 | port 0 ← v: the acknowledgement (T+19) |
| T+19 | 2 | |
| T+21 | 2 | |
| T+23 | 4 | m ≠ 0, a transfer: wait for index 0, first sample at Z = T+27 |
| T+23 | 2 | m = 0, execute |
| T+25 | 6 | control passes to the address held in RAM `$0000-$0001`: its first step starts at T+31 |

The acknowledgement is port 0 as sampled at T+10, not the value that started
the command (`command.script` `cp0-*`: `$55` written up to 2425, with
T = 2415, is acknowledged instead of `$CC`). The address is ports 2-3 at T
(`cp2-*`: a write up to 2415 counts), the command byte port 1 at T+10
(`cp1-*`: up to 2425; an execute of `$FFC9` shows as `$AA` at 2451). Step
boundaries: `cbt-*` (transfer: 2420, 2425, 2430, 2434, 2436, 2438, 2442,
then 2445, 2449, … alternating 3 and 4) and `cbx-*` (execute: 2434, 2436,
2438, 2440, 2446, 2451, 2456). The fuzzer writes ports 1-3 in any order and
spread over up to 60 cycles: each counts as it is at its sample.

From the ready sample that sees `$CC`: RAM `$0000-$0001` at +21, the
acknowledgement at +30, the first index-0 sample at +38, an execute target's
first step at +42.

#### Waiting for index 0

| Start | Length | Samples / effect |
|---|---|---|
| Z = T+27+7k | 3 | samples port 0 |
| Z+3 | 4 | ≠ 0: next sample at Z+7 |
| Z+3 | 2 | = 0: compare with expected index y = 0 at C = Z+5 |

Every non-zero value is ignored, `$CC` and kicks included (`zero-wait.script`
`zw-junk`), so a transfer command is followed by at least its index-0 byte
before anything else is recognised. Index 0 landing at or before 2442 gives
the acknowledgement at 2459 and the store at 2466; each later window of 7
cycles adds 7 (`zw2426`-`zw2470`).

#### The transfer loop

The program holds the expected index y (0-255) and compares port 0 with it.
Anchor C:

| Start | Length | Samples / effect |
|---|---|---|
| C | 3 | samples port 0: p |

Then, by p.

**p = y, a data byte:**

| Start | Length | Samples / effect |
|---|---|---|
| C+3 | 2 | |
| C+5 | 3 | samples port 1: the data byte d |
| C+8 | 4 | port 0 ← y: the acknowledgement (C+12) |
| C+12 | 7 | stores d at (the RAM word `$0000-$0001` + y) mod `$10000` (C+19) |
| C+19 | 2 | y ← y+1 mod 256 |
| C+21 | 4 | y ≠ 0: compare at C+25 |
| C+21 | 2 | y = 0, the page's 256th byte |
| C+23 | 4 | RAM `$0001` ← `$0001`+1 mod 256 (C+27) |
| C+27 | 4 | new `$0001` < `$80`: compare at C+31 |
| C+27 | 2 | new `$0001` ≥ `$80`: second sample at S = C+29 |

**p behind**, (y − p) mod 256 in 1..127: steps of 4 and 4, compare again at
C+11.

**p ahead**, (p − y) mod 256 in 1..128: steps of 4 and 2, second sample at
S = C+9.

**Second sample**, anchor S:

| Start | Length | Samples / effect |
|---|---|---|
| S | 3 | samples port 0: q |
| S+3 | 4 | q = y or behind: compare at S+7 |
| S+3 | 2 | q ahead: a command begins at T = S+5 |

A command from the transfer loop is the [command](#a-command) above,
unchanged: ports 2-3 at T, ports 0-1 at T+10.

Measured. Classification, `kick.script` `kv*` (after 5 bytes, y = 5): `$05`
is stored as byte 5; `$06`, `$07`, `$40`, `$84`, `$85` start a command;
`$86`, `$87`, `$C0`, `$FF`, `$00`, `$04` are ignored. Data bytes,
`byte-loop.script`: index 1 landing at or before the compare at 2472 gives
the acknowledgement at 2484 and the store at 2491, each later window of 11
adds 11 (`bl*`); port 1 written up to 2477 (C+5) is the byte stored, after it
the old value is (`bd*`); boundaries `bb*` (2447, 2450, 2452, 2455, 2459,
2466, 2468, 2472, then 2475, 2479, 2483, …). Kicks, `kt*`: `$07` seen by
the compare at 2890 gives RAM `$0000-$0001` at 2914 (C+24) and the
acknowledgement at 2923 (C+33); `kr*`: `$07` seen at 2890, then `$04`
written by 2899 (the second sample) cancels the command, written later it
does not. Page crossing, `page-cross.script`: byte 255 seen at 17863, its
acknowledgement at 17875, store at 17882, `$0001` at 17890; then the compare
at 17894 when the page becomes `$13` or `$00` (`pc13`, `pc00`), or the second
sample at 17892 and the compare at 17899 when it becomes `$80` (`pc80`,
`pcf0`); a kick in place of the next index 0 makes a command at T = 17935
(`pk80`) or 17941 (`pk13`).

Latencies, from the compare sample that sees the value: a data byte's
acknowledgement +12, its store +19, the next sample +25 (+31 or +36 after a
page); a kick's RAM `$0000-$0001` +24, acknowledgement +33, an execute
target's first step +45. A write landing just after a sample waits for the
next one: up to 11 more cycles in the transfer loop, 7 in the index-0 wait,
9 in the ready wait.

#### Data destination

The address word lives only in RAM: `$0000` (low) and `$0001` (high),
written by each command. Each store reads the word as RAM holds it at the
store step and adds y; the page step increments RAM `$0001` in place. A
block whose bytes land on `$0000` or `$0001` therefore moves its own
destination at once: `stores.script` `st-ptr` (byte 0 to `$0000` makes the
word `$0012`, so bytes 1-3 go to `$0013-$0015`) and `st-wrap` (from `$FFFE`:
`$FFFE`, `$FFFF`, then `$0000` ← `$00` makes the word `$FF00`, and bytes 3-5
go to `$FF03-$FF05`). The sum wraps at `$10000`.

A store is an ordinary SPC700 write. `$00F0-$00FF` reach the I/O registers
(`st-io`: TEST, CONTROL, `$F2`, then `$F3` gives one `dsp` line; `$F4-$F7`
change the output ports, so a store to `$F5` replaces `$BB` until the next
`$FFC9` entry; `$F8-$FC`; `$FD-$FF` change nothing). CONTROL bits 4-5 clear
the input latches mid-block (`st-clear`: port 0 then reads `$00`, behind, and
the program waits); CONTROL bit 7 clear unmaps the ROM, which the fuzzer
stops at. `$FFC0-$FFFF` reach the RAM under the ROM, which keeps running
(`st-rom`).

#### Registers during a transfer

A store to `$00F7` changes port 3, and the trace prints the registers then
(`st-io`: `entry 3003 77 01 07 ef 01`; 117 of the 2570 `entry` lines of
fuzz seeds 20-2019 are of this kind). At the end of every store step:
A = the data byte d, X = the block's command byte m, Y = the byte's index y,
SP unchanged, PSW N and Z from d, C = 1, the other bits as found.

#### Handoff

At the target's first step (T+31): A = X = Y = 0; SP = `$EF` if this boot
session began at reset, `$FFC0` or the fall from `$FFBF`, else the value it
had when `$FFC9` was entered; PSW N = 0, Z = 1, C = 1 when the command came
from the ready wait, else C = 1 exactly when y ≥ q unsigned (y the expected
index, q the second sample's value); V, H, I, B and P as found (0 in every
bar case: nothing the fuzzer or the hand scripts run changes them).

`handoff.script`: `ho-after-block` (5-byte stub, kick `$07`:
`entry 2918 00 00 00 ef 02`); `ho-first` (an execute as the first command
after uploaded code re-entered `$FFC9` with SP = `$55`:
`entry 4754 00 00 00 55 03`); `ho-254` (254 bytes, the documented kick
`$01`, y = 254 ≥ 1: PSW `$03`); `ht*` (the execute kick `$07` seen at 2890
or 2901: target's first step at 2935 or 2946). The stubs start with a 5-cycle
step that writes port 3, so their `entry` lines come at T+36. `entries.script`
`en-ffc9`: SP `$55` kept into the next session.

An execute of `$FFC9`, the documented dummy entry, is the
[announcement](#the-ready-announcement-and-the-wait-for-cc) with F = T+31
(`$AA` at T+36; `en-x-ffc9`), entered with the handoff registers above;
only SP outlives the next command. The next command again needs `$CC`. If port 0
still holds `$CC` (the execute was itself started with `$CC`), the first
sample takes a command at once from whatever ports 1-3 hold: `en-stale`
repeats the execute of `$FFC9` every 52 cycles until the CPU side changes
port 1. An execute of `$FFC0` is the restart with t0 = T+31 (`en-x-ffc0`).

#### Bad sequences

Every case the fuzzer (`tests/spc_oracle/fuzz.rs`) and the hand scripts
produce follows from the rules above:

| Case | Behaviour | Script |
|---|---|---|
| start command before the ready signal | taken by the first ready sample, after `$AA`/`$BB` | `rk-early` |
| wrong first kick | ignored | `rk-wrong`, hand `bad-sequences` |
| junk on port 0 after a transfer command | ignored until `$00` | `zw-junk` |
| index sent before its data byte | the data is port 1 at C+5: a later write is missed and the old port 1 stored | `bd*` |
| repeated index, any value 1-127 behind | ignored | `kv04`, `kv00`, `kvc0`, `kv86` |
| skipped index, junk 1-128 ahead, unacknowledged bytes that leave port 0 ahead | a command: address = ports 2-3 as they stand (often the block's own), command byte = port 1 (the pending data byte) | `kv06`, `kv40`, `kv85` |
| kick equal to the next index | stored as one more data byte | `kv05`, hand `bad-sequences` |
| zero kick | ahead when y ≥ 128 (a command), equal when y = 0 (data), else behind (ignored) | `kv00`, hand `bad-sequences` |
| kick 129-254 ahead | behind, ignored | `kv86`, `kv87` |
| ahead value replaced before the second sample | the second sample's value decides | `kr*` |
| block over `$0000-$0001`, `$00F0-$00FF`, `$FFC0-$FFFF`, or wrapping `$FFFF` | [Data destination](#data-destination) | `stores.script` |
| execute `$FFC9` between blocks; execute `$FFC0`; stub jumps to either; fall from `$FFBF` | [Handoff](#handoff), [Reset](#reset-and-the-restart-entry) | `entries.script`, hand `reenter`, `dummy-entry` |

#### Outside the bar

- Entering the program with P = 1, with the ROM unmapped, or anywhere but
  `$FFC0`, `$FFC9` and the fall from `$FFBF`; uploaded code reading the ROM's
  bytes. The fuzzer excludes these ([ipl-traces](snes-audio/ipl-traces/README.md)).
- **An execute address in `$FFC1-$FFFF` other than `$FFC9`.** When the CPU
  side leaves `$CC` in port 0 and then rewrites ports 1-3 for its next
  command, the ready wait takes a command at
  once from a mix of old and new values (the `en-stale` mechanism), and the
  mix can be an execute inside the ROM. The ROM then runs from the middle of
  itself, which depends on the original's layout: no replacement can match
  it. It is most likely after an execute of `$FFC0`, which leaves `$CC` in
  port 0, `$FF` in port 3 and `$00` in port 1, so the first new port-2 write
  after the restart becomes an execute of `$FFxx`. Four of 5000 fuzz seeds,
  each with the RAM `$0000-$0001` write that holds the address: 1182
  (56601), 1761 (4890), 6020 (5258), 7575 (4871). 1182 and 1761 lie in the
  default `ipl_matches_oracle` range (seeds 0-1999). The fuzzer now ends
  these scripts at the handoff (`Driver::allowed`, `629ef618` on
  `rederive-tools/spc-oracle`, the oracle binary's source): the next step's
  PC is in `$FFC1-$FFFF`, is not `$FFC9`, equals the word in RAM
  `$0000-$0001`, the previous step was the ROM's, and A = X = Y = 0
  ([Handoff](#handoff)). The register term keeps out transfers whose word
  names a ROM address: a block wrapping from `$FFFF` to `$0000` writes over
  the word's low byte, and mixed ports can name one directly. With it, of
  seeds 0-1999 and 5000-7999 only the four above change, each script a
  prefix of its old one that ends at the handoff
  (`fuzz_ends_at_an_execute_inside_the_rom`).

#### Evidence

| Behaviour | Evidence | Status |
|---|---|---|
| `$AA`/`$BB` ready signal, `$CC` start, index echo, non-zero command = transfer and zero = execute, the kick rule ("bigger than last index+1, non-zero"), entries `$FFC0` and `$FFC9`, the fall from `$FFBF`, the last acknowledgement's short life | fullsnes "SNES APU Main CPU Communication Port" | documented |
| Kick classification bounds (1-128 ahead), the second sample, the acknowledgement being port 0 resampled | `kick.script`, `command.script` | oracle only |
| Zero-fill extent | fullsnes "APU RAM" (after reset `[0000h..0001h]` = entry point, `[0002h..00EFh]` = 0) | documented; the order, `$0001` cleared before being overwritten, and `$0000` kept are oracle only |
| Handoff A = X = Y = 0, SP `$EF`, PSW `$02` | fullsnes boot listing's note on the handoff state | documented for the common path; the C = 1 cases and SP kept through `$FFC9` are oracle only |
| Registers at a store | `st-io`, fuzz seeds | oracle only |
| Every cycle figure | the core's per-opcode cycle table at instruction granularity | oracle only; hardware would need a CPU-side program timing the acknowledgements against a known SPC700 clock, or a capture of the port bus |

No test ROM exercises the IPL, so no constant has bracketing rows.

#### Checks

An executable form of this section (the tables as a step-by-step Python
program, plus the fuzzer stubs' instructions and the I/O effects of a store)
reproduces `spc_trace` line for line on the seven hand scripts, the 20 fuzz
seeds of `ipl-traces`, the 636 scripts of `ipl-spec`, and fuzz seeds
20-2019 and 5000-7999 except the four layout-dependent seeds above (4996 of
5000). It ran in the session's temporary directory and is not in the tree.

Commands this section relies on:

```sh
O=~/.cache/slopgb-oracle/spc_trace
$O docs/rederivation/snes-audio/ipl-spec/<name>.script        # every figure above
$O docs/rederivation/snes-audio/ipl-traces/scripts/<name>.script
$O --fuzz 20 2000 > fuzz20.script; $O fuzz20.script           # seeds 1182, 1761
$O --fuzz 5000 3000 > fuzz5000.script; $O fuzz5000.script     # seeds 6020, 7575
```

### IPL clean-room record

Specification (624137b9) and implementation (6e977d09) ran as separate sandboxed sessions. The specification session read fullsnes and ran `spc_trace`. The implementation session, in a depth-1 clone of 25eea5d3, had fullsnes, the main checkout, other plans' clones and git history denied. Its base held no copy of the original bytes. It did hold one description of them: the trace README's mutation note names the original's pointer-high increment and its `$01` operand. The session read that note. Two other sources stayed readable without being opened, as its transcript shows: other sessions' transcripts (two of which hold the fullsnes listing) and the oracle binary, which holds the bytes. The program first appears in the session's own edit, written from the step tables and the core's cycle table before any oracle run. The audit (2026-12-07) compared the new bytes with the original and with the fullsnes listing, position by position and instruction by instruction. They are identical in all 64 bytes. Against the core's cycle table, the specification forces 58 of them: every step's length and sampling instant, the registers at a store and at the handoff, the address word kept only in RAM `$0000-$0001`, and the fall-through layout that fills `$FFC0-$FFFD` exactly. Six bytes are free: the order and encoding of the three reset steps (`$FFC0-$FFC4`, six variants) and the opcode of the ready wait's 4-cycle jump (`$FFD4`, four variants). The session chose the plainest variant each time, the same as the original's. Reads of the ROM's own bytes and executes inside it, which the bar leaves out, are therefore unchanged. Verdict PASS-WITH-CHANGES, the changes being this record, the "no free byte" sentence in `ipl_rom`'s comment, and the licence notes, which must say that the clean-room program equals the original firmware byte for byte. The user decided (2026-12-07) to ship the program as written.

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
    <test>the SingleStepTests sweep, plus named vector subsets as non-ignored unit tests for ADDW, SUBW, DIV, DAA, DAS, BRK; DIV equal to the specification's nine-step divider on all 65 536 × 256 inputs</test>
    <done>256000/256000; no emulator name under src/spc700</done>
  </task>
  <task id="7" model="sonnet" deps="5,6" status="done">
    <do>delete the ported files and the feature; regenerate hand-computed DSP test values from the documents; make the wasm round-trip tests fail on a build error</do>
    <test>all four crates' tests; the provenance check finds no emulator name in slopgb-snes-apu or slopgb-sf2</test>
    <done>green</done>
  </task>
  <task id="8" model="opus" deps="none">
    <do>IPL clean room: a specification session writes the boot program's behaviour from fullsnes's protocol and spc_trace runs; an implementation session, denied fullsnes, writes the 64 bytes from it; an audit compares them with the original</do>
    <test>ipl_matches_oracle over 100 000 scripts; the seven hand traces and the 20 fuzz hashes of snes-audio/ipl-traces reproduced by spc_trace built from the new tree; the plugin and coprocessor IPL tests green</test>
    <done>no Sony/Nintendo byte left in the tree; audit report with every matching stretch and the constraint that forced it</done>
  </task>
</plan>
```

8 steps: 6 opus, 2 sonnet; no fable. Critical path 2 → 3/4 → 5 → 7; task 8 is independent.

## Risks and size

- Without a hardware vector set, sample-exact equality with a Blargg port is
  equality with Blargg's reading of the hardware. The plan reproduces it
  from documents and says which orderings only the oracle fixed.
- Size: **M**. About 500 ported lines; the Gaussian table is data.
