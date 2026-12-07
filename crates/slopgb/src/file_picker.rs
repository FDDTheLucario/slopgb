// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The in-app file manager: `slopfp`'s pure state machine drawn over the game
//! window. It is the file picker for every file purpose (Load ROM / Save &
//! Load state / symbols / bootrom paths / CDL / cheats / settings / the
//! plugins dir) — self-contained, with no dependency on a system dialog
//! utility. Slots into the same sites as the typed
//! [`crate::ui::dialog::InputDialog`] path modal (see `app_path.rs`,
//! `app_keys.rs`, `app_menu.rs::on_game_click`, and the game redraw); the
//! typed modal now handles only the non-file purposes (link / MCP port).
//!
//! Layout (`layout`): title, a navigation band (back / forward / up / reload
//! and the breadcrumbs or the editable path), a toolbar, then places, tree
//! and listing side by side (the tree, then places, drop out when the window
//! is narrow), the field band (save name / open / select folder and cancel,
//! or a prompt's answer), the status line and the key hints. `chrome` draws
//! the bands, `panes` the three panes; each registers its click targets in
//! `FilePicker::hits` for [`FilePicker::on_click`]. Behaviour lives in
//! `slopfp`; see `docs/ui-state/file-picker.md`.

use std::path::PathBuf;

use slopfp::{Focus, Key, Mode, Outcome, Picker, SortKey};
use winit::keyboard::{KeyCode, ModifiersState};

use crate::PathPurpose;
use crate::ui::Theme;
use crate::ui::canvas::{Canvas, Rect};

mod chrome;
mod layout;
mod panes;

/// What a click on a drawn element does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Hit {
    /// A navigation / toolbar button: focus the listing, then feed the key.
    Tool(Key),
    /// A prompt's answer button: feed the key to the open prompt.
    Prompt(Key),
    Crumb(PathBuf),
    Sort(SortKey),
    /// Absolute row of the places panel / tree / listing.
    Place(usize),
    Tree(usize),
    TreeToggle(usize),
    Row(usize),
    /// A pane's or field's blank area: focus it.
    Focus(Focus),
    /// The field band's Open / Save / Select-this-folder button.
    Accept,
    Close,
}

/// Click targets of the last render, searched first to last.
type Hits = Vec<(Rect, Hit)>;

pub(crate) struct FilePicker {
    picker: Picker,
    purpose: PathPurpose,
    /// Every click target drawn by the last `render`, most specific first
    /// (a row before its pane's background).
    hits: Hits,
}

impl FilePicker {
    #[must_use]
    pub(crate) fn new(purpose: PathPurpose, picker: Picker) -> Self {
        Self {
            picker,
            purpose,
            hits: Vec::new(),
        }
    }

    /// What an [`Outcome::Picked`] from this picker should be run as.
    #[must_use]
    pub(crate) fn purpose(&self) -> PathPurpose {
        self.purpose
    }

    /// Feed a key. The click targets of the last render are dropped: the key
    /// may have opened a prompt or changed the listing, and a click landing
    /// before the next redraw must not hit what used to be drawn there.
    pub(crate) fn feed_key(&mut self, key: Key) -> Outcome {
        self.hits.clear();
        self.picker.on_key(key)
    }

    /// [`Self::feed_key`] for a keyboard event: an auto-repeat is ignored
    /// while a prompt is open, so a held key can never answer one.
    pub(crate) fn feed_key_event(&mut self, key: Key, repeat: bool) -> Outcome {
        if repeat && self.picker.prompt_open() {
            return Outcome::None;
        }
        self.feed_key(key)
    }

    /// Show a host-side failure on the picker's status line.
    pub(crate) fn report_error(&mut self, msg: impl Into<String>) {
        self.picker.report_error(msg);
    }

    /// Draw the picker over a `window_w` x `window_h` surface and record the
    /// click targets. While a prompt is open only its answer buttons stay
    /// clickable.
    pub(crate) fn render(&mut self, c: &mut Canvas, window_w: i32, window_h: i32, theme: &Theme) {
        let tree_on = self.picker.tree_enabled();
        let lay = layout::layout(window_w, window_h, tree_on);
        self.picker.set_panes(
            lay.places.map_or(0, layout::pane_rows),
            lay.tree.map_or(0, layout::pane_rows),
        );
        let v = self.picker.view(layout::list_rows(lay.list));
        let hits = &mut self.hits;
        hits.clear();
        c.fill_rect(lay.panel, theme.bg);
        theme.frame(c, lay.panel, theme.border);
        // Text is clipped by the canvas, not by each band, so keep it all
        // inside the panel at small window sizes.
        let prev_clip = c.push_clip(lay.panel);
        chrome::title(c, lay.title, &v, theme);
        chrome::nav(c, lay.nav, &v, theme, hits);
        chrome::toolbar(c, lay.tools, &v, tree_on, theme, hits);
        if let Some(r) = lay.places {
            panes::places(c, r, &v.places, v.focus == Focus::Places, theme, hits);
        }
        if let Some(r) = lay.tree {
            panes::tree(c, r, &v.tree, v.focus == Focus::Tree, theme, hits);
        }
        panes::list(c, lay.list, &v, v.focus == Focus::Browse, theme, hits);
        chrome::field(c, lay.field, &v, self.picker.mode(), theme, hits);
        chrome::status(c, lay.status, &v, theme);
        chrome::hint(c, lay.hint, &v, theme);
        c.set_clip(prev_clip);
        if v.prompt.is_some() {
            hits.retain(|(_, h)| matches!(h, Hit::Prompt(_)));
        }
    }

