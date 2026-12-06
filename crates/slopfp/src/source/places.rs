// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Places discovery: Home + the standard user folders, and the mounted
//! devices worth offering as jump targets. The parsers are pure (text in,
//! entries out); only [`places`] and its helpers read the filesystem.

use super::home;
use crate::{Place, Section};
use std::path::{Path, PathBuf};

/// The standard user folders, in display order: the xdg-user-dirs key and the
/// conventional folder name used when `user-dirs.dirs` has no entry for it.
const STANDARD_DIRS: [(&str, &str); 6] = [
    ("DESKTOP", "Desktop"),
    ("DOCUMENTS", "Documents"),
    ("DOWNLOAD", "Downloads"),
    ("MUSIC", "Music"),
    ("PICTURES", "Pictures"),
    (
        "VIDEOS",
        if cfg!(target_os = "macos") {
            "Movies"
        } else {
            "Videos"
        },
    ),
];

/// Filesystem types that are kernel/runtime plumbing, never a place a user
/// keeps files.
#[cfg(any(test, all(not(windows), not(target_os = "macos"))))]
const PSEUDO_FS: &[&str] = &[
    "proc",
    "sysfs",
    "tmpfs",
    "devtmpfs",
    "devpts",
    "securityfs",
    "pstore",
    "efivarfs",
    "bpf",
    "configfs",
    "autofs",
    "debugfs",
    "tracefs",
    "mqueue",
    "fusectl",
    "hugetlbfs",
    "binfmt_misc",
    "nsfs",
    "overlay",
    "squashfs",
    "ramfs",
    "rpc_pipefs",
];

/// The places panel's discovered sections: Home, the standard user folders
/// that exist, then the devices. Never fails — anything unreadable is simply
/// left out.
#[must_use]
pub fn places() -> Vec<Place> {
    let mut out = Vec::new();
    let home = home();
    if let Some(home) = &home {
        out.push(Place {
            label: "Home".to_string(),
            path: home.clone(),
            section: Section::Places,
        });
        let configured = user_dirs_file(home)
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|text| parse_user_dirs(&text, home))
            .unwrap_or_default();
        for dir in standard_dirs(home, &configured) {
            if dir != *home && dir.is_dir() && !out.iter().any(|p| p.path == dir) {
                out.push(Place::at(dir, Section::Places));
            }
        }
    }
    out.extend(devices(home.as_deref()));
    out
}

/// Each standard folder: the configured path for its key, else
/// `home/<conventional name>`.
pub(crate) fn standard_dirs(home: &Path, configured: &[(String, PathBuf)]) -> Vec<PathBuf> {
    STANDARD_DIRS
        .iter()
        .map(|(key, name)| {
            configured
                .iter()
                .find(|(k, _)| k == key)
                .map_or_else(|| home.join(name), |(_, p)| p.clone())
        })
        .collect()
}

/// `$XDG_CONFIG_HOME/user-dirs.dirs`, else `~/.config/user-dirs.dirs`. Only
/// the freedesktop platforms have the file.
fn user_dirs_file(home: &Path) -> Option<PathBuf> {
    if cfg!(any(windows, target_os = "macos")) {
        return None;
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    Some(base.join("user-dirs.dirs"))
}

/// Parse xdg-user-dirs' `user-dirs.dirs` into `(KEY, path)` pairs. The format
/// allows only `XDG_<KEY>_DIR="$HOME/sub"` or `XDG_<KEY>_DIR="/abs"`, with
/// shell escapes inside the quotes; anything else is skipped. `"$HOME/"`
/// means the folder is disabled and comes back as `home` itself.
pub(crate) fn parse_user_dirs(text: &str, home: &Path) -> Vec<(String, PathBuf)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|line| {
            let (k, v) = line.split_once('=')?;
            let key = k.trim().strip_prefix("XDG_")?.strip_suffix("_DIR")?;
            let raw = v.trim().strip_prefix('"')?.strip_suffix('"')?;
            let v = unescape_shell(raw);
            let path = if let Some(rest) = v.strip_prefix("$HOME") {
                home.join(rest.trim_start_matches('/'))
            } else if v.starts_with('/') {
                PathBuf::from(v)
            } else {
                return None;
            };
            // `home.join("")` leaves a trailing separator; compare clean.
            let path = path.components().collect::<PathBuf>();
            Some((key.to_string(), path))
        })
        .collect()
}

