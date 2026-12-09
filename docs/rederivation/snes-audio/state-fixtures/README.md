# S-DSP save-state fixtures

Old-state fixtures for the [Frozen save-state layout](../../snes-audio.md#frozen-save-state-layout):
the 828-byte DSP block as the ported S-DSP writes it, cut out of the
oracle's streams. Port output, data like the oracle traces.

## How they were made

A throwaway example beside `dsp_trace`, at the oracle's commit `64ca78d8`
(local branch `local/dsp-state-fixtures`, commit `e6facf25`, never pushed).
It parses a stream as `dsp_trace` does and, for each cut n below the
stream's length, runs it from power-on: samples 0 … n − 1, then sample n's
items, then stops before sample n runs. It prints `SDsp::write_state`
there (asserting 828 bytes) and the FNV-1a 64 of the 64 KiB RAM, then runs
on to the end. It also loads the block into a power-on `SDsp` with
`SDsp::read_state`, checks that writing it back gives the same 828 bytes,
and that running on from it gives the same records and final RAM: true at
every cut.

```sh
git worktree add .claude/worktrees/dsp-fixtures local/dsp-state-fixtures
cd .claude/worktrees/dsp-fixtures
CARGO_TARGET_DIR=target/dsp-fixtures cargo build -p slopgb-snes-apu --example dsp_state
CARGO_TARGET_DIR=target/dsp-fixtures cargo test -p slopgb-spc700-plugin --lib fixture_dump \
  -- --ignored --nocapture                     # the plugin.blobs lines, prefixed FIX
# then, from docs/rederivation/snes-audio on this branch, G = the built example:
F=state-fixtures
gen() { { echo "# stream cut ram-at-cut records-cut-to-end final-ram block-hex (from $1)"; "$G" "$1" "$2"; } > "$F/$3.state"; }
for s in oracle-traces/streams/*.stream; do
  n=$(basename "$s" .stream); len=$(awk '$1 == "stream" {print $3}' "$s")
  gen "$s" "$(printf '%s\n' 1 3 6 7 11 100 250 299 $((len / 2)) $((len - 1)) 2049 | sort -nu | paste -sd,)" "$n"
done
for i in $(seq 0 19); do gen oracle-traces/fuzz/seed$i.stream 1,3,6,7,100,2049,4095 seed$i; done
gen $F/streams/state-kon.stream 0,1,10,11,12,13,16,50,51,100,101,102,200,201,210,300,301,350 state-kon
gen $F/streams/state-sustain-stop.stream 0,10,11,12,16,20,21,30,50,60,65,70,80,100,120,121,150 state-sustain-stop
gen $F/streams/state-pitch.stream "$(seq -s, 0 40)" state-pitch
gen $F/streams/state-echo-edl15.stream 0,1,2,20,33,100,1000,2049,3000,3001,7679,7680,7681,7999 state-echo-edl15
gen $F/streams/state-echo-edl0.stream 0,1,2,3,100,200,201,202,300 state-echo-edl0
```

A rerun of this loop reproduces every `.state` file byte for byte.

## Format

`<stream>.state`, one fixture per line, `#` lines are comments:

```text
# stream cut ram-at-cut records-cut-to-end final-ram block-hex (from <stream file>)
# whole <stream> <records> <final RAM>          the stream's dsp_trace --hash line
<stream> <n> <RAM at the cut> <records n … end> <final RAM> <1 656 hex digits>
```

Hashes are FNV-1a 64 in hex, as `dsp_trace --hash`: "records" hashes every
sample's L, R (little-endian), ENVX of voices 0-7, OUTX of voices 0-7 and
ENDX, exactly the columns `dsp_trace --voices` prints; "records n … end"
covers samples n to the last. A test that runs a stream to cut n, checks
the RAM hash, loads the block into a power-on DSP and runs on gets the
records and final-RAM hashes on the same line; hashing its own samples
0 … n − 1 first gives the `# whole` line.

`plugin.blobs`: three whole SPC700 plugin save-state blobs (66 565 bytes:
the SPC700 state with its 64 KiB RAM first, the DSP block at 65 717, then
cycles (u64), cycles toward the next sample (u32), samples (u64)). The
file's header gives the setup (a power-on plugin, or one with a small
program that writes the DSP registers through `$F2`/`$F3`), the cut target
and the cycle reached, and the PCM and RAM hashes from the cut to the end
cycle. They came from an ignored test in the plugin crate in the same
commit; there too, loading the blob into a power-on plugin and saving
gives the same bytes, and running on gives the same PCM and RAM.

