// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! # slopfp
//!
//! A **pure** file-manager state machine + view-model. It never draws, never
//! knows about winit / softbuffer / a terminal / any framework, and pulls in
//! **zero dependencies** (std only, `forbid(unsafe_code)`). The host owns the
//! screen: it feeds semantic [`Key`] events (and clicks) in, and each frame
//! reads a [`View`] out and renders it however it likes (a pixel buffer, a
//! TUI, HTML...).
//!
//! That split is the entire design:
//! * [`model`] — pure logic over in-memory state: the sorted/filtered listing,
//!   selection, type-ahead, path editing, the places panel, the directory tree,
//!   back/forward history, the clipboard and the confirm/name prompts.
//!   Testable by building a [`Picker`] with [`Picker::with_entries`].
//! * [`source`] — the only module that touches `std::fs`: read a directory,
//!   discover places + mounts, and the file operations (make folder, rename,
//!   copy, move, trash, delete). Tested against real temp dirs.
//! * this file — the shared types and the [`Picker`] struct + its constructors.
//!
//! ## Host contract
//! ```ignore
//! let mut p = Picker::new(Mode::Open, start_dir, &["gb", "gbc"])
//!     .with_recent(recent_dirs)
//!     .with_bookmarks(saved_bookmarks);
//! // per input event, translate your framework's event to a `Key`:
//! match p.on_key(Key::Down) {
//!     Outcome::Picked(path) => .., Outcome::Cancelled => ..,
//!     Outcome::Bookmarks(list) => /* persist it */, Outcome::None => ..
//! }
//! // per frame: say how many rows each pane gets (0 = no room), then render.
//! p.set_panes(places_rows, if p.tree_enabled() { tree_rows } else { 0 });
//! let v = p.view(list_rows);
//! ```
//! A directory change is a side effect of a key or click (it reads the new
//! directory via [`source`]); the caller does nothing special for it.

#![forbid(unsafe_code)]

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

pub mod model;
pub mod source;

pub use model::nav::absolute;
use model::ops::{Clip, Prompt};
use model::tree::Tree;

/// One row in the current directory listing. `size`/`mtime` are `None` for
/// entries whose metadata could not be read (still shown — never a hard error).
/// `mtime` is seconds since the Unix epoch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name for display (lossy when the real one is not UTF-8).
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub mtime: Option<u64>,
    /// The exact on-disk name when `name` is only a lossy rendering of it
    /// (not valid UTF-8); `None` when `name` is exact. Every path built for a
    /// file operation uses [`Entry::os_name`], never `name`.
    pub raw: Option<OsString>,
}

impl Entry {
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        is_dir: bool,
        size: Option<u64>,
        mtime: Option<u64>,
    ) -> Self {
        Self {
            name: name.into(),
            is_dir,
            size,
            mtime,
            raw: None,
        }
    }

    /// The name exactly as it is on disk.
    #[must_use]
    pub fn os_name(&self) -> &OsStr {
        self.raw.as_deref().unwrap_or(self.name.as_ref())
    }
}

/// Moves an entry to the trash. [`source::trash`] by default; replaceable
/// with [`Picker::with_trash`] (a host's own trash, or a test stand-in that
/// never reaches the user's real one). `Unsupported` means no trash can take
/// the entry, which leads to the permanent-delete prompt.
pub type TrashFn = fn(&Path) -> io::Result<()>;

/// The trash unit tests get by default: it takes nothing.
#[cfg(test)]
fn test_trash(_: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no trash in unit tests",
    ))
}

/// Open (return an existing file) vs Save (return `cwd`/typed-name, overwrite-
/// confirmed) vs Directory (browse folders and return one — files are shown but
/// not selectable; the host offers a "select this folder" action wired to
/// [`Picker::pick_cwd`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Open,
    Save,
    Directory,
}

/// Column the listing is ordered by. Directories always sort before files
/// regardless of key (a stable file-manager invariant).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Mtime,
    Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

/// Which widget receives keys: the places panel, the directory tree, the
/// listing (`Browse`), the editable path bar, or the Save filename field.
/// `Tab` / `BackTab` cycle Places → Tree → Browse → (Save mode: SaveName →)
/// PathBar, skipping any pane
/// the host gave no room (see [`Picker::set_panes`]). An open prompt (rename,
/// delete confirm, ...) takes every key regardless of focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Places,
    Tree,
    Browse,
    PathBar,
    SaveName,
}

