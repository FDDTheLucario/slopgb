// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The freedesktop trash against a temp trash dir (never the user's real one).
use super::*;
use crate::source::tests::unique_temp_dir;
use std::fs;
use std::os::unix::ffi::OsStrExt;

const DATE: &str = "2026-12-06T10:20:30";

#[test]
fn trash_moves_the_file_and_writes_its_trashinfo() {
    let d = unique_temp_dir("trash-file");
    let trash = d.join("Trash");
    let victim = d.join("my rom.gb");
    fs::write(&victim, b"rom").unwrap();

    let dest = trash_into(&victim, &trash, DATE).unwrap();
    assert_eq!(dest, trash.join("files/my rom.gb"));
    assert!(!victim.exists());
    assert_eq!(fs::read(&dest).unwrap(), b"rom");
    let info = fs::read_to_string(trash.join("info/my rom.gb.trashinfo")).unwrap();
    let expect_path = percent_encode(victim.as_os_str().as_bytes());
    assert_eq!(
        info,
        format!("[Trash Info]\nPath={expect_path}\nDeletionDate={DATE}\n")
    );
    assert!(expect_path.ends_with("/my%20rom.gb"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn trash_picks_a_free_name_on_a_clash_and_takes_dirs() {
    let d = unique_temp_dir("trash-clash");
    let trash = d.join("Trash");
    for _ in 0..2 {
        fs::create_dir(d.join("saves")).unwrap();
        fs::write(d.join("saves/a.sav"), b"x").unwrap();
        trash_into(&d.join("saves"), &trash, DATE).unwrap();
    }
    assert!(trash.join("files/saves/a.sav").exists());
    assert!(trash.join("files/saves.2/a.sav").exists());
    assert!(trash.join("info/saves.2.trashinfo").exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_failed_trash_leaves_no_stray_trashinfo() {
    let d = unique_temp_dir("trash-missing");
    let trash = d.join("Trash");
    assert!(trash_into(&d.join("missing"), &trash, DATE).is_err());
    assert_eq!(fs::read_dir(trash.join("info")).unwrap().count(), 0);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn an_orphan_in_the_trash_slot_is_kept_and_the_next_slot_used() {
    let d = unique_temp_dir("trash-orphan");
    let trash = d.join("Trash");
    fs::create_dir_all(trash.join("files")).unwrap();
    fs::write(trash.join("files/a.gb"), b"orphan").unwrap();
    fs::write(d.join("a.gb"), b"new").unwrap();
    let dest = trash_into(&d.join("a.gb"), &trash, DATE).unwrap();
    assert_eq!(dest, trash.join("files/a.gb.2"));
    assert_eq!(fs::read(trash.join("files/a.gb")).unwrap(), b"orphan");
    assert!(
        !trash.join("info/a.gb.trashinfo").exists(),
        "slot 1 released"
    );
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_file_appearing_in_the_trash_slot_mid_move_is_never_replaced() {
    use std::sync::{Arc, Barrier};
    use std::thread;
    let d = unique_temp_dir("trash-race");
    let trash = d.join("Trash");
    let slot = trash.join("files/v");
    for _ in 0..400 {
        let _ = fs::remove_dir_all(&trash);
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::write(d.join("v"), b"trashed").unwrap();
        let go = Arc::new(Barrier::new(2));
        let (go2, slot2) = (go.clone(), slot.clone());
        let writer = thread::spawn(move || {
            go2.wait();
            (0..200).any(|_| {
                use std::io::Write;
                fs::File::create_new(&slot2).is_ok_and(|mut f| f.write_all(b"victim").is_ok())
            })
        });
        go.wait();
        trash_into(&d.join("v"), &trash, DATE).unwrap();
        if writer.join().unwrap() {
            assert_eq!(fs::read(&slot).unwrap(), b"victim", "replaced");
        }
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn an_unusable_trash_dir_is_unsupported_and_leaves_the_file() {
    let d = unique_temp_dir("trash-blocked");
    fs::write(d.join("not-a-dir"), b"x").unwrap();
    let victim = d.join("keep.gb");
    fs::write(&victim, b"rom").unwrap();
    let err = trash_into(&victim, &d.join("not-a-dir/Trash"), DATE).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Unsupported, "{err}");
    assert!(victim.exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn percent_encode_keeps_unreserved_and_slashes() {
    assert_eq!(percent_encode(b"/a-b_c.d~e/F9"), "/a-b_c.d~e/F9");
    assert_eq!(percent_encode(b"/x y%z"), "/x%20y%25z");
    assert_eq!(percent_encode("/é".as_bytes()), "/%C3%A9");
}

#[test]
fn deletion_date_is_iso_utc_seconds() {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    assert_eq!(deletion_date(t), "2023-11-14T22:13:20");
}
