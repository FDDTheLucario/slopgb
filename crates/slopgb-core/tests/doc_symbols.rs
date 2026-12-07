// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Repo hygiene guard: every code reference in the docs must name something
//! that exists. Scans `docs/**/*.md` and every `CLAUDE.md` / `README.md` for
//! inline-code spans that look like code (`Type::item`, `fn_name()`,
//! `snake_case_name`, `SCREAMING_NAME`, `CamelCase`, `path/to/file.rs`) and for
//! relative Markdown links, and fails listing each one the tree no longer
//! has. Identifiers are looked up as whole words in the workspace's source,
//! manifests and scripts; paths against the files on disk.
//!
//! Comments count as source: the test-ROM and SameBoy / gambatte names that
//! code comments cite pass that way, and so does a removed name a stale code
//! comment still carries. Keep code comments fresh (CLAUDE.md) and this
//! catches the rest.
//!
//! Fenced code blocks and spans with whitespace (commands, expressions) are
//! not checked, nor are snake-case names shaped like test-ROM names (a
//! `_<digits>` / `_ds` / `_a`-`_f` suffix, or `scx<N>`, `dmg08`, `cgb04c`).
//! Names that are real but not in this tree (SameBoy / gambatte source, test
//! ROMs, JSON fields, external tools) go in `doc_symbols.allow`, one per
//! line, grouped under a comment that gives the reason.
//!
//! Run: `cargo test -p slopgb-core --test doc_symbols`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Directories never walked: build output, VCS state, agent worktrees, and
/// the gitignored download or vendored trees (ROM bundles, test-ROM sources,
/// the Pan Docs clone, staged plugins, user boot ROMs).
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

/// Extensions whose words count as code.
const CODE_EXTS: &[&str] = &[
    "rs", "toml", "sh", "py", "c", "h", "s", "asm", "inc", "wat", "yml", "yaml", "json", "ld",
    "slp",
];

/// Extensions a backticked file path must carry to be checked; anything else
/// (ROM images, photos, asm in the external ROM bundles) lives outside the tree.
const PATH_EXTS: &[&str] = &["rs", "md", "toml", "sh", "py", "txt", "tsv"];

/// Top-level dirs that mark an extensionless backticked path as in-tree.
const TREE_ROOTS: &[&str] = &["crates/", "docs/", "xtask/", "boot/", "roms/", ".githooks/"];

struct Tree {
    root: PathBuf,
    /// Every walked file and directory, repo-relative with `/` separators.
    paths: HashSet<String>,
    /// Every identifier-shaped word in a code file.
    words: HashSet<String>,
    docs: Vec<String>,
}

fn walk(tree: &mut Tree, dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let rel = rel(&tree.root, &p);
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            let name = e.file_name();
            let skip = SKIP_DIRS
                .iter()
                .any(|s| *s == rel || name.to_str() == Some(s))
                // The ROM bundles unpack into test-roms/<bundle>/.
                || rel.starts_with("test-roms/");
            if !skip {
                tree.paths.insert(rel);
                walk(tree, &p);
            }
            continue;
        }
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if (CODE_EXTS.contains(&ext) || rel.starts_with(".githooks/"))
            && let Ok(src) = std::fs::read_to_string(&p)
        {
            tree.words.extend(idents(&src).map(str::to_owned));
        }
        if ext == "md" && (rel.starts_with("docs/") || name == "CLAUDE.md" || name == "README.md") {
            tree.docs.push(rel.clone());
        }
        tree.paths.insert(rel);
    }
}

fn rel(root: &Path, p: &Path) -> String {
    let r = p.strip_prefix(root).expect("walked path under root");
    r.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Identifier-shaped words: `[A-Za-z_][A-Za-z0-9_]*`.
fn idents(src: &str) -> impl Iterator<Item = &str> {
    src.split(|c: char| !is_ident_char(c))
        .filter(|w| w.chars().next().is_some_and(|c| !c.is_ascii_digit()))
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_ident_char) && !s.starts_with(|c: char| c.is_ascii_digit())
}

/// `a/{b,c_d}.rs` → `a/b.rs`, `a/c_d.rs`.
fn expand_braces(s: &str) -> Vec<String> {
    let (Some(open), Some(close)) = (s.find('{'), s.find('}')) else {
        return vec![s.to_owned()];
    };
    if close < open {
        return vec![s.to_owned()];
    }
    s[open + 1..close]
        .split(',')
        .flat_map(|alt| expand_braces(&format!("{}{alt}{}", &s[..open], &s[close + 1..])))
        .collect()
}

