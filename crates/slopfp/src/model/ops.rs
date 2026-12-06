// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! File operations driven from the listing: new folder, rename, delete, and
//! copy / cut / paste. Nothing changes on disk until the user answers a
//! prompt: a name for new folder / rename, a yes for delete. Delete moves to
//! the trash; only when the trash cannot take the entry does a second,
//! explicit prompt offer a permanent delete. Prompts hold full paths, so a
//! confirmation acts on exactly what was asked about. Paste never replaces
//! anything: a copy into a folder holding the same name gets a
//! `name (copy)` name, a move there is refused.

use super::*;
use crate::source;
use std::io;

/// An open prompt, holding the full paths it acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Prompt {
    NewFolder {
        dir: PathBuf,
        name: String,
    },
    Rename {
        dir: PathBuf,
        from: String,
        to: String,
    },
    /// Move to the trash?
    Trash(PathBuf),
    /// The trash refused (`why`); delete permanently?
    Delete {
        path: PathBuf,
        why: String,
    },
}

impl Prompt {
    fn input(&mut self) -> Option<&mut String> {
        match self {
            Prompt::NewFolder { name, .. } => Some(name),
            Prompt::Rename { to, .. } => Some(to),
            Prompt::Trash(_) | Prompt::Delete { .. } => None,
        }
    }

    pub(crate) fn view(&self) -> PromptView {
        let (message, input, danger) = match self {
            Prompt::NewFolder { name, .. } => ("New folder name:".to_string(), Some(name), false),
            Prompt::Rename { from, to, .. } => (format!("Rename '{from}' to:"), Some(to), false),
            Prompt::Trash(p) => (format!("Move '{}' to the trash?", label_of(p)), None, false),
            Prompt::Delete { path, why } => (
                format!(
                    "Cannot trash ({why}). Delete '{}' PERMANENTLY?",
                    label_of(path)
                ),
                None,
                true,
            ),
        };
        PromptView {
            message,
            input: input.cloned(),
            danger,
        }
    }
}

/// The picker's clipboard: one entry, to copy or (`cut`) move on paste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Clip {
    pub(crate) path: PathBuf,
    pub(crate) cut: bool,
}

impl Picker {
    pub(crate) fn start_new_folder(&mut self) {
        self.prompt = Some(Prompt::NewFolder {
            dir: self.cwd.clone(),
            name: String::new(),
        });
    }

    pub(crate) fn start_rename(&mut self) {
        if let Some(e) = self.selected() {
            let from = e.name.clone();
            self.prompt = Some(Prompt::Rename {
                dir: self.cwd.clone(),
                to: from.clone(),
                from,
            });
        }
    }

    pub(crate) fn start_delete(&mut self) {
        if let Some(e) = self.selected() {
            self.prompt = Some(Prompt::Trash(self.cwd.join(&e.name)));
        }
    }

    /// Put the highlighted entry on the clipboard (`cut`: move on paste).
    pub(crate) fn clip_selected(&mut self, cut: bool) {
        if let Some(e) = self.selected() {
            let name = e.name.clone();
            self.clipboard = Some(Clip {
                path: self.cwd.join(&name),
                cut,
            });
            self.note(format!("{} '{name}'", if cut { "cut" } else { "copied" }));
        }
    }

    /// Copy / move the clipboard entry into `cwd`.
    pub(crate) fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        let name = label_of(&clip.path);
        if clip.cut && clip.path.parent() == Some(self.cwd.as_path()) {
            self.note(format!("'{name}' is already here"));
            return;
        }
        let dest_name = if clip.cut {
            name.clone()
        } else {
            unique_name(&name, |n| self.entries.iter().any(|e| e.name == n))
        };
        let dest = self.cwd.join(&dest_name);
        let result = if clip.cut {
            source::move_to(&clip.path, &dest)
        } else {
            source::copy(&clip.path, &dest)
        };
        match result {
            Ok(()) => {
                if clip.cut {
                    self.clipboard = None;
                }
                self.reload(Some(&dest_name));
                self.note(format!("pasted '{dest_name}'"));
            }
            Err(e) => self.fail(format!("cannot paste '{name}': {e}")),
        }
    }

    /// Prompt keys: Char/Backspace edit a name, Enter answers yes / submits,
    /// Cancel closes the prompt without doing anything.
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
            Prompt::Rename { dir, from, to } => {
                if to == from {
                    return;
                }
                if let Err(why) = validate_name(&to) {
                    self.fail(why);
                    self.prompt = Some(Prompt::Rename { dir, from, to });
                    return;
                }
                let r = source::rename(&dir, &from, &to).map(drop);
                self.finish(r, &dir, Some(&to), format!("renamed '{from}' to '{to}'"));
            }
            Prompt::Trash(path) => {
                let r = source::trash(&path);
                self.trashed(path, r);
            }
            Prompt::Delete { path, .. } => {
                let msg = format!("deleted '{}'", label_of(&path));
                self.finish(source::remove(&path), parent_of(&path), None, msg);
            }
        }
    }

    /// The trash's answer for `path`: `Unsupported` (no trash can take it)
    /// opens the permanent-delete prompt; anything else is reported.
    pub(crate) fn trashed(&mut self, path: PathBuf, result: io::Result<()>) {
        match result {
            Err(e) if e.kind() == io::ErrorKind::Unsupported => {
                self.prompt = Some(Prompt::Delete {
                    path,
                    why: e.to_string(),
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
