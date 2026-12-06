// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Prompt flow and the pure naming helpers. Disk effects run only against
//! temp dirs; nothing here ever reaches the user's real trash (the trash's
//! answer is injected through `Picker::trashed`).
use super::*;
use crate::source::tests::unique_temp_dir;

fn file(name: &str) -> Entry {
    Entry::new(name, false, Some(1), Some(1))
}

fn typed(p: &mut Picker, text: &str) {
    for c in text.chars() {
        assert_eq!(p.on_key(Key::Char(c)), Outcome::None);
    }
}

#[test]
fn unique_name_appends_copy_before_the_extension() {
    let taken = ["rom.gb", "rom (copy).gb", "saves"];
    let is_taken = |n: &str| taken.contains(&n);
    assert_eq!(unique_name("new.gb", is_taken), "new.gb");
    assert_eq!(unique_name("rom.gb", is_taken), "rom (copy 2).gb");
    assert_eq!(unique_name("saves", is_taken), "saves (copy)");
    assert_eq!(unique_name(".bashrc", |n| n == ".bashrc"), ".bashrc (copy)");
}

#[test]
fn validate_name_rejects_empty_dots_and_separators() {
    assert!(validate_name("ok name.gb").is_ok());
    for bad in ["", ".", "..", "a/b", "nul\0"] {
        assert!(validate_name(bad).is_err(), "{bad:?}");
    }
}

#[cfg(unix)]
#[test]
fn delete_asks_first_and_cancel_leaves_everything() {
    let (d, mut p) = picker_over("ops-ask", "a.gb", b"x", must_not_trash);
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    let v = p.view(5);
    let prompt = v.prompt.expect("delete opens a confirm");
    assert_eq!(prompt.message, "Move 'a.gb' to the trash?");
    assert_eq!(prompt.input, None);
    assert!(!prompt.danger);
    assert_eq!(
        p.on_key(Key::Down),
        Outcome::None,
        "a prompt eats other keys"
    );
    assert_eq!(p.on_key(Key::Cancel), Outcome::None);
    assert!(p.prompt.is_none());
    assert_eq!(p.on_key(Key::Cancel), Outcome::Cancelled, "then Esc closes");
    assert!(d.join("a.gb").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn delete_on_an_empty_listing_or_outside_the_list_does_nothing() {
    let mut p = Picker::with_entries(Mode::Open, "/x", vec![]);
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert!(p.prompt.is_none());

    let mut p = Picker::with_entries(Mode::Open, "/x", vec![file("a")]);
    p.set_panes(5, 0);
    p.set_focus(Focus::Places);
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert!(p.prompt.is_none(), "Delete in places never touches files");
}

/// A trash that takes nothing: the platform-without-a-trash case.
#[cfg(unix)]
fn no_trash(_: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "no trash here",
    ))
}

/// A stand-in trash that moves the entry to `<name>.trashed` beside it, so
/// a test can see exactly what was trashed without touching the real one.
#[cfg(unix)]
fn fake_trash(p: &Path) -> std::io::Result<()> {
    let mut to = p.as_os_str().to_owned();
    to.push(".trashed");
    std::fs::rename(p, to)
}

/// `<tmp>/<name>` holding `body`, and a picker over that dir with `trash`.
#[cfg(unix)]
fn picker_over(tag: &str, name: &str, body: &[u8], trash: TrashFn) -> (PathBuf, Picker) {
    let d = unique_temp_dir(tag);
    std::fs::write(d.join(name), body).unwrap();
    let mut p = Picker::new(Mode::Open, &d, &[]);
    p.trash = trash;
    p.select_name(name);
    (d, p)
}

/// Swap the file at `path` for a different one, keeping the old one alive
/// (as `.old`) so the new file cannot reuse its inode.
#[cfg(unix)]
fn replace(path: &Path, body: &[u8]) {
    std::fs::rename(path, path.with_extension("old")).unwrap();
    std::fs::write(path, body).unwrap();
}

#[test]
fn unit_tests_never_get_the_real_trash() {
    let p = Picker::with_entries(Mode::Open, "/x", vec![]);
    let err = (p.trash)(Path::new("/nonexistent")).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
}

