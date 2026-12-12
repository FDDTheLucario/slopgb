// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Hardware model selection and per-model post-boot state.

/// Which physical Game Boy we are emulating.
///
/// Models differ in initial (post-boot-ROM) CPU/hardware-register state, in
/// a handful of timing details, and (CGB/AGB) in the whole color subsystem.
/// Mooneye test ROM filename suffixes map onto these:
/// `-dmg0`→[`Model::Dmg0`], `-dmgABC`/`-dmgABCmgb`→[`Model::Dmg`],
/// `-mgb`→[`Model::Mgb`], `-S`/`-sgb`→[`Model::Sgb`], `-sgb2`→[`Model::Sgb2`],
/// `-GS`→DMG+SGB, `-C`/`-cgb`/`-cgbABCDE`→[`Model::Cgb`], `-A`→[`Model::Agb`].
/// [`Model::CgbE`] has no mooneye suffix of its own; harnesses route ROMs
/// whose references name revision E to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Model {
    /// Original DMG, early revision 0 boot ROM.
    Dmg0,
    /// DMG revisions A/B/C — "the" Game Boy.
    Dmg,
    /// Game Boy Pocket.
    Mgb,
    /// Super Game Boy.
    Sgb,
    /// Super Game Boy 2.
    Sgb2,
    /// Game Boy Color. Canonical revision: CPU CGB C (CGB-CPU-04) — the
    /// revision the bulk of the reference corpus (gambatte `cgb04c`,
    /// mealybug `_cgb_c`) was captured on; see docs/ARCHITECTURE.md
    /// §CGB revision policy. Revision-agnostic suffixes (`-cgbABCDE`)
    /// also map here.
    Cgb,
    /// Game Boy Color, CPU CGB E (CGB-CPU-06): [`Model::Cgb`] with the
    /// revision-E deltas at the sites where CGB C and E differ
    /// (docs/ARCHITECTURE.md §CGB revision policy lists which are modelled).
    /// Same boot ROM hand-off as [`Model::Cgb`] (mooneye
    /// `misc/boot_*-cgbABCDE`).
    CgbE,
    /// Game Boy Advance running in CGB mode.
    Agb,
}

impl Model {
    /// True for models with the color PPU and CGB-only hardware
    /// (VRAM/WRAM banking, palettes, HDMA, double speed).
    pub fn is_cgb(self) -> bool {
        matches!(self, Model::Cgb | Model::CgbE | Model::Agb)
    }

    /// True for the Super Game Boy models — the ones whose PPU carries the SGB
    /// command/colorization view and that accept a SNES-side coprocessor.
    pub fn is_sgb(self) -> bool {
        matches!(self, Model::Sgb | Model::Sgb2)
    }
}

/// Exact machine state at the moment the boot ROM hands control to the
/// cartridge (PC=0x100). One table entry per [`Model`].
///
/// `div_counter` is the internal 16-bit DIV counter value, which encodes how
/// long the boot ROM ran — several mooneye `boot_div*` tests measure it.
#[derive(Debug, Clone, Copy)]
pub struct PostBootState {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
    pub div_counter: u16,
    /// Initial values for FF00..=FF7F and FFFF where they differ from the
    /// peripheral reset defaults: (address, value) pairs applied in order.
    pub hwio: &'static [(u16, u8)],
    /// 2 MHz cycles of extra channel-1 duty advance the install passes to
    /// the APU at hand-off: the boot ROM's chime leaves the beep
    /// mid-duty-cycle. The DMG-cart value on CGB, like `lcd_phase_dots`.
    ///
    /// Pinned two-sided on both models by gambatte `sound/ch1_init_pos_1..8`:
    /// DMG wants sound on rungs 2-5 where CGB wants it on 8-3.
    pub beep_duty_advance: u16,
    /// Frame-sequencer step (`Apu::set_post_boot_div_step`) the install
    /// passes at hand-off on the DMG family; it is not 0 at PC=$0100. The
    /// CGB / AGB install derives it from DIV instead
    /// (`Interconnect::apply_post_boot_state`), which this field leaves unused.
    ///
    /// Pinned two-sided by gambatte `sound/ch2_init_env_counter_timing_1..4`:
    /// DMG wants step before rung 2 and CGB before rung 4.
    pub apu_div_step: u8,
    /// PPU position at hand-off, in dots from the start of a steady frame
    /// (line = dots / 456, dot-in-line = dots % 456). The boot ROM enabled
    /// the LCD long before PC=0x100, so the machine starts mid-frame; the
    /// interconnect warms the PPU up to exactly this position.
    pub lcd_phase_dots: u32,
}

