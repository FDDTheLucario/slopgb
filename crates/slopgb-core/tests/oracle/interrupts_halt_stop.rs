// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The oracle cases the interrupts / HALT / STOP de-bias changes
//! (`docs/rederivation/interrupts-halt-stop.md`, "De-bias: ROM-source
//! analysis"). `oracle_irq_halt_stop`, `oracle_irq_fuzz` and
//! `oracle_oam_dma_fuzz` run every case
//! through [`check`]: a case [`EXEMPT`] lists must differ from the oracle in
//! its item's way only, and must still differ.

use super::*;

/// The de-bias item an exempt case differs by.
#[derive(Clone, Copy)]
enum Item {
    /// De-bias 1: HALT entry is decided at its prefetch `P`'s sample for
    /// every source ([`entry_step`]).
    HaltEntry,
    /// De-bias 12: an immediate speed switch leaves the APU grid in place,
    /// so the frames differ only in their audio hash ([`audio_only`]).
    ApuGrid,
}

use Item::{ApuGrid, HaltEntry};

/// Every model of [`trace::MODELS`].
const ALL: &[&str] = &["dmg0", "dmg", "mgb", "sgb", "sgb2", "cgb", "cgbe", "agb"];

/// The exempt cases: the ROM (a path suffix; the fuzz ROMs by file name),
/// its models and its item, as the plan's "Oracle differential" lines list
/// them under items 1 and 12.
const EXEMPT: &[(&str, &[&str], Item)] = &[
    // 1: the mode-0 rise inside `P`, one frame's step hash (and M-cycle
    // hash with IME set).
    (
        "halt/late_m0int_halt_m0stat_scx2_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0int_halt_m0stat_scx2_3b_dmg08_cgb04c_out2.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0int_halt_m0stat_scx3_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0int_halt_m0stat_scx3_3b_dmg08_out0_cgb04c_out2.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0int_halt_m0stat_scx3_3c_dmg08_cgb04c_out2.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0irq_halt_dec_scx2_2_dmg08_cgb04c_out6.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0irq_halt_dec_scx3_2_dmg08_cgb04c_out6.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx2_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx2_3b_dmg08_cgb04c_out2.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx3_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        HaltEntry,
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx3_3b_dmg08_cgb04c_out2.gbc",
        ALL,
        HaltEntry,
    ),
    // 1: the age `halt-m0-interrupt` rows: the mode-0 rise inside `P`.
    ("halt/halt-m0-interrupt-dmgC-cgbBCE.gb", ALL, HaltEntry),
    // 1: fuzz seeds 1 and 10, a mode-0 or timer rise inside `P`.
    ("irq_seed1_0.gbc", ALL, HaltEntry),
    ("irq_seed1_1.gbc", ALL, HaltEntry),
    ("irq_seed10_0.gbc", ALL, HaltEntry),
    // 12: the immediate switches of `spsw-interrupts` and fuzz seeds 3, 12
    // and 13 with CGB features on.
    (
        "speed-switch/caution/spsw-interrupts-cgbBC.gb",
        CGB_FAMILY,
        ApuGrid,
    ),
    (
        "speed-switch/caution/spsw-interrupts-cgbE.gb",
        CGB_FAMILY,
        ApuGrid,
    ),
    ("irq_seed3_1.gbc", CGB_FAMILY, ApuGrid),
    ("irq_seed12_1.gbc", CGB_FAMILY, ApuGrid),
    ("irq_seed13_1.gbc", CGB_FAMILY, ApuGrid),
    // 12: the OAM DMA fuzz's `KEY1 ; stop` rounds, taken with the timer
    // flag set (IE = timer), on the CGB family: only the audio hash differs.
    ("oamdma_seed1.gbc", CGB_FAMILY, ApuGrid),
    ("oamdma_seed5.gbc", &["cgbe", "agb"], ApuGrid),
    ("oamdma_seed8.gbc", &["cgb"], ApuGrid),
    ("oamdma_seed9.gbc", CGB_FAMILY, ApuGrid),
    ("oamdma_seed10.gbc", CGB_FAMILY, ApuGrid),
    ("oamdma_seed12.gbc", CGB_FAMILY, ApuGrid),
    ("oamdma_seed13.gbc", CGB_FAMILY, ApuGrid),
    ("oamdma_seed15.gbc", CGB_FAMILY, ApuGrid),
];

