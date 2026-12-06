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
/// - A case-only rename (`foo` -> `Foo`, same folder) where `dest` already
///   is this very entry — a case-insensitive filesystem — is a plain rename,
///   the only way to change the spelling, verified afterwards (see
///   [`case_only_rename`]). It needs a real identity, so off unix it is
///   refused like any taken name.
/// - A file is hard-linked to `dest` (atomic: fails if taken), then
///   [`finish_move`]; where it can't be hard-linked, see
///   [`rename_over_claim`].
/// - A link is recreated at `dest` (`symlink`, atomic) — never hard-linked,
///   which follows the link on some platforms; then [`finish_move`].
///   Refused off unix (see [`move_link`]).
/// - A folder: see [`rename_dir`].
///
/// `CrossesDevices` is returned as-is for the caller to decide.
pub(crate) fn rename_no_replace(src: &Path, dest: &Path) -> io::Result<()> {
    rename_with(src, dest, |a, b| fs::hard_link(a, b))
}

/// [`rename_no_replace`] with its hard-link step as `link`.
fn rename_with(
    src: &Path,
    dest: &Path,
    link: fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let md = src.symlink_metadata()?;
    if is_case_only(src, dest) {
        let here = super::identity(src);
        if here.is_some() && super::identity(dest) == here {
            return case_only_rename(src, dest);
        }
    }
    if md.is_dir() {
        return rename_dir(src, dest);
    }
    if md.file_type().is_symlink() {
        return move_link(src, dest);
    }
    match link(src, dest) {
        Ok(()) => finish_move(src, dest),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::AlreadyExists | io::ErrorKind::CrossesDevices
            ) =>
        {
            Err(e)
        }
        Err(_) => rename_over_claim(src, dest),
    }
}

/// Rename the file `src` to `dest` where it can't be hard-linked (FAT /
/// exFAT, a file another user owns under Linux `protected_hardlinks`):
/// claim `dest` with an empty `create_new` file (fails if taken), then
/// rename `src` over the claim, which replaces it in one step and keeps the
/// file itself (contents, times, owner). The claim is re-checked right
/// before — its identity on unix; elsewhere only that it is still an empty
/// file — so the window left is the claim being deleted and another file
/// put in its place between that check and the rename. A failed rename
/// removes the claim while it is still ours.
fn rename_over_claim(src: &Path, dest: &Path) -> io::Result<()> {
    drop(fs::File::create_new(dest)?);
    let claim = super::identity(dest);
    let ours = || match &claim {
        Some(id) => super::identity(dest).as_ref() == Some(id),
        None => dest
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == 0),
    };
    let moved = if ours() {
        fs::rename(src, dest)
    } else {
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} was taken meanwhile", dest.display()),
        ))
    };
    if moved.is_err() && ours() {
        let _ = fs::remove_file(dest);
    }
    moved
}

/// `src` and `dest` are the same folder and names that differ only in case.
fn is_case_only(src: &Path, dest: &Path) -> bool {
    let names = src
        .file_name()
        .and_then(|n| n.to_str())
        .zip(dest.file_name().and_then(|n| n.to_str()));
    src.parent() == dest.parent()
        && names.is_some_and(|(a, b)| a != b && a.to_lowercase() == b.to_lowercase())
}

/// Rename `src` to its case variant `dest`, which the filesystem already
/// resolves to the same entry, then confirm from the folder listing that
/// exactly `dest`'s spelling is there and `src`'s is gone: a filesystem may
/// report success without changing anything (POSIX rename onto another
/// link of the same file; a case-folding Linux mount). A lookup can't
/// confirm it — a case-insensitive lookup still finds the old spelling.
fn case_only_rename(src: &Path, dest: &Path) -> io::Result<()> {
    fs::rename(src, dest)?;
    let dir = src.parent().filter(|p| !p.as_os_str().is_empty());
    // Every entry must be read: a skipped one could be `src`'s, making a
    // rename that changed nothing look done.
    let names = fs::read_dir(dir.unwrap_or(Path::new(".")))?
        .map(|e| e.map(|e| e.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    let has = |p: &Path| p.file_name().is_some_and(|n| names.iter().any(|m| m == n));
    if has(dest) && !has(src) {
        Ok(())
    } else {
        Err(io::Error::other(
            "the filesystem did not change the name; rename it via another name first",
        ))
    }
}

/// Complete a move whose new name `dest` exists (a hard link or a recreated
/// link): flush that name to disk ([`sync_dir`]), then remove `src`. If
/// either step fails while `src` still exists, `dest` — ours — is removed
/// again and `src` kept. If `src` is already gone (unlinked by someone else
/// meanwhile), `dest` is now the only copy: it stays, and the move counts as
/// done.
fn finish_move(src: &Path, dest: &Path) -> io::Result<()> {
    let done = sync_parent(dest).and_then(|()| fs::remove_file(src));
    match done {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => {
            if src.symlink_metadata().is_ok() {
                let _ = fs::remove_file(dest);
            }
            Err(e)
        }
        ok => ok,
    }
}

/// A folder rename. Unix: claim `dest` with an empty `create_dir` that the
/// rename then replaces (anything landing in the claim meanwhile makes the
/// rename fail instead). Refused elsewhere: std's Windows rename
/// (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`, retried through
/// `FileRenameInfoEx` with replace + POSIX semantics) can replace an
/// existing entry, and without an identity a claim can't be re-checked.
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
        let _ = (src, dest);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "renaming a folder is not supported on this platform",
        ))
    }
}

