// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! On-disk settings persistence. The native `slopgb.conf` is the default store;
//! bgb's `bgb.ini` format is read/written for interop (import/export + a one-time
//! migration), preserving every key we don't model.

mod bgb;
mod ini;
mod native;

use std::io;
use std::path::{Path, PathBuf};

use crate::windows::options::Settings;

/// bgb keeps up to 10 recent ROMs as `Recent0..9`.
const RECENT_MAX: usize = 10;

/// Everything loaded from the settings file: the `Settings` plus App-level state
/// slopgb has an equivalent for (the recent-ROM list, the file picker's
/// bookmarks). bgb's window-geometry / open-on-start keys have no slopgb
/// equivalent, so they're preserved verbatim but not surfaced here.
pub struct Loaded {
    pub settings: Settings,
    pub recent: Vec<PathBuf>,
    /// File-picker bookmarks (`[bookmarks]`, native file only — bgb has none).
    pub bookmarks: Vec<PathBuf>,
    /// The Game Boy Camera source (`[camera] source`, native file only; see
    /// `camera::Source::parse`).
    pub camera: Option<String>,
}

/// The config directory: `$XDG_CONFIG_HOME/slopgb`, else `%APPDATA%\slopgb` on
/// Windows, else `~/.config/slopgb`. `None` if no home is discoverable.
fn config_dir() -> Option<PathBuf> {
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        if !x.is_empty() {
            return Some(PathBuf::from(x).join("slopgb"));
        }
    }
    if cfg!(windows) {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.is_empty() {
                return Some(PathBuf::from(appdata).join("slopgb"));
            }
        }
    }
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join(".config").join("slopgb"))
}

/// Path to the native settings file (the default store).
fn native_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("slopgb.conf"))
}

/// The native settings-file path as a string, for display (System info box).
#[must_use]
pub fn config_file_display() -> String {
    native_path().map_or_else(
        || "(no config dir)".to_string(),
        |p| p.display().to_string(),
    )
}

/// Path to the bgb-format settings file (import/export interop).
fn bgb_ini_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("bgb.ini"))
}

/// Load persisted settings + recent ROMs. Precedence: the native file wins; if
/// it's absent but a `bgb.ini` exists, import it and write the native file
/// (one-time migration); otherwise defaults.
#[must_use]
pub fn load() -> Loaded {
    load_from_paths(native_path().as_deref(), bgb_ini_path().as_deref())
}

/// Persist `settings` + `recent` to the native file (preserving unknown
/// keys/sections), atomically. No-op without a config dir. An error (the
/// existing file could not be read, or the write failed) is returned for
/// the caller to show; the file is then left untouched.
///
/// Inert under `cfg(test)`: the frontend tests build real `App`s, and every load
/// path calls `push_recent`, which persists. Against the ambient config that
/// rewrites the developer's own `slopgb.conf` and evicts their recent ROMs with
/// temp-dir fixture paths. The tests that cover the writer drive `to_doc` /
/// `to_ini` on an in-memory `Doc`/`Ini` instead, so nothing here is under test.
pub fn save(settings: &Settings, recent: &[PathBuf]) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    match native_path() {
        Some(path) => save_native(&path, settings, recent),
        None => Ok(()),
    }
}

/// Persist the file picker's bookmarks to the native file's `[bookmarks]`
/// section, leaving every other key as it is. An error (the existing file
/// could not be read, or the write failed) is returned for the caller to
/// show; the file is then left untouched. Inert under `cfg(test)`, like
/// [`save`].
pub fn save_bookmarks(bookmarks: &[PathBuf]) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    match native_path() {
        Some(path) => save_bookmarks_to(&path, bookmarks),
        None => Ok(()),
    }
}

/// Persist the Game Boy Camera source (`camera::Source::to_setting`) as
/// `[camera] source`, leaving every other key as it is. Inert under
/// `cfg(test)`, like [`save`].
pub fn save_camera(source: &str) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    match native_path() {
        Some(path) => save_camera_to(&path, source),
        None => Ok(()),
    }
}

