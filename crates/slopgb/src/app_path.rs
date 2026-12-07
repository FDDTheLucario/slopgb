// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `App` path-modal handling: the shared text prompt used for Load ROM / Save &
//! Load state / Link connect / bootrom paths / `.sym` symbol load, and the
//! recent-ROMs bookkeeping. Split out of `main.rs` to keep it under the size cap.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use slopfp::Outcome as PickerOutcome;

use crate::camera::Source;
use crate::file_picker::FilePicker;
use crate::ui::dialog::DialogResult;
use crate::windows::mainwin::InfoBox;
use crate::{App, PathPurpose, link, push_recent_into, symbols};

/// How a path purpose collects its value: the in-app file browser (open- or
/// save-mode) or the typed [`crate::ui::dialog::InputDialog`] modal for a
/// non-file entry (link `host:port` / MCP port). Pure → unit-tested (it must
/// never offer a file browser for `LinkConnect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathEntry {
    /// Browse for an existing file to open.
    OpenFile,
    /// Browse to a (possibly new) file to save.
    SaveFile,
    /// Browse to and select a directory (the file browser in directory mode).
    Directory,
    /// Type a non-file value (`host:port` / port number) into the text modal.
    Modal,
}

#[must_use]
pub(crate) fn path_entry(purpose: PathPurpose) -> PathEntry {
    match purpose {
        PathPurpose::SaveState | PathPurpose::CdlSave => PathEntry::SaveFile,
        PathPurpose::PluginsDir | PathPurpose::PrinterDir => PathEntry::Directory,
        PathPurpose::LinkConnect | PathPurpose::McpStart => PathEntry::Modal,
        _ => PathEntry::OpenFile,
    }
}

/// The value the typed modal opens pre-filled with — a sane default the user can
/// accept with Enter (or edit): a localhost peer for the link Connect prompt, the
/// default port for the MCP Start prompt. Empty for every file purpose (they open
/// blank as before).
#[must_use]
pub(crate) fn prompt_default(purpose: PathPurpose) -> String {
    match purpose {
        PathPurpose::LinkConnect => format!("localhost:{}", link::DEFAULT_PORT),
        PathPurpose::McpStart => crate::mcp::DEFAULT_PORT.to_string(),
        _ => String::new(),
    }
}

/// The picker's Recent places: the folders of the recent ROMs, most recent
/// first, each once.
#[must_use]
pub(crate) fn recent_dirs(recent: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in recent.iter().filter_map(|p| p.parent()) {
        if !dir.as_os_str().is_empty() && !dirs.iter().any(|d| d == dir) {
            dirs.push(dir.to_path_buf());
        }
    }
    dirs
}

/// The sidecar `.sym` beside a ROM (`rom.with_extension("sym")`), returned only
/// when that file exists. Backs auto-load of symbols on ROM load. Pure → unit
/// tested. `None` keeps auto-load a silent no-op when no sidecar is present.
#[must_use]
pub(crate) fn sym_sidecar(rom: &Path) -> Option<PathBuf> {
    let sym = rom.with_extension("sym");
    sym.exists().then_some(sym)
}

impl App {
    /// Open a path entry for `purpose`. File purposes use the **in-app** browser
    /// ([`crate::file_picker::FilePicker`], built on `slopfp`) — a
    /// self-contained picker with no dependency on a system dialog utility being
    /// installed. The one non-file purpose (link `host:port` / MCP port) has no
    /// file to browse, so it uses the typed modal.
    pub(crate) fn open_path_prompt(&mut self, title: &str, purpose: PathPurpose) {
        match path_entry(purpose) {
            entry @ (PathEntry::OpenFile | PathEntry::SaveFile | PathEntry::Directory) => {
                self.open_file_picker(title, purpose, entry)
            }
            PathEntry::Modal => self.open_path_modal(title, purpose),
        }
    }

    /// The typed-path modal over the LCD (for the non-file purposes — link
    /// `host:port` / MCP port). It lives on the game window and only captures
    /// keys there, so raise + focus the game window — else a prompt triggered
    /// from a tool window (e.g. the debugger "Load symbols...") would appear
    /// hidden behind it and seem unresponsive.
    fn open_path_modal(&mut self, title: &str, purpose: PathPurpose) {
        self.path_purpose = purpose;
        self.path_dialog = Some(
            crate::ui::dialog::InputDialog::new(title, false).with_initial(prompt_default(purpose)),
        );
        if let Some(w) = &self.window {
            w.focus_window();
        }
        self.request_game_redraw();
    }

