// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The oracle cases the interrupts / HALT / STOP de-bias changes
//! (`docs/rederivation/interrupts-halt-stop.md`, "De-bias: ROM-source
//! analysis"). `oracle_irq_halt_stop`, `oracle_irq_fuzz` and
//! `oracle_oam_dma_fuzz` run every case through [`check`]: a case [`EXEMPT`]
//! lists must differ from the oracle in its items' ways only, and must show
//! every item it lists.

use super::*;

/// The de-bias item an exempt case differs by.
#[derive(Clone, Copy, PartialEq)]
enum Item {
    /// De-bias 1: HALT entry is decided at its prefetch `P`'s sample for
    /// every source ([`entry_step`]).
    HaltEntry,
    /// De-bias 12: an immediate speed switch leaves the APU grid in place,
    /// so the frames differ only in their audio hash ([`audio_only`]).
    ApuGrid,
    /// The OAM DMA plan's de-bias item 7 ([`oam_dma_exempt`]): the frame's
    /// `oam=` hash. Added to a case by that predicate, never listed.
    OamDma,
}

use Item::{ApuGrid, HaltEntry, OamDma};

/// Every model of [`trace::MODELS`].
const ALL: &[&str] = &["dmg0", "dmg", "mgb", "sgb", "sgb2", "cgb", "cgbe", "agb"];

/// The models of the DMG family.
const DMG_FAMILY: &[&str] = &["dmg0", "dmg", "mgb", "sgb", "sgb2"];

