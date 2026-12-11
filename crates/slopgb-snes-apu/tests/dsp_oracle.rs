// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The S-DSP oracle differential (`docs/rederivation/snes-audio.md` task 2):
//! seeded streams (`dsp_oracle/fuzz.rs`) run through the in-tree `SDsp` and
//! through the `dsp_trace` example build that `SLOPGB_DSP_ORACLE` names, and
//! every sample's stereo output, ENVX, OUTX and ENDX plus the final RAM must
//! agree (`dsp_oracle/stream.rs`). On a difference both sides dump the stream
//! and the failure names the first differing sample.
//!
//! ```sh
//! SLOPGB_DSP_ORACLE=<dsp_trace> cargo test -p slopgb-snes-apu --test dsp_oracle -- --ignored
//! ```
//!
//! `SLOPGB_DSP_FUZZ_N` streams (default 1000) from seed `SLOPGB_DSP_FUZZ_SEED`
//! (default 0).

#[path = "dsp_oracle/fuzz.rs"]
mod fuzz;
#[path = "dsp_oracle/restrict.rs"]
mod restrict;
#[path = "dsp_oracle/rules.rs"]
mod rules;
#[path = "dsp_oracle/stream.rs"]
mod stream;

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use rules::{DOCUMENT_RULE_CHANGES, FIXTURE_RULE_CHANGES};
use slopgb_snes_apu::dsp::SDsp;
use slopgb_snes_apu::state::{Reader, Writer};
use stream::{Aram, Fnv, Item, Stream, ram_hash};

static ZERO: Aram = [0; 0x1_0000];

/// `docs/rederivation/snes-audio`, where the recorded oracle output lives.
fn spec_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/rederivation/snes-audio")
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p:?}: {e}"))
}

/// The files in `spec_dir()/sub` ending in `.ext`, sorted.
fn with_ext(sub: &str, ext: &str) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(spec_dir().join(sub))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .collect();
    v.sort();
    v
}

/// Streams per oracle process.
const BATCH: u64 = 100;

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |v| {
        v.parse().unwrap_or_else(|_| panic!("{name}={v}"))
    })
}

/// Run `streams` through the oracle binary with `args`; its stdout lines.
fn oracle(bin: &Path, streams: &[Stream], args: &[&str]) -> Vec<String> {
    let text: String = streams.iter().map(Stream::to_text).collect();
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{}: {e}", bin.display()));
    let mut stdin = child.stdin.take().expect("piped stdin");
    let out = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(text.as_bytes()));
        child.wait_with_output().expect("oracle output")
    });
    assert!(
        out.status.success(),
        "oracle failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The first line where the two dumps of `s` differ, with the stream saved
/// for a rerun by hand.
fn locate(bin: &Path, s: &Stream) -> String {
    let ours = stream::dump(s, &ZERO, true);
    let theirs = oracle(bin, std::slice::from_ref(s), &["--voices"]);
    let file = std::env::temp_dir().join(format!("dsp-oracle-{}.stream", s.name));
    let _ = std::fs::write(&file, s.to_text());
    let at = (0..ours.len().max(theirs.len()))
        .find(|&i| ours.get(i) != theirs.get(i))
        .unwrap_or(0);
    format!(
        "{} ({}): dump line {at}\n  ours:   {}\n  oracle: {}",
        s.name,
        file.display(),
        ours.get(at).map_or("<end>", String::as_str),
        theirs.get(at).map_or("<end>", String::as_str)
    )
}

#[test]
#[ignore = "needs SLOPGB_DSP_ORACLE=<dsp_trace binary>"]
fn dsp_fuzz_matches_oracle() {
    let bin = std::env::var_os("SLOPGB_DSP_ORACLE")
        .expect("set SLOPGB_DSP_ORACLE to the oracle's dsp_trace binary");
    let bin = Path::new(&bin);
    let n = env_u64("SLOPGB_DSP_FUZZ_N", 1000);
    let first = env_u64("SLOPGB_DSP_FUZZ_SEED", 0);
    let next = AtomicU64::new(0);
    let failed = Mutex::new(Vec::new());
    let changes = Mutex::new([0u64; 8]);
    let jobs = std::thread::available_parallelism().map_or(4, |j| j.get());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| {
                loop {
                    let b = next.fetch_add(BATCH, Ordering::Relaxed);
                    if b >= n {
                        break;
                    }
                    let seeds = first + b..first + n.min(b + BATCH);
                    let mut acts = [0u64; 8];
                    let streams: Vec<Stream> = seeds
                        .clone()
                        .map(|k| {
                            let (s, a) = restrict::restricted(k, None);
                            acts.iter_mut().zip(a).for_each(|(t, a)| *t += u64::from(a));
                            s
                        })
                        .collect();
                    let mut c = changes.lock().unwrap();
                    c.iter_mut().zip(acts).for_each(|(t, a)| *t += a);
                    drop(c);
                    let theirs = oracle(bin, &streams, &["--hash"]);
                    assert_eq!(theirs.len(), streams.len(), "oracle line count");
                    for ((seed, st), line) in seeds.zip(streams).zip(theirs) {
                        if stream::hash_line(&st, &ZERO) != line {
                            failed.lock().unwrap().push((seed, st));
                        }
                    }
                }
            });
        }
    });
    let changes = changes.into_inner().unwrap();
    eprintln!(
        "restriction changes over {n} streams: {:?}",
        restrict::RULES.iter().zip(changes).collect::<Vec<_>>()
    );
    let mut failed = failed.into_inner().unwrap();
    failed.sort_by_key(|(seed, _)| *seed);
    let shown: Vec<String> = failed.iter().take(5).map(|(_, s)| locate(bin, s)).collect();
    assert!(
        failed.is_empty(),
        "{} of {n} streams differ from the oracle; first {}:\n{}",
        failed.len(),
        shown.len(),
        shown.join("\n")
    );
}

