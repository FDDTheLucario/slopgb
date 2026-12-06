// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Repo hygiene guard: enforce the project's file-size caps (CLAUDE.md "No
//! god files"): 1000 lines for code, 2000 for test-only files (see
//! [`is_test_file`]), whose long case tables stay cohesive and still fit one
//! 2000-line read. Walks the whole workspace source + test tree and fails
//! listing every file over its cap, so a silently-growing god file blocks the
//! test run instead of waiting for a human to notice. Mirrors the mooneye
//! coverage-guard philosophy: a rule the repo states should be
//! machine-checked, not review-checked. The pre-commit hook adds the soft
//! signal at 80% of each cap.

use std::path::{Path, PathBuf};

/// The god-file ceiling for code. A file may sit at the cap; exceeding it
/// fails.
const LIMIT: usize = 1000;

/// The ceiling for test-only files.
const TEST_LIMIT: usize = 2000;

/// A test-only file: an integration test under a crate's `tests/`, an
/// externalized `*_tests.rs` module, or a category module inside a
/// `*_tests/` directory.
fn is_test_file(p: &Path) -> bool {
    let stem_is_tests = p
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with("_tests"));
    stem_is_tests
        || p.parent().is_some_and(|dir| {
            dir.components().any(|c| {
                c.as_os_str()
                    .to_str()
                    .is_some_and(|c| c == "tests" || c.ends_with("_tests"))
            })
        })
}

fn limit_for(p: &Path) -> usize {
    if is_test_file(p) { TEST_LIMIT } else { LIMIT }
}

/// Collect every `.rs` under `dir`, skipping `target/` build dirs.
fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn every_rs_file_under_the_god_file_cap() {
    // CARGO_MANIFEST_DIR = <repo>/crates/slopgb-core → up two → <repo>.
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .join("crates");
    let mut files = Vec::new();
    rs_files(&crates, &mut files);
    assert!(
        !files.is_empty(),
        "walked no .rs files under {} — wrong root?",
        crates.display()
    );

    let mut over: Vec<(usize, PathBuf)> = files
        .into_iter()
        .filter_map(|p| {
            // The licence header is not code: skip the leading `//` comment
            // block so a two-line SPDX notice does not eat a file's budget.
            let src = std::fs::read_to_string(&p).ok()?;
            let mut body = src
                .lines()
                .skip_while(|l| l.starts_with("// SPDX-") || l.starts_with("// Copyright"));
            // …and the blank line that separates the header from the code.
            let mut n = body.clone().count();
            if body.next() == Some("") {
                n -= 1;
            }
            (n > limit_for(&p)).then_some((n, p))
        })
        .collect();
    over.sort_by_key(|b| std::cmp::Reverse(b.0));

    assert!(
        over.is_empty(),
        "{} file(s) exceed the god-file cap ({LIMIT} lines, {TEST_LIMIT} for test \
         files; CLAUDE.md \"No god files\" — split into cohesive submodules / \
         externalize tests):\n{}",
        over.len(),
        over.iter()
            .map(|(n, p)| format!("  {n:>5} / {}  {}", limit_for(p), p.display()))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

#[test]
fn test_files_get_the_test_cap() {
    for p in [
        "crates/slopgb-core/tests/gbtr/harness.rs",
        "crates/slopgb-core/src/ppu/mod_tests.rs",
        "crates/slopgb-core/src/ppu/render_tests/sprite.rs",
    ] {
        assert_eq!(limit_for(Path::new(p)), TEST_LIMIT, "{p}");
    }
    for p in [
        "crates/slopgb-core/src/ppu/render.rs",
        "crates/slopgb-core/src/lib.rs",
        "crates/slopgb-core/examples/probe_iotrace.rs",
        "crates/slopgb/src/tests_helper.rs",
    ] {
        assert_eq!(limit_for(Path::new(p)), LIMIT, "{p}");
    }
}