/// Drop the backslash of each shell escape (`\"`, `\\`, `\$`).
fn unescape_shell(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// The Devices section for this platform.
fn devices(home: Option<&Path>) -> Vec<Place> {
    #[cfg(windows)]
    {
        let _ = home;
        super::roots()
            .into_iter()
            .map(|r| Place {
                label: r.display().to_string().trim_end_matches('\\').to_string(),
                path: r,
                section: Section::Devices,
            })
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        let _ = home;
        let mut out = vec![Place::at("/", Section::Devices)];
        if let Ok(vols) = super::read_dir(Path::new("/Volumes")) {
            out.extend(
                vols.into_iter()
                    .filter(|e| e.is_dir)
                    .map(|e| Place::at(Path::new("/Volumes").join(e.os_name()), Section::Devices)),
            );
        }
        out
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let text = std::fs::read_to_string("/proc/self/mounts")
            .or_else(|_| std::fs::read_to_string("/proc/mounts"))
            .unwrap_or_default();
        let user = std::env::var("USER").unwrap_or_default();
        parse_mounts(&text, &user, home)
    }
}

/// Parse `/proc/self/mounts` text into the Devices section: `/` always, then
/// every real (non-[`is_pseudo_fs`]) filesystem mounted where a user keeps
/// files — under `/media`, `/mnt`, `/run/media/<user>/`, or below `home` (a
/// FUSE mount such as sshfs). System mount points (`/home`, `/var/*`,
/// `/boot/*`) are left out: their contents are already reachable from `/`.
/// Each is labelled with its last path component; a repeated mount point is
/// listed once.
#[cfg(any(test, all(not(windows), not(target_os = "macos"))))]
pub(crate) fn parse_mounts(text: &str, user: &str, home: Option<&Path>) -> Vec<Place> {
    let mut out = vec![Place::at("/", Section::Devices)];
    let run_media = Path::new("/run/media").join(user);
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let (Some(_device), Some(mnt), Some(fstype)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if is_pseudo_fs(fstype) {
            continue;
        }
        let path = PathBuf::from(unescape_mount(mnt));
        let strictly_under = |base: &Path| path.starts_with(base) && path != base;
        let user_facing = path.starts_with("/media")
            || path.starts_with("/mnt")
            || (!user.is_empty() && strictly_under(&run_media))
            || home.is_some_and(strictly_under);
        if user_facing && !out.iter().any(|p| p.path == path) {
            out.push(Place::at(path, Section::Devices));
        }
    }
    out
}

/// A filesystem type that never holds user files: the [`PSEUDO_FS`] table,
/// any cgroup hierarchy, and the per-session FUSE helpers.
#[cfg(any(test, all(not(windows), not(target_os = "macos"))))]
pub(crate) fn is_pseudo_fs(fstype: &str) -> bool {
    PSEUDO_FS.contains(&fstype)
        || fstype.starts_with("cgroup")
        || matches!(fstype, "fuse.gvfsd-fuse" | "fuse.portal" | "selinuxfs")
}

/// Decode the kernel's octal escapes in a mounts field (`\040` space, `\011`
/// tab, `\012` newline, `\134` backslash). A backslash not followed by three
/// octal digits is kept as-is.
#[cfg(any(test, all(not(windows), not(target_os = "macos"))))]
pub(crate) fn unescape_mount(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let octal = b
            .get(i + 1..i + 4)
            .filter(|d| b[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        if let Some(d) = octal {
            out.push(
                d.iter()
                    .fold(0u8, |acc, c| acc.wrapping_mul(8) + (c - b'0')),
            );
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
