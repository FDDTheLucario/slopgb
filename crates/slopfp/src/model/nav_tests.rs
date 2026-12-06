// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Navigation: history, parent, typed paths, refresh, sort clicks. The pure
//! helpers need no disk; the rest browses a temp-dir tree (read-only).
use super::*;
use crate::source::tests::unique_temp_dir;

/// `<tmp>/{a/{x.gb, deep/}, b/}`.
fn fixture(tag: &str) -> PathBuf {
    let d = unique_temp_dir(tag);
    std::fs::create_dir_all(d.join("a/deep")).unwrap();
    std::fs::create_dir(d.join("b")).unwrap();
    std::fs::write(d.join("a/x.gb"), b"x").unwrap();
    d
}

#[test]
fn normalize_folds_dot_and_dotdot_lexically() {
    assert_eq!(normalize(Path::new("/a/./b/../c")), Path::new("/a/c"));
    assert_eq!(normalize(Path::new("/../x")), Path::new("/x"));
    assert_eq!(normalize(Path::new("/a/b/")), Path::new("/a/b"));
}

#[test]
fn typed_path_expands_a_leading_tilde_only() {
    if let Some(home) = crate::source::home() {
        assert_eq!(typed_path("~"), home);
        assert_eq!(typed_path("~/roms"), home.join("roms"));
    }
    assert_eq!(typed_path("~user/x"), Path::new("~user/x"));
    assert_eq!(typed_path("/a~"), Path::new("/a~"));
}

#[test]
fn crumbs_run_root_first() {
    let p = Picker::with_entries(Mode::Open, "/home/me", vec![]);
    let c: Vec<(String, PathBuf)> = p.crumbs().into_iter().map(|c| (c.label, c.path)).collect();
    let want = [("/", "/"), ("home", "/home"), ("me", "/home/me")];
    assert_eq!(c, want.map(|(l, p)| (l.to_string(), PathBuf::from(p))));
}