/// [`compare_frames`] over `frames` frames, or the exempt check of the item
/// [`EXEMPT`] lists `rom` on `model` under.
pub(super) fn check(rom: &Path, model: &str, frames: u32) -> Result<(), String> {
    let item = EXEMPT
        .iter()
        .find(|(path, models, _)| rom.ends_with(path) && models.contains(&model))
        .map(|e| e.2);
    match item {
        None => compare_frames(rom, model, frames),
        Some(ApuGrid) => exempt_case(rom, model, frames, audio_only),
        Some(HaltEntry) => halt_entry(rom, model, frames),
    }
}

/// Every differing line an `F` line whose only differing field is `au=`.
fn audio_only(diffs: &[(String, String)]) -> bool {
    !diffs.is_empty()
        && diffs.iter().all(|(a, b)| {
            a.starts_with("F ")
                && b.starts_with("F ")
                && a.split(' ').count() == b.split(' ').count()
                && a.split(' ')
                    .zip(b.split(' '))
                    .all(|(x, y)| x == y || (x.starts_with("au=") && y.starts_with("au=")))
        })
}

/// De-bias 1's case: each difference from the oracle, first to last, is one
/// [`entry_step`] accepts, and the comparison resumes from the oracle's
/// state just after it ([`resume_after`]) to the case's last frame.
fn halt_entry(rom: &Path, model: &str, frames: u32) -> Result<(), String> {
    let (mut at, mut seen, mut dumps) = (None, 0, Dumps::default());
    loop {
        let saved = at.map(|t| oracle_from(rom, model, t, frames)).transpose()?;
        let state = saved.as_ref().map(|s| &s.state[..]);
        // From a save, the frames left: the cut frame's rest, then the others.
        let left = saved
            .as_ref()
            .map_or(frames, |s| (frames + 1).saturating_sub(s.before));
        if left == 0 {
            break;
        }
        let theirs = match &saved {
            None => oracle_trace(rom, model, frames, &[])?,
            Some(s) => s
                .lines
                .get(..=left as usize)
                .ok_or("the oracle's run from the save is short")?
                .to_vec(),
        };
        let ours = local_trace(rom, model, run_of(left, None), state)?.lines;
        let Some(i) = first_diff(&ours, &theirs) else {
            break;
        };
        let frame = ours[..i].iter().filter(|l| l.starts_with("F ")).count() as u32;
        let ours = local_trace(rom, model, run_of(frame + 1, Some(frame)), state)?.lines;
        let theirs = match &saved {
            None => dumps.natural(rom, model, frame)?.to_vec(),
            Some(s) => s.dump(rom, model, frame, &mut dumps)?,
        };
        let loaded = at.map_or(String::new(), |t| format!("from the state at {t}: "));
        let Some(end) = entry_step(&ours, &theirs) else {
            let j = first_diff(&ours, &theirs).unwrap_or(0);
            return Err(format!(
                "{loaded}frame {frame}: not a HALT entry difference: {}",
                describe(&ours, &theirs, j)
            ));
        };
        eprintln!(
            "{} [{model}]: {loaded}frame {frame}: HALT entry difference exempt",
            rom.display()
        );
        let resume = resume_after(&theirs, end);
        if at.is_some_and(|t| t >= resume) {
            return Err(format!("{loaded}no resync past T-cycle {resume}"));
        }
        at = Some(resume);
        seen += 1;
    }
    if seen == 0 {
        return Err("exempt but matches the oracle: drop the exemption".to_owned());
    }
    Ok(())
}