    /// The in-app file browser, rooted at the last-loaded ROM's
    /// directory (falling back to the process cwd, then `/`) — same
    /// raise+focus rationale as [`Self::open_path_modal`].
    fn open_file_picker(&mut self, title: &str, purpose: PathPurpose, entry: PathEntry) {
        // The plugins-dir browse starts at the current plugins dir (if set) so the
        // user edits from there; every other purpose starts at the last ROM's dir.
        let start_dir = if purpose == PathPurpose::PluginsDir
            && !self.settings.plugins.dir.is_empty()
        {
            PathBuf::from(&self.settings.plugins.dir)
        } else {
            self.recent
                .first()
                .and_then(|p| p.parent())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")))
        };
        let mode = match entry {
            PathEntry::SaveFile => slopfp::Mode::Save,
            PathEntry::Directory => slopfp::Mode::Directory,
            _ => slopfp::Mode::Open,
        };
        let picker = slopfp::Picker::new(mode, start_dir, crate::file_picker::filters(purpose))
            .with_title(title)
            .with_recent(recent_dirs(&self.recent))
            .with_bookmarks(self.bookmarks.clone());
        self.file_picker = Some(FilePicker::new(purpose, picker));
        // Reset the double-click timer: a stale click from a previous picker
        // session (same screen spot, still inside the double-click window)
        // must never combine with the first click of this new session.
        self.picker_last_click = None;
        if let Some(w) = &self.window {
            w.focus_window();
        }
        self.request_game_redraw();
    }

    /// Apply an in-app file-picker outcome (shared by the key-feed guard
    /// in `main::handle_key` and the click routing in `app_menu::on_game_click`):
    /// `Picked` runs the picker's own purpose and closes it, `Cancelled` just
    /// closes it, `Bookmarks` persists the new bookmark list and keeps it
    /// open, `None`/no-outcome keeps it open. Always repaints (the
    /// picker's own view may have changed even with no outcome — a nav key).
    /// Both close arms null out `picker_last_click` too — else a stale
    /// double-click timer from this session could combine with the first
    /// click of a picker opened later at the same screen spot.
    pub(crate) fn resolve_file_picker(&mut self, outcome: Option<PickerOutcome>) {
        match outcome {
            Some(PickerOutcome::Picked(path)) => {
                let purpose = self
                    .file_picker
                    .as_ref()
                    .expect("outcome came from this picker")
                    .purpose();
                self.file_picker = None;
                self.picker_last_click = None;
                self.run_path_action(purpose, &path);
            }
            Some(PickerOutcome::Cancelled) => {
                self.file_picker = None;
                self.picker_last_click = None;
            }
            Some(PickerOutcome::Bookmarks(list)) => {
                self.persist_bookmarks(&list);
                self.bookmarks = list;
            }
            Some(PickerOutcome::None) | None => {}
        }
        self.request_game_redraw();
    }

    /// Apply a path-modal result: accept routes by [`Self::path_purpose`] (a
    /// blank entry just closes), cancel closes; continue keeps editing.
    pub(crate) fn resolve_path_dialog(&mut self, result: DialogResult) {
        match result {
            DialogResult::Accept(path) => {
                let purpose = self.path_purpose;
                self.path_dialog = None;
                let trimmed = path.trim();
                if !trimmed.is_empty() {
                    self.run_path_action(purpose, Path::new(trimmed));
                }
            }
            DialogResult::Cancel => self.path_dialog = None,
            DialogResult::Continue => {}
        }
        self.request_game_redraw();
    }

    /// Show a modal error over the LCD (the [`InfoBox`] the menus already use).
    /// The single place a user-action failure — save/load state, cheats, CDL,
    /// symbols, link, MCP, audio — becomes visible: a GUI user never sees the
    /// `stderr` these paths also log to, so an invisible failure reads as silent
    /// data loss ("I saved, then my progress was gone").
    pub(crate) fn show_error(&mut self, title: &str, msg: impl Into<String>) {
        self.info_box = Some(InfoBox::new(title, vec![msg.into()]));
        self.request_game_redraw();
    }

    /// Adopt a bgb.ini's settings and recent ROMs (Other -> Import), applying
    /// them live, the link protocol included, and saving them natively.
    fn import_bgb_settings(&mut self, path: &Path) {
        let loaded = crate::settings_file::import_bgb(path);
        self.settings = loaded.settings;
        self.recent = loaded.recent;
        self.link.set_protocol(self.settings.link_protocol);
        self.apply_settings();
        println!("slopgb: imported settings from {}", path.display());
    }

