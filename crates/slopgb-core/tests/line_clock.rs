// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The evidence tables of `docs/hardware-state/line-start-timeline.md` as a
//! test: each row is one rung of a hardware-captured gambatte ladder — the
//! register read `k` dots after the interrupt vector's fetch, and the value
//! the capture shows — run under `LineClock::Derived`.
//!
//! A row marked [`Open`] is one the derived clock does not reproduce yet; the
//! test asserts it still differs, so the change that fixes it has to move the
//! row to [`Met`]. Each open row names the mechanism the derived clock does not
//! model.
//!
//! Skips when the ROM bundle is absent (`test-roms/download.sh`), unless
//! `SLOPGB_REQUIRE_ROMS=1`.

use slopgb_core::debug::LineClock;
use slopgb_core::{CYCLES_PER_FRAME, GameBoy, Model};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Status {
    /// The derived clock returns the captured value.
    Met,
    /// It does not yet; the string names the unmodelled mechanism.
    Open(&'static str),
}
use Status::{Met, Open};

/// `(rom under gambatte/, k, register, mask, captured value, status)`.
/// `k` counts dots from the start of the interrupt vector's first M-cycle to the
/// start of the read's M-cycle; `p` in the comments is the document's sample
/// instant.
type Rung = (&'static str, u64, u16, u8, u8, Status);

#[rustfmt::skip]
const RUNGS: &[Rung] = &[
    // LY changes at p = 0.
    ("lycint_ly/lycint_ly_1_dmg08_cgb04c_out5.gbc", 428, 0xFF44, 0xFF, 0x05, Met),
    ("lycint_ly/lycint_ly_2_dmg08_cgb04c_out6.gbc", 432, 0xFF44, 0xFF, 0x06, Met),
    ("lycint_ly/lycint_ly_ds_1_cgb04c_out5.gbc", 442, 0xFF44, 0xFF, 0x05, Met),
    ("lycint_ly/lycint_ly_ds_2_cgb04c_out6.gbc", 444, 0xFF44, 0xFF, 0x06, Met),
    // LY reads 153 for p in [0, 6).
    ("ly0/lycint152_ly153_1_dmg08_cgb04c_out98.gbc", 428, 0xFF44, 0xFF, 0x98, Met),
    ("ly0/lycint152_ly153_2_dmg08_cgb04c_out99.gbc", 432, 0xFF44, 0xFF, 0x99, Met),
    ("ly0/lycint152_ly153_3_dmg08_cgb04c_out00.gbc", 436, 0xFF44, 0xFF, 0x00, Met),
    ("lcd_offset/offset1_lyc98int_ly_count_1_cgb04c_out99.gbc", 436, 0xFF44, 0xFF, 0x99, Met),
    ("lcd_offset/offset2_lyc98int_ly_count_1_cgb04c_out99.gbc", 436, 0xFF44, 0xFF, 0x99, Met),
    ("lcd_offset/offset3_lyc98int_ly_count_1_cgb04c_out99.gbc", 432, 0xFF44, 0xFF, 0x99, Met),
    ("lcd_offset/offset3_lyc98int_ly_count_2_cgb04c_out9A.gbc", 436, 0xFF44, 0xFF, 0x00, Met),
    // The previous line's LYC flag clears in p (1, 2]; the new one sets by 6.
    ("lycint_lycflag/lycint_lycflag_1_dmg08_cgb04c_out0.gbc", 432, 0xFF41, 0x07, 0x00, Met),
    ("lycint_lycflag/lycint_lycflag_2_dmg08_cgb04c_out6.gbc", 436, 0xFF41, 0x07, 0x06, Met),
    ("lycint_lycflag/lycint_lycflag_3_dmg08_cgb04c_out4.gbc", 884, 0xFF41, 0x07, 0x04, Met),
    ("lycint_lycflag/lycint_lycflag_4_dmg08_cgb04c_out0.gbc", 888, 0xFF41, 0x07, 0x00, Met),
    ("ly0/lycint152_lyc0flag_3_dmg08_cgb04c_outC4.gbc", 1340, 0xFF41, 0xFF, 0xC4, Met),
    ("ly0/lycint152_lyc0flag_4_dmg08_cgb04c_outC0.gbc", 1344, 0xFF41, 0xFF, 0xC0, Met),
    ("lcd_offset/offset1_lyc8fint_m1stat_1_cgb04c_outC4.gbc", 432, 0xFF41, 0xFF, 0xC4, Met),
    ("lcd_offset/offset3_lyc8fint_m1stat_1_cgb04c_outC0.gbc", 432, 0xFF41, 0xFF, 0xC0, Met),
    // Line 153: LYC=153 then LYC=0.
    ("ly0/lycint152_lyc153flag_1_dmg08_cgb04c_outC1.gbc", 432, 0xFF41, 0xFF, 0xC1, Met),
    ("ly0/lycint152_lyc153flag_2_dmg08_cgb04c_outC5.gbc", 436, 0xFF41, 0xFF, 0xC5, Met),
    ("ly0/lycint152_lyc153flag_3_dmg08_cgb04c_outC1.gbc", 440, 0xFF41, 0xFF, 0xC1, Met),
    ("ly0/lycint152_lyc0flag_1_dmg08_cgb04c_outC1.gbc", 440, 0xFF41, 0xFF, 0xC1, Met),
    ("ly0/lycint152_lyc0flag_2_dmg08_cgb04c_outC5.gbc", 444, 0xFF41, 0xFF, 0xC5, Met),
    // Interrupt flags: OAM lines 1-143 at p (1, 2]; LYC, line-0 OAM and
    // VBlank at p (3, 4].
    ("m2int_m2irq/m2int_m2irq_1_dmg08_cgb04c_out0.gbc", 432, 0xFF0F, 0x02, 0x00, Met),
    ("m2int_m2irq/m2int_m2irq_2_dmg08_cgb04c_out2.gbc", 436, 0xFF0F, 0x02, 0x02, Met),
    ("lycint_lycirq/lycint_lycirq_1_dmg08_cgb04c_out1.gbc", 432, 0xFF0F, 0x02, 0x00, Met),
    ("lycint_lycirq/lycint_lycirq_2_dmg08_cgb04c_out3.gbc", 436, 0xFF0F, 0x02, 0x02, Met),
    ("ly0/lycint152_m2irq_1_dmg08_cgb04c_outE0.gbc", 888, 0xFF0F, 0x02, 0x00, Met),
    ("ly0/lycint152_m2irq_2_dmg08_cgb04c_outE2.gbc", 892, 0xFF0F, 0x02, 0x02, Met),
    ("m1/lycint_vblankirq_1_dmg08_cgb04c_out0.gbc", 432, 0xFF0F, 0x01, 0x00, Met),
    ("m1/lycint_vblankirq_2_dmg08_cgb04c_out1.gbc", 436, 0xFF0F, 0x01, 0x01, Met),
    ("lyc153int_m2irq/lyc153int_m2irq_1_dmg08_cgb04c_out0.gbc", 432, 0xFF0F, 0x02, 0x00, Met),
    ("lyc153int_m2irq/lyc153int_m2irq_2_dmg08_cgb04c_out2.gbc", 436, 0xFF0F, 0x02, 0x02, Met),
    ("lcd_offset/offset2_lyc8fint_m1irq_1_cgb04c_outE0.gbc", 432, 0xFF0F, 0x01, 0x00, Met),
    ("lcd_offset/offset2_lyc8fint_m1irq_2_cgb04c_outE3.gbc", 436, 0xFF0F, 0x01, 0x01, Met),
    // Modes: 2 from p (2, 3], 3 from (82, 83], 0 from (254, 255] + SCX,
    // 1 from (3, 4] of line 144.
    ("m2int_m0stat/m2int_m0stat_1_dmg08_cgb04c_out0.gbc", 436, 0xFF41, 0x03, 0x00, Met),
    ("m2int_m0stat/m2int_m0stat_2_dmg08_cgb04c_out2.gbc", 440, 0xFF41, 0x03, 0x02, Met),
    ("m2int_m2stat/m2int_m2stat_1_dmg08_cgb04c_out2.gbc", 60, 0xFF41, 0x03, 0x02, Met),
    ("m2int_m2stat/m2int_m2stat_2_dmg08_cgb04c_out3.gbc", 64, 0xFF41, 0x03, 0x03, Met),
    ("m2int_m3stat/m2int_m3stat_1_dmg08_cgb04c_out3.gbc", 232, 0xFF41, 0x03, 0x03, Met),
    ("m2int_m3stat/m2int_m3stat_2_dmg08_cgb04c_out0.gbc", 236, 0xFF41, 0x03, 0x00, Met),
    ("m2int_m3stat/scx/m2int_scx3_m3stat_1_dmg08_cgb04c_out3.gbc", 232, 0xFF41, 0x03, 0x03, Met),
    ("m2int_m3stat/scx/m2int_scx3_m3stat_2_dmg08_cgb04c_out0.gbc", 236, 0xFF41, 0x03, 0x00, Met),
    ("m2int_m3stat/scx/m2int_scx5_m3stat_1_dmg08_cgb04c_out3.gbc", 236, 0xFF41, 0x03, 0x03, Met),
    ("m2int_m3stat/scx/m2int_scx5_m3stat_2_dmg08_cgb04c_out0.gbc", 240, 0xFF41, 0x03, 0x00, Met),
    ("m1/lycint_m1stat_1_dmg08_cgb04c_out0.gbc", 432, 0xFF41, 0x03, 0x00, Met),
    ("m1/lycint_m1stat_2_dmg08_cgb04c_out1.gbc", 436, 0xFF41, 0x03, 0x01, Met),
    ("lcd_offset/offset2_lyc8fint_m1stat_2_cgb04c_outC1.gbc", 436, 0xFF41, 0xFF, 0xC1, Met),
    ("ly0/lycint152_ly0stat_1_dmg08_cgb04c_outC1.gbc", 884, 0xFF41, 0xFF, 0xC1, Met),
    ("ly0/lycint152_ly0stat_3_dmg08_cgb04c_outC2.gbc", 892, 0xFF41, 0xFF, 0xC2, Met),
    // The CPU grid after a speed switch. `offset3` samples two dots from
    // `offset1`: its mode-0 ladder reads SCX 0 flipped and SCX 1 not at p = 255.
    ("lcd_offset/offset3_lyc99int_m0stat_count_scx0_2_cgb04c_out90.gbc", 684, 0xFF41, 0x03, 0x00, Met),
    ("lcd_offset/offset3_lyc99int_m0stat_count_scx1_1_cgb04c_out90.gbc", 684, 0xFF41, 0x03, 0x03, Met),
    ("lcd_offset/offset1_lyc99int_m0stat_count_scx2_2_cgb04c_out90.gbc", 688, 0xFF41, 0x03, 0x00, Met),
    ("lcd_offset/offset1_lyc99int_m0stat_count_scx3_1_cgb04c_out90.gbc", 688, 0xFF41, 0x03, 0x03, Met),
    ("lcd_offset/offset2_lyc99int_m0stat_count_scx1_2_cgb04c_out90.gbc", 688, 0xFF41, 0x03, 0x00, Met),
    ("lcd_offset/offset2_lyc99int_m0stat_count_scx2_1_cgb04c_out90.gbc", 688, 0xFF41, 0x03, 0x03, Met),
    // LCD enabled in double speed, then left: p = 257 (one sample reads SCX 2
    // flipped, SCX 3 not); one double-speed NOP later p = 255 / 259.
    ("speedchange/speedchange2_lcdoff_m2int_m3stat_scx2_2_cgb04c_out0.gbc", 232, 0xFF41, 0x03, 0x00, Met),
    ("speedchange/speedchange2_lcdoff_m2int_m3stat_scx3_1_cgb04c_out3.gbc", 232, 0xFF41, 0x03, 0x03, Met),
    ("speedchange/speedchange2_lcdoff_nop_m2int_m3stat_scx1_1_cgb04c_out3.gbc", 232, 0xFF41, 0x03, 0x03, Met),
    ("speedchange/speedchange2_lcdoff_nop_m2int_m3stat_scx4_2_cgb04c_out0.gbc", 236, 0xFF41, 0x03, 0x00, Met),
    // CGB writes on the shifted grids: every STAT bit and LYC two dots after
    // the sample; the mode-0 source to p (3, 4], the OAM one to (5, 6], the
    // ending line's LYC match not re-evaluated after p = 0.
    ("lycEnable/late_ff41_enable_lcdoffset1_1_cgb04c_out2.gbc", 444, 0xFF0F, 0x02, 0x02, Met),
    ("lycEnable/late_ff41_enable_lcdoffset1_2_cgb04c_out0.gbc", 448, 0xFF0F, 0x02, 0x00, Met),
    ("lycEnable/late_ff45_enable_lcdoffset1_1_cgb04c_out2.gbc", 440, 0xFF0F, 0x02, 0x02, Met),
    ("lycEnable/late_ff45_enable_lcdoffset1_2_cgb04c_out0.gbc", 444, 0xFF0F, 0x02, 0x00, Met),
    ("m0enable/late_enable_lcdoffset1_1_cgb04c_out2.gbc", 444, 0xFF0F, 0x02, 0x02, Met),
    ("m0enable/late_enable_lcdoffset1_2_cgb04c_out0.gbc", 448, 0xFF0F, 0x02, 0x00, Met),
    ("m2enable/late_enable_lcdoffset3_1_cgb04c_out2.gbc", 444, 0xFF0F, 0x02, 0x02, Met),
    ("m2enable/late_enable_lcdoffset2_2_cgb04c_out0.gbc", 448, 0xFF0F, 0x02, 0x00, Met),
    // Line 0's dot before mode 2: the capture reads mode 0; on CGB mooneye
    // `ppu/stat_irq_blocking` needs it non-zero (see `line_start_mode`).
    ("ly0/lycint152_ly0stat_2_dmg08_cgb04c_outC0.gbc", 888, 0xFF41, 0xFF, 0xC0, Open("contested: mooneye stat_irq_blocking [Cgb]")),
    // Double speed (aligned samples at odd p, `k + 13 - 456 j` after an LYC
    // interrupt and `k + 11 - 456 j` after an OAM one): LY, the previous
    // line's LYC flag and line 153's reset at the single-speed p; the
    // interrupt rises and modes 1, 2 and 3 one dot earlier.
    ("ly0/lycint152_ly153_ds_1_cgb04c_out98.gbc", 442, 0xFF44, 0xFF, 0x98, Met),
    ("ly0/lycint152_ly153_ds_4_cgb04c_out99.gbc", 448, 0xFF44, 0xFF, 0x99, Met),
    ("ly0/lycint152_ly153_ds_5_cgb04c_out00.gbc", 450, 0xFF44, 0xFF, 0x00, Met),
    ("lcd_offset/offset1_lyc8fint_m1stat_ds_1_cgb04c_outC0.gbc", 444, 0xFF41, 0xFF, 0xC0, Met),
    ("m2int_m2irq/m2int_m2irq_ds_1_cgb04c_out1.gbc", 444, 0xFF0F, 0x02, 0x00, Met),
    ("m2int_m2irq/m2int_m2irq_ds_2_cgb04c_out3.gbc", 446, 0xFF0F, 0x02, 0x02, Met),
    ("m2int_m0stat/m2int_m0stat_ds_1_cgb04c_out0.gbc", 446, 0xFF41, 0x03, 0x00, Met),
    ("m2int_m0stat/m2int_m0stat_ds_2_cgb04c_out2.gbc", 448, 0xFF41, 0x03, 0x02, Met),
    ("m2int_m2stat/m2int_m2stat_ds_1_cgb04c_out2.gbc", 70, 0xFF41, 0x03, 0x02, Met),
    ("m2int_m2stat/m2int_m2stat_ds_2_cgb04c_out3.gbc", 72, 0xFF41, 0x03, 0x03, Met),
    ("m1/lycint143_m1irq_ds_1_cgb04c_out0.gbc", 444, 0xFF0F, 0x01, 0x00, Met),
    ("m1/lycint143_m1irq_ds_2_cgb04c_out3.gbc", 446, 0xFF0F, 0x01, 0x01, Met),
    ("ly0/lycint152_ly0stat_ds_2_cgb04c_outC1.gbc", 900, 0xFF41, 0xFF, 0xC1, Met),
    ("ly0/lycint152_ly0stat_ds_3_cgb04c_outC2.gbc", 902, 0xFF41, 0xFF, 0xC2, Met),
    ("ly0/lycint152_lyc153irq_ds_1_cgb04c_outE0.gbc", 444, 0xFF0F, 0x02, 0x00, Met),
    ("ly0/lycint152_lyc153irq_ds_2_cgb04c_outE2.gbc", 446, 0xFF0F, 0x02, 0x02, Met),
];

fn rom_root() -> Option<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-roms/game-boy-test-roms-v7.0/gambatte");
    if root.is_dir() {
        return Some(root);
    }
    assert!(
        std::env::var("SLOPGB_REQUIRE_ROMS").is_err(),
        "gambatte ROMs missing under {}",
        root.display()
    );
    None
}

/// The value the load from `reg` whose M-cycle starts `k` dots into the first interrupt
/// service routine returned, or `None` if there is no such read.
fn read_at(rom: Vec<u8>, k: u64, reg: u16) -> Option<u8> {
    let mut gb = GameBoy::new(Model::Cgb, rom).expect("load rom");
    gb.set_line_clock(LineClock::Derived);
    let limit = 12 * u64::from(CYCLES_PER_FRAME);
    let mut isr: Option<u64> = None;
    while gb.cycles() < limit {
        let before = gb.cpu_regs();
        let ime = gb.ime() || gb.ime_pending();
        // The register an `ldh a,(n)` / `ldh a,(c)` / `ld a,(nn)` at PC reads.
        let op = gb.debug_read(before.pc);
        let n = gb.debug_read(before.pc.wrapping_add(1));
        let nn = u16::from(n) | (u16::from(gb.debug_read(before.pc.wrapping_add(2))) << 8);
        let reads = match op {
            0xF0 => Some(0xFF00 | u16::from(n)),
            0xF2 => Some(0xFF00 | u16::from(before.c)),
            0xFA => Some(nn),
            _ => None,
        };
        gb.step();
        let mlen: u64 = if gb.double_speed() { 2 } else { 4 };
        let after = gb.cpu_regs();
        match isr {
            // A dispatch plus the STAT vector's first instruction: IME drops
            // and the return address is pushed. The routine starts where
            // that instruction's first M-cycle does.
            None if ime && !gb.ime() && after.sp != before.sp => {
                let first = match gb.debug_read(0x48) {
                    0xC3 => 4, // jp nn
                    0x3E => 2, // ld a,n
                    0x3C => 1, // inc a
                    op => panic!("unexpected STAT vector opcode {op:02X}"),
                };
                isr = Some(gb.cycles() - first * mlen);
            }
            // The read is the instruction's last M-cycle.
            Some(t0) if reads == Some(reg) => {
                let at = gb.cycles() - mlen - t0;
                if at == k {
                    return Some(after.a);
                }
                if at > k {
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

#[test]
fn derived_clock_reproduces_the_captured_rungs() {
    let Some(root) = rom_root() else {
        return;
    };
    let mut wrong = Vec::new();
    for &(rel, k, reg, mask, want, status) in RUNGS {
        let rom = std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let got = read_at(rom, k, reg).map(|v| v & mask);
        let met = got == Some(want);
        match (status, met) {
            (Met, true) | (Open(_), false) => {}
            (Met, false) => wrong.push(format!("{rel} k={k}: want {want:02X}, got {got:02X?}")),
            (Open(why), true) => wrong.push(format!(
                "{rel} k={k}: now reproduced — move it to Met (was open: {why})"
            )),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_open_rung_names_its_mechanism() {
    for &(rel, _, _, _, _, status) in RUNGS {
        if let Open(why) = status {
            assert!(!why.is_empty(), "{rel}");
        }
    }
}
