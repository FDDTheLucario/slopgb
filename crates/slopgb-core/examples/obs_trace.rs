// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The rederivation oracle's trace binary: run a ROM on a model with the
//! suites' pinned power-on RAM and print its observable trace, the format
//! `tests/oracle/trace.rs` defines. `tests/oracle.rs` runs it as the oracle
//! (`docs/rederivation/README.md` "The oracle").
//!
//! ```sh
//! cargo run -p slopgb-core --example obs_trace -- <rom> <model> <frames> \
//!     [--sgb] [--dump <frame>] [--save-at <cycles> <state-file>]
//! ```
//!
//! `<model>` is one of dmg0 dmg mgb sgb sgb2 cgb cgbe agb. `--dump` prints
//! that frame's steps and M-cycles in full; `--save-at` writes the state at
//! the first step boundary at or past that T-cycle and then prints `<frames>`
//! frames from there; `--sgb` adds the SGB observables. Exit code 2 on a
//! usage or I/O error.

use std::process::ExitCode;

#[path = "../tests/oracle/trace.rs"]
mod trace;

const USAGE: &str = "usage: obs_trace <rom> <model> <frames> [--sgb] [--dump <frame>] \
                     [--save-at <cycles> <state-file>]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("obs_trace: {e}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [rom, model, frames, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let model = trace::model(model).ok_or(USAGE)?;
    let mut run = trace::Run {
        frames: frames.parse().map_err(|_| USAGE)?,
        dump: None,
        save_at: None,
        sgb: rest.iter().any(|a| a == "--sgb"),
    };
    let rest: Vec<&str> = rest
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--sgb")
        .collect();
    let mut state_file = None;
    match rest[..] {
        [] => {}
        ["--dump", frame] => run.dump = Some(frame.parse().map_err(|_| USAGE)?),
        ["--save-at", cycles, file] => {
            run.save_at = Some(cycles.parse().map_err(|_| USAGE)?);
            state_file = Some(file);
        }
        _ => return Err(USAGE.into()),
    }
    let rom = std::fs::read(rom).map_err(|e| format!("{rom}: {e}"))?;
    let mut gb = trace::machine(rom, model)?;
    let t = trace::trace(&mut gb, run);
    println!("{}", t.lines.join("\n"));
    if let (Some(file), Some(state)) = (state_file, t.state) {
        std::fs::write(file, state).map_err(|e| format!("{file}: {e}"))?;
    }
    Ok(())
}
