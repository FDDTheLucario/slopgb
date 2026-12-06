// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Run a real boot ROM to its hand-off and print where it leaves the LCD and
//! DIV, next to the direct post-boot install's values for the same cart —
//! the instrument behind "Post-boot LCD phase" in
//! `docs/hardware-state/ppu-timing.md`. The boot ROM is the hardware's own
//! program and CPU instruction timing is the trusted part of the machine, so
//! the position printed for `booted` is what `Model::post_boot_state` has to
//! reproduce for that cart's header.
//!
//! ```sh
//! cargo run -p slopgb-core --example probe_handoff -- <boot.bin> <rom> [dmg|cgb|cgbe|agb]
//! ```
//!
//! One line each for the booted machine and the direct install, taken when
//! the cart's first instruction is about to start: the scan position
//! (`line`, `dot`, and both as `frame_dots`), FF04 (`div`), the T-cycles
//! from there to FF04's next increment (`next_inc`, resolved to one
//! M-cycle), FF41, FF44 and the T-cycles run.
//!
//! `SLOPGB_HANDOFF_TRACE=<n>` also prints every instruction of the last `n`
//! T-cycles of the boot ROM: `t pc opcode operand line dot`, the scan
//! position being the one its first M-cycle starts on.

use slopgb_core::{GameBoy, Model};

/// T-cycles until FF04 next changes, and the FF04 value now. Stepped over
/// WRAM at `$C000`, which no boot ROM writes and this core fills with `$00`
/// (a `nop` sled), so the count resolves one M-cycle.
fn div_phase(gb: &GameBoy) -> (u64, u8) {
    let mut gb = gb.clone();
    gb.debug_set_pc(0xC000);
    let (div, start) = (gb.debug_read(0xFF04), gb.cycles());
    while gb.debug_read(0xFF04) == div {
        gb.step();
    }
    (gb.cycles() - start, div)
}

fn report(tag: &str, gb: &GameBoy) {
    let (line, dot) = gb.ppu_scan_pos();
    let (next_inc, div) = div_phase(gb);
    println!(
        "{tag}: line={line} dot={dot} frame_dots={} div={div:02X} next_inc={next_inc} \
         stat={:02X} ly={:02X} cycles={}",
        u32::from(line) * 456 + u32::from(dot),
        gb.debug_read(0xFF41),
        gb.debug_read(0xFF44),
        gb.cycles(),
    );
}

/// Step `gb` through its boot ROM, printing the instructions that start
/// within `tail` T-cycles of `end`.
fn run_boot(gb: &mut GameBoy, tail: u64, end: u64) {
    while gb.boot_active() {
        if gb.cycles() + tail >= end {
            let pc = gb.cpu_regs().pc;
            let (line, dot) = gb.ppu_scan_pos();
            println!(
                "{} {pc:04X} {:02X} {:02X} {line} {dot}",
                gb.cycles(),
                gb.debug_read(pc),
                gb.debug_read(pc.wrapping_add(1)),
            );
        }
        gb.step();
        assert!(gb.cycles() < 200_000_000, "boot ROM never handed off");
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let usage = "usage: probe_handoff <boot.bin> <rom> [dmg|cgb|cgbe|agb]";
    let boot = std::fs::read(args.next().expect(usage)).expect("read boot ROM");
    let rom = std::fs::read(args.next().expect(usage)).expect("read rom");
    let model = match args.next().as_deref() {
        Some("dmg") => Model::Dmg,
        Some("cgbe") => Model::CgbE,
        Some("agb") => Model::Agb,
        _ => Model::Cgb,
    };
    let mut gb = GameBoy::new_with_boot(model, rom.clone(), boot).expect("load rom");
    assert!(gb.boot_active(), "boot ROM size does not fit the model");
    let tail: u64 = std::env::var("SLOPGB_HANDOFF_TRACE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let end = if tail == 0 {
        u64::MAX
    } else {
        let mut dry = gb.clone();
        run_boot(&mut dry, 0, u64::MAX);
        dry.cycles()
    };
    run_boot(&mut gb, tail, end);
    report("booted", &gb);
    report("direct", &GameBoy::new(model, rom).expect("load rom"));
}
