// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The work-stealing map that spreads independent cases over the machine:
//! the gbtr matrices (`tests/gbtr/harness.rs`) and the oracle differentials
//! (`tests/oracle.rs`). Path-included by those two binaries only, so the
//! others that share `common` carry no unused copy.

use std::fs::OpenOptions;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// `f` over `items` on `jobs` threads (default: every hardware thread), each
/// worker taking the next item as it frees up, so a slice of slow cases (the
/// 20-36 s blargg and sound runs, the oracle's 25 s ROMs) never holds one
/// thread while the others idle. Results come back in input order. Holds
/// [`cpu_lock`] throughout.
pub fn par_map<T: Sync, R: Send>(
    jobs: Option<usize>,
    items: &[T],
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let _cpu = cpu_lock();
    let jobs = jobs.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
    });
    map_on(jobs, items, f)
}

/// [`par_map`] on `workers` threads, without the lock.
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

/// An exclusive lock on [`CPU_LOCK`], held while a matrix runs on every
/// core. Matrices of this run and of any other gbtr or oracle run on the
/// machine, in any worktree, take turns: N runs fighting over the cores each
/// take N times as long and all finish late, while taking turns finishes the
/// first after one run's time. The oracle takes the gbtr's file rather than
/// its own so that its matrices and the gbtr's exclude each other too.
/// `None` (no waiting) under `SLOPGB_GBTR_NO_LOCK`, or when the file can't be
/// opened or locked.
fn cpu_lock() -> Option<std::fs::File> {
    if std::env::var_os("SLOPGB_GBTR_NO_LOCK").is_some() {
        return None;
    }
    // Read-only when present: flock needs no write access, and a sandboxed
    // session may write only its own TMPDIR.
    // ponytail: a sandbox that can't create a missing file runs unlocked.
    let file = std::fs::File::open(CPU_LOCK)
        .or_else(|_| {
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(CPU_LOCK)
        })
        .ok()?;
    file.lock().ok()?;
    Some(file)
}

/// A fixed path, not `temp_dir()`: each sandboxed session has its own
/// TMPDIR, and a lock there excludes only that session's runs.
const CPU_LOCK: &str = "/tmp/slopgb-gbtr.lock";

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
