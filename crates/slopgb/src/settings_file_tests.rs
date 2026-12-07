// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

/// A unique temp path per (process, test name) so parallel tests don't collide.
fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("slopgb_settest_{}_{name}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn native_save_then_load_round_trips_settings_and_recents() {
    let path = tmp("rt.conf");
    let s = Settings {
        mono: true,
        lowercase_hex: true,
        tile_hex_8bit: true,
        ff_speed: 7,
        volume: 0.4,
        model: crate::windows::options::ModelChoice::Cgb,
        ..Settings::default()
    };
    let recent = vec![PathBuf::from("/roms/a.gb"), PathBuf::from("/roms/b.gbc")];
    save_native(&path, &s, &recent).unwrap();
    let loaded = load_native(&path);
    assert_eq!(loaded.settings, s);
    assert_eq!(loaded.recent, recent);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn native_wins_over_bgb_when_both_exist() {
    let np = tmp("both.conf");
    let bp = tmp("both.ini");
    save_native(
        &np,
        &Settings {
            mono: true,
            ..Settings::default()
        },
        &[],
    )
    .unwrap();
    std::fs::write(&bp, "SoundMono=0\r\n").unwrap();
    let loaded = load_from_paths(Some(&np), Some(&bp));
    assert!(loaded.settings.mono, "native file wins the precedence");
    let _ = std::fs::remove_file(&np);
    let _ = std::fs::remove_file(&bp);
}

#[test]
fn migrates_bgb_to_native_when_only_bgb_exists() {
    let np = tmp("migrate.conf");
    let bp = tmp("migrate.ini");
    std::fs::write(&bp, "SoundMono=1\r\nRecent0=Z:\\r\\game.gb\r\n").unwrap();
    let loaded = load_from_paths(Some(&np), Some(&bp));
    assert!(loaded.settings.mono, "imported from bgb.ini");
    assert_eq!(loaded.recent, vec![PathBuf::from("/r/game.gb")]);
    assert!(np.exists(), "native file written by the migration");
    // The written native file re-loads to the same settings.
    assert!(load_native(&np).settings.mono);
    let _ = std::fs::remove_file(&np);
    let _ = std::fs::remove_file(&bp);
}

#[test]
fn missing_everything_yields_defaults() {
    let loaded = load_from_paths(Some(&tmp("none.conf")), Some(&tmp("none.ini")));
    assert_eq!(loaded.settings, Settings::default());
    assert!(loaded.recent.is_empty());
}

#[test]
fn native_save_preserves_an_unknown_key() {
    let path = tmp("merge.conf");
    std::fs::write(&path, "version = 1\n[future]\nfrobs = 3\n").unwrap();
    save_native(&path, &Settings::default(), &[]).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("[future]") && text.contains("frobs = 3"),
        "unknown section survives"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn printer_prefs_round_trip_and_survive_a_settings_save() {
    let path = tmp("printer.conf");
    assert_eq!(load_printer_from(&path), PrinterPrefs::default(), "no file");
    let prefs = PrinterPrefs {
        attached: true,
        dir: Some(PathBuf::from("/srv/my prints")),
    };
    save_printer_to(&path, &prefs).unwrap();
    assert_eq!(load_printer_from(&path), prefs);
    // The settings writer leaves `[printer]` alone.
    save_native(&path, &Settings::default(), &[]).unwrap();
    assert_eq!(load_printer_from(&path), prefs);
    // Detached with the default folder.
    save_printer_to(&path, &PrinterPrefs::default()).unwrap();
    assert_eq!(load_printer_from(&path), PrinterPrefs::default());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn bookmarks_round_trip_and_survive_a_settings_save() {
    let path = tmp("bookmarks.conf");
    let marks = vec![PathBuf::from("/roms/gbc"), PathBuf::from("/srv/my saves")];
    save_bookmarks_to(&path, &marks).unwrap();
    assert_eq!(load_native(&path).bookmarks, marks);

    // The settings writer leaves the bookmark section alone.
    save_native(&path, &Settings::default(), &[PathBuf::from("/r/a.gb")]).unwrap();
    let loaded = load_native(&path);
    assert_eq!(loaded.bookmarks, marks);
    assert_eq!(loaded.recent, vec![PathBuf::from("/r/a.gb")]);

    // And the bookmark writer leaves the settings + recents alone.
    save_bookmarks_to(&path, &marks[1..]).unwrap();
    let loaded = load_native(&path);
    assert_eq!(loaded.bookmarks, marks[1..]);
    assert_eq!(loaded.recent, vec![PathBuf::from("/r/a.gb")]);
    save_bookmarks_to(&path, &[]).unwrap();
    assert!(load_native(&path).bookmarks.is_empty());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn camera_source_round_trips_and_survives_a_settings_save() {
    let path = tmp("camera.conf");
    assert_eq!(load_native(&path).camera, None);
    save_camera_to(&path, "device:/dev/video0").unwrap();
    save_native(&path, &Settings::default(), &[PathBuf::from("/r/a.gb")]).unwrap();
    let loaded = load_native(&path);
    assert_eq!(loaded.camera.as_deref(), Some("device:/dev/video0"));
    assert_eq!(loaded.recent, vec![PathBuf::from("/r/a.gb")]);
    save_camera_to(&path, "pattern").unwrap();
    assert_eq!(load_native(&path).camera.as_deref(), Some("pattern"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn an_unreadable_settings_file_is_never_replaced() {
    let path = tmp("unreadable.conf");
    // Not UTF-8: `read_to_string` fails, but the user's settings are in there.
    let original = b"version = 1\n[system]\nmodel = cgb\n# caf\xe9\n".to_vec();
    std::fs::write(&path, &original).unwrap();
    assert!(save_bookmarks_to(&path, &[PathBuf::from("/roms")]).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original, "bookmark writer");
    assert!(save_native(&path, &Settings::default(), &[]).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original, "settings writer");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn paths_that_cannot_round_trip_are_not_written() {
    let path = tmp("inject.conf");
    let marks = vec![
        PathBuf::from("/ok"),
        PathBuf::from("/x\n[system]\nmodel = cgb"),
        PathBuf::from("/cr\rhere"),
        PathBuf::from(" /leading-space"),
        PathBuf::from("/trailing-space "),
    ];
    save_bookmarks_to(&path, &marks).unwrap();
    let loaded = load_native(&path);
    assert_eq!(loaded.bookmarks, vec![PathBuf::from("/ok")]);
    assert_eq!(
        loaded.settings.model,
        Settings::default().model,
        "no injected section"
    );
    save_native(&path, &Settings::default(), &marks).unwrap();
    assert_eq!(load_native(&path).recent, vec![PathBuf::from("/ok")]);
    let _ = std::fs::remove_file(&path);
}

#[cfg(unix)]
#[test]
fn a_non_utf8_path_is_not_written_lossily() {
    use std::os::unix::ffi::OsStrExt;
    let path = tmp("nonutf8.conf");
    let bad = PathBuf::from(std::ffi::OsStr::from_bytes(b"/roms/caf\xe9"));
    save_bookmarks_to(&path, &[bad, PathBuf::from("/ok")]).unwrap();
    assert_eq!(load_native(&path).bookmarks, vec![PathBuf::from("/ok")]);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_settings_write_failure_is_returned() {
    let blocker = tmp("blocker");
    std::fs::write(&blocker, b"a file, not a folder").unwrap();
    assert!(save_native(&blocker.join("slopgb.conf"), &Settings::default(), &[]).is_err());
    let _ = std::fs::remove_file(&blocker);
}

#[test]
fn unstorable_counts_the_paths_a_save_leaves_out() {
    let paths = [
        PathBuf::from("/ok"),
        PathBuf::from("/a\nb"),
        PathBuf::from(" /lead"),
    ];
    assert_eq!(unstorable(&paths), 2);
    assert_eq!(unstorable(&paths[..1]), 0);
}

#[test]
fn bgb_imports_carry_no_bookmarks() {
    let path = tmp("nobm.ini");
    std::fs::write(&path, "SoundMono=1\r\n").unwrap();
    assert!(import_bgb(&path).bookmarks.is_empty());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn export_then_import_bgb_round_trips() {
    let path = tmp("export.ini");
    let s = Settings {
        mono: true,
        tile_hex_8bit: true,
        ..Settings::default()
    };
    let recent = vec![PathBuf::from("/x/a.gb")];
    export_bgb(&path, &s, &recent).unwrap();
    let back = import_bgb(&path);
    assert_eq!(back.settings, s);
    assert_eq!(back.recent, recent);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn an_unreadable_bgb_ini_is_not_replaced_by_an_export() {
    let path = tmp("latin1.ini");
    // A bgb.ini written on Windows holds Latin-1 paths: not UTF-8.
    let original = b"[bgb]\r\nRecent0=C:\\jeux\\caf\xe9.gb\r\nSoundMono=1\r\n".to_vec();
    std::fs::write(&path, &original).unwrap();
    assert!(export_bgb(&path, &Settings::default(), &[]).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original, "left as it was");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn recents_translate_wine_and_posix_paths() {
    assert_eq!(
        bgb_path_to_posix(r"Z:\home\me\a.gb"),
        PathBuf::from("/home/me/a.gb")
    );
    assert_eq!(
        bgb_path_to_posix("/already/posix.gb"),
        PathBuf::from("/already/posix.gb")
    );
    assert_eq!(
        bgb_path_to_posix("rom.gb"),
        PathBuf::from("rom.gb"),
        "no drive, no strip"
    );
    assert_eq!(
        posix_to_bgb_path(Path::new("/home/me/a.gb")),
        r"Z:\home\me\a.gb"
    );
    let p = Path::new("/x/y z/game (u).gbc");
    assert_eq!(bgb_path_to_posix(&posix_to_bgb_path(p)), p);
}

/// The link speaks only the BGB protocol now; an old config's protocol choice
/// (`[link] protocol` natively, `SlopgbLinkProtocol` in a bgb.ini) loads as if
/// absent instead of failing.
#[test]
fn a_retired_link_protocol_key_is_ignored() {
    let old = native::Doc::parse("version = 1\n[link]\nprotocol = slopgb\n");
    assert_eq!(native::from_doc(&old).0, Settings::default());
    let old_ini = ini::Ini::parse("SlopgbLinkProtocol=slopgb\n");
    assert_eq!(bgb::from_ini(&old_ini), bgb::from_ini(&ini::Ini::parse("")));
}
