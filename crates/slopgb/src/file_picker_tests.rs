// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::chrome::{crumbs_from, status_line};
use super::layout::{columns, fit, fit_tail, layout};
use super::*;
use slopfp::Entry;
use winit::keyboard::ModifiersState;

const W: i32 = 900;
const H: i32 = 600;

fn file(name: &str) -> Entry {
    Entry::new(name, false, Some(1), Some(1))
}

/// A picker over a pure in-memory listing rooted at `/x` (no disk), with the
/// tree switched off so rendering never reads the real filesystem.
fn picker_with(mode: Mode, entries: Vec<Entry>) -> FilePicker {
    let mut fp = FilePicker::new(
        PathPurpose::LoadRom,
        Picker::with_entries(mode, "/x", entries).with_trash(no_trash),
    );
    assert_eq!(fp.feed_key(Key::ToggleTree), Outcome::None);
    fp
}

fn render(fp: &mut FilePicker, w: i32, h: i32, theme: &Theme) -> Vec<u32> {
    let mut buf = vec![0u32; (w.max(0) * h.max(0)) as usize];
    let mut c = Canvas::new(&mut buf, w.max(0) as usize, h.max(0) as usize);
    fp.render(&mut c, w, h, theme);
    buf
}

fn rect_of(fp: &FilePicker, want: &Hit) -> Rect {
    fp.hits
        .iter()
        .find(|(_, h)| h == want)
        .map(|(r, _)| *r)
        .unwrap_or_else(|| panic!("{want:?} not drawn"))
}

fn click(fp: &mut FilePicker, want: &Hit, double: bool) -> Outcome {
    let r = rect_of(fp, want);
    fp.on_click(r.x + r.w / 2, r.y + r.h / 2, double)
}

// ---- winit_key_to_picker mapping table ------------------------------------

#[test]
fn winit_key_to_picker_maps_named_keys() {
    let none = ModifiersState::empty();
    for (code, key) in [
        (KeyCode::ArrowUp, Key::Up),
        (KeyCode::ArrowDown, Key::Down),
        (KeyCode::ArrowLeft, Key::Left),
        (KeyCode::ArrowRight, Key::Right),
        (KeyCode::PageUp, Key::PageUp),
        (KeyCode::PageDown, Key::PageDown),
        (KeyCode::Home, Key::Home),
        (KeyCode::End, Key::End),
        (KeyCode::Enter, Key::Enter),
        (KeyCode::NumpadEnter, Key::Enter),
        (KeyCode::Backspace, Key::Backspace),
        (KeyCode::Escape, Key::Cancel),
        (KeyCode::Tab, Key::Tab),
        (KeyCode::F2, Key::Rename),
        (KeyCode::F5, Key::Refresh),
        (KeyCode::Delete, Key::Delete),
    ] {
        assert_eq!(winit_key_to_picker(code, None, none), Some(key), "{code:?}");
    }
}

#[test]
fn alt_arrows_walk_history_and_shift_tab_goes_back() {
    let alt = ModifiersState::ALT;
    assert_eq!(
        winit_key_to_picker(KeyCode::ArrowLeft, None, alt),
        Some(Key::HistoryBack)
    );
    assert_eq!(
        winit_key_to_picker(KeyCode::ArrowRight, None, alt),
        Some(Key::HistoryForward)
    );
    assert_eq!(
        winit_key_to_picker(KeyCode::ArrowUp, None, alt),
        Some(Key::Parent)
    );
    assert_eq!(
        winit_key_to_picker(KeyCode::Tab, None, ModifiersState::SHIFT),
        Some(Key::BackTab)
    );
}

#[test]
fn winit_key_to_picker_printable_char_from_text() {
    let none = ModifiersState::empty();
    assert_eq!(
        winit_key_to_picker(KeyCode::KeyA, Some("a"), none),
        Some(Key::Char('a'))
    );
    // A control character in `text` never maps (mirrors `dialog_key_from`).
    assert_eq!(
        winit_key_to_picker(KeyCode::KeyA, Some("\u{7}"), none),
        None
    );
    // No named key and no text -> nothing to send.
    assert_eq!(winit_key_to_picker(KeyCode::KeyA, None, none), None);
}