#[cfg(unix)]
#[test]
fn a_permanent_delete_needs_the_typed_word_delete() {
    let (d, mut p) = picker_over("ops-perm", "v.sav", b"x", no_trash);
    let victim = d.join("v.sav");
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert_eq!(p.on_key(Key::Enter), Outcome::None, "yes to the trash");
    let prompt = p.view(5).prompt.expect("the trash refused: asks again");
    assert!(prompt.danger);
    assert_eq!(prompt.input.as_deref(), Some(""), "an answer field");
    assert!(
        prompt.message.contains("no trash here"),
        "{}",
        prompt.message
    );
    assert!(prompt.message.contains("PERMANENTLY"));

    assert_eq!(p.on_key(Key::Enter), Outcome::None, "a second Enter");
    assert!(victim.exists(), "a double Enter never deletes permanently");
    assert!(p.prompt.is_some() && p.error, "it says what to type");

    // Type-ahead habits ("yo...") land in the field, they don't answer.
    typed(&mut p, "yo");
    assert!(victim.exists());
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(victim.exists() && p.prompt.is_some());
    assert_eq!(p.on_key(Key::Cancel), Outcome::None);
    assert!(victim.exists() && p.prompt.is_none(), "Esc keeps it");

    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    typed(&mut p, "delete");
    assert!(victim.exists(), "the word alone is not Enter");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(!victim.exists());
    assert!(!p.error, "{}", p.status);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_trash_failure_other_than_unsupported_is_reported_not_escalated() {
    fn denied(_: &Path) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "denied",
        ))
    }
    let (d, mut p) = picker_over("ops-denied", "a", b"x", denied);
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(p.prompt.is_none(), "no permanent-delete offer");
    assert!(p.error);
    assert!(p.view(5).status.contains("denied"));
    let _ = std::fs::remove_dir_all(&d);
}

fn must_not_trash(p: &Path) -> std::io::Result<()> {
    panic!("the trash was asked to take {}", p.display());
}

#[test]
fn an_entry_that_cannot_be_identified_is_refused_up_front() {
    // Listed, but its metadata can't be read now (here: it is not on disk):
    // delete and cut say so at once instead of asking first.
    let d = unique_temp_dir("ops-no-id");
    let mut p =
        Picker::with_entries(Mode::Open, &d, vec![file("ghost")]).with_trash(must_not_trash);
    p.on_click(0);
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert!(
        p.prompt.is_none(),
        "no prompt for something that can't be checked"
    );
    assert!(p.error);
    let why = |what| unverifiable("ghost", what, crate::source::VERIFIES_IDENTITY);
    assert_eq!(p.status, why("delete"));
    assert_eq!(p.on_key(Key::Cut), Outcome::None);
    assert!(p.clipboard.is_none());
    assert!(p.error);
    assert_eq!(p.status, why("cut"));
    assert_eq!(p.on_key(Key::Copy), Outcome::None, "a copy needs no check");
    assert!(p.clipboard.is_some());
    let _ = std::fs::remove_dir_all(&d);
}

