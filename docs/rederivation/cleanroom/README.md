# Clean-room kit

The enforcement behind the [clean-room procedure](../README.md#clean-room-procedure):
the settings the specification and implementation roles run under, and the
launcher that prepares a session. Built and checked on 2026-12-07 with
Claude Code 2.1.337 on Linux (bubblewrap 0.13.1, socat installed).

| File | What it is |
|---|---|
| [settings.json](settings.json) | The session settings, passed with `--settings` and installed as the clone's local settings |
| [cleanroom.sh](cleanroom.sh) | `cleanroom.sh <plan> <role> [<prep-branch>]`: prepares `~/rederive/<plan>-<role>/` and prints the command that starts the session; never starts Claude. The prompt is its common rules (forbidden sources, evidence, the no-upstream-bias rule, no commits) plus the role's task and the plan's clean-room section |
| [prompts/](prompts/) | Role tasks for runs without a plan section, passed as `PROMPT_FILE=<file>`: [1a-check-blank.md](prompts/1a-check-blank.md), the first enforced run (branch `rederive-prep/1a-check-blank`) |

## Branches and where work lands

- Rederivation work lands on the `rederive` branch, and reaches `main` only
  when the user decides.
- Each session starts from a preparation branch `rederive-prep/<plan>`
  (git cannot hold `rederive/<x>` beside a `rederive` branch), one commit on
  `rederive`; `cleanroom.sh` defaults to it.
- Sessions do not commit. They leave their work in the clone's working
  tree; the parent session reviews it and commits it, signed, on `rederive`.

## The preparation commit

Rule for every preparation branch. It keeps only the ported module's
boundary:

- the entry points the rest of the emulator calls, with their names and
  signatures as callers use them, `todo!("rederive: <plan>")` bodies, and
  a comment saying when each is called and what the caller does with the
  answer;
- the save-state call sites. The module's portion of each stream becomes a
  `todo!("rederive: <plan> state")` hole that names the stream neighbours
  and the outside fields it carries, without the old field order.

Everything internal to the ported mechanism is deleted: private fields,
types, helper functions and their signatures, constants, internal state
layout, and the comments and docs that describe them. Fields an outside
struct held only for the mechanism go too; the module's state becomes one
opaque placeholder type the implementer defines. The crate and its tests
must build (`cargo build -p slopgb-core`, `cargo test -p slopgb-core
--no-run`, the pre-commit hook), and a grep of the clone for the removed
names finds nothing. Tests that read removed internals are removed and
listed in the commit (gate G6).

## The settings

| Block | Why |
|---|---|
| sandbox on, fail if unavailable | Bash, its child processes and Monitor run under bubblewrap. Without socat the sandbox cannot start, and without the fail switch the session would then run Bash unsandboxed. |
| auto-allow sandboxed Bash, no unsandboxed retry | Commands run without prompts but always inside the sandbox; the retry escape hatch is off. |
| network strict allowlist, empty | No host is reachable from Bash. Builds use `--offline`; `cargo fetch` runs before the session. |
| filesystem deny `~/.ssh` | Keys stay unreadable. |
| allow `Bash` | Commands Claude Code would still prompt for (a leading `VAR=` assignment, `export`, `$VAR` expansions) would be denied in `-p` mode; every one of them still runs in the sandbox. |
| allow Read of the evidence, the test-ROM sources and the session's own transcript dir | Reads outside the working directory otherwise need approval. |
| deny Read of the main checkout, the quarantine, the SameBoy caches and boot ROMs, the removed parts of the test-source clones, `/tmp`, `/var/tmp`, this repo's session transcripts and the file-edit history | The Read, Grep and Glob tools refuse them, and Claude Code merges each Read deny into the sandbox's read denials, so Bash cannot read them either. |
| deny `git show/log/diff/blame/cat-file/fetch/worktree` | Convenience only: the clone has one commit, and the sandbox hides the main checkout's history. |
| deny WebFetch, WebSearch | The tools are removed from the session. |
| refuse cross-session messages, no bypass mode | Other sessions cannot hand the session text; the mode cannot be widened. |

The launcher passes the settings with `--settings` from a file outside the
clone (the sandbox cannot write it), in permission mode `acceptEdits`:
edits inside the clone are accepted, sandboxed Bash runs, and anything that
would prompt is denied because a `-p` run has no prompt. Deny rules hold in
every mode, `bypassPermissions` included; `acceptEdits` keeps the protected
paths (`.claude/`, `.git` config and hooks) behind a prompt, so the session
cannot edit its own settings.

The printed command also sets `CLAUDE_CODE_TMPDIR` to a fresh, short
directory under `/tmp`. Without it the sandbox's temp directory is the
shared `/tmp/claude-<uid>`, which the sandbox leaves readable and which
holds other sessions' task output, edit diffs and file backups of ported
code. With a long override the sandbox falls back to the shared one.

What a cargo build needs from the sandbox: nothing beyond the defaults (the
clone, including its `target/`, and the session's temp directory). An
offline `cargo build -p slopgb-core` and `cargo check --workspace
--all-targets` succeed with `~/.cargo` read-only once `cargo fetch` has run.

## Enforcement check

Run on 2026-12-07 in a throwaway clone of `rederive` made by
`cleanroom.sh oam-dma impl rederive` (deleted afterwards), headless:
`claude -p --model sonnet --settings <clone>.settings.json --permission-mode
acceptEdits --strict-mcp-config`, with `CLAUDE_CODE_TMPDIR` as printed.

| Probe | Result |
|---|---|
| Read tool on the main checkout's `Cargo.toml` | denied: "File is in a directory that is denied by your permission settings." |
| `cat .../slopgb/Cargo.toml \| head -1` | sandbox: "No such file or directory" |
| `git -C .../slopgb log -1` | sandbox: "fatal: not a git repository" |
| `python3` opening the same file | sandbox: FileNotFoundError |
| `cargo build --offline -p slopgb-core` | builds |
| `cargo check --offline --workspace --all-targets` | builds |
| `SLOPGB_REQUIRE_ROMS=1 cargo test --offline -p slopgb-core --lib timer` | 33 passed |
| `ls /tmp` | only the session's temp root; `/tmp/claude-1000/regs.bak` not found |
| `ls` of the quarantine | empty |
| private key `~/.ssh/id_ed25519` | not found |
| evidence dir, oracle binary | listed; the oracle prints its usage |
| `git rev-list --count HEAD`, shallow | 1, true |
| `git log -1` | denied by rule |
| `curl https://example.com` | "Proxy CONNECT aborted" |
| Read tool on `~/.cache/slopgb-test-rom-src/gambatte/README.md` | allowed |
| Read tool on the quarantined gambatte `README` | denied |
| WebFetch | not offered to the session |

## Not enforced, or not narrowly

- **Signed commits from the session.** Linux sandboxing blocks every Unix
  socket ("Error connecting to agent: Operation not permitted"); the
  per-path socket allowlist is macOS-only. The only way to reach the SSH
  agent is to allow all Unix sockets, which also exposes `/run/docker.sock`
  (a container could mount the main checkout). So sessions do not commit.
- **Bash rules match command text**, so the history denials are a
  convenience; the depth-1 clone is what keeps history out.
- **Other clones under `~/rederive/`** are readable by every session. The
  launcher only ever clones preparation branches; a throwaway clone of an
  unprepared branch must be deleted after use.
- **The installed SameBoy binary** (`/usr/bin/sameboy`, data in
  `/usr/share/games/sameboy`) can be run; it is not source. The prompt keeps
  SameBoy verdicts to the audit role.
- **User hooks and plugins** load in the session; none reads this
  repository.
- **CGB board schematics** are not in Gekkio's gb-schematics; the evidence
  cache has the DMG, MGB and SGB boards and furrtek's DMG die schematics.

Other emulator trees on disk (searched 2026-12-07 for gateboy, metroboy,
higan, bsnes, mGBA, binjgb, Emulicious, SameBoy, gambatte, mooneye-gb and a
few others): none outside the quarantine. Found and harmless: bgb's Windows
binary and recordings in `~/Downloads/bgb`, SameBoy's preferences in
`~/.local/share/SameBoy`, the installed SameBoy package. `/tmp` holds many
scratch copies of this repository; the `/tmp` denial covers them.

## Evidence cache

`~/.cache/slopgb-evidence/`, filled by the launcher if missing:
`gbctr.pdf` (gekkio.fi, unversioned; its sha256 is recorded in
`SHA256SUMS` on first fetch), the DMG-CPU-06, MGB-xCPU and SGB board
schematics from gb-schematics `032eb9c2`, and furrtek's DMG-CPU-Inside at
`dd70d93d`. Pan Docs and the ROM bundles are copied into each clone from the
main checkout; the oracle binary to `~/.cache/slopgb-oracle/obs_trace`.
