// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Licence hygiene for the rederivation (`docs/rederivation/README.md`).
//!
//! `provenance_allowlist_is_exact`: walks the workspace like
//! `tests/source_size.rs` and finds the upstream markers in every text file:
//! file names and private identifiers of gambatte, SameBoy, bsnes, Blargg's
//! `snes_spc` and mooneye-gb ([`MARKERS`]). Test-ROM names and the emulators'
//! names are not markers. `docs/rederivation/` and `THIRD_PARTY_LICENSES.md`
//! (which name the upstreams by design) and this test's own files are not
//! searched. Every file with a marker must be listed in `provenance.allow`
//! with exactly the upstreams it names and the plan that removes them, and
//! every listed file must still have them, so a plan that lands shrinks the
//! list and a new marker fails.
//!
//! `spdx_headers_are_uniform`: every Rust file and shell script carries the
//! workspace's SPDX header with [`LICENSE`], bar [`SPDX_EXCEPTIONS`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The workspace licence, as every SPDX header names it.
const LICENSE: &str = "GPL-2.0-only";

/// Tracked sources of a header-carrying type without the header, and why.
const SPDX_EXCEPTIONS: &[(&str, &str)] = &[(
    ".claude/skills/rom-disasm-gaps/reference/mapdump.rs",
    "a skill's reference snippet, not built",
)];

/// Directories never walked: build output, VCS state, agent worktrees, and
/// the gitignored download or vendored trees (as `tests/doc_symbols.rs`).
const SKIP_DIRS: &[&str] = &[
    "target",
    ".git",
    ".claude/worktrees",
    "test-roms-src",
    "scratchpad",
    "plugins",
    "bootroms",
    "__pycache__",
    "docs/reference/pandocs",
];

/// Paths the provenance search leaves out.
const NOT_SEARCHED: &[&str] = &[
    "docs/rederivation/",
    "THIRD_PARTY_LICENSES.md",
    "crates/slopgb-core/tests/provenance.rs",
    "crates/slopgb-core/tests/provenance.allow",
];

/// Where a marker's text must sit in a line.
#[derive(Clone, Copy)]
enum Fit {
    /// Anywhere.
    Anywhere,
    /// Starting a name: not after `[A-Za-z0-9_.]`.
    Start,
    /// Starting a name, then a lowercase letter (`GB_cpu_run`).
    StartLower,
    /// Starting a name, then an uppercase letter (`instructionDivide`).
    StartUpper,
    /// A whole name or file name: not after `[A-Za-z0-9_.]`, not before
    /// `[A-Za-z0-9_]`. The `.` keeps a field path such as `l.memory.h` from
    /// reading as a file name.
    Whole,
}

use Fit::{Anywhere, Start, StartLower, StartUpper, Whole};

