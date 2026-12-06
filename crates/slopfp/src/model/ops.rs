// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! File operations driven from the listing: new folder, rename, delete, and
//! copy / cut / paste. Nothing is deleted or replaced without a prompt
//! answer: a name for new folder / rename, a yes for delete, and a yes
//! before a cut entry on another filesystem is copied and its original
//! deleted. Otherwise paste acts at once: a copy, or a move within one
//! filesystem (a rename). Delete moves to the trash; only when the trash
//! cannot take the entry does a second prompt offer a permanent delete,
//! answered only by typing [`CONFIRM_DELETE`] into its field, then Enter (a
//! double Enter, or a stray `y`, never deletes permanently).
//!
//! Prompts and the clipboard hold the entry's exact on-disk path (never its
//! lossy display name) plus its [`source::FileId`]; a confirmed delete or a
//! paste of a cut entry first re-checks that the path still names the same
//! entry, and refuses if it was replaced. Paste never replaces anything: a
//! copy into a folder holding the same name gets a `name (copy)` name, a
//! move there is refused.

use super::*;
use crate::source::{self, FileId};
use std::io;

/// An open prompt, holding the full paths it acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Prompt {
    NewFolder {
        dir: PathBuf,
        name: String,
    },
    /// Rename the entry at `from` (shown as `label`, identity `id` when it
    /// was chosen) to `to`.
    Rename {
        from: PathBuf,
        label: String,
        to: String,
        id: Option<FileId>,
    },
    /// Move to the trash?
    Trash {
        path: PathBuf,
        id: Option<FileId>,
    },
    /// The trash refused (`why`); delete permanently? Yes only when `typed`
    /// is [`CONFIRM_DELETE`] at Enter.
    Delete {
        path: PathBuf,
        id: Option<FileId>,
        why: String,
        typed: String,
    },
    /// The cut entry at `from` is on another filesystem: copy it to `to`,
    /// then delete it?
    MoveAcross {
        from: PathBuf,
        to: PathBuf,
        id: Option<FileId>,
    },
}

impl Prompt {
    fn input(&mut self) -> Option<&mut String> {
        match self {
            Prompt::NewFolder { name, .. } => Some(name),
            Prompt::Rename { to, .. } => Some(to),
            Prompt::Delete { typed, .. } => Some(typed),
            Prompt::Trash { .. } | Prompt::MoveAcross { .. } => None,
        }
    }

    pub(crate) fn view(&self) -> PromptView {
        let (message, input, danger) = match self {
            Prompt::NewFolder { name, .. } => ("New folder name:".to_string(), Some(name), false),
            Prompt::Rename { label, to, .. } => (format!("Rename '{label}' to:"), Some(to), false),
            Prompt::Trash { path, .. } => (
                format!("Move '{}' to the trash?", label_of(path)),
                None,
                false,
            ),
            Prompt::Delete {
                path, why, typed, ..
            } => (
                format!(
                    "Cannot trash ({why}). Delete '{}' PERMANENTLY? Type {CONFIRM_DELETE}, then Enter.",
                    label_of(path)
                ),
                Some(typed),
                true,
            ),
            Prompt::MoveAcross { from, .. } => (
                format!(
                    "'{}' is on another filesystem: copy it here, then delete the original?",
                    label_of(from)
                ),
                None,
                false,
            ),
        };
        PromptView {
            message,
            input: input.cloned(),
            danger,
        }
    }
}

/// The picker's clipboard: one entry, to copy or (`cut`) move on paste, with
/// its identity when it was put there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Clip {
    pub(crate) path: PathBuf,
    pub(crate) cut: bool,
    pub(crate) id: Option<FileId>,
}

impl Picker {
    pub(crate) fn start_new_folder(&mut self) {
        self.prompt = Some(Prompt::NewFolder {
            dir: self.cwd.clone(),
            name: String::new(),
        });
    }

    /// The highlighted entry's exact path and display name.
    fn selected_path(&self) -> Option<(PathBuf, String)> {
        self.selected()
            .map(|e| (self.cwd.join(e.os_name()), e.name.clone()))
    }

    pub(crate) fn start_rename(&mut self) {
        if let Some((from, label)) = self.selected_path() {
            let id = source::identity(&from);
            self.prompt = Some(Prompt::Rename {
                from,
                to: label.clone(),
                label,
                id,
            });
        }
    }

    pub(crate) fn start_delete(&mut self) {
        if let Some((path, name)) = self.selected_path() {
            if let Some(id) = self.require_id(&path, &name, "delete") {
                self.prompt = Some(Prompt::Trash { path, id: Some(id) });
            }
        }
    }

