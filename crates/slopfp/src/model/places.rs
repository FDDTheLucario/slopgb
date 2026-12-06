// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The places panel: the discovered folders + devices, then the host's recent
//! directories and bookmarks, each section under a header row. Up/Down move
//! between places (headers are skipped), Enter or a click opens one, and
//! Delete removes a bookmark. Every bookmark change is handed to the host as
//! [`Outcome::Bookmarks`] to persist.

use super::*;

impl Picker {
    /// Every place in display order: grouped by section, supply order within.
    pub(crate) fn all_places(&self) -> Vec<Place> {
        let mut v = self.places.clone();
        v.extend(
            self.recent
                .iter()
                .map(|p| Place::at(p.clone(), Section::Recent)),
        );
        v.extend(
            self.bookmarks
                .iter()
                .map(|p| Place::at(p.clone(), Section::Bookmarks)),
        );
        v.sort_by_key(|p| p.section);
        v
    }

    /// Places focus: move between places, Enter opens, Delete removes a
    /// bookmark.
    pub(crate) fn on_key_places(&mut self, key: Key) -> Outcome {
        let n = self.all_places().len();
        let page = self.places_scroll.rows.max(1) as isize;
        let sel = self.places_scroll.sel;
        self.places_scroll.sel = match key {
            Key::Up => step(sel, -1, n),
            Key::Down => step(sel, 1, n),
            Key::PageUp => step(sel, -page, n),
            Key::PageDown => step(sel, page, n),
            Key::Home => 0,
            Key::End => n.saturating_sub(1),
            Key::Enter => {
                self.open_place(sel);
                return Outcome::None;
            }
            Key::Delete => return self.remove_bookmark_at(sel),
            _ => return Outcome::None,
        };
        Outcome::None
    }

    fn open_place(&mut self, i: usize) {
        if let Some(p) = self.all_places().into_iter().nth(i) {
            self.go(p.path);
        }
    }

    /// Mouse: open the place on panel row `row` (absolute, header rows
    /// counted) and focus the panel. A header row does nothing.
    pub fn on_place_click(&mut self, row: usize) {
        self.begin_action();
        let places = self.all_places();
        if let Some(Some(i)) = place_layout(&places).get(row).copied() {
            self.places_scroll.sel = i;
            self.set_focus(Focus::Places);
            self.open_place(i);
        }
    }

    /// Bookmark `cwd`, or remove it when already bookmarked.
    pub(crate) fn toggle_bookmark(&mut self) -> Outcome {
        if let Some(i) = self.bookmarks.iter().position(|b| *b == self.cwd) {
            self.bookmarks.remove(i);
            self.note(format!("removed bookmark {}", self.cwd.display()));
        } else {
            self.bookmarks.push(self.cwd.clone());
            self.note(format!("bookmarked {}", self.cwd.display()));
        }
        Outcome::Bookmarks(self.bookmarks.clone())
    }

    /// Remove the bookmark at place index `i` (anything else: no-op).
    fn remove_bookmark_at(&mut self, i: usize) -> Outcome {
        let places = self.all_places();
        let Some(place) = places.get(i).filter(|p| p.section == Section::Bookmarks) else {
            return Outcome::None;
        };
        self.bookmarks.retain(|b| *b != place.path);
        self.places_scroll.sel = i.min(places.len().saturating_sub(2));
        self.note(format!("removed bookmark {}", place.path.display()));
        Outcome::Bookmarks(self.bookmarks.clone())
    }

    /// The current bookmarks (what the last [`Outcome::Bookmarks`] carried).
    #[must_use]
    pub fn bookmarks(&self) -> &[PathBuf] {
        &self.bookmarks
    }

    /// The places window for [`View`]. Off the panel, the highlight follows
    /// `cwd` (shown only when `cwd` is a place); on it, the user's selection.
    pub(crate) fn places_view(&mut self) -> Pane<PlaceRow> {
        let rows = self.places_scroll.rows;
        if rows == 0 {
            return Pane::default();
        }
        let places = self.all_places();
        let layout = place_layout(&places);
        if self.focus != Focus::Places {
            if let Some(i) = places.iter().position(|p| p.path == self.cwd) {
                self.places_scroll.sel = i;
            }
        }
        let sel = self.places_scroll.sel.min(places.len().saturating_sub(1));
        self.places_scroll.sel = sel;
        let sel_row = layout.iter().position(|r| *r == Some(sel)).unwrap_or(0);
        // Keep a section's header in view when its first place is selected.
        let anchor = if sel_row > 0 && layout[sel_row - 1].is_none() {
            sel_row - 1
        } else {
            sel_row
        };
        let offset = scroll_offset(anchor, self.places_scroll.offset, rows, layout.len());
        let offset = scroll_offset(sel_row, offset, rows, layout.len());
        self.places_scroll.offset = offset;
        let end = (offset + rows).min(layout.len());
        let shown =
            self.focus == Focus::Places || places.get(sel).is_some_and(|p| p.path == self.cwd);
        Pane {
            rows: (offset..end)
                .map(|r| match layout[r] {
                    Some(i) => PlaceRow {
                        label: places[i].label.clone(),
                        header: false,
                    },
                    // A header always precedes a place of its section.
                    None => PlaceRow {
                        label: layout[r + 1]
                            .map_or("", |i| places[i].section.title())
                            .to_string(),
                        header: true,
                    },
                })
                .collect(),
            highlight: sel_row
                .checked_sub(offset)
                .filter(|h| shown && *h < end - offset),
            offset,
            total: layout.len(),
        }
    }
}

/// The panel's rows: `None` for a section header (one before each section's
/// first place), `Some(i)` for place `i`.
pub(crate) fn place_layout(places: &[Place]) -> Vec<Option<usize>> {
    let mut rows = Vec::with_capacity(places.len() + 4);
    for (i, p) in places.iter().enumerate() {
        if i == 0 || places[i - 1].section != p.section {
            rows.push(None);
        }
        rows.push(Some(i));
    }
    rows
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