/// The first differing step of two dumps when it is De-bias 1's, as the
/// T-cycle the oracle's run ends the difference on. A rise inside HALT's
/// prefetch `P` is seen here by `P`'s own sample, where the oracle missed it.
/// The differing step is the HALT's own (its opcode read last), or the one
/// after it:
///
/// - The HALT is entered, the decision pending: its step's state differs
///   only in the HALT flag (set here) and PC (equal, or with IME set one past
///   the oracle's, which rewound onto the HALT); the next step's M-cycles
///   differ at most where `P` read HALT + 1 and the oracle the HALT again
///   ([`prefetch_read`]), and the step after agrees.
/// - A rise that keeps the HALT from being entered (IME set): `P`'s step
///   dispatches here, the HALT's own address pushed, where the oracle stays
///   halted for that M-cycle and dispatches on its next step with HALT + 1
///   pushed. Both land with the same registers, SP and flags; PC may
///   differ, the oracle's dispatch choosing its vector an M-cycle later.
fn entry_step(ours: &[String], theirs: &[String]) -> Option<u64> {
    let (a, b) = (steps_of(ours), steps_of(theirs));
    let k = a.iter().zip(&b).position(|(x, y)| x != y)?;
    let ((sa, ma), (sb, mb)) = (&a[k], &b[k]);
    let (ra, rb) = (state_bytes(sa)?, state_bytes(sb)?);
    let pc = |r: &[u8]| u16::from_le_bytes([r[10], r[11]]);
    let sp = |r: &[u8]| u16::from_le_bytes([r[8], r[9]]);
    let halt_read = |m: &[&str], at: u16| {
        m.last()
            .is_some_and(|l| l.ends_with(&format!(" r {at:04X} 76")))
    };
    let (next_a, next_b) = (a.get(k + 1), b.get(k + 1)?);
    let entered = ra[14] == 1
        && rb[14] == 0
        && (0..17).all(|i| ra[i] == rb[i] || [10, 11, 14].contains(&i))
        && (pc(&ra) == pc(&rb) || pc(&ra) == pc(&rb).wrapping_add(1))
        && ma == mb
        && halt_read(ma, pc(&ra).wrapping_sub(1))
        && next_a.is_some_and(|(s, m)| {
            *s == next_b.0
                && m.len() == next_b.1.len()
                && m.iter()
                    .zip(&next_b.1)
                    .all(|(x, y)| x == y || prefetch_read(x, y))
        })
        && a.get(k + 2) == b.get(k + 2);
    if entered {
        return Some(step_cycles(next_b.0));
    }
    let halt = pc(&rb).wrapping_sub(1);
    let rn = state_bytes(next_b.0)?;
    let push = |m: &[&str], ret: u16| {
        let [lo, hi] = ret.to_le_bytes();
        let s = sp(&rb);
        let wrote = |addr: u16, v: u8| {
            m.iter()
                .any(|l| l.ends_with(&format!(" w {addr:04X} {v:02X}")))
        };
        wrote(s.wrapping_sub(1), hi) && wrote(s.wrapping_sub(2), lo)
    };
    let dispatched = k > 0
        && halt_read(&b[k - 1].1, halt)
        && rb[14] == 1
        && rb[12] == 1
        && ra[14] == 0
        && ra[..10] == rn[..10]
        && ra[12..17] == rn[12..17]
        && mb.len() == 1
        && ma.first() == mb.first()
        && push(ma, halt)
        && push(&next_b.1, halt.wrapping_add(1));
    dispatched.then(|| step_cycles(next_b.0))
}

/// An `S` line's 25 bytes.
fn state_bytes(s: &str) -> Option<Vec<u8>> {
    let hex = s.strip_prefix("S ")?;
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()
        .filter(|r| r.len() == 25)
}

/// `ours` reads HALT + 1 where the oracle's `theirs` reads the HALT opcode
/// at the address before, with the same register reads.
fn prefetch_read(ours: &str, theirs: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (ours.split(' ').collect(), theirs.split(' ').collect());
    let addr = |s: &str| u16::from_str_radix(s, 16).ok();
    a.len() == 5
        && b.len() == 5
        && a[..3] == b[..3]
        && a[2] == "r"
        && b[4] == "76"
        && addr(a[3])
            .zip(addr(b[3]))
            .is_some_and(|(x, y)| x == y.wrapping_add(1))
}

