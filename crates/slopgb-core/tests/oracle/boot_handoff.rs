// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The hand-off where this tree follows the dumped boot ROMs and the oracle
//! does not (`docs/rederivation/final-debias.md`, BOOT-4, BOOT-5, BOOT-6):
//! a DMG0 hands off 80 dots earlier on the LCD; an SGB or SGB2 at line 153
//! dot 136 plus the header's send phase, DIV moved by the same phase
//! (`sgb_send_phase` in `interconnect.rs`), where the oracle took the DMG's
//! position and four T-cycles per zero bit; a DMG or MGB whose accepted
//! header's checksum ends in 0 with F from the boot ROM's last `add`
//! (`dmg_boot_flags` in `interconnect/boot.rs`). For those cases both sides
//! run from the oracle's state after its first step: from there the oracle's
//! frames end where its frames from power-on end, so frame N is frame N on
//! both. Our own first step must land where the oracle's does but for exactly
//! that hand-off ([`check_hand_off`]), and must differ, so the exemption
//! fails once a case stops differing.

use super::*;

/// How our hand-off differs from the oracle's: DIV T-cycles and LCD dots we
/// are ahead (mod their periods), and the F we hand off where the oracle's
/// table gives `$B0`.
#[derive(Debug, PartialEq)]
pub(super) struct Shift {
    div: u16,
    lcd: u32,
    f: Option<u8>,
}

/// Dots in a frame.
const FRAME_DOTS: u32 = 70224;

/// The [`Shift`] of `rom` on `model`, from the mechanisms; `None` where the
/// hand-offs agree.
pub(super) fn hand_off_shift(rom: &[u8], model: &str) -> Option<Shift> {
    let lcd = |ours: u32, oracle: u32| (ours + FRAME_DOTS - oracle) % FRAME_DOTS;
    match model {
        "dmg0" => Some(Shift {
            div: 0,
            lcd: lcd(66_212, 66_292),
            f: None,
        }),
        "sgb" | "sgb2" => {
            let zeros = sgb_zero_bits(rom);
            let phase = (zeros + 4) % 8;
            let ours = 0xD840 + 4 * phase as u16;
            let oracle = 0xD170_u16.wrapping_add(4 * zeros as u16);
            Some(Shift {
                div: ours.wrapping_sub(oracle),
                lcd: lcd(69_904 + 4 * phase, 70_164),
                f: None,
            })
        }
        "dmg" | "mgb" => {
            let byte = |a: usize| rom.get(a).copied().unwrap_or(0);
            let sum = (0x0134..=0x014C).fold(0u8, |x, a| x.wrapping_sub(byte(a)).wrapping_sub(1));
            let checksum = byte(0x014D);
            let f = 0x80
                | if checksum & 0x0F == 0 { 0 } else { 0x20 }
                | if checksum == 0 { 0 } else { 0x10 };
            (sum == checksum && f != 0xB0).then_some(Shift {
                div: 0,
                lcd: 0,
                f: Some(f),
            })
        }
        _ => None,
    }
}

/// Zero bits in the six packets the SGB boot ROM sends: a command byte, the
/// 14 header bytes from `$0104 + 14 × packet` (`$00` from `$0150`) and their
/// sum.
fn sgb_zero_bits(rom: &[u8]) -> u32 {
    (0..6)
        .map(|p| {
            let bytes: Vec<u8> = (0..14)
                .map(|i| 0x104 + 14 * p + i)
                .map(|a| {
                    if a < 0x150 {
                        rom.get(a).copied().unwrap_or(0)
                    } else {
                        0
                    }
                })
                .collect();
            let sum = bytes.iter().fold(0u8, |s, b| s.wrapping_add(*b));
            let cmd = 0xF1 + 2 * p as u8;
            bytes.iter().map(|b| b.count_zeros()).sum::<u32>()
                + cmd.count_zeros()
                + sum.count_zeros()
        })
        .sum()
}

