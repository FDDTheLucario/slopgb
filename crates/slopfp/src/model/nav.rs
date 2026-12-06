// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Directory loading and navigation: go to a path with back/forward history,
//! go up, refresh, the toggles that re-derive the listing, and the status
//! message helpers. Loading reads the disk through [`crate::source`].

use super::*;
use std::path::Component;

impl Picker {
    /// Clear the previous action's message: each key or click starts clean,
    /// so a message always describes the latest action.
    pub(crate) fn begin_action(&mut self) {
        self.status.clear();
        self.error = false;
    }

    /// Report a failure on the status line.
    pub(crate) fn fail(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.error = true;
    }

    /// Show a host-side failure (e.g. persisting [`Outcome::Bookmarks`]
    /// failed) on the status line, as an error.
    pub fn report_error(&mut self, msg: impl Into<String>) {
        self.fail(msg);
    }

    /// Report a completed action on the status line.
    pub(crate) fn note(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.error = false;
    }

    /// Read `path` and make it the current directory, resetting selection,
    /// scroll and type-ahead and closing any prompt. On error everything is
    /// kept and the error reported. Returns whether it loaded.
    pub(crate) fn load_dir(&mut self, path: PathBuf) -> bool {
        match crate::source::read_dir(&path) {
            Ok(entries) => {
                self.entries = entries;
                self.cwd = path;
                self.sel = 0;
                self.offset = 0;
                self.search.clear();
                self.overwrite_pending = false;
                self.prompt = None;
                true
            }
            Err(e) => {
                self.fail(format!("cannot open {}: {e}", path.display()));
                false
            }
        }
    }

    /// Highlight the visible entry called `name`, if listed.
    pub(crate) fn select_name(&mut self, name: &str) {
        if let Some(i) = self.visible().iter().position(|e| e.name == name) {
            self.sel = i;
        }
        self.clamp_scroll();
    }

    /// Navigate to `path` — relative paths resolve against `cwd`, `.`/`..`
    /// fold away — recording the current directory in the back history. The
    /// breadcrumbs route here; places, the tree and Enter on a folder do too.
    pub fn go_to(&mut self, path: impl Into<PathBuf>) {
        self.begin_action();
        self.go(path.into());
    }

    /// [`Self::go_to`] without clearing the status. True when `cwd` is (now)
    /// the target.
    pub(crate) fn go(&mut self, path: PathBuf) -> bool {
        let path = normalize(&self.cwd.join(path));
        if path == self.cwd {
            return true;
        }
        let prev = self.cwd.clone();
        let loaded = self.load_dir(path);
        if loaded {
            self.back.push(prev);
            self.forward.clear();
        }
        loaded
    }

    /// Up one level, highlighting the folder just left.
    pub(crate) fn go_parent(&mut self) {
        let Some(parent) = self.parent() else {
            return;
        };
        let child = crate::label_of(&self.cwd);
        if self.go(parent) {
            self.select_name(&child);
        }
    }

    /// Back through the history. A directory that can no longer be read is
    /// dropped from the history (the error shows), so the next press goes on.
    pub(crate) fn history_back(&mut self) {
        if let Some(p) = self.back.pop() {
            let cur = self.cwd.clone();
            if self.load_dir(p) {
                self.forward.push(cur);
            }
        }
    }

    /// Forward through the history (the mirror of [`Self::history_back`]).
    pub(crate) fn history_forward(&mut self) {
        if let Some(p) = self.forward.pop() {
            let cur = self.cwd.clone();
            if self.load_dir(p) {
                self.back.push(cur);
            }
        }
    }

    /// Re-read `cwd` and rebuild the tree, keeping the highlighted entry.
    pub(crate) fn refresh(&mut self) {
        let keep = self.selected().map(|e| e.name.clone());
        self.reload(keep.as_deref());
    }

    /// Re-read `cwd`, highlighting `select` when listed, else staying at the
    /// same row; the tree is rebuilt on its next draw.
    pub(crate) fn reload(&mut self, select: Option<&str>) {
        let row = self.sel;
        if self.load_dir(self.cwd.clone()) {
            let found = select.and_then(|n| self.visible().iter().position(|e| e.name == n));
            self.sel = found.unwrap_or_else(|| row.min(self.visible().len().saturating_sub(1)));
            self.clamp_scroll();
        }
        self.tree.invalidate();
    }

    // ---- view toggles -----------------------------------------------------

    /// Re-apply a listing change keeping the highlighted entry when it stays
    /// visible (else the top row).
    fn relist(&mut self, change: impl FnOnce(&mut Self)) {
        let keep = self.selected().map(|e| e.name.clone());
        change(self);
        self.sel = 0;
        self.offset = 0;
        if let Some(name) = keep {
            self.select_name(&name);
        }
        self.clamp_scroll();
    }

    pub(crate) fn toggle_hidden(&mut self) {
        self.relist(|p| p.show_hidden = !p.show_hidden);
        self.tree.invalidate();
    }

    pub(crate) fn toggle_all_files(&mut self) {
        self.relist(|p| p.all_files = !p.all_files);
    }

    pub(crate) fn cycle_sort(&mut self) {
        self.relist(|p| {
            p.sort_key = match p.sort_key {
                SortKey::Name => SortKey::Size,
                SortKey::Size => SortKey::Mtime,
                SortKey::Mtime => SortKey::Kind,
                SortKey::Kind => SortKey::Name,
            };
        });
    }

    pub(crate) fn flip_sort_dir(&mut self) {
        self.relist(|p| {
            p.sort_dir = match p.sort_dir {
                SortDir::Asc => SortDir::Desc,
                SortDir::Desc => SortDir::Asc,
            };
        });
    }

    /// Sort by `key` — a column-header click: a new key sorts ascending, the
    /// current key flips direction.
    pub fn sort_by(&mut self, key: SortKey) {
        self.begin_action();
        if self.sort_key == key {
            self.flip_sort_dir();
        } else {
            self.relist(|p| {
                p.sort_key = key;
                p.sort_dir = SortDir::Asc;
            });
        }
    }

    /// `cwd` as breadcrumbs, root first.
    pub(crate) fn crumbs(&self) -> Vec<Crumb> {
        let mut v: Vec<Crumb> = self
            .cwd
            .ancestors()
            .filter(|a| !a.as_os_str().is_empty())
            .map(|a| Crumb {
                label: crate::label_of(a),
                path: a.to_path_buf(),
            })
            .collect();
        v.reverse();
        v
    }
}

/// A path-bar entry as a path: a leading `~` is the home directory.
pub(crate) fn typed_path(text: &str) -> PathBuf {
    if let Some(rest) = text.strip_prefix('~') {
        if rest.is_empty() || rest.starts_with(std::path::is_separator) {
            if let Some(home) = crate::source::home() {
                return home.join(rest.trim_start_matches(std::path::is_separator));
            }
        }
    }
    PathBuf::from(text)
}

/// `path` made absolute against the process's current directory, `.` and
/// `..` folded lexically like every path the picker goes to (no disk
/// access, links not resolved). A path that has a root is kept as it is.
/// The picker applies it to every path it is given; a host keeping paths
/// (recent files, bookmarks) can too.
#[must_use]
pub fn absolute(path: &Path) -> PathBuf {
    if path.has_root() {
        return path.to_path_buf();
    }
    std::path::absolute(path).map_or_else(|_| path.to_path_buf(), |p| normalize(&p))
}

/// Fold `.` and `..` out of an absolute path lexically (`..` at the root
/// stays at the root), without touching the disk or resolving links.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
#[path = "nav_tests.rs"]
mod tests;