/// Move the link `src` to `dest` as a link. Unix: recreate it (atomic
/// no-replace), then [`finish_move`]. Refused elsewhere, for the reason
/// [`rename_dir`] gives.
fn move_link(src: &Path, dest: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(fs::read_link(src)?, dest)?;
        finish_move(src, dest)
    }
    #[cfg(not(unix))]
    {
        let _ = (src, dest);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "moving a link is not supported on this platform",
        ))
    }
}

/// Flush folder `dir`'s entries to disk, so new names in it survive a crash
/// before a source is deleted. Skipped, like the settings writer's folder
/// sync, where it can't be done at all (see [`cannot_flush`]); any other
/// error (EIO, ...) fails. Unix only: std cannot open a folder for syncing
/// elsewhere.
fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    match fs::File::open(dir).and_then(|d| d.sync_all()) {
        Err(e) if !cannot_flush(&e) => return Err(e),
        _ => {}
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// `e` says this folder can't be flushed here at all, not that flushing
/// failed: it can't be opened (a write-only folder), or its filesystem has
/// no folder sync (EINVAL: VirtualBox shared folders; ENOTSUP: macOS
/// `F_FULLFSYNC` on some volumes, which std leaves uncategorised).
#[cfg(unix)]
fn cannot_flush(e: &io::Error) -> bool {
    const MACOS_ENOTSUP: i32 = 45;
    matches!(
        e.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
    ) || (cfg!(target_vendor = "apple") && e.raw_os_error() == Some(MACOS_ENOTSUP))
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

/// Copy the regular file `src` to the new file `dest` (`create_new`), synced,
/// with its permissions and (best effort) its modification time. Once
/// `dest` is created it is ours: any later failure removes it rather than
/// leaving a partial copy.
fn copy_file(src: &Path, dest: &Path, md: &fs::Metadata) -> io::Result<()> {
    let mut from = fs::File::open(src)?;
    // Scoped so the new file is closed before a removal (Windows cannot
    // delete an open file).
    let done = {
        let mut to = fs::File::create_new(dest)?;
        io::copy(&mut from, &mut to)
            .and_then(|_| to.set_permissions(md.permissions()))
            .and_then(|()| {
                if let Ok(t) = md.modified() {
                    let _ = to.set_modified(t);
                }
                to.sync_all()
            })
    };
    if done.is_err() {
        let _ = fs::remove_file(dest);
    }
    done
}

/// Move `src` to the new path `dest`: a no-replace rename, or — across
/// filesystems — a synced copy and then deleting the source, only after the
/// whole copy succeeded and only if the source is still what was copied
/// (`finish_cross_device`). Off unix only the copied files are synced, not the
/// new folders' entries (std can't open a folder to flush it there), so a
/// crash right after a cross-device folder move could lose names the copy
/// made.
pub fn move_to(src: &Path, dest: &Path) -> io::Result<()> {
    refuse_nesting(src, dest)?;
    match rename_no_replace(src, dest) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            let id = super::identity(src);
            finish_cross_device(src, dest, id)
        }
        r => r,
    }
}

/// The cross-device half of [`move_to`]: copy `src` to `dest` (synced), then
/// delete `src` only if it is still the entry `id` was taken from before the
/// copy. A long copy leaves time for `src` to be swapped; then, or with no
/// identity to check (off unix), the source is kept beside the copy and an
/// error says so. A delete that fails is reported as such (a folder's may
/// have removed part of it). Changes made *inside* a source folder during
/// its copy are not seen (a folder's identity is its device + inode): files
/// created there meanwhile are not copied and are deleted with it.
fn finish_cross_device(src: &Path, dest: &Path, id: Option<super::FileId>) -> io::Result<()> {
    copy_tree(src, dest)?;
    sync_parent(dest)?;
    let Some(id) = id else {
        return Err(io::Error::other(
            "copied, but the original was kept: it cannot be verified unchanged here",
        ));
    };
    if super::identity(src).as_ref() != Some(&id) {
        return Err(io::Error::other(
            "copied, but the original was kept: it changed during the copy",
        ));
    }
    remove(src).map_err(|e| {
        let what = if id.is_dir {
            "deleting the original stopped part-way (some of it may be gone)"
        } else {
            "the original could not be deleted"
        };
        io::Error::new(e.kind(), format!("copied, but {what}: {e}"))
    })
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