/// Each restriction of [`restrict::restricted`] is still needed: for every
/// [`restrict::Rule`], the first seed whose stream it changes, made without
/// it (the other rules still applied), differs from the oracle. A rule that
/// matches the oracle again fails here, and its restriction goes.
#[test]
#[ignore = "needs SLOPGB_DSP_ORACLE=<dsp_trace binary>"]
fn restrictions_are_needed() {
    let bin = std::env::var_os("SLOPGB_DSP_ORACLE")
        .expect("set SLOPGB_DSP_ORACLE to the oracle's dsp_trace binary");
    let bin = Path::new(&bin);
    for rule in restrict::RULES {
        let seed = (0..2000)
            .find(|&k| restrict::restricted(k, None).1[rule as usize] > 0)
            .unwrap_or_else(|| panic!("{rule:?} changes no stream of seeds 0-1999"));
        let (s, _) = restrict::restricted(seed, Some(rule));
        let theirs = oracle(bin, std::slice::from_ref(&s), &["--hash"]);
        assert_ne!(
            stream::hash_line(&s, &ZERO),
            theirs[0],
            "{rule:?}: seed {seed} without its restriction matches the oracle"
        );
    }
}

/// Every recorded oracle output beside the specification
/// (`docs/rederivation/snes-audio/`) with whether the in-tree `SDsp`
/// reproduces it: each probe stream's `--hash` line (`probes/<file>/<stream>`),
/// each hand stream's `--voices` trace (`streams/<name>`) and the twenty fuzz
/// seeds' hashes (`fuzz/seed<n>`, whose stream text must also match).
fn recorded() -> Vec<(String, bool)> {
    let dir = spec_dir();
    let mut out = Vec::new();
    let probes = with_ext("probes", "stream");
    assert!(probes.len() >= 11, "probe files: {probes:?}");
    for p in probes {
        let file = p.file_stem().unwrap().to_str().unwrap().to_owned();
        let want = read(&p.with_extension("oracle-hash"));
        let streams = stream::parse(&read(&p)).unwrap();
        assert_eq!(streams.len(), want.lines().count(), "{p:?}");
        for (s, want) in streams.iter().zip(want.lines()) {
            let same = stream::hash_line(s, &ZERO) == want;
            out.push((format!("probes/{file}/{}", s.name), same));
        }
    }
    let hand = with_ext("oracle-traces/streams", "stream");
    assert_eq!(hand.len(), 13);
    for p in hand {
        let name = p.file_stem().unwrap().to_str().unwrap();
        let want = read(&dir.join(format!("oracle-traces/traces/{name}.trace")));
        let [s] = &stream::parse(&read(&p)).unwrap()[..] else {
            panic!("{p:?}: one stream")
        };
        let same = stream::dump(s, &ZERO, true) == want.lines().collect::<Vec<_>>();
        out.push((format!("streams/{name}"), same));
    }
    let hashes = read(&dir.join("oracle-traces/fuzz/hashes.txt"));
    for (seed, want) in hashes.lines().enumerate() {
        let text = read(&dir.join(format!("oracle-traces/fuzz/seed{seed}.stream")));
        let s = fuzz::stream(seed as u64);
        assert_eq!(s.to_text(), text, "fuzz seed {seed}");
        let same = stream::hash_line(&s, &ZERO) == want;
        out.push((format!("fuzz/seed{seed}"), same));
    }
    out
}