/// A snake-case name shaped like a test ROM rather than a Rust item.
fn rom_shaped(seg: &str) -> bool {
    let tail = seg.rsplit('_').next().unwrap_or("");
    let digits = tail.trim_end_matches(|c: char| c.is_ascii_lowercase());
    (!digits.is_empty() && tail.starts_with(|c: char| c.is_ascii_digit()))
        || matches!(tail, "ds" | "a" | "b" | "c" | "d" | "e" | "f")
        || ["dmg08", "cgb04c"].iter().any(|m| seg.contains(m))
        || seg.match_indices("scx").any(|(i, _)| {
            seg[i + 3..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == 'N')
        })
}

/// Does this segment look like a Rust item worth checking on its own?
fn looks_like_code(seg: &str) -> bool {
    let inner = seg.trim_matches('_');
    let snake = inner.contains('_') && seg.len() > 3;
    let camel = seg.starts_with(|c: char| c.is_ascii_uppercase())
        && seg.chars().any(|c| c.is_ascii_lowercase())
        && seg.chars().skip(1).any(|c| c.is_ascii_uppercase())
        && seg.chars().all(|c| c.is_ascii_alphanumeric());
    (snake && !rom_shaped(seg)) || camel
}

impl Tree {
    fn path_exists(&self, doc: &str, p: &str) -> bool {
        let p = p.trim_end_matches('/');
        if self.paths.contains(p) {
            return true;
        }
        let dir = doc.rsplit_once('/').map_or("", |(d, _)| d);
        if self.paths.contains(&normalize(&format!("{dir}/{p}"))) {
            return true;
        }
        let suffix = format!("/{p}");
        self.paths.iter().any(|q| q.ends_with(&suffix))
    }

    /// The parts of one inline-code span that do not exist, if it looks like
    /// a code reference at all.
    fn check_span(&self, doc: &str, span: &str) -> Vec<String> {
        let s = span.trim();
        if s.is_empty() || (s.contains(char::is_whitespace) && !s.ends_with(')')) {
            return Vec::new();
        }
        if let Some(path) = path_ref(s) {
            return expand_braces(path)
                .into_iter()
                .filter(|p| !self.path_exists(doc, p))
                .collect();
        }
        // `name(args)`, `name!`, `name?`: keep the item path.
        let call = s.ends_with(')') && s.contains('(');
        let head = s
            .split('(')
            .next()
            .unwrap_or(s)
            .trim_end_matches(['!', '?']);
        // `stat_irq.rs::item`: a file, then an item in it.
        if let Some((file, item)) = head.split_once(".rs::") {
            let file = format!("{file}.rs");
            let mut bad: Vec<String> = item
                .split("::")
                .filter(|seg| is_ident(seg) && !self.words.contains(*seg))
                .map(str::to_owned)
                .collect();
            if !self.path_exists(doc, &file) {
                bad.push(file);
            }
            return bad;
        }
        let segs: Vec<&str> = head.split("::").collect();
        if !segs.iter().all(|seg| is_ident(seg)) {
            return Vec::new();
        }
        let qualified = segs.len() > 1;
        segs.into_iter()
            // `set_gamepad_` names a prefix, not an item.
            .filter(|seg| !seg.ends_with('_'))
            .filter(|seg| qualified || call || looks_like_code(seg))
            .filter(|seg| !self.words.contains(*seg))
            .map(str::to_owned)
            .collect()
    }
}

/// The path part of a span that names an in-tree file or directory.
fn path_ref(s: &str) -> Option<&str> {
    if s.contains(['<', '*', ' ']) || s.starts_with(['/', '~']) || s.contains("://") {
        return None;
    }
    // Strip a `:line` / `:a-b` suffix.
    let path = match s.rsplit_once(':') {
        Some((p, l)) if !l.is_empty() && l.chars().all(|c| c.is_ascii_digit() || c == '-') => p,
        _ => s,
    };
    if path.contains("::") {
        return None;
    }
    // A bare `.rs` names an extension, not a file.
    let has_ext = path.rsplit_once('.').is_some_and(|(stem, e)| {
        PATH_EXTS.contains(&e) && !stem.is_empty() && !stem.ends_with('/')
    });
    let in_tree = TREE_ROOTS.iter().any(|r| path.starts_with(r));
    (has_ext || in_tree).then_some(path)
}

