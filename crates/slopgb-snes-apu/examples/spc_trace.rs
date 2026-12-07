// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The SPC700 IPL oracle's trace binary: run CPU-side port scripts (the
//! format in `tests/spc_oracle/script.rs`) through a power-on `Spc700` and
//! print what its boundary shows: the CPU-readable ports, RAM and I/O
//! changes, S-DSP writes and the registers at each uploaded stub's marker.
//! `tests/spc_oracle.rs` runs it as the oracle
//! (`docs/rederivation/snes-audio.md`, task "IPL clean room").
//!
//! ```sh
//! cargo run -p slopgb-snes-apu --example spc_trace -- [--hash] [<scripts>]
//! cargo run -p slopgb-snes-apu --example spc_trace -- --fuzz <seed> [<count>]
//! ```
//!
//! Scripts come from the file, or stdin when it is absent or `-`. Per script
//! it prints the trace, or with `--hash` one line: the name and a hash of the
//! trace. `--fuzz` prints the fuzzer's scripts for `<count>` (default 1)
//! seeds from `<seed>` instead, generated against this binary's own IPL.
//! Exit code 2 on a usage, parse or I/O error.

use std::io::{Read, Write};
use std::process::ExitCode;

#[path = "../tests/spc_oracle/fuzz.rs"]
mod fuzz;
#[path = "../tests/spc_oracle/script.rs"]
mod script;

const USAGE: &str = "usage: spc_trace [--hash] [<scripts>|-]\n       \
                     spc_trace --fuzz <seed> [<count>]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("spc_trace: {e}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    if args.first().map(String::as_str) == Some("--fuzz") {
        let num = |i: usize, default: Option<u64>| {
            args.get(i).map_or(default, |s| s.parse().ok()).ok_or(USAGE)
        };
        let (seed, count) = (num(1, None)?, num(2, Some(1))?);
        if args.len() > 3 {
            return Err(USAGE.into());
        }
        for s in seed..seed.saturating_add(count) {
            out.write_all(fuzz::script(s).to_text().as_bytes())
                .map_err(|e| e.to_string())?;
        }
        return out.flush().map_err(|e| e.to_string());
    }
    let (mut hash, mut input) = (false, None);
    for a in &args {
        match a.as_str() {
            "--hash" => hash = true,
            _ if input.is_none() && !a.starts_with("--") => input = Some(a.clone()),
            _ => return Err(USAGE.into()),
        }
    }
    let mut text = String::new();
    match input.as_deref() {
        None | Some("-") => std::io::stdin().read_to_string(&mut text).map(drop),
        Some(file) => std::fs::read_to_string(file).map(|t| text = t),
    }
    .map_err(|e| format!("input: {e}"))?;
    for s in script::parse(&text)? {
        let lines = if hash {
            vec![script::hash_line(&s)]
        } else {
            script::dump(&s)
        };
        for l in lines {
            writeln!(out, "{l}").map_err(|e| e.to_string())?;
        }
    }
    out.flush().map_err(|e| e.to_string())
}