/// The recorded oracle output is reproduced, except exactly the items of
/// [`DOCUMENT_RULE_CHANGES`], which must differ: each hits a rule the
/// tree now takes from the documents.
#[test]
fn recorded_oracle_traces_reproduce() {
    let got = recorded();
    for (name, _) in DOCUMENT_RULE_CHANGES {
        assert!(
            got.iter().any(|(n, _)| n == name),
            "{name}: listed but not recorded"
        );
    }
    let wrong: Vec<String> = got
        .iter()
        .filter(|(n, same)| *same == DOCUMENT_RULE_CHANGES.iter().any(|(x, _)| x == n))
        .map(|(n, same)| {
            format!(
                "{n}: {}",
                if *same {
                    "reproduced, but listed"
                } else {
                    "differs"
                }
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Size of the S-DSP block in a save state, and where its voice records sit
/// (`docs/rederivation/snes-audio.md`, "Frozen save-state layout").
const BLOCK: usize = 828;
const VOICE0: usize = 140;
const VOICE_LEN: usize = 77;
const PHASE: usize = 69;
const STOPPED: usize = 71;
const ECHO: usize = 756;

/// One line of a `state-fixtures/*.state` file.
struct Cut {
    n: u32,
    ram_at_cut: u64,
    records: u64,
    final_ram: u64,
    block: Vec<u8>,
}

fn parse_cut(line: &str) -> Cut {
    let f: Vec<&str> = line.split_ascii_whitespace().collect();
    let [_, n, ram, rec, fin, hex] = f[..] else {
        panic!("fixture line: {line}")
    };
    let h = |s: &str| u64::from_str_radix(s, 16).unwrap();
    Cut {
        n: n.parse().unwrap(),
        ram_at_cut: h(ram),
        records: h(rec),
        final_ram: h(fin),
        block: stream::hex_bytes(hex).unwrap(),
    }
}

fn state_of(dsp: &SDsp) -> Vec<u8> {
    let mut w = Writer::new();
    dsp.write_state(&mut w);
    w.into_vec()
}

/// Names byte `k` of the block for a failure message.
fn field(k: usize) -> String {
    match k {
        0..128 => format!("register ${k:02X}"),
        128..VOICE0 => format!("global +{k}"),
        VOICE0..ECHO => format!(
            "voice {} +{}",
            (k - VOICE0) / VOICE_LEN,
            (k - VOICE0) % VOICE_LEN
        ),
        _ => format!("echo +{}", k - ECHO),
    }
}

/// The first byte where `got` differs from the fixture `want`, ignoring
/// the phase byte of a voice the fixture has stopped: that one may hold the
/// phase at the stop (0-2) in the fixture, and a writer puts 3 there.
fn block_diff(got: &[u8], want: &[u8]) -> Option<String> {
    assert_eq!(got.len(), BLOCK, "block length");
    (0..BLOCK).find_map(|k| {
        let x = k.wrapping_sub(VOICE0) / VOICE_LEN;
        let stopped_phase =
            x < 8 && k == VOICE0 + VOICE_LEN * x + PHASE && want[k + STOPPED - PHASE] != 0;
        let ok = if stopped_phase {
            got[k] == 3
        } else {
            got[k] == want[k]
        };
        (!ok).then(|| format!("byte {k} ({}): {} against {}", field(k), got[k], want[k]))
    })
}

/// Samples n to the end of `s` from `dsp` and `ram` (sample n's items
/// already applied): the hash of their records and of the final RAM.
fn run_on(s: &Stream, n: u32, mut dsp: SDsp, ram: &Aram) -> (u64, u64) {
    let mut ram = Box::new(*ram);
    let mut h = Fnv::new();
    for i in n..s.samples {
        if i > n {
            stream::apply(s, i, &mut dsp, &mut ram);
        }
        stream::sample(&mut dsp, &mut ram).hash(&mut h);
    }
    (h.0, ram_hash(&ram))
}

/// Cut `cut` of `s`, reached by the stream run from power-on: `dsp` and
/// `ram` hold the state after sample n's items, before sample n.
///
/// Asserted whatever the rules: the fixture loads, the reader takes all of
/// it, and it writes back unchanged; the block this `SDsp` writes at the cut
/// loads into a fresh one that runs on exactly as this one does. Returned:
/// whether the written block and the RAM at the cut equal the fixture's, and
/// whether the loaded fixture runs on to the fixture's record and final-RAM
/// hashes.
fn check_cut(s: &Stream, cut: &Cut, dsp: &SDsp, ram: &Aram) -> (bool, bool) {
    let at = format!("{} cut {}", s.name, cut.n);
    let mut loaded = SDsp::new();
    let mut r = Reader::new(&cut.block);
    loaded.read_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "{at}: the reader takes the whole block");
    let back = block_diff(&state_of(&loaded), &cut.block);
    assert!(back.is_none(), "{at}, loaded and written back: {back:?}");
    let own = state_of(dsp);
    let mut copy = SDsp::new();
    copy.read_state(&mut Reader::new(&own)).unwrap();
    assert_eq!(state_of(&copy), own, "{at}: own block written back");
    assert_eq!(
        run_on(s, cut.n, copy, ram),
        run_on(s, cut.n, dsp.clone(), ram),
        "{at}: own block runs on as the original"
    );
    let written = ram_hash(ram) == cut.ram_at_cut && block_diff(&own, &cut.block).is_none();
    let continued = run_on(s, cut.n, loaded, ram) == (cut.records, cut.final_ram);
    (written, continued)
}

/// The frozen save-state layout against the blocks the ported S-DSP wrote
/// (`snes-audio/state-fixtures`, every line). Every fixture loads and writes
/// back unchanged, and every block this `SDsp` writes loads losslessly
/// ([`check_cut`]). Running a stream from power-on to cut n gives the line's
/// RAM hash and writes the line's block, and the loaded block runs samples n
/// to the end to the line's record and final-RAM hashes, except exactly at
/// the cuts [`FIXTURE_RULE_CHANGES`] lists, where a rule now taken from the
/// documents changes the state or what follows.
#[test]
fn state_fixtures_load_and_write_back() {
    let dir = spec_dir();
    let mut cuts_checked = 0;
    let mut wrong = Vec::new();
    for file in with_ext("state-fixtures", "state") {
        let stem = file.file_stem().unwrap().to_str().unwrap().to_owned();
        let text = read(&file);
        let mut notes = text.lines().filter(|l| l.starts_with('#'));
        let from = notes
            .next()
            .and_then(|l| l.split("(from ").nth(1)?.strip_suffix(')'))
            .unwrap_or_else(|| panic!("{file:?}: no `(from <stream>)` header"));
        let whole = notes.next().unwrap();
        let [s] = &stream::parse(&read(&dir.join(from))).unwrap()[..] else {
            panic!("{from}: one stream")
        };
        let cuts: Vec<Cut> = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(parse_cut)
            .collect();
        let mut pending = cuts.iter().peekable();
        let (mut dsp, mut ram, mut h) = (SDsp::new(), Box::new(ZERO), Fnv::new());
        let (mut written, mut continued) = (Vec::new(), Vec::new());
        for i in 0..s.samples {
            stream::apply(s, i, &mut dsp, &mut ram);
            while let Some(cut) = pending.next_if(|c| c.n == i) {
                let (w, c) = check_cut(s, cut, &dsp, &ram);
                if !w {
                    written.push(cut.n);
                }
                if !c {
                    continued.push(cut.n);
                }
                cuts_checked += 1;
            }
            stream::sample(&mut dsp, &mut ram).hash(&mut h);
        }
        assert!(pending.next().is_none(), "{file:?}: cuts out of order");
        let got = format!("# whole {} {:016x} {:016x}", s.name, h.0, ram_hash(&ram));
        let want = FIXTURE_RULE_CHANGES.iter().find(|e| e.0 == stem);
        let have = (got != whole, &written[..], &continued[..]);
        let listed = want.map_or((false, &[][..], &[][..]), |e| (e.1, e.2, e.3));
        if have != listed {
            wrong.push(format!(
                "(\"{stem}\", {}, &{written:?}, &{continued:?}, &[...]), listed {listed:?}",
                have.0
            ));
        }
    }
    assert_eq!(cuts_checked, 364);
    for e in FIXTURE_RULE_CHANGES {
        assert!(
            !e.4.is_empty() && dir.join(format!("state-fixtures/{}.state", e.0)).exists(),
            "{}: a listed fixture must exist and name its items",
            e.0
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn stream_text_round_trips() {
    for seed in 0..20 {
        let s = fuzz::stream(seed);
        assert_eq!(stream::parse(&s.to_text()), Ok(vec![s]));
    }
    let bad = "stream a 8\nreg 5 4c 01\nreg 4 4c 01\n";
    assert!(stream::parse(bad).is_err(), "decreasing sample index");
    assert!(
        stream::parse("stream a 8\nreg 8 4c 01\n").is_err(),
        "past the end"
    );
}

/// The fuzzer reaches every BRR filter × shift and end/loop form, both
/// envelope kinds and all four GAIN modes, every noise rate and EDL, the
/// echo, modulation and noise enables, soft reset, ENDX writes and the
/// read-only mirror.
#[test]
fn fuzzer_covers_every_mode() {
    let mut headers = HashSet::new();
    let mut rng = fuzz::Rng(1);
    for _ in 0..2000 {
        let brr = fuzz::brr_source(&mut rng);
        headers.extend(brr.chunks(9).map(|b| b[0]));
    }
    for filter_shift in 0..64u8 {
        let (shift, filter) = (filter_shift >> 2, filter_shift & 3);
        assert!(
            headers
                .iter()
                .any(|h| h >> 4 == shift && h >> 2 & 3 == filter),
            "BRR shift {shift} filter {filter}"
        );
    }
    assert!(headers.iter().any(|h| h & 3 == 3) && headers.iter().any(|h| h & 3 == 1));

    let mut writes = HashSet::new();
    for seed in 0..300 {
        for e in fuzz::stream(seed).events {
            if let Item::Reg { reg, val } = e.item {
                writes.insert((reg, val));
            }
        }
    }
    let any = |f: &dyn Fn(u8, u8) -> bool| writes.iter().any(|&(r, v)| f(r, v));
    for rate in 0..32 {
        assert!(
            any(&|r, v| r == 0x6C && v & 0x1F == rate),
            "noise rate {rate}"
        );
    }
    for size in 0..16 {
        assert!(any(&|r, v| r == 0x7D && v & 0x0F == size), "EDL {size}");
    }
    // 0: direct; 4-7: GAIN bit 7 with mode bits 6-5.
    let gain_mode = |v: u8| if v & 0x80 == 0 { 0 } else { 4 + (v >> 5 & 3) };
    for mode in [0, 4, 5, 6, 7] {
        assert!(
            any(&|r, v| r < 0x80 && r & 0x0F == 7 && gain_mode(v) == mode),
            "GAIN mode {mode}"
        );
    }
    assert!(
        any(&|r, v| r < 0x80 && r & 0x0F == 5 && v & 0x80 != 0),
        "ADSR"
    );
    assert!(
        any(&|r, v| r < 0x80 && r & 0x0F == 5 && v & 0x80 == 0),
        "GAIN"
    );
    assert!(any(&|r, v| r == 0x4C && v != 0), "KON");
    assert!(any(&|r, v| r == 0x5C && v != 0), "KOF");
    assert!(any(&|r, v| r == 0x2D && v & 0xFE != 0), "PMON");
    assert!(any(&|r, v| r == 0x3D && v != 0), "NON");
    assert!(any(&|r, v| r == 0x4D && v != 0), "EON");
    assert!(any(&|r, v| r == 0x0D && v != 0), "EFB");
    assert!(any(&|r, v| r == 0x6C && v & 0x80 != 0), "soft reset");
    assert!(any(&|r, _| r == 0x7C), "ENDX write");
    assert!(any(&|r, _| r >= 0x80), "mirror");
}
