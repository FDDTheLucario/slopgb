#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-only
# Copyright (C) 2026 Richard Moch
#
# cleanroom.sh <plan> <role> [<prep-branch>]
#
# Prepares a clean-room session for one rederivation plan
# (docs/rederivation/<plan>.md) and prints the command that starts it; it
# never starts Claude itself. <role> is `spec` or `impl`; <prep-branch>
# defaults to rederive-prep/<plan> (a preparation commit on top of the
# `rederive` branch). With PROMPT_FILE=<file> that file replaces the role's
# task in the prompt (then <plan> is only a label and needs no plan file).
#
# Makes ~/rederive/<plan>-<role>/ (a depth-1 clone of the prep branch, no
# history), copies the gitignored inputs a build and the harnesses need
# (ROM bundles, Pan Docs), copies the oracle binary to
# ~/.cache/slopgb-oracle/, runs `cargo fetch` so the session can build with
# --offline, installs settings.json as the clone's settings, fetches the
# external evidence into ~/.cache/slopgb-evidence/, and writes the prompt.
set -eu

die() { echo "cleanroom.sh: $*" >&2; exit 1; }

# The prompt: these rules, then the role's task (or PROMPT_FILE).
common_rules() {
    cat <<'EOF'
# Clean-room session: <plan>

You work in a clean room on rederiving one subsystem of slopgb, a Game Boy
emulator. Your working directory is a depth-1 clone of a preparation commit:
the ported code being replaced is removed, and the entry points the rest of
the emulator calls remain with `todo!("rederive: ...")` bodies. Read
docs/rederivation/README.md (Clean-room procedure, Acceptance gate, The
oracle) and docs/rederivation/<plan>.md (if it exists) first.

Rules. Your settings enforce the reads: a denied read is the boundary, not
an obstacle to route around.

- Forbidden: the source of SameBoy, gambatte, mooneye-gb (the emulator),
  GateBoy, MetroBoy, higan/bsnes, mGBA, binjgb, Emulicious or any other
  emulator, gate-level transcriptions included (the schematics themselves
  are allowed); this repository's history; any other checkout of it. The
  repository's CLAUDE.md files name SameBoy / gambatte / mooneye-gb source
  as a cross-check: not in this session.
- Evidence: Pan Docs (docs/reference/pandocs/src/), gbctr, the board
  schematics and furrtek's DMG die schematics (DMG-CPU-Inside) in
  ~/.cache/slopgb-evidence/, test-ROM sources (test-roms-src/,
  ~/.cache/slopgb-test-rom-src/), the ROM bundles with their reference
  images and howto files (test-roms/), and
  docs/hardware-state/line-start-timeline.md. The other files in
  docs/hardware-state/ describe ported code; do not take mechanisms from
  them.
- The oracle is the current emulator as a black box:
  ~/.cache/slopgb-oracle/obs_trace <rom> <model> <frames> [--dump <frame>]
  [--save-at <cycles> <state-file>]. Run it; never read or disassemble it.
- Do not bias toward SameBoy or gambatte solutions. Derive mechanisms from
  hardware-level evidence first (die-shot netlists / schematics such as
  furrtek's dmg-schematics read directly, gbctr, Pan Docs, datasheets,
  captures, test-ROM sources); do not adopt an existing emulator's
  architecture, state machines, event scheduling or terminology (no
  pending-cycles / ack-window / mstat-style shapes because an emulator used
  them). When several mechanisms fit the evidence equally, prefer the one
  that follows the hardware's actual structure and say why. The design
  sections in docs/rederivation/*.md were written with knowledge of the
  ports; treat them as hypotheses to re-derive, not as the design.
- No upstream names in code, comments or tests: name things for what they
  hold. A constant cites the test-ROM rows that bracket it from both sides;
  one only the oracle fixes is marked "oracle only", with what would
  settle it.
- No network: build and test with `--offline` (dependencies are fetched).
- Skip any task marked "fable recommended" in the plan's task list: leave
  it open, say what it needs, do not attempt it.
- If a session before you left work in this working tree, continue from it.
- Do not change code in the frontend crates (crates/slopgb, slopfp,
  slopscript, slopcam, slopgb-plugin-host). Keep every public item they use
  source-compatible (same names, signatures and meaning): `cargo test -p
  slopgb --bins` must build and pass with the frontend untouched.
- `cargo test -p slopgb-core --test doc_symbols` cannot run here (one doc
  is read-denied, so it fails with PermissionDenied): grep each name you cite
  instead; the parent's gate runs it.
- Never write a formula, constant or algorithm from memory of how an
  emulator or other software does it. Each one must come from evidence you
  opened in this session (cite the section or row) or from oracle runs (mark
  it "oracle only"); if neither gives it, say so and leave it open.
- The oracle's save-state files (`--save-at`) may be decoded only to convert
  old save states to your layout. Never use them to design your internal
  state or mechanisms: build those from the specification and observable
  behaviour (traces, reads, pictures, sound).
- Run everything in the foreground. Do not start background agents, forks
  or background shell jobs and wait on them: a headless session is stopped
  when its turn ends, and background work past 10 minutes is killed. Split a
  long run into foreground pieces under 10 minutes each instead.
- Write the plan's "## Specification" (or your report) early and update it
  as you go, so a stopped session still leaves its result.
- Do not commit. Leave your work in the working tree; the parent session
  reviews and commits it. End with a short report: what you did, what is
  open, and every command whose result you rely on.
EOF
}

spec_role() {
    cat <<'EOF'
## Your role: specification

Read evidence and run the oracle; do not read or change the code under
crates/. Write the behavioural specification into docs/rederivation/<plan>.md
as a new section "## Specification", placed before "## Tasks":

- the mechanism in hardware terms (which bus, clock, latch or gate), and why
  that structure rather than the alternatives the evidence also allows;
- every constant, with the rows that bracket it from both sides;
- an evidence table: behaviour, evidence (ROM rows with their expected
  values, document sections, oracle commands), status (pinned two-sided,
  one-sided, oracle only);
- the oracle-only behaviours and what would settle each;
- for each test-ROM family the plan names, whether the mechanism predicts
  every row, and the rows it does not.

Row tables you derive go beside the plan as docs/rederivation/<plan>/*.tsv.
Change nothing else.
EOF
}

impl_role() {
    cat <<'EOF'
## Your role: implementation

Implement the "## Specification" section of docs/rederivation/<plan>.md,
test-first: a failing unit test for each behaviour, then the code. The
remaining entry points keep their signatures and say what callers expect;
design the internals (state, types, helpers) from the specification.
Save-state portions marked `todo!("rederive: <plan> state")` must keep
every older state loading (crates/slopgb-core/CLAUDE.md, Save states); the
old layout is not in this tree, so derive it from oracle `--save-at` files
or follow the version-bump rules there.

`provenance_allowlist_is_exact` fails in this clone only: it walks the
untracked `.claude/settings.local.json`, which names quarantined paths.
Ignore that one failure; do not edit `tests/provenance*` for it.

Done when `cargo build --offline -p slopgb-core` and
`SLOPGB_REQUIRE_ROMS=1 cargo test --offline -p slopgb-core` pass,
`SLOPGB_REQUIRE_ROMS=1 SLOPGB_ORACLE=$HOME/.cache/slopgb-oracle/obs_trace
cargo test --offline -p slopgb-core --test oracle -- --ignored` reports no
divergence, and `cargo clippy --offline --workspace --all-targets -- -D
warnings` and `cargo fmt --all --check` are clean. Report what is not.
EOF
}
[ $# -ge 2 ] || die "usage: cleanroom.sh <plan> <role> [<prep-branch>]"
plan=$1
role=$2
branch=${3:-rederive-prep/$plan}
case $role in spec | impl) ;; *) die "role must be spec or impl" ;; esac

kit=$(cd "$(dirname "$0")" && pwd)
# The main checkout, whichever worktree this script runs from: the ROM
# bundles, Pan Docs and the oracle build live only there.
main=$(dirname "$(git -C "$kit" rev-parse --path-format=absolute --git-common-dir)")
name=$plan-$role
dir=$HOME/rederive/$name
oracle=$main/target/oracle/debug/examples/obs_trace
evidence=$HOME/.cache/slopgb-evidence

[ -e "$dir" ] && die "$dir exists; remove it first"
[ -x "$oracle" ] || die "no oracle binary at $oracle (docs/rederivation/README.md, The oracle)"
if [ -z "${PROMPT_FILE:-}" ]; then
    [ -f "$main/docs/rederivation/$plan.md" ] || die "no plan docs/rederivation/$plan.md"
fi

mkdir -p "$HOME/rederive"
git clone --quiet --depth 1 --branch "$branch" "file://$main" "$dir"

for b in game-boy-test-roms-v7.0 mts-20240926-1737-443f6e1; do
    cp -a --reflink=auto "$main/test-roms/$b" "$dir/test-roms/"
done
cp -a --reflink=auto "$main/docs/reference/pandocs" "$dir/docs/reference/"

mkdir -p "$HOME/.cache/slopgb-oracle"
# Copying over a running oracle fails (text file busy); skip when unchanged.
cmp -s "$oracle" "$HOME/.cache/slopgb-oracle/obs_trace" ||
    cp "$oracle" "$HOME/.cache/slopgb-oracle/obs_trace"

(cd "$dir" && cargo fetch --locked --quiet)

# The session's own settings: the clone's local file, plus a copy outside the
# clone for --settings, which the session's sandbox cannot write.
mkdir -p "$dir/.claude"
cp "$kit/settings.json" "$dir/.claude/settings.local.json"
cp "$kit/settings.json" "$dir.settings.json"
# A fresh temp root: the sandbox hides /tmp except the session's temp dir,
# which would otherwise be the shared /tmp/claude-<uid> holding other
# sessions' files. It must be short, or the sandbox falls back to the shared
# one.
tmp=$(mktemp -d /tmp/rd-XXXXXX)

# External evidence the plans cite and the tree does not vendor. Pinned where
# the source has a commit; gbctr is published unversioned, so its hash is
# recorded on first fetch.
mkdir -p "$evidence"
fetch() { # fetch <file> <url>
    [ -f "$evidence/$1" ] && return
    curl -fsSL -o "$evidence/$1.part" "$2"
    mv "$evidence/$1.part" "$evidence/$1"
    (cd "$evidence" && sha256sum "$1" >>SHA256SUMS)
}
fetch gbctr.pdf https://gekkio.fi/files/gb-docs/gbctr.pdf
schem=https://raw.githubusercontent.com/Gekkio/gb-schematics/032eb9c2578125b157ab88048113b2d52663b819
fetch DMG-CPU-06.pdf "$schem/DMG-CPU-06/schematic/DMG-CPU-06.pdf"
fetch MGB-xCPU.pdf "$schem/MGB-xCPU/schematic/MGB-xCPU.pdf"
fetch SGB-R-xx_SGB-N-xx.pdf "$schem/SGB-R-xx_SGB-N-xx/schematic/SGB-R-xx_SGB-N-xx.pdf"
furrtek=dd70d93d6da3d903fb0d655934983708668d1c92
if [ ! -d "$evidence/DMG-CPU-Inside" ]; then
    git init --quiet "$evidence/DMG-CPU-Inside"
    git -C "$evidence/DMG-CPU-Inside" fetch --quiet --depth 1 \
        https://github.com/furrtek/DMG-CPU-Inside "$furrtek"
    git -C "$evidence/DMG-CPU-Inside" checkout --quiet FETCH_HEAD
fi

prompt=$dir.prompt.md
{
    common_rules
    echo
    if [ -n "${PROMPT_FILE:-}" ]; then
        cat "$PROMPT_FILE"
    else
        "${role}_role"
        echo
        echo "## The plan's clean-room section (docs/rederivation/<plan>.md)"
        echo
        awk '/^## Clean-room procedure/ {on = 1; next} on && /^## / {exit} on' \
            "$main/docs/rederivation/$plan.md"
    fi
} | sed "s|<plan>|$plan|g" >"$prompt"

model=opus
echo "Clean room ready: $dir (branch $branch, $(git -C "$dir" rev-parse --short HEAD))"
echo "Start the $role session with:"
echo
echo "cd $dir && CLAUDE_CODE_TMPDIR=$tmp claude -p --model $model --settings $dir.settings.json --permission-mode acceptEdits --strict-mcp-config \"\$(cat $prompt)\""
