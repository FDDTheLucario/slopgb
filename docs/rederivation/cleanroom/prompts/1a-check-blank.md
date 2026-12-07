## Your role: implementation (one function)

Implement `check_blank` in crates/slopgb-core/tests/gbtr/gambatte/verdict.rs,
whose body is `todo!("rederive: check_blank")`; keep its signature. This is
the whole specification:

> A gambatte hwtest whose result tag is `blank` never runs its print
> routine, so the judged frame shows no printed result. The check passes iff
> every pixel of the top tile row (screen lines 0-7, all 160 columns) is
> paper, as `ink`/paper are defined in this module; otherwise it fails with
> an error naming the first non-paper pixel (line, column). Write it fresh:
> use this module's existing helpers where they fit (e.g. per-tile checks),
> write your own doc comment and error message.

Test first: add a unit test that the error names the first non-paper pixel,
see it fail, then implement. Done when, run with `--offline`:

- `cargo test -p slopgb-core --test gbtr verdict` passes (the module's unit
  tests, its existing blank-verdict test included);
- `SLOPGB_REQUIRE_ROMS=1 cargo test -p slopgb-core --test gbtr` passes
  (about four minutes);
- `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` are clean.

Change nothing outside verdict.rs.
