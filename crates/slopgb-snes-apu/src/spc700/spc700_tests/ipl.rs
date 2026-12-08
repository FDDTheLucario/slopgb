// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Reset / IPL ROM / comm-port / DSP-seam tests.

use super::*;

#[test]
fn ipl_overlay_toggles_with_f1_bit7() {
    let rom = crate::spc700::ram::ipl_rom()[0];
    let mut s = Spc700::blank();
    // A write into the IPL region lands in the underlying RAM.
    s.write8(0xFFC0, !rom);
    assert_eq!(s.read8(0xFFC0), rom, "IPL mapped → ROM shadows the read");
    s.write8(0x00F1, 0x00); // clear bit 7 → unmap IPL
    assert!(!s.ipl_enabled());
    assert_eq!(s.read8(0xFFC0), !rom, "IPL unmapped → underlying RAM");
}

#[test]
fn ipl_handshake_emits_aa_bb() {
    // Running the IPL boot loader far enough writes $AA/$BB to ports 0/1 (the
    // documented SNES-side handshake) then spins waiting for $CC on port 0.
    let mut s = Spc700::new();
    for _ in 0..5000 {
        let _ = s.step();
    }
    assert_eq!(s.snes_read_port(0), 0xAA);
    assert_eq!(s.snes_read_port(1), 0xBB);
}

// ---- the IPL specification's step tables ----------------------------------
//
// `docs/rederivation/snes-audio.md`, "IPL specification": every step of the
// boot program, as a start cycle and a length, is part of the bar, because a
// CPU-side write lands before the first step that starts at or after it. These
// tests pin each table; the expected figures are the specification's.

/// One step as the outside sees it.
struct Step {
    start: u64,
    len: u32,
    /// Where it starts: compared only at the entries and in uploaded code.
    pc: u16,
    /// The RAM bytes it changed, by address.
    ram: Vec<(u16, u8)>,
    /// The CPU-readable ports after it.
    ports: [u8; 4],
}

/// A power-on SPC700 whose RAM holds `fill` everywhere.
fn power_on(fill: u8) -> Spc700 {
    let mut s = Spc700::new();
    s.ram.fill(fill);
    s
}

/// A CPU-side port write: `(cycle, port, value)`.
type Write = (u64, usize, u8);

/// Step `s` until `end` cycles, landing each write before the first step
/// that starts at or after its cycle (the oracle's rule).
fn run(s: &mut Spc700, end: u64, writes: &[Write]) -> Vec<Step> {
    let mut next = writes.iter().peekable();
    let mut out = Vec::new();
    while s.cycles < end {
        while let Some(&(_, n, v)) = next.next_if(|w| w.0 <= s.cycles) {
            s.snes_write_port(n, v);
        }
        let (start, pc, was) = (s.cycles, s.pc, s.ram.clone());
        let len = s.step();
        let mut ram = Vec::new();
        for (i, (new, old)) in s.ram.chunks(64).zip(was.chunks(64)).enumerate() {
            if new != old {
                let changed = (0..64).filter(|&j| new[j] != old[j]);
                ram.extend(changed.map(|j| ((i * 64 + j) as u16, new[j])));
            }
        }
        let ports = std::array::from_fn(|n| s.snes_read_port(n));
        out.push(Step {
            start,
            len,
            pc,
            ram,
            ports,
        });
    }
    out
}

/// `(start, length)` of every step that starts in `from..to`.
fn shape(steps: &[Step], from: u64, to: u64) -> Vec<(u64, u32)> {
    let inside = steps.iter().filter(|s| (from..to).contains(&s.start));
    inside.map(|s| (s.start, s.len)).collect()
}

/// The step that starts at `start`.
fn at(steps: &[Step], start: u64) -> &Step {
    steps
        .iter()
        .find(|s| s.start == start)
        .unwrap_or_else(|| panic!("no step starts at {start}"))
}

/// Steps of `(offset, length)` from `base`.
fn from(base: u64, rel: &[(u64, u32)]) -> Vec<(u64, u32)> {
    rel.iter().map(|&(o, l)| (base + o, l)).collect()
}

/// The `$FFC9` entry from reset (the zero-fill's last step ends here).
const F: u64 = 2394;
/// A command started by a `$CC` written before the ready signal: the first
/// ready sample (F + 10) takes it, 11 cycles on.
const T: u64 = F + 21;

