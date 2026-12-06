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
    // A halted CGB takes the mode-1 rise at p (3, 4] on the p = 10 sample, one
    // M-cycle after the DMG: its handler reads the next LY one read earlier.
    ("halt/m1int_ly_1_dmg08_cgb04c_out90.gbc", 424, 0xFF44, 0xFF, 0x90, Met),
    ("halt/m1int_ly_2_dmg08_out90_cgb04c_out91.gbc", 428, 0xFF44, 0xFF, 0x91, Met),
    // A CGB LYC write that ends a match takes the STAT line down on the
    // comparator's next dot (every fourth, with the line's own compare): the
    // mode-0 rise at p (255, 256] + SCX finds a gap only if that dot is
    // before it.
    ("m0enable/lycdisable_ff45_1_dmg08_cgb04c_out2.gbc", 488, 0xFF0F, 0x02, 0x02, Met),
    ("m0enable/lycdisable_ff45_2_dmg08_out2_cgb04c_out0.gbc", 488, 0xFF0F, 0x02, 0x00, Met),
    ("m0enable/lycdisable_ff45_scx1_1_dmg08_cgb04c_out2.gbc", 492, 0xFF0F, 0x02, 0x02, Met),
    ("m0enable/lycdisable_ff45_scx1_2_dmg08_out2_cgb04c_out0.gbc", 492, 0xFF0F, 0x02, 0x00, Met),
    ("m0enable/lycdisable_ff45_scx2_1_dmg08_cgb04c_out2.gbc", 492, 0xFF0F, 0x02, 0x02, Met),
    ("m0enable/lycdisable_ff45_scx2_2_dmg08_out2_cgb04c_out0.gbc", 492, 0xFF0F, 0x02, 0x00, Met),
    ("m0enable/lycdisable_ff45_scx3_1_dmg08_cgb04c_out2.gbc", 492, 0xFF0F, 0x02, 0x02, Met),
    ("m0enable/lycdisable_ff45_scx3_2_dmg08_out2_cgb04c_out0.gbc", 492, 0xFF0F, 0x02, 0x00, Met),
    // HALT with IE & IF set and IME clear does not hold, and the `ld a,(nn)`
    // after it runs with its opcode read twice: it reads $80FA, the eleventh
    // byte of the HBlank-DMA block. An HBlank starting in the M-cycle after
    // HALT's prefetch has not copied it by then; one starting in the prefetch
    // has.
    ("dma/hdma_late_if_and_ie_halt_1_cgb04c_out00.gbc", 240, 0x0080, 0xFF, 0x00, Met),
    ("dma/hdma_late_if_and_ie_halt_2_cgb04c_out02.gbc", 280, 0x0080, 0xFF, 0x02, Met),
    // Double speed: the ending line's LYC match still holds the STAT line
    // for a write sampled at p = 1, not for one at 3.
    ("miscmstatirq/m1statwirq_trigger_ly94_lyc94_40_50_ds_1_cgb04c_outE0.gbc", 452, 0xFF0F, 0x02, 0x00, Met),
    ("miscmstatirq/m1statwirq_trigger_ly94_lyc94_40_50_ds_2_cgb04c_outE2.gbc", 454, 0xFF0F, 0x02, 0x02, Met),
    // Line 0's mode-1 source ends for a late enable at p (2, 3].
    ("m1/m1irq_late_enable_1_dmg08_cgb04c_out2.gbc", 892, 0xFF0F, 0x02, 0x02, Met),
    ("m1/m1irq_late_enable_2_dmg08_out2_cgb04c_out0.gbc", 896, 0xFF0F, 0x02, 0x00, Met),
    // Line 144: the OAM source holds the STAT line from its rise to the
    // mode-1 start, so with both enabled mode 1 raises nothing.
    ("m1/m2m1irq_ifw_1_dmg08_cgb04c_out3.gbc", 440, 0xFF0F, 0x03, 0x03, Met),
    ("m1/m2m1irq_ifw_2_dmg08_cgb04c_out1.gbc", 444, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2disable_lycdisable_1_dmg08_cgb04c_out3.gbc", 440, 0xFF0F, 0x03, 0x03, Met),
    ("m1/m1irq_m2disable_lycdisable_2_dmg08_out3_cgb04c_out1.gbc", 444, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2disable_lycdisable_3_dmg08_cgb04c_out1.gbc", 448, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2enable_lyc_1_dmg08_cgb04c_out1.gbc", 440, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2enable_lyc_2_dmg08_out1_cgb04c_out3.gbc", 444, 0xFF0F, 0x03, 0x03, Met),
    ("m1/m1irq_m2enable_lyc_3_dmg08_cgb04c_out3.gbc", 448, 0xFF0F, 0x03, 0x03, Met),
    ("m1/m2m1irq_ifw_ds_2_cgb04c_out1.gbc", 450, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2disable_lycdisable_ds_1_cgb04c_out3.gbc", 450, 0xFF0F, 0x03, 0x03, Met),
    ("m1/m1irq_m2disable_lycdisable_ds_2_cgb04c_out1.gbc", 452, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2enable_lyc_ds_1_cgb04c_out1.gbc", 450, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2enable_lyc_ds_2_cgb04c_out3.gbc", 452, 0xFF0F, 0x03, 0x03, Met),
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
fn read_at(model: Model, rom: Vec<u8>, k: u64, reg: u16) -> Option<u8> {
    let mut gb = GameBoy::new(model, rom).expect("load rom");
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
        let got = read_at(Model::Cgb, rom, k, reg).map(|v| v & mask);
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

/// DMG rungs, `k` from the first interrupt routine like [`RUNGS`]. A halted
/// stream's read sits at a `k` that moves with the wake, so a row is met only
/// if the wake lands on the captured M-cycle.
#[rustfmt::skip]
const DMG_RUNGS: &[Rung] = &[
    // HALT one M-cycle before the mode-0 rise (SCX 3, `p (258, 259]`): the
    // M-cycle after HALT's prefetch does not take a flag set inside it, so
    // the wake is one M-cycle later than from a HALT executed earlier
    // (`_1b` reads mode 0 at the same `k`, `_1c` mode 2 one read on).
    ("halt/late_m0irq_halt_m0stat_scx3_1c_dmg08_cgb04c_out2.gbc", 440, 0xFF41, 0x03, 0x02, Met),
    ("halt/late_m0irq_halt_m0stat_scx3_2a_dmg08_cgb04c_out0.gbc", 436, 0xFF41, 0x03, 0x00, Met),
    ("halt/late_m0irq_halt_m0stat_scx3_2b_dmg08_cgb04c_out2.gbc", 440, 0xFF41, 0x03, 0x02, Met),
    ("halt/late_m0int_halt_m0stat_scx3_2a_dmg08_cgb04c_out0.gbc", 436, 0xFF41, 0x03, 0x00, Met),
    ("halt/late_m0int_halt_m0stat_scx3_2b_dmg08_cgb04c_out2.gbc", 440, 0xFF41, 0x03, 0x02, Met),
    // Line 144 with the OAM and mode-1 sources (see `RUNGS`): a DMG write is
    // effective on its sample, so the `_2` rungs differ from `cgb04c`.
    ("m1/m2m1irq_ifw_2_dmg08_cgb04c_out1.gbc", 444, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2disable_lycdisable_2_dmg08_out3_cgb04c_out1.gbc", 444, 0xFF0F, 0x03, 0x03, Met),
    ("m1/m1irq_m2disable_lycdisable_3_dmg08_cgb04c_out1.gbc", 448, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2enable_lyc_1_dmg08_cgb04c_out1.gbc", 440, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2enable_lyc_2_dmg08_out1_cgb04c_out3.gbc", 444, 0xFF0F, 0x03, 0x01, Met),
    ("m1/m1irq_m2enable_lyc_3_dmg08_cgb04c_out3.gbc", 448, 0xFF0F, 0x03, 0x03, Met),
];

#[test]
fn derived_clock_reproduces_the_captured_dmg_rungs() {
    let Some(root) = rom_root() else {
        return;
    };
    for &(rel, k, reg, mask, want, _) in DMG_RUNGS {
        let rom = std::fs::read(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let got = read_at(Model::Dmg, rom, k, reg).map(|v| v & mask);
        assert_eq!(got, Some(want), "{rel} k={k}");
    }
}

/// `(rom under the bundle root, model, n, k, mask, captured FF41)`: the FF41
/// read whose M-cycle starts `k` dots after the start of the M-cycle of the
/// ROM's `n`-th LCD-enabling FF40 write (counted from 0).
type LcdOnRung = (&'static str, Model, usize, u64, u8, u8);

/// The LCD-on line: FF41 reads mode 0 from `k = 251 + SCX` in single speed —
/// a dot before the mode-0 interrupt (`enable_display/ly0_m0irq_scx{0,1}_{1,2}`:
/// FF0F clear at `k` = 248 / 252, set at 252 / 256) — and from `252 + SCX` in
/// double speed, with it (`ly0_m0irq_scx{0,1}_ds_{1,2}`: 250 / 252, 252 / 254).
/// The age `stat-mode` ladders read FF41 at `k` = 248, 252, 256 (248..258 by
/// 2 in double speed) for SCX 0..9, one LCD enable per rung.
#[rustfmt::skip]
const LCD_ON_RUNGS: &[LcdOnRung] = &[
    ("gambatte/enable_display/ly0_late_scx7_m3stat_scx1_2_dmg08_cgb04c_out84.gbc", Model::Dmg, 0, 252, 0x03, 0x00),
    ("gambatte/enable_display/ly0_late_scx7_m3stat_scx1_2_dmg08_cgb04c_out84.gbc", Model::Cgb, 0, 252, 0x03, 0x00),
    // SCX 1 at k = 252: mode 0; SCX 2 at 252: mode 3.
    ("age-test-roms/stat-mode/stat-mode-dmgC-cgbBC.gb", Model::Dmg, 4, 252, 0x03, 0x00),
    ("age-test-roms/stat-mode/stat-mode-dmgC-cgbBC.gb", Model::Cgb, 4, 252, 0x03, 0x00),
    ("age-test-roms/stat-mode/stat-mode-dmgC-cgbBC.gb", Model::Cgb, 7, 252, 0x03, 0x03),
    // Double speed: SCX 0 at 250 mode 3, at 252 mode 0; SCX 1 at 252 mode 3,
    // at 254 mode 0; SCX 6 at 256 mode 3, at 258 mode 0.
    ("age-test-roms/stat-mode/stat-mode-ds-cgbBCE.gb", Model::Cgb, 1, 250, 0x03, 0x03),
    ("age-test-roms/stat-mode/stat-mode-ds-cgbBCE.gb", Model::Cgb, 2, 252, 0x03, 0x00),
    ("age-test-roms/stat-mode/stat-mode-ds-cgbBCE.gb", Model::Cgb, 8, 252, 0x03, 0x03),
    ("age-test-roms/stat-mode/stat-mode-ds-cgbBCE.gb", Model::Cgb, 9, 254, 0x03, 0x00),
    ("age-test-roms/stat-mode/stat-mode-ds-cgbBCE.gb", Model::Cgb, 40, 256, 0x03, 0x03),
    ("age-test-roms/stat-mode/stat-mode-ds-cgbBCE.gb", Model::Cgb, 41, 258, 0x03, 0x00),
];

/// FF41 as read `k` dots after the `n`-th LCD-enabling write's M-cycle starts.
fn lcd_on_read(model: Model, rom: Vec<u8>, n: usize, k: u64) -> Option<u8> {
    let mut gb = GameBoy::new(model, rom).expect("load rom");
    gb.set_line_clock(LineClock::Derived);
    let limit = 700 * u64::from(CYCLES_PER_FRAME);
    let (mut seen, mut on) = (0, None);
    while gb.cycles() < limit {
        let r = gb.cpu_regs();
        let (op, imm) = (gb.debug_read(r.pc), gb.debug_read(r.pc.wrapping_add(1)));
        let was_on = gb.debug_read(0xFF40) & 0x80 != 0;
        gb.step();
        let mlen: u64 = if gb.double_speed() { 2 } else { 4 };
        let start = gb.cycles() - mlen;
        if op == 0xE0 && imm == 0x40 && !was_on && r.a & 0x80 != 0 {
            if seen == n {
                on = Some(start);
            }
            seen += 1;
        } else if let (Some(w), 0xF0, 0x41) = (on, op, imm) {
            if start - w == k {
                return Some(gb.cpu_regs().a);
            }
            if start - w > k {
                return None;
            }
        }
    }
    None
}

#[test]
fn derived_clock_reproduces_the_lcd_on_line_rungs() {
    let Some(root) = rom_root() else {
        return;
    };
    for &(rel, model, n, k, mask, want) in LCD_ON_RUNGS {
        let path = root.join("..").join(rel);
        let rom = std::fs::read(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let got = lcd_on_read(model, rom, n, k).map(|v| v & mask);
        assert_eq!(got, Some(want), "{rel} [{model:?}] enable {n} k={k}");
    }
}

#[test]
fn every_open_rung_names_its_mechanism() {
    for &(rel, _, _, _, _, status) in RUNGS {
        if let Open(why) = status {
            assert!(!why.is_empty(), "{rel}");
        }
    }
}
