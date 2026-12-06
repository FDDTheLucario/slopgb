// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! File operations against real temp dirs: each succeeds on a fresh name and
//! refuses (leaving both sides untouched) when the destination exists.
use super::*;
use crate::source::tests::unique_temp_dir;
use std::fs;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

#[test]
fn rename_moves_and_refuses_to_overwrite() {
    let d = unique_temp_dir("ops-rename");
    fs::write(d.join("a.gb"), b"a").unwrap();
    fs::write(d.join("b.gb"), b"b").unwrap();

    let err = rename(&d.join("a.gb"), "b.gb").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(d.join("b.gb")).unwrap(), b"b", "b.gb untouched");
    assert!(d.join("a.gb").exists());

    assert_eq!(rename(&d.join("a.gb"), "c.gb").unwrap(), d.join("c.gb"));
    assert_eq!(fs::read(d.join("c.gb")).unwrap(), b"a");
    assert!(!d.join("a.gb").exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn copy_file_and_tree_refuse_existing_and_self_nesting() {
    let d = unique_temp_dir("ops-copy");
    fs::create_dir_all(d.join("src/sub")).unwrap();
    fs::write(d.join("src/sub/x.sav"), b"save").unwrap();
    fs::write(d.join("f.gb"), b"rom").unwrap();

    copy(&d.join("f.gb"), &d.join("g.gb")).unwrap();
    assert_eq!(fs::read(d.join("g.gb")).unwrap(), b"rom");
    assert_eq!(
        copy(&d.join("f.gb"), &d.join("g.gb")).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );

    copy(&d.join("src"), &d.join("dst")).unwrap();
    assert_eq!(fs::read(d.join("dst/sub/x.sav")).unwrap(), b"save");
    assert!(d.join("src/sub/x.sav").exists(), "a copy keeps the source");

    let nested = copy(&d.join("src"), &d.join("src/sub/inner")).unwrap_err();
    assert_eq!(nested.kind(), io::ErrorKind::InvalidInput);
    assert!(!d.join("src/sub/inner").exists());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn copy_recreates_symlinks_instead_of_following_them() {
    let d = unique_temp_dir("ops-copylink");
    fs::create_dir(d.join("src")).unwrap();
    std::os::unix::fs::symlink("/nonexistent/target", d.join("src/link")).unwrap();
    copy(&d.join("src"), &d.join("dst")).unwrap();
    assert_eq!(
        fs::read_link(d.join("dst/link")).unwrap(),
        PathBuf::from("/nonexistent/target")
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn move_to_moves_and_refuses_to_overwrite() {
    let d = unique_temp_dir("ops-move");
    fs::create_dir(d.join("dir")).unwrap();
    fs::write(d.join("a"), b"a").unwrap();
    fs::write(d.join("dir/a"), b"old").unwrap();

    assert_eq!(
        move_to(&d.join("a"), &d.join("dir/a")).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(d.join("dir/a")).unwrap(), b"old");

    move_to(&d.join("a"), &d.join("dir/b")).unwrap();
    assert!(!d.join("a").exists());
    assert_eq!(fs::read(d.join("dir/b")).unwrap(), b"a");

    let nested = move_to(&d.join("dir"), &d.join("dir/deeper")).unwrap_err();
    assert_eq!(nested.kind(), io::ErrorKind::InvalidInput);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn remove_deletes_files_and_whole_dirs() {
    let d = unique_temp_dir("ops-remove");
    fs::create_dir_all(d.join("dir/sub")).unwrap();
    fs::write(d.join("dir/sub/f"), b"x").unwrap();
    fs::write(d.join("f"), b"x").unwrap();
    remove(&d.join("f")).unwrap();
    remove(&d.join("dir")).unwrap();
    assert!(!d.join("f").exists());
    assert!(!d.join("dir").exists());
    assert!(remove(&d.join("missing")).is_err());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn remove_on_a_dir_symlink_removes_only_the_link() {
    let d = unique_temp_dir("ops-removelink");
    fs::create_dir(d.join("real")).unwrap();
    fs::write(d.join("real/keep"), b"x").unwrap();
    std::os::unix::fs::symlink(d.join("real"), d.join("link")).unwrap();
    remove(&d.join("link")).unwrap();
    assert!(d.join("real/keep").exists());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn copy_refuses_a_symlinked_spelling_of_its_own_subtree() {
    let d = unique_temp_dir("ops-alias");
    fs::create_dir_all(d.join("src/sub")).unwrap();
    std::os::unix::fs::symlink(d.join("src"), d.join("alias")).unwrap();
    let err = copy(&d.join("src"), &d.join("alias/sub/inner")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{err}");
    assert!(!d.join("src/sub/inner").exists(), "nothing was created");
    let err = move_to(&d.join("src"), &d.join("alias/sub/inner")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{err}");
    assert!(d.join("src/sub").is_dir());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_self_referencing_link_inside_the_tree_is_copied_as_a_link() {
    let d = unique_temp_dir("ops-loop");
    fs::create_dir(d.join("src")).unwrap();
    std::os::unix::fs::symlink(d.join("src"), d.join("src/loop")).unwrap();
    copy(&d.join("src"), &d.join("dst")).unwrap();
    assert!(
        fs::symlink_metadata(d.join("dst/loop"))
            .unwrap()
            .is_symlink()
    );
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn copy_refuses_devices_and_sockets() {
    let d = unique_temp_dir("ops-special");
    let err = copy(Path::new("/dev/null"), &d.join("null")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{err}");
    assert!(
        fs::symlink_metadata(d.join("null")).is_err(),
        "no file left"
    );

    let sock = d.join("tree/sock");
    fs::create_dir(d.join("tree")).unwrap();
    let _listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    let err = copy(&sock, &d.join("sock2")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{err}");
    let err = copy(&d.join("tree"), &d.join("tree2")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "inside a tree too");
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn moving_a_folder_onto_an_empty_folder_is_refused() {
    let d = unique_temp_dir("ops-emptydir");
    fs::create_dir_all(d.join("a/inner")).unwrap();
    fs::create_dir(d.join("b")).unwrap();
    let err = move_to(&d.join("a"), &d.join("b")).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert!(d.join("a/inner").is_dir() && d.join("b").is_dir());
    let err = rename(&d.join("a"), "b").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_destination_that_cannot_be_checked_is_not_written() {
    use std::os::unix::fs::PermissionsExt;
    let d = unique_temp_dir("ops-stat");
    let locked = d.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(d.join("f"), b"x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let is_root = fs::read_dir(&locked).is_ok();
    let copied = copy(&d.join("f"), &locked.join("f"));
    let moved = move_to(&d.join("f"), &locked.join("g"));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if !is_root {
        assert_eq!(copied.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(moved.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert!(d.join("f").exists());
    }
    let _ = fs::remove_dir_all(&d);
}

/// Race a writer creating `dest` against `op` moving a file there: whenever
/// the writer's file was created it must survive — the move may never
/// replace it.
fn race_never_replaces(tag: &str, op: impl Fn(&Path, &Path) -> io::Result<()>) {
    use std::sync::{Arc, Barrier};
    use std::thread;
    let d = unique_temp_dir(tag);
    let (src, dest) = (d.join("src"), d.join("dest"));
    for _ in 0..400 {
        fs::write(&src, b"moved").unwrap();
        let _ = fs::remove_file(&dest);
        let go = Arc::new(Barrier::new(2));
        let (go2, dest2) = (go.clone(), dest.clone());
        let writer = thread::spawn(move || {
            go2.wait();
            (0..200).any(|_| {
                use std::io::Write;
                fs::File::create_new(&dest2).is_ok_and(|mut f| f.write_all(b"victim").is_ok())
            })
        });
        go.wait();
        let _ = op(&src, &dest);
        if writer.join().unwrap() {
            assert_eq!(
                fs::read(&dest).unwrap(),
                b"victim",
                "a new file was replaced"
            );
        }
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_destination_appearing_mid_move_is_never_replaced() {
    race_never_replaces("ops-race-move", move_to);
    race_never_replaces("ops-race-rename", |s, t| {
        rename(s, &t.file_name().unwrap().to_string_lossy()).map(drop)
    });
    race_never_replaces("ops-race-claim", |s, t| rename_with(s, t, no_link));
}

/// A filesystem without hard links (FAT, exFAT), or a file another user
/// owns under Linux `protected_hardlinks`.
fn no_link(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "no hard links"))
}

/// An old modification time, unlike any a fresh copy would get.
fn age(path: &Path) -> std::time::SystemTime {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let f = fs::File::options().write(true).open(path).unwrap();
    f.set_modified(t).unwrap();
    t
}

#[test]
fn without_hard_links_a_rename_claims_the_name_and_keeps_the_file() {
    let d = unique_temp_dir("ops-nolink");
    fs::write(d.join("a"), b"a").unwrap();
    fs::write(d.join("b"), b"b").unwrap();
    let err = rename_with(&d.join("a"), &d.join("b"), no_link).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(d.join("b")).unwrap(), b"b", "b untouched");

    let t = age(&d.join("a"));
    rename_with(&d.join("a"), &d.join("c"), no_link).unwrap();
    assert_eq!(fs::read(d.join("c")).unwrap(), b"a");
    assert!(!d.join("a").exists());
    assert_eq!(fs::metadata(d.join("c")).unwrap().modified().unwrap(), t);
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn without_hard_links_an_unreadable_file_still_renames_as_itself() {
    use std::os::unix::fs::PermissionsExt;
    let d = unique_temp_dir("ops-nolink-unreadable");
    fs::write(d.join("a"), b"a").unwrap();
    fs::set_permissions(d.join("a"), fs::Permissions::from_mode(0o000)).unwrap();
    let before = crate::source::identity(&d.join("a")).unwrap();
    rename_with(&d.join("a"), &d.join("b"), no_link).unwrap();
    assert_eq!(
        crate::source::identity(&d.join("b")),
        Some(before),
        "same file"
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn copy_keeps_the_modification_time() {
    let d = unique_temp_dir("ops-copy-mtime");
    fs::write(d.join("a"), b"a").unwrap();
    let t = age(&d.join("a"));
    copy(&d.join("a"), &d.join("b")).unwrap();
    assert_eq!(fs::metadata(d.join("b")).unwrap().modified().unwrap(), t);
    let _ = fs::remove_dir_all(&d);
}

/// Off unix std's rename can replace (an empty folder, through its POSIX
/// fallback) and there is no folder claim it replaces only when ours, so
/// folder renames are refused; links can't be moved as links either.
#[cfg(not(unix))]
#[test]
fn off_unix_a_folder_rename_is_refused() {
    let d = unique_temp_dir("ops-dir-rename");
    fs::create_dir_all(d.join("a/inner")).unwrap();
    let err = rename(&d.join("a"), "b").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Unsupported);
    assert!(d.join("a/inner").is_dir() && !d.join("b").exists());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_case_only_rename_the_filesystem_ignores_is_an_error() {
    // `foo` -> `Foo` where `Foo` already is the same entry: a case-insensitive
    // filesystem, or here two hard links. rename(2) then returns success
    // without changing anything; that must not be reported as done.
    let d = unique_temp_dir("ops-caseonly");
    fs::write(d.join("foo"), b"x").unwrap();
    fs::hard_link(d.join("foo"), d.join("Foo")).unwrap();
    assert!(rename(&d.join("foo"), "Foo").is_err());
    assert!(d.join("foo").exists() && d.join("Foo").exists());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_hard_link_under_another_name_is_refused_as_occupied() {
    let d = unique_temp_dir("ops-hardlink");
    fs::write(d.join("foo"), b"x").unwrap();
    fs::hard_link(d.join("foo"), d.join("bar")).unwrap();
    let err = rename(&d.join("foo"), "bar").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert!(d.join("foo").exists() && d.join("bar").exists());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_move_into_a_folder_that_cannot_be_opened_still_works() {
    // A write-only (0300) folder takes new entries but can't be opened to
    // flush them. That flush is best effort (like the settings writer):
    // failing every move there would make the folder unusable, so only a
    // real I/O error from the flush undoes a move.
    use std::os::unix::fs::PermissionsExt;
    let d = unique_temp_dir("ops-noflush");
    let dir = d.join("write-only");
    fs::create_dir(&dir).unwrap();
    fs::write(d.join("f"), b"x").unwrap();
    std::os::unix::fs::symlink("/nonexistent", d.join("l")).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o300)).unwrap();
    let file = move_to(&d.join("f"), &dir.join("f"));
    let link = move_to(&d.join("l"), &dir.join("l"));
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    file.unwrap();
    link.unwrap();
    assert_eq!(fs::read(dir.join("f")).unwrap(), b"x");
    assert!(fs::symlink_metadata(dir.join("l")).unwrap().is_symlink());
    assert!(!d.join("f").exists() && fs::symlink_metadata(d.join("l")).is_err());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn only_a_folder_that_cannot_be_flushed_at_all_is_skipped() {
    use io::ErrorKind as K;
    for kind in [K::PermissionDenied, K::InvalidInput, K::Unsupported] {
        assert!(cannot_flush(&io::Error::from(kind)), "{kind:?}");
    }
    for kind in [K::Other, K::StorageFull, K::QuotaExceeded] {
        assert!(!cannot_flush(&io::Error::from(kind)), "{kind:?}");
    }
    assert!(!cannot_flush(&io::Error::from_raw_os_error(5)), "EIO");
}

#[cfg(unix)]
#[test]
fn a_move_whose_source_cannot_be_unlinked_is_undone() {
    use std::os::unix::fs::PermissionsExt;
    let d = unique_temp_dir("ops-nounlink");
    fs::create_dir_all(d.join("ro")).unwrap();
    fs::create_dir(d.join("to")).unwrap();
    fs::write(d.join("ro/f"), b"x").unwrap();
    fs::set_permissions(d.join("ro"), fs::Permissions::from_mode(0o555)).unwrap();
    let is_root = fs::File::create_new(d.join("ro/probe")).is_ok();
    let moved = move_to(&d.join("ro/f"), &d.join("to/f"));
    fs::set_permissions(d.join("ro"), fs::Permissions::from_mode(0o755)).unwrap();
    if !is_root {
        assert_eq!(moved.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(d.join("ro/f")).unwrap(), b"x", "the source stays");
        assert!(!d.join("to/f").exists(), "the new name is undone");
    }
    let _ = fs::remove_dir_all(&d);
}

#[cfg(target_os = "linux")]
#[test]
fn a_copy_that_fails_part_way_leaves_no_partial_file() {
    let d = unique_temp_dir("ops-partial");
    // A regular file that opens but fails on the first read (EIO): our own
    // address space at offset 0.
    assert!(copy(Path::new("/proc/self/mem"), &d.join("mem")).is_err());
    assert!(
        fs::symlink_metadata(d.join("mem")).is_err(),
        "the partial copy is removed"
    );
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn moving_or_renaming_a_symlink_keeps_it_a_symlink() {
    let d = unique_temp_dir("ops-movelink");
    fs::create_dir(d.join("real")).unwrap();
    fs::write(d.join("real/keep"), b"x").unwrap();
    std::os::unix::fs::symlink(d.join("real"), d.join("link")).unwrap();
    std::os::unix::fs::symlink("/nonexistent", d.join("dangling")).unwrap();

    rename(&d.join("link"), "link2").unwrap();
    assert!(fs::symlink_metadata(d.join("link2")).unwrap().is_symlink());
    assert_eq!(fs::read_link(d.join("link2")).unwrap(), d.join("real"));
    assert!(fs::symlink_metadata(d.join("link")).is_err());

    move_to(&d.join("dangling"), &d.join("real/dangling")).unwrap();
    let moved = d.join("real/dangling");
    assert!(fs::symlink_metadata(&moved).unwrap().is_symlink());
    assert_eq!(
        fs::read_link(&moved).unwrap(),
        PathBuf::from("/nonexistent")
    );
    assert!(d.join("real/keep").exists());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn remove_if_unchanged_refuses_a_replaced_entry() {
    let d = unique_temp_dir("ops-remove-checked");
    let f = d.join("a");
    fs::write(&f, b"old").unwrap();
    let id = crate::source::identity(&f).unwrap();
    fs::rename(&f, d.join("a.old")).unwrap();
    fs::write(&f, b"new").unwrap();
    assert!(remove_if_unchanged(&f, &id).is_err());
    assert_eq!(fs::read(&f).unwrap(), b"new");
    let id = crate::source::identity(&f).unwrap();
    remove_if_unchanged(&f, &id).unwrap();
    assert!(!f.exists());
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_copy_move_deletes_the_source_only_if_it_is_what_was_copied() {
    let d = unique_temp_dir("ops-xdev");
    fs::create_dir_all(d.join("src/inner")).unwrap();
    fs::write(d.join("src/inner/f"), b"x").unwrap();
    let id = crate::source::identity(&d.join("src"));
    finish_cross_device(&d.join("src"), &d.join("dst"), id).unwrap();
    assert!(!d.join("src").exists());
    assert_eq!(fs::read(d.join("dst/inner/f")).unwrap(), b"x");

    // Captured before the copy, then the source is swapped for another
    // folder while the (long) copy runs: both copies must be kept.
    fs::create_dir(d.join("a")).unwrap();
    let id = crate::source::identity(&d.join("a"));
    fs::rename(d.join("a"), d.join("a.old")).unwrap();
    fs::create_dir(d.join("a")).unwrap();
    fs::write(d.join("a/new"), b"y").unwrap();
    assert!(finish_cross_device(&d.join("a"), &d.join("b"), id).is_err());
    assert_eq!(fs::read(d.join("a/new")).unwrap(), b"y", "source kept");
    assert!(d.join("b/new").exists(), "the copy is kept too");
    let _ = fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_copy_move_whose_delete_stops_part_way_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let d = unique_temp_dir("ops-xdev-partial");
    fs::create_dir_all(d.join("src/ro")).unwrap();
    fs::write(d.join("src/ro/f"), b"x").unwrap();
    fs::set_permissions(d.join("src/ro"), fs::Permissions::from_mode(0o555)).unwrap();
    let is_root = fs::File::create_new(d.join("src/ro/probe")).is_ok();
    let id = crate::source::identity(&d.join("src"));
    let r = finish_cross_device(&d.join("src"), &d.join("dst"), id);
    fs::set_permissions(d.join("src/ro"), fs::Permissions::from_mode(0o755)).unwrap();
    if !is_root {
        let err = r.unwrap_err().to_string();
        assert!(err.contains("part-way"), "{err}");
        assert!(
            !err.contains("changed"),
            "the original did not change: {err}"
        );
        assert_eq!(fs::read(d.join("dst/ro/f")).unwrap(), b"x", "the copy");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_copy_move_without_an_identity_keeps_the_source() {
    let d = unique_temp_dir("ops-xdev-noid");
    fs::write(d.join("c"), b"z").unwrap();
    assert!(finish_cross_device(&d.join("c"), &d.join("c2"), None).is_err());
    assert!(d.join("c").exists() && d.join("c2").exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn finishing_a_move_whose_source_vanished_keeps_the_only_copy() {
    let d = unique_temp_dir("ops-vanished");
    fs::write(d.join("src"), b"x").unwrap();
    fs::hard_link(d.join("src"), d.join("dest")).unwrap();
    // Unlinked by someone else between our link and our unlink.
    fs::remove_file(d.join("src")).unwrap();
    assert!(finish_move(&d.join("src"), &d.join("dest")).is_ok());
    assert_eq!(fs::read(d.join("dest")).unwrap(), b"x", "the only copy");
    let _ = fs::remove_dir_all(&d);
}
