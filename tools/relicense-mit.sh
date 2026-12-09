#!/bin/sh
# SPDX-License-Identifier: MIT
# The mechanical half of the GPL-2.0-only -> MIT relicense: SPDX headers and
# licence fields. Idempotent; run from the repo root. Text (LICENSE, docs,
# CLAUDE.md rules, the provenance test's constant) is committed by hand.
set -eu
cd "$(git rev-parse --show-toplevel)"

# Header lines only (`// ` or `# ` comments), so prose that quotes the
# identifier is left alone.
git ls-files -z | xargs -0 grep -lIE '^(//|#) SPDX-License-Identifier: GPL-2\.0-only$' 2>/dev/null |
	xargs -r sed -i -E 's/^(\/\/|#) SPDX-License-Identifier: GPL-2\.0-only$/\1 SPDX-License-Identifier: MIT/'

# `license = "GPL-2.0-only"` in manifests and in regen.sh's generated manifest.
git ls-files -z -- '*Cargo.toml' '*regen.sh' | xargs -0 grep -lE '^license = "GPL-2\.0-only"' 2>/dev/null |
	xargs -r sed -i -E 's/^license = "GPL-2\.0-only"/license = "MIT"/'

left=$(git ls-files -z | xargs -0 grep -nIE '^(//|#) SPDX-License-Identifier: GPL|^license = "GPL' 2>/dev/null || true)
if [ -n "$left" ]; then
	echo "relicense-mit: GPL headers or licence fields remain:" >&2
	echo "$left" >&2
	exit 1
fi
echo "relicense-mit: done"
