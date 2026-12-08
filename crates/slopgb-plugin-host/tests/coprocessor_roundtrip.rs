// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! End-to-end proof of the coprocessor (tier-3) plugin path: a real Rust
//! coprocessor built with slopgb_coprocessor_plugin!, compiled to wasm32, is
//! reset, clocked, and exchanges comm-port values with the host. A failed
//! wasm32 build fails the test.

use std::path::PathBuf;
use std::process::Command;

use slopgb_plugin_host::LoadedCoprocessor;

fn build_fixture() -> Vec<u8> {
    let manifest = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/stub-coprocessor/Cargo.toml"
    );
    let target_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stub-coprocessor-target");
    let ok = Command::new(env!("CARGO"))
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "--manifest-path",
            manifest,
        ])
        .env("CARGO_TARGET_DIR", &target_dir)
        .status()
        .expect("cargo runs")
        .success();
    assert!(
        ok,
        "the wasm32 build failed (install the wasm32-unknown-unknown target)"
    );
    let wasm = target_dir.join("wasm32-unknown-unknown/release/stub_coprocessor.wasm");
    std::fs::read(wasm).expect("the built wasm is where cargo puts it")
}

#[test]
fn coprocessor_round_trip() {
    let bytes = build_fixture();

    let mut cop = LoadedCoprocessor::load(&bytes).unwrap();
    cop.reset().unwrap();
    cop.port_write(0, 0x42).unwrap();
    assert_eq!(
        cop.run_until(100).unwrap(),
        100,
        "run_until reports the cycle"
    );
    // port 0 latched 0x42; the read folds in cycle & 0xFF = 100 → 0x42 + 100.
    assert_eq!(cop.port_read(0).unwrap(), 0x42u8.wrapping_add(100));
    // A fresh reset clears both cycle and ports.
    cop.reset().unwrap();
    assert_eq!(cop.port_read(0).unwrap(), 0);
}
