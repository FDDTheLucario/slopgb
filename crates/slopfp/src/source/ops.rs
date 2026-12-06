// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Mutating file operations. None of them replaces an existing destination:
//! a name clash is an `AlreadyExists` error the caller shows, never an
//! overwrite. Deleting is [`remove`] (permanent) — the picker reaches it only
//! after an explicit confirmation, preferring `super::trash`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `AlreadyExists` if anything (even a broken symlink) sits at `dest`.
fn refuse_existing(dest: &Path) -> io::Result<()> {
    match dest.symlink_metadata() {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", dest.display()),
        )),
        Err(_) => Ok(()),
    }
}

/// `InvalidInput` when `dest` lies inside `src` (copying or moving a folder
/// into itself would recurse forever / orphan the tree).
fn refuse_nesting(src: &Path, dest: &Path) -> io::Result<()> {
    if dest.starts_with(src) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot put a folder inside itself",
        ));
    }
    Ok(())
}

/// Rename `dir/from` to `dir/to`, returning the new path.
pub fn rename(dir: &Path, from: &str, to: &str) -> io::Result<PathBuf> {
    let dest = dir.join(to);
    refuse_existing(&dest)?;
    fs::rename(dir.join(from), &dest)?;
    Ok(dest)
}

/// Copy `src` (a file, or a folder recursively) to the new path `dest`.
/// Symlinks are recreated as links on unix, not followed. A failure part-way
/// leaves what was already copied in place.
pub fn copy(src: &Path, dest: &Path) -> io::Result<()> {
    refuse_existing(dest)?;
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
    let mut from = fs::File::open(src)?;
    let mut to = fs::File::create_new(dest)?;
    io::copy(&mut from, &mut to)?;
    to.set_permissions(md.permissions())
}

/// Move `src` to the new path `dest`: a rename, or copy-then-delete when the
/// two sit on different filesystems. The source is deleted only after the
/// whole copy succeeded.
pub fn move_to(src: &Path, dest: &Path) -> io::Result<()> {
    refuse_existing(dest)?;
    refuse_nesting(src, dest)?;
    match fs::rename(src, dest) {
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
