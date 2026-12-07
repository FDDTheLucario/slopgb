# gbmicrotest: two tests with the expected value corrected

Two [GBMicrotest](https://github.com/aappleby/gbmicrotest) ROMs compare
against a value their own code path cannot produce. Upstream has not changed
them (`main` is `463eb6bc`, one LICENSE commit past the `f3b55497c1` that
game-boy-test-roms v7.0 bundles), so the corrected builds live here and the
shipped ROMs are exempt in `crates/slopgb-core/tests/gbtr/gbmicrotest.rs`
(`STALE_EXPECTATIONS`). Each source is upstream's `tests/<name>.s` with one
operand changed; `header.inc` and `macros.inc` are upstream's, unchanged
(all four with line endings normalised to LF). MIT, see `LICENSE`.

`cargo test -p slopgb-core --test gbtr corrected_fixtures` runs both through
the suite's `$FF82` protocol; they are committed, so that test never skips.

## halt_op_dupe_delay_fixed

`tests/halt_op_dupe_delay.s` line 34: `test_finish_div $55` -> `$01`.

The ROM resets DIV, runs `halt` with IME off and a STAT interrupt already
pending (so the CPU does not halt and reads the next byte twice), then
`nop`, `nops 58` and `ldh a,(DIV)`. That read lands 64 M-cycles after the
reset: `halt` 1, the `nop` twice, 58, and the third cycle of the `ldh`. DIV
counts once per 64 M-cycles, so only `$00` or `$01` can be read there; `$55`
is 5440 M-cycles away.

`$01` comes from the suite's own passing tests: `div_inc_timing_a` /
`div_inc_timing_b` read `0` at 63 M-cycles after a DIV reset and `1` at 64,
and `halt_op_dupe` shows the byte after such a `halt` runs twice. The
source's `; 57/58` marks the same edge: one `nop` fewer reads `0`. Upstream
issue [#3](https://github.com/aappleby/gbmicrotest/issues/3) reports the
same reading and is unanswered.

## stat_write_glitch_l154_d_fixed

`tests/stat_write_glitch_l154_d.s` line 39: `test_finish_if $E0` -> `$E1`.

The ROM clears IF, switches the LCD on, waits one frame and 110 M-cycles
with IE 0 and interrupts disabled, writes STAT and reads IF. Nothing clears
IF after the LCD is on, so the VBlank bit line 144 set is still there. The
table in the source's header records it: `114 * 11 + 110 - E1`, the `l143`
family's delay (which has no IF clear either) carried to this instant.
`stat_write_glitch_l154_c` is the same STAT write on the same M-cycle after
a `clear_if` and expects `$E0`; `vblank2_int_if_b` reads `$E1` right after
line 144 starts on the first frame.

## Rebuild

wla-dx, as upstream's `build.sh` runs it. Verified with v10.8, which also
rebuilds the unmodified upstream sources byte-identical to the shipped ROMs:

```sh
for t in halt_op_dupe_delay_fixed stat_write_glitch_l154_d_fixed; do
    printf '[objects]\n%s.o\n' "$t" > "$t.link"
    wla-gb -DDMG -o "$t.o" "$t.s"
    wlalink "$t.link" "$t.gb"
    rm "$t.link" "$t.o"
done
```

Against the shipped ROM each build differs in the three operand bytes of
`test_finish_*` and the header's global checksum (`$014E-$014F`):

| ROM | bytes changed |
|---|---|
| `halt_op_dupe_delay_fixed.gb` | `$028D`, `$0293`, `$02A4`: `$55` -> `$01` |
| `stat_write_glitch_l154_d_fixed.gb` | `$01E1`, `$01E7`, `$01F8`: `$E0` -> `$E1` |
