// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! What the boot ROM leaves in HRAM and WRAM at the hand-off: its stack, the
//! CGB / AGB boot ROM's copy of the cart's logo and its bank-2 scratch, and
//! the SGB boot ROM's header packets. `tests/bootrom.rs` holds the install to
//! every dumped boot ROM's hand-off; the gambatte hwtests dumps
//! (`fexx_ffxx_dumper_{dmg08,cgb}.bin`) read the DMG stack and the CGB logo
//! copy and stack back from hardware with the same values.

use super::Interconnect;
use super::palettes::Choice;
use crate::model::Model;

/// The logo every boot ROM reads from the cart header at $0104.
const NINTENDO_LOGO: [u8; 48] = [
    0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C, 0x00, 0x0D,
    0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6, 0xDD, 0xDD, 0xD9, 0x99,
    0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC, 0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
];

impl Interconnect {
    /// The logo bytes the boot ROM draws and copies: the cart's own when the
    /// model's boot ROM accepts them, else the standard logo. The DMG and
    /// MGB boot ROMs hang unless all 48 match, the CGB / AGB one unless the
    /// first 24 do (`$00D8`), and the SGB's checks none. A cart its boot ROM
    /// refuses never reaches a hand-off on hardware (test ROMs without a
    /// logo); it gets what a cart with the standard logo leaves.
    pub(super) fn boot_logo(&self) -> [u8; 48] {
        let cart: [u8; 48] = std::array::from_fn(|i| self.cart.read_rom(0x0104 + i as u16));
        let checked = match self.model {
            Model::Sgb | Model::Sgb2 => 0,
            m if m.is_cgb() => 24,
            _ => 48,
        };
        if cart[..checked] == NINTENDO_LOGO[..checked] {
            cart
        } else {
            NINTENDO_LOGO
        }
    }

    /// HRAM and WRAM as the boot ROM leaves them (`choice`: the CGB / AGB
    /// boot ROM's palette choice, `None` on the DMG family).
    pub(super) fn install_boot_residue(&mut self, choice: Option<&Choice>) {
        let logo = self.boot_logo();
        match choice {
            Some(c) => self.install_cgb_residue(&logo, c),
            None => self.install_dmg_residue(&logo),
        }
    }

    /// FFFA-FFFD as the DMG-family boot ROM leaves them: the last `push bc`
    /// of its logo routine (`$0098`, B = 1) and its caller's return address
    /// ($0073 on the DMG0, $002E on the DMG and MGB, $00B2 on the SGB). The
    /// SGB boot ROM also leaves the six packets it sends the header in at
    /// C000-C05F: each $F1 + 2 x its index, the sum of its data, then 14
    /// header bytes from $0104 (zero past $014F).
    fn install_dmg_residue(&mut self, logo: &[u8; 48]) {
        let ret = match self.model {
            Model::Dmg0 => 0x73,
            Model::Sgb | Model::Sgb2 => 0xB2,
            _ => 0x2E,
        };
        self.hram[0x7A..0x7E].copy_from_slice(&[logo_push(logo[47]), 0x01, ret, 0x00]);
        if !self.model.is_sgb() {
            return;
        }
        let header = |a: usize| match a {
            0x0104..0x0134 => logo[a - 0x0104],
            0x0134..0x0150 => self.cart.read_rom(a as u16),
            _ => 0,
        };
        for (i, packet) in self.wram[..0x60].chunks_mut(16).enumerate() {
            let data: [u8; 14] = std::array::from_fn(|j| header(0x0104 + 14 * i + j));
            packet[0] = 0xF1 + 2 * i as u8;
            packet[1] = data.iter().fold(0, |s: u8, &b| s.wrapping_add(b));
            packet[2..].copy_from_slice(&data);
        }
    }

    /// The CGB / AGB boot ROM's HRAM and WRAM bank 2. FF80-FFAF: the logo,
    /// copied for its check (`$009E`). FFF2-FFFD: its stack, from the last
    /// step of the logo fade (`$0262`, which pushes BC, DE = $FF00 after the
    /// joypad read `$021D` or $FFC1 on the CGB-cart path, HL = $014D, and
    /// calls `$024A`), overwritten by the hand-off routine `$05D0`: its frame
    /// wait's `push hl` ($000D), its last call's return address ($05D3 for a
    /// CGB-flagged cart, $0603 after the logo map, else $05F5) and its own
    /// ($00F9; $00F8 on the AGB, whose call sits a byte earlier). A held
    /// combination leaves FFEC-FFF1 too: the palette copy's last round
    /// (`$0564`: its `call $020A` return address and `push bc` with C = 1, B
    /// the palette's bits 5-7) under the preview's (`$0528`) return address.
    fn install_cgb_residue(&mut self, logo: &[u8; 48], choice: &Choice) {
        self.hram[..0x30].copy_from_slice(logo);
        let (de, ret): (u8, u16) = match (self.cgb_mode, choice.logo_map()) {
            (true, _) => (0xC1, 0x05D3),
            (false, true) => (0x00, 0x0603),
            (false, false) => (0x00, 0x05F5),
        };
        let main = if self.model == Model::Agb { 0xF8 } else { 0xF9 };
        let [lo, hi] = ret.to_le_bytes();
        self.hram[0x72..0x7E].copy_from_slice(&[
            0x71, 0x02, 0x4D, 0x01, de, 0xFF, 0x0D, 0x00, lo, hi, main, 0x00,
        ]);
        if choice.manual.is_some() {
            let bits = choice.palette >> 5;
            self.hram[0x6C..0x72].copy_from_slice(&[0x75, 0x05, 0x01, bits, 0x3F, 0x05]);
        }
        self.wram[0x2000..0x3000].copy_from_slice(&choice.bank2());
    }
}

/// C at the DMG logo routine's last `push bc` for logo byte `byte`. The
/// routine (`$0095`, entered again at `$0096` for the byte's second half)
/// runs four rounds of `push bc; rl c; rla; pop bc; rl c; rla` per call:
/// each shifts C left by one, taking in A's bit 7, and A left by two, taking
/// in C's bit 7 twice. The eighth push sees C after seven rounds.
fn logo_push(byte: u8) -> u8 {
    let (mut a, mut c) = (byte, byte);
    for _ in 0..7 {
        (a, c) = ((a << 2) | ((c >> 7) * 0b11), (c << 1) | (a >> 7));
    }
    c
}