/// [`entry_step`] on dumps from the two shapes, and on each with its
/// distinguishing record changed.
#[test]
fn entry_step_takes_its_two_shapes_only() {
    let lines = |ls: &[&str]| ls.iter().map(|l| (*l).to_owned()).collect::<Vec<String>>();
    // `irq_seed10_0` on dmg, frame 0: the timer rises inside `P` of the HALT
    // at $02C1; here `P`'s step dispatches with $02C1 pushed, the oracle
    // halts and dispatches a step later with $02C2.
    let mut ours = lines(&[
        "S 05D0001300D8C05EFEFFC20201000100007C75000000000000",
        "M 4200E0D041FFF1FFFF0C r 02C1 76",
        "S 05D0001300D8C05EFCFF90000000000000A075000000000000",
        "M 42F9E4D041FFF1FFFF0C r 02C2 00",
        "M 42F9E4D041FFF1FFFF0C - 0000 00",
        "M 42F9E4D041FFF1FFFF0C - 0000 00",
        "M 42FAE4D041FFF1FFFF0C w FFFD 02",
        "M 42FAE4D041FFF1FFFF0C w FFFC C1",
        "M 42FAE0D041FFF1FFFF0C r 0050 C3",
    ]);
    let theirs = lines(&[
        "S 05D0001300D8C05EFEFFC20201000100007C75000000000000",
        "M 4200E0D041FFF1FFFF0C r 02C1 76",
        "S 05D0001300D8C05EFEFFC20201000100008075000000000000",
        "M 42F9E4D041FFF1FFFF0C r 02C2 00",
        "S 05D0001300D8C05EFCFF90000000000000A475000000000000",
        "M 42F9E4D041FFF1FFFF0C r 02C2 00",
        "M 42F9E4D041FFF1FFFF0C - 0000 00",
        "M 42FAE4D041FFF1FFFF0C - 0000 00",
        "M 42FAE4D041FFF1FFFF0C w FFFD 02",
        "M 42FAE4D041FFF1FFFF0C w FFFC C2",
        "M 42FAE0D041FFF1FFFF0C r 0050 C3",
    ]);
    assert_eq!(entry_step(&ours, &theirs), Some(0x75A4));
    ours[7] = "M 42FAE4D041FFF1FFFF0C w FFFC C2".to_owned();
    assert_eq!(entry_step(&ours, &theirs), None, "pushed past the HALT");
    // `irq_seed1_1` on dmg, frame 1: the mode-0 rise inside `P` of the HALT
    // at $034E, IME set; here the HALT is entered and `P` reads $034F, the
    // oracle rewinds onto the HALT and reads it again.
    let tail = [
        "M 3BFCE2F800FFF1FFFF0F - 0000 00",
        "S 07D0001300D8C256FAFF81000000000000743B010000000000",
    ];
    let mut ours = lines(&[
        "S 07D0001300D8C256FEFF4F030100010000403B010000000000",
        "M 3BFCE0FB00FFF1FFFF0F r 034E 76",
        "S 07D0001300D8C256FCFF80000000000000643B010000000000",
        "M 3BFCE2F800FFF1FFFF0F r 034F 00",
    ]);
    let mut theirs = lines(&[
        "S 07D0001300D8C256FEFF4E030100000000403B010000000000",
        "M 3BFCE0FB00FFF1FFFF0F r 034E 76",
        "S 07D0001300D8C256FCFF80000000000000643B010000000000",
        "M 3BFCE2F800FFF1FFFF0F r 034E 76",
    ]);
    ours.extend(lines(&tail));
    theirs.extend(lines(&tail));
    assert_eq!(entry_step(&ours, &theirs), Some(0x0001_3B64));
    ours[0] = "S 07D0001300D8C256FEFF4F030100000000403B010000000000".to_owned();
    assert_eq!(entry_step(&ours, &theirs), None, "not halted here");
}