/// Wave RAM as left by a DMG/MGB/SGB boot (hardware leaves it random; this
/// is one frequently observed DMG power-up pattern, used for determinism —
/// mooneye `boot_hwio-*` masks wave RAM out).
const WAVE_RAM_DMG: [u8; 16] = [
    0x84, 0x40, 0x43, 0xAA, 0x2D, 0x78, 0x92, 0x3C, 0x60, 0x59, 0x59, 0xB0, 0x34, 0xB8, 0x2E, 0xDA,
];

/// CGB boot ROM initialises wave RAM to a 00/FF pattern (Pan Docs,
/// "Power-up sequence").
const WAVE_RAM_CGB: [u8; 16] = [
    0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF,
];

/// Builds the shared part of every hwio table. The APU writes replay the
/// boot ROM's audio setup in its write order (NR52 power first), so the
/// APU's internal state (channel 1 beep on the models that beep, frame
/// sequencer reset) comes out right rather than being forced.
macro_rules! hwio_table {
    (p1: $p1:expr, beep: $b13:expr, $b14:expr, wave: $w:expr, obp: $obp:expr, dma: $dma:expr) => {
        &[
            (0xFF00, $p1),
            (0xFF01, 0x00),
            (0xFF02, 0x00),
            (0xFF05, 0x00),
            (0xFF06, 0x00),
            (0xFF07, 0x00),
            // IF: the boot ROM ran with the LCD on and no handlers, so a
            // vblank request is pending (boot_hwio-* expect $E1).
            (0xFF0F, 0xE1),
            (0xFF26, 0x80),
            (0xFF11, 0x80),
            (0xFF12, 0xF3),
            (0xFF25, 0xF3),
            (0xFF24, 0x77),
            (0xFF13, $b13),
            (0xFF14, $b14),
            (0xFF30, $w[0]),
            (0xFF31, $w[1]),
            (0xFF32, $w[2]),
            (0xFF33, $w[3]),
            (0xFF34, $w[4]),
            (0xFF35, $w[5]),
            (0xFF36, $w[6]),
            (0xFF37, $w[7]),
            (0xFF38, $w[8]),
            (0xFF39, $w[9]),
            (0xFF3A, $w[10]),
            (0xFF3B, $w[11]),
            (0xFF3C, $w[12]),
            (0xFF3D, $w[13]),
            (0xFF3E, $w[14]),
            (0xFF3F, $w[15]),
            (0xFF42, 0x00),
            (0xFF43, 0x00),
            (0xFF45, 0x00),
            (0xFF47, 0xFC),
            (0xFF48, $obp),
            (0xFF49, $obp),
            (0xFF4A, 0x00),
            (0xFF4B, 0x00),
            // FF46 is the OAM DMA register *file value*, not a write (a
            // write would start a transfer); the interconnect installs it
            // directly.
            (0xFF46, $dma),
        ]
    };
}

/// DMG-family boot: P1 both columns selected ($CF), channel-1 beep left
/// playing (NR52 reads $F1). No boot ROM writes FF46, FF48 or FF49 (the
/// dumps run from power-on, `tests/bootrom.rs`) and every `boot_hwio` masks
/// them: the DMA register is $FF, Pan Docs' value at $0100 (Power Up
/// Sequence, hardware registers); OBP0 / OBP1 are $FF, one of the two values
/// Pan Docs says the uninitialised registers tend to hold (oracle only: a
/// read of them before any write, on hardware, would settle it).
///
/// The beep frequency is the **second** of the boot ROM's two chime notes:
/// `dmg_boot.bin` calls its NR13/NR14 helper (`$00CB`: `ldh ($13),a; ld
/// a,$87; ldh ($14),a`) with `$83` at `$007E` and again with `$C1` at
/// `$0088`, so hand-off leaves NR13 = $C1 and the channel free-running at
/// `freq = $7C1` — one duty step every 63 M-cycles. See
/// [`Model::post_boot_state`] for what pins it.
const HWIO_DMG: &[(u16, u8)] =
    hwio_table!(p1: 0x00, beep: 0xC1, 0x87, wave: WAVE_RAM_DMG, obp: 0xFF, dma: 0xFF);

