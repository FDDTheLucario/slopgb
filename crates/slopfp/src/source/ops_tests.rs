// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! File operations against real temp dirs: each succeeds on a fresh name and
//! refuses (leaving both sides untouched) when the destination exists.
use super::*;
use crate::source::tests::unique_temp_dir;
use std::fs;

#[test]
fn rename_moves_and_refuses_to_overwrite() {
    let d = unique_temp_dir("ops-rename");
    fs::write(d.join("a.gb"), b"a").unwrap();
    fs::write(d.join("b.gb"), b"b").unwrap();

    let err = rename(&d, "a.gb", "b.gb").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(d.join("b.gb")).unwrap(), b"b", "b.gb untouched");
    assert!(d.join("a.gb").exists());

    assert_eq!(rename(&d, "a.gb", "c.gb").unwrap(), d.join("c.gb"));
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