fn save_camera_to(path: &Path, source: &str) -> io::Result<()> {
    let mut doc = read_doc(path)?;
    doc.set("camera", "source", source);
    crate::session::write_atomic(path, doc.serialize().as_bytes())
}

fn save_bookmarks_to(path: &Path, bookmarks: &[PathBuf]) -> io::Result<()> {
    let mut doc = read_doc(path)?;
    doc.set_list("bookmarks", &path_strings(bookmarks));
    crate::session::write_atomic(path, doc.serialize().as_bytes())
}

/// The virtual printer's saved state (`[printer]` in the native file):
/// whether it was attached, and the folder printouts go to (`None` = the
/// default, [`default_print_dir`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterPrefs {
    pub attached: bool,
    pub dir: Option<PathBuf>,
}

/// The saved printer state; the default (detached) without a config dir or
/// file.
#[must_use]
pub fn load_printer() -> PrinterPrefs {
    native_path().map_or_else(PrinterPrefs::default, |p| load_printer_from(&p))
}

fn load_printer_from(path: &Path) -> PrinterPrefs {
    let doc = native::Doc::parse(&std::fs::read_to_string(path).unwrap_or_default());
    PrinterPrefs {
        attached: doc.get("printer", "attached") == Some("true"),
        dir: doc
            .get("printer", "dir")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from),
    }
}

/// Persist the printer state to the native file's `[printer]` section,
/// leaving every other key as it is. Inert under `cfg(test)`, like [`save`].
pub fn save_printer(prefs: &PrinterPrefs) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    match native_path() {
        Some(path) => save_printer_to(&path, prefs),
        None => Ok(()),
    }
}

fn save_printer_to(path: &Path, prefs: &PrinterPrefs) -> io::Result<()> {
    let mut doc = read_doc(path)?;
    let attached = if prefs.attached { "true" } else { "false" };
    doc.set("printer", "attached", attached);
    // A folder that would not read back as itself (see `path_strings`) is
    // stored as the default.
    let dir = prefs.dir.as_slice();
    let dir = path_strings(dir).pop().unwrap_or_default();
    doc.set("printer", "dir", &dir);
    crate::session::write_atomic(path, doc.serialize().as_bytes())
}

/// Where printouts go unless the user picked a folder: `<config dir>/prints`,
/// else `prints` in the working directory.
#[must_use]
pub fn default_print_dir() -> PathBuf {
    config_dir().map_or_else(|| PathBuf::from("prints"), |d| d.join("prints"))
}

/// The native doc at `path` to update (see [`read_existing`]).
fn read_doc(path: &Path) -> io::Result<native::Doc> {
    read_existing(path).map(|text| native::Doc::parse(&text))
}

/// The text of a settings file a writer is about to merge into: empty when
/// the file does not exist yet. Any other read failure (unreadable, not
/// UTF-8 — a bgb.ini with Latin-1 paths) is an error, so a writer never
/// replaces a file it could not read.
fn read_existing(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        r => r,
    }
}

/// How many of `paths` a save leaves out (see [`path_strings`]), for the
/// caller to report.
#[must_use]
pub fn unstorable(paths: &[PathBuf]) -> usize {
    paths.len() - path_strings(paths).len()
}

/// The paths of a `[recent]` / `[bookmarks]` list as file values. A path
/// that would not read back as itself is left out: not UTF-8 (it would be
/// written lossily), a line break (it would start a new key or section), or
/// surrounding whitespace (the parser trims values).
fn path_strings(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|p| p.to_str())
        .filter(|s| !s.contains(['\n', '\r']) && s.trim() == *s)
        .map(str::to_string)
        .collect()
}

/// Load every `[theme.NAME]` custom-theme section from the native settings
/// file — the theming API's registry (`ThemeChoice::Custom`'s lookup table).
/// bgb.ini has no equivalent concept, so only the native store is consulted.
/// Empty (not an error) with no config dir, no file, or no `[theme.*]`
/// sections.
#[must_use]
pub fn load_custom_themes() -> crate::ui::CustomThemes {
    let Some(path) = native_path() else {
        return crate::ui::CustomThemes::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return crate::ui::CustomThemes::default();
    };
    native::custom_themes(&native::Doc::parse(&text))
}