/// The exempt cases: the ROM (a path suffix; the fuzz ROMs by file name),
/// its models and every item it shows, as the plan's "Oracle differential"
/// lines list them under items 1 and 12.
const EXEMPT: &[(&str, &[&str], &[Item])] = &[
    // 1: the mode-0 rise inside `P`, one frame's step hash (and M-cycle
    // hash with IME set).
    (
        "halt/late_m0int_halt_m0stat_scx2_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0int_halt_m0stat_scx2_3b_dmg08_cgb04c_out2.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0int_halt_m0stat_scx3_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0int_halt_m0stat_scx3_3b_dmg08_out0_cgb04c_out2.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0int_halt_m0stat_scx3_3c_dmg08_cgb04c_out2.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0irq_halt_dec_scx2_2_dmg08_cgb04c_out6.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0irq_halt_dec_scx3_2_dmg08_cgb04c_out6.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx2_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx2_3b_dmg08_cgb04c_out2.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx3_3a_dmg08_cgb04c_out0.gbc",
        ALL,
        &[HaltEntry],
    ),
    (
        "halt/late_m0irq_halt_m0stat_scx3_3b_dmg08_cgb04c_out2.gbc",
        ALL,
        &[HaltEntry],
    ),
    // 1: the age `halt-m0-interrupt` rows: the mode-0 rise inside `P`.
    ("halt/halt-m0-interrupt-dmgC-cgbBCE.gb", ALL, &[HaltEntry]),
    // 1: fuzz seeds 1 and 10, a mode-0 or timer rise inside `P`.
    ("irq_seed1_0.gbc", ALL, &[HaltEntry]),
    ("irq_seed1_1.gbc", ALL, &[HaltEntry]),
    ("irq_seed10_0.gbc", ALL, &[HaltEntry]),
    // 12: the immediate switches of `spsw-interrupts` and fuzz seeds 3, 12
    // and 13 with CGB features on.
    (
        "speed-switch/caution/spsw-interrupts-cgbBC.gb",
        CGB_FAMILY,
        &[ApuGrid],
    ),
    (
        "speed-switch/caution/spsw-interrupts-cgbE.gb",
        CGB_FAMILY,
        &[ApuGrid],
    ),
    ("irq_seed3_1.gbc", CGB_FAMILY, &[ApuGrid]),
    ("irq_seed12_1.gbc", CGB_FAMILY, &[ApuGrid]),
    ("irq_seed13_1.gbc", CGB_FAMILY, &[ApuGrid]),
    // 12: the OAM DMA fuzz's `KEY1 ; stop` rounds, taken with the timer
    // flag set (IE = timer), on the CGB family: only the audio hash differs.
    ("oamdma_seed1.gbc", CGB_FAMILY, &[ApuGrid]),
    ("oamdma_seed5.gbc", &["cgbe", "agb"], &[ApuGrid]),
    ("oamdma_seed8.gbc", &["cgb"], &[ApuGrid]),
    ("oamdma_seed9.gbc", CGB_FAMILY, &[ApuGrid]),
    ("oamdma_seed10.gbc", CGB_FAMILY, &[ApuGrid]),
    ("oamdma_seed12.gbc", CGB_FAMILY, &[ApuGrid]),
    ("oamdma_seed13.gbc", CGB_FAMILY, &[ApuGrid]),
    ("oamdma_seed15.gbc", CGB_FAMILY, &[ApuGrid]),
    // 1: the same fuzz's `xor a ; ldh (FF0F),a ; halt ; nop` rounds, IME
    // clear: the timer rises inside `P` ([`entry_step`]'s third shape). The
    // CGB family also shows 12 there, and seed 11's `oam=` item
    // ([`oam_dma_exempt`]).
    ("oamdma_seed0.gbc", DMG_FAMILY, &[HaltEntry]),
    ("oamdma_seed0.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
    ("oamdma_seed2.gbc", DMG_FAMILY, &[HaltEntry]),
    ("oamdma_seed2.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
    ("oamdma_seed3.gbc", DMG_FAMILY, &[HaltEntry]),
    ("oamdma_seed3.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
    ("oamdma_seed4.gbc", DMG_FAMILY, &[HaltEntry]),
    ("oamdma_seed4.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
    ("oamdma_seed5.gbc", &["cgb"], &[HaltEntry, ApuGrid]),
    ("oamdma_seed6.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
    ("oamdma_seed7.gbc", DMG_FAMILY, &[HaltEntry]),
    ("oamdma_seed7.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
    ("oamdma_seed8.gbc", &["cgbe", "agb"], &[HaltEntry, ApuGrid]),
    ("oamdma_seed11.gbc", DMG_FAMILY, &[HaltEntry]),
    ("oamdma_seed11.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
    ("oamdma_seed14.gbc", DMG_FAMILY, &[HaltEntry]),
    ("oamdma_seed14.gbc", CGB_FAMILY, &[HaltEntry, ApuGrid]),
];

/// [`compare_frames`] over `frames` frames, or the exempt check of the items
/// [`EXEMPT`] lists `rom` on `model` under.
pub(super) fn check(rom: &Path, model: &str, frames: u32) -> Result<(), String> {
    let mut items: Vec<Item> = EXEMPT
        .iter()
        .find(|(path, models, _)| rom.ends_with(path) && models.contains(&model))
        .map_or_else(Vec::new, |e| e.2.to_vec());
    if oam_dma_exempt(rom, model) {
        items.push(OamDma);
    }
    match items[..] {
        [] => compare_frames(rom, model, frames),
        [ApuGrid] => exempt_case(rom, model, frames, audio_only),
        _ => follow(rom, model, frames, &items),
    }
}

/// The name of an item in a report.
fn item_name(item: Item) -> &'static str {
    match item {
        HaltEntry => "item 1 (HALT entry)",
        ApuGrid => "item 12 (APU grid)",
        OamDma => "OAM DMA item 7",
    }
}

/// The `F` fields an item's case may differ in besides the steps' own.
fn item_field(item: Item) -> Option<&'static str> {
    match item {
        HaltEntry => None,
        ApuGrid => Some("au"),
        OamDma => Some("oam"),
    }
}

/// The `F` line of the dumped frame: the one after its last step.
fn dumped_frame(lines: &[String]) -> Option<&String> {
    let last = lines
        .iter()
        .rposition(|l| l.starts_with("S ") || l.starts_with("M "))?;
    lines.get(last + 1).filter(|l| l.starts_with("F "))
}

/// The names of the fields in which two `F` lines differ.
fn differing_fields<'a>(a: &'a str, b: &str) -> Vec<&'a str> {
    a.split(' ')
        .zip(b.split(' '))
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, (x, _))| match i {
            1 => "frame",
            2 => "cycles",
            _ => x.split('=').next().unwrap_or(x),
        })
        .collect()
}

/// The dumped frame's `F` lines differ only in `steps=`, the `extra` fields
/// and the fields of the case's items. Returns the items whose field differs.
fn frame_fields(
    ours: &[String],
    theirs: &[String],
    items: &[Item],
    extra: &[&str],
) -> Result<Vec<Item>, String> {
    let last = |l: &[String]| dumped_frame(l).cloned();
    let (a, b) = last(ours)
        .zip(last(theirs))
        .ok_or("a dump without its F line")?;
    let mut seen = Vec::new();
    for f in differing_fields(&a, &b) {
        if let Some(&i) = items.iter().find(|&&i| item_field(i) == Some(f)) {
            seen.push(i);
        } else if f != "steps" && !extra.contains(&f) {
            return Err(format!(
                "the frame's F line differs in {f}=, which no item of the case allows"
            ));
        }
    }
    Ok(seen)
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

/// The cases that show several items, or item 1: each difference from the
/// oracle, first to last, is one the case's items allow, and the comparison
/// resumes from the oracle's state just after it ([`resume_after`]) to the
/// case's last frame. A dumped frame is one of:
///
/// - a differing step [`entry_step`] accepts, the frame's `F` lines then
///   differing only in `steps=` (and `mc=` where the shape reads the HALT's
///   address again, [`Shape::extra`]) and the fields of the case's other
///   items; for a dispatch ([`Shape::Dispatched`]) the program's different
///   path is not read off the frame but compared from the oracle's state
///   ([`dispatch_state_check`]);
/// - no differing step, the `F` lines differing in those items' fields only.
///
/// The case fails when an item it lists is never seen.
fn follow(rom: &Path, model: &str, frames: u32, items: &[Item]) -> Result<(), String> {
    let (mut at, mut seen, mut dumps) = (None, Vec::new(), Dumps::default());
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
        let (resume, found) = frame_step(rom, model, state, &ours, &theirs, items)
            .map_err(|e| format!("{loaded}frame {frame}: {e}"))?;
        eprintln!(
            "{} [{model}]: {loaded}frame {frame}: exempt ({} items)",
            rom.display(),
            found.len()
        );
        seen.extend(found);
        if at.is_some_and(|t| t >= resume) {
            return Err(format!("{loaded}no resync past T-cycle {resume}"));
        }
        at = Some(resume);
    }
    match items.iter().find(|i| !seen.contains(i)) {
        None => Ok(()),
        Some(&missing) => Err(format!(
            "exempt for {} but never seen: drop it from the exemption",
            item_name(missing)
        )),
    }
}

/// One dumped frame of [`follow`]: the T-cycle to resume the comparison at
/// and the items the frame shows.
fn frame_step(
    rom: &Path,
    model: &str,
    state: Option<&[u8]>,
    ours: &[String],
    theirs: &[String],
    items: &[Item],
) -> Result<(u64, Vec<Item>), String> {
    if let Some((end, shape)) = entry_step(ours, theirs) {
        let mut found = match shape {
            Shape::Dispatched(t) => dispatch_state_check(rom, model, state, t, items)?,
            _ => frame_fields(ours, theirs, items, shape.extra())?,
        };
        found.push(HaltEntry);
        return Ok((resume_after(theirs, end), found));
    }
    let (a, b) = (steps_of(ours), steps_of(theirs));
    if a != b {
        let j = first_diff(ours, theirs).unwrap_or(0);
        return Err(format!(
            "not a HALT entry difference: {}",
            describe(ours, theirs, j)
        ));
    }
    let found = frame_fields(ours, theirs, items, &[])?;
    let end = dumped_frame(theirs).map_or(0, |f| frame_cycles(f));
    if found.is_empty() {
        return Err("the frame differs in no step and no item's field".to_owned());
    }
    Ok((end, found))
}

/// A dispatch taken a step apart ([`Shape::Dispatched`]) sends the program
/// down a different path (the pushed address, the frame's end, the samples
/// taken), which the frame's own fields cannot tell from another difference.
/// So the machine is compared from the instant `t`, the start of the
/// differing step, where both sides agree: this tree's frame from `t` on its
/// own state, against its frame from `t` on the oracle's state saved at `t`.
/// They must be equal but for the fields of the case's other items. Returns
/// the items whose field differs.
fn dispatch_state_check(
    rom: &Path,
    model: &str,
    state: Option<&[u8]>,
    t: u64,
    items: &[Item],
) -> Result<Vec<Item>, String> {
    let mut cut = run_of(1, None);
    cut.save_at = Some(t);
    let own = local_trace(rom, model, cut, state)?.lines;
    let own = own
        .iter()
        .position(|l| l.starts_with("save "))
        .and_then(|i| own[i + 1..].iter().find(|l| l.starts_with("F ")))
        .cloned()
        .ok_or("this tree's run has no frame after the cut at the dispatch")?;
    let saved = oracle_from(rom, model, t, 1)?;
    if saved.at != t {
        return Err(format!("the oracle saved at {}, not at {t}", saved.at));
    }
    let from = local_trace(rom, model, run_of(1, None), Some(&saved.state))?.lines;
    let from = from
        .iter()
        .find(|l| l.starts_with("F "))
        .ok_or("no frame from the oracle's state")?;
    let mut seen = Vec::new();
    for f in differing_fields(&own, from) {
        match items.iter().find(|&&i| item_field(i) == Some(f)) {
            Some(&i) => seen.push(i),
            None => {
                return Err(format!(
                    "the state at T-cycle {t} differs in {f}=, which no item of the case allows"
                ));
            }
        }
    }
    Ok(seen)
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
fn entry_step(ours: &[String], theirs: &[String]) -> Option<(u64, Shape)> {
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
        return Some((step_cycles(next_b.0), Shape::Entered));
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
    if dispatched {
        return Some((
            step_cycles(next_b.0),
            Shape::Dispatched(step_cycles(b[k - 1].0)),
        ));
    }
    not_entered(&a, &b, k).then(|| (step_cycles(next_b.0), Shape::NotEntered))
}

/// How a differing step of [`entry_step`] came about.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// The HALT entered here, the decision pending.
    Entered,
    /// `P`'s step dispatches where the oracle halts a step longer; the
    /// T-cycle the differing step starts at.
    Dispatched(u64),
    /// IME clear: a flag rising inside `P` keeps the HALT from being
    /// entered, the oracle halting for `P`'s step. The bus records equal.
    NotEntered,
}

impl Shape {
    /// The `F` fields besides `steps=` the shape moves: where the HALT's
    /// address is read again (`mc=`). The third shape's bus records are
    /// equal, so it moves none. A dispatch's after-effect is the program's
    /// different path, compared from the oracle's state instead
    /// ([`dispatch_state_check`]).
    fn extra(self) -> &'static [&'static str] {
        match self {
            Shape::Entered => &["mc"],
            Shape::Dispatched(_) | Shape::NotEntered => &[],
        }
    }
}

