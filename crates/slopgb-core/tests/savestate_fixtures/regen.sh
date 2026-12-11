#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (C) 2026 Richard Moch
#
# Regenerate the historical save-state fixtures: for each `label commit models`
# line below, extract that commit's core (git archive, no worktree), build
# `mkstate.rs` against it and record `<label>-<model>.{slz,txt}` here.
#
#   crates/slopgb-core/tests/savestate_fixtures/regen.sh [label...]
#
# With no labels every line is regenerated. WORK (default /tmp/slopgb-state-hist)
# holds the extracted sources and one shared CARGO_TARGET_DIR; delete it after.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
work=${WORK:-/tmp/slopgb-state-hist}
export CARGO_TARGET_DIR=$work/target
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.97.0}
mkdir -p "$work/src"

# label  commit    models. Each commit is the last one that wrote that layout
# (docs/ui-state/save-states-and-link.md § Format versions).
versions=$(cat <<'EOF'
v01  fc83c952  dmg cgb
v02f 855b650b  dmg cgb
v02  f2ec2947  dmg cgb
v03  ef5ece70  dmg cgb
v04  64defa29  dmg cgb sgb
v05  51f635fc  dmg cgb
v06  261203b7  dmg cgb
v07  d2f453b1  dmg cgb sgb
v08  708a2002  dmg cgb
v09  95729dc0  dmg cgb sgb
v10  cf525aab  dmg cgb sgb
v11  049634e8~1 dmg cgb
v12  529015e5~1 dmg cgb
v13  f6159046~1 dmg cgb
v14  642b8611~1 dmg cgb
v15  d4b10eab~1 dmg cgb
v16  1ae91f1b~1 dmg cgb
v17  8f729584~1 dmg cgb
v18  b0a85ad3~1 dmg cgb
v19  c8403fb8~1 dmg cgb
v20  e3f31223~1 dmg cgb
v21  eda73bb4~1 dmg cgb
v22  3906dc69~1 dmg cgb
v23  e50f5360~1 dmg cgb
v24  36c0e5e6~1 dmg cgb
v25  b48c24f2~1 dmg cgb
v26  8e2a4698~1 dmg cgb
v27  6c266f90~1 dmg cgb
v28  26e38286~1 dmg cgb
v29  02e99331~1 dmg cgb
v30  fd9483d4~1 dmg cgb
v31  2c4a54af~1 dmg cgb
v32  48898c65~1 dmg cgb
v33  163f0fea   dmg cgb
v34  6c9febf1   dmg cgb
v35  ae416de7   dmg cgb
v36  1cd500b3   dmg cgb
v37  cd4beeb4   dmg cgb
v38  92718864   dmg cgb
v39  340ab322   dmg cgb
v40  3da35975   dmg cgb
v41  e7716774   dmg cgb
v42  49cb27ab   dmg cgb
v43  90153e81   dmg cgb
EOF
)

cat > "$work/src/Cargo.toml" <<'EOF'
[workspace]
resolver = "3"
members = ["crates/slopgb-core"]

[workspace.package]
version = "0.1.0"
edition = "2024"
rust-version = "1.85"
license = "MIT"
repository = "https://github.com/FDDTheLucario/slopgb"

[workspace.lints.rust]
unsafe_code = "forbid"

[workspace.lints.clippy]
too_many_lines = "warn"

[profile.dev.package.slopgb-core]
opt-level = 2
EOF

echo "$versions" | while read -r label commit models; do
    if [ $# -gt 0 ] && [[ " $* " != *" $label "* ]]; then
        continue
    fi
    rm -rf "$work/src/crates"
    paths=(crates/slopgb-core)
    if git -C "$repo" cat-file -e "$commit:crates/slopgb-snes-apu" 2>/dev/null; then
        paths+=(crates/slopgb-snes-apu)
    fi
    # -m: fresh mtimes, else cargo takes the older commit's sources as built.
    git -C "$repo" archive "$commit" "${paths[@]}" | tar -xm -C "$work/src"
    mkdir -p "$work/src/crates/slopgb-core/examples"
    cp "$here/mkstate.rs" "$here/fixture.rs" "$work/src/crates/slopgb-core/examples/"
    for model in $models; do
        echo "== $label ($commit) $model"
        (cd "$work/src" && cargo run --offline -q -p slopgb-core --example mkstate -- \
            "$model" "$here/$label-$model")
    done
done