    /// Put the highlighted entry on the clipboard (`cut`: move on paste). A
    /// cut needs the entry's identity, re-checked at paste; a copy doesn't.
    pub(crate) fn clip_selected(&mut self, cut: bool) {
        if let Some((path, name)) = self.selected_path() {
            let id = if cut {
                match self.require_id(&path, &name, "cut") {
                    Some(id) => Some(id),
                    None => return,
                }
            } else {
                source::identity(&path)
            };
            self.clipboard = Some(Clip { path, cut, id });
            self.note(format!("{} '{name}'", if cut { "cut" } else { "copied" }));
        }
    }

    /// The identity a destructive step will re-check, or — refusing it at
    /// once — `None` with the reason on the status line.
    fn require_id(&mut self, path: &Path, name: &str, what: &str) -> Option<FileId> {
        let id = source::identity(path);
        if id.is_none() {
            self.fail(unverifiable(name, what, source::VERIFIES_IDENTITY));
        }
        id
    }

    /// `path` no longer names the entry it did when the user chose it — or
    /// that cannot be told, because its identity was or is unreadable (fails
    /// closed): say so and report true, so the caller does nothing.
    fn replaced_since(&mut self, path: &Path, id: &Option<FileId>, when: &str) -> bool {
        if id.is_some() && source::identity(path) == *id {
            return false;
        }
        self.fail(format!(
            "'{}' changed since {when}, or cannot be checked; nothing done",
            label_of(path)
        ));
        true
    }

    /// Copy / move the clipboard entry into `cwd`, under its exact name. A
    /// cut entry replaced since the cut is not moved (the clip is dropped);
    /// one on another filesystem asks first (see [`Self::moved`]).
    pub(crate) fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        let name = label_of(&clip.path);
        if clip.cut && clip.path.parent() == Some(self.cwd.as_path()) {
            self.note(format!("'{name}' is already here"));
            return;
        }
        if clip.cut && self.replaced_since(&clip.path, &clip.id, "it was cut") {
            self.clipboard = None;
            return;
        }
        let raw = clip.path.file_name().unwrap_or_default().to_os_string();
        let taken = |n: &OsStr| self.entries.iter().any(|e| e.os_name() == n);
        let dest_name: OsString = if clip.cut || !taken(&raw) {
            raw
        } else {
            unique_name(&name, |n| taken(OsStr::new(n))).into()
        };
        let dest = self.cwd.join(&dest_name);
        let result = if clip.cut {
            source::move_to(&clip.path, &dest)
        } else {
            source::copy(&clip.path, &dest)
        };
        self.moved(clip, dest, result);
    }

    /// Report pasting `clip` as `dest`; a finished move empties the
    /// clipboard. A cut entry on another filesystem can only be copied and
    /// then deleted, so that asks first.
    pub(crate) fn moved(&mut self, clip: Clip, dest: PathBuf, result: io::Result<()>) {
        let shown = label_of(&dest);
        match result {
            Err(e) if clip.cut && e.kind() == io::ErrorKind::CrossesDevices => {
                self.prompt = Some(Prompt::MoveAcross {
                    from: clip.path,
                    to: dest,
                    id: clip.id,
                });
            }
            Ok(()) => {
                if clip.cut {
                    self.clipboard = None;
                }
                self.reload(Some(&shown));
                self.note(format!("pasted '{shown}'"));
            }
            Err(e) => {
                // A failed move may still have left a copy here (the
                // original kept beside it): show what is now on disk.
                self.reload(None);
                self.fail(format!("cannot paste '{}': {e}", label_of(&clip.path)));
            }
        }
    }

    /// Prompt keys: Char/Backspace edit the answer field (a name, or the
    /// permanent delete's typed word), Enter answers yes / submits, Cancel
    /// closes the prompt without doing anything.
    pub(crate) fn on_key_prompt(&mut self, key: Key) -> Outcome {
        let Some(prompt) = self.prompt.as_mut() else {
            return Outcome::None;
        };
        match key {
            Key::Char(c) => {
                if let Some(buf) = prompt.input() {
                    buf.push(c);
                }
            }
            Key::Backspace => {
                if let Some(buf) = prompt.input() {
                    buf.pop();
                }
            }
            Key::Enter => self.confirm_prompt(),
            Key::Cancel => self.prompt = None,
            _ => {}
        }
        Outcome::None
    }

    /// Carry out the open prompt. An invalid name keeps the prompt open.
    fn confirm_prompt(&mut self) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        match prompt {
            Prompt::NewFolder { dir, name } => {
                if let Err(why) = validate_name(&name) {
                    self.fail(why);
                    self.prompt = Some(Prompt::NewFolder { dir, name });
                    return;
                }
                let r = source::make_dir(&dir, &name).map(drop);
                self.finish(r, &dir, Some(&name), format!("created '{name}'"));
            }
            Prompt::Rename {
                from,
                label,
                to,
                id,
            } => {
                if to == label {
                    return;
                }
                if let Err(why) = validate_name(&to) {
                    self.fail(why);
                    self.prompt = Some(Prompt::Rename {
                        from,
                        label,
                        to,
                        id,
                    });
                    return;
                }
                // A rename keeps every byte, so where identities don't exist
                // it still goes ahead; where they do, a replaced entry is
                // not renamed in its place.
                if source::VERIFIES_IDENTITY
                    && self.replaced_since(&from, &id, "you chose to rename it")
                {
                    return;
                }
                let r = source::rename(&from, &to).map(drop);
                let msg = format!("renamed '{label}' to '{to}'");
                self.finish(r, parent_of(&from), Some(&to), msg);
            }
            Prompt::Trash { path, id } => {
                if !self.replaced_since(&path, &id, "you chose to delete it") {
                    let r = (self.trash)(&path);
                    self.trashed(path, id, r);
                }
            }
            Prompt::Delete {
                path,
                id,
                why,
                typed,
            } => {
                if !typed.eq_ignore_ascii_case(CONFIRM_DELETE) {
                    self.fail(format!(
                        "type {CONFIRM_DELETE}, then Enter, to delete it permanently (Esc keeps it)"
                    ));
                    self.prompt = Some(Prompt::Delete {
                        path,
                        id,
                        why,
                        typed,
                    });
                    return;
                }
                if self.replaced_since(&path, &id, "you chose to delete it") {
                    return;
                }
                if let Some(id) = id {
                    // Re-checked once more right before the delete; see
                    // `remove_if_unchanged` for the window std leaves.
                    let r = source::remove_if_unchanged(&path, &id);
                    let msg = format!("deleted '{}'", label_of(&path));
                    self.finish(r, parent_of(&path), None, msg);
                }
            }
            Prompt::MoveAcross { from, to, id } => {
                if self.replaced_since(&from, &id, "it was cut") {
                    self.clipboard = None;
                    return;
                }
                if let Some(ref fid) = id {
                    let r = source::move_across(&from, &to, fid);
                    let clip = Clip {
                        path: from,
                        cut: true,
                        id,
                    };
                    self.moved(clip, to, r);
                }
            }
        }
    }

    /// The trash's answer for `path`: `Unsupported` (no trash can take it)
    /// opens the permanent-delete prompt; anything else is reported.
    fn trashed(&mut self, path: PathBuf, id: Option<FileId>, result: io::Result<()>) {
        match result {
            Err(e) if e.kind() == io::ErrorKind::Unsupported => {
                self.prompt = Some(Prompt::Delete {
                    path,
                    id,
                    why: e.to_string(),
                    typed: String::new(),
                });
            }
            r => {
                let msg = format!("moved '{}' to the trash", label_of(&path));
                self.finish(r, parent_of(&path), None, msg);
            }
        }
    }

    /// Report an operation's result; on success re-read `dir` when it is
    /// still `cwd`, highlighting `select`.
    fn finish(&mut self, result: io::Result<()>, dir: &Path, select: Option<&str>, done: String) {
        match result {
            Ok(()) => {
                if dir == self.cwd {
                    self.reload(select);
                } else {
                    self.tree.invalidate();
                }
                self.note(done);
            }
            Err(e) => self.fail(format!("failed: {e}")),
        }
    }
}