/// Off unix nothing has an identity: even a real file is refused delete and
/// cut up front, naming the platform; copy and paste still work.
#[cfg(not(unix))]
#[test]
fn without_identities_delete_and_cut_are_refused_but_copy_works() {
    let d = unique_temp_dir("ops-no-identity");
    std::fs::create_dir(d.join("sub")).unwrap();
    std::fs::write(d.join("a.gb"), b"rom").unwrap();
    let mut p = Picker::new(Mode::Open, &d, &[]).with_trash(must_not_trash);
    p.select_name("a.gb");
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert!(p.prompt.is_none());
    assert!(p.error && p.status.contains("not supported on this platform"));
    assert_eq!(p.on_key(Key::Cut), Outcome::None);
    assert!(p.clipboard.is_none());
    assert_eq!(p.on_key(Key::Copy), Outcome::None);
    p.go_to(d.join("sub"));
    assert_eq!(p.on_key(Key::Paste), Outcome::None);
    assert_eq!(std::fs::read(d.join("sub/a.gb")).unwrap(), b"rom");
    assert!(d.join("a.gb").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn without_identities_the_platform_is_named_as_the_reason() {
    let here = unverifiable("ghost", "delete", true);
    assert!(here.contains("cannot be checked"), "{here}");
    let off_unix = unverifiable("ghost", "delete", false);
    assert!(
        off_unix.contains("not supported on this platform"),
        "{off_unix}"
    );
}

#[cfg(unix)]
#[test]
fn a_rename_after_the_entry_was_replaced_renames_nothing() {
    let (d, mut p) = picker_over("ops-swap-rename", "a.gb", b"old", no_trash);
    assert_eq!(p.on_key(Key::Rename), Outcome::None);
    replace(&d.join("a.gb"), b"new");
    assert_eq!(p.on_key(Key::Char('x')), Outcome::None);
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert_eq!(
        std::fs::read(d.join("a.gb")).unwrap(),
        b"new",
        "not renamed"
    );
    assert!(!d.join("a.gbx").exists());
    assert!(p.error);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_trash_confirm_after_the_file_was_replaced_trashes_nothing() {
    let (d, mut p) = picker_over("ops-swap-trash", "a.sav", b"old", fake_trash);
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    replace(&d.join("a.sav"), b"new");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert_eq!(std::fs::read(d.join("a.sav")).unwrap(), b"new");
    assert!(
        !d.join("a.sav.trashed").exists(),
        "the trash was never asked"
    );
    assert!(p.error);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_permanent_delete_after_the_file_was_replaced_deletes_nothing() {
    let (d, mut p) = picker_over("ops-swap-delete", "a.sav", b"old", no_trash);
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(p.prompt.is_some());
    replace(&d.join("a.sav"), b"new");
    typed(&mut p, "delete");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert_eq!(std::fs::read(d.join("a.sav")).unwrap(), b"new");
    assert!(p.error);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn a_cut_entry_replaced_before_paste_is_not_moved() {
    let (d, mut p) = picker_over("ops-swap-cut", "a.gb", b"old", no_trash);
    std::fs::create_dir(d.join("sub")).unwrap();
    assert_eq!(p.on_key(Key::Cut), Outcome::None);
    replace(&d.join("a.gb"), b"new");
    p.go_to(d.join("sub"));
    assert_eq!(p.on_key(Key::Paste), Outcome::None);
    assert_eq!(std::fs::read(d.join("a.gb")).unwrap(), b"new", "left alone");
    assert!(!d.join("sub/a.gb").exists());
    assert!(p.error);
    assert!(!p.view(5).can_paste, "the stale clip is dropped");
    let _ = std::fs::remove_dir_all(&d);
}

/// Cut `a.gb` and paste into `sub/` as if `sub/` were on another
/// filesystem (`move_to`'s answer there: `CrossesDevices`).
#[cfg(unix)]
fn paste_across(tag: &str) -> (PathBuf, Picker) {
    let (d, mut p) = picker_over(tag, "a.gb", b"rom", no_trash);
    std::fs::create_dir(d.join("sub")).unwrap();
    assert_eq!(p.on_key(Key::Cut), Outcome::None);
    p.go_to(d.join("sub"));
    let clip = p.clipboard.clone().unwrap();
    let crossed = io::Error::from(io::ErrorKind::CrossesDevices);
    p.moved(clip, d.join("sub/a.gb"), Err(crossed));
    (d, p)
}

#[cfg(unix)]
#[test]
fn a_cut_paste_across_filesystems_asks_before_deleting_the_source() {
    let (d, mut p) = paste_across("ops-xdev-ask");
    let prompt = p.view(5).prompt.expect("asks first");
    assert!(
        prompt.message.contains("another filesystem"),
        "{}",
        prompt.message
    );
    assert_eq!(prompt.input, None);
    assert!(d.join("a.gb").exists() && !d.join("sub/a.gb").exists());
    assert_eq!(p.on_key(Key::Cancel), Outcome::None);
    assert!(d.join("a.gb").exists() && !d.join("sub/a.gb").exists());
    assert!(p.view(5).can_paste, "No keeps the clip");
    let _ = std::fs::remove_dir_all(&d);

    let (d, mut p) = paste_across("ops-xdev-yes");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(!p.error, "{}", p.status);
    assert_eq!(std::fs::read(d.join("sub/a.gb")).unwrap(), b"rom");
    assert!(!d.join("a.gb").exists());
    assert!(!p.view(5).can_paste, "a move empties the clipboard");
    assert_eq!(p.selected().map(|e| e.name.as_str()), Some("a.gb"));
    let _ = std::fs::remove_dir_all(&d);

    let (d, mut p) = paste_across("ops-xdev-swap");
    replace(&d.join("a.gb"), b"new");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(p.error);
    assert_eq!(std::fs::read(d.join("a.gb")).unwrap(), b"new", "left alone");
    assert!(!d.join("sub/a.gb").exists(), "nothing copied");
    let _ = std::fs::remove_dir_all(&d);
}

/// `<tmp>` holding a non-UTF-8 name and the real file its lossy spelling
/// names; the picker highlights the non-UTF-8 one.
#[cfg(unix)]
fn non_utf8_fixture(tag: &str) -> (PathBuf, PathBuf, PathBuf, Picker) {
    use std::os::unix::ffi::OsStrExt;
    let d = unique_temp_dir(tag);
    let raw = d.join(std::ffi::OsStr::from_bytes(b"bad\xffname"));
    let lossy = d.join("bad\u{FFFD}name");
    std::fs::write(&raw, b"raw").unwrap();
    std::fs::write(&lossy, b"lossy").unwrap();
    let mut p = Picker::new(Mode::Open, &d, &[]);
    p.trash = fake_trash;
    let i = p.visible().iter().position(|e| e.raw.is_some()).unwrap();
    p.on_click(i);
    (d, raw, lossy, p)
}

#[cfg(unix)]
#[test]
fn ops_on_a_non_utf8_name_act_on_that_file_not_its_lossy_twin() {
    let (d, raw, lossy, mut p) = non_utf8_fixture("ops-raw-rename");
    assert_eq!(p.on_key(Key::Rename), Outcome::None);
    for _ in 0..20 {
        assert_eq!(p.on_key(Key::Backspace), Outcome::None);
    }
    for c in "renamed".chars() {
        assert_eq!(p.on_key(Key::Char(c)), Outcome::None);
    }
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert_eq!(std::fs::read(d.join("renamed")).unwrap(), b"raw");
    assert_eq!(std::fs::read(&lossy).unwrap(), b"lossy");
    assert!(!raw.exists());
    let _ = std::fs::remove_dir_all(&d);

    let (d, raw, lossy, mut p) = non_utf8_fixture("ops-raw-trash");
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(!raw.exists(), "the raw file was trashed");
    assert_eq!(std::fs::read(&lossy).unwrap(), b"lossy");
    let _ = std::fs::remove_dir_all(&d);

    let (d, raw, _, mut p) = non_utf8_fixture("ops-raw-pick");
    let i = p.sel;
    assert_eq!(p.on_activate(i), Outcome::Picked(raw.clone()));
    std::fs::create_dir(d.join("sub")).unwrap();
    assert_eq!(p.on_key(Key::Copy), Outcome::None);
    p.go_to(d.join("sub"));
    assert_eq!(p.on_key(Key::Paste), Outcome::None);
    let copied = d.join("sub").join(raw.file_name().unwrap());
    assert_eq!(
        std::fs::read(copied).unwrap(),
        b"raw",
        "keeps its real name"
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn save_with_a_folders_name_opens_the_folder() {
    let d = unique_temp_dir("ops-save-dir");
    std::fs::create_dir(d.join("saves")).unwrap();
    let mut p = Picker::new(Mode::Save, &d, &[]);
    std::fs::create_dir(d.join("late")).unwrap();
    for (name, dir) in [("saves", d.join("saves")), ("../late", d.join("late"))] {
        typed(&mut p, name);
        assert_eq!(p.on_key(Key::Enter), Outcome::None, "{name}");
        assert!(!p.overwrite_pending, "{name}: not an overwrite question");
        assert_eq!(p.cwd(), dir, "{name}: opened");
        assert!(p.save_name.is_empty(), "{name}: a fresh name");
    }
    typed(&mut p, "slot.sav");
    assert_eq!(
        p.on_key(Key::Enter),
        Outcome::Picked(d.join("late/slot.sav"))
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn save_asks_before_replacing_a_file_created_after_the_listing() {
    let d = unique_temp_dir("ops-late-save");
    let mut p = Picker::new(Mode::Save, &d, &[]);
    std::fs::write(d.join("late.sav"), b"x").unwrap();
    for c in "late.sav".chars() {
        assert_eq!(p.on_key(Key::Char(c)), Outcome::None);
    }
    assert_eq!(p.on_key(Key::Enter), Outcome::None, "asks first");
    assert!(p.overwrite_pending);
    assert_eq!(p.on_key(Key::Enter), Outcome::Picked(d.join("late.sav")));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn new_folder_and_rename_prompt_for_a_name_then_act_on_disk() {
    let d = unique_temp_dir("ops-name");
    std::fs::write(d.join("old.gb"), b"x").unwrap();
    let mut p = Picker::new(Mode::Open, &d, &[]);

    assert_eq!(p.on_key(Key::NewFolder), Outcome::None);
    assert_eq!(p.view(5).prompt.unwrap().input, Some(String::new()));
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(p.prompt.is_some(), "an empty name keeps the prompt open");
    assert!(p.error);
    typed(&mut p, "saves");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(d.join("saves").is_dir());
    assert_eq!(p.selected().map(|e| e.name.as_str()), Some("saves"));

    p.select_name("old.gb");
    assert_eq!(p.on_key(Key::Rename), Outcome::None);
    assert_eq!(p.view(5).prompt.unwrap().input.as_deref(), Some("old.gb"));
    for _ in 0.."old.gb".len() {
        assert_eq!(p.on_key(Key::Backspace), Outcome::None);
    }
    typed(&mut p, "saves");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(p.error, "renaming onto an existing name fails");
    assert!(d.join("old.gb").exists());

    p.select_name("old.gb");
    assert_eq!(p.on_key(Key::Rename), Outcome::None);
    typed(&mut p, ".bak");
    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(d.join("old.gb.bak").exists());
    assert!(!d.join("old.gb").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn copy_paste_makes_a_copy_and_cut_paste_moves() {
    let d = unique_temp_dir("ops-paste");
    std::fs::create_dir(d.join("sub")).unwrap();
    std::fs::write(d.join("a.gb"), b"rom").unwrap();
    let mut p = Picker::new(Mode::Open, &d, &[]);

    p.select_name("a.gb");
    assert_eq!(p.on_key(Key::Copy), Outcome::None);
    assert!(p.view(5).can_paste);
    assert_eq!(p.on_key(Key::Paste), Outcome::None);
    assert_eq!(std::fs::read(d.join("a (copy).gb")).unwrap(), b"rom");

    p.select_name("a.gb");
    assert_eq!(p.on_key(Key::Cut), Outcome::None);
    assert_eq!(p.on_key(Key::Paste), Outcome::None);
    assert!(p.status.contains("already here"), "{}", p.status);
    assert!(d.join("a.gb").exists());

    p.go_to(d.join("sub"));
    assert_eq!(p.on_key(Key::Paste), Outcome::None);
    assert!(d.join("sub/a.gb").exists());
    assert!(!d.join("a.gb").exists());
    assert!(!p.view(5).can_paste, "a move empties the clipboard");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_prompt_closes_when_the_directory_changes() {
    let d = unique_temp_dir("ops-close");
    std::fs::create_dir(d.join("sub")).unwrap();
    let mut p = Picker::new(Mode::Open, &d, &[]);
    p.select_name("sub");
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    p.go_to(d.join("sub"));
    assert!(p.prompt.is_none());
    let _ = std::fs::remove_dir_all(&d);
}
