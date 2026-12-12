// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Power-on / post-boot hardware state install (no boot ROM executed): registers, internal DIV, wave RAM/VRAM seeding, LCD phase. Oracle: mooneye boot_regs/boot_hwio/boot_div, gambatte $143=$C0 carts.

use super::*;
use crate::cpu::Registers;

mod palettes;
mod residue;

impl Interconnect {
    /// Initialise hardware registers and DIV to the post-boot state of the
    /// model (called once from `GameBoy::new`).
    ///
    /// Special cases (everything else goes through the normal IO write
    /// paths):
    /// * LCD: the boot ROM turned the LCD on long before hand-off, so LCDC
    ///   is written first and the PPU is ticked through its glitched enable
    ///   line (70224-4 dots) plus `lcd_phase_dots` to reach the exact
    ///   mid-frame position `boot_hwio-*` measure. IF bits produced during
    ///   this warmup are discarded — the table's IF value ($E1) already
    ///   represents them.
    /// * FF46 is installed as a plain register value; an IO write would
    ///   start a transfer.
    /// * DIV is set directly (`Timer::set_div`); an FF04 write resets the
    ///   counter and can clock TIMA through the falling-edge detector.
    /// * CGB palette RAM is written through BCPS/BCPD before the mode gate
    ///   would block them (the boot ROM writes them in CGB mode; KEY0's DMG
    ///   compatibility takes hold at its FF50 write). Which set lands depends
    ///   on the *cart's* CGB flag: a DMG-flagged cart gets the compatibility
    ///   palettes the boot ROM chooses, a CGB-flagged one the boot logo's
    ///   leftovers (`install_cgb_palettes`).
    /// * Serial and APU get one seeding tick with the final DIV value so
    ///   their internal previous-DIV edge detectors start in phase
    ///   (boot_sclk_align-dmgABCmgb).
    pub fn apply_post_boot_state(&mut self) {
        let mut regs = Registers::post_boot(self.model);
        self.apply_post_boot_state_holding(0, &mut regs);
    }

