// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The differential's streams with the triggers of the six rules taken from
//! the documents over the oracle removed (`docs/rederivation/snes-audio.md`,
//! "Six rules to the documents"), so that the in-tree `SDsp` and the oracle
//! still agree sample for sample on everything else.
//!
//! [`restricted`] runs [`fuzz::stream`] on the in-tree `SDsp` and reads its
//! save-state block before and after each sample. Where a rule would make
//! the oracle's observable output differ (its [`Rule`] says how that is
//! told), the one write behind it changes and the run restarts from a
//! checkpoint before that write. Each change removes its trigger for good
//! (a bit cleared, a write zeroed, halved or dropped, a header given its
//! loop bit), so the loop ends. Streams that never reach a trigger are left
//! as they are.

use slopgb_snes_apu::dsp::{RATE_OFFSET, RATE_PERIOD, SDsp};
use slopgb_snes_apu::state::{Reader, Writer};

use crate::fuzz;
use crate::stream::{Aram, Event, Item, Stream};

/// One restriction, named for the rule it keeps out of the streams.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    /// SNES-3: the envelope is frozen in key-on samples k+1 to k+4, where
    /// the oracle steps it. Trigger: a step that would change the level
    /// there (an ADSR attack or a GAIN increase whose rate fires, or direct
    /// GAIN above 0; from level 0 a decrease changes nothing). Change: that
    /// voice's bit leaves the KON writes that keyed it.
    Snes3,
    /// SNES-5: an End+Mute block is followed by the loop block, where the
    /// oracle reads the ended block again for the crossing sample. Trigger:
    /// a crossing whose output differs from the re-read's (the sample run
    /// again from the block before it, the voice's loop address set to the
    /// ended block's own). Change: the header gets its loop bit (End+Loop)
    /// by a RAM write just before the block was read.
    Snes5Cross,
    /// SNES-5: the voice decodes on past End+Mute, where the oracle stops it,
    /// so a later end block sets ENDX again. Trigger: such a crossing while
    /// its ENDX bit is clear. Change: the ENDX write that cleared it is
    /// dropped.
    Snes5Endx,
    /// SNES-8: FLG bit 7 no longer mutes. Trigger: bit 7 set, bit 6 clear
    /// and a non-zero output. Change: the FLG write gets bit 6.
    Snes8,
    /// SNES-9 (O8a): the main sum clamps after each voice, where the oracle
    /// clamps none. Trigger: an output that differs with the sum unclamped.
    /// Change: the latest VOLL or VOLR write of that side among the voices
    /// summed is halved.
    Snes9Main,
    /// SNES-9 (O8c): the echo store clears bit 0. Trigger: a store with bit
    /// 0 set. Change: the EON write is zeroed if the voices' echo sum is not
    /// 0, else the EFB write.
    Snes9Store,
    /// SNES-10: the FIR's form. Trigger: an output or a store that differs
    /// with the oracle's form (one 16-bit sum, `>> 7`, one clamp). Change:
    /// the latest write of a non-zero FIR tap is zeroed.
    Snes10,
    /// SNES-12: the phase moves in GAIN modes, where the oracle keeps it.
    /// It shows only when ADSR1 bit 7 is set later. Trigger: such a write
    /// while the voice's phase differs from the one it would have kept.
    /// Change: that write leaves bit 7 clear.
    Snes12,
}

pub const RULES: [Rule; 8] = [
    Rule::Snes3,
    Rule::Snes5Cross,
    Rule::Snes5Endx,
    Rule::Snes8,
    Rule::Snes9Main,
    Rule::Snes9Store,
    Rule::Snes10,
    Rule::Snes12,
];

const MVOL: [u8; 2] = [0x0C, 0x1C];
const EVOL: [u8; 2] = [0x2C, 0x3C];
const KON: u8 = 0x4C;
const KOFF: u8 = 0x5C;
const FLG: u8 = 0x6C;
const ENDX: u8 = 0x7C;
const EFB: u8 = 0x0D;
const EON: u8 = 0x4D;
const ESA: u8 = 0x6D;

/// The save-state block's fields read here (`docs/rederivation/snes-audio.md`,
/// "Frozen save-state layout").
const COUNTER: usize = 128;
const KON_NOW: usize = 137;
const ENDX_NOW: usize = 139;
const VOICE0: usize = 140;
const VOICE_LEN: usize = 77;
const HISTORY: usize = 756;
const ECHO_OFFSET: usize = 820;
const RELEASE: u8 = 3;

