// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The work-stealing map that spreads independent cases over the machine:
//! the gbtr matrices (`tests/gbtr/harness.rs`) and the oracle differentials
//! (`tests/oracle.rs`). Path-included by those two binaries only, so the
//! others that share `common` carry no unused copy.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// `f` over `items` on `jobs` threads (default: every hardware thread), each
/// worker taking the next item as it frees up, so a slice of slow cases (the
/// 20-36 s blargg and sound runs, the oracle's 25 s ROMs) never holds one
/// thread while the others idle. Results come back in input order. Each case
/// runs holding one machine-wide CPU slot ([`slot_paths`]).
pub fn par_map<T: Sync, R: Send>(
    jobs: Option<usize>,
    items: &[T],
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let jobs = jobs.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
    });
    let slots = slot_paths();
    map_on(jobs, items, |item| {
        let _slot = take_slot(&slots);
        f(item)
    })
}

/// [`par_map`] on `workers` threads, without the slots.
fn map_on<T: Sync, R: Send>(workers: usize, items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = workers.min(items.len()).max(1);
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let r = f(item);
                    done.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((i, r));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|&(i, _)| i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// One held CPU slot: the locked file itself, released when it drops (or by
/// the OS if the process dies). `None` is unthrottled.
struct Slot(#[allow(dead_code, reason = "held for its drop, which unlocks")] Option<File>);

/// Block until one of `paths` can be opened and locked, and take it for one
/// case. Every gbtr or oracle run on the machine, in any worktree, draws on
/// the same pool, so their cases interleave: the machine stays at about N
/// busy cases, never idle while work waits and never oversubscribed. Each
/// case opens its own file: flock is per open file description, so threads
/// sharing one description would all "hold" the same slot. A slot that can't
/// be opened is skipped; none openable (or `SLOPGB_GBTR_NO_LOCK`, which
/// gives no paths) runs unthrottled.
fn take_slot(paths: &[PathBuf]) -> Slot {
    loop {
        let mut any = false;
        for p in paths {
            let Some(f) = open_slot(p) else { continue };
            any = true;
            if f.try_lock().is_ok() {
                return Slot(Some(f));
            }
        }
        if !any {
            return Slot(None);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The pool: `SLOPGB_SLOTS` (default: available parallelism) paths
/// `/tmp/slopgb-slot-<i>.lock`. Empty under `SLOPGB_GBTR_NO_LOCK`.
fn slot_paths() -> Vec<PathBuf> {
    if std::env::var_os("SLOPGB_GBTR_NO_LOCK").is_some() {
        return Vec::new();
    }
    let n = std::env::var("SLOPGB_SLOTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
        });
    (0..n)
        .map(|i| PathBuf::from(format!("/tmp/slopgb-slot-{i}.lock")))
        .collect()
}

/// Create the slot file if possible, else open an existing one read-only
/// (flock needs no write access, and a sandboxed session may write only its
/// own TMPDIR). The path is a fixed `/tmp`, not `temp_dir()`: each sandbox
/// has its own TMPDIR, and slots there would throttle only that session.
fn open_slot(path: &Path) -> Option<File> {
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .or_else(|_| File::open(path))
        .ok()
}

#[test]
fn par_map_returns_results_in_input_order() {
    let items: Vec<u32> = (0..1000).collect();
    let out = map_on(8, &items, |&x| {
        // Uneven work, so workers finish out of order.
        std::thread::sleep(std::time::Duration::from_micros(u64::from(x % 7)));
        x * 2
    });
    assert_eq!(out, items.iter().map(|x| x * 2).collect::<Vec<_>>());
    assert!(map_on(8, &[] as &[u32], |&x| x).is_empty());
}

#[test]
fn concurrent_par_maps_share_the_slot_pool() {
    let dir = std::env::temp_dir().join(format!("slopgb-slot-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let slots: Vec<PathBuf> = (0..2).map(|i| dir.join(format!("slot-{i}.lock"))).collect();
    let (running, high) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let items: Vec<u32> = (0..24).collect();
    let run = || {
        map_on(6, &items, |&x| {
            let _slot = take_slot(&slots);
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            high.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(5));
            running.fetch_sub(1, Ordering::SeqCst);
            x + 1
        })
    };
    let (a, b) = std::thread::scope(|s| {
        let (a, b) = (s.spawn(run), s.spawn(run));
        (a.join().unwrap(), b.join().unwrap())
    });
    let want: Vec<u32> = (1..25).collect();
    assert_eq!((a, b), (want.clone(), want));
    assert_eq!(
        high.load(Ordering::SeqCst),
        2,
        "N=2 slots: never more, and used"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