/// The word to type (any case), then Enter, in the permanent-delete
/// prompt. A word, not a key: `y` and `n` are also type-ahead letters, so a
/// user typing a name right after the trash prompt could answer it by
/// accident.
pub(crate) const CONFIRM_DELETE: &str = "delete";

/// Why `what` (delete / cut) is refused for `name` before it starts: its
/// identity could not be read here, or this platform has none to check.
pub(crate) fn unverifiable(name: &str, what: &str, platform_verifies: bool) -> String {
    if platform_verifies {
        format!("cannot {what} '{name}': it cannot be checked (its details are unreadable)")
    } else {
        format!(
            "{what} is not supported on this platform: it cannot verify that \
             '{name}' is still the same entry when you confirm"
        )
    }
}

fn parent_of(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

/// A file name the user typed is usable: not empty, not `.`/`..`, no path
/// separator or NUL.
pub(crate) fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name == "." || name == ".." {
        return Err("enter a name");
    }
    if name.contains(std::path::is_separator) || name.contains('\0') {
        return Err("a name cannot contain a path separator");
    }
    Ok(())
}

/// `name` if free, else `stem (copy).ext`, `stem (copy 2).ext`, ...
pub(crate) fn unique_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    let p = Path::new(name);
    let (stem, ext) = match (p.file_stem(), p.extension()) {
        (Some(s), Some(e)) => (
            s.to_string_lossy().into_owned(),
            format!(".{}", e.to_string_lossy()),
        ),
        _ => (name.to_string(), String::new()),
    };
    (1u64..)
        .map(|n| match n {
            1 => format!("{stem} (copy){ext}"),
            n => format!("{stem} (copy {n}){ext}"),
        })
        .find(|c| !taken(c))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
