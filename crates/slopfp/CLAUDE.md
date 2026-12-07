# slopfp

Std-only, framework-agnostic file-manager state machine and view-model; the host
draws the view. Package metadata is concrete (not inherited) so the crate can be
copied into another project as is: keep it that way. `[lints] workspace = true`
is the one inherited line, and the inline `#![forbid(unsafe_code)]` in `lib.rs`
keeps it safe once that line is dropped.

## Test

```sh
cargo test -p slopfp     # units + tests/nav.rs
```

## Rules

- Zero dependencies, zero rendering.
- `source.rs` + `source/` is the only `std::fs` boundary; everything else stays
  pure and testable without a filesystem (the tree takes its lister as a
  closure, the trash is the `Picker::trash` fn field).
- Tests never touch the user's real files or trash: disk tests use
  `source::tests::unique_temp_dir`, and under `cfg(test)` `Picker::trash`
  defaults to a stand-in that refuses.
- A destructive file effect only follows an explicit prompt answer, acts on the
  entry's exact on-disk name (`Entry::os_name`, never the lossy `name`),
  re-checks its `source::FileId` first, and never replaces anything: claim new
  names atomically, never check-then-write.
- Off unix there is no `FileId`, so an operation that can't claim its name is
  refused, not checked-then-done (folder renames and link moves: std's Windows
  rename can replace). The one weaker re-check: a file renamed over its claim
  where hard links fail, off unix, only checks the claim is still an empty file.
