# S-DSP oracle traces

Reference traces of the S-DSP as it stands on `rederive`, recorded for the
[snes-audio](../../snes-audio.md) plan's specification and implementation
sessions (task 2). They are oracle output, not hardware evidence: a behaviour
known only from them is "oracle only".

## The oracle

`~/.cache/slopgb-oracle/dsp_trace`, the `dsp_trace` example
(`crates/slopgb-snes-apu/examples/dsp_trace.rs`) built in the default profile
from `rederive-tools/dsp-oracle` at `64ca78d8` (the S-DSP of `rederive`
`1cd500b3`, unchanged), sha256 `a054f766f8b8470cd566277c67dff880282b5a696685eae81b58284a4afb768b`:

```sh
git worktree add -b rederive-tools/dsp-oracle .claude/worktrees/dsp-oracle rederive
CARGO_TARGET_DIR=target/dsp-oracle cargo build -p slopgb-snes-apu --example dsp_trace
install -m 755 target/dsp-oracle/debug/examples/dsp_trace ~/.cache/slopgb-oracle/dsp_trace
```

It drives `SDsp` through its public boundary only: `SDsp::new`, then per
output sample the stream's writes (`SDsp::write`, or bytes into the 64 KiB
RAM), one `SDsp::sample`, and the `ENVX`, `OUTX` and `ENDX` reads.

```text
dsp_trace [--voices | --hash] [--aram <file>] [<streams>|-]
dsp_trace --fuzz <seed>
```

Stream format (`crates/slopgb-snes-apu/tests/dsp_oracle/stream.rs`), one item
per line, `#` comments; `<sample>` decimal, the rest hex; items of one sample
apply in file order:

```text
stream <name> <samples>          power-on SDsp, RAM = zeros or the --aram image, run <samples> samples
ram <sample> <addr> <hexbytes>   write the bytes from <addr> (wrapping) before sample <sample>
reg <sample> <reg> <val>         SDsp::write(<reg>, <val>) before sample <sample>
```

Trace format: `dsp-trace v1 <name> <samples>`, then per sample
`<i> <L> <R> | <ENVX of voices 0-7> | <OUTX of voices 0-7> | <ENDX>` (the
voice columns with `--voices`, register bytes in hex), then `aram <FNV-1a 64 of
the final RAM>`. `--hash` prints one line per stream instead: name, FNV-1a 64
of every sample's `L R ENVX[8] OUTX[8] ENDX` bytes (L and R little-endian),
and the RAM hash.

## The set

| Path | Made by |
|---|---|
| `streams/*.stream` | written for this set, one per stage; the first line says what each shows |
| `traces/<name>.trace` | `dsp_trace --voices streams/<name>.stream` |
| `fuzz/seed<N>.stream`, N = 0-19 | `dsp_trace --fuzz <N>` |
| `fuzz/hashes.txt` | the 20 seed streams, in seed order, through `dsp_trace --hash` |

| Stream | Shows |
|---|---|
| `brr-filter0` | BRR filter 0: every nibble value at every shift (the last block ends, code 1) |
| `brr-filter1`, `brr-filter2`, `brr-filter3` | that filter on a +7/-7 nibble impulse pair at every shift |
| `brr-loop-end` | end codes 3 (loop) and 1 (mute), ENDX set by each end and cleared by a write, a re-key after a mute end |
| `gaussian-pitch` | interpolation of a looping triangle at pitch $1000, $0800, $0155, $1555, $2000, $3FFF |
| `envelope-adsr` | four ADSR settings side by side (ENVX columns 0-3), key-off at 700 |
| `envelope-gain` | GAIN direct, linear and exponential decrease, linear and bent increase, release from GAIN |
| `noise` | NON at noise rates 31, 16, 8 and 0, then NON off |
| `pmon` | V1's pitch modulated by V0, off at 384 |
| `echo` | a burst through a 512-sample delay (EDL 1), FIR0 only, feedback $40 |
| `echo-fir` | decaying FIR taps on a one-entry buffer, then every tap and EFB at $7F, then echo writes off |
| `kon-kof` | re-key, KON under KOF, KON and KOF in one sample, FLG soft reset, ENDX write |

Voice 0 in the hand streams uses pitch $1000 (one BRR sample per output
sample), GAIN direct $7F, VOL and MVOL $7F, FLG $20, unless the stream says
otherwise.

## The differential

`crates/slopgb-snes-apu/tests/dsp_oracle.rs`, ignored by default:

```sh
SLOPGB_DSP_ORACLE=$HOME/.cache/slopgb-oracle/dsp_trace \
  cargo test -p slopgb-snes-apu --test dsp_oracle -- --ignored
```

`dsp_fuzz_matches_oracle` runs `SLOPGB_DSP_FUZZ_N` seeded streams (default
1000, from `SLOPGB_DSP_FUZZ_SEED`, default 0) of 4096 samples
(`tests/dsp_oracle/fuzz.rs`) through the tree's `SDsp` and the oracle, and
compares the hash lines; for the first five differing seeds it dumps both
sides and names the first differing sample, and saves the stream to the
temp directory. Measured on 2026-12-07 (24 cores, load average 45-55):
1000 streams 0.5 s, 100 000 streams 24.3 s. A scratch build with one
Gaussian table entry changed (index 128, 41 to 42) failed 764 of 1000
streams, first at seed 1 sample 129 (L 1742 against the oracle's 1741).