/// A semantic input event. The host maps its framework's keys/mouse to these
/// (e.g. winit `KeyCode::ArrowUp` -> `Key::Up`, a printable `key.text` char ->
/// `Key::Char(c)`). Keeping this framework-neutral is what makes the crate
/// reusable — mirror the slopgb `winit_key_to_picker` translator in your
/// adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    /// Tree: collapse, or step to the parent node. Ignored elsewhere.
    Left,
    /// Tree: expand, or step to the first child. Ignored elsewhere.
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    /// Open the highlighted dir / pick the highlighted file / go to the
    /// highlighted place / toggle the highlighted tree node / submit the path
    /// bar, the save name or a prompt.
    Enter,
    /// Go to the parent directory (Alt+Up). `Backspace` does the same outside
    /// the text fields.
    Parent,
    /// Back / forward through the visited-directory history (Alt+Left/Right).
    HistoryBack,
    HistoryForward,
    /// Esc: close a prompt or leave a text field first, else cancel the picker.
    Cancel,
    Char(char),
    Backspace,
    /// Next focus (in the path bar: complete first, when a completion exists).
    Tab,
    /// Previous focus.
    BackTab,
    ToggleHidden,
    /// Flip between the purpose's extension filter and every file.
    ToggleAllFiles,
    CycleSort,
    ToggleSortDir,
    /// Toggle the editable path bar (focus it, or return to the listing).
    FocusPath,
    /// Show / hide the directory tree pane.
    ToggleTree,
    /// Re-read the current directory (and the tree) from disk.
    Refresh,
    /// Prompt for a new folder name in the current directory.
    NewFolder,
    /// Prompt to rename the highlighted entry (listing focus).
    Rename,
    /// Listing focus: confirm, then move the highlighted entry to the trash.
    /// Places focus: remove the highlighted bookmark.
    Delete,
    /// Put the highlighted entry on the picker's clipboard (listing focus).
    Copy,
    Cut,
    /// Copy / move the clipboard entry into the current directory.
    Paste,
    /// Bookmark the current directory, or remove it if already bookmarked.
    Bookmark,
}

/// The result of feeding a [`Key`] or a click. `Picked` / `Cancelled` mean
/// the host should close the picker; `None` means keep it open. `Bookmarks`
/// also keeps it open and carries the full new bookmark list for the host to
/// persist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    Picked(PathBuf),
    Cancelled,
    Bookmarks(Vec<PathBuf>),
}

/// A places-panel group, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    /// Home + the standard user folders.
    Places,
    /// `/` and the user-facing mounts (drives on Windows, volumes on macOS).
    Devices,
    /// Recent directories supplied by the host.
    Recent,
    /// User bookmarks supplied (and persisted) by the host.
    Bookmarks,
}

impl Section {
    /// The section's header label.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Section::Places => "Places",
            Section::Devices => "Devices",
            Section::Recent => "Recent",
            Section::Bookmarks => "Bookmarks",
        }
    }
}

/// One jump target in the places panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub label: String,
    pub path: PathBuf,
    pub section: Section,
}

impl Place {
    /// A place labelled with its path's last component (`/` for a root).
    #[must_use]
    pub fn at(path: impl Into<PathBuf>, section: Section) -> Self {
        let path = path.into();
        Self {
            label: label_of(&path),
            path,
            section,
        }
    }
}

/// A path's display label: its last component, or the whole path for a root
/// (`/`, `C:\`).
#[must_use]
pub(crate) fn label_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// A drawable snapshot of picker state — the ONLY thing the host renders. All
/// formatting (human size, mtime) is already done here so the host just draws
/// strings; it holds no references into the picker, so it is trivially cloned
/// or handed across a frame boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub title: String,
    /// The current directory, or the in-progress edit buffer when the path bar
    /// is focused.
    pub path_bar: String,
    pub path_focused: bool,
    /// The current directory split into clickable segments, root first.
    pub crumbs: Vec<Crumb>,
    pub focus: Focus,
    /// Exactly the visible window (`viewport_rows` at most), already sliced by
    /// the scroll offset.
    pub rows: Vec<Row>,
    /// Index **within `rows`** of the highlighted entry, or `None` if the window
    /// is empty or the selection is off-window.
    pub highlight: Option<usize>,
    pub offset: usize,
    pub total: usize,
    /// Places panel window (headers included as rows).
    pub places: Pane<PlaceRow>,
    /// Directory tree window; empty when the tree is hidden or has no room.
    pub tree: Pane<TreeRow>,
    /// One status line: item count + the selection's size + the clipboard, or
    /// a message from the last action (an error when `error` is set).
    pub status: String,
    pub error: bool,
    /// `Some(filename_buffer)` in [`Mode::Save`]; `None` in Open mode. When
    /// `overwrite_pending` is set the host should show a confirm hint.
    pub save_name: Option<String>,
    pub overwrite_pending: bool,
    /// An open confirm / name prompt; it takes every key until closed.
    pub prompt: Option<PromptView>,
    pub can_back: bool,
    pub can_forward: bool,
    pub can_parent: bool,
    pub can_paste: bool,
    pub bookmarked: bool,
    pub sort_key: SortKey,
    pub sort_dir: SortDir,
    pub show_hidden: bool,
    /// Every file is shown (the extension filter is off or there is none).
    pub all_files: bool,
    /// The purpose's extensions (lowercase, no dot); empty = no filter exists.
    pub filters: Vec<String>,
}

