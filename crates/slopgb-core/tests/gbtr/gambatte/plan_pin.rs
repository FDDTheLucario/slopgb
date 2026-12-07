// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The plan pin: every case the matrix plans over `gambatte/`, as one hash.

use super::*;
use crate::golden::{FNV_OFFSET, fnv1a};

/// FNV-1a of the sorted plan lines, then the per-kind case counts.
const PINNED_PLAN: (u64, [usize; 4]) = (0x7e45_9ee4_17f3_a2b3, [4674, 361, 220, 4]);

/// One planned case as `key | kind | expectation`; hex values upper-cased
/// (the comparison ignores case).
fn plan_line(key: &str, check: &Check) -> (usize, String) {
    let (kind, name, value) = match check {
        Check::Hex(h) => (0, "hex", h.to_ascii_uppercase()),
        Check::Png(suffix) => (1, "png", (*suffix).to_owned()),
        Check::Audio(sound) => (2, "audio", u8::from(*sound).to_string()),
        Check::Blank => (3, "blank", String::new()),
    };
    (kind, format!("{key} | {name} | {value}"))
}

/// Every planned case of the suite: the sorted plan lines and the counts of
/// hex, png, audio and blank cases.
fn plan(root: &Path) -> (Vec<String>, [usize; 4]) {
    let mut lines = Vec::new();
    let mut counts = [0; 4];
    for rom_path in suite_roms(root) {
        let rel = harness::rel_unix(root, &rom_path);
        for (model, check) in rom_cases(&rom_path) {
            let (kind, line) = plan_line(&harness::case_key(&rel, model), &check);
            counts[kind] += 1;
            lines.push(line);
        }
    }
    lines.sort();
    (lines, counts)
}

/// The planned case set must not move: a planner change or a bundle change
/// that adds, drops or re-reads a case fails here. `SLOPGB_GAMBATTE_PLAN=<path>`
/// writes the plan lines to `<path>` for a diff.
#[test]
fn gambatte_plan_is_pinned() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "gambatte_plan_is_pinned",
            "game-boy-test-roms collection not present",
        );
        return;
    };
    let (lines, counts) = plan(&root);
    if let Ok(out) = std::env::var("SLOPGB_GAMBATTE_PLAN") {
        std::fs::write(&out, lines.join("\n") + "\n").unwrap_or_else(|e| panic!("{out}: {e}"));
    }
    let hash = lines
        .iter()
        .fold(FNV_OFFSET, |h, l| fnv1a(fnv1a(h, l.as_bytes()), b"\n"));
    assert_eq!(
        (hash, counts),
        PINNED_PLAN,
        "gambatte plan drifted: got ({hash:#018x}, {counts:?})"
    );
}