fn word(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Voice `x`'s record in a block.
struct Rec<'a>(&'a [u8]);

impl Rec<'_> {
    fn of(block: &[u8], x: usize) -> Rec<'_> {
        Rec(&block[VOICE0 + VOICE_LEN * x..][..VOICE_LEN])
    }
    fn addr(&self) -> u16 {
        u16::from_le_bytes([self.0[0], self.0[1]])
    }
    fn taken(&self) -> u8 {
        self.0[36]
    }
    fn end(&self) -> bool {
        self.0[37] != 0
    }
    fn looped(&self) -> bool {
        self.0[38] != 0
    }
    fn phase(&self) -> u8 {
        self.0[69]
    }
    fn wait(&self) -> u8 {
        self.0[70]
    }
    fn playing(&self) -> bool {
        self.0[71] == 0
    }
    fn out(&self) -> i32 {
        word(self.0, 73)
    }
}

fn block(dsp: &SDsp) -> Vec<u8> {
    let mut w = Writer::new();
    dsp.write_state(&mut w);
    w.into_vec()
}

/// Whether rate `rate` steps at the counter value `c` (the specification's
/// Mechanism 1: the shared counter and anomie's offsets).
fn fires(rate: u8, c: u32) -> bool {
    let r = usize::from(rate);
    let period = u32::from(RATE_PERIOD[r]);
    period != 0 && (c + u32::from(RATE_OFFSET[r])).is_multiple_of(period)
}

fn clamp16(v: i32) -> i32 {
    v.clamp(-0x8000, 0x7FFF)
}

fn scale(x: i32, vol: u8) -> i32 {
    (x * i32::from(vol as i8)) >> 7
}

/// One change to the stream that removes a trigger.
enum Change {
    /// Clear voice `voice`'s bit in the KON writes of `sample`.
    DropKon { sample: u32, voice: u8 },
    /// A RAM write of `val` to `addr`, last among `sample`'s items.
    Ram { sample: u32, addr: u16, val: u8 },
    /// Drop the last ENDX write at or before `sample`.
    DropEndx { sample: u32 },
    /// Clear bit 7 of event `index` (an ADSR1 write).
    ClearBit7(usize),
    /// Of the writes at or before `sample` that set the current value of
    /// one of `regs`, the latest gets `new(value)`.
    Rewrite {
        sample: u32,
        regs: Vec<u8>,
        new: fn(u8) -> u8,
    },
}

/// The running state the dynamic rules watch.
#[derive(Clone)]
struct Sim {
    dsp: SDsp,
    ram: Box<Aram>,
    /// The next sample to run.
    n: u32,
    /// Per voice: the sample of its last key-on.
    keyed_at: [u32; 8],
    /// Per voice: the sample its current block was read, and its header.
    read_at: [(u32, u8); 8],
    /// Per voice: an End+Mute block was crossed since its last key-on.
    muted_end: [bool; 8],
    /// Per voice: the phase the oracle would hold (it moves only in ADSR
    /// mode, at key-on and on release).
    kept_phase: [u8; 8],
}

/// What one side of the mix gives in both rule sets, from the block after
/// the sample: the voices' outputs, the FIR history and the registers.
struct Side {
    /// The output and the echo store with the documents' rules.
    out: i32,
    store: i32,
    /// The output with the oracle's unclamped main sum, the output and the
    /// store with the oracle's FIR (each with the other rules unchanged).
    out_wide_main: i32,
    out_old_fir: i32,
    store_old_fir: i32,
    /// The voices' echo sum, and the voices summed into the main sum.
    echo_in: i32,
    voices: u8,
}

