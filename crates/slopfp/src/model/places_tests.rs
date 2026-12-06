// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The places panel: sections, header skipping, bookmarks (pure, no disk).
use super::*;

fn picker() -> Picker {
    Picker::with_entries(Mode::Open, "/home/me/roms", vec![])
        .with_places(vec![
            Place::at("/home/me", Section::Places),
            Place::at("/", Section::Devices),
            Place::at("/media/usb", Section::Devices),
        ])
        .with_recent(vec![PathBuf::from("/home/me/roms")])
        .with_bookmarks(vec![PathBuf::from("/srv/games")])
}

fn rows(v: &View) -> Vec<(bool, &str)> {
    v.places
        .rows
        .iter()
        .map(|r| (r.header, r.label.as_str()))
        .collect()
}

#[test]
fn places_group_into_sections_under_headers() {
    let mut p = picker();
    p.set_panes(20, 0);
    let v = p.view(5);
    assert_eq!(
        rows(&v),
        [
            (true, "Places"),
            (false, "me"),
            (true, "Devices"),
            (false, "/"),
            (false, "usb"),
            (true, "Recent"),
            (false, "roms"),
            (true, "Bookmarks"),
            (false, "games"),
        ]
    );
    assert_eq!(v.places.highlight, Some(6), "cwd's place is marked");
}

#[test]
fn no_room_means_no_places_and_no_focus() {
    let mut p = picker();
    p.set_panes(0, 0);
    assert!(p.view(5).places.rows.is_empty());
    p.set_focus(Focus::Places);
    assert_eq!(p.focus, Focus::Browse);
}

#[test]
fn arrows_skip_headers_and_page_through_places() {
    let mut p = picker();
    p.set_panes(20, 0);
    p.set_focus(Focus::Places);
    p.places_scroll.sel = 0;
    assert_eq!(p.on_key(Key::Down), Outcome::None);
    let v = p.view(5);
    assert_eq!(
        v.places.highlight,
        Some(3),
        "from 'me' over the Devices header to '/'"
    );
    assert_eq!(p.on_key(Key::End), Outcome::None);
    assert_eq!(p.places_scroll.sel, 4);
    assert_eq!(p.on_key(Key::Home), Outcome::None);
    assert_eq!(p.places_scroll.sel, 0);
}

#[test]
fn a_click_on_a_header_does_nothing() {
    let mut p = picker();
    p.set_panes(20, 0);
    p.on_place_click(2); // "Devices"
    assert_eq!(p.cwd(), Path::new("/home/me/roms"));
    assert_eq!(p.focus, Focus::Browse);
}

#[test]
fn bookmark_toggles_cwd_and_reports_the_new_list() {
    let mut p = picker();
    assert_eq!(
        p.on_key(Key::Bookmark),
        Outcome::Bookmarks(vec![
            PathBuf::from("/srv/games"),
            PathBuf::from("/home/me/roms")
        ])
    );
    assert!(p.view(5).bookmarked);
    assert_eq!(
        p.on_key(Key::Bookmark),
        Outcome::Bookmarks(vec![PathBuf::from("/srv/games")])
    );
    assert!(!p.view(5).bookmarked);
}

#[test]
fn delete_in_places_removes_only_a_bookmark() {
    let mut p = picker();
    p.set_panes(20, 0);
    p.set_focus(Focus::Places);
    p.places_scroll.sel = 1; // "/" — a device, not removable
    assert_eq!(p.on_key(Key::Delete), Outcome::None);
    p.places_scroll.sel = 4; // the bookmark
    assert_eq!(p.on_key(Key::Delete), Outcome::Bookmarks(vec![]));
    assert!(p.bookmarks().is_empty());
    assert_eq!(p.places_scroll.sel, 3, "selection stays on the panel");
}

#[test]
fn place_layout_puts_one_header_per_section() {
    let places = picker().all_places();
    assert_eq!(
        place_layout(&places),
        [
            None,
            Some(0),
            None,
            Some(1),
            Some(2),
            None,
            Some(3),
            None,
            Some(4)
        ]
    );
    assert!(place_layout(&[]).is_empty());
}
