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

#[test]
fn delete_asks_first_and_cancel_leaves_everything() {
    let mut p = Picker::with_entries(Mode::Open, "/x", vec![file("a.gb")]);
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

#[test]
fn an_unavailable_trash_needs_a_second_explicit_yes_to_delete() {
    let d = unique_temp_dir("ops-perm");
    let victim = d.join("v.sav");
    std::fs::write(&victim, b"x").unwrap();
    let mut p = Picker::with_entries(Mode::Open, &d, vec![file("v.sav")]);

    let no_trash = std::io::Error::new(std::io::ErrorKind::Unsupported, "no trash here");
    p.trashed(victim.clone(), Err(no_trash));
    let prompt = p.view(5).prompt.expect("asks again");
    assert!(prompt.danger);
    assert!(
        prompt.message.contains("no trash here"),
        "{}",
        prompt.message
    );
    assert!(prompt.message.contains("PERMANENTLY"));
    assert!(victim.exists(), "nothing deleted before the second yes");

    assert_eq!(p.on_key(Key::Enter), Outcome::None);
    assert!(!victim.exists());
    assert!(p.prompt.is_none());
    assert!(!p.error, "{}", p.status);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_trash_failure_other_than_unsupported_is_reported_not_escalated() {
    let mut p = Picker::with_entries(Mode::Open, "/x", vec![file("a")]);
    let denied = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
    p.trashed(PathBuf::from("/x/a"), Err(denied));
    assert!(p.prompt.is_none(), "no permanent-delete offer");
    assert!(p.error);
    assert!(p.view(5).status.contains("denied"));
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