    /// Carry out an accepted path entry per its purpose. `pub(crate)`: both the
    /// typed modal (this file) and the file-picker guards in `main.rs`/
    /// `app_menu.rs` route their accepted path through this one sink.
    pub(crate) fn run_path_action(&mut self, purpose: PathPurpose, path: &Path) {
        match purpose {
            PathPurpose::LoadRom => self.load_dropped(path),
            PathPurpose::SaveState => match self.session.save_state_to(path) {
                Ok(()) => println!("slopgb: saved state to {}", path.display()),
                Err(e) => self.show_error("Save state failed", e),
            },
            PathPurpose::LoadState => match self.session.load_state_from(path) {
                Ok(()) => {
                    println!("slopgb: loaded state from {}", path.display());
                    // A state restores a real running machine — leave the no-ROM
                    // blank state (else `should_idle` keeps emulation gated and
                    // the LCD frozen on `blank_frame`).
                    self.rom_loaded = true;
                    self.snes_frame = None;
                    self.apply_palette();
                    self.resync_pacing();
                    self.update_title();
                    self.request_game_redraw();
                }
                Err(e) => self.show_error("Load state failed", e),
            },
            PathPurpose::LinkConnect => {
                // The "path" here is the typed host:port (the shared text modal).
                let (host, port) = link::parse_host_port(&path.to_string_lossy());
                match self.link.connect(host.clone(), port) {
                    Ok(()) => println!("slopgb: link connecting to {host}:{port}"),
                    Err(e) => self.show_error("Link connect failed", e.to_string()),
                }
                self.update_title(); // reflect the "connecting :port" status at once
            }
            PathPurpose::McpStart => {
                // The "path" here is the typed port (blank → the default).
                let port = crate::mcp::parse_port(&path.to_string_lossy());
                match self.mcp.start(port) {
                    Ok(()) => println!(
                        "slopgb: MCP server on http://127.0.0.1:{}/",
                        self.mcp.port().unwrap_or(port)
                    ),
                    Err(e) => {
                        self.show_error("MCP server failed", format!("port {port}: {e}"));
                    }
                }
                self.update_title();
            }
            PathPurpose::Bootrom(slot) => {
                // Write the typed path into the open Options dialog's working
                // scratch; OK/Apply commits it to settings, Cancel reverts.
                if let Some(o) = &mut self.options {
                    *slot.path_mut(&mut o.working) = path.to_string_lossy().into_owned();
                }
            }
            PathPurpose::PluginsDir => {
                // Write the plugins dir into the open dialog's working scratch;
                // OK/Apply rescans the new directory, Cancel reverts.
                if let Some(o) = &mut self.options {
                    o.working.plugins.dir = path.to_string_lossy().into_owned();
                }
            }
            PathPurpose::SymbolFile => self.load_symbols(path),
            PathPurpose::CameraImage => self.select_camera(Source::Image(path.into())),
            PathPurpose::PrinterDir => self.attach_printer(path.to_path_buf(), true),
            PathPurpose::CdlSave => {
                // Encode into an owned buffer first so the `cdl_flags` borrow of
                // `self` is released before a `show_error` (which needs `&mut self`).
                match self.session.gb.cdl_flags().map(crate::cdl::rle_encode) {
                    Some(bytes) => match std::fs::write(path, bytes) {
                        Ok(()) => println!("slopgb: saved CDL to {}", path.display()),
                        Err(e) => self.show_error("Save CDL failed", e.to_string()),
                    },
                    None => self.show_error("Save CDL failed", "CDL not enabled — nothing to save"),
                }
            }
            PathPurpose::CdlLoad => match std::fs::read(path) {
                Ok(bytes) => {
                    let dec = crate::cdl::rle_decode(&bytes);
                    // load_cdl validates the length against this machine's
                    // physical layout (ROM+VRAM+SRAM+WRAM+tail).
                    // ponytail: length-only guard — a .cdl from a *same-size*
                    // ROM/RAM config would still load; embed the cart header
                    // checksum in the file if that ever bites.
                    if self.session.gb.load_cdl(&dec) {
                        println!("slopgb: loaded CDL from {}", path.display());
                    } else {
                        self.show_error(
                            "Load CDL failed",
                            "CDL file doesn't match this ROM/RAM layout — not loaded",
                        );
                    }
                }
                Err(e) => self.show_error("Load CDL failed", e.to_string()),
            },
            PathPurpose::SettingsExportBgb => {
                match crate::settings_file::export_bgb(path, &self.settings, &self.recent) {
                    Ok(()) => println!("slopgb: exported settings to {}", path.display()),
                    Err(e) => self.show_error("Export bgb.ini failed", e.to_string()),
                }
            }
            PathPurpose::SettingsImportBgb => self.import_bgb_settings(path),
            PathPurpose::CheatSave => match std::fs::write(path, self.cheats.to_file_text()) {
                Ok(()) => println!("slopgb: saved cheats to {}", path.display()),
                Err(e) => self.show_error("Save cheats failed", e.to_string()),
            },
            PathPurpose::CheatLoad => match std::fs::read_to_string(path) {
                Ok(text) => {
                    self.cheats.load_file_text(&text);
                    println!("slopgb: loaded cheats from {}", path.display());
                }
                Err(e) => self.show_error("Load cheats failed", e.to_string()),
            },
        }
    }

