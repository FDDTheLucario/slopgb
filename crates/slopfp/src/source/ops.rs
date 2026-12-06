// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Mutating file operations. None of them replaces an existing destination,
//! and the refusal is atomic, never a check followed by a write: every new
//! name is claimed by a call that fails with `AlreadyExists` when the name is
//! taken (`create_dir`, `File::create_new`, `symlink`, `hard_link`), so an
//! entry appearing at the destination mid-operation survives. Deleting is
//! [`remove`] (permanent) — the picker reaches it only after an explicit
//! confirmation, preferring `super::trash`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_string())
}

/// `InvalidInput` when `dest` would lie inside the folder `src` — judged on
/// the canonical paths, so a symlinked spelling of the subtree is caught too
/// (copying a folder into itself would recurse until the disk or the path
/// length runs out).
fn refuse_nesting(src: &Path, dest: &Path) -> io::Result<()> {
    if !src.symlink_metadata()?.is_dir() {
        return Ok(());
    }
    let src = fs::canonicalize(src)?;
    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty());
    let parent = fs::canonicalize(parent.unwrap_or(Path::new(".")))?;
    if parent.starts_with(&src) {
        return Err(invalid("cannot put a folder inside itself"));
    }
    Ok(())
}

/// Give the entry at `src` the new name `to` in the same folder, returning
/// its new path.
pub fn rename(src: &Path, to: &str) -> io::Result<PathBuf> {
    let dest = src.with_file_name(to);
    rename_no_replace(src, &dest)?;
    Ok(dest)
}

/// Rename `src` to the new name `dest` (same filesystem), refusing with
/// `AlreadyExists` when anything else is at `dest`:
///
/// - `dest` already names this very entry (a case-only rename on a
///   case-insensitive filesystem, or another hard link): a plain rename, the
///   only way to change the spelling. An entry swapped in between that
///   identity check and the rename would be replaced; the window is one
///   `stat` long and exists only in this case.
/// - A file is hard-linked to `dest` (atomic: fails if taken) and then
///   unlinked from `src`; where hard links are unsupported (FAT, some FUSE)
///   it is copied with `create_new`, synced, and then removed.
/// - A link is recreated at `dest` (`symlink`, atomic) and then removed —
///   never hard-linked, which follows the link on some platforms.
/// - A folder: see [`rename_dir`].
///
/// `CrossesDevices` is returned as-is for the caller to decide.
pub(crate) fn rename_no_replace(src: &Path, dest: &Path) -> io::Result<()> {
    let md = src.symlink_metadata()?;
    let here = super::identity(src);
    if here.is_some() && super::identity(dest) == here {
        return fs::rename(src, dest);
    }
    if md.is_dir() {
        return rename_dir(src, dest);
    }
    if md.file_type().is_symlink() {
        return move_link(src, dest);
    }
    match fs::hard_link(src, dest) {
        Ok(()) => {}
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::AlreadyExists | io::ErrorKind::CrossesDevices
            ) =>
        {
            return Err(e);
        }
        Err(_) => {
            copy_file(src, dest, &md)?;
            sync_parent(dest)?;
        }
    }
    fs::remove_file(src).inspect_err(|_| {
        // Undo: `dest` is our own new name (or copy) of the same file.
        let _ = fs::remove_file(dest);
    })
}

/// A folder rename. Unix: claim `dest` with an empty `create_dir` that the
/// rename then replaces (anything landing in the claim meanwhile makes the
/// rename fail instead). Elsewhere std offers no claim a folder rename can
/// replace, so `dest` is checked first; an entry created between that check
/// and the rename could be replaced (Windows' rename replaces files, not
/// folders).
fn rename_dir(src: &Path, dest: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::create_dir(dest)?;
        let moved = fs::rename(src, dest);
        if moved.is_err() {
            let _ = fs::remove_dir(dest);
        }
        moved
    }
    #[cfg(not(unix))]
    {
        refuse_occupied(dest)?;
        fs::rename(src, dest)
    }
}

