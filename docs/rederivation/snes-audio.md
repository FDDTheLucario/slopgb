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
| Gaussian interpolation and its 512-entry table | crates/slopgb-snes-apu/src/dsp/gaussian.rs:14-72 | "verbatim port" of `gauss[512]` + SPC_DSP::interpolate; the table is the DSP's mask-ROM data | port + data |
| Envelope rate/offset tables and the ADSR/GAIN step arithmetic | `crates/slopgb-snes-apu/src/dsp/envelope.rs:13-41, 116-186` | Blargg `counter_rates` / `counter_offsets` | data + port |
| Key-on re-arm, pitch counter, loop/end flags | crates/slopgb-snes-apu/src/dsp/voice.rs:13-15; `dsp/mod.rs:24-25, 134-140` | Blargg (`new_kon`) with fullsnes | derived |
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
      been keyed on, is past its wait and has not stopped adds step to its
      position. The interpolator's four taps are the decoded samples
      d[j−4] … d[j−1], j = position >> 12 (counted from the key-on, d[<0]
      = 0). When d[j−1] lies past the decoded samples, the block just played
      ends here: header flags 3 (end, loop): read the block at the loop
      address; 1 (end, no loop): read the same block again (oracle); 0 or 2:
      read the next block (+9). A block read takes the header and all eight
      data bytes from RAM in this sample and decodes 16 samples (BRR decode,
      below).
   3. *Key-off*: KOFF bit x set (as it is now; oracle: every sample) → phase
      release.
   4. *Source*. Never keyed on, or waiting: 0. NON bit x: the noise value
      as a 15-bit signed number, doubled to 16 bits. Otherwise the Gaussian
      interpolation (below).
   5. *Envelope* (below).
   6. *Output*: out = (source · level) >> 11 (16-bit; OUTX = out >> 8).
      Left = (out · VOLL) >> 7, right = (out · VOLR) >> 7, added to the main
      sums and, with EON bit x, to the echo sums. Oracle: no clamping in
      these sums.
   7. *End flags* of a block that ended in 5.2 with the end bit: ENDX bit x
      = 1 (after the output, so the output of this sample is still heard);
      without the loop bit also release, level 0, and the voice stops
      (oracle: no further block reads, no further ENDX until key-on).
   8. *Wait* decremented. ENVX = level >> 4.
6. **Echo** [fullsnes "Echo Registers"; anomie $6D-$7D, $xF]. Address A =
   (ESA·`$100` + offset) mod `$10000`, ESA as written (oracle: no delay).
   Read the left word at A and the right word at A + 2 (little-endian, each
   byte address wrapping), 16 bits each, into an 8-entry history per side.
   FIR = clamp16((Σ h[k] · C_k) >> 7), C0 on the oldest, C7 on the newest
   (oracle: one 8-term sum, no wrap, no bit masking).
7. **Main output**: clamp16(((main · MVOL) >> 7) + ((FIR · EVOL) >> 7)) per
   side.
8. **Echo write**, unless FLG bit 5: clamp16(clamp16(echo sum) +
   ((FIR · EFB) >> 7)) to A (left) and A + 2 (right), all 16 bits (oracle:
   bit 0 kept, and the EON sum clamped once). The voices' RAM reads of this
   sample come before these writes.
9. **Offset**: if offset = 0, length = (EDL & `$F`) · `$800` bytes (0 → 4
   bytes: offset stays 0). offset += 4; offset ≥ length → 0.
10. **Mute**: FLG & `$C0` ≠ 0 → output (0, 0) (oracle: bit 7 mutes as
    bit 6 does).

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

When the rate fires, level = the new value clamped to 0..`$7FF`; then, only
with ADSR1 bit 7 set (oracle: GAIN modes never move the phase), decay →
sustain if level >> 8 ≤ SL (oracle: ≤; anomie says =, fullsnes level ≤
(SL+1)·`$100`), attack → decay if the new value exceeded `$7FF`. The phase
is kept when ADSR1 bit 7 changes. The bent increase decides on the level
(anomie's "pre-clamp" value gives the same result; fullsnes' "clipped"
value does not, and the oracle rejects it).