fn side(post: &[u8], regs: &[u8; 128], side: usize) -> Side {
    let (mut main, mut wide, mut echo_in, mut voices) = (0, 0, 0, 0u8);
    for x in 0..8 {
        let t = scale(Rec::of(post, x).out(), regs[x << 4 | side]);
        main = clamp16(main + t);
        wide += t;
        if regs[usize::from(EON)] >> x & 1 != 0 {
            echo_in += t;
        }
        if t != 0 {
            voices |= 1 << x;
        }
    }
    let h: [i32; 8] = std::array::from_fn(|k| word(post, HISTORY + 8 * k + 4 * side));
    let c = |k: usize| i32::from(regs[k << 4 | 0xF] as i8);
    let term = |k: usize| ((h[k] >> 1) * c(k)) >> 6;
    let fir = clamp16(i32::from((0..7).map(term).sum::<i32>() as i16) + term(7));
    let old_fir = clamp16((0..8).map(|k| h[k] * c(k)).sum::<i32>() >> 7);
    let out = |m: i32, f: i32| {
        clamp16(scale(m, regs[usize::from(MVOL[side])]) + scale(f, regs[usize::from(EVOL[side])]))
    };
    let store = |f: i32| clamp16(clamp16(echo_in) + scale(f, regs[usize::from(EFB)]));
    Side {
        out: out(main, fir),
        store: store(fir),
        out_wide_main: out(wide, fir),
        out_old_fir: out(main, old_fir),
        store_old_fir: store(old_fir),
        echo_in,
        voices,
    }
}

impl Sim {
    fn new() -> Self {
        Sim {
            dsp: SDsp::new(),
            ram: Box::new([0; 0x1_0000]),
            n: 0,
            keyed_at: [0; 8],
            read_at: [(0, 0); 8],
            muted_end: [false; 8],
            kept_phase: [RELEASE; 8],
        }
    }

    /// Apply sample `n`'s items, checking each ADSR1 write for SNES-12.
    fn apply(&mut self, s: &Stream, on: &impl Fn(Rule) -> bool) -> Option<(Rule, Change)> {
        let first = s.events.partition_point(|e| e.sample < self.n);
        for (i, e) in s.events.iter().enumerate().skip(first) {
            if e.sample != self.n {
                break;
            }
            match &e.item {
                Item::Reg { reg, val } => {
                    let (reg, val) = (*reg, *val);
                    let x = usize::from(reg >> 4);
                    let to_adsr = reg < 0x80
                        && reg & 0xF == 5
                        && self.dsp.regs()[usize::from(reg)] & 0x80 == 0
                        && val & 0x80 != 0;
                    if on(Rule::Snes12)
                        && to_adsr
                        && Rec::of(&block(&self.dsp), x).phase() != self.kept_phase[x]
                    {
                        return Some((Rule::Snes12, Change::ClearBit7(i)));
                    }
                    self.dsp.write(reg, val);
                }
                Item::Ram { addr, bytes } => {
                    for (k, &b) in bytes.iter().enumerate() {
                        self.ram[usize::from(addr.wrapping_add(k as u16))] = b;
                    }
                }
            }
        }
        None
    }

    /// SNES-3 at the sample about to run, from the block before it.
    fn frozen_step(&self, pre: &[u8]) -> Option<(Rule, Change)> {
        let regs = self.dsp.regs();
        let c = word(pre, COUNTER) as u32;
        let c = if c == 0 { 0x77FF } else { c - 1 };
        for x in 0..8 {
            let v = Rec::of(pre, x);
            let keyed_now = pre[KON_NOW] >> x & 1 != 0;
            if !keyed_now && !(v.playing() && v.wait() >= 2) {
                continue;
            }
            let released =
                regs[usize::from(KOFF)] >> x & 1 != 0 || (!keyed_now && v.phase() == RELEASE);
            let (adsr1, gain) = (regs[x << 4 | 5], regs[x << 4 | 7]);
            let steps = if adsr1 & 0x80 != 0 {
                fires((adsr1 & 0xF) * 2 + 1, c)
            } else if gain & 0x80 == 0 {
                gain != 0
            } else {
                gain & 0x40 != 0 && fires(gain & 0x1F, c)
            };
            if steps && !released {
                let keyed = if keyed_now { self.n } else { self.keyed_at[x] };
                let voice = x as u8;
                return Some((
                    Rule::Snes3,
                    Change::DropKon {
                        sample: keyed - 1,
                        voice,
                    },
                ));
            }
        }
        None
    }

