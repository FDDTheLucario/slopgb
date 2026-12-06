// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The directory tree: a lazily expanded outline of the filesystem from its
//! roots, synced with `cwd` — navigating reveals and selects the cwd's node,
//! and selecting a node navigates there. Nodes are a flat pre-order list
//! (`depth` gives the nesting); a node's subfolders are read the first time
//! it expands. The [`Tree`] operations take the subfolder lister as a closure,
//! so they are unit-tested without a disk; the `Picker` glue supplies one
//! that reads through [`crate::source`].

use super::*;

/// One folder in the tree. `leaf` is set once an expansion found no
/// subfolders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) path: PathBuf,
    pub(crate) depth: usize,
    pub(crate) expanded: bool,
    pub(crate) leaf: bool,
}

impl Node {
    fn new(path: &Path, depth: usize) -> Self {
        Self {
            path: path.to_path_buf(),
            depth,
            expanded: false,
            leaf: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    pub(crate) nodes: Vec<Node>,
    pub(crate) scroll: Scroll,
    /// The `cwd` last revealed; `None` makes the next draw resync.
    pub(crate) synced: Option<PathBuf>,
    /// Folders that were open when the tree was invalidated, re-opened on
    /// the rebuild.
    pub(crate) reopen: Vec<PathBuf>,
}

impl Tree {
    /// One past the last descendant of node `i`.
    fn subtree_end(&self, i: usize) -> usize {
        let depth = self.nodes[i].depth;
        self.nodes[i + 1..]
            .iter()
            .position(|n| n.depth <= depth)
            .map_or(self.nodes.len(), |k| i + 1 + k)
    }

    /// Show node `i`'s subfolders, listing them with `list` (sorted names).
    pub(crate) fn expand(&mut self, i: usize, list: &mut impl FnMut(&Path) -> Vec<OsString>) {
        let Some(node) = self.nodes.get(i).filter(|n| !n.expanded) else {
            return;
        };
        let (path, depth) = (node.path.clone(), node.depth);
        let kids: Vec<Node> = list(&path)
            .into_iter()
            .map(|name| Node::new(&path.join(name), depth + 1))
            .collect();
        let k = kids.len();
        self.nodes[i].expanded = true;
        self.nodes[i].leaf = k == 0;
        self.nodes.splice(i + 1..i + 1, kids);
        if self.scroll.sel > i {
            self.scroll.sel += k;
        }
    }

    /// Hide node `i`'s descendants; a selection inside moves up to `i`.
    pub(crate) fn collapse(&mut self, i: usize) {
        if !self.nodes.get(i).is_some_and(|n| n.expanded) {
            return;
        }
        let end = self.subtree_end(i);
        self.nodes.drain(i + 1..end);
        self.nodes[i].expanded = false;
        let sel = self.scroll.sel;
        if sel > i {
            self.scroll.sel = if sel < end { i } else { sel - (end - i - 1) };
        }
    }

    pub(crate) fn toggle(&mut self, i: usize, list: &mut impl FnMut(&Path) -> Vec<OsString>) {
        if self.nodes.get(i).is_some_and(|n| n.expanded) {
            self.collapse(i);
        } else {
            self.expand(i, list);
        }
    }

    /// Node `i`'s parent node.
    pub(crate) fn parent(&self, i: usize) -> Option<usize> {
        let depth = self.nodes.get(i)?.depth;
        (0..i).rev().find(|&j| self.nodes[j].depth < depth)
    }

    /// Expand `target`'s ancestors from its root down and select its node,
    /// returning the index. With `insert_missing`, a folder absent from its
    /// parent's listing (hidden, or created since) — or an unknown root — is
    /// added; without it the walk stops there and returns `None`.
    pub(crate) fn reveal(
        &mut self,
        target: &Path,
        list: &mut impl FnMut(&Path) -> Vec<OsString>,
        insert_missing: bool,
    ) -> Option<usize> {
        let mut chain: Vec<&Path> = target.ancestors().collect();
        chain.reverse();
        let root = chain.first()?;
        let mut i = match self
            .nodes
            .iter()
            .position(|n| n.depth == 0 && n.path == *root)
        {
            Some(i) => i,
            None if insert_missing => {
                self.nodes.push(Node::new(root, 0));
                self.nodes.len() - 1
            }
            None => return None,
        };
        for p in &chain[1..] {
            self.expand(i, list);
            let end = self.subtree_end(i);
            let depth = self.nodes[i].depth + 1;
            i = match (i + 1..end)
                .find(|&j| self.nodes[j].depth == depth && self.nodes[j].path == *p)
            {
                Some(j) => j,
                None if insert_missing => {
                    self.nodes[i].leaf = false;
                    self.nodes.insert(end, Node::new(p, depth));
                    if self.scroll.sel >= end {
                        self.scroll.sel += 1;
                    }
                    end
                }
                None => return None,
            };
        }
        self.scroll.sel = i;
        Some(i)
    }

    /// Drop the nodes so the next draw rebuilds them from disk, remembering
    /// which folders were open.
    pub(crate) fn invalidate(&mut self) {
        if !self.nodes.is_empty() {
            self.reopen = self
                .nodes
                .iter()
                .filter(|n| n.expanded)
                .map(|n| n.path.clone())
                .collect();
        }
        self.nodes.clear();
        self.synced = None;
    }
}

/// A lister that reads `dir`'s subfolders from disk, sorted
/// case-insensitively, dot-folders only when `show_hidden`. Unreadable = none.
fn disk_lister(show_hidden: bool) -> impl FnMut(&Path) -> Vec<OsString> {
    move |dir| {
        let mut dirs: Vec<Entry> = crate::source::read_dir(dir)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.is_dir && (show_hidden || !e.name.starts_with('.')))
            .collect();
        dirs.sort_by_key(|e| e.name.to_lowercase());
        dirs.into_iter()
            .map(|e| e.os_name().to_os_string())
            .collect()
    }
}

impl Picker {
    /// The tree is on and the host gave it room.
    pub(crate) fn tree_visible(&self) -> bool {
        self.tree_on && self.tree.scroll.rows > 0
    }