fn normalize(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out.join("/")
}

/// Inline-code spans of one Markdown line.
fn spans(line: &str) -> Vec<&str> {
    line.split('`').skip(1).step_by(2).collect()
}

/// Relative link targets of one Markdown line: `](target)`.
fn links(line: &str) -> Vec<&str> {
    line.match_indices("](")
        .filter_map(|(i, _)| {
            let rest = &line[i + 2..];
            let end = rest.find(')')?;
            let target = rest[..end].split_whitespace().next()?;
            let target = target.split('#').next().unwrap_or("");
            let external = target.is_empty()
                || target.contains("://")
                || target.starts_with("mailto:")
                || target.starts_with('<');
            (!external).then_some(target)
        })
        .collect()
}

fn load_tree() -> Tree {
    // CARGO_MANIFEST_DIR = <repo>/crates/slopgb-core → up two → <repo>.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .to_path_buf();
    let mut tree = Tree {
        root: root.clone(),
        paths: HashSet::new(),
        words: HashSet::new(),
        docs: Vec::new(),
    };
    walk(&mut tree, &root);
    tree.docs.sort();
    tree
}

fn allowlist() -> HashSet<&'static str> {
    include_str!("doc_symbols.allow")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

#[test]
fn every_doc_code_reference_exists() {
    let tree = load_tree();
    assert!(
        tree.docs.len() > 20 && tree.words.contains("GameBoy"),
        "walked {} docs from {} — wrong root?",
        tree.docs.len(),
        tree.root.display()
    );
    let allow = allowlist();
    let mut used = HashSet::new();
    let mut missing = Vec::new();
    for doc in &tree.docs {
        let text = std::fs::read_to_string(tree.root.join(doc)).expect("read doc");
        let mut fenced = false;
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            let mut bad: Vec<(String, String)> = Vec::new();
            for span in spans(line) {
                for part in tree.check_span(doc, span) {
                    bad.push((span.to_owned(), part));
                }
            }
            for target in links(line) {
                if !tree.path_exists(doc, target) {
                    bad.push((format!("]({target})"), target.to_owned()));
                }
            }
            for (span, part) in bad {
                if allow.contains(part.as_str()) || allow.contains(span.as_str()) {
                    used.insert(if allow.contains(part.as_str()) {
                        part
                    } else {
                        span
                    });
                } else {
                    missing.push(format!("  {doc}:{}: `{span}` ({part})", n + 1));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{} doc reference(s) name code or files that do not exist — fix the doc, \
         or add a real external name to tests/doc_symbols.allow with its reason:\n{}",
        missing.len(),
        missing.join("\n")
    );
    let mut stale: Vec<&&str> = allow.iter().filter(|a| !used.contains(**a)).collect();
    stale.sort();
    assert!(
        stale.is_empty(),
        "tests/doc_symbols.allow entries no doc references any more — delete them:\n  {}",
        stale.iter().map(|s| **s).collect::<Vec<_>>().join("\n  ")
    );
}

#[test]
fn classifies_code_shaped_spans() {
    assert!(looks_like_code("derived_stat"));
    assert!(looks_like_code("STATE_VERSION"));
    assert!(looks_like_code("LineClock"));
    assert!(!looks_like_code("LCDC"));
    assert!(!looks_like_code("F5F5F7"));
    assert!(!looks_like_code("late_wy_1"));
    assert!(!looks_like_code("hblank_int_scxN"));
    assert!(!looks_like_code("speedchange2_ch2_nr52_ds_2b"));
    assert_eq!(path_ref("ppu/line_clock.rs:30"), Some("ppu/line_clock.rs"));
    assert_eq!(path_ref("crates/slopgb/"), Some("crates/slopgb/"));
    assert_eq!(path_ref("Ppu::tick"), None);
    assert_eq!(path_ref(".rs"), None);
    assert_eq!(path_ref("lcd_offset/offset2_lyc98int_ly_count_2"), None);
    assert_eq!(
        expand_braces("a/read_laws{,_exit}.rs"),
        ["a/read_laws.rs", "a/read_laws_exit.rs"]
    );
    assert_eq!(links("see [x](a.md#sec) and [y](https://e.org)"), ["a.md"]);
}