/// SGB boot: P1 deselected ($FF), frequency written to NR13/NR14 but never
/// triggered (NR52 reads $F0 — boot_hwio-S).
const HWIO_SGB: &[(u16, u8)] =
    hwio_table!(p1: 0x30, beep: 0xC1, 0x07, wave: WAVE_RAM_DMG, obp: 0xFF, dma: 0xFF);

/// The SGB / SGB2 hand-off at send phase 0, as a frame dot (line 153 dot
/// 136): the dumped boot ROMs run from power-on (`tests/bootrom.rs`). Every
/// header adds `4 × sgb_send_phase` dots to it and T-cycles to DIV
/// (`interconnect/boot.rs`).
const SGB_HANDOFF_DOT: u32 = 69904;

/// CGB/AGB boot with a DMG cart: P1 deselected ($FF), beep on (NR52 $F1),
/// 00/FF wave pattern (misc/boot_hwio-C). OBP0/OBP1 = $00 and DMA register
/// $00: no boot ROM writes them, Pan Docs gives $00 for the DMA register and
/// calls OBP0/OBP1 uninitialised (oracle only, as on the DMG).
const HWIO_CGB: &[(u16, u8)] =
    hwio_table!(p1: 0x30, beep: 0xC1, 0x87, wave: WAVE_RAM_CGB, obp: 0x00, dma: 0x00);

/// The colour boot ROM's hand-off of a CGB-flagged cart, line 144 dot 164,
/// as a frame dot. The read sample of the hand-off M-cycle is `p` 170 on
/// line 144's clock (dot + 6, `docs/hardware-state/line-start-timeline.md`).
/// Pinned on CPU CGB C by gambatte `display_startstate`:
/// `stat_1_cgb04c_out87` (mode 3 at line 0 `p` 254, so `p` ≤ 170) and
/// `stat_scx3_2_cgb04c_out84` (mode 0 at `p` 258 with SCX 3, so `p` ≥ 170);
/// the other six `stat*_cgb04c` rows fall inside. CPU CGB E runs the same
/// boot ROM.
const CGB_CART_HANDOFF_DOT: u32 = 144 * 456 + 164;

/// The compatibility tail a DMG cart runs after the colour boot ROM's last
/// LCD wait (KEY0, OPRI, the compatibility palettes: Pan Docs, Power Up
/// Sequence), in dots. It moves the PPU and the divider together, so it is
/// the same 2012 the caller (`Interconnect::apply_post_boot_state`)
/// subtracts as `0x7DC` for a CGB-flagged cart. Pinned two-sided through
/// the AGS: gbmicrotest `002-vram_locked.s` AGS note 474 (LY `$99` at line
/// 153 `p` 6, so `p` ≤ 362) and `000-oam_lock.s` AGS note 586 (OAM locked at
/// line 0 `p` 2, so `p` ≥ 362) put a DMG cart at line 148 `p` 362, 2012 dots
/// after the AGB's CGB-cart hand-off (line 144 `p` 174: CPU CGB C's plus
/// [`AGB_INC_B_DOTS`]). The divider agrees:
/// gambatte `div/start_inc_{1,2}_cgb04c` (CGB cart) and mooneye
/// `misc/boot_div-cgbABCDE` (DMG cart, licensee `$33`) differ by 2008. The
/// licensee check runs for every cart before the boot ROM switches the LCD
/// on, so it moves the divider and not the PPU, and licensee `$00` takes one
/// M-cycle more than `$33`: without that M-cycle the licensee-`$00`
/// CGB-flagged rows `div/start_inc_2`, `tima/tc00_start_2` and ten
/// `sound/*_counter_timing_*` [cgb04c] fail; gbmicrotest
/// `004-tima_boot_phase` (AGS, a DMG cart) agrees mod 4 M-cycles.
const DMG_CART_TAIL_DOTS: u32 = 2012;

/// The AGB boot ROM's one extra instruction after the last LCD wait: an
/// `inc b` that marks the AGB in B, one M-cycle. Pan Docs (Power Up
/// Sequence) calls it "the last operation to touch the flags", so it follows
/// every polling wait. mooneye `misc/boot_div-A` reads the divider 4
/// T-cycles ahead of `misc/boot_div-cgbABCDE`'s ladder on the same header.
/// The PPU moves with it for a DMG cart: the AGS notes above put the AGB at
/// `p` 362, and the wilbertpol `acceptance/gpu/stat_irq_blocking` [Cgb]
/// fails a CPU CGB C there (`model_tests`). No row compares the CGB-cart
/// positions: the `display_startstate` `stat*` ROMs on an AGB would, reading
/// 84 for every `_1` ROM.
const AGB_INC_B_DOTS: u32 = 4;

