// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Picker logic. This file is the listing core — sort / filter / selection /
//! scroll / type-ahead / path completion — derived purely from
//! `self.entries`, so it is unit-testable via [`Picker::with_entries`]. The
//! submodules add one concern each:
//!
//! - `keys`: key dispatch per focus, plus the list clicks.
//! - `nav`: directory loading, back/forward history, refresh, toggles.
//! - `places`: the places panel and bookmarks.
//! - `tree`: the lazily expanded directory tree.
//! - `ops`: the clipboard and the new-folder / rename / delete prompts.
//! - `view`: the per-frame [`View`].
//! - `fmt`: size / date column formatting.
//!
//! Only `nav`, `tree` and `ops` reach the disk, always through
//! [`crate::source`]; their pure parts are unit-tested and the disk paths are
//! exercised against temp dirs.

use super::*;
use std::path::Path;

mod fmt;
mod keys;
pub(crate) mod nav;
pub(crate) mod ops;
mod places;
pub(crate) mod tree;
mod view;

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use fmt::civil_from_days;
#[cfg(test)]
use fmt::{fmt_mtime, fmt_size};

impl Picker {
    // ---- derived listing (the heart) -----------------------------------

    /// The sorted + filtered listing the user actually sees, as references into
    /// `self.entries`. Order: directories first, then by `sort_key`/`sort_dir`,
    /// case-insensitive, stable. Hidden (dot-prefixed) entries are dropped
    /// unless `show_hidden`. Files failing the extension filter are dropped
    /// unless `all_files` (or `filters` is empty); directories are never
    /// extension-filtered.
    #[must_use]
    pub(crate) fn visible(&self) -> Vec<&Entry> {
        let mut v: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| self.show_hidden || !e.name.starts_with('.'))
            .filter(|e| {
                e.is_dir
                    || self.all_files
                    || self.filters.is_empty()
                    || self.filters.contains(&extension(&e.name))
            })
            .collect();
        v.sort_by(|a, b| {
            dir_rank(a)
                .cmp(&dir_rank(b))
                .then_with(|| {
                    let key_cmp = key_order(self.sort_key, a, b);
                    if self.sort_dir == SortDir::Desc {
                        key_cmp.reverse()
                    } else {
                        key_cmp
                    }
                })
                .then_with(|| name_key(a).cmp(&name_key(b)))
        });
        v
    }

    // ---- selection + scroll --------------------------------------------

    /// The currently highlighted entry, if any.
    #[must_use]
    pub(crate) fn selected(&self) -> Option<&Entry> {
        self.visible().get(self.sel).copied()
    }

    /// Move the selection by `delta` rows, clamped to `[0, len-1]`; clears the
    /// type-ahead buffer. `delta` may be negative.
    pub(crate) fn move_sel(&mut self, delta: isize) {
        self.sel = step(self.sel, delta, self.visible().len());
        self.search.clear();
        self.clamp_scroll();
    }

    /// Re-clamp `offset` so the selection stays within `[offset, offset+viewport)`.
    pub(crate) fn clamp_scroll(&mut self) {
        let len = self.visible().len();
        self.offset = scroll_offset(self.sel, self.offset, self.viewport, len);
    }

    // ---- type-ahead -----------------------------------------------------

    /// Append `ch` to the type-ahead buffer and jump the selection to the first
    /// visible entry whose (lowercased) name starts with the buffer. A repeated
    /// press of the same single char with no match cycles to the next entry
    /// starting with that char.
    ///
    /// The buffer only ever clears on a nav key (see the `search.clear()` calls
    /// throughout this file) or an explicit [`Picker::clear_search`] — this
    /// crate is std-only with no clock, so it never times a buffer out itself.
    /// A host MAY call `clear_search` after its own idle timeout to get a
    /// "pause then a new letter starts a fresh search" effect; it's opt-in
    /// and this crate never calls it on its own.
    pub(crate) fn typeahead(&mut self, ch: char) {
        self.search.push(ch);
        let query = self.search.to_lowercase();
        let visible = self.visible();
        if visible.is_empty() {
            self.clamp_scroll();
            return;
        }
        let first_char = query.chars().next();
        let is_single_repeated = first_char.is_some_and(|c| query.chars().all(|x| x == c));

        if is_single_repeated {
            let c = first_char.expect("checked above");
            let matches: Vec<usize> = visible
                .iter()
                .enumerate()
                .filter(|(_, e)| e.name.to_lowercase().starts_with(c))
                .map(|(i, _)| i)
                .collect();
            if !matches.is_empty() {
                let current_matches = visible
                    .get(self.sel)
                    .is_some_and(|e| e.name.to_lowercase().starts_with(c));
                self.sel = if current_matches {
                    // Repeated press while already on a match: cycle to the next
                    // one, wrapping past the end.
                    matches
                        .iter()
                        .find(|&&i| i > self.sel)
                        .copied()
                        .unwrap_or(matches[0])
                } else {
                    matches[0]
                };
            }
        } else if let Some(i) = visible
            .iter()
            .position(|e| e.name.to_lowercase().starts_with(query.as_str()))
        {
            self.sel = i;
        }
        self.clamp_scroll();
    }

    /// Empty the type-ahead buffer without moving the selection. Every nav key
    /// already does this internally (see `Self::typeahead`'s doc). This is
    /// an opt-in hook: a host MAY call it after its own idle timeout to start
    /// a fresh search on the next keystroke (this crate is std-only with no
    /// clock, so it never times a buffer out itself). Nothing in this crate
    /// calls it — a host that doesn't wire it up simply keeps the buffer
    /// until the next nav key clears it.
    pub fn clear_search(&mut self) {
        self.search.clear();
    }

    // ---- enter / navigation intent (pure) ------------------------------

    /// Resolve what Enter on the current selection means, **without** touching
    /// the fs: a directory -> `Navigate(path)`, a file in Open mode ->
    /// `Pick(path)`, otherwise `None`. Paths are `self.cwd.join(name)`.
    #[must_use]
    pub(crate) fn resolve_enter(&self) -> EnterAction {
        match self.selected() {
            Some(e) if e.is_dir => EnterAction::Navigate(self.cwd.join(e.os_name())),
            Some(e) if self.mode == Mode::Open => EnterAction::Pick(self.cwd.join(e.os_name())),
            _ => EnterAction::None,
        }
    }

    /// Execute a resolved [`EnterAction`] against picker state.
    pub(crate) fn execute_enter(&mut self) -> Outcome {
        match self.resolve_enter() {
            EnterAction::Navigate(p) => {
                self.go_to(p);
                Outcome::None
            }
            EnterAction::Pick(p) => Outcome::Picked(p),
            EnterAction::None => Outcome::None,
        }
    }

    /// The parent of `cwd`, if it has one.
    #[must_use]
    pub(crate) fn parent(&self) -> Option<PathBuf> {
        self.cwd.parent().map(Path::to_path_buf)
    }

    // ---- path bar (editable) -------------------------------------------

    /// Longest common prefix of visible names that start with the path bar's
    /// final component — used by Tab completion. Only offers a completion
    /// when the typed text's directory portion is `self.cwd` (a bare final
    /// component with no separator counts as cwd-relative): `self.visible()`
    /// is the loaded cwd's listing, so completing a path that points
    /// elsewhere (e.g. `/etc/pas` while cwd is `/home`) against it would be
    /// wrong.
    #[must_use]
    pub(crate) fn path_completion(&self) -> Option<String> {
        // Split into (directory-including-trailing-sep, final component) by the
        // last separator, rather than `Path::parent()` — `parent()` returns
        // `None` for a bare root `"/"` (skipping the gate entirely) and strips
        // an extra component for a trailing separator (`"/home/user/"` ->
        // `"/home"`), both wrong here.
        // Split on EITHER separator: on Windows both `/` and `\` are valid
        // (`is_separator`), so a `/`-typed path completes there too; on Unix
        // `is_separator` matches only `/`, preserving `\` in filenames.
        let dir_str = match self.path_edit.rfind(std::path::is_separator) {
            Some(i) => &self.path_edit[..=i],
            None => "",
        };
        // A bare component (no separator typed) is cwd-relative by definition.
        // Otherwise the typed directory must equal the loaded cwd; comparing as
        // `Path`s ignores a trailing separator, so "/home/user/" == cwd
        // "/home/user" and "/" == cwd "/".
        let dir_ok = dir_str.is_empty() || Path::new(dir_str) == self.cwd.as_path();
        if !dir_ok {
            return None;
        }
        let start = final_component_start(&self.path_edit);
        let prefix = &self.path_edit[start..];
        // A lossy (non-UTF-8) name is never offered: typed back, it would
        // name a different file.
        let candidates: Vec<&str> = self
            .visible()
            .iter()
            .filter(|e| e.raw.is_none())
            .map(|e| e.name.as_str())
            .filter(|name| name.starts_with(prefix))
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let lcp = longest_common_prefix(&candidates);
        if lcp.len() > prefix.len() {
            Some(lcp)
        } else {
            None
        }
    }
}