    /// [`Self::apply_post_boot_state`] with `keys` held through the CGB / AGB
    /// boot ROM's logo (its joypad code: d-pad in the high nibble, Right
    /// $10 Left $20 Up $40 Down $80; A $01 B $02 Select $04 Start $08; 0 for
    /// none), and the boot ROM's palette choice applied to `regs`.
    pub(crate) fn apply_post_boot_state_holding(&mut self, keys: u8, regs: &mut Registers) {
        let s = self.model.post_boot_state();

        self.install_boot_wave_ram();
        self.install_boot_logo_vram();

        // The CGB / AGB boot ROM chooses compatibility palettes for every
        // cart before it switches the LCD on, so the time that takes moves
        // DIV against the LCD; a DMG cart's hand-off then moves with the
        // palette it installs (`palettes::Choice`). A CGB-flagged cart skips
        // the compatibility work after the last frame wait (`$05D0` on) and
        // is handed off 0x7DC T-cycles (503 M-cycles) earlier in the frame
        // than the mooneye header, DIV and the LCD together. The CGB-cart
        // DIV is pinned by gambatte div/start_inc_1/2 ($143=$C0, licensee
        // $00: FF04 reads $1E at +96 T right before an increment, $1F at
        // +100 → counter $1E9C) and cross-checked by tima/tc00_start_1/2
        // ($1E9C + 356 ≡ 0 mod $400 puts the first TIMA increment exactly
        // between rounds); the table's $2674 is mooneye
        // misc/boot_div-cgbABCDE/-A (DMG carts, old licensee $33).
        let choice = self.model.is_cgb().then(|| {
            // A CGB-flagged cart never reaches the joypad read.
            palettes::Choice::new(&self.cart, if self.cgb_mode { 0 } else { keys })
        });
        let tail = match &choice {
            Some(_) if self.cgb_mode => -0x7DC,
            Some(c) => c.tail_cycles(),
            None => 0,
        };
        // The SGB boot ROM's send phase moves the LCD and DIV together
        // (`sgb_send_phase`).
        let sgb_phase = if matches!(self.model, Model::Sgb | Model::Sgb2) {
            4 * sgb_send_phase(&self.cart)
        } else {
            0
        };
        self.install_boot_residue(choice.as_ref());
        self.boot_manual_palette = choice.as_ref().is_some_and(|c| c.manual.is_some());

        // LCD warmup: glitched enable line (452 dots) + 153 normal lines
        // brings the PPU to line 0 dot 0; then advance to the hand-off
        // phase.
        self.ppu.write(0xFF40, 0x91);
        for _ in 0..(70224 - 4 + s.lcd_phase_dots + sgb_phase).saturating_add_signed(tail) {
            self.ppu.tick();
        }

        if let Some(c) = &choice {
            self.install_cgb_palettes(c);
            if !self.cgb_mode {
                self.patch_boot_registers(c, regs);
            }
        }
        if matches!(self.model, Model::Dmg | Model::Mgb) {
            let header = (0x0134..=0x014C).map(|a| self.cart.read_rom(a));
            let sum = header.fold(0u8, |x, b| x.wrapping_sub(b).wrapping_sub(1));
            let checksum = self.cart.read_rom(0x014D);
            // A header the boot ROM rejects locks it up: no hand-off exists,
            // and such a cart keeps the table's flags.
            if sum == checksum {
                regs.set_f(dmg_boot_flags(checksum));
            }
        }

        for &(addr, value) in s.hwio {
            if addr == 0xFF46 {
                self.dma_reg = value;
            } else {
                self.write_no_tick(addr, value);
            }
        }
        if choice.is_some() {
            // The boot ROM's only P1 writes are its joypad read (`$021D`),
            // which a CGB-flagged cart never reaches: P1 keeps both rows
            // selected from power-on and reads $CF (Pan Docs "Power Up
            // Sequence", hardware registers).
            if self.cgb_mode {
                self.write_no_tick(0xFF00, 0x00);
            }
            // A held button pulls a selected row's line low: IF bit 4.
            if keys != 0 {
                self.intf |= 0x10;
            }
        }

        let div = if let Some(c) = &choice {
            s.div_counter
                .wrapping_add(c.select_cycles)
                .wrapping_add_signed(tail as i16)
        } else {
            s.div_counter.wrapping_add(sgb_phase as u16)
        };
        self.timer.set_div(div);
        self.serial.tick(div);
        self.apu.tick(div, false);

        // APU warmup: the hwio replay above re-triggered the boot beep, but
        // on hardware the beep plays while the logo is shown, well before
        // hand-off, and its decaying envelope (NR12=$F3: 15 steps x 3
        // frame-sequencer envelope ticks = 45/64 s) has reached volume 0 by
        // PC=0x100 — channel 1 stays *enabled* (NR52 still reads $F1; volume
        // is not an enable condition), it just outputs digital 0, so the CGB
        // PCM12 register reads $00 at hand-off (oracle: misc/boot_hwio-C and
        // misc/bits/unused_hwio-C, which expect FF76 == $00). Run the APU
        // through one emulated second of synthetic DIV time to decay the
        // envelope; samples produced are discarded. The real DIV counter and
        // the serial/APU edge detectors are re-seeded afterwards.
        let mut warm_div = div;
        for _ in 0..1_048_576u32 {
            warm_div = warm_div.wrapping_add(4);
            self.apu.tick(warm_div, false);
        }
        self.apu.tick(div, false);
        // The real tail is far longer than that second, and the part of it
        // the warmup does not model is observable: it leaves channel 1
        // mid-duty-cycle, and gambatte sound/ch1_init_pos_1..8 retriggers
        // the still-running beep and reads the frozen output level. Only the
        // duty phase carries over — the frame sequencer's own phase at
        // hand-off is pinned separately (the ch2 envelope-counter rows) — so
        // the remainder is applied to channel 1's frequency unit alone.
        self.apu
            .advance_beep_duty(s.beep_duty_advance.saturating_add_signed((tail / 2) as i16));
        // The warmup's synthetic DIV runs a whole number of frame-sequencer
        // rounds, so it leaves the divider where the hwio replay's NR52
        // power-on put it: step 0. Hardware has been counting since the boot
        // ROM's own NR52 write. The CGB / AGB boot ROM makes that write with
        // DIV below $2000 and DIV bit 12 clocks the steps, so the step is
        // DIV's top three bits.
        let step = if self.model.is_cgb() {
            (div >> 13) as u8
        } else {
            s.apu_div_step
        };
        self.apu.set_post_boot_div_step(step);
        let mut sink = Vec::new();
        self.apu.drain_samples(&mut sink);
    }