impl Model {
    /// PPU position at hand-off of a DMG-mode cart on a CGB-family model,
    /// in dots from the start of a steady frame (the `lcd_phase_dots`
    /// convention). Called by [`Model::post_boot_state`] for `Cgb`, `CgbE`
    /// and `Agb` only; the caller warms the PPU up to exactly this position,
    /// less `0x7DC` dots for a CGB-flagged cart.
    ///
    /// One clock runs the PPU and the divider through the boot ROM, so each
    /// boot path is the CGB-cart hand-off plus the instructions it runs after
    /// the last LCD wait: the DMG cart's compatibility tail and the AGB's
    /// `inc b`. CPU CGB C and E land at line 148 dot 352 (`p` 358), the AGB
    /// at dot 356.
    fn cgb_lcd_phase_dots(self) -> u32 {
        let inc_b = if self == Model::Agb {
            AGB_INC_B_DOTS
        } else {
            0
        };
        CGB_CART_HANDOFF_DOT + DMG_CART_TAIL_DOTS + inc_b
    }

    /// Post-boot state table for this model.
    ///
    /// CPU registers come from the mooneye `boot_regs-*` assertions.
    ///
    /// `div_counter` is pinned by the `boot_div*` sources: with the
    /// tick-then-access bus contract the first DIV read of e.g.
    /// `boot_div-dmgABCmgb` lands on M-cycle 14 after hand-off and must
    /// observe $AC "immediately after an increment", which together with the
    /// later phase-shifted reads confines the counter at hand-off to a
    /// 4-T-cycle window; the value ≡ 0 (mod 4) is chosen because the CPU
    /// M-cycle grid and the DIV counter share the same crystal from reset.
    /// For SGB/SGB2 the table holds the earliest of the eight hand-offs the
    /// header can give, DIV and `lcd_phase_dots` together: the interconnect
    /// adds the header's send phase (`sgb_send_phase` in
    /// `interconnect/boot.rs`, the SGB boot ROM's own timing).
    ///
    /// `lcd_phase_dots` is pinned (DMG ABC/MGB) by the gbmicrotest
    /// poweron_stat/ly/oam/vram comment tables (captured on a DMG-CPU-08):
    /// the boot ROM hands off exactly 60 dots before the start of line 0,
    /// i.e. 70224 - 60 = 70164 — inside the coarser window the LY/STAT
    /// bytes of mooneye `boot_hwio-*` allow (DMG ABC reads STAT=$80 at dot
    /// 4556 and LY=$0A at dot 4760 after hand-off → [70028,70224)∪[0,8)).
    /// DMG0 reads STAT=$83/LY=$01 (→ window [66208,66376)); the dumped DMG0
    /// boot ROM, run from power-on, hands off at 66212 (line 145 dot 92)
    /// with the DIV `boot_div-dmg0` pins (`tests/bootrom.rs`, the run that
    /// gives the DMG its gbmicrotest-pinned 70164). The SGB boot ROM, run
    /// likewise, hands off at 69904 plus its send phase (line 153 dot 136 to
    /// 164); `boot_hwio-S` masks LY and STAT, so only the boot ROM fixes it.
    /// CGB/AGB
    /// hands off inside vblank (LY in the $90-$94 range per the hardware
    /// reports in gbdev/pandocs#426). The table stores the hand-off of a
    /// **DMG cart with the mooneye header** (the boot ROM hands a
    /// CGB-flagged cart off 0x7DC T-cycles earlier, and its palette choice
    /// moves DIV, and a DMG cart's hand-off, with the header — see
    /// `Interconnect::apply_post_boot_state`).
    ///
    /// `div_counter` is pinned by mooneye misc/boot_div-cgbABCDE/-A. The CGB/AGB
    /// `lcd_phase_dots` comes from [`Model::cgb_lcd_phase_dots`]; the LCD
    /// position of a CGB-flagged cart is measured by the gambatte
    /// display_startstate cgb04c rows, and a DMG cart is handed off 0x7DC dots
    /// after it (`Interconnect::apply_post_boot_state`). Evidence:
    /// docs/hardware-state/ppu-timing.md, "Post-boot LCD phase";
    /// `tests/bootrom.rs` holds both.
    #[expect(
        clippy::too_many_lines,
        reason = "the per-model post-boot register table"
    )]
    pub fn post_boot_state(self) -> PostBootState {
        // Common fields; per-model values below.
        let base = PostBootState {
            a: 0,
            f: 0,
            b: 0,
            c: 0,
            d: 0,
            e: 0,
            h: 0,
            l: 0,
            sp: 0xFFFE,
            pc: 0x0100,
            div_counter: 0,
            hwio: HWIO_DMG,
            lcd_phase_dots: 70164,
            beep_duty_advance: 860,
            apu_div_step: 1,
        };
        match self {
            // boot_regs-dmg0, boot_div-dmg0, boot_hwio-dmg0.
            Model::Dmg0 => PostBootState {
                a: 0x01,
                f: 0x00,
                b: 0xFF,
                c: 0x13,
                d: 0x00,
                e: 0xC1,
                h: 0x84,
                l: 0x03,
                div_counter: 0x182C,
                lcd_phase_dots: 66212,
                ..base
            },
            // boot_regs-dmgABC, boot_div-dmgABCmgb, boot_hwio-dmgABCmgb.
            Model::Dmg => PostBootState {
                a: 0x01,
                f: 0xB0,
                b: 0x00,
                c: 0x13,
                d: 0x00,
                e: 0xD8,
                h: 0x01,
                l: 0x4D,
                div_counter: 0xABC8,
                ..base
            },
            // boot_regs-mgb; same boot ROM timing as DMG ABC
            // (boot_div-dmgABCmgb and boot_hwio-dmgABCmgb pass on MGB).
            Model::Mgb => PostBootState {
                a: 0xFF,
                f: 0xB0,
                b: 0x00,
                c: 0x13,
                d: 0x00,
                e: 0xD8,
                h: 0x01,
                l: 0x4D,
                div_counter: 0xABC8,
                ..base
            },
            // boot_regs-sgb, boot_div-S/boot_div2-S (header-dependent
            // base — see the method docs), boot_hwio-S.
            Model::Sgb => PostBootState {
                a: 0x01,
                f: 0x00,
                b: 0x00,
                c: 0x14,
                d: 0x00,
                e: 0x00,
                h: 0xC0,
                l: 0x60,
                div_counter: 0xD840,
                hwio: HWIO_SGB,
                lcd_phase_dots: SGB_HANDOFF_DOT,
                ..base
            },
            // boot_regs-sgb2; same boot timing as SGB.
            Model::Sgb2 => PostBootState {
                a: 0xFF,
                f: 0x00,
                b: 0x00,
                c: 0x14,
                d: 0x00,
                e: 0x00,
                h: 0xC0,
                l: 0x60,
                div_counter: 0xD840,
                hwio: HWIO_SGB,
                lcd_phase_dots: SGB_HANDOFF_DOT,
                ..base
            },
            // misc/boot_regs-cgb, misc/boot_div-cgbABCDE, misc/boot_hwio-C
            // (every CGB revision hands off identically).
            // These are the DMG-cart-on-CGB values (every mooneye ROM is a
            // DMG-mode cart); for CGB-flagged carts `GameBoy::new`
            // overrides DE=$FF56 HL=$000D after the post-boot warmup (Pan
            // Docs "CPU registers" — the cart kind is not known here).
            Model::Cgb | Model::CgbE => PostBootState {
                a: 0x11,
                f: 0x80,
                b: 0x00,
                c: 0x00,
                d: 0x00,
                e: 0x08,
                h: 0x00,
                l: 0x7C,
                div_counter: 0x2674,
                hwio: HWIO_CGB,
                lcd_phase_dots: self.cgb_lcd_phase_dots(),
                beep_duty_advance: 1300,
                ..base
            },
            // misc/boot_regs-A, misc/boot_div-A.
            Model::Agb => PostBootState {
                a: 0x11,
                f: 0x00,
                b: 0x01,
                c: 0x00,
                d: 0x00,
                e: 0x08,
                h: 0x00,
                l: 0x7C,
                div_counter: 0x2678,
                hwio: HWIO_CGB,
                lcd_phase_dots: self.cgb_lcd_phase_dots(),
                beep_duty_advance: 1300,
                ..base
            },
        }
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