#[test]
fn back_forward_and_parent_walk_the_history() {
    let d = fixture("nav-hist");
    let mut p = Picker::new(Mode::Open, &d, &[]);
    assert!(!p.view(5).can_back);

    p.go_to(d.join("a"));
    p.go_to(d.join("a/deep"));
    assert_eq!(p.on_key(Key::HistoryBack), Outcome::None);
    assert_eq!(p.cwd(), d.join("a"));
    assert_eq!(p.on_key(Key::HistoryBack), Outcome::None);
    assert_eq!(p.cwd(), d.as_path());
    assert!(p.view(5).can_forward);
    assert_eq!(p.on_key(Key::HistoryForward), Outcome::None);
    assert_eq!(p.cwd(), d.join("a"));

    p.go_to(d.join("b"));
    assert!(!p.view(5).can_forward, "a new visit clears forward");

    assert_eq!(p.on_key(Key::Parent), Outcome::None);
    assert_eq!(p.cwd(), d.as_path());
    assert_eq!(
        p.selected().map(|e| e.name.as_str()),
        Some("b"),
        "up highlights the folder just left"
    );
    assert_eq!(p.on_key(Key::HistoryBack), Outcome::None);
    assert_eq!(p.cwd(), d.join("b"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_failed_go_keeps_cwd_and_reports_the_error() {
    let d = fixture("nav-fail");
    let mut p = Picker::new(Mode::Open, &d, &[]);
    p.go_to(d.join("missing"));
    assert_eq!(p.cwd(), d.as_path());
    let v = p.view(5);
    assert!(v.error);
    assert!(v.status.contains("missing"), "{}", v.status);
    assert!(!v.can_back);
    assert_eq!(p.on_key(Key::Down), Outcome::None);
    assert!(!p.error, "the next action clears the message");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn path_bar_enter_goes_relative_to_cwd_and_stays_open_on_error() {
    let d = fixture("nav-typed");
    let mut p = Picker::new(Mode::Open, &d, &[]);
    assert_eq!(p.on_key(Key::FocusPath), Outcome::None);
    p.path_edit = "a/../b".to_string();
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert_eq!(p.cwd(), d.join("b"));
    assert_eq!(p.focus, Focus::Browse);

    assert_eq!(p.on_key(Key::FocusPath), Outcome::None);
    p.path_edit = "nowhere".to_string();
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert_eq!(p.focus, Focus::PathBar, "a bad path stays editable");
    assert_eq!(
        p.on_key(Key::FocusPath),
        Outcome::None,
        "Ctrl+L toggles back"
    );
    assert_eq!(p.focus, Focus::Browse);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn refresh_picks_up_disk_changes_and_keeps_the_selection() {
    let d = fixture("nav-refresh");
    let mut p = Picker::new(Mode::Open, &d, &[]);
    p.select_name("b");
    std::fs::create_dir(d.join("c")).unwrap();
    assert_eq!(p.on_key(Key::Refresh), Outcome::None);
    assert_eq!(p.view(5).total, 3);
    assert_eq!(p.selected().map(|e| e.name.as_str()), Some("b"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn sort_by_column_sets_then_flips_and_keeps_the_selection() {
    let mut p = Picker::with_entries(
        Mode::Open,
        "/x",
        vec![
            Entry::new("small", false, Some(1), Some(1)),
            Entry::new("big", false, Some(9), Some(1)),
        ],
    );
    p.on_click(1); // "small" (name order: big, small)
    p.sort_by(SortKey::Size);
    assert_eq!((p.sort_key, p.sort_dir), (SortKey::Size, SortDir::Asc));
    assert_eq!(p.selected().map(|e| e.name.as_str()), Some("small"));
    p.sort_by(SortKey::Size);
    assert_eq!(p.sort_dir, SortDir::Desc);
    assert_eq!(p.selected().map(|e| e.name.as_str()), Some("small"));
    assert_eq!(p.sel, 1);
}

#[test]
fn a_visible_tree_syncs_to_cwd_on_navigation() {
    let d = fixture("nav-tree");
    let mut p = Picker::new(Mode::Open, &d, &[]);
    p.set_panes(0, 400);
    p.go_to(d.join("a/deep"));
    let v = p.view(5);
    let hl = v.tree.highlight.expect("cwd's node is selected");
    assert_eq!(v.tree.rows[hl].label, "deep");
    let sel = p.tree.scroll.sel;
    assert_eq!(p.tree.nodes[sel].path, d.join("a/deep"));

    // Selecting another node navigates there.
    let b = p
        .tree
        .nodes
        .iter()
        .position(|n| n.path == d.join("b"))
        .unwrap();
    p.on_tree_click(b);
    assert_eq!(p.cwd(), d.join("b"));
    assert_eq!(p.focus, Focus::Tree);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn absolute_resolves_against_the_process_cwd_and_folds_dots() {
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(absolute(Path::new("a/../b/./c")), cwd.join("b").join("c"));
    assert_eq!(
        absolute(Path::new("/x/../y")),
        Path::new("/x/../y"),
        "a rooted path is kept as it is"
    );
}

/// `path` spelled relative to the process's current directory.
#[cfg(unix)]
fn relative_to_cwd(path: &Path) -> PathBuf {
    let cwd = std::env::current_dir().unwrap();
    let up: PathBuf = cwd.components().skip(1).map(|_| "..").collect();
    up.join(path.strip_prefix("/").unwrap())
}

#[cfg(unix)]
#[test]
fn a_relative_start_folder_is_made_absolute() {
    let d = fixture("nav-relative");
    let rel = relative_to_cwd(&d.join("a"));
    assert!(rel.is_relative());
    let mut p = Picker::new(Mode::Open, &rel, &[]).with_recent(vec![rel.clone()]);
    assert_eq!(p.cwd(), d.join("a"));
    assert_eq!(p.recent, vec![d.join("a")]);
    assert_eq!(
        p.on_key(Key::Bookmark),
        Outcome::Bookmarks(vec![d.join("a")]),
        "an absolute bookmark"
    );
    p.set_panes(0, 400);
    let v = p.view(5);
    assert!(
        v.tree.rows.iter().all(|r| !r.label.is_empty()),
        "no blank root"
    );
    assert_eq!(v.tree.rows[0].label, "/");
    assert_eq!(p.on_key(Key::Parent), Outcome::None);
    assert_eq!(p.cwd(), d, "Up works");
    let _ = std::fs::remove_dir_all(&d);
}