    /// Wave RAM as the CGB/AGB boot ROM leaves it: $00/$FF alternating
    /// (the cgb_boot/cgbE_boot/cgb_agb_boot images write it before the logo;
    /// gbdev wiki "Gameboy sound hardware" §Power Control lists the same
    /// bytes for the Game Boy Color). The DMG-family boot ROMs leave wave
    /// RAM at its power-on contents ([`crate::RamInit`]).
    fn install_boot_wave_ram(&mut self) {
        if self.model.is_cgb() {
            for (i, b) in self.apu.wave_ram_mut().iter_mut().enumerate() {
                *b = if i & 1 == 0 { 0x00 } else { 0xFF };
            }
        }
    }

    /// VRAM tile data as the boot ROM leaves it: the Nintendo logo
    /// decompressed into tiles $01-$18 and the (R) trademark tile at $19
    /// (not on the DMG0) — even (low-bitplane) bytes only, the boot routine
    /// writes one bitplane (DMG boot ROM "Graphic routine"). mealybug
    /// m3_scx_low_3_bits renders the leftover (R) tile straight out of this
    /// data.
    ///
    /// The boot ROM decompresses the logo from the cartridge header
    /// ([`Self::boot_logo`]): the standard image for every cart the DMG
    /// boot ROM accepts and for the suite test ROMs, whose headers carry
    /// no logo at all; a
    /// CGB or SGB cart's own lower half, which those boot ROMs do not check.
    ///
    /// Deliberately NOT modelled: the DMG boot also leaves the logo's two
    /// tile-map rows at $9904/$9924 (+ the (R) entry at $9910). The
    /// pinned reference PNGs are emulator frames, not photographs of
    /// hardware — they encode a cleared map, and the
    /// 14 `scx_during_m3/old` [Dmg] screens, whose SCX writes scroll map
    /// columns 12-16 of rows 8-9 into view, show the logo's end if the
    /// entries are installed, while no test in the corpus needs them.
    fn install_boot_logo_vram(&mut self) {
        // Each logo nibble is bit-doubled into one tile-row byte, written
        // twice (two consecutive tile rows).
        let double = |n: u8| -> u8 {
            let mut out = 0u8;
            for bit in 0..4 {
                if n & (1 << bit) != 0 {
                    out |= 0b11 << (bit * 2);
                }
            }
            out
        };
        for (i, byte) in self.boot_logo().into_iter().enumerate() {
            let base = 0x8010 + 8 * i as u16;
            for (j, nibble) in [byte >> 4, byte & 0x0F].into_iter().enumerate() {
                let row = double(nibble);
                self.ppu.vram_write_raw(base + 4 * j as u16, row);
                self.ppu.vram_write_raw(base + 4 * j as u16 + 2, row);
            }
        }
        // The (R) trademark tile data lives in the boot ROM itself. The
        // DMG0's has none (Pan Docs, Power Up Sequence: "The DMG0 boot ROM
        // also lacks the ® symbol"), so tile $19 stays clear there.
        if self.model == Model::Dmg0 {
            return;
        }
        const TRADEMARK: [u8; 8] = [0x3C, 0x42, 0xB9, 0xA5, 0xB9, 0xA5, 0x42, 0x3C];
        for (i, b) in TRADEMARK.into_iter().enumerate() {
            self.ppu.vram_write_raw(0x8190 + 2 * i as u16, b);
        }
    }
}