#[test]
fn ctrl_hotkeys_map_and_fall_back_to_plain_chars_without_ctrl() {
    let ctrl = ModifiersState::CONTROL;
    for (code, ch, key) in [
        (KeyCode::KeyH, "h", Key::ToggleHidden),
        (KeyCode::KeyL, "l", Key::FocusPath),
        (KeyCode::KeyK, "k", Key::CycleSort),
        (KeyCode::KeyR, "r", Key::ToggleSortDir),
        (KeyCode::KeyA, "a", Key::ToggleAllFiles),
        (KeyCode::KeyC, "c", Key::Copy),
        (KeyCode::KeyX, "x", Key::Cut),
        (KeyCode::KeyV, "v", Key::Paste),
        (KeyCode::KeyD, "d", Key::Bookmark),
        (KeyCode::KeyT, "t", Key::ToggleTree),
    ] {
        assert_eq!(winit_key_to_picker(code, Some(ch), ctrl), Some(key));
        let plain = ch.chars().next().map(Key::Char);
        assert_eq!(
            winit_key_to_picker(code, Some(ch), ModifiersState::empty()),
            plain
        );
    }
    let ctrl_shift = ModifiersState::CONTROL | ModifiersState::SHIFT;
    assert_eq!(
        winit_key_to_picker(KeyCode::KeyN, Some("N"), ctrl_shift),
        Some(Key::NewFolder)
    );
    assert_eq!(
        winit_key_to_picker(KeyCode::KeyN, Some("n"), ctrl),
        Some(Key::Char('n')),
        "Ctrl+N alone is not new-folder"
    );
}

#[test]
fn purposes_filter_by_their_file_types() {
    assert!(filters(PathPurpose::LoadRom).contains(&"gbc"));
    assert_eq!(filters(PathPurpose::SymbolFile), ["sym"]);
    assert!(filters(PathPurpose::SaveState).is_empty());
    assert!(
        filters(PathPurpose::LoadState).is_empty(),
        "no fixed extension"
    );
    assert!(filters(PathPurpose::PluginsDir).is_empty());
}

// ---- layout -----------------------------------------------------------------

#[test]
fn side_panes_drop_out_tree_first_as_the_window_narrows() {
    let wide = layout(W, H, true);
    assert!(wide.places.is_some() && wide.tree.is_some());
    let a = wide.places.unwrap();
    let b = wide.tree.unwrap();
    assert!(
        a.right() <= b.x && b.right() <= wide.list.x,
        "places | tree | list"
    );
    assert_eq!(wide.list.right(), wide.panel.right() - layout::PAD);

    assert!(layout(W, H, false).tree.is_none(), "tree toggled off");
    let mid = layout(560, H, true);
    assert!(mid.places.is_some() && mid.tree.is_none());
    let narrow = layout(320, H, true);
    assert!(narrow.places.is_none() && narrow.tree.is_none());
    assert!(narrow.list.w > 0);
}

#[test]
fn the_panel_grows_with_the_window_up_to_a_cap() {
    let small = layout(480, 432, true).panel;
    let big = layout(1280, 1152, true).panel;
    assert!(big.w > small.w && big.h > small.h);
    let huge = layout(4000, 3000, true).panel;
    assert!(huge.w < 4000 && huge.h < 3000, "capped on a huge window");
    let zero = layout(0, 0, true);
    assert_eq!((zero.panel.w, zero.panel.h), (0, 0));
}

#[test]
fn list_columns_drop_date_then_size_when_narrow() {
    let (n, s, d) = columns(600);
    assert!(n > 0 && s > 0 && d > 0);
    let (_, s, d) = columns(230);
    assert!(s > 0 && d == 0);
    assert_eq!(columns(100), (100, 0, 0));
}

#[test]
fn tree_indent_is_relative_to_the_shallowest_row_in_view_and_capped() {
    use super::panes::indent;
    assert_eq!(indent(9, 9, 170), 0);
    assert_eq!(indent(11, 9, 170), 4 * 7);
    assert_eq!(indent(40, 0, 150), 100, "capped at two thirds");
}

#[test]
fn fit_cuts_with_a_tilde_at_the_end_or_the_front() {
    assert_eq!(fit("short", 100), "short");
    assert_eq!(fit("abcdefghij", 7 * 5), "abcd~");
    assert_eq!(fit_tail("/very/long/path", 7 * 5), "~path");
}

