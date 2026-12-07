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

Written 2026-12-07 by the specification role in a clean room on
`rederive-prep/snes-audio`. Row tables beside this file:
[envelope-rates.tsv](snes-audio/envelope-rates.tsv),
[dsp-registers.tsv](snes-audio/dsp-registers.tsv),
[spc700-corners.tsv](snes-audio/spc700-corners.tsv),
[oracle-sgb-sound-probe.tsv](snes-audio/oracle-sgb-sound-probe.tsv).

### What the session had

| Source | In the session | Checked by |
|---|---|---|
| fullsnes ("SNES APU DSP" and "SPC700" chapters) | **no**: not on disk, no network | `find ~ -xdev` for `*fullsnes*`, `*nocash*`, `*snes*`, `*spc700*`, `*dsp*.txt`: nothing but other sessions' clones and unrelated files |
| anomie's S-DSP and SPC700 documents | **no** | the same search for `*anomie*` |
| SingleStepTests SPC700 vectors | **no** | the same search; `test-roms/` holds only the 65816 download script |
| Game Boy test ROMs | yes; none drives the S-DSP | the bundles' SGB ROMs are `boot_regs-sgb{,2}.gb` and SameSuite's `sgb/command_mlt_req{,_1_incrementing}.gb` (sources: MLT_REQ only); none sends SOUND or SOU_TRN |
| Pan Docs | yes | `SGB_Command_Sound.md`: SOUND, SOU_TRN, the APU-RAM areas; the Game Boy side only |
| The oracle `obs_trace` | yes; it observes no S-DSP or SPC700 state | `docs/ARCHITECTURE.md` (core contract, first bullet): core links `slopgb-snes-apu` only for the shared save-state reader and writer and emulates no SNES chip; `cargo tree -p slopgb-core` shows that one path dependency; [the probe](#the-oracle-probe) |

Three consequences, binding on everything below:

1. Every "documented" value is this role's recollection of fullsnes and
   anomie, not a reading of them in this session. Each names its section
   and a recall grade (high: the formula is the document's own; medium:
   the shape is, a shift or bound may be off; low: unsure it is in the
   allowed documents at all). The implementation role transcribes each
   value from the named section and corrects this file where they differ;
   a value with no section to transcribe from becomes oracle only.
2. No constant is bracketed by rows. No S-DSP row exists in this tree, and
   the SPC700 rows (the vectors) were absent. "Bracketing rows: none" holds
   for every entry of the constants table and is not repeated there.
3. "Oracle only" means fixed only by the DSP sample trace of task 2, built
   from the tag `rederive-oracle` into `target/oracle-snes-audio/` (the
   README's rule for added observables), never from a later tree. The tag's
   `obs_trace` fixes none of them. `~/plugins/spc700.wasm` (2026-07-19)
   predates the tag and was not used.

### The oracle probe

`obs_trace` prints, per frame, hashes of CPU steps, M-cycle records
(`reads=[FF04, FF05, FF0F, FF41, FF44, FF55, FF26, FF76, FF77, FFFF]`),
framebuffer, `au` (the Game Boy APU stream), VRAM, OAM, WRAM, HRAM, cart
RAM, the I/O page and palettes: all Game Boy side. The only candidate for
S-DSP output is `au`. Probe: one ROM, assembled twice, that waits 8 frames
and sends one SOUND packet with sound effect A = `$0E` ("Explosion...large",
two channels) or `$00` (dummy), attributes `$03`, on model `sgb` for 60 frames.
`au` is identical on all 60 frames while `mc` differs on all 60 (the header
checksum differs, so the boot's header packets differ too):
[oracle-sgb-sound-probe.tsv](snes-audio/oracle-sgb-sound-probe.tsv).

```asm
; rgbasm -D EFFA=$0E (or $00) -o snd.o snd.asm && rgblink -o snd.gb snd.o
; rgbfix -v -p 0 -s -l 0x33 snd.gb      (SGB flag, old licensee $33)
SECTION "hdr", ROM0[$100]
    nop
    jp start
    ds $150 - @, 0
SECTION "main", ROM0[$150]
start:  di
        ld sp, $DFFF
        ld b, 8                 ; 8 frames: count LY = 144 entries
.wf:    ldh a, [$FF44]
        cp 144
        jr nz, .wf
.wg:    ldh a, [$FF44]
        cp 144
        jr z, .wg
        dec b
        jr nz, .wf
        ld hl, packet
        xor a
        ldh [$FF00], a          ; start pulse
        call dly
        ld a, $30
        ldh [$FF00], a
        call dly
        ld c, 16
.byte:  ld a, [hl+]
        ld d, a
        ld e, 8
.bit:   ld a, d
        and 1
        ld a, $20               ; P14 low: 0
        jr z, .z
        ld a, $10               ; P15 low: 1
.z:     ldh [$FF00], a
        call dly
        ld a, $30
        ldh [$FF00], a
        call dly
        srl d
        dec e
        jr nz, .bit
        dec c
        jr nz, .byte
        ld a, $20               ; stop bit
        ldh [$FF00], a
        call dly
        ld a, $30
        ldh [$FF00], a
.idle:  halt
        nop
        jr .idle
dly:    push bc
        ld b, 20
.d:     dec b
        jr nz, .d
        pop bc
        ret
packet: db $08*8+1, EFFA, $00, $03, $00
        ds 11, 0
```

### Mechanism

**Clock and sample frame** (fullsnes "SNES APU" overview, recall high for
the ratios, medium for the slot detail). One 24.576 MHz crystal drives both
chips. The SPC700 runs at 1.024 MHz (÷ 24); the S-DSP emits one stereo
16-bit sample every 32 SPC700 clocks (÷ 768, 32 000 Hz). The S-DSP is one
fixed-function datapath, a multiplier and accumulator shared by the eight
voices and the echo, stepped through a 32-step frame, one step per SPC700
clock. Each step reads a fixed register, or takes an ARAM access slot
interleaved with the CPU's slots in the shared 64 KiB RAM.

Why this structure: one shared datapath is what the chip has, and the
shared-RAM slot arbitration ties its steps to the CPU clock. The usual
alternative, a pure function of the register file evaluated once per
sample, is the special case in which every CPU write lands on a frame
boundary. The two differ for a write landing mid-frame and for the stages
whose work for one sample straddles the frame boundary. The step at which
each register is read is not in the documents as recalled (**O1**). How much
of this the gate observes depends on the entry point the rest of the
emulator calls: if it advances the DSP in SPC700 clocks, the step placement
is observable; if in whole samples, only the cross-boundary latency is.

**Register file and CPU port** (fullsnes "DSP registers", recall high).
128 bytes, map in [dsp-registers.tsv](snes-audio/dsp-registers.tsv). The
CPU reaches it through `$F2` (address) and `$F3` (data); addresses
`$80-$FF` read `$00-$7F` and ignore writes. Every register reads back as
written except the three the DSP writes each sample (ENVX, OUTX, ENDX) and
KON (**O2**). Register names are the documented hardware names.

**Voice x, per sample, in data-flow order.**

1. *Pitch step.* P = PITCH & `$3FFF` (`$1000` = one source sample per
   output sample). With PMON bit x set (x ≥ 1): P' = P + ((P × (o >> 5))
   >> 10), o = voice x−1's 16-bit post-envelope sample; clip and which
   sample of voice x−1 is used: **O7** (fullsnes "Pitch modulation", recall
   low). The voice's pitch counter adds P'.
2. *BRR fetch.* The counter's integer part indexes the current 16-sample
   block. When it crosses a four-sample group (`$4000` of counter), the
   DSP reads the block's next two data bytes and decodes four samples into
   the voice's sample buffer (anomie, recall medium; the crossing instant
   and the buffer's lead are **O3**). After the block's 16th sample the
   address advances by 9 and the finished block's header flags take effect
   (key on/off below).
3. *BRR decode* (fullsnes "BRR Samples", recall high). Block: header byte
   (bits 7-4 shift, 3-2 filter, 1 loop, 0 end), then 8 bytes of 4-bit
   signed nibbles, high nibble first. In the half-scale domain:
   s = (n << shift) >> 1 for shift 0-12; for 13-15, s = −`$800` if n < 0
   else 0. Then, with p1, p2 the previous two decoded samples:
   filter 0: s; filter 1: s + p1 + ((−p1) >> 4);
   filter 2: s + 2·p1 + ((−3·p1) >> 5) − p2 + (p2 >> 4);
   filter 3: s + 2·p1 + ((−13·p1) >> 6) − p2 + ((3·p2) >> 4)
   (arithmetic shifts). The sum is clamped to 16 bits signed and stored in
   a **15-bit sample latch**: bit 15 is lost, so clamped values in
   `[$4000, $7FFF]` read back negative and `[−$8000, −$4001]` positive. The
   buffer holds the latch value doubled (16-bit, low bit 0); p1, p2 are the
   latch values. The documents state this as "clip, then ×2 with
   overflow"; a 15-bit latch gives the same numbers from one physical
   cause, so the implementation states it that way.
4. *Source select.* NON bit x: the noise sample replaces the interpolated
   one (the pitch counter and BRR fetch still run, so ENDX and looping
   still happen). Otherwise the Gaussian.
5. *Gaussian interpolation* (fullsnes "BRR Pitch" and "Gauss table",
   recall high for the form, the 512 values must be transcribed). i =
   (counter >> 4) & `$FF`; with the four buffered samples s0 (oldest) to
   s3 (newest) at the counter's integer position:
   t = (g[`$FF`−i]·s0 >> 10) + (g[`$1FF`−i]·s1 >> 10) + (g[`$100`+i]·s2 >> 10),
   wrapped to 16 bits signed; t += g[i]·s3 >> 10, saturated to 16 bits;
   the output is t >> 1, a 15-bit sample (**O4** for the wrap order). Which buffer entry is s3
   relative to the counter is a latency: **O3**.
6. *Envelope multiply.* v = (src × E) >> 11 on the 15-bit source, E the
   11-bit envelope, carried on doubled as a 16-bit value with bit 0 clear;
   ENVX = E >> 4; OUTX = the top 8 bits of the 16-bit v. Recall medium:
   the documents state some stages in the 15-bit scale and some doubled,
   so the scale each later shift applies to is the first thing to check
   on transcription (and the first thing the task-2 trace shows).
7. *Volume.* L = (v × VOLL) >> 7, R = (v × VOLR) >> 7 (recall medium).
8. *Mix.* L and R add into the main accumulators; with EON bit x, also into
   the echo accumulators. Saturation at each add or once at the end:
   **O8**.

**Envelope** (fullsnes "ADSR/Gain", recall high for steps; rates in
[envelope-rates.tsv](snes-audio/envelope-rates.tsv)). E is 11 bits,
clipped to `0..$7FF` after every step. A mode steps only on the samples
its rate fires; GAIN direct and release act every sample.

| Mode | Rate | Step |
|---|---|---|
| ADSR attack | 2A+1 | +32; +1024 at rate 31 (A = 15) |
| ADSR decay | 2D+16 | −(((E−1) >> 8) + 1) |
| ADSR sustain | SR | −(((E−1) >> 8) + 1); until key-off |
| Release (key-off) | every sample | −8 |
| GAIN direct (bit 7 = 0) | every sample | E = (GAIN & `$7F`) × 16 |
| GAIN linear down / exponential down | GAIN & `$1F` | −32 / −(((E−1) >> 8) + 1) |
| GAIN linear up / bent up | GAIN & `$1F` | +32 / +32 below `$600`, +8 from `$600` |

Transitions: attack → decay at the top of the range; decay → sustain when
E falls below (SL+1) × `$100`, i.e. E >> 8 = SL. The exact attack test (on
reaching `$7E0` or on exceeding `$7FF`; ENVX then peaks at `$7E` or `$7F`)
and whether the decay test runs every sample or only on rate samples:
**O6**. Switching ADSR1 bit 7 mid-note keeps or resets the ADSR phase:
**O6**.

**Rate timing: one global counter.** One counter, stepped once per sample,
is shared by the eight envelopes and the noise generator; rate r fires on
the samples where (counter + phase(r)) mod period(r) = 0. The periods are
1, 3 or 5 times a power of two (table), so a counter period of 30 720
samples (2048 × 15) or a multiple serves them all. Why one counter: anomie
describes one (recall medium), and one counter with a comparator per rate
is the cheap structure; per-voice counters reset at key-on are the
alternative, and they make a voice's envelope phase depend on its key-on
instant. The phase per period family, the counter's period, direction and
reset value: **O5**.

**Key on, key off, end of sample** (anomie and fullsnes "KON/KOFF/ENDX",
recall medium). KON and KOFF are sampled every second sample (parity:
**O2**). At a key-on the voice reads its directory start word, clears its
ENDX bit, sets E = 0 and the attack phase, zeroes its counter, and outputs
silence for 5 samples while decoding fills its buffer (the 5: **O2**, recall
low). KOFF is a level: a voice whose KOFF bit is set at a poll enters
release, so KON with KOFF still set releases at once. When a finished block
had the end flag: ENDX bit x = 1 and the address takes the directory loop
word; with the loop flag clear the voice also enters release with E = 0
(whether the address jumps without the loop flag, and the step ENDX is set
at: **O10**). Any write to ENDX clears all eight bits.

**Noise** (fullsnes "Noise", recall high for the shift register, medium
for the seed). 15-bit shift register, seed `$4000`; at each fire of the
rate FLG & `$1F`, bit 14 ← bit 0 XOR bit 1 and the register shifts right.
The sample is the register read as a signed 15-bit value (bit 14 the
sign), entering at the envelope multiply in the interpolator's scale
(recall medium for the scale).

**Echo, per sample** (fullsnes "Echo", recall medium unless noted).

1. Address = (ESA × `$100` + offset) & `$FFFF`. Read the left word, then
   the right word two bytes on (little-endian; high). Push each word >> 1
   into that channel's 8-entry FIR history.
2. FIR: Σ (h[k] × C_k) >> 6 over the 8 taps, C0 on the oldest and C7 on
   the newest; the first seven partial sums wrap at 16 bits, the eighth
   addition saturates (**O4**).
3. Echo return = (fir × EVOL) >> 7. Main out = clamp16(((main acc × MVOL)
   >> 7) + return); FLG bit 6 forces it to 0.
4. Echo input = clamp16(echo acc + ((fir × EFB) >> 7)), low bit cleared,
   written back to the same address unless FLG bit 5 is set.
5. offset += 4; at offset ≥ length, offset = 0 and length is re-latched
   from EDL: EDL × `$800` bytes, EDL 0 → 4 bytes (high). The latch instant
   and ESA's read step: **O1**.

The DSP's ARAM reads see RAM, never the IPL ROM overlay (that overlay is
the CPU's read path), and echo writes reach RAM anywhere, the IPL region
included (recall medium).

**FLG and power-on** (fullsnes, recall medium). Bit 7: while set, every
voice is in release with E = 0. Bit 6: mute. Bit 5: echo writes off. Power-on
FLG = `$E0`; the other registers, the echo offset, the counter and the
noise seed at construction: **O9**.

**SPC700 corners** (pinned by vectors, not by any emulator). The plan's
bsnes citations go; each routine is tested against its vector file:
[spc700-corners.tsv](snes-audio/spc700-corners.tsv) (ADDW, SUBW, CMPW, DIV,
DAA, DAS, BRK, with the document formula to check). The reset state is in
no vector: PC = word at `$FFFE`; the other registers, P included, are
unobserved before the boot program runs (its behaviour is the IPL clean
room task's) and stay open.

**SF2 codec.** Its BRR decoder is the S-DSP decoder above (one function,
same 16-bit doubled output). Its ADSR mapping reads the rate periods of
[envelope-rates.tsv](snes-audio/envelope-rates.tsv) (seconds per step =
period / 32 000). Equality with the DSP decoder is by construction, not a
hardware claim.

**Re-derived Design hypotheses.** The plan's stage chain stands, with four
changes: noise bypasses the interpolator; the stages are sequenced by the
32-step frame (O1); envelopes and noise share one rate counter; the BRR
store is a 15-bit latch. The Gaussian table is data: a `const` array
transcribed from fullsnes, with a unit test for its shape (512 entries,
non-decreasing, first entries 0, last `$519`: recall medium), needs no
build-time generator.

### Constants

| Constant | Value | Section | Recall | Status |
|---|---|---|---|---|
| Sample period | 32 SPC700 clocks = 768 crystal clocks; 32 000 Hz | fullsnes APU overview | high | documented |
| Frame steps | 32, one per SPC700 clock | fullsnes / anomie timing | medium | documented; step assignment O1 |
| KON/KOFF poll | every 2nd sample | anomie | medium | documented; parity O2 |
| Key-on silence | 5 samples | anomie | low | oracle only (O2) |
| BRR block | 9 bytes, 16 samples, high nibble first | fullsnes BRR | high | documented |
| Shift 13-15 | n < 0 → −`$800`, else 0 (half scale) | fullsnes BRR | high | documented |
| Filters | 15/16; 61/32 and −15/16; 115/64 and −13/16, integer forms above | fullsnes BRR | high | documented |
| Sample latch | clamp to 16 bits, keep 15 | fullsnes BRR | high | documented |
| Pitch | 14 bits, `$1000` = 1.0 | fullsnes voice registers | high | documented |
| Decode group | 4 samples (`$4000` of counter) | anomie | medium | documented; instant O3 |
| Gauss index | counter bits 11-4 | fullsnes BRR Pitch | high | documented |
| Gauss table | 512 values, `0..$519` | fullsnes Gauss table | values not recalled | to transcribe |
| Gauss sum | taps 1-3 wrap at 16 bits, tap 4 saturates, then >> 1 | fullsnes BRR Pitch | medium | documented; O4 |
| Envelope | 11 bits; ENVX = E >> 4 | fullsnes ADSR/Gain | high | documented |
| Envelope steps | the mode table above | fullsnes ADSR/Gain | high | documented |
| Sustain boundary | (SL+1) × `$100` | fullsnes ADSR/Gain | high | documented |
| Rate periods | envelope-rates.tsv | fullsnes ADSR/Gain; anomie | high | documented |
| Rate phases, counter period and reset | none recalled | anomie (if there) | low | oracle only (O5) |
| Envelope multiply | >> 11, low bit cleared; OUTX = v >> 8 | fullsnes | medium | documented |
| Voice, main, echo-return, feedback volume | >> 7 | fullsnes | medium | documented |
| FIR tap | >> 6, input = echo word >> 1 | fullsnes Echo | medium | documented; O4 |
| Echo buffer | EDL × `$800` bytes, EDL 0 → 4; 4-byte L/R entries | fullsnes Echo | high | documented |
| Echo store | clamp16, low bit cleared | fullsnes Echo | medium | documented |
| Noise | 15 bits, seed `$4000`, bit 14 ← bit 0 ^ bit 1; 15-bit signed sample | fullsnes Noise | high (seed and scale medium) | documented |
| FLG at power-on | `$E0` | fullsnes | medium | documented; the rest O9 |
| Pitch modulation | P + ((P × (o >> 5)) >> 10) | fullsnes | low | oracle only (O7) |

### Evidence table

| Behaviour | Evidence | Status |
|---|---|---|
| S-DSP output reaches no Game Boy test row | the probe; the bundle survey above | settled for this tree |
| BRR layout, shift rule, filters, 15-bit latch | fullsnes "BRR Samples" (not in session) | documented |
| Gaussian form and index | fullsnes "BRR Pitch" (not in session) | documented |
| Gaussian table values | fullsnes "Gauss table" (not in session) | to transcribe |
| Interpolation and FIR wrap order | fullsnes (not in session) | documented, O4 |
| Envelope steps, modes, rate periods | fullsnes "ADSR/Gain"; anomie (neither in session) | documented |
| Envelope transitions' exact tests | none recalled with certainty | oracle only (O6) |
| Rate phases on the global counter | anomie at best (not in session) | oracle only (O5) |
| Register read steps in the frame; EDL latch, ESA read | none | oracle only (O1) |
| KON/KOFF poll parity, key-on silence, KON read-back | anomie (not in session) | oracle only (O2) |
| BRR group instant and buffer lead | anomie (not in session) | oracle only (O3) |
| Mix saturation policy | none recalled | oracle only (O8) |
| End-of-sample address and ENDX step | fullsnes / anomie (not in session) | oracle only (O10) |
| Noise register and scale | fullsnes "Noise" (not in session) | documented |
| Echo layout, length, write-disable, mute | fullsnes "Echo" (not in session) | documented |
| Pitch modulation | fullsnes (not in session) | oracle only (O7) |
| Power-on state | fullsnes, FLG only | documented (FLG); oracle only (the rest, O9) |
| SPC700 ADDW, SUBW, CMPW, DIV, DAA, DAS, BRK | SingleStepTests vectors (not in session) | two-sided once run |
| SPC700 reset state | PC = word at `$FFFE`; nothing else | open |
| SF2 decode = DSP decode | construction | n/a |

### Oracle-only behaviours and what settles each

Every item is reproduced from the task-2 trace (the gate requires it) and
would be settled on hardware by an SPC700 program that writes the register
under test, then samples OUTX, ENVX or ENDX through `$F2`/`$F3` at known
SPC700 cycles, its results returned through the ports (or a digital
capture of the output). The trace-side settlement for each:

| # | Behaviour | Trace probe that fixes it |
|---|---|---|
| O1 | the step each register is read at; ESA's read and EDL's latch | write one register at each of the 32 clock offsets in a frame, record the first output sample that changes (needs a clock-granular entry point) |
| O2 | KON/KOFF poll parity; key-on silence length; KON read-back | KON at even and odd samples, first non-zero OUTX; read `$4C` after |
| O3 | BRR group instant; buffer lead; s3 alignment | an impulse in one BRR nibble at known pitch, its arrival sample; rewrite ARAM data mid-block |
| O4 | interpolation and FIR wrap order | full-scale samples with large Gauss taps; FIR taps of ±127 on a full-scale echo buffer |
| O5 | rate phases, counter period and reset | key on at varied instants with each rate, ENVX step samples |
| O6 | attack/decay transition tests; ADSR/GAIN switch mid-note | ENVX peak (`$7E` or `$7F`); decay start sample per SL; toggle ADSR1 bit 7 |
| O7 | pitch modulation formula, clip, source sample | voice x−1 at constant output, voice x pitch measured from ENDX period |
| O8 | mix saturation | eight voices at full scale with mixed signs |
| O9 | power-on registers, counter, seed, echo offset | read every register and the first outputs after construction |
| O10 | end without loop: address jump; ENDX step | end block without loop; clear ENDX and watch it re-set |

### Families

| Family | Rows | The mechanism predicts |
|---|---|---|
| SingleStepTests SPC700 (the plan's sweep) | 256 files × 1000 = 256 000 | every row of the corner files if the formulas in spc700-corners.tsv hold; unrun here (vectors absent), so no row is known to fail or pass |
| DSP differential (task 2) | none yet | only what the O-list reproduces; no hardware claim |
| SF2 vs DSP decoder | none yet | all, by construction |
| gbtr, mooneye (the README gate) | 7199 + 559 | untouched: no row drives these crates |
| plugin-host wasm round-trip | not counted here | not a behaviour of this plan |

### Open

- No task in the plan is marked "fable recommended"; none was skipped for
  that reason.
- fullsnes and anomie must be on disk before task 3: every "documented"
  entry is unverified until transcribed.
- The SPC700 vectors must be on disk before tasks 1 and 6.
- Task 2's trace is the prerequisite for every O-item, and for any
  "identical to the oracle" claim.

Commands this section relies on:

```sh
find ~ -xdev \( -iname '*fullsnes*' -o -iname '*anomie*' -o -iname '*spc700*' \
  -o -iname '*s-dsp*' -o -iname '*snes*' -o -iname '*nocash*' \) -print   # nothing usable
~/.cache/slopgb-oracle/obs_trace \
  test-roms/game-boy-test-roms-v7.0/mooneye-test-suite/acceptance/boot_regs-sgb.gb sgb 2  # field list
~/.cache/slopgb-oracle/obs_trace snd0E.gb sgb 60     # the probe, effect $0E
~/.cache/slopgb-oracle/obs_trace snd00.gb sgb 60     # the probe, effect $00: au equal on 60/60 frames
cargo tree --offline -p slopgb-core -e normal,dev --depth 1   # one path dependency: slopgb-snes-apu
CARGO_TARGET_DIR=target/spec cargo test --offline -p slopgb-core --test doc_symbols  # 2 passed with this section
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
