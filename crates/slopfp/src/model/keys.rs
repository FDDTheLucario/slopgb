// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Key dispatch per focus, focus cycling, and the listing's mouse clicks.

use super::*;

impl Picker {
    /// Feed one semantic key. An open prompt takes it first; otherwise the
    /// text fields own their keys, and the three panes share the navigation /
    /// toggle / clipboard keys before their own (see the `on_key_*` helpers).
    #[must_use]
    pub fn on_key(&mut self, key: Key) -> Outcome {
        self.begin_action();
        if self.prompt.is_some() {
            return self.on_key_prompt(key);
        }
        match self.focus {
            Focus::PathBar => self.on_key_pathbar(key),
            Focus::SaveName => self.on_key_savename(key),
            focus => self.on_key_common(key).unwrap_or_else(|| match focus {
                Focus::Places => self.on_key_places(key),
                Focus::Tree => self.on_key_tree(key),
                _ => self.on_key_browse(key),
            }),
        }
    }

    /// Keys every pane shares: history / parent / refresh, the view toggles,
    /// new folder + paste, bookmarking, focus cycling and cancel. `None` when
    /// `key` is pane-specific.
    fn on_key_common(&mut self, key: Key) -> Option<Outcome> {
        match key {
            Key::Parent | Key::Backspace => self.go_parent(),
            Key::HistoryBack => self.history_back(),
            Key::HistoryForward => self.history_forward(),
            Key::Refresh => self.refresh(),
            Key::ToggleHidden => self.toggle_hidden(),
            Key::ToggleAllFiles => self.toggle_all_files(),
            Key::CycleSort => self.cycle_sort(),
            Key::ToggleSortDir => self.flip_sort_dir(),
            Key::FocusPath => self.set_focus(Focus::PathBar),
            Key::ToggleTree => self.toggle_tree(),
            Key::NewFolder => self.start_new_folder(),
            Key::Paste => self.paste(),
            Key::Tab => self.cycle_focus(true),
            Key::BackTab => self.cycle_focus(false),
            Key::Bookmark => return Some(self.toggle_bookmark()),
            Key::Cancel => return Some(Outcome::Cancelled),
            _ => return None,
        }
        Some(Outcome::None)
    }

    /// `Browse` focus: arrows/page/home/end move; Enter runs `resolve_enter`;
    /// Char feeds `typeahead` (or, in `Mode::Save`, starts editing the
    /// save-name field — Save mode has no other way to enter a filename, so a
    /// Char typed while browsing commits to naming rather than searching);
    /// Rename / Delete / Copy / Cut act on the highlighted entry.
    fn on_key_browse(&mut self, key: Key) -> Outcome {
        let page = self.viewport as isize;
        let len = self.visible().len() as isize;
        match key {
            Key::Up => self.move_sel(-1),
            Key::Down => self.move_sel(1),
            Key::PageUp => self.move_sel(-page),
            Key::PageDown => self.move_sel(page),
            Key::Home => self.move_sel(-len),
            Key::End => self.move_sel(len),
            Key::Enter => return self.execute_enter(),
            Key::Char(c) => {
                if self.mode == Mode::Save {
                    // A fresh name each time naming starts from the listing
                    // (the field keeps a buffer left by an earlier Cancel).
                    self.focus = Focus::SaveName;
                    self.save_name.clear();
                    self.save_name.push(c);
                } else {
                    self.typeahead(c);
                }
            }
            Key::Rename => self.start_rename(),
            Key::Delete => self.start_delete(),
            Key::Copy => self.clip_selected(false),
            Key::Cut => self.clip_selected(true),
            _ => {}
        }
        Outcome::None
    }

    /// `PathBar` focus: Char/Backspace edit `path_edit`; Tab completes (or,
    /// with nothing to complete, moves focus on); Enter goes to the typed
    /// path (`~` = home, relative = from `cwd`) and returns to the listing on
    /// success; Cancel or FocusPath return to the listing without going.
    fn on_key_pathbar(&mut self, key: Key) -> Outcome {
        match key {
            Key::Char(c) => self.path_edit.push(c),
            Key::Backspace => {
                self.path_edit.pop();
            }
            Key::Tab => match self.path_completion() {
                Some(completed) => {
                    let start = final_component_start(&self.path_edit);
                    self.path_edit.truncate(start);
                    self.path_edit.push_str(&completed);
                }
                None => self.cycle_focus(true),
            },
            Key::BackTab => self.cycle_focus(false),
            Key::Enter => {
                let path = super::nav::typed_path(&self.path_edit);
                if self.go(path) {
                    self.focus = Focus::Browse;
                }
            }
            Key::Cancel | Key::FocusPath => self.focus = Focus::Browse,
            _ => {}
        }
        Outcome::None
    }