#[test]
fn breadcrumbs_keep_the_current_folder_and_drop_from_the_root() {
    let crumbs: Vec<slopfp::Crumb> = ["/", "home", "me", "roms"]
        .iter()
        .map(|l| slopfp::Crumb {
            label: l.to_string(),
            path: PathBuf::from(l),
        })
        .collect();
    assert_eq!(crumbs_from(&crumbs, 1000), 0, "all fit");
    assert_eq!(crumbs_from(&crumbs, 1), 3, "only the current one");
    let mid = crumbs_from(&crumbs, 7 * 16);
    assert!(mid > 0 && mid < 3, "{mid}");
}

// ---- render + click ---------------------------------------------------------

#[test]
fn double_click_on_a_row_picks_it_single_click_then_open_too() {
    let entries = vec![file("a.txt"), file("b.txt"), file("c.txt")];
    let mut fp = picker_with(Mode::Open, entries);
    render(&mut fp, W, H, &Theme::LIGHT);
    assert_eq!(
        click(&mut fp, &Hit::Row(2), true),
        Outcome::Picked(PathBuf::from("/x/c.txt"))
    );
    render(&mut fp, W, H, &Theme::LIGHT);
    assert_eq!(click(&mut fp, &Hit::Row(1), false), Outcome::None);
    render(&mut fp, W, H, &Theme::LIGHT);
    assert_eq!(
        click(&mut fp, &Hit::Accept, false),
        Outcome::Picked(PathBuf::from("/x/b.txt"))
    );
}

#[test]
fn a_click_below_the_last_row_or_outside_the_panel_does_nothing() {
    let mut fp = picker_with(Mode::Open, vec![file("a.txt")]);
    render(&mut fp, W, H, &Theme::LIGHT);
    let row = rect_of(&fp, &Hit::Row(0));
    assert_eq!(
        fp.on_click(row.x + 5, row.bottom() + 30, true),
        Outcome::None
    );
    assert_eq!(fp.on_click(1, 1, true), Outcome::None);
}

#[test]
fn header_click_sorts_and_cancel_closes() {
    let mut fp = picker_with(Mode::Open, vec![file("a"), file("b")]);
    render(&mut fp, W, H, &Theme::LIGHT);
    assert_eq!(
        click(&mut fp, &Hit::Sort(SortKey::Size), false),
        Outcome::None
    );
    render(&mut fp, W, H, &Theme::LIGHT);
    let size_header = rect_of(&fp, &Hit::Sort(SortKey::Size));
    assert!(size_header.w > 0);
    assert_eq!(click(&mut fp, &Hit::Close, false), Outcome::Cancelled);
}

/// Trash stand-ins: these tests must never reach the real trash.
#[cfg(unix)]
fn pretend_trash(_: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

fn no_trash(_: &std::path::Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "no trash",
    ))
}

/// A picker over a fresh temp dir holding real `a.gb` + `b.gb` (a delete
/// only proceeds for an entry whose identity can be read: unix), with
/// `trash`.
#[cfg(unix)]
fn picker_trashing_with(
    trash: fn(&std::path::Path) -> std::io::Result<()>,
) -> (PathBuf, FilePicker) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("slopgb-fp-test-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a.gb", "b.gb"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    let picker = Picker::new(Mode::Open, &dir, &[]).with_trash(trash);
    let mut fp = FilePicker::new(PathPurpose::LoadRom, picker);
    assert_eq!(fp.feed_key(Key::ToggleTree), Outcome::None);
    (dir, fp)
}