// ---- free helpers (pure) -------------------------------------------------

/// The scroll offset that keeps row `sel` inside a `rows`-tall window over a
/// `len`-row list, moving `offset` as little as possible.
pub(crate) fn scroll_offset(sel: usize, offset: usize, rows: usize, len: usize) -> usize {
    let rows = rows.max(1);
    let offset = if sel < offset {
        sel
    } else if sel >= offset + rows {
        sel + 1 - rows
    } else {
        offset
    };
    offset.min(len.saturating_sub(rows))
}

/// Move a selection by `delta` within `len` rows, clamped to the ends.
pub(crate) fn step(sel: usize, delta: isize, len: usize) -> usize {
    let max = len.saturating_sub(1) as isize;
    (sel as isize + delta).clamp(0, max) as usize
}

/// Dirs sort before files regardless of key/direction.
fn dir_rank(e: &Entry) -> u8 {
    if e.is_dir { 0 } else { 1 }
}

/// Case-insensitive name key (the stable tie-break, and the `Name` sort key).
fn name_key(e: &Entry) -> String {
    e.name.to_lowercase()
}

/// Lowercased extension, empty string if none. Delegates to
/// `Path::extension`, which (unlike a bare `rfind('.')`) treats a leading dot
/// with no other `.` as "no extension" — `.gitignore` and `Makefile` are both
/// `""`, `rom.gb` is `"gb"`.
fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn key_order(key: SortKey, a: &Entry, b: &Entry) -> std::cmp::Ordering {
    match key {
        SortKey::Name => name_key(a).cmp(&name_key(b)),
        SortKey::Size => a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)),
        SortKey::Mtime => a.mtime.unwrap_or(0).cmp(&b.mtime.unwrap_or(0)),
        SortKey::Kind => (extension(&a.name), name_key(a)).cmp(&(extension(&b.name), name_key(b))),
    }
}

/// Byte offset of the final path component in an edit-buffer string (0 if it
/// has no separator).
fn final_component_start(s: &str) -> usize {
    match s.rfind(std::path::is_separator) {
        Some(i) => i + 1, // path separators are single-byte ASCII ('/' or '\')
        None => 0,
    }
}

/// Longest common prefix of a set of strings (empty if the set is empty).
fn longest_common_prefix(strs: &[&str]) -> String {
    let mut iter = strs.iter();
    let Some(first) = iter.next() else {
        return String::new();
    };
    let mut prefix = (*first).to_string();
    for s in iter {
        let mut end = 0;
        for (a, b) in prefix.chars().zip(s.chars()) {
            if a != b {
                break;
            }
            end += a.len_utf8();
        }
        prefix.truncate(end);
        if prefix.is_empty() {
            break;
        }
    }
    prefix
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