/// Ports 2-3 = `addr`, port 1 = `m`, port 0 = `$CC`, all at cycle 0: a command
/// at [`T`].
fn command(addr: u16, m: u8) -> Vec<Write> {
    let [lo, hi] = addr.to_le_bytes();
    vec![(0, 2, lo), (0, 3, hi), (0, 1, m), (0, 0, 0xCC)]
}

/// The compare that takes data byte `i` of a block started at [`T`], when
/// each byte is written 10 cycles before it: the index-0 wait's first sample
/// is T + 27, its compare 5 later, and each data byte's path is 25 cycles.
fn compare(i: u64) -> u64 {
    T + 32 + 25 * i
}

/// A transfer block of `data` to `addr` (command byte 1), each byte and its
/// index written at `compare(i) - 10`.
fn block(addr: u16, data: &[u8]) -> Vec<Write> {
    let mut w = command(addr, 1);
    for (i, &d) in (0..).zip(data) {
        w.extend([(compare(i) - 10, 1, d), (compare(i) - 10, 0, i as u8)]);
    }
    w
}

/// "Reset and the restart entry": SP ← `$EF` in three 2-cycle steps, then
/// RAM `$00EF` down to `$0001` cleared one byte per 10 cycles in steps of 4,
/// 2 and 4 (the last 2), and the `$FFC9` behaviour at t0 + 2394. Reset, a
/// jump to `$FFC0` (`en-ffc0`) and the fall from `$FFBF` (`en-fall`) are the
/// same from their t0, and touch no other RAM.
#[test]
fn ipl_reset_fill_steps() {
    let mut want = vec![(0, 2), (2, 2), (4, 2)];
    for i in 0..239 {
        let last = if i < 238 { 4 } else { 2 };
        want.extend([(6 + 10 * i, 4), (10 + 10 * i, 2), (12 + 10 * i, last)]);
    }
    let jump: &[u8] = &[0x5F, 0xC0, 0xFF]; // JMP $FFC0, 3 cycles
    for (code, addr, t0) in [(&[][..], 0, 0), (jump, 0x0200, 3), (&[0x00][..], 0xFFBF, 2)] {
        let mut s = power_on(0x5A);
        if !code.is_empty() {
            s.ram[addr..addr + code.len()].copy_from_slice(code);
            s.set_pc(addr as u16);
            s.sp = 0x33;
        }
        let steps = run(&mut s, t0 + 2394, &[]);
        assert_eq!(shape(&steps, t0, u64::MAX), from(t0, &want), "t0 = {t0}");
        for st in steps.iter().filter(|st| st.start >= t0) {
            let off = st.start - t0;
            let clear = (off >= 6 && (off - 6) % 10 == 0).then(|| (0xEF - (off - 6) / 10) as u16);
            let want: Vec<(u16, u8)> = clear.map(|a| (a, 0)).into_iter().collect();
            assert_eq!(st.ram, want, "step at t0 + {off}");
        }
        assert_eq!((s.cycles, s.pc, s.sp), (t0 + 2394, 0xFFC9, 0xEF));
    }
}

/// "The ready announcement and the wait for `$CC`": port 0 ← `$AA` at F + 5,
/// port 1 ← `$BB` at F + 10, then port 0 sampled by a 5-cycle step every 9
/// cycles; only `$CC` starts a command, at T = R + 11 from the sample R that
/// sees it (`rk2395`-`rk2440`, `rk-wrong`, `rk-early`).
#[test]
fn ipl_ready_signal_steps() {
    let early = [(100, 0, 0xCC)];
    let wrong = [
        (F + 15, 0, 0xCD),
        (F + 40, 0, 0xCB),
        (F + 70, 0, 0x00),
        (F + 100, 0, 0xCC),
    ];
    let sweep = (F + 1..=F + 46).map(|c| vec![(c, 0, 0xCC)]);
    for writes in [early.to_vec(), wrong.to_vec()].into_iter().chain(sweep) {
        let land = writes.last().unwrap().0;
        // The first sample R = F + 10 + 9k at or after the landing.
        let k = (land.max(F + 10) - (F + 10)).div_ceil(9);
        let r = F + 10 + 9 * k;
        let mut s = power_on(0);
        let steps = run(&mut s, r + 12, &writes);
        let mut want = vec![(F, 5), (F + 5, 5)];
        for j in 0..k {
            want.extend([(F + 10 + 9 * j, 5), (F + 15 + 9 * j, 4)]);
        }
        want.extend([(r, 5), (r + 5, 2), (r + 7, 4), (r + 11, 5)]);
        assert_eq!(shape(&steps, F, r + 12), want, "$CC at {land}");
        assert_eq!(at(&steps, F).ports, [0xAA, 0, 0, 0]);
        assert_eq!(at(&steps, F + 5).ports, [0xAA, 0xBB, 0, 0]);
    }
}