    /// Bring a visible tree in line with `cwd`: rebuild it from the roots if
    /// it was invalidated (re-opening what was open and still exists), then
    /// reveal `cwd`.
    fn sync_tree(&mut self) {
        if !self.tree_visible() || self.tree.synced.as_ref() == Some(&self.cwd) {
            return;
        }
        let mut list = disk_lister(self.show_hidden);
        if self.tree.nodes.is_empty() {
            self.tree.nodes = crate::source::roots()
                .iter()
                .map(|r| Node::new(r, 0))
                .collect();
            for p in std::mem::take(&mut self.tree.reopen) {
                if let Some(i) = self.tree.reveal(&p, &mut list, false) {
                    self.tree.expand(i, &mut list);
                }
            }
        }
        let cwd = self.cwd.clone();
        self.tree.reveal(&cwd, &mut list, true);
        self.tree.synced = Some(cwd);
    }

    /// Tree focus: Up/Down/Page/Home/End select (and so navigate); Left
    /// collapses or steps to the parent; Right expands or steps to the first
    /// child; Enter toggles.
    pub(crate) fn on_key_tree(&mut self, key: Key) -> Outcome {
        let len = self.tree.nodes.len();
        if len == 0 {
            return Outcome::None;
        }
        let sel = self.tree.scroll.sel.min(len - 1);
        let page = self.tree.scroll.rows.max(1) as isize;
        let node = self.tree.nodes[sel].clone();
        let mut list = disk_lister(self.show_hidden);
        let target = match key {
            Key::Up => step(sel, -1, len),
            Key::Down => step(sel, 1, len),
            Key::PageUp => step(sel, -page, len),
            Key::PageDown => step(sel, page, len),
            Key::Home => 0,
            Key::End => len - 1,
            Key::Left if node.expanded => {
                self.tree.collapse(sel);
                return Outcome::None;
            }
            Key::Left => match self.tree.parent(sel) {
                Some(p) => p,
                None => return Outcome::None,
            },
            Key::Right if !node.expanded => {
                self.tree.expand(sel, &mut list);
                return Outcome::None;
            }
            Key::Right
                if self
                    .tree
                    .nodes
                    .get(sel + 1)
                    .is_some_and(|n| n.depth > node.depth) =>
            {
                sel + 1
            }
            Key::Enter => {
                self.tree.toggle(sel, &mut list);
                return Outcome::None;
            }
            _ => return Outcome::None,
        };
        self.tree_select(target);
        Outcome::None
    }

    /// Select node `i` and navigate to its folder.
    fn tree_select(&mut self, i: usize) {
        self.tree.scroll.sel = i;
        let path = self.tree.nodes[i].path.clone();
        self.go(path);
    }

    /// Mouse: select tree row `row` (absolute), navigating there, and focus
    /// the tree.
    pub fn on_tree_click(&mut self, row: usize) {
        self.begin_action();
        if row < self.tree.nodes.len() {
            self.set_focus(Focus::Tree);
            self.tree_select(row);
        }
    }

    /// Mouse: expand / collapse tree row `row` (its disclosure triangle).
    pub fn on_tree_toggle(&mut self, row: usize) {
        self.begin_action();
        let mut list = disk_lister(self.show_hidden);
        self.tree.toggle(row, &mut list);
    }

    /// The tree window for [`View`] (empty when hidden).
    pub(crate) fn tree_view(&mut self) -> Pane<TreeRow> {
        if !self.tree_visible() {
            return Pane::default();
        }
        self.sync_tree();
        let t = &mut self.tree;
        let len = t.nodes.len();
        t.scroll.sel = t.scroll.sel.min(len.saturating_sub(1));
        t.scroll.offset = scroll_offset(t.scroll.sel, t.scroll.offset, t.scroll.rows, len);
        let (offset, end) = (t.scroll.offset, (t.scroll.offset + t.scroll.rows).min(len));
        Pane {
            rows: t.nodes[offset..end]
                .iter()
                .map(|n| TreeRow {
                    label: crate::label_of(&n.path),
                    depth: n.depth,
                    expanded: (!n.leaf).then_some(n.expanded),
                })
                .collect(),
            highlight: t
                .scroll
                .sel
                .checked_sub(offset)
                .filter(|h| *h < end - offset),
            offset,
            total: len,
        }
    }
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