/// Move the link `src` to `dest` as a link. Unix: recreate it (atomic
/// no-replace), then remove the original. Elsewhere: check, then rename,
/// with the same residual window as [`rename_dir`].
fn move_link(src: &Path, dest: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(fs::read_link(src)?, dest)?;
        fs::remove_file(src).inspect_err(|_| {
            let _ = fs::remove_file(dest);
        })
    }
    #[cfg(not(unix))]
    {
        refuse_occupied(dest)?;
        fs::rename(src, dest)
    }
}

#[cfg(not(unix))]
fn refuse_occupied(dest: &Path) -> io::Result<()> {
    if super::occupied(dest) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", dest.display()),
        ));
    }
    Ok(())
}

/// Flush folder `dir`'s entries to disk, so new names in it survive a crash
/// before a source is deleted. Unix only: std cannot open a folder for
/// syncing elsewhere.
fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// [`sync_dir`] the folder holding `path`.
fn sync_parent(path: &Path) -> io::Result<()> {
    match path.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(dir) => sync_dir(dir),
        None => Ok(()),
    }
}

/// Copy `src` (a regular file, a link, or a folder recursively) to the new
/// path `dest`. Links are recreated on unix, never followed; devices, FIFOs
/// and sockets are refused. A file that fails part-way is removed; a folder
/// that fails part-way keeps what was already copied.
pub fn copy(src: &Path, dest: &Path) -> io::Result<()> {
    refuse_nesting(src, dest)?;
    copy_tree(src, dest)
}

/// Copy a tree with every file synced to disk and every new folder's entries
/// flushed, so a move can delete the source afterwards.
fn copy_tree(src: &Path, dest: &Path) -> io::Result<()> {
    let md = src.symlink_metadata()?;
    if md.file_type().is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(fs::read_link(src)?, dest);
        #[cfg(not(unix))]
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "copying a link is not supported on this platform",
        ));
    }
    if md.is_dir() {
        fs::create_dir(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dest.join(entry.file_name()))?;
        }
        return sync_dir(dest);
    }
    if !md.is_file() {
        return Err(invalid(&format!(
            "{} is not a regular file (device, pipe or socket)",
            src.display()
        )));
    }
    copy_file(src, dest, &md)
}

/// Copy the regular file `src` to the new file `dest` (`create_new`), synced.
/// Once `dest` is created it is ours: any later failure removes it rather
/// than leaving a partial copy.
fn copy_file(src: &Path, dest: &Path, md: &fs::Metadata) -> io::Result<()> {
    let mut from = fs::File::open(src)?;
    // Scoped so the new file is closed before a removal (Windows cannot
    // delete an open file).
    let done = {
        let mut to = fs::File::create_new(dest)?;
        io::copy(&mut from, &mut to)
            .and_then(|_| to.set_permissions(md.permissions()))
            .and_then(|()| to.sync_all())
    };
    if done.is_err() {
        let _ = fs::remove_file(dest);
    }
    done
}

/// Move `src` to the new path `dest`: a no-replace rename, or — across
/// filesystems — a synced copy and then deleting the source, only after the
/// whole copy succeeded.
pub fn move_to(src: &Path, dest: &Path) -> io::Result<()> {
    refuse_nesting(src, dest)?;
    match rename_no_replace(src, dest) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            copy_tree(src, dest)?;
            sync_parent(dest)?;
            remove(src)
        }
        r => r,
    }
}

/// [`remove`] `path` only if it is still the entry `id` was taken from;
/// `InvalidInput` otherwise. The check runs immediately before the delete,
/// but std has no way to delete "this inode" — an entry swapped in during
/// that last instant (or, for a folder, while `remove_dir_all` walks it)
/// would still be removed. The window is the time between one `stat` and
/// the delete call.
pub fn remove_if_unchanged(path: &Path, id: &super::FileId) -> io::Result<()> {
    if super::identity(path).as_ref() != Some(id) {
        return Err(invalid("it changed since it was chosen"));
    }
    remove(path)
}

/// Delete `path` permanently: a file or link (the link itself, never its
/// target), or a folder with everything in it.
pub fn remove(path: &Path) -> io::Result<()> {
    if path.symlink_metadata()?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