/// "A command": ports 2-3 sampled at T and stored to RAM `$0000-$0001` by
/// T + 10, ports 0-1 sampled at T + 10, port 0 acknowledged at T + 19, then a
/// transfer's index-0 wait at T + 27 or an execute's target at T + 31
/// (`cp0-*`, `cp1-*`, `cp2-*`, `cbt-*`, `cbx-*`).
#[test]
fn ipl_command_steps() {
    let head = [(0, 5), (5, 5), (10, 5), (15, 4), (19, 2), (21, 2)];
    // A transfer's index-0 wait sees the acknowledged non-zero port 0 and
    // loops; an execute's target is a NOP in zeroed RAM.
    let transfer = [&head[..], &[(23, 4), (27, 3), (30, 4)]].concat();
    let execute = [&head[..], &[(23, 2), (25, 6), (31, 2)]].concat();
    // (late writes, the address stored, the acknowledgement, an execute)
    let cases: [(&[Write], u16, u8, bool); 7] = [
        (&[], 0x1234, 0xCC, false),
        (&[(T, 2, 0x56)], 0x1256, 0xCC, false),
        (&[(T + 1, 2, 0x56)], 0x1234, 0xCC, false),
        (&[(T + 10, 0, 0x55)], 0x1234, 0x55, false),
        (&[(T + 11, 0, 0x55)], 0x1234, 0xCC, false),
        (&[(T + 10, 1, 0x00)], 0x1234, 0xCC, true),
        (&[(T + 11, 1, 0x00)], 0x1234, 0xCC, false),
    ];
    for (late, addr, ack, exec) in cases {
        let mut s = power_on(0);
        let writes = [command(0x1234, 1), late.to_vec()].concat();
        let steps = run(&mut s, T + 32, &writes);
        let want = if exec { &execute } else { &transfer };
        assert_eq!(shape(&steps, T, T + 32), from(T, want), "{late:?}");
        assert_eq!(
            at(&steps, T + 5).ram,
            [(0x0000, addr as u8), (0x0001, (addr >> 8) as u8)]
        );
        assert_eq!(at(&steps, T + 15).ports[0], ack, "{late:?}");
        if exec {
            assert_eq!(at(&steps, T + 31).pc, addr, "the target's first step");
        }
    }
}

