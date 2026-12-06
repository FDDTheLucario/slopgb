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

/// Rename `src` to the new name `dest` (same filesystem), atomically refusing
/// with `AlreadyExists` when anything is at `dest`. A file or link is
/// hard-linked to `dest` and then unlinked from `src`; a folder claims `dest`
/// with an empty `create_dir` that the unix rename then replaces (anything
/// landing in the claim meanwhile makes the rename fail instead). Where
/// hard links are unsupported (FAT, some FUSE) a file is copied with
/// `create_new` and then removed. `CrossesDevices` is returned as-is.
pub(crate) fn rename_no_replace(src: &Path, dest: &Path) -> io::Result<()> {
    if src.symlink_metadata()?.is_dir() {
        #[cfg(unix)]
        fs::create_dir(dest)?;
        let moved = fs::rename(src, dest);
        #[cfg(unix)]
        if moved.is_err() {
            let _ = fs::remove_dir(dest);
        }
        return moved;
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
        Err(_) => copy_tree(src, dest)?,
    }
    fs::remove_file(src).inspect_err(|_| {
        // Undo: `dest` is our own new name for the same file.
        let _ = fs::remove_file(dest);
    })
}

/// Copy `src` (a regular file, a link, or a folder recursively) to the new
/// path `dest`. Links are recreated on unix, never followed; devices, FIFOs
/// and sockets are refused. A failure part-way leaves what was already
/// copied in place.
pub fn copy(src: &Path, dest: &Path) -> io::Result<()> {
    refuse_nesting(src, dest)?;
    copy_tree(src, dest)
}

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
        return Ok(());
    }
    if !md.is_file() {
        return Err(invalid(&format!(
            "{} is not a regular file (device, pipe or socket)",
            src.display()
        )));
    }
    let mut from = fs::File::open(src)?;
    let mut to = fs::File::create_new(dest)?;
    io::copy(&mut from, &mut to)?;
    to.set_permissions(md.permissions())
}

/// Move `src` to the new path `dest`: a no-replace rename, or — across
/// filesystems — a copy and then deleting the source, only after the whole
/// copy succeeded.
pub fn move_to(src: &Path, dest: &Path) -> io::Result<()> {
    refuse_nesting(src, dest)?;
    match rename_no_replace(src, dest) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            copy_tree(src, dest)?;
            remove(src)
        }
        r => r,
    }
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
