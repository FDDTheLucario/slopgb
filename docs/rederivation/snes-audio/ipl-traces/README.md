# SPC700 IPL oracle traces

Reference traces of the SPC700 boot ROM (the 64-byte IPL) as it runs on
`rederive`, recorded for the [snes-audio](../../snes-audio.md) plan's "IPL
clean room" task. They are oracle output, not hardware evidence: they show
what the program does from outside the SPC700, never its instructions.

## The oracle

`~/.cache/slopgb-oracle/spc_trace`, the `spc_trace` example
(`crates/slopgb-snes-apu/examples/spc_trace.rs`) built in the default profile
from `rederive-tools/spc-oracle` at `629ef618` (the SPC700 and IPL of
`rederive` `454310a1`, unchanged), sha256
`e26bd96c0bce9ca95159a60c8c141a28880f13d69253dd7df85be7f0b3e091a9`:

```sh
git worktree add .claude/worktrees/spc-oracle rederive-tools/spc-oracle
CARGO_TARGET_DIR=target/spc-oracle cargo build -p slopgb-snes-apu --example spc_trace
install -m 755 target/spc-oracle/debug/examples/spc_trace ~/.cache/slopgb-oracle/spc_trace
```

It drives a power-on `Spc700` through its public boundary only: the initial
APU RAM, CPU-side port writes (`snes_write_port`) between instructions, and
after every instruction the CPU-readable ports (`snes_read_port`), the RAM
(`apu_ram`), the `$F0-$FF` latches (`io_snapshot`), the writes an attached
logging S-DSP receives, and the registers.

```text
spc_trace [--hash] [<scripts>|-]
spc_trace --fuzz <seed> [<count>]
```

Script format (`crates/slopgb-snes-apu/tests/spc_oracle/script.rs`), one
item per line, `#` comments; cycles and the RAM seed decimal, the rest hex:

```text
script <name> <cycles> <ram-seed>   power-on SPC700; run until <cycles> SPC cycles have elapsed
port <cycle> <n> <val>              the CPU side writes <val> to port <n> (0-3, $2140-$2143)
```

RAM starts as zeros for seed 0, else as 64 KiB of splitmix64 output from the
seed. A write lands at the first instruction boundary whose elapsed cycle
count is at or past `<cycle>`, before that instruction; writes of one
boundary apply in file order.

Trace format: `spc-trace v1 <name> <cycles> <ram-seed>`, then, with the
cycle count at the end of the instruction that made the change:

| Line | Meaning |
|---|---|
| `port <cycle> <p0> <p1> <p2> <p3>` | what the CPU reads at `$2140-$2143`, at 0 and on every change |
| `io <cycle> <32 hex digits>` | the `$F0-$FF` latches as `io_snapshot` returns them (bytes 4-7 are the CPU's writes), at 0 and on change |
| `dsp <cycle> <reg> <val>` | a write to the S-DSP register `$F2` selects |
| `ram <cycle> <addr> <val>` | an APU RAM byte changed |
| `entry <cycle> <a> <x> <y> <sp> <psw>` | port 3 changed: the registers then |
| `end <cycle> <hash>` | FNV-1a 64 of the final RAM |

Lines of one boundary come in the order dsp, ram (by address), io, port,
entry. The boot ROM never writes port 3 itself; the uploaded stubs here and
in the fuzzer start with `MOV $F7,#marker` (no register or flag changes), so
an `entry` line is the state the stub was entered with. `--hash` prints one
line per script: the name and FNV-1a 64 of the trace, each line followed by a
newline. `--fuzz` prints the fuzzer's scripts, generated against the binary's
own IPL.

## What the bar covers

Equal traces mean equal behaviour at the boundary while the SPC700 runs the
boot ROM or the uploaded stubs. Outside it, by construction:

- A RAM write of the value already there is not seen. Random-RAM scripts
  (half the fuzzer's, and the seeded hand scripts) make nearly every write
  visible.
- The fuzzer ends a script before any instruction that is neither the mapped
  ROM's nor an intact stub's, and lets the ROM be entered from outside only
  at `$FFC0` and `$FFC9`: executing uploaded garbage, a jump into the
  middle of the ROM, or a block that unmaps the ROM (`$F1` bit 7 clear) would
  show where the program keeps each instruction, which a replacement need not
  reproduce. Block and entry addresses are always below `$FFC0` except the
  two entries. A script also ends at the handoff of an execute inside the
  ROM (`$FFC1-$FFFF` but `$FFC9`), which a stale `$CC` in port 0 can start
  from a mix of old and new port values
  ([Outside the bar](../../snes-audio.md#outside-the-bar)).
- No stub reads the ROM's bytes.

## The set

| Path | Made by |
|---|---|
| `scripts/*.script` | written for this set; the first line says what each does |
| `traces/<name>.trace` | `spc_trace scripts/<name>.script` |
| `fuzz/seed<N>.script`, N = 0-19 | `spc_trace --fuzz <N>` |
| `fuzz/hashes.txt` | the 20 seed scripts, in seed order, through `spc_trace --hash` |

| Script | Shows |
|---|---|
| `power-on` | the ready signal on zeroed RAM, then the wait |
| `zero-fill` | random RAM: the bytes the boot clears before the ready signal |
| `upload-execute` | one block (a parked stub at `$0200`) and its run: the handoff registers |
| `page-cross` | random RAM; a 300-byte block from `$02F0`, then a stub run |
| `reenter` | a stub that scrambles A, X, Y and SP and jumps to `$FFC9`, a second upload from there, a stub that jumps to `$FFC0`, and the restart |
| `dummy-entry` | execute at `$FFC9` between two blocks, then the second block started with `$CC` again |
| `bad-sequences` | a wrong first kick, an index sent before its data, a skipped index, a kick equal to the next index, a zero kick, then a good block and run |

The hand scripts space their writes 60 cycles or more apart and never wait
on the SPC700; the fuzzer reacts to the ports, so its scripts also hit the
boot ROM at awkward cycles.

## The differential

`crates/slopgb-snes-apu/tests/spc_oracle.rs`, ignored by default:

```sh
SLOPGB_SPC_ORACLE=$HOME/.cache/slopgb-oracle/spc_trace \
  cargo test -p slopgb-snes-apu --test spc_oracle -- --ignored
```

`ipl_matches_oracle` takes `SLOPGB_SPC_FUZZ_N` scripts (default 2000) from
seed `SLOPGB_SPC_FUZZ_SEED` (default 0) from the oracle's `--fuzz`, runs each
through the in-tree SPC700 and the oracle, compares the trace hashes, and
names the first differing line of up to five failing scripts.

Checked on 2026-12-07 at `1550e3fa`: 2000 and 20 000 scripts identical
(1.7 s and 30 s); at `629ef618`, 20 000 identical. A scratch copy with one IPL byte changed (the operand of
the pointer-high increment, `$01` to `$02`) differed in 385 of 2000 scripts,
the first at a page crossing (`ram 25017 0002 01` against the oracle's
`ram 25017 0001 f3`). Over 1000 fuzz scripts, 767 reach at least one stub
(1279 entries, 373 scripts with two or more), 493 start from random RAM.