/// "Waiting for index 0" and "The transfer loop": index 0 sampled every 7
/// cycles; a data byte's port 1 at C + 5, acknowledgement at C + 12, store
/// at C + 19 and next compare at C + 25; behind ignored (C + 11), ahead
/// resampled at C + 9 and a command at C + 14 if still ahead; the page step
/// at C + 27, then the compare at C + 31, or the second sample at C + 29 when
/// the page reaches `$80` (`zw*`, `bd*`, `kv*`, `kr*`, `page-cross.script`).
#[test]
fn ipl_transfer_steps() {
    // Index 0 landing in each 7-cycle window of the wait (`zw2426`-`zw2470`).
    for land in T + 11..=T + 55 {
        let z = T + 27 + 7 * (land.max(T + 27) - (T + 27)).div_ceil(7);
        let mut s = power_on(0);
        let writes = [command(0x0200, 1), vec![(land, 1, 0x77), (land, 0, 0)]].concat();
        let c = z + 5;
        let steps = run(&mut s, c + 36, &writes);
        let mut want: Vec<_> = (T + 27..z)
            .step_by(7)
            .flat_map(|w| [(w, 3), (w + 3, 4)])
            .collect();
        want.extend([(z, 3), (z + 3, 2)]);
        let data = [(0, 3), (3, 2), (5, 3), (8, 4), (12, 7), (19, 2), (21, 4)];
        want.extend(from(c, &data));
        want.extend(from(c + 25, &[(0, 3), (3, 4), (7, 4)])); // index 0 again: behind
        assert_eq!(shape(&steps, T + 27, c + 36), want, "index 0 at {land}");
        assert_eq!(at(&steps, c + 8).ports[0], 0, "the acknowledgement");
        assert_eq!(at(&steps, c + 12).ram, [(0x0200, 0x77)], "the store");
    }

    // Port 1 is the data byte as it stands at C + 5.
    let c = compare(0);
    for (late, stored) in [(c + 5, 0x99), (c + 6, 0x77)] {
        let mut s = power_on(0);
        let writes = [block(0x0200, &[0x77]), vec![(late, 1, 0x99)]].concat();
        let steps = run(&mut s, c + 20, &writes);
        assert_eq!(
            at(&steps, c + 12).ram,
            [(0x0200, stored)],
            "port 1 at {late}"
        );
    }

    // After 5 bytes (y = 5), port 0's value classified by the compare at C.
    let c = compare(5);
    let equal = [(0, 3), (3, 2), (5, 3), (8, 4), (12, 7)];
    let behind = [(0, 3), (3, 4), (7, 4), (11, 3), (14, 4), (18, 4)];
    let ahead = [(0, 3), (3, 4), (7, 2), (9, 3), (12, 2), (14, 5)];
    let cancelled = [(0, 3), (3, 4), (7, 2), (9, 3), (12, 4), (16, 3)];
    let check = |kick: &[Write], want: &[(u64, u32)]| {
        let mut s = power_on(0);
        let writes = [block(0x0200, &[1, 2, 3, 4, 5]), kick.to_vec()].concat();
        let steps = run(&mut s, c + 19, &writes);
        assert_eq!(shape(&steps, c, c + 19), from(c, want), "{kick:?}");
    };
    check(&[(c, 0, 0x05)], &equal);
    for v in [0x06, 0x07, 0x40, 0x84, 0x85] {
        check(&[(c, 0, v)], &ahead);
    }
    for v in [0x86, 0x87, 0xC0, 0xFF, 0x00, 0x04] {
        check(&[(c, 0, v)], &behind);
    }
    // An ahead value replaced by a behind one: seen by the second sample
    // (C + 9) it cancels the command, a cycle later it does not.
    check(&[(c, 0, 0x07), (c + 9, 0, 0x04)], &cancelled);
    check(&[(c, 0, 0x07), (c + 10, 0, 0x04)], &ahead);

    // The page step after the 256th byte.
    let data: Vec<u8> = (0..=255).map(|i: u8| i ^ 0xA5).collect();
    let c = compare(255);
    let head = [
        (0, 3),
        (3, 2),
        (5, 3),
        (8, 4),
        (12, 7),
        (19, 2),
        (21, 2),
        (23, 4),
    ];
    for (page, tail) in [(0x12, [(27, 4), (31, 3)]), (0x7F, [(27, 2), (29, 3)])] {
        let mut s = power_on(0);
        let steps = run(&mut s, c + 32, &block(u16::from(page) << 8, &data));
        let want = [&head[..], &tail[..]].concat();
        assert_eq!(shape(&steps, c, c + 32), from(c, &want), "page {page:02x}");
        assert_eq!(
            at(&steps, c + 12).ram,
            [(u16::from(page) << 8 | 0xFF, 0x5A)]
        );
        assert_eq!(at(&steps, c + 23).ram, [(0x0001, page + 1)]);
    }
}

/// "Handoff": at the target's first step A = X = Y = 0 and PSW N = 0, Z = 1;
/// C = 1 from the ready wait, else y ≥ q; SP `$EF` from reset, else as it was
/// when `$FFC9` was entered; the other PSW bits as found (`ho-*`, `en-ffc9`).
#[test]
fn ipl_handoff_registers() {
    // From the ready wait, then from the transfer loop: an execute of $0200
    // (a NOP in zeroed RAM) by a kick q after y bytes, seen at compare(y).
    let mut cases = vec![(command(0x0200, 0), T + 31, 0x03)];
    for (y, q, psw) in [(5u64, 0x07, 0x02), (130, 0x00, 0x03)] {
        let data = vec![0xE1; y as usize];
        let c = compare(y);
        let kick = [
            (c - 10, 2, 0x00),
            (c - 10, 3, 0x02),
            (c - 10, 1, 0x00),
            (c - 10, 0, q),
        ];
        cases.push(([block(0x0400, &data), kick.to_vec()].concat(), c + 45, psw));
    }
    for (writes, first, psw) in cases {
        let mut s = power_on(0);
        run(&mut s, first, &writes);
        let regs = (s.cycles, s.pc, s.a, s.x, s.y, s.sp, s.psw.to_byte());
        assert_eq!(regs, (first, 0x0200, 0, 0, 0, 0xEF, psw), "kick at {first}");
    }

    // A stub run at T + 31 sets SP = $55 and I, and enters $FFC9 at T + 41;
    // a later execute hands over with both kept.
    let mut s = power_on(0);
    let stub = [0xCD, 0x55, 0xBD, 0xA0, 0x5F, 0xC9, 0xFF]; // MOV X,#; MOV SP,X; EI; JMP $FFC9
    s.ram[0x0300..0x0307].copy_from_slice(&stub);
    let mut writes = command(0x0300, 0);
    writes.push((T + 25, 0, 0x00)); // leave no $CC for the new session
    // $CC at 3000: the sample at F' + 10 + 9k = 2466 + 540, the target at 3048.
    writes.extend([
        (3000, 2, 0x00),
        (3000, 3, 0x02),
        (3000, 1, 0x00),
        (3000, 0, 0xCC),
    ]);
    let steps = run(&mut s, 3048, &writes);
    assert_eq!(at(&steps, T + 41).ports[..2], [0xAA, 0xBB][..]);
    let regs = (s.cycles, s.pc, s.a, s.x, s.y, s.sp, s.psw.to_byte());
    assert_eq!(regs, (3048, 0x0200, 0, 0, 0, 0x55, 0x07));
}

