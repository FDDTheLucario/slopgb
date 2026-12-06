// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Move to trash, per the freedesktop.org Trash specification 1.0, std-only:
//! the file goes to `$XDG_DATA_HOME/Trash/files/<name>` beside an
//! `info/<name>.trashinfo` holding its original path and deletion date, so
//! any desktop trash can list and restore it.
//!
//! Only the home trash is used. A file on another filesystem (a USB stick)
//! cannot be renamed into it, and the per-volume `$topdir/.Trash-$uid` needs
//! the user id, which std does not expose; those — a home trash that cannot
//! be created or written, and every non-freedesktop platform — report
//! `Unsupported`, so the caller can ask for a permanent delete instead.

use std::io;
use std::path::Path;

fn unsupported(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, why.to_string())
}

/// Move `path` to the user's trash. `Unsupported` when no trash can take it.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn trash(path: &Path) -> io::Result<()> {
    let dir = home_trash().ok_or_else(|| unsupported("no home directory for the trash"))?;
    trash_into(path, &dir, &deletion_date(std::time::SystemTime::now())).map(drop)
}

/// Move `path` to the user's trash. `Unsupported`: this platform has no
/// freedesktop trash.
#[cfg(not(all(unix, not(target_os = "macos"))))]
pub fn trash(_path: &Path) -> io::Result<()> {
    Err(unsupported("no trash on this platform"))
}

#[cfg(all(unix, not(target_os = "macos")))]
use freedesktop::*;

#[cfg(all(unix, not(target_os = "macos")))]
mod freedesktop {
    use super::unsupported;
    use std::fs::{self, DirBuilder, OpenOptions};
    use std::io::{self, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::DirBuilderExt;
    use std::path::{Path, PathBuf};

    /// `$XDG_DATA_HOME/Trash` (an absolute value only, per the XDG base-dir
    /// spec), else `$HOME/.local/share/Trash`.
    pub(crate) fn home_trash() -> Option<PathBuf> {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| crate::source::home().map(|h| h.join(".local/share")))?;
        Some(data.join("Trash"))
    }

    /// A failure on the trash's side (its folders, the `.trashinfo`) means no
    /// trash is available here: `Unsupported`, like a missing trash.
    fn trash_side(e: io::Error) -> io::Error {
        unsupported(&format!("cannot use the trash: {e}"))
    }

    /// Move `path` into the trash directory `trash`, returning where it went.
    /// The `.trashinfo` is created first with `create_new`, which reserves the
    /// name atomically (`name`, then `name.2`, `name.3`, ...); the move into
    /// `files/` is a no-replace rename, so an entry already there (or
    /// appearing meanwhile) is never replaced — that slot is released and
    /// the next one tried. A failed move removes the `.trashinfo` again, so a
    /// failure leaves the trash as it was.
    /// Errors on the trash's side are `Unsupported`; an error moving `path`
    /// itself (other than crossing filesystems) is passed through.
    pub(crate) fn trash_into(path: &Path, trash: &Path, date: &str) -> io::Result<PathBuf> {
        let path = std::path::absolute(path)?;
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "nothing to trash"))?;
        let (files, info) = (trash.join("files"), trash.join("info"));
        for dir in [&files, &info] {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(trash_side)?;
        }
        for n in 1u32..=10_000 {
            let mut slot = name.to_os_string();
            if n > 1 {
                slot.push(format!(".{n}"));
            }
            let mut info_name = slot.clone();
            info_name.push(".trashinfo");
            let info_path = info.join(info_name);
            let mut f = match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&info_path)
            {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(trash_side(e)),
            };
            let dest = files.join(&slot);
            let body = format!(
                "[Trash Info]\nPath={}\nDeletionDate={date}\n",
                percent_encode(path.as_os_str().as_bytes())
            );
            let moved = f
                .write_all(body.as_bytes())
                .map_err(trash_side)
                .and_then(|()| crate::source::ops::rename_no_replace(&path, &dest));
            drop(f);
            match moved {
                Ok(()) => return Ok(dest),
                // `files/<slot>` is taken (an orphan without info): next slot.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    let _ = fs::remove_file(&info_path);
                }
                Err(e) => {
                    let _ = fs::remove_file(&info_path);
                    return Err(if e.kind() == io::ErrorKind::CrossesDevices {
                        unsupported("the trash is on another filesystem")
                    } else {
                        e
                    });
                }
            }
        }
        Err(unsupported("no free name in the trash"))
    }

    /// Percent-encode a path for the `.trashinfo` `Path=` key: unreserved
    /// URI characters and `/` stay, every other byte becomes `%XX`.
    pub(crate) fn percent_encode(bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len());
        for &b in bytes {
            if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    /// `YYYY-MM-DDThh:mm:ss` for the `DeletionDate=` key. The spec asks for
    /// local time; std has no time-zone database, so this is UTC.
    pub(crate) fn deletion_date(t: std::time::SystemTime) -> String {
        let secs = t
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (y, m, d) = crate::model::civil_from_days((secs / 86_400) as i64);
        let s = secs % 86_400;
        format!(
            "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
            s / 3600,
            s / 60 % 60,
            s % 60
        )
    }
}

#[cfg(all(test, unix, not(target_os = "macos")))]
#[path = "trash_tests.rs"]
mod tests;
