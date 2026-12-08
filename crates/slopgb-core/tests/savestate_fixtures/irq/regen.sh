#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-only
# Copyright (C) 2026 Richard Moch
#
# Regenerate this directory's fixtures (README.md): for each build label below
# that a scenario in fixture.rs lists, extract that commit's core (git archive,
# no worktree), build mkstate.rs + fixture.rs + search.rs against it as an
# example and run it with the label. Each label gets its own tree and
# CARGO_TARGET_DIR under WORK (default /tmp/slopgb-state-scen), so labels run
# in parallel; delete WORK after.
#
#   crates/slopgb-core/tests/savestate_fixtures/<plan>/regen.sh [label [scenario...]]
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
work=${WORK:-/tmp/slopgb-state-scen}
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.97.0}

# label  commit: the last commit writing that version (the save-state doc's
# version table), as ../regen.sh names them.
builds=$(cat <<'EOT'
v01  fc83c952
v04  64defa29
v13  f6159046~1
v15  d4b10eab~1
v18  b0a85ad3~1
v24  36c0e5e6~1
v27  6c266f90~1
v28  26e38286~1
v30  fd9483d4~1
v35  ae416de7
v36  1cd500b3
v37  c7b54de9
EOT
)

run() {
    local label=$1 commit=$2
    shift 2
    local d=$work/$label
    # A tree already extracted from this commit is reused with its build.
    if [ "$(cat "$d/commit" 2>/dev/null)" != "$commit" ]; then
        mkdir -p "$d/src"
        rm -rf "$d/src/crates"
        local paths=(crates/slopgb-core)
        if git -C "$repo" cat-file -e "$commit:crates/slopgb-snes-apu" 2>/dev/null; then
            paths+=(crates/slopgb-snes-apu)
        fi
        # -m: fresh mtimes, else cargo takes the older commit's sources as built.
        git -C "$repo" archive "$commit" "${paths[@]}" | tar -xm -C "$d/src"
        sed -n '/^\[workspace\]/,/^opt-level/p' "$here/../regen.sh" > "$d/src/Cargo.toml"
        echo "$commit" > "$d/commit"
    fi
    mkdir -p "$d/src/crates/slopgb-core/examples"
    cp "$here/mkstate.rs" "$here/fixture.rs" "$here/search.rs" "$d/src/crates/slopgb-core/examples/"
    (cd "$d/src" && CARGO_TARGET_DIR=$d/target cargo run --offline -q -p slopgb-core \
        --example mkstate -- "$label" "$here" "$@")
}

if [ $# -gt 0 ]; then
    label=$1
    shift
    run "$label" "$(echo "$builds" | awk -v l="$label" '$1 == l { print $2 }')" "$@"
else
    echo "$builds" | while read -r label commit; do
        grep -q "\"$label\"" "$here/fixture.rs" && run "$label" "$commit"
    done
fi