/// The IF and IE bytes of an `M` record.
fn if_ie(m: &str) -> Option<(u8, u8)> {
    let r = state_bytes_of(m.strip_prefix("M ")?.split(' ').next()?)?;
    Some((*r.get(2)?, *r.get(9)?))
}

/// Shape [`Shape::NotEntered`] at differing step `k` of the steps `a` (here)
/// and `b` (the oracle's): the oracle's step `k - 1` ends on the HALT's
/// fetch with no `IF AND IE` flag, `P`'s record shows one; the two `S`
/// records differ in the HALT flag only (here clear, the oracle's set; IME
/// and its delay clear); `P`'s step is one equal read at PC; the next step is
/// equal.
fn not_entered(a: &[(&str, Vec<&str>)], b: &[(&str, Vec<&str>)], k: usize) -> bool {
    let (Some(prev), Some((sa, ma)), Some((sb, mb))) =
        (k.checked_sub(1).map(|p| &b[p]), a.get(k), b.get(k))
    else {
        return false;
    };
    let (Some(ra), Some(rb)) = (state_bytes(sa), state_bytes(sb)) else {
        return false;
    };
    let pc = u16::from_le_bytes([rb[10], rb[11]]);
    let rose = prev.1.last().zip(mb.first()).is_some_and(|(h, p)| {
        h.ends_with(&format!(" r {:04X} 76", pc.wrapping_sub(1)))
            && if_ie(h).is_some_and(|(f, e)| f & e & 0x1F == 0)
            && if_ie(p).is_some_and(|(f, e)| f & e & 0x1F != 0)
    });
    rose && ra[14] == 0
        && rb[14] == 1
        && rb[12] == 0
        && rb[13] == 0
        && (0..25).all(|i| ra[i] == rb[i] || i == 14)
        && ma == mb
        && mb.len() == 1
        && mb[0].contains(&format!(" r {pc:04X} "))
        && a.get(k + 1).is_some()
        && a.get(k + 1) == b.get(k + 1)
}