/// One rendered listing row. `size`/`mtime` are preformatted display strings
/// (empty for directories or unreadable metadata).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub is_dir: bool,
    pub size: String,
    pub mtime: String,
}

/// A scrolled window over a side pane: `rows` is the visible slice,
/// `highlight` an index within it, `offset` the slice's start (so a click on
/// row-in-view `r` is absolute row `offset + r`), `total` the full length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pane<T> {
    pub rows: Vec<T>,
    pub highlight: Option<usize>,
    pub offset: usize,
    pub total: usize,
}

impl<T> Default for Pane<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            highlight: None,
            offset: 0,
            total: 0,
        }
    }
}

/// A places-panel row: a section header or a jump target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceRow {
    pub label: String,
    pub header: bool,
}

/// A directory-tree row. `expanded` is `None` for a node known to have no
/// subdirectories, else whether its children are shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub label: String,
    pub depth: usize,
    pub expanded: Option<bool>,
}

/// One breadcrumb segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: PathBuf,
}

/// An open prompt: the question, the editable answer (a name, or the word
/// the permanent delete asks for; `None` for a yes/no confirm), and
/// `danger` for an irreversible action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptView {
    pub message: String,
    pub input: Option<String>,
    pub danger: bool,
}

/// What pressing Enter on the current selection means, resolved **purely** (no
/// fs). `on_key` executes it: `Navigate` reads the new dir via [`source`],
/// `Pick` becomes an [`Outcome::Picked`]. Split out so the intent is unit
/// testable without a disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EnterAction {
    Navigate(PathBuf),
    Pick(PathBuf),
    None,
}

/// Selection + scroll state of a side pane. `rows` is the host-given viewport
/// height; 0 means the pane is not shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Scroll {
    pub(crate) sel: usize,
    pub(crate) offset: usize,
    pub(crate) rows: usize,
}

/// The picker. Construct with [`Picker::new`] (reads the start dir from disk) or
/// [`Picker::with_entries`] (pure, for tests). Fields are `pub(crate)` so the
/// [`model`] impl and its sibling tests can reach them; the public surface is
/// the methods on the [`model`] impl blocks.
pub struct Picker {
    pub(crate) mode: Mode,
    pub(crate) cwd: PathBuf,
    /// Raw listing as read (unsorted, unfiltered); [`model`] derives the visible
    /// list on demand.
    pub(crate) entries: Vec<Entry>,
    /// Selection index into the *visible* (sorted+filtered) list.
    pub(crate) sel: usize,
    /// Scroll offset into the visible list.
    pub(crate) offset: usize,
    /// Last `viewport_rows` seen by [`View`]; page keys use it. Defaults to 1.
    pub(crate) viewport: usize,
    pub(crate) sort_key: SortKey,
    pub(crate) sort_dir: SortDir,
    pub(crate) show_hidden: bool,
    /// Lowercased extensions (no dot) to keep; empty = no extension filtering.
    pub(crate) filters: Vec<String>,
    /// When true, the extension filter is ignored (show every file).
    pub(crate) all_files: bool,
    /// Type-ahead accumulator (Browse focus); cleared by any nav key.
    pub(crate) search: String,
    pub(crate) focus: Focus,
    /// Path-bar edit buffer (valid when `focus == PathBar`).
    pub(crate) path_edit: String,
    /// Save filename buffer (Save mode).
    pub(crate) save_name: String,
    /// Set after an Enter that targets an existing file in Save mode; a second
    /// Enter confirms the overwrite.
    pub(crate) overwrite_pending: bool,
    pub(crate) title: String,
    /// Message from the last action (cleared when the next one starts).
    pub(crate) status: String,
    /// `status` reports a failure.
    pub(crate) error: bool,
    /// Standard folders + devices, discovered by [`source::places`].
    pub(crate) places: Vec<Place>,
    /// Host-supplied recent directories.
    pub(crate) recent: Vec<PathBuf>,
    /// Host-supplied bookmarks; every change is reported as
    /// [`Outcome::Bookmarks`].
    pub(crate) bookmarks: Vec<PathBuf>,
    /// Places selection: `sel` indexes the jump targets (headers skipped).
    pub(crate) places_scroll: Scroll,
    pub(crate) tree: Tree,
    /// The user's show-tree toggle (the host may still give it no room).
    pub(crate) tree_on: bool,
    /// Visited directories behind / ahead of `cwd`.
    pub(crate) back: Vec<PathBuf>,
    pub(crate) forward: Vec<PathBuf>,
    pub(crate) clipboard: Option<Clip>,
    pub(crate) prompt: Option<Prompt>,
    pub(crate) trash: TrashFn,
}