## The streams and their whole-stream hashes

`streams/*.stream` are written for these fixtures (the first line says
what each shows); the others are `../oracle-traces/streams` and
`../oracle-traces/fuzz`. `dsp_trace --hash` over each, from
`~/.cache/slopgb-oracle/dsp_trace` (sha256 `a054f766…4afb768b`); the
generator's own `# whole` lines are equal:

```text
brr-filter0 d0140ee2118883b4 3ba847bb9c7d3bba
brr-filter1 593dec2e31e6eb34 285bca346008908a
brr-filter2 889da09d0a9c03e0 6900e607eb1de5ca
brr-filter3 9ad7ecc948635b90 5ef3ee0ac6eb3a8a
brr-loop-end 1642ff9c19b2ead0 24ee92a6fc4e2a24
echo-fir 826da6f558d0264b bdd8eca3a3b20fda
echo 1f673292bb8415fe 3bd14fe48123d912
envelope-adsr 5b23a9735768666b 8b9c506f559edc4e
envelope-gain b6b4e2c82f43f831 8b9c506f559edc4e
gaussian-pitch 7c6b53feb3a3e10c 0b0825bf3d90dd3e
kon-kof 6b5ee4f10941666e 4f1f316e3e531f37
noise 9b3ab48a72305a6e 8b9c506f559edc4e
pmon 6f33b5c3f3f1a0bc 0b0825bf3d90dd3e
seed0 5499f2862c38adb9 a30ef8c73319dfa0
seed1 14d135b306ba7eb5 b40e8c978b29c6f2
seed2 6325e64d2c5cd59a 56adfd63df764681
seed3 ea49607a8adeaa9c a3ba7fcbf7ad7e1b
seed4 697a36d65735b58d dfc93b0fb3fc2b05
seed5 8567a50b4f79541a d923a60e3741142a
seed6 291c322fef065bec 495b7b2531bec848
seed7 6850245d51fa891f 86ec362063991557
seed8 c86a08d53ef7d5a6 05254d10448c7e73
seed9 8bdff5d7dadfb1ad 8e08e80c29f016fa
seed10 87b6afb08098fb0d 1fa45e87a89a8cec
seed11 d42122ad6116f276 c892c3e7b0b7743c
seed12 b3558c62cb8239d8 d1a38acc8072a494
seed13 8ea4cbdb79e8874a d0771e036cd02ef7
seed14 563906d03595ed8f f9092568d094994a
seed15 920ccd42f4a47063 710702c24a7d91a8
seed16 2dcc0a0ba99023fe 1d48942e62d2871e
seed17 0358020a419c1850 ce568c008ca3ba89
seed18 1cdae89cebd92ff1 8b1308495e37f0c8
seed19 4a96a7fe14bda49b 1a53fab74474cf9c
state-echo-edl0 2ee8397dabd00211 1b9f32f83c0221d0
state-echo-edl15 51cfbc684e7f04cc ffcef9e4c05ccd89
state-kon 8739ef042e1ce239 a3cb3ff74009676c
state-pitch a1e47a5ff78dcdec a3cb3ff74009676c
state-sustain-stop 20b63eb8a08e2f04 b1d1a4dd96273915
```

## Coverage