    /// SNES-8, SNES-9 and SNES-10 after sample `n`, which gave `got`.
    fn mix(
        &self,
        post: &[u8],
        got: (i16, i16),
        on: &impl Fn(Rule) -> bool,
    ) -> Option<(Rule, Change)> {
        let regs = self.dsp.regs();
        let flg = regs[usize::from(FLG)];
        let sample = self.n;
        if on(Rule::Snes8) && flg & 0xC0 == 0x80 && got != (0, 0) {
            let regs = vec![FLG];
            return Some((
                Rule::Snes8,
                Change::Rewrite {
                    sample,
                    regs,
                    new: |v| v | 0x40,
                },
            ));
        }
        let nonzero = |set: &[u8]| -> Vec<u8> {
            set.iter()
                .copied()
                .filter(|&r| regs[usize::from(r)] != 0)
                .collect()
        };
        let taps: [u8; 8] = std::array::from_fn(|t| (t as u8) << 4 | 0xF);
        for k in 0..2 {
            let m = side(post, regs, k);
            if flg & 0x40 == 0 {
                assert_eq!(
                    m.out,
                    i32::from([got.0, got.1][k]),
                    "the mix as the DSP made it"
                );
            }
            // The oracle mutes on bit 6 or 7 ([`Rule::Snes8`] covers bit 7 alone).
            let heard = flg & 0xC0 == 0;
            let stored = flg & 0x20 == 0;
            if on(Rule::Snes9Main) && heard && m.out_wide_main != m.out {
                let vols: Vec<u8> = (0..8u8)
                    .filter(|x| m.voices >> x & 1 != 0)
                    .map(|x| x << 4 | k as u8)
                    .collect();
                let regs = nonzero(&vols);
                let new = |v: u8| (v as i8 / 2) as u8;
                return Some((Rule::Snes9Main, Change::Rewrite { sample, regs, new }));
            }
            let fir_shows =
                (heard && m.out_old_fir != m.out) || (stored && m.store_old_fir != m.store);
            if on(Rule::Snes10) && fir_shows {
                let regs = nonzero(&taps);
                return Some((
                    Rule::Snes10,
                    Change::Rewrite {
                        sample,
                        regs,
                        new: |_| 0,
                    },
                ));
            }
            if on(Rule::Snes9Store) && stored && m.store & 1 != 0 {
                let regs = vec![if m.echo_in != 0 { EON } else { EFB }];
                return Some((
                    Rule::Snes9Store,
                    Change::Rewrite {
                        sample,
                        regs,
                        new: |_| 0,
                    },
                ));
            }
        }
        None
    }

    /// Voice `x`'s output in the sample just run had its ended block been
    /// read again: that sample run from `pre` with the loop address set to
    /// the block's own, on the RAM before the sample (this sample's echo
    /// entry, the only RAM it wrote, put back to `echo`).
    fn reread_out(&self, pre: &[u8], x: usize, echo: (u16, [u8; 4])) -> i32 {
        let mut b = pre.to_vec();
        let v = VOICE0 + VOICE_LEN * x;
        b.copy_within(v..v + 2, v + 2);
        let mut dsp = SDsp::new();
        dsp.read_state(&mut Reader::new(&b)).unwrap();
        let mut ram = self.ram.clone();
        for (k, &byte) in echo.1.iter().enumerate() {
            ram[usize::from(echo.0.wrapping_add(k as u16))] = byte;
        }
        dsp.sample(&mut ram);
        Rec::of(&block(&dsp), x).out()
    }

    /// Run sample `n` and check it; update the trackers.
    fn run(&mut self, on: &impl Fn(Rule) -> bool) -> Option<(Rule, Change)> {
        let pre = block(&self.dsp);
        if on(Rule::Snes3)
            && let Some(t) = self.frozen_step(&pre)
        {
            return Some(t);
        }
        let at = (u16::from(self.dsp.regs()[usize::from(ESA)]) << 8)
            .wrapping_add(word(&pre, ECHO_OFFSET) as u16);
        let echo = (
            at,
            std::array::from_fn(|k| self.ram[usize::from(at.wrapping_add(k as u16))]),
        );
        let got = self.dsp.sample(&mut self.ram);
        let post = block(&self.dsp);
        if let Some(t) = self.mix(&post, got, on) {
            return Some(t);
        }
        for x in 0..8 {
            let (p, q) = (Rec::of(&pre, x), Rec::of(&post, x));
            let header = self.ram[usize::from(q.addr())];
            if pre[KON_NOW] >> x & 1 != 0 {
                self.keyed_at[x] = self.n;
                self.read_at[x] = (self.n, header);
                self.muted_end[x] = false;
                self.kept_phase[x] = 0;
            } else if p.playing() && q.taken() < p.taken() {
                let muted = p.end() && !p.looped();
                if on(Rule::Snes5Cross) && muted && self.reread_out(&pre, x, echo) != q.out() {
                    let (sample, h) = self.read_at[x];
                    let change = Change::Ram {
                        sample,
                        addr: p.addr(),
                        val: h | 2,
                    };
                    return Some((Rule::Snes5Cross, change));
                }
                let endx_clear = pre[ENDX_NOW] >> x & 1 == 0;
                if on(Rule::Snes5Endx) && p.end() && self.muted_end[x] && endx_clear {
                    let change = Change::DropEndx { sample: self.n };
                    return Some((Rule::Snes5Endx, change));
                }
                self.muted_end[x] |= muted;
                self.read_at[x] = (self.n, header);
            }
            if self.dsp.regs()[x << 4 | 5] & 0x80 != 0 || q.phase() == RELEASE {
                self.kept_phase[x] = q.phase();
            }
        }
        self.n += 1;
        None
    }
}

