// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The per-frame [`View`]: the host says how many rows each pane gets, then
//! reads one drawable snapshot.

use super::fmt::{fmt_mtime, fmt_size};
use super::*;

impl Picker {
    /// Rows the places panel and the tree get this frame; 0 = not shown (no
    /// room, or the host has no such pane). Focus leaves a pane that lost its
    /// room. Call before [`Self::view`].
    pub fn set_panes(&mut self, places_rows: usize, tree_rows: usize) {
        self.places_scroll.rows = places_rows;
        self.tree.scroll.rows = tree_rows;
        let lost = match self.focus {
            Focus::Places => places_rows == 0,
            Focus::Tree => !self.tree_visible(),
            _ => false,
        };
        if lost {
            self.focus = Focus::Browse;
        }
    }

    /// The user's show-tree toggle — the host reads it to decide whether to
    /// lay out a tree column at all.
    #[must_use]
    pub fn tree_enabled(&self) -> bool {
        self.tree_on
    }

    /// Build the drawable [`View`] for a listing window of `viewport_rows`
    /// rows, and record that height so later `PageUp`/`PageDown` use the real
    /// page size. Takes `&mut self` because a picker is a live widget: the host
    /// calls this once per frame with its actual row count, which is exactly
    /// when the page size is known (and a visible tree syncs to `cwd`).
    // ponytail: visible() is re-sorted here and again inside clamp_scroll — two
    // sorts/frame on a directory listing, trivially cheap; revisit only if a
    // huge dir ever shows up on a profile.
    pub fn view(&mut self, viewport_rows: usize) -> View {
        self.viewport = viewport_rows.max(1);
        self.clamp_scroll();
        let places = self.places_view();
        let tree = self.tree_view();
        let visible = self.visible();
        let total = visible.len();
        let offset = self.offset;
        let end = (offset + self.viewport).min(total);
        let rows: Vec<Row> = visible[offset..end]
            .iter()
            .map(|e| Row {
                name: e.name.clone(),
                is_dir: e.is_dir,
                size: fmt_size(e.size),
                mtime: fmt_mtime(e.mtime),
            })
            .collect();
        let highlight = self.sel.checked_sub(offset).filter(|h| *h < rows.len());
        View {
            title: self.title.clone(),
            path_bar: if self.focus == Focus::PathBar {
                self.path_edit.clone()
            } else {
                self.cwd.display().to_string()
            },
            path_focused: self.focus == Focus::PathBar,
            crumbs: self.crumbs(),
            focus: self.focus,
            rows,
            highlight,
            offset,
            total,
            places,
            tree,
            status: self.status_line(&visible),
            error: self.error,
            save_name: (self.mode == Mode::Save).then(|| self.save_name.clone()),
            overwrite_pending: self.overwrite_pending,
            prompt: self.prompt.as_ref().map(ops::Prompt::view),
            can_back: !self.back.is_empty(),
            can_forward: !self.forward.is_empty(),
            can_parent: self.cwd.parent().is_some(),
            can_paste: self.clipboard.is_some(),
            bookmarked: self.bookmarks.contains(&self.cwd),
            sort_key: self.sort_key,
            sort_dir: self.sort_dir,
            show_hidden: self.show_hidden,
            all_files: self.all_files || self.filters.is_empty(),
            filters: self.filters.clone(),
        }
    }

    /// The last action's message, else `N items | <selection> <size> |
    /// <clipboard> | find: <type-ahead>`.
    fn status_line(&self, visible: &[&Entry]) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        let total = visible.len();
        let mut s = format!("{total} item{}", if total == 1 { "" } else { "s" });
        if let Some(e) = visible.get(self.sel) {
            s.push_str(&format!(" | {}", e.name));
            if !e.is_dir {
                s.push_str(&format!(" {}", fmt_size(e.size)));
            }
        }
        if let Some(c) = &self.clipboard {
            let verb = if c.cut { "cut" } else { "copied" };
            s.push_str(&format!(" | {verb}: {}", label_of(&c.path)));
        }
        if !self.search.is_empty() {
            s.push_str(&format!(" | find: {}", self.search));
        }
        s
    }
}