```text
brr-filter0         1,3,6,7,11,100,150,250,299
brr-filter1         1,3,6,7,11,100,150,250,299
brr-filter2         1,3,6,7,11,100,150,250,299
brr-filter3         1,3,6,7,11,100,150,250,299
brr-loop-end        1,3,6,7,11,100,150,250,299
echo-fir            1,3,6,7,11,100,250,256,299,511
echo                1,3,6,7,11,100,250,299,800,1599
envelope-adsr       1,3,6,7,11,100,250,299,512,1023
envelope-gain       1,3,6,7,11,100,250,299,512,1023
gaussian-pitch      1,3,6,7,11,100,250,299,300,599
kon-kof             1,3,6,7,11,100,210,250,299,419
noise               1,3,6,7,11,100,250,299,512,1023
pmon                1,3,6,7,11,100,250,299,384,767
seed0               1,3,6,7,100,2049,4095
seed10              1,3,6,7,100,2049,4095
seed11              1,3,6,7,100,2049,4095
seed12              1,3,6,7,100,2049,4095
seed13              1,3,6,7,100,2049,4095
seed14              1,3,6,7,100,2049,4095
seed15              1,3,6,7,100,2049,4095
seed16              1,3,6,7,100,2049,4095
seed17              1,3,6,7,100,2049,4095
seed18              1,3,6,7,100,2049,4095
seed19              1,3,6,7,100,2049,4095
seed1               1,3,6,7,100,2049,4095
seed2               1,3,6,7,100,2049,4095
seed3               1,3,6,7,100,2049,4095
seed4               1,3,6,7,100,2049,4095
seed5               1,3,6,7,100,2049,4095
seed6               1,3,6,7,100,2049,4095
seed7               1,3,6,7,100,2049,4095
seed8               1,3,6,7,100,2049,4095
seed9               1,3,6,7,100,2049,4095
state-echo-edl0     0,1,2,3,100,200,201,202,300
state-echo-edl15    0,1,2,20,33,100,1000,2049,3000,3001,7679,7680,7681,7999
state-kon           0,1,10,11,12,13,16,50,51,100,101,102,200,201,210,300,301,350
state-pitch         0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40
state-sustain-stop  0,10,11,12,16,20,21,30,50,60,65,70,80,100,120,121,150
```

364 fixtures. Decoded against the layout tables, every field is in its
stated range and every redundancy holds (byte 138 = register `$4C`,
register `$7C` = 0, filter history = buffer samples 15 and 14, taps =
buffer samples b − 4 … b − 1 or the previous block's tail, OUTX =
out >> 8, stopped ⇒ level 0 and wait 0). Among them:

| Case | Where |
|---|---|
| KON pending in both slots (bytes 136 and 137 both non-zero); two KON writes in one sample (136 = their OR, `$4C` = the last) | `state-kon` 11 and 101, `kon-kof` 11 |
| FLG bit 7 written for the cut sample (soft reset pending: every voice phase 3, level 0) | `state-kon` 200, 300 (300 with KON in the same sample) |
| Stopped by an end-without-loop block in sustain (phase 2), decay (1), attack under GAIN (0); stopped then keyed off (3) | `state-sustain-stop`: V0 in sustain 65-120, V2 in decay 50-150, V1 under GAIN 65-150; V0 keyed off after its stop 121, 150 |
| b = 1, 2 and 3 just past a block boundary | `state-pitch` 0-40 (pitches `$3FFF`, `$2800`, `$3555`, `$1800`) |
| Latched length 0 (before the first sample) | every `state-*` cut 0 |
| EDL 15 at a non-zero offset; EDL written 0 while the offset is non-zero (latched `$7800` kept); offset back at 0 with `$7800` still latched | `state-echo-edl15` 1-3001 and 7679; 3000, 3001, 7679; 7680 |
| EDL 0 (latched 4, offset 0), then EDL 15 latched | `state-echo-edl0` 1-200; 201-300 |
| Non-zero FIR history | `echo-fir`, `state-echo-edl0`, `state-echo-edl15`, seeds 7, 9, 14, 15, 19 |
| Key-on wait 1-4, b = 0 after a key-on | `state-kon`, `state-pitch`, the fuzz seeds |