    /// `SaveName` focus: Char/Backspace edit `save_name`; Enter submits it
    /// ([`Self::submit_save_name`]); Tab / BackTab move focus; Cancel
    /// returns to `Browse`.
    fn on_key_savename(&mut self, key: Key) -> Outcome {
        match key {
            Key::Char(c) => {
                self.save_name.push(c);
                self.overwrite_pending = false;
            }
            Key::Backspace => {
                self.save_name.pop();
                self.overwrite_pending = false;
            }
            Key::Enter => return self.submit_save_name(),
            Key::Tab => self.cycle_focus(true),
            Key::BackTab => self.cycle_focus(false),
            Key::Cancel => {
                self.focus = Focus::Browse;
                self.overwrite_pending = false;
            }
            _ => {}
        }
        Outcome::None
    }

    /// Enter in the save-name field: the name of a folder opens it (with a
    /// fresh name); otherwise pick `cwd/save_name`, asking once first when
    /// something is already there.
    fn submit_save_name(&mut self) -> Outcome {
        if self.save_name.is_empty() {
            return Outcome::None;
        }
        let target = self.cwd.join(&self.save_name);
        let listed_dir = self
            .entries
            .iter()
            .any(|e| e.is_dir && e.name == self.save_name);
        if listed_dir || crate::source::is_dir(&target) {
            if self.go(target) {
                self.save_name.clear();
            }
            return Outcome::None;
        }
        // The listing may be stale (a file saved since it was read), so the
        // disk is asked too; anything there, or unknowable, asks first.
        let exists = self.entries.iter().any(|e| e.name == self.save_name)
            || crate::source::occupied(&target);
        if exists && !self.overwrite_pending {
            self.overwrite_pending = true;
            Outcome::None
        } else {
            Outcome::Picked(target)
        }
    }

    // ---- focus ----------------------------------------------------------

    /// Move keyboard focus to `focus` (a host click on a pane or field). A
    /// pane without room, or the save-name field outside Save mode, is
    /// refused. Entering the path bar loads `cwd` into its edit buffer.
    pub fn set_focus(&mut self, focus: Focus) {
        let allowed = match focus {
            Focus::Places => self.places_scroll.rows > 0,
            Focus::Tree => self.tree_visible(),
            Focus::SaveName => self.mode == Mode::Save,
            Focus::Browse | Focus::PathBar => true,
        };
        if !allowed {
            return;
        }
        if focus == Focus::PathBar && self.focus != Focus::PathBar {
            self.path_edit = self.cwd.display().to_string();
        }
        self.focus = focus;
    }

    /// Tab order: Places → Tree → Browse → (Save mode: the save name →) the
    /// path bar, wrapping, skipping hidden panes.
    pub(crate) fn cycle_focus(&mut self, forward: bool) {
        let order: Vec<Focus> = [
            Focus::Places,
            Focus::Tree,
            Focus::Browse,
            Focus::SaveName,
            Focus::PathBar,
        ]
        .into_iter()
        .filter(|f| match f {
            Focus::Places => self.places_scroll.rows > 0,
            Focus::Tree => self.tree_visible(),
            Focus::SaveName => self.mode == Mode::Save,
            _ => true,
        })
        .collect();
        let n = order.len();
        let i = order.iter().position(|f| *f == self.focus).unwrap_or(0);
        let next = if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        };
        self.set_focus(order[next]);
    }

    /// Show / hide the tree pane (focus leaves it when hidden).
    pub(crate) fn toggle_tree(&mut self) {
        self.tree_on = !self.tree_on;
        if !self.tree_on && self.focus == Focus::Tree {
            self.focus = Focus::Browse;
        }
    }

    // ---- listing mouse ----------------------------------------------------

    /// Mouse: highlight the visible row at absolute index `idx` and focus the
    /// listing (no-op if out of range). Clears type-ahead.
    pub fn on_click(&mut self, idx: usize) {
        self.begin_action();
        if idx < self.visible().len() {
            self.sel = idx;
            self.search.clear();
            self.clamp_scroll();
            self.focus = Focus::Browse;
        }
    }

    /// Mouse: activate (double-click / open) the visible row at `idx` — same
    /// effect as selecting it then pressing Enter. No-op (same contract as
    /// [`Self::on_click`]) if `idx` is out of range, rather than running
    /// `execute_enter` against a stale selection.
    #[must_use]
    pub fn on_activate(&mut self, idx: usize) -> Outcome {
        if idx >= self.visible().len() {
            return Outcome::None;
        }
        self.on_click(idx);
        self.execute_enter()
    }
}