#[test]
fn comm_ports_are_separate_latches() {
    let mut s = Spc700::blank();
    // APU write to $F4 is what the SNES reads back.
    s.write8(0x00F4, 0x12);
    assert_eq!(s.snes_read_port(0), 0x12);
    // APU read of $F4 sees the SNES-written input latch, not its own output.
    s.snes_write_port(0, 0x99);
    assert_eq!(s.read8(0x00F4), 0x99);
}

#[test]
fn control_strobes_clear_input_ports() {
    let mut s = Spc700::blank();
    s.snes_write_port(0, 0xAB);
    s.snes_write_port(1, 0xCD);
    s.snes_write_port(2, 0xEF);
    s.snes_write_port(3, 0x12);
    s.write8(0x00F1, 0x10); // bit 4: clear input ports 0 & 1
    assert_eq!(s.read8(0x00F4), 0x00);
    assert_eq!(s.read8(0x00F5), 0x00);
    assert_eq!(s.read8(0x00F6), 0xEF, "ports 2/3 untouched by bit 4");
    s.write8(0x00F1, 0x20); // bit 5: clear input ports 2 & 3
    assert_eq!(s.read8(0x00F6), 0x00);
    assert_eq!(s.read8(0x00F7), 0x00);
}

#[test]
fn dsp_shadow_is_self_consistent() {
    let mut s = Spc700::blank();
    s.write8(0x00F2, 0x10); // select DSP reg $10
    s.write8(0x00F3, 0x55); // write it
    s.write8(0x00F2, 0x90); // $90 mirrors $10 for reads
    assert_eq!(s.read8(0x00F3), 0x55);
    // Writes with the address' bit 7 set are ignored by the (shadow) DSP.
    s.write8(0x00F3, 0xEE);
    s.write8(0x00F2, 0x10);
    assert_eq!(s.read8(0x00F3), 0x55, "mirror write ignored");
}

#[test]
fn dsp_seam_forwards_to_attached_dsp() {
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Log {
        writes: Vec<(u8, u8)>,
        ticks: u32,
    }
    struct MockDsp(Rc<RefCell<Log>>);
    impl Dsp for MockDsp {
        fn read(&mut self, addr: u8) -> u8 {
            addr // echo the raw address so we can check pass-through
        }
        fn write(&mut self, addr: u8, val: u8) {
            self.0.borrow_mut().writes.push((addr, val));
        }
        fn tick(&mut self, cycles: u32) {
            self.0.borrow_mut().ticks += cycles;
        }
    }

    let log = Rc::new(RefCell::new(Log::default()));
    let mut s = Spc700::blank();
    s.attach_dsp(Box::new(MockDsp(log.clone())));

    s.write8(0x00F2, 0x42);
    s.write8(0x00F3, 0x7E);
    assert_eq!(log.borrow().writes, vec![(0x42, 0x7E)], "raw $F2 forwarded");
    // The raw $F2 address (incl. mirror bit) is passed to the DSP on read.
    s.write8(0x00F2, 0x93);
    assert_eq!(s.read8(0x00F3), 0x93);
    // Executing an instruction ticks the DSP by that instruction's cycles.
    let _ = s.step();
    assert!(log.borrow().ticks > 0);
}

#[test]
fn stopped_cpu_still_ticks_timers() {
    let mut s = Spc700::blank();
    s.stopped = true;
    let c = s.step();
    assert_eq!(c, 2);
    assert!(s.stopped, "STOP/SLEEP persists until reset");
}