/// An `S` line's 25 bytes.
fn state_bytes(s: &str) -> Option<Vec<u8>> {
    state_bytes_of(s.strip_prefix("S ")?).filter(|r| r.len() == 25)
}

/// The bytes of a hex string.
fn state_bytes_of(hex: &str) -> Option<Vec<u8>> {
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
        .collect()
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
    assert_eq!(entry_step(&ours, &theirs).map(|e| e.0), Some(0x75A4));
    ours[7] = "M 42FAE4D041FFF1FFFF0C w FFFC C2".to_owned();
    assert!(entry_step(&ours, &theirs).is_none(), "pushed past the HALT");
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
    assert_eq!(entry_step(&ours, &theirs).map(|e| e.0), Some(0x0001_3B64));
    ours[0] = "S 07D0001300D8C256FEFF4F030100000000403B010000000000".to_owned();
    assert!(entry_step(&ours, &theirs).is_none(), "not halted here");
}

/// [`entry_step`]'s third shape, from `oamdma_seed2` on `dmg0`, frame 0: the
/// timer flag rises inside `P` of a `halt ; nop` with IME clear; here the
/// HALT is not entered, the oracle stays halted through `P`.
#[test]
fn entry_step_takes_a_rise_in_p_with_ime_clear() {
    let lines = |ls: &[&str]| ls.iter().map(|l| (*l).to_owned()).collect::<Vec<String>>();
    let halt = [
        "S 0080000000C1116C7A53A7FF0000010000503A000000000000",
        "M 0000E08218FFF1FFFF04 r FFA6 76",
    ];
    let p = "M 00FAE48218FFF1FFFF04 r FFA7 00";
    let next = ["S 0080000000C1116C7A53A8FF0000000000583A000000000000", p];
    let make = |s: &str| {
        let mut v = lines(&halt);
        v.push(s.to_owned());
        v.push(p.to_owned());
        v.extend(lines(&next));
        v
    };
    let ours = make("S 0080000000C1116C7A53A7FF0000000000543A000000000000");
    let theirs = make("S 0080000000C1116C7A53A7FF0000010000543A000000000000");
    assert_eq!(
        entry_step(&ours, &theirs).map(|e| (e.0, e.1 == Shape::NotEntered)),
        Some((0x3A58, true))
    );
    // IME set: the oracle's state differs in byte 12 too.
    let mut t = theirs.clone();
    t[2] = "S 0080000000C1116C7A53A7FF0001010000543A000000000000".to_owned();
    assert!(entry_step(&ours, &t).is_none(), "IME set");
    // The step after differs.
    let mut o = ours.clone();
    o[4] = "S 0080000000C1116C7A53A8FF0000000000583B000000000000".to_owned();
    assert!(entry_step(&o, &theirs).is_none(), "next step differs");
    // `P`'s IF has no timer bit: nothing rose inside `P`.
    let (mut o, mut t) = (ours.clone(), theirs.clone());
    for v in [&mut o, &mut t] {
        v[3] = "M 00FAE08218FFF1FFFF04 r FFA7 00".to_owned();
    }
    assert!(entry_step(&o, &t).is_none(), "no flag in P");
}

/// [`frame_fields`]: `steps=` and the listed items' fields only.
#[test]
fn frame_fields_allow_the_cases_items_only() {
    let f = |steps: &str, mc: &str, au: &str| {
        vec![
            "S 00".to_owned(),
            format!("F 0 100 steps={steps} mc={mc} fb=1 au={au} oam=2"),
            "F 1 200 steps=0 mc=0 fb=0 au=0 oam=0".to_owned(),
        ]
    };
    let base = f("a", "b", "c");
    assert!(frame_fields(&base, &f("x", "b", "c"), &[HaltEntry], &[]).is_ok());
    assert!(frame_fields(&base, &f("x", "y", "c"), &[HaltEntry], &[]).is_err());
    assert!(frame_fields(&base, &f("x", "y", "c"), &[HaltEntry], &["mc"]).is_ok());
    assert!(frame_fields(&base, &f("x", "b", "z"), &[HaltEntry], &[]).is_err());
    let seen = frame_fields(&base, &f("x", "b", "z"), &[HaltEntry, ApuGrid], &[]);
    assert!(matches!(seen.as_deref(), Ok([ApuGrid])));
}