/// `(upstream, text, fit)`. The gambatte set is the relicense gate's search
/// (`docs/rederivation/README.md` "Relicense").
const MARKERS: &[(&str, &str, Fit)] = &[
    ("gambatte", "ioamhram_", Anywhere),
    ("gambatte", "oamDma", Anywhere),
    ("gambatte", "OamDmaSrc", Anywhere),
    ("gambatte", "OamDmaConflictMap", Anywhere),
    ("gambatte", "OamDmaUpdate", Anywhere),
    ("gambatte", "dmaSource_", Anywhere),
    ("gambatte", "dmaDestination_", Anywhere),
    ("gambatte", "gdmaReqFlagged", Anywhere),
    ("gambatte", "memevent_", Anywhere),
    ("gambatte", "intevent_", Anywhere),
    ("gambatte", "intreq_", Anywhere),
    ("gambatte", "lcd_.", Anywhere),
    ("gambatte", "psg_.", Anywhere),
    ("gambatte", "flagHdmaReq", Anywhere),
    ("gambatte", "flagGdmaReq", Anywhere),
    ("gambatte", "hdmaIsEnabled", Anywhere),
    ("gambatte", "enableHdma", Anywhere),
    ("gambatte", "disableHdma", Anywhere),
    ("gambatte", "lcdcChange", Anywhere),
    ("gambatte", "haltHdmaState_", Anywhere),
    ("gambatte", "hdma_requested", Anywhere),
    ("gambatte", "ackDmaReq", Anywhere),
    ("gambatte", "rdisabledRam", Anywhere),
    ("gambatte", "OamReader", Anywhere),
    ("gambatte", "agbFlag_", Anywhere),
    ("gambatte", "Memory::stop", Anywhere),
    ("gambatte", "Memory::halt", Anywhere),
    ("gambatte", "Memory::event", Anywhere),
    ("gambatte", "Memory::ackIrq", Anywhere),
    ("gambatte", "nontrivial_", Anywhere),
    ("gambatte", "updateTimaIrq", Anywhere),
    ("gambatte", "updateSerial", Anywhere),
    ("gambatte", "predictedNextM0Time", Anywhere),
    ("gambatte", "m0Time", Anywhere),
    ("gambatte", "cgbpAccessible", Anywhere),
    ("gambatte", "isHdmaPeriod", Anywhere),
    ("gambatte", "plotPixel", Anywhere),
    ("gambatte", "M3Start", Anywhere),
    ("gambatte", "M2_Ly0", Anywhere),
    ("gambatte", "winYPos", Anywhere),
    ("gambatte", "lcdcWinEn", Anywhere),
    ("gambatte", "handleWinDrawStartReq", Anywhere),
    ("gambatte", "win_draw_start", Anywhere),
    ("gambatte", "LoadSprites", Anywhere),
    ("gambatte", "mstat_irq", Anywhere),
    ("gambatte", "LycIrq", Anywhere),
    ("gambatte", "PSG::", Anywhere),
    ("gambatte", "cgbObjpDump", Anywhere),
    ("gambatte", "setInitialAgbWram", Anywhere),
    ("gambatte", "setInitialVram", Anywhere),
    ("gambatte", "gbcToRgb32", Anywhere),
    ("gambatte", "tileFromChar", Anywhere),
    ("gambatte", "testrunner", Anywhere),
    ("gambatte", "memptrs", Anywhere),
    ("gambatte", "initstate", Anywhere),
    ("gambatte", "mem_dumps", Anywhere),
    ("gambatte", "next_m0_time", Anywhere),
    ("gambatte", "sprite_mapper", Anywhere),
    ("gambatte", "memory.cpp", Whole),
    ("gambatte", "memory.h", Whole),
    ("gambatte", "video.cpp", Whole),
    ("gambatte", "video.h", Whole),
    ("gambatte", "ppu.cpp", Whole),
    ("gambatte", "ppu.h", Whole),
    ("gambatte", "sound.cpp", Whole),
    ("gambatte", "sound.h", Whole),
    ("SameBoy", "GB_", StartLower),
    ("SameBoy", "GB_MODEL_", Start),
    ("SameBoy", "GB_CONFLICT_", Start),
    ("SameBoy", "GB_IO_", Start),
    ("SameBoy", "GB_FETCHER_", Start),
    ("SameBoy", "GB_FRAMESKIP_", Start),
    ("SameBoy", "GB_SQUARE_", Start),
    ("SameBoy", "GB_STAT_update", Start),
    ("SameBoy", "GB_SLEEP", Start),
    ("SameBoy", "GB_BATCHABLE_STATE_MACHINE", Start),
    ("SameBoy", "display.c", Whole),
    ("SameBoy", "display.h", Whole),
    ("SameBoy", "sm83_cpu.c", Whole),
    ("SameBoy", "apu.c", Whole),
    ("SameBoy", "apu.h", Whole),
    ("SameBoy", "sgb.c", Whole),
    ("SameBoy", "memory.c", Whole),
    ("SameBoy", "timing.c", Whole),
    ("SameBoy", "timing.h", Whole),
    ("SameBoy", "gb.c", Whole),
    ("SameBoy", "gb.h", Whole),
    ("SameBoy", "mbc.c", Whole),
    ("SameBoy", "wy_check", Whole),
    ("SameBoy", "check_window", Whole),
    ("SameBoy", "render_pixel_if_possible", Whole),
    ("SameBoy", "x_for_object_match", Whole),
    ("SameBoy", "during_object_fetch", Whole),
    ("SameBoy", "mode_for_interrupt", Whole),
    ("SameBoy", "trigger_sweep_calculation", Whole),
    ("SameBoy", "nrx2_glitch", Whole),
    ("SameBoy", "during_div_write", Whole),
    ("SameBoy", "pcm_mask", Whole),
    ("SameBoy", "data_for_sel_glitch", Whole),
    ("SameBoy", "hdma_on_hblank", Whole),
    ("SameBoy", "effective_screen_buffer", Whole),
    ("SameBoy", "get_object_line_address", Whole),
    ("SameBoy", "leave_stop_mode", Whole),
    ("SameBoy", "wave_form_just_read", Whole),
    ("SameBoy", "square_sweep_disable_stepping", Whole),
    ("SameBoy", "vram_transfer_countdown", Whole),
    ("SameBoy", "render_jingle", Whole),
    ("mooneye-gb", "prefetch_next", Whole),
    ("snes_spc", "SPC_DSP", Anywhere),
    ("snes_spc", "snes_spc", Anywhere),
    ("snes_spc", "counter_rates", Whole),
    ("snes_spc", "counter_offsets", Whole),
    ("snes_spc", "new_kon", Whole),
    ("bsnes", "instruction", StartUpper),
    ("bsnes", "algorithm", StartUpper),
    ("bsnes", "SMP::", Anywhere),
];

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Does `text` occur in `line` with `fit`?
fn occurs(line: &str, text: &str, fit: Fit) -> bool {
    line.match_indices(text).any(|(i, _)| {
        let before = line[..i].chars().next_back();
        let after = line[i + text.len()..].chars().next();
        let starts = before.is_none_or(|c| !is_name_char(c) && c != '.');
        match fit {
            Anywhere => true,
            Start => starts,
            StartLower => starts && after.is_some_and(|c| c.is_ascii_lowercase()),
            StartUpper => starts && after.is_some_and(|c| c.is_ascii_uppercase()),
            Whole => starts && after.is_none_or(|c| !is_name_char(c)),
        }
    })
}

