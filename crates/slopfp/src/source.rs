// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The **only** module tree that touches `std::fs` — the picker's filesystem
//! source. Everything is std-only. Tested against real temp directories (see
//! `source_tests.rs` and the `source/*_tests.rs` siblings), platform-specific
//! bits gated behind `#[cfg(unix)]` etc.
//!
//! - this file: directory listing, home, roots, make folder.
//! - `places`: the places panel (user folders + mounts).
//! - `ops`: rename / copy / move / delete, never overwriting.
//! - `trash`: the freedesktop.org home trash.

use super::Entry;
use std::io;
use std::path::{Path, PathBuf};

mod ops;
mod places;
mod trash;

pub use ops::{copy, move_across, move_to, remove, remove_if_unchanged, rename};
pub use places::places;
pub use trash::trash;

/// Read `path` into a listing. Each child becomes an [`Entry`]: `is_dir`
/// **follows** symlinks (a symlink to a directory reads as a directory); `size`
/// and `mtime` (epoch seconds) come from metadata and are `None` when it cannot
/// be read (a broken symlink, a permission-denied child). An individual child
/// whose metadata fails is still listed (best-effort) — only a failure to open
/// `path` itself is an `Err`. `.`/`..` are not included.
pub fn read_dir(path: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(path)? {
        // A bad DirEntry (rare, e.g. a raced-away file) is skipped, not fatal.
        let Ok(entry) = entry else { continue };
        let os_name = entry.file_name();
        let name = os_name.to_string_lossy().into_owned();
        let raw = os_name.to_str().is_none().then_some(os_name);
        let child = entry.path();

        // Prefer symlink-following metadata (is_dir must follow); fall back to
        // the no-follow file type (a broken symlink -> not a dir) with no
        // size/mtime when metadata can't be read at all.
        let (is_dir, size, mtime) = match std::fs::metadata(&child) {
            Ok(md) => {
                let is_dir = md.is_dir();
                let size = (!is_dir).then_some(md.len());
                let mtime = md
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs());
                (is_dir, size, mtime)
            }
            Err(_) => {
                let is_dir = entry.file_type().is_ok_and(|ft| ft.is_dir());
                (is_dir, None, None)
            }
        };

        out.push(Entry {
            raw,
            ..Entry::new(name, is_dir, size, mtime)
        });
    }
    Ok(out)
}

/// The user's home directory: `$HOME` on unix, `%USERPROFILE%` on Windows.
/// `None` if unset. Std only (no `dirs` crate).
#[must_use]
pub fn home() -> Option<PathBuf> {
    #[cfg(windows)]
    let var = "USERPROFILE";
    #[cfg(not(windows))]
    let var = "HOME";
    std::env::var_os(var).map(PathBuf::from)
}

/// Filesystem roots to offer as quick jumps: `/` on unix; existing drive roots
/// `A:\\`..=`Z:\\` on Windows (probe existence, std only — no winapi).
#[must_use]
pub fn roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z')
            .map(|b| PathBuf::from(format!("{}:\\", b as char)))
            .filter(|p| p.exists())
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}

/// What an entry is, to tell later whether a path still names the same
/// entry — checked before a delayed destructive step (a confirmed delete, a
/// paste of a cut entry) so it never acts on a replacement. Unix compares
/// the device + inode, plus a file's size and modification time (a folder's
/// change with every entry inside). Only unix has one: see
/// [`VERIFIES_IDENTITY`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileId {
    is_dir: bool,
    dev_ino: (u64, u64),
    len_mtime: Option<(u64, Option<std::time::SystemTime>)>,
}

/// The [`FileId`] of the entry at `path` (not following a final link);
/// `None` when it cannot be read, or on a platform without a device + inode
/// (see [`VERIFIES_IDENTITY`]). Callers treat `None` as "not the same
/// entry".
#[must_use]
pub fn identity(path: &Path) -> Option<FileId> {
    let md = path.symlink_metadata().ok()?;
    #[cfg(unix)]
    let dev_ino = {
        use std::os::unix::fs::MetadataExt;
        Some((md.dev(), md.ino()))
    };
    #[cfg(not(unix))]
    let dev_ino = None;
    let len_mtime = (!md.is_dir()).then(|| (md.len(), md.modified().ok()));
    file_id(md.is_dir(), dev_ino, len_mtime)
}

/// Whether [`identity`] can tell entries apart on this platform (it needs a
/// device + inode, which std exposes on unix only). Where it can't, every
/// step that re-checks an identity (delete, cut-and-paste) is refused.
pub const VERIFIES_IDENTITY: bool = cfg!(unix);

/// A [`FileId`] from its parts; `None` without a device + inode (non-unix):
/// size + mtime alone can't tell two entries apart (two files can share
/// them; a folder's change with its contents).
pub(crate) fn file_id(
    is_dir: bool,
    dev_ino: Option<(u64, u64)>,
    len_mtime: Option<(u64, Option<std::time::SystemTime>)>,
) -> Option<FileId> {
    dev_ino.map(|dev_ino| FileId {
        is_dir,
        dev_ino,
        len_mtime,
    })
}

/// Something is at `path`, or it cannot be told that nothing is (any error
/// other than not-found counts as occupied).
#[must_use]
pub fn occupied(path: &Path) -> bool {
    !matches!(path.symlink_metadata(), Err(e) if e.kind() == io::ErrorKind::NotFound)
}

/// `path` is a folder (or a link to one).
#[must_use]
pub fn is_dir(path: &Path) -> bool {
    path.is_dir()
}

/// Create directory `name` inside `parent`, returning its path. Errors
/// (already-exists, permission denied) propagate for the caller to surface as
/// a status message.
pub fn make_dir(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let p = parent.join(name);
    std::fs::create_dir(&p)?;
    Ok(p)
}

#[cfg(test)]
#[path = "source_tests.rs"]
pub(crate) mod tests;
