// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The S-DSP oracle's trace binary: run register/RAM write streams (the
//! format in `tests/dsp_oracle/stream.rs`) through `SDsp` and print what the
//! boundary shows. `tests/dsp_oracle.rs` runs it as the oracle
//! (`docs/rederivation/snes-audio.md` task 2).
//!
//! ```sh
//! cargo run -p slopgb-snes-apu --example dsp_trace -- [--voices | --hash] [--aram <file>] [<streams>]
//! cargo run -p slopgb-snes-apu --example dsp_trace -- --fuzz <seed>
//! ```
//!
//! Streams come from the file, or stdin when it is absent or `-`. Per stream
//! it prints every sample (`--voices` adds ENVX, OUTX and ENDX), or with
//! `--hash` one line of hashes. `--aram` is the 64 KiB RAM every stream
//! starts from (zeros otherwise). `--fuzz` prints the fuzzer's stream for
//! `<seed>` instead. Exit code 2 on a usage, parse or I/O error.

use std::io::{Read, Write};
use std::process::ExitCode;

#[path = "../tests/dsp_oracle/fuzz.rs"]
mod fuzz;
#[path = "../tests/dsp_oracle/stream.rs"]
mod stream;

const USAGE: &str = "usage: dsp_trace [--voices | --hash] [--aram <file>] [<streams>|-]\n       \
                     dsp_trace --fuzz <seed>";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dsp_trace: {e}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut voices, mut hash, mut base, mut input) = (false, false, [0u8; 0x1_0000], None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--voices" => voices = true,
            "--hash" => hash = true,
            "--aram" => {
                let file = it.next().ok_or(USAGE)?;
                let image = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
                base = image
                    .try_into()
                    .map_err(|_| format!("{file}: not 64 KiB"))?;
            }
            "--fuzz" => {
                let seed = it.next().and_then(|s| s.parse().ok()).ok_or(USAGE)?;
                print!("{}", fuzz::stream(seed).to_text());
                return Ok(());
            }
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
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    for s in stream::parse(&text)? {
        let lines = if hash {
            vec![stream::hash_line(&s, &base)]
        } else {
            stream::dump(&s, &base, voices)
        };
        for l in lines {
            writeln!(out, "{l}").map_err(|e| e.to_string())?;
        }
    }
    out.flush().map_err(|e| e.to_string())
}