/// Precedence: native file wins; else migrate a bgb.ini into the native store
/// (once); else defaults. Path-injected for tests.
fn load_from_paths(native: Option<&Path>, bgb: Option<&Path>) -> Loaded {
    if let Some(np) = native {
        if np.exists() {
            return load_native(np);
        }
        if let Some(bp) = bgb {
            if bp.exists() {
                let loaded = load_bgb(bp);
                // Startup, before any window: the log is the only outlet.
                if let Err(e) = save_native(np, &loaded.settings, &loaded.recent) {
                    eprintln!("slopgb: bgb.ini migration not saved: {e}");
                }
                return loaded;
            }
        }
    }
    Loaded {
        settings: Settings::default(),
        recent: Vec::new(),
        bookmarks: Vec::new(),
        camera: None,
    }
}

fn save_native(path: &Path, settings: &Settings, recent: &[PathBuf]) -> io::Result<()> {
    let mut doc = read_doc(path)?;
    native::to_doc(settings, &path_strings(recent), &mut doc);
    crate::session::write_atomic(path, doc.serialize().as_bytes())
}

/// Export the current `settings` + `recent` to a bgb-format ini at `path`
/// (merging over any existing bgb.ini so its unknown keys survive). For the
/// "Export bgb.ini" menu action, which shows an error: an existing file
/// that can't be read (see [`read_existing`]) is left as it is.
pub fn export_bgb(path: &Path, settings: &Settings, recent: &[PathBuf]) -> io::Result<()> {
    let mut ini = ini::Ini::parse(&read_existing(path)?);
    bgb::to_ini(settings, &mut ini);
    for i in 0..RECENT_MAX {
        let val = recent
            .get(i)
            .map(|p| posix_to_bgb_path(p))
            .unwrap_or_default();
        ini.set(&format!("Recent{i}"), &val);
    }
    crate::session::write_atomic(path, ini.serialize().as_bytes())
}

/// Import a bgb-format ini at `path`. For the "Import bgb.ini" menu action.
#[must_use]
pub fn import_bgb(path: &Path) -> Loaded {
    load_bgb(path)
}

fn load_native(path: &Path) -> Loaded {
    let doc = std::fs::read_to_string(path)
        .map_or_else(|_| native::Doc::parse(""), |t| native::Doc::parse(&t));
    let (settings, recent) = native::from_doc(&doc);
    Loaded {
        settings,
        recent: recent.into_iter().map(PathBuf::from).collect(),
        bookmarks: doc
            .list("bookmarks")
            .into_iter()
            .map(PathBuf::from)
            .collect(),
        camera: doc.get("camera", "source").map(str::to_string),
    }
}

fn load_bgb(path: &Path) -> Loaded {
    let ini =
        std::fs::read_to_string(path).map_or_else(|_| ini::Ini::parse(""), |t| ini::Ini::parse(&t));
    let recent = (0..RECENT_MAX)
        .filter_map(|i| ini.get(&format!("Recent{i}")).filter(|v| !v.is_empty()))
        .map(bgb_path_to_posix)
        .collect();
    Loaded {
        settings: bgb::from_ini(&ini),
        recent,
        bookmarks: Vec::new(),
        camera: None,
    }
}

/// A bgb/wine recent-ROM path (`Z:\home\x`) → a POSIX path (wine maps `Z:` to
/// `/`); a drive-less value passes through with `\` normalized to `/`.
fn bgb_path_to_posix(v: &str) -> PathBuf {
    let body = v
        .strip_prefix(|c: char| c.is_ascii_alphabetic())
        .and_then(|r| r.strip_prefix(':'))
        .unwrap_or(v);
    PathBuf::from(body.replace('\\', "/"))
}

/// A POSIX path → a wine `Z:\` path bgb understands (its own recents round-trip;
/// a real wine bgb can still open them). Relative paths are best-effort.
fn posix_to_bgb_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix('/').map_or_else(
        || s.replace('/', "\\"),
        |rest| format!("Z:\\{}", rest.replace('/', "\\")),
    )
}

#[cfg(test)]
#[path = "settings_file_tests.rs"]
mod tests;