#[cfg(unix)]
#[test]
fn a_click_after_a_key_changed_the_screen_waits_for_the_redraw() {
    let (dir, mut fp) = picker_trashing_with(pretend_trash);
    render(&mut fp, W, H, &Theme::LIGHT);
    let open = rect_of(&fp, &Hit::Accept);
    assert_eq!(fp.feed_key(Key::Delete), Outcome::None);
    assert_eq!(fp.on_click(open.x + 2, open.y + 2, false), Outcome::None);
    assert!(
        fp.picker.prompt_open(),
        "the stale Open button must not answer the new prompt"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn key_repeat_never_answers_a_prompt() {
    let (dir, mut fp) = picker_trashing_with(no_trash);
    assert_eq!(fp.feed_key_event(Key::Down, true), Outcome::None);
    render(&mut fp, W, H, &Theme::LIGHT);
    assert!(fp.hits.iter().any(|(_, h)| *h == Hit::Row(1)));
    assert_eq!(fp.feed_key(Key::Delete), Outcome::None);
    assert_eq!(fp.feed_key_event(Key::Enter, true), Outcome::None);
    let prompt = fp.picker.view(5).prompt.expect("still open");
    assert!(!prompt.danger, "still the first (trash) prompt, unanswered");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn the_permanent_delete_button_needs_the_word_and_sits_away_from_yes() {
    let (dir, mut fp) = picker_trashing_with(no_trash);
    assert_eq!(fp.feed_key(Key::Delete), Outcome::None);
    render(&mut fp, W, H, &Theme::DARK);
    let yes = rect_of(&fp, &Hit::Prompt(Key::Enter));
    assert_eq!(
        click(&mut fp, &Hit::Prompt(Key::Enter), false),
        Outcome::None
    );
    render(&mut fp, W, H, &Theme::DARK);
    let delete = rect_of(&fp, &Hit::Prompt(Key::Enter));
    let overlap = delete.intersect(&yes);
    assert!(
        overlap.w == 0 || overlap.h == 0,
        "a double-click on Yes must not land on the permanent delete"
    );
    assert_eq!(
        click(&mut fp, &Hit::Prompt(Key::Enter), false),
        Outcome::None
    );
    assert!(fp.picker.prompt_open(), "the button needs the typed word");
    assert!(dir.join("a.gb").exists());
    for c in "delete".chars() {
        assert_eq!(fp.feed_key(Key::Char(c)), Outcome::None);
    }
    render(&mut fp, W, H, &Theme::DARK);
    assert_eq!(
        click(&mut fp, &Hit::Prompt(Key::Enter), false),
        Outcome::None
    );
    assert!(!fp.picker.prompt_open());
    assert!(!dir.join("a.gb").exists(), "deleted with the word");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_second_click_before_the_redraw_hits_nothing() {
    let (dir, mut fp) = picker_trashing_with(no_trash);
    assert_eq!(fp.feed_key(Key::Delete), Outcome::None);
    render(&mut fp, W, H, &Theme::LIGHT);
    let yes = rect_of(&fp, &Hit::Prompt(Key::Enter));
    assert_eq!(
        click(&mut fp, &Hit::Prompt(Key::Cancel), false),
        Outcome::None
    );
    // The prompt is gone but not yet redrawn: its Yes must not become an
    // Enter that opens / picks the highlighted file.
    assert_eq!(fp.on_click(yes.x + 2, yes.y + 2, false), Outcome::None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_name_prompt_shows_why_its_answer_was_refused() {
    let mut fp = picker_with(Mode::Open, vec![]);
    assert_eq!(fp.feed_key(Key::NewFolder), Outcome::None);
    assert_eq!(status_line(&fp.picker.view(5)), ("New folder name:", false));
    assert_eq!(fp.feed_key(Key::Enter), Outcome::None);
    let v = fp.picker.view(5);
    assert!(v.prompt.is_some(), "still open");
    assert_eq!(status_line(&v), ("enter a name", true));
    for c in "a/b".chars() {
        assert_eq!(fp.feed_key(Key::Char(c)), Outcome::None);
    }
    assert_eq!(
        status_line(&fp.picker.view(5)),
        ("New folder name:", false),
        "the next key brings the question back"
    );
    assert_eq!(fp.feed_key(Key::Enter), Outcome::None);
    assert_eq!(
        status_line(&fp.picker.view(5)),
        ("a name cannot contain a path separator", true)
    );
}

/// No two prompt buttons may overlap (the first hit wins a click).
#[cfg(unix)]
fn prompt_hits_disjoint(fp: &FilePicker) -> bool {
    let rects: Vec<Rect> = fp.hits.iter().map(|(r, _)| *r).collect();
    rects.iter().enumerate().all(|(i, a)| {
        rects[i + 1..].iter().all(|b| {
            let o = a.intersect(b);
            o.w == 0 || o.h == 0
        })
    })
}

#[cfg(unix)]
#[test]
fn a_narrow_permanent_delete_prompt_drops_the_delete_button_not_cancel() {
    for (w, both) in [(W, true), (200, false)] {
        let (dir, mut fp) = picker_trashing_with(no_trash);
        assert_eq!(fp.feed_key(Key::Delete), Outcome::None);
        assert_eq!(fp.feed_key(Key::Enter), Outcome::None);
        render(&mut fp, w, H, &Theme::CLASSIC);
        assert!(prompt_hits_disjoint(&fp), "width {w}");
        rect_of(&fp, &Hit::Prompt(Key::Cancel));
        let delete = fp.hits.iter().any(|(_, h)| *h == Hit::Prompt(Key::Enter));
        assert_eq!(
            delete, both,
            "width {w}: the word + Enter still confirms from the keyboard"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(unix)]
#[test]
fn an_open_prompt_leaves_only_its_buttons_clickable() {
    let (dir, mut fp) = picker_trashing_with(no_trash);
    assert_eq!(fp.feed_key(Key::Delete), Outcome::None);
    render(&mut fp, W, H, &Theme::DARK);
    assert!(fp.hits.iter().all(|(_, h)| matches!(h, Hit::Prompt(_))));
    assert_eq!(fp.hits.len(), 2, "Yes + No");
    assert_eq!(
        click(&mut fp, &Hit::Prompt(Key::Cancel), false),
        Outcome::None
    );
    render(&mut fp, W, H, &Theme::DARK);
    assert!(
        fp.hits.iter().any(|(_, h)| *h == Hit::Row(0)),
        "prompt closed"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn toolbar_buttons_act_on_the_listing_whatever_has_focus() {
    let mut fp = picker_with(Mode::Save, vec![file("a.gb")]);
    fp.picker.set_focus(Focus::SaveName);
    render(&mut fp, W, H, &Theme::CLASSIC);
    assert_eq!(click(&mut fp, &Hit::Tool(Key::Copy), false), Outcome::None);
    render(&mut fp, W, H, &Theme::CLASSIC);
    assert!(
        fp.hits.iter().any(|(_, h)| *h == Hit::Tool(Key::Paste)),
        "Paste becomes clickable once something is copied"
    );
    assert_eq!(
        click(&mut fp, &Hit::Tool(Key::Bookmark), false),
        Outcome::Bookmarks(vec![PathBuf::from("/x")])
    );
}

#[test]
fn directory_mode_accept_picks_the_current_folder() {
    let mut fp = picker_with(Mode::Directory, vec![Entry::new("sub", true, None, None)]);
    render(&mut fp, W, H, &Theme::LIGHT);
    assert_eq!(
        click(&mut fp, &Hit::Accept, false),
        Outcome::Picked(PathBuf::from("/x"))
    );
}

#[test]
fn breadcrumb_and_place_clicks_are_drawn_for_each_target() {
    let picker = Picker::with_entries(Mode::Open, "/x/y", vec![])
        .with_places(vec![slopfp::Place::at("/x", slopfp::Section::Places)]);
    let mut fp = FilePicker::new(PathPurpose::LoadRom, picker);
    assert_eq!(fp.feed_key(Key::ToggleTree), Outcome::None);
    render(&mut fp, W, H, &Theme::LIGHT);
    rect_of(&fp, &Hit::Crumb(PathBuf::from("/")));
    rect_of(&fp, &Hit::Crumb(PathBuf::from("/x")));
    assert!(
        !fp.hits
            .iter()
            .any(|(_, h)| *h == Hit::Crumb(PathBuf::from("/x/y"))),
        "the current folder is not a link"
    );
    rect_of(&fp, &Hit::Place(1));
    assert!(
        !fp.hits.iter().any(|(_, h)| *h == Hit::Place(0)),
        "header row"
    );
}

#[test]
fn every_theme_and_size_renders_and_only_recolours() {
    let entries = vec![file("a.gb"), Entry::new("dir", true, None, None)];
    let mut geoms = Vec::new();
    for theme in [Theme::LIGHT, Theme::DARK, Theme::CLASSIC] {
        for (w, h) in [(W, H), (320, 288), (100, 60), (0, 0)] {
            let mut fp = picker_with(Mode::Save, entries.clone());
            render(&mut fp, w, h, &theme);
        }
        let mut fp = picker_with(Mode::Open, entries.clone());
        let mut buf = vec![0u32; (W * H) as usize];
        let mut c = Canvas::new_recording(&mut buf, W as usize, H as usize);
        fp.render(&mut c, W, H, &theme);
        geoms.push(c.drawn().to_vec());
    }
    assert_eq!(geoms[0], geoms[1], "LIGHT vs DARK draw identical rects");
}

#[test]
fn the_focused_listing_highlight_uses_the_theme_selection_colour() {
    for theme in [Theme::LIGHT, Theme::DARK, Theme::CLASSIC] {
        let mut fp = picker_with(Mode::Open, vec![file("a"), file("b")]);
        let buf = render(&mut fp, W, H, &theme);
        let row = rect_of(&fp, &Hit::Row(0));
        let px = buf[((row.y) * W + row.right() - 1) as usize];
        assert_eq!(px, theme.selection_bg);
    }
}