impl Interconnect {
    /// CGB palette RAM as the boot ROM leaves it, written through BCPS/BCPD
    /// before the DMG-compat lock would block them. The logo's last frame
    /// (`$0262` in the fade at `$031C`) writes one OBJ byte ($00 at OBJ
    /// palette 0 colour 0) and then all 64 BG bytes, faded to white, in
    /// vblank: BCPS wraps to $C0, OCPS stops at $C1. A CGB-flagged cart is
    /// handed off so; the OBJ entries the boot ROM never writes keep their
    /// power-on contents. A DMG cart then gets `choice`'s palettes (`$05E6`:
    /// OBJ 0-1 then BG 0, leaving BCPS $C8 / OCPS $D0, mooneye
    /// misc/boot_hwio-C) and DMG-style OBJ priority (OPRI $01, FF6C reads
    /// $FF).
    fn install_cgb_palettes(&mut self, choice: &palettes::Choice) {
        let bg = |ppu: &mut Ppu, colours: &[u16]| {
            ppu.write(0xFF68, 0x80);
            for c in colours {
                ppu.write(0xFF69, *c as u8);
                ppu.write(0xFF69, (c >> 8) as u8);
            }
        };
        bg(&mut self.ppu, &[0x7FFF; 8 * 4]);
        if self.cgb_mode {
            self.ppu.write(0xFF6A, 0x80);
            self.ppu.write(0xFF6B, 0x00);
            self.ppu.write(0xFF6C, 0);
            return;
        }
        let [bg0, obj0, obj1] = choice.palettes();
        bg(&mut self.ppu, &bg0);
        self.ppu.write(0xFF6A, 0x80);
        for c in obj0.into_iter().chain(obj1) {
            self.ppu.write(0xFF6B, c as u8);
            self.ppu.write(0xFF6B, (c >> 8) as u8);
        }
        self.ppu.write(0xFF6C, 1);
    }

    /// CPU registers a Nintendo-licensed DMG cart is handed off with: the
    /// title checksum in B (`$05F8` loads it from $D000 for the logo-map
    /// compare; the AGB ROM's `inc b` then adds 1 and sets Z/H from it), and
    /// HL past the VRAM bytes the compare loop goes on to read when it has
    /// written the logo map (`$03DA` returns with C = 12).
    fn patch_boot_registers(&mut self, choice: &palettes::Choice, regs: &mut Registers) {
        let Some(sum) = choice.checksum else {
            return;
        };
        regs.b = regs.b.wrapping_add(sum);
        if self.model == Model::Agb {
            let z = if regs.b == 0 { 0x80 } else { 0 };
            let h = if sum & 0x0F == 0x0F { 0x20 } else { 0 };
            regs.set_f(z | h);
        }
        if choice.logo_map() {
            regs.set_hl(0x991A);
            // `$03DA`: tiles $01-$0C and $0D-$18 on the two rows, (R) at $9910.
            for i in 0..12 {
                self.ppu.vram_write_raw(0x9904 + i, 0x01 + i as u8);
                self.ppu.vram_write_raw(0x9924 + i, 0x0D + i as u8);
            }
            self.ppu.vram_write_raw(0x9910, 0x19);
        }
    }
}

/// F as the DMG and MGB boot ROMs hand off: their last flag-setting
/// instruction is `add (hl)` on the header checksum byte (`$00FA` in the
/// dumps), whose sum must be 0 or they lock up. So Z is set and N clear; C
/// is set unless both addends are 0 (checksum `$00`); H is set unless both
/// low nibbles are 0 (a checksum ending in 0, the addends' low nibbles
/// summing to 0 mod 16). Pan Docs' "both set unless the checksum is $00"
/// (Power Up Sequence) misses the second case; mooneye `boot_regs-dmgABC`
/// and `boot_regs-mgb` read `$B0`.
pub(super) fn dmg_boot_flags(checksum: u8) -> u8 {
    let h = if checksum & 0x0F == 0 { 0 } else { 0x20 };
    let c = if checksum == 0 { 0 } else { 0x10 };
    0x80 | h | c
}