/// The upstreams whose markers `src` carries.
fn upstreams(src: &str) -> BTreeSet<&'static str> {
    let mut found = BTreeSet::new();
    for line in src.lines() {
        for &(from, text, fit) in MARKERS {
            if !found.contains(from) && occurs(line, text, fit) {
                found.insert(from);
            }
        }
    }
    found
}

fn root() -> &'static Path {
    // CARGO_MANIFEST_DIR = <repo>/crates/slopgb-core → up two → <repo>.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
}

/// Every text file of the workspace as `(repo-relative path, contents)`.
fn text_files() -> Vec<(String, String)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            let rel = p
                .strip_prefix(root)
                .expect("walked path under root")
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                let name = e.file_name();
                let skip = SKIP_DIRS
                    .iter()
                    .any(|s| *s == rel || name.to_str() == Some(s))
                    // The ROM bundles unpack into test-roms/<bundle>/.
                    || rel.starts_with("test-roms/");
                if !skip {
                    walk(root, &p, out);
                }
            } else if ft.is_file()
                && let Ok(src) = std::fs::read_to_string(&p)
            {
                out.push((rel, src));
            }
        }
    }
    let mut out = Vec::new();
    walk(root(), root(), &mut out);
    out.sort();
    assert!(
        out.iter()
            .any(|(p, _)| p == "crates/slopgb-core/src/lib.rs"),
        "walked {} files from {} — wrong root?",
        out.len(),
        root().display()
    );
    out
}

/// `provenance.allow`: `<path> <upstream>[,<upstream>] <plan>[,<plan>]`.
fn allowlist() -> BTreeMap<&'static str, (BTreeSet<&'static str>, Vec<&'static str>)> {
    let mut out = BTreeMap::new();
    for line in include_str!("provenance.allow").lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let [path, from, plans] = line.split_whitespace().collect::<Vec<_>>()[..] else {
            panic!("provenance.allow: `{line}` is not `<path> <upstreams> <plans>`");
        };
        let prev = out.insert(
            path,
            (from.split(',').collect(), plans.split(',').collect()),
        );
        assert!(prev.is_none(), "provenance.allow lists {path} twice");
    }
    out
}