    /// Route a left click at `(px, py)` to the first target under it;
    /// `double` activates a listing row (open folder / pick file). Once a
    /// target is resolved the click targets are dropped until the next
    /// render: the click may have closed a prompt or changed the listing, so
    /// a second click before the redraw must not hit what used to be drawn.
    pub(crate) fn on_click(&mut self, px: i32, py: i32, double: bool) -> Outcome {
        let Some(hit) = self
            .hits
            .iter()
            .find(|(r, _)| r.contains(px, py))
            .map(|(_, h)| h.clone())
        else {
            return Outcome::None;
        };
        self.hits.clear();
        let p = &mut self.picker;
        match hit {
            Hit::Tool(key) => {
                p.set_focus(Focus::Browse);
                return p.on_key(key);
            }
            Hit::Prompt(key) => return p.on_key(key),
            Hit::Row(i) if double => return p.on_activate(i),
            Hit::Row(i) => p.on_click(i),
            Hit::Crumb(path) => p.go_to(path),
            Hit::Sort(key) => p.sort_by(key),
            Hit::Place(row) => p.on_place_click(row),
            Hit::Tree(row) => p.on_tree_click(row),
            Hit::TreeToggle(row) => p.on_tree_toggle(row),
            Hit::Focus(f) => p.set_focus(f),
            Hit::Accept => return self.accept(),
            Hit::Close => return Outcome::Cancelled,
        }
        Outcome::None
    }

    /// The field band's main button: Open = Enter on the highlighted entry,
    /// Save = Enter in the name field, Directory = pick the current folder.
    fn accept(&mut self) -> Outcome {
        let p = &mut self.picker;
        match p.mode() {
            Mode::Open => {
                p.set_focus(Focus::Browse);
                p.on_key(Key::Enter)
            }
            Mode::Save => {
                p.set_focus(Focus::SaveName);
                p.on_key(Key::Enter)
            }
            Mode::Directory => p.pick_cwd(),
        }
    }
}

/// The extensions (no dot) a purpose's picker lists by default; the
/// "All files" toggle shows everything. Empty = no filter (save targets, and
/// state files, which have no fixed extension).
#[must_use]
pub(crate) fn filters(purpose: PathPurpose) -> &'static [&'static str] {
    match purpose {
        PathPurpose::LoadRom => &["gb", "gbc", "sgb", "cgb"],
        PathPurpose::Bootrom(_) => &["bin", "gb", "rom"],
        PathPurpose::SymbolFile => &["sym"],
        PathPurpose::CdlLoad => &["cdl"],
        PathPurpose::CheatLoad => &["cht"],
        PathPurpose::SettingsImportBgb => &["ini"],
        PathPurpose::CameraImage => &["pgm", "ppm", "pnm", "bmp"],
        _ => &[],
    }
}

/// Translate a winit key into the picker's semantic [`Key`], mirroring
/// `main::dialog_key_from` (the typed-modal translator this picker sits
/// alongside). `text` is the winit `KeyEvent::text` (a printable char, if
/// any); `mods` gates the Ctrl / Alt / Shift shortcuts listed on the hint
/// line drawn by `chrome::hint`.
#[must_use]
pub(crate) fn winit_key_to_picker(
    code: KeyCode,
    text: Option<&str>,
    mods: ModifiersState,
) -> Option<Key> {
    let (ctrl, alt, shift) = (mods.control_key(), mods.alt_key(), mods.shift_key());
    let key = match code {
        KeyCode::ArrowLeft if alt => Key::HistoryBack,
        KeyCode::ArrowRight if alt => Key::HistoryForward,
        KeyCode::ArrowUp if alt => Key::Parent,
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        KeyCode::ArrowLeft => Key::Left,
        KeyCode::ArrowRight => Key::Right,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::Enter | KeyCode::NumpadEnter => Key::Enter,
        // Up a level outside the text fields; a normal delete inside them.
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Escape => Key::Cancel,
        KeyCode::Tab if shift => Key::BackTab,
        KeyCode::Tab => Key::Tab,
        KeyCode::F2 => Key::Rename,
        KeyCode::F5 => Key::Refresh,
        KeyCode::Delete => Key::Delete,
        KeyCode::KeyN if ctrl && shift => Key::NewFolder,
        KeyCode::KeyH if ctrl => Key::ToggleHidden,
        KeyCode::KeyL if ctrl => Key::FocusPath,
        KeyCode::KeyK if ctrl => Key::CycleSort,
        KeyCode::KeyR if ctrl => Key::ToggleSortDir,
        KeyCode::KeyA if ctrl => Key::ToggleAllFiles,
        KeyCode::KeyC if ctrl => Key::Copy,
        KeyCode::KeyX if ctrl => Key::Cut,
        KeyCode::KeyV if ctrl => Key::Paste,
        KeyCode::KeyD if ctrl => Key::Bookmark,
        KeyCode::KeyT if ctrl => Key::ToggleTree,
        _ => {
            let ch = text?.chars().next()?;
            return (!ch.is_control()).then_some(Key::Char(ch));
        }
    };
    Some(key)
}

#[cfg(test)]
#[path = "file_picker_tests.rs"]
mod tests;