/// The index of the last register write at or before `sample` that `pick`
/// accepts.
fn last_write(s: &Stream, sample: u32, pick: impl Fn(u8) -> bool) -> Option<usize> {
    s.events
        .iter()
        .rposition(|e| e.sample <= sample && matches!(e.item, Item::Reg { reg, .. } if pick(reg)))
}

/// Make `change` to `s`; returns the sample of the write it touches.
fn make(s: &mut Stream, change: Change) -> u32 {
    let set = |s: &mut Stream, i: usize, f: &dyn Fn(u8) -> u8| {
        let Item::Reg { val, .. } = &mut s.events[i].item else {
            unreachable!("a register write")
        };
        let new = f(*val);
        assert_ne!(new, *val, "a change that changes nothing");
        *val = new;
        s.events[i].sample
    };
    match change {
        Change::DropKon { sample, voice } => {
            let mut hit = false;
            for e in s.events.iter_mut().filter(|e| e.sample == sample) {
                if let Item::Reg { reg: KON, val } = &mut e.item {
                    hit |= *val >> voice & 1 != 0;
                    *val &= !(1 << voice);
                }
            }
            assert!(hit, "no KON write keyed voice {voice} at {sample}");
            sample
        }
        Change::Ram { sample, addr, val } => {
            let at = s.events.partition_point(|e| e.sample <= sample);
            let item = Item::Ram {
                addr,
                bytes: vec![val],
            };
            s.events.insert(at, Event { sample, item });
            sample
        }
        Change::DropEndx { sample } => {
            let i = last_write(s, sample, |r| r == ENDX)
                .expect("an ENDX bit an End+Mute block set is cleared only by an ENDX write");
            s.events.remove(i).sample
        }
        Change::ClearBit7(i) => set(s, i, &|v| v & 0x7F),
        Change::Rewrite { sample, regs, new } => {
            let i = regs
                .iter()
                .filter_map(|&r| last_write(s, sample, |w| w == r))
                .max()
                .expect("a non-zero register was written");
            set(s, i, &new)
        }
    }
}

/// Samples between checkpoints.
const CHECKPOINT: u32 = 128;

/// [`fuzz::stream`]`(seed)` without the triggers of [`RULES`], except
/// `skip`; with how many changes each rule made.
pub fn restricted(seed: u64, skip: Option<Rule>) -> (Stream, [u32; 8]) {
    let mut s = fuzz::stream(seed);
    let mut acts = [0; 8];
    let on = |r: Rule| Some(r) != skip;
    let mut checkpoints = vec![Sim::new()];
    let mut sim = Sim::new();
    while sim.n < s.samples {
        if sim.n == CHECKPOINT * checkpoints.len() as u32 {
            checkpoints.push(sim.clone());
        }
        let Some((rule, change)) = sim.apply(&s, &on).or_else(|| sim.run(&on)) else {
            continue;
        };
        let at = make(&mut s, change);
        acts[rule as usize] += 1;
        assert!(
            acts.iter().sum::<u32>() < 5000,
            "{}: the triggers do not settle",
            s.name
        );
        checkpoints.truncate((at / CHECKPOINT) as usize + 1);
        sim = checkpoints.last().unwrap().clone();
    }
    (s, acts)
}
