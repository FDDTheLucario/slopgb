// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Tree operations over a fake in-memory filesystem (no disk).
use super::*;

/// Subfolders of a small fake tree: `/` → home, srv; `/home` → alice, bob;
/// `/home/alice` → roms; everything else empty.
fn fake(dir: &Path) -> Vec<String> {
    let kids: &[&str] = match dir.to_str().unwrap_or("") {
        "/" => &["home", "srv"],
        "/home" => &["alice", "bob"],
        "/home/alice" => &["roms"],
        _ => &[],
    };
    kids.iter().map(|s| s.to_string()).collect()
}

fn rooted() -> Tree {
    Tree {
        nodes: vec![Node::new(Path::new("/"), 0)],
        ..Tree::default()
    }
}

fn paths(t: &Tree) -> Vec<String> {
    t.nodes
        .iter()
        .map(|n| n.path.display().to_string())
        .collect()
}

#[test]
fn expand_inserts_children_and_marks_leaves() {
    let mut t = rooted();
    t.expand(0, &mut fake);
    assert_eq!(paths(&t), ["/", "/home", "/srv"]);
    t.expand(2, &mut fake);
    assert!(
        t.nodes[2].expanded && t.nodes[2].leaf,
        "an empty folder is a leaf"
    );
    t.expand(0, &mut fake);
    assert_eq!(t.nodes.len(), 3, "expanding twice reads nothing twice");
}

#[test]
fn reveal_expands_the_ancestors_and_selects_the_target() {
    let mut t = rooted();
    let i = t.reveal(Path::new("/home/alice/roms"), &mut fake, true);
    assert_eq!(
        paths(&t),
        [
            "/",
            "/home",
            "/home/alice",
            "/home/alice/roms",
            "/home/bob",
            "/srv"
        ]
    );
    assert_eq!(i, Some(3));
    assert_eq!(t.scroll.sel, 3);
    assert!(!t.nodes[3].expanded, "the target itself stays collapsed");
}

#[test]
fn reveal_adds_a_folder_missing_from_its_listing_only_when_asked() {
    let mut t = rooted();
    assert_eq!(t.reveal(Path::new("/home/.cache"), &mut fake, false), None);
    let i = t
        .reveal(Path::new("/home/.cache"), &mut fake, true)
        .unwrap();
    assert_eq!(t.nodes[i].path, Path::new("/home/.cache"));
    assert_eq!(t.nodes[i].depth, 2);
    assert_eq!(t.parent(i), Some(1));
}

#[test]
fn collapse_hides_descendants_and_pulls_the_selection_up() {
    let mut t = rooted();
    t.reveal(Path::new("/home/alice/roms"), &mut fake, true);
    t.collapse(1);
    assert_eq!(paths(&t), ["/", "/home", "/srv"]);
    assert_eq!(t.scroll.sel, 1, "selection inside the collapsed subtree");

    t.reveal(Path::new("/srv"), &mut fake, true);
    t.expand(1, &mut fake);
    assert_eq!(t.scroll.sel, 4, "expanding above shifts the selection down");
    t.collapse(1);
    assert_eq!(t.scroll.sel, 2, "collapsing above shifts it back");
}

#[test]
fn parent_walks_up_one_level() {
    let mut t = rooted();
    t.reveal(Path::new("/home/alice/roms"), &mut fake, true);
    assert_eq!(t.parent(3), Some(2));
    assert_eq!(t.parent(4), Some(1), "bob's parent is home");
    assert_eq!(t.parent(0), None);
}

#[test]
fn invalidate_remembers_open_folders_once() {
    let mut t = rooted();
    t.reveal(Path::new("/home/alice/roms"), &mut fake, true);
    t.synced = Some(PathBuf::from("/home/alice/roms"));
    t.invalidate();
    assert!(t.nodes.is_empty());
    assert_eq!(t.synced, None);
    assert_eq!(
        t.reopen,
        [Path::new("/"), Path::new("/home"), Path::new("/home/alice")]
    );
    t.invalidate();
    assert_eq!(t.reopen.len(), 3, "a second invalidate keeps the list");
}

// ---- Picker glue (focus + view, no disk) ---------------------------------

fn picker_with_tree() -> Picker {
    let mut p = Picker::with_entries(Mode::Open, "/home/alice/roms", vec![]);
    p.tree = rooted();
    p.tree
        .reveal(Path::new("/home/alice/roms"), &mut fake, true);
    p.tree.synced = Some(PathBuf::from("/home/alice/roms"));
    p.set_panes(0, 10);
    p
}

#[test]
fn tree_view_shows_depth_and_disclosure_state() {
    let mut p = picker_with_tree();
    let v = p.view(5);
    let rows: Vec<(usize, &str, Option<bool>)> = v
        .tree
        .rows
        .iter()
        .map(|r| (r.depth, r.label.as_str(), r.expanded))
        .collect();
    assert_eq!(
        rows,
        [
            (0, "/", Some(true)),
            (1, "home", Some(true)),
            (2, "alice", Some(true)),
            (3, "roms", Some(false)),
            (2, "bob", Some(false)),
            (1, "srv", Some(false)),
        ]
    );
    assert_eq!(v.tree.highlight, Some(3));
}

#[test]
fn tree_hidden_by_toggle_or_no_room_shows_nothing_and_drops_focus() {
    let mut p = picker_with_tree();
    p.set_focus(Focus::Tree);
    assert_eq!(p.focus, Focus::Tree);
    assert_eq!(p.on_key(Key::ToggleTree), Outcome::None);
    assert_eq!(p.focus, Focus::Browse);
    assert!(p.view(5).tree.rows.is_empty());

    p.tree_on = true;
    p.set_focus(Focus::Tree);
    p.set_panes(0, 0);
    assert_eq!(p.focus, Focus::Browse, "no room: focus leaves the tree");
    assert!(p.view(5).tree.rows.is_empty());
}

#[test]
fn tree_left_collapses_an_open_node() {
    let mut p = picker_with_tree();
    p.set_focus(Focus::Tree);
    p.tree.scroll.sel = 2; // alice, expanded
    assert_eq!(p.on_key(Key::Left), Outcome::None);
    assert!(!p.tree.nodes[2].expanded);
    assert_eq!(p.tree.nodes.len(), 5);
}