#[test]
fn provenance_allowlist_is_exact() {
    let allow = allowlist();
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    for (path, src) in text_files() {
        if NOT_SEARCHED.iter().any(|n| path.starts_with(n)) {
            continue;
        }
        let found = upstreams(&src);
        match allow.get(path.as_str()) {
            Some((listed, plans)) => {
                seen.insert(path.clone());
                // Preparation and the comment scrub remove markers before the
                // code is replaced, so fewer is fine while a plan is open.
                let landed = plans.iter().all(|p| plan_landed(p));
                if !found.is_subset(listed) {
                    problems.push(format!(
                        "  {path}: listed {}, has {} — update its entry",
                        join(listed),
                        join(&found)
                    ));
                } else if landed && found.is_empty() {
                    problems.push(format!(
                        "  {path}: no marker left and its plans have landed — delete its entry"
                    ));
                } else if landed && *listed != found {
                    problems.push(format!(
                        "  {path}: listed {}, has {} and its plans have landed — update its entry",
                        join(listed),
                        join(&found)
                    ));
                }
            }
            None if !found.is_empty() => problems.push(format!(
                "  {path}: not listed, has {} — remove the upstream names, or add \
                 `{path} {} <plan>`",
                join(&found),
                join(&found)
            )),
            None => {}
        }
    }
    for (path, (_, plans)) in &allow {
        if !seen.contains(*path) {
            problems.push(format!("  {path}: listed but missing — delete its entry"));
        }
        for plan in plans {
            if !root()
                .join(format!("docs/rederivation/{plan}.md"))
                .is_file()
            {
                problems.push(format!("  {path}: no plan docs/rederivation/{plan}.md"));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "tests/provenance.allow is out of date:\n{}",
        problems.join("\n")
    );
}

/// A plan has landed once its doc carries a `## Status (<date>): replaced`
/// heading, the line its merge adds.
fn plan_landed(plan: &str) -> bool {
    std::fs::read_to_string(root().join(format!("docs/rederivation/{plan}.md"))).is_ok_and(|doc| {
        doc.lines()
            .any(|l| l.starts_with("## Status") && l.contains("replaced"))
    })
}

fn join(set: &BTreeSet<&str>) -> String {
    set.iter().copied().collect::<Vec<_>>().join(",")
}

#[test]
fn spdx_headers_are_uniform() {
    let want = format!("SPDX-License-Identifier: {LICENSE}");
    let mut bad = Vec::new();
    for (path, src) in text_files() {
        let mut lines = src.lines();
        let header = if path.ends_with(".rs") {
            lines.next().and_then(|l| l.strip_prefix("// "))
        } else if src.starts_with("#!") && src.lines().next().is_some_and(|l| l.ends_with("sh")) {
            lines.nth(1).and_then(|l| l.strip_prefix("# "))
        } else {
            continue;
        };
        let excepted = SPDX_EXCEPTIONS.iter().any(|(p, _)| *p == path);
        if (header == Some(want.as_str())) == excepted {
            bad.push(format!("  {path}: {}", header.unwrap_or("<no header>")));
        }
    }
    assert!(
        bad.is_empty(),
        "every Rust file and shell script starts with `{want}` (a shell script on \
         the line after its `#!`), bar SPDX_EXCEPTIONS (an exception that has the \
         header is listed here too — drop it):\n{}",
        bad.join("\n")
    );
}

#[test]
fn markers_fit_names_not_neighbours() {
    assert!(occurs("see `GB_cpu_run`", "GB_", StartLower));
    assert!(!occurs("const GB_GAIN: f32", "GB_", StartLower));
    assert!(!occurs("SLOPGB_cpu", "GB_", StartLower));
    assert!(occurs("libgambatte/src/memory.h", "memory.h", Whole));
    assert!(!occurs("(l.memory.h / lh)", "memory.h", Whole));
    assert!(!occurs("video.html", "video.h", Whole));
    assert!(occurs("fn wy_check(&mut self)", "wy_check", Whole));
    assert!(!occurs("self.wy_check_lag", "wy_check", Whole));
    assert!(!occurs(
        "channel_1_restart_nrx2_glitch.gb",
        "nrx2_glitch",
        Whole
    ));
    assert!(occurs(
        "bsnes `instructionDivide`",
        "instruction",
        StartUpper
    ));
    assert!(!occurs("instructions", "instruction", StartUpper));
}