    /// Attach the virtual printer at startup if `--printer[=DIR]` asked for it
    /// or the user left it attached last session; `--printer=DIR` wins over
    /// the saved folder, which wins over the default.
    pub(crate) fn start_printer(&mut self) {
        let saved = crate::settings_file::load_printer();
        if self.opts.printer.is_some() || saved.attached {
            let dir = self
                .opts
                .printer
                .clone()
                .flatten()
                .or(saved.dir)
                .unwrap_or_else(crate::settings_file::default_print_dir);
            self.attach_printer(dir, false);
        }
    }

    /// Plug the virtual printer into the link port, printing into `dir`; a
    /// menu choice (`persist`) also saves it as attached with that folder.
    pub(crate) fn attach_printer(&mut self, dir: PathBuf, persist: bool) {
        println!("slopgb: printer attached, printing to {}", dir.display());
        self.link.attach_printer(&mut self.session.gb, dir.clone());
        if persist {
            self.save_printer_prefs(true, Some(dir));
        }
        self.update_title();
    }

    /// Unplug the virtual printer (Link → "Detach printer") and save it as
    /// detached, keeping its folder for the next attach.
    pub(crate) fn detach_printer(&mut self) {
        self.link.disconnect(&mut self.session.gb);
        self.save_printer_prefs(false, crate::settings_file::load_printer().dir);
        self.update_title();
    }

    fn save_printer_prefs(&mut self, attached: bool, dir: Option<PathBuf>) {
        let prefs = crate::settings_file::PrinterPrefs { attached, dir };
        if let Err(e) = crate::settings_file::save_printer(&prefs) {
            self.show_error("Printer setting not saved", e.to_string());
        }
    }

    /// Load a `.sym` symbol file: parse it (tolerant), store as the source of
    /// truth, and push it to the debugger view. A read error is logged (non-fatal,
    /// leaving the previous symbols intact).
    pub(crate) fn load_symbols(&mut self, path: &Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let table = symbols::SymbolTable::parse(&text);
                println!(
                    "slopgb: loaded {} symbols from {}",
                    table.len(),
                    path.display()
                );
                self.symbols = Rc::new(table);
                self.tools.set_symbols(self.symbols.clone());
            }
            Err(e) => eprintln!("slopgb: load symbols failed: {e}"),
        }
    }

    /// Record a successfully loaded ROM in the recent list (MN4). Skipped when
    /// Options → Misc → "freeze recent ROMs menu" is set (bgb pins the list).
    pub(crate) fn push_recent(&mut self, path: &Path) {
        if self.settings.freeze_recent {
            return;
        }
        push_recent_into(&mut self.recent, path);
        // Persist immediately so the list survives a crash (bgb saves on exit).
        self.persist_settings();
    }

    /// Save the settings + recent ROMs. A failure (an unreadable or
    /// unwritable `slopgb.conf`) is shown, never just logged: a GUI user
    /// would otherwise lose every change without knowing.
    pub(crate) fn persist_settings(&mut self) {
        if let Err(e) = crate::settings_file::save(&self.settings, &self.recent) {
            let file = crate::settings_file::config_file_display();
            self.show_error("Settings not saved", format!("{file}: {e}"));
        }
    }

    /// Persist a bookmark list from the picker, reporting on its status line a
    /// failed save or bookmarks the file cannot hold (left out of the file).
    fn persist_bookmarks(&mut self, list: &[PathBuf]) {
        let skipped = crate::settings_file::unstorable(list);
        let msg = match crate::settings_file::save_bookmarks(list) {
            Err(e) => Some(format!("bookmarks not saved: {e}")),
            Ok(()) if skipped > 0 => Some(format!(
                "{skipped} bookmark(s) not saved: the path has a line break, \
                 surrounding spaces, or is not UTF-8"
            )),
            Ok(()) => None,
        };
        if let (Some(msg), Some(fp)) = (msg, self.file_picker.as_mut()) {
            fp.report_error(msg);
        }
    }
}

#[cfg(test)]
#[path = "app_path_tests.rs"]
mod tests;