impl Picker {
    /// Build a picker rooted at `cwd` (a relative one is made [`absolute`]),
    /// reading its contents and the places panel from disk now. `filters`
    /// are extensions without the dot (case-insensitive). A read error leaves
    /// an empty listing and a status message rather than failing.
    #[must_use]
    pub fn new(mode: Mode, cwd: impl Into<PathBuf>, filters: &[&str]) -> Self {
        let cwd = absolute(&cwd.into());
        let (entries, status) = match source::read_dir(&cwd) {
            Ok(e) => (e, String::new()),
            Err(e) => (Vec::new(), format!("cannot read {}: {e}", cwd.display())),
        };
        let mut p = Self::with_entries(mode, cwd, entries);
        p.filters = filters.iter().map(|s| s.to_ascii_lowercase()).collect();
        p.all_files = p.filters.is_empty();
        p.error = !status.is_empty();
        p.status = status;
        p.places = source::places();
        p
    }

    /// Pure constructor: build a picker over an in-memory listing without
    /// touching the filesystem (a relative `cwd` is made [`absolute`]). This
    /// is the seam the [`model`] unit tests use.
    #[must_use]
    pub fn with_entries(mode: Mode, cwd: impl Into<PathBuf>, entries: Vec<Entry>) -> Self {
        Self {
            mode,
            cwd: absolute(&cwd.into()),
            entries,
            sel: 0,
            offset: 0,
            viewport: 1,
            sort_key: SortKey::Name,
            sort_dir: SortDir::Asc,
            show_hidden: false,
            filters: Vec::new(),
            all_files: true,
            search: String::new(),
            focus: Focus::Browse,
            path_edit: String::new(),
            save_name: String::new(),
            overwrite_pending: false,
            title: String::new(),
            status: String::new(),
            error: false,
            places: Vec::new(),
            recent: Vec::new(),
            bookmarks: Vec::new(),
            places_scroll: Scroll::default(),
            tree: Tree::default(),
            tree_on: true,
            back: Vec::new(),
            forward: Vec::new(),
            clipboard: None,
            prompt: None,
            #[cfg(not(test))]
            trash: source::trash,
            #[cfg(test)]
            trash: test_trash,
        }
    }

    /// Set the title shown in the [`View`] (builder-style, optional).
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Replace the standard + device places (builder-style; [`Picker::new`]
    /// discovers them from disk).
    #[must_use]
    pub fn with_places(mut self, places: Vec<Place>) -> Self {
        self.places = places;
        self
    }

    /// The host's recent directories, most recent first (builder-style;
    /// made [`absolute`]).
    #[must_use]
    pub fn with_recent(mut self, dirs: Vec<PathBuf>) -> Self {
        self.recent = dirs.iter().map(|d| absolute(d)).collect();
        self
    }

    /// The host's saved bookmarks (builder-style; made [`absolute`]).
    /// Changes come back as [`Outcome::Bookmarks`].
    #[must_use]
    pub fn with_bookmarks(mut self, bookmarks: Vec<PathBuf>) -> Self {
        self.bookmarks = bookmarks.iter().map(|b| absolute(b)).collect();
        self
    }

    /// Use `trash` instead of [`source::trash`] (builder-style).
    #[must_use]
    pub fn with_trash(mut self, trash: TrashFn) -> Self {
        self.trash = trash;
        self
    }

    /// A prompt (name / confirm) is open and takes every key.
    #[must_use]
    pub fn prompt_open(&self) -> bool {
        self.prompt.is_some()
    }

    /// The directory currently being browsed.
    #[must_use]
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// The picker's mode.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Pick the directory currently being browsed — the host wires this to a
    /// "select this folder" affordance in [`Mode::Directory`]. Returns
    /// [`Outcome::Picked`] with the current `cwd`.
    #[must_use]
    pub fn pick_cwd(&self) -> Outcome {
        Outcome::Picked(self.cwd.clone())
    }
}
