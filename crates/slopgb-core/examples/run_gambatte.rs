// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Debug runner for gambatte `_out<HEX>` test ROMs: runs a ROM for the
//! suite's 16 LCD frames and reads the top tile row back in the ROM's own
//! digit tiles (the same reading as `tests/gbtr/gambatte/verdict.rs`).
//! Usage:
//!
//! ```sh
//! cargo run -p slopgb-core --example run_gambatte -- <rom> [dmg|cgb]
//! ```

use slopgb_core::{CYCLES_PER_FRAME, GameBoy, Model};

// The suite's verdicts, shared with the harness so the two cannot drift.
#[allow(dead_code, reason = "this runner only reads the screen")]
#[path = "../tests/gbtr/gambatte/verdict.rs"]
mod verdict;

fn main() {
    let mut args = std::env::args().skip(1);
    let rom_path = args.next().expect("usage: run_gambatte <rom> [dmg|cgb]");
    let model = match args.next().as_deref() {
        Some("dmg") => Model::Dmg,
        _ => Model::Cgb,
    };
    let rom = std::fs::read(&rom_path).expect("read rom");
    let mut gb = GameBoy::new(model, rom.clone()).expect("load rom");
    let target = 16 * u64::from(CYCLES_PER_FRAME);
    while gb.cycles() < target {
        gb.step();
    }
    println!("{}", verdict::read_hex_screen(&rom, gb.frame()));
}
