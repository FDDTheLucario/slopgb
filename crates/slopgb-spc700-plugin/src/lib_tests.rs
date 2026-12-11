// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Native tests for the SPC700 + S-DSP coprocessor wrapper. These drive the
//! Coprocessor logic directly (target-independent); the wasm-crossing proof is
//! `slopgb-plugin-host`'s `spc700_roundtrip`.

use super::*;

/// Clocking the coprocessor runs the real SPC700 IPL ROM, which emits the
/// documented `$AA`/`$BB` boot handshake on comm ports 0/1 — proof the CPU
/// executes real code through the Coprocessor interface.
#[test]
fn ipl_boot_emits_aa_bb() {
    let mut cop = Spc700Cop::new();
    let reached = cop.run_until(60_000);
    assert!(reached >= 60_000, "run_until clocks to the target");
    assert_eq!(cop.port_read(0), 0xAA, "IPL handshake byte 0");
    assert_eq!(cop.port_read(1), 0xBB, "IPL handshake byte 1");
}

/// The S-DSP is clocked one sample per 32 SPC cycles; the observability ports
/// report a sample count consistent with the cycles run.
#[test]
fn dsp_synthesizes_while_clocked() {
    let mut cop = Spc700Cop::new();
    let reached = cop.run_until(60_000);
    let samples = u64::from(cop.port_read(4)) | (u64::from(cop.port_read(5)) << 8);
    assert!(samples > 0, "the DSP produced samples");
    assert!(
        (reached / u64::from(DSP_PERIOD)).abs_diff(samples) <= 2,
        "sample count ~= cycles/32 (reached={reached}, samples={samples})"
    );
}

/// Reset returns to the power-on IPL state and clears the counters.
#[test]
fn reset_returns_to_power_on() {
    let mut cop = Spc700Cop::new();
    cop.run_until(60_000);
    cop.reset();
    assert_eq!(cop.cycles, 0);
    assert_eq!(cop.port_read(4), 0, "sample count cleared");
    // The IPL comes back up on a fresh clock window.
    cop.run_until(60_000);
    assert_eq!(cop.port_read(0), 0xAA);
}

/// FNV-1a, 64-bit, as the fixtures hash.
fn fnv(bytes: impl IntoIterator<Item = u8>) -> String {
    let h = bytes.into_iter().fold(0xCBF2_9CE4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    });
    format!("{h:016x}")
}

/// Plugin blobs as earlier slopgb versions saved them (the SPC700 state, the
/// frozen S-DSP block at byte 65 717, the host's counters:
/// `docs/rederivation/snes-audio.md`, "Frozen save-state layout"; fixtures in
/// `snes-audio/state-fixtures/plugin.blobs`). Each loads into a power-on
/// plugin at the cycle it was cut, saves back unchanged, and runs on to the
/// recorded PCM (every pair drained after the load, L then R, little-endian)
/// and the recorded RAM, except exactly the blobs [`RULE_CHANGED`] lists,
/// which must differ in both.
#[test]
fn old_save_state_blobs_load_and_run_on() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/rederivation/snes-audio/state-fixtures/plugin.blobs");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let mut blobs = 0;
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split_ascii_whitespace().collect();
        let [name, _target, reached, end, pcm, ram, hex] = f[..] else {
            panic!("blob line: {}", &line[..line.len().min(80)])
        };
        let blob: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        assert_eq!(blob.len(), 66_565, "{name}");
        let mut cop = Spc700Cop::new();
        cop.load_state(&blob);
        assert_eq!(cop.cycles.to_string(), reached, "{name}: cycle");
        assert!(cop.save_state() == blob, "{name}: saved back unchanged");
        cop.run_until(end.parse().unwrap());
        let drained = cop.drain_pcm();
        let got_pcm = fnv(drained
            .iter()
            .flat_map(|&(l, r)| [l.to_le_bytes(), r.to_le_bytes()])
            .flatten());
        let got_ram = fnv(cop.read_ram(0, 0x1_0000));
        let listed = RULE_CHANGED.iter().any(|x| x.0 == name);
        assert_eq!(
            (got_pcm != pcm, got_ram != ram),
            (listed, listed),
            "{name}: PCM and RAM from the cut against the recorded ones (listed in RULE_CHANGED: {listed})"
        );
        blobs += 1;
    }
    assert_eq!(blobs, 3);
}

/// The blobs whose run on differs from the recorded one by design: their
/// echo hits rules now taken from the documents over the ported DSP
/// (`docs/rederivation/snes-audio.md`, "Six rules to the documents"), each
/// listed item alone enough to change both the PCM and the RAM: SNES-9
/// (the echo store clears bit 0) and SNES-10 (the FIR on 15-bit words).
const RULE_CHANGED: &[(&str, &[&str])] = &[
    ("plugin-voice-a", &["SNES-9", "SNES-10"]),
    ("plugin-voice-b", &["SNES-9", "SNES-10"]),
];

/// A SNES-side port write lands in the APU input latch the SPC700 reads.
#[test]
fn snes_port_write_reaches_the_apu() {
    let mut cop = Spc700Cop::new();
    cop.port_write(2, 0x5A);
    // The APU-side input latch for port 2 now holds the written value.
    assert_eq!(cop.spc.apu_port_in(2), 0x5A);
    // Out-of-range writes/reads are inert.
    cop.port_write(9, 0xFF);
    assert_eq!(cop.port_read(9), 0);
}
