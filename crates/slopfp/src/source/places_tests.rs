// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Places discovery: the pure parsers on sample text, plus a smoke test that
//! the real discovery never panics and always offers `/` on unix.
use super::*;

/// A trimmed real `/proc/self/mounts` (Arch, btrfs root, a udf disc, sshfs).
const MOUNTS: &str = r"/dev/nvme0n1p2 / btrfs rw,relatime 0 0
devtmpfs /dev devtmpfs rw,nosuid 0 0
tmpfs /dev/shm tmpfs rw 0 0
sysfs /sys sysfs rw 0 0
cgroup2 /sys/fs/cgroup cgroup2 rw 0 0
proc /proc proc rw 0 0
tmpfs /run tmpfs rw 0 0
/dev/nvme0n1p2 /var/log btrfs rw 0 0
/dev/nvme0n1p3 /home btrfs rw 0 0
/dev/nvme0n1p1 /boot/efi vfat rw 0 0
gvfsd-fuse /run/user/1000/gvfs fuse.gvfsd-fuse rw 0 0
overlay /var/lib/docker/overlay2/abc/merged overlay rw 0 0
/dev/loop3 /snap/core/123 squashfs ro 0 0
host:/srv /home/alice/remote fuse.sshfs rw 0 0
/dev/sr0 /run/media/alice/POKEMON\040MOVIES\0401_3 udf ro 0 0
/dev/sdb1 /media/usb ext4 rw 0 0
/dev/sdc1 /mnt vfat rw 0 0
/dev/sdd1 /mnt/backup ext4 rw 0 0
/dev/sdd1 /mnt/backup ext4 rw 0 0
/dev/sde1 /run/media/bob/OTHER vfat rw 0 0
";

fn labels(places: &[Place]) -> Vec<&str> {
    places.iter().map(|p| p.label.as_str()).collect()
}

#[test]
fn mounts_keep_root_and_user_facing_real_filesystems() {
    let got = parse_mounts(MOUNTS, "alice", Some(Path::new("/home/alice")));
    assert_eq!(
        labels(&got),
        vec!["/", "remote", "POKEMON MOVIES 1_3", "usb", "mnt", "backup"],
        "pseudo fs, system mount points, other users' media and duplicates are dropped"
    );
    assert!(got.iter().all(|p| p.section == Section::Devices));
    assert_eq!(
        got[2].path,
        PathBuf::from("/run/media/alice/POKEMON MOVIES 1_3"),
        "octal escapes in the mount point are decoded"
    );
}

#[test]
fn mounts_always_offer_root_even_from_empty_text() {
    let got = parse_mounts("", "", None);
    assert_eq!(got, vec![Place::at("/", Section::Devices)]);
}

#[test]
fn mounts_ignore_malformed_lines() {
    let got = parse_mounts("garbage\n/dev/sdb1\n\n", "alice", None);
    assert_eq!(labels(&got), vec!["/"]);
}

#[test]
fn pseudo_filesystems_are_recognised() {
    for t in [
        "proc", "sysfs", "tmpfs", "cgroup", "cgroup2", "overlay", "squashfs",
    ] {
        assert!(is_pseudo_fs(t), "{t}");
    }
    for t in [
        "ext4",
        "btrfs",
        "vfat",
        "ntfs3",
        "udf",
        "fuse.sshfs",
        "exfat",
    ] {
        assert!(!is_pseudo_fs(t), "{t}");
    }
}

#[test]
fn unescape_mount_decodes_octal_and_keeps_stray_backslashes() {
    assert_eq!(unescape_mount(r"/a\040b\011c\134d"), "/a b\tc\\d");
    assert_eq!(unescape_mount(r"/x\9"), r"/x\9");
    assert_eq!(unescape_mount(r"/end\"), r"/end\");
}

const USER_DIRS_SAMPLE: &str = r#"# This file is written by xdg-user-dirs-update
# Format is XDG_xxx_DIR="$HOME/yyy", where yyy is a shell-escaped
XDG_DESKTOP_DIR="$HOME/Bureau"
XDG_DOWNLOAD_DIR="$HOME/T\"el\"echargements"
XDG_TEMPLATES_DIR="$HOME/"
XDG_MUSIC_DIR="/srv/music"
XDG_PICTURES_DIR=relative/not/allowed
NOT_XDG="$HOME/x"
"#;

#[test]
fn user_dirs_parse_home_relative_absolute_and_escapes() {
    let home = Path::new("/home/alice");
    let got = parse_user_dirs(USER_DIRS_SAMPLE, home);
    assert_eq!(
        got,
        vec![
            ("DESKTOP".to_string(), PathBuf::from("/home/alice/Bureau")),
            (
                "DOWNLOAD".to_string(),
                PathBuf::from("/home/alice/T\"el\"echargements")
            ),
            ("TEMPLATES".to_string(), PathBuf::from("/home/alice")),
            ("MUSIC".to_string(), PathBuf::from("/srv/music")),
        ]
    );
}

#[test]
fn standard_dirs_prefer_configured_then_fall_back_to_conventional_names() {
    let home = Path::new("/home/alice");
    let configured = parse_user_dirs(USER_DIRS_SAMPLE, home);
    let got = standard_dirs(home, &configured);
    assert_eq!(got[0], PathBuf::from("/home/alice/Bureau"));
    assert_eq!(got[1], PathBuf::from("/home/alice/Documents"));
    assert_eq!(got[3], PathBuf::from("/srv/music"));
    assert_eq!(got.len(), STANDARD_DIRS.len());
}

#[test]
fn places_never_panic_and_start_with_home() {
    let got = places();
    if let Some(home) = home() {
        assert_eq!(got.first().map(|p| p.path.clone()), Some(home));
    }
    #[cfg(unix)]
    assert!(
        got.iter()
            .any(|p| p.section == Section::Devices && p.path == Path::new("/"))
    );
}
