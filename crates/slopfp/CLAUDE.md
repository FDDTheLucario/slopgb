# slopfp

Std-only, framework-agnostic file-manager state machine + view-model (no
rendering, no deps): listing, places panel, directory tree, history,
clipboard, and the rename / new-folder / delete prompts. Keeps its own inline `#![forbid(unsafe_code)]` (lib.rs) on
top of the workspace lint, so it stays safe standalone. Package metadata is
concrete (non-inherited) so the crate directory is liftable into any project by
copy-paste — keep it that way; `[lints] workspace = true` is the only inherited
line, and the inline `forbid` makes it droppable on a lift.

## Shape

- `lib.rs` — shared types (`Key` / `Outcome` / `View` / `Place` ...) + the
  `Picker` struct and constructors.
- `model.rs` — the listing core (sort / filter / selection / type-ahead /
  path completion), plus one submodule per concern in `model/`: `keys`
  (dispatch + focus), `nav` (loading, history, toggles), `places`, `tree`,
  `ops` (clipboard + prompts), `view`, `fmt`.
- `source.rs` + `source/` — the **only** `std::fs` boundary: listing, home,
  roots, make folder; `places` (user-dirs + mounts parsing, pure parsers);
  `ops` (rename / copy / move / remove, never overwriting); `trash`
  (freedesktop home trash).

## Test

```sh
cargo test -p slopfp     # units + tests/nav.rs
```

## Rules

- Zero dependencies, forever. Zero rendering — the host draws the view-model.
- Keep `source` (and `source/`) the sole `std::fs` boundary; everything else
  stays pure and unit-testable without a filesystem (the tree takes its
  lister as a closure; the trash is the `Picker::trash` fn field).
- Tests never touch the user's real trash or files: disk tests use
  `source::tests::unique_temp_dir`, and under `cfg(test)` `Picker::trash`
  defaults to a stand-in that refuses.
- A destructive file effect only ever follows an explicit prompt answer, acts
  on the entry's exact on-disk name (`Entry::os_name`, never the lossy
  `name`), re-checks its `source::FileId` first, and never replaces anything
  (claim new names atomically; no check-then-write).
- Off unix there is no `FileId`: an operation that can't claim its name
  there is refused, not checked-then-done (folder renames and link moves:
  std's Windows rename can replace). The one weaker re-check is a file
  renamed over its claim where hard links fail: off unix the claim is only
  checked to still be an empty file.