/// The oracle's run of `rom` on `model` with `extra` (no `--save-at`) from
/// its state after the first step: the header, then the lines after its
/// `save` line, with that state and the T-cycle it saved at.
fn oracle_after_first_step(
    rom: &Path,
    model: &str,
    frames: u32,
    extra: &[&str],
) -> Result<(Vec<String>, Vec<u8>, u64), String> {
    static STATES: AtomicUsize = AtomicUsize::new(0);
    let file = std::env::temp_dir().join(format!(
        "slopgb-handoff-{}-{}.state",
        std::process::id(),
        STATES.fetch_add(1, Ordering::Relaxed)
    ));
    let file_arg = file.to_string_lossy().into_owned();
    let args: Vec<&str> = extra
        .iter()
        .copied()
        .chain(["--save-at", "0", &file_arg])
        .collect();
    let lines = oracle_run(rom, model, frames, &args)?;
    let state = std::fs::read(&file).map_err(|e| format!("{file_arg}: {e}"));
    let _ = std::fs::remove_file(&file);
    let save = lines
        .iter()
        .position(|l| l.starts_with("save "))
        .ok_or("the oracle printed no save line")?;
    let at = lines[save][5..].parse().map_err(|_| "a bad save line")?;
    let mut after = vec![lines[0].clone()];
    after.extend_from_slice(&lines[save + 1..]);
    Ok((after, state?, at))
}

/// [`oracle_trace`] for a case whose hand-off moved: its run from the state
/// after the first step. A `--dump` of frame `k` of that run is built from the
/// oracle's dumps from power-on, as [`Saved::dump`] builds one: the steps
/// ending inside the frame's T-cycles (with the LCD off a frame ends a
/// fixed count of T-cycles after it starts, so the frames from the save are
/// not the frames from power-on).
pub(super) fn oracle_after_hand_off(
    rom: &Path,
    model: &str,
    frames: u32,
    extra: &[&str],
) -> Result<Vec<String>, String> {
    let Some(d) = extra.iter().position(|a| *a == "--dump") else {
        return Ok(oracle_after_first_step(rom, model, frames, extra)?.0);
    };
    let k: usize = extra
        .get(d + 1)
        .and_then(|k| k.parse().ok())
        .ok_or("a bad --dump")?;
    let rest: Vec<&str> = extra
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != d && *i != d + 1)
        .map(|(_, a)| *a)
        .collect();
    let (after, _, at) = oracle_after_first_step(rom, model, frames, &rest)?;
    let f_lines: Vec<&String> = after.iter().filter(|l| l.starts_with("F ")).collect();
    let end = frame_cycles(f_lines.get(k).ok_or("fewer frames after the first step")?);
    let start = k.checked_sub(1).map_or(at, |p| frame_cycles(f_lines[p]));
    // The power-on frames that overlap (start, end], each dumped.
    let natural = oracle_run(rom, model, frames + 1, &rest)?;
    let ends = frame_ends(&natural);
    let mut steps = Vec::new();
    for (j, &e) in ends.iter().enumerate() {
        let s = j.checked_sub(1).map_or(0, |p| ends[p]);
        if e <= start || s >= end {
            continue;
        }
        let mut keep = false;
        for l in oracle_run(
            rom,
            model,
            j as u32 + 2,
            &[&rest[..], &["--dump", &j.to_string()]].concat(),
        )? {
            if l.starts_with("S ") {
                keep = (start + 1..=end).contains(&step_cycles(&l));
            }
            if keep && (l.starts_with("S ") || l.starts_with("M ")) {
                steps.push(l);
            }
        }
    }
    let mut out = vec![after[0].clone()];
    for (i, f) in f_lines.iter().enumerate() {
        if i == k {
            out.append(&mut steps);
        }
        out.push((*f).clone());
    }
    Ok(out)
}

/// Whether `rom`'s hand-off on `model` moved against the oracle's.
pub(super) fn hand_off_moved(rom: &Path, model: &str) -> Result<bool, String> {
    let bytes = std::fs::read(rom).map_err(|e| e.to_string())?;
    Ok(hand_off_shift(&bytes, model).is_some())
}

/// Our machine for `rom` on `model` (`power_on`) loaded with the oracle's
/// state after its first step, once our own first step is checked to land
/// there but for exactly [`hand_off_shift`].
pub(super) fn after_hand_off(
    rom: &Path,
    model: &str,
    mut power_on: GameBoy,
) -> Result<GameBoy, String> {
    let bytes = std::fs::read(rom).map_err(|e| e.to_string())?;
    let want = hand_off_shift(&bytes, model).ok_or("no hand-off shift")?;
    let (_, state, at) = oracle_after_first_step(rom, model, 1, &[])?;
    let mut theirs = power_on.clone();
    theirs
        .load_state(&state)
        .map_err(|e| format!("loading the oracle's state: {e:?}"))?;
    power_on.step();
    if power_on.cycles() != at {
        return Err(format!(
            "our first step ends at {}, the oracle's at {at}",
            power_on.cycles()
        ));
    }
    check_hand_off(&power_on, &theirs, &want)?;
    Ok(theirs)
}