**Key-on timeline** (oracle, settled by O2/O3), for a KON written before
sample k: sample k unchanged; k+1 key-on (step 4) and the first envelope
step; k+1 … k+5 source 0; k+6 the first source sample, with position =
step (so at pitch `$1000` the taps are 0, 0, 0, d0 and the output is still
0); k+7 the first audible sample at pitch `$1000`. The documents give
5 empty samples and a frozen envelope until the 5th (anomie "BRR
DECODING"); the oracle runs the envelope from k+1.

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
the vector lists and the cycle count. fullsnes gives the flag sets and the
in-range DIV, H for ADDW/SUBW ("carry from bit11 to bit12"), BRK's vector
and flags ("Push $+1,PSW,PC=[FFDE] ...1.0..") and the reset ("PC=[FFFEh]
..00.0.."); the vectors pin the rest:

- ADDW: YA + word(dp), no carry in; C out of bit 15, H out of bit 11, V
  signed overflow, N Z on 16 bits.
- SUBW: YA − word(dp), no borrow in; C = no borrow, H = (YA & `$FFF`) ≥
  (word & `$FFF`), V signed overflow, N Z on 16 bits. CMPW: the same flags N
  Z C only, no store.
- DIV YA,X (12 cycles): H = (Y & `$F`) ≥ (X & `$F`), V = Y ≥ X. If Y < 2X:
  A = YA / X, Y = YA mod X (A keeps the low 8 bits of the 9-bit quotient).
  Otherwise A = 255 − (YA − 512X) / (256 − X), Y = X + (YA − 512X) mod
  (256 − X). N Z from A. fullsnes gives only the in-range rule; the rest is
  fitted to the 509 vectors with Y ≥ X: 275 with X ≤ Y < 2X (the 9-bit
  quotient), 234 with Y ≥ 2X (5 of them X = 0).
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
| Sustain boundary | level >> 8 ≤ SL, on a fired step, ADSR only | none exactly | oracle (o6) |
| Envelope multiply | (source · level) >> 11, 16-bit; OUTX = out >> 8; ENVX = level >> 4 | fullsnes ("upper 8bit"), anomie | documented scale; oracle-confirmed (126/126 chain probes) |
| Voice, main, echo-return, feedback volumes | (x · vol) >> 7, signed, floor | anomie, fullsnes ("sample·vol/128") | documented; oracle-confirmed |
| Voice sums | unclamped main; echo sum clamped once | none | oracle (o8) |
| FIR | clamp16((Σ word·C) >> 7) on 16-bit words, C0 oldest | fullsnes/anomie give tap order; the sum form is the oracle's | oracle (o4) |
| Echo buffer | EDL·`$800` bytes (EDL 0: 4), latched at offset 0; 4-byte L/R entries; 16-bit wrap | fullsnes, anomie | documented; oracle-confirmed |
| Echo store | 16 bits, bit 0 kept | none (fullsnes: & `$FFFE`) | oracle (o8) |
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
| Phase transitions (attack end, sustain boundary, GAIN) | o6-envelope | oracle only (differs from both documents) |
| KON/KOFF: poll, latency, accumulation, envelope after key-on | o2-key-on, o1-latency | oracle only (differs from both documents) |
| Register write latency | o1-latency; fuzz | oracle (whole-sample granularity) |
| End flags, ENDX, End+Mute stop, loop address at key-on | o10-end | oracle only for the stop, the re-decode and the loop latch |
| FLG bit 7 per write, mute while set | o11-flg7 | oracle; fullsnes' change-flag note fits, anomie's level does not |
| Mixing: wide main sum, echo sum clamp, FIR, echo store | o4-sums, o8-mix, echo, echo-fir | oracle only (documents clamp per add, wrap, mask) |
| Pitch modulation | fullsnes; anomie; o7-pmon, pmon | documented formula, clamp oracle |
| Noise generator | fullsnes; anomie; noise trace; o9 noise-seed | documented, oracle-confirmed |
| Power-on state | o9-power-on | oracle (hardware: registers are garbage per fullsnes and anomie) |
| Whole DSP | 13 hand streams + 20 recorded seeds + 116 probe streams + fuzz seeds 0-22 999 (`dsp_trace --fuzz`): `dsp_model.py` equals the oracle on every one (samples, ENVX, OUTX, ENDX, final RAM) | the specification reproduces the oracle |
| SPC700 ADDW, SUBW, CMPW, DIV, DAA, DAS, BRK | SingleStepTests 7a, 9a, 5a, 9e, df, be, 0f: 1000/1000 each | pinned by vectors |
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
| O2 | KON/KOFF poll, wait, read-back | o2-key-on | every sample; KON one sample late, writes OR; wait 5, envelope runs from k+1; read-back unobservable | 2-sample poll; last write wins; envelope frozen 5 samples |
| O3 | block read instant, taps, KON buffer | o3-brr-timing | whole block read when its first sample becomes the newest tap (block 0 at k+1); taps before the integer position; buffer and history zero at key-on; header from the read | 4-sample groups, 2 bytes each; history from the ring's end |
| O4 | interpolation and FIR overflow | o4-sums | fullsnes' interpolation; FIR one sum, clamp, no mask | FIR: first 7 wrap, last clamps; & ~1 |
| O5 | rate phases, counter | o5-rates | anomie's offsets on a counter that starts at 0 and steps before use | anomie (same) |
| O6 | phase transitions, bent | o6-envelope | ADSR only; sustain at level >> 8 ≤ SL; bent on the level | anomie: GAIN moves the phase, == SL; fullsnes: ≤ (SL+1)·`$100`, clipped bent value |
| O7 | pitch modulation | o7-pmon | same-sample out(x−1), step clamped to `$3FFF` | anomie: index clamp `$7FFF`; fullsnes: "cropped somewhere" |
| O8 | mix saturation | o8-mix | main sum unclamped; echo sum clamped once; echo store keeps bit 0 | clamp after each addition; store & `$FFFE` |
| O9 | power-on | o9-power-on | registers 0, FLG `$E0`, ENDX 0, noise `$4000`, counter 0, echo offset 0; unkeyed voices silent | garbage registers; ENDX 0 or `$FF` |
| O10 | end without loop, ENDX, loop address | o10-end | ENDX after the output of the crossing sample; End+Mute re-decodes the ended block for that sample, then stops the voice; loop word read at key-on | jump to the loop address and keep decoding; loop word read at loop time |
| O11 | FLG bit 7 | o11-flg7 | acts per write (before that sample's key-ons); mutes the output while set | level, held; mute is bit 6 only |

### Families

| Family | Rows | The specification predicts |
|---|---|---|
| SingleStepTests SPC700 (the plan's sweep) | 256 files × 1000 = 256 000 | the 7 000 rows of the corner files, checked here by script (not by the emulator); the other 249 000 are outside this plan's corners |
| DSP differential (`dsp_oracle` test, `SLOPGB_DSP_FUZZ_N`) | any number of seeds | every seed, as `dsp_model.py` does on seeds 0-22 999 |
| Hand streams and probes | 13 + 116 streams, 20 recorded seeds | all, by hash |
| SF2 vs DSP decoder | none yet | all, by construction |
| gbtr, mooneye (the README gate) | 7199 + 559 | untouched: no row drives these crates |

### Open

- No task in the plan is marked "fable recommended"; none was skipped.
- Not observable by `dsp_trace`, so specified only by the boundary's
  contract: `SDsp::read` between a write and the next sample (ENVX/OUTX
  after a CPU write, KON read-back), and `SDsp::regs` for ENVX, OUTX, ENDX
  and KON. A trace that reads registers between writes would settle them.
- Save-state layout: `SDsp::write_state` / `SDsp::read_state` carry the
  state above; the field order is the implementation's (the preparation
  branch removed the old order), and the coprocessor tail stays unversioned
  as the Migration section says.
- Hardware truth where the oracle and the documents disagree (O1-O4,
  O6-O11; O5 agrees with anomie): no hardware capture exists in this tree.
  Until one does, the oracle is the bar and these stay "oracle only".
- SPC700 reset: A, X, Y, SP and N V H Z C at reset are undocumented and
  unobserved by an IPL-booted program.
- DIV's overflow rule is fitted to the vectors, not derived from a
  documented divider; a mechanism that reproduces all 65 536 × 256 inputs
  would replace the closed form.

Commands this section relies on (run from the repository root unless
noted; `O=~/.cache/slopgb-oracle/dsp_trace`, `S=docs/rederivation/snes-audio`):

```sh
sha256sum ~/.cache/slopgb-oracle/dsp_trace ~/.cache/slopgb-evidence/fullsnes.htm \
  ~/.cache/slopgb-evidence/anomie-apudsp-jwdonal.txt       # the identities above
python3 -I $S/spc700_corners_check.py                       # 7 lines, each 1000/1000
for f in $S/probes/*.stream; do                             # 116 streams, no diff
  python3 -I $S/dsp_model.py $f | diff - ${f%.stream}.oracle-hash; done
for f in $S/oracle-traces/streams/*.stream $S/oracle-traces/fuzz/*.stream; do
  $O --hash $f | diff - <(python3 -I $S/dsp_model.py $f); done   # 33 streams, no diff
python3 -I $S/dsp_model.py --fuzz $O 0 22999               # "23000 equal, 0 differ"
$O --voices $S/probes/<file>.stream                         # the values in results.tsv
CARGO_TARGET_DIR=target/spec cargo test --offline -p slopgb-core --test doc_symbols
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
stubs, ROM entries other than `$FFC0` and `$FFC9`, reads of the ROM's own
bytes) are in [snes-audio/ipl-traces](snes-audio/ipl-traces/README.md). The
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