/// `ours` and `theirs` agree but for `want`: DIV and the LCD position ahead
/// by its amounts, F as it says, the rest of the registers, VRAM, OAM, WRAM,
/// HRAM, IE and the I/O page (but for DIV, STAT and LY, which follow the two
/// shifts) equal.
pub(super) fn check_hand_off(ours: &GameBoy, theirs: &GameBoy, want: &Shift) -> Result<(), String> {
    let pos = |gb: &GameBoy| {
        let (ly, dot) = gb.ppu_scan_pos();
        u32::from(ly) * 456 + u32::from(dot)
    };
    let (a, b) = (ours.cpu_regs(), theirs.cpu_regs());
    let got = Shift {
        div: div_counter(ours).wrapping_sub(div_counter(theirs)),
        lcd: (pos(ours) + FRAME_DOTS - pos(theirs)) % FRAME_DOTS,
        f: (a.f() != b.f()).then_some(a.f()),
    };
    if got != *want {
        return Err(format!("the hand-off moved by {got:?}, not by {want:?}"));
    }
    let regs = |r: &slopgb_core::Registers| (r.a, r.bc(), r.de(), r.hl(), r.sp, r.pc);
    let mem = |gb: &GameBoy| {
        let io = (0xFF00..=0xFF7F).filter(|a| !matches!(a, 0xFF04 | 0xFF41 | 0xFF44));
        let ram = (0xC000..=0xDFFF).chain(0xFF80..=0xFFFF).chain(io);
        let bytes: Vec<u8> = ram.map(|a| gb.debug_read(a)).collect();
        (bytes, gb.vram().to_vec(), gb.oam().to_vec())
    };
    if regs(&a) != regs(&b) || mem(ours) != mem(theirs) {
        return Err("the hand-off differs beyond DIV, the LCD position and F".to_owned());
    }
    Ok(())
}

/// The internal DIV counter to one M-cycle: FF04 and the T-cycles to its
/// next increment, stepped over a `nop` sled written to WRAM.
fn div_counter(gb: &GameBoy) -> u16 {
    let mut gb = gb.clone();
    for addr in 0xC000..0xC100 {
        gb.debug_write(addr, 0x00);
    }
    gb.debug_set_pc(0xC000);
    let (div, start) = (gb.debug_read(0xFF04), gb.cycles());
    while gb.debug_read(0xFF04) == div {
        gb.step();
    }
    (u16::from(div) << 8) | (256 - (gb.cycles() - start)) as u16
}

#[test]
fn the_hand_off_shifts_follow_the_boot_roms() {
    let mut rom = vec![0u8; 0x8000];
    // All-zero header: 731 zero bits, send phase 7; DIV $D85C against the
    // oracle's $D170 + 4 × 731 = $DCDC; LCD 69932 against 70164.
    let sgb = hand_off_shift(&rom, "sgb").unwrap();
    assert_eq!(
        (sgb.div, sgb.lcd, sgb.f),
        (0xD85C_u16.wrapping_sub(0xDCDC), FRAME_DOTS - 232, None)
    );
    assert_eq!(hand_off_shift(&rom, "dmg0").unwrap().lcd, FRAME_DOTS - 80);
    // A DMG header the boot ROM rejects, then one it accepts with checksum $10.
    assert_eq!(hand_off_shift(&rom, "dmg"), None);
    rom[0x0134] = 0xD7;
    rom[0x014D] = 0x10;
    assert_eq!(hand_off_shift(&rom, "mgb").unwrap().f, Some(0x90));
    rom[0x0134] = 0xD6;
    rom[0x014D] = 0x11;
    assert_eq!(
        hand_off_shift(&rom, "dmg"),
        None,
        "checksum $11: $B0 as in the table"
    );
    assert_eq!(hand_off_shift(&rom, "cgb"), None);
}
