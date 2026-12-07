// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Cartridge header parsing: size codes, mapper detection, CGB/SGB flags.

use super::*;

impl Cartridge {
    pub fn from_bytes(mut rom: Vec<u8>) -> Result<Self, CartridgeError> {
        // Need at least a complete header (0x100-0x14F).
        if rom.len() < 0x150 {
            return Err(CartridgeError::TooSmall);
        }
        // The header the boot ROM sees (an MMM01's is in the last 32 KiB).
        let header = boot_header(&rom);
        let (cart_type, rom_code, ram_code) = (header[0x147], header[0x148], header[0x149]);
        // ROM size code (0x148): banks = 2 << code, codes 0-8 are defined.
        if rom_code > 8 {
            return Err(CartridgeError::BadHeader(rom_code));
        }
        // RAM size code (0x149). Code 1 is officially unused, but a few
        // homebrew ROMs use it meaning 2 KiB; accept it for robustness.
        let ram_len = match ram_code {
            0 => 0,
            1 => 0x800,
            2 => 0x2000,
            3 => 0x8000,
            4 => 0x20000,
            5 => 0x10000,
            _ => return Err(CartridgeError::BadHeader(ram_code)),
        };

        // Pad the image to a power of two so `bank & (banks - 1)` mirrors
        // undersized images exactly like a physical ROM chip whose upper
        // address lines are ignored. Multicart detection keys on the
        // *unpadded* dump size, so capture it first.
        let orig_len = rom.len();
        let padded = rom.len().next_power_of_two().max(2 * ROM_BANK_SIZE);
        rom.resize(padded, 0xFF);

        let mapper = match cart_type {
            0x00 | 0x08 | 0x09 => Mapper::None,
            0x01..=0x03 => Mapper::Mbc1 {
                ramg: false,
                bank1: 1,
                bank2: 0,
                mode: false,
                multicart: detect_mbc1_multicart(&rom, orig_len),
            },
            0x05 | 0x06 => Mapper::Mbc2 {
                ramg: false,
                romb: 1,
            },
            0x0F..=0x13 => Mapper::Mbc3 {
                ramg: false,
                romb: 1,
                ramb: 0,
                // Only 0x0F/0x10 (MBC3+TIMER...) have the RTC crystal.
                rtc: matches!(cart_type, 0x0F | 0x10).then(Rtc::new),
                // See the Mapper::Mbc3 docs; rom is already padded to a
                // power of two, which preserves the > 2 MiB predicate.
                mbc30: rom.len() > 0x200000 || ram_len > 0x8000,
            },
            0x19..=0x1E => Mapper::Mbc5 {
                ramg: false,
                romb0: 1,
                romb1: 0,
                ramb: 0,
                rumble_cart: matches!(cart_type, 0x1C..=0x1E),
                rumble: false,
            },
            0x20 => Mapper::Mbc6 {
                ramg: false,
                ramb_a: 0,
                ramb_b: 0,
                romb_a: 0,
                romb_b: 0,
                flash_a: false,
                flash_b: false,
                flash_enable: false,
                // Pan Docs: the Flash Write Enable default after power-up
                // is 0 (sector 0 + hidden region locked).
                flash_we: false,
                flash: Box::new(Mbc6Flash::new()),
            },
            0xFC => Mapper::Camera {
                ramg: false,
                romb: 1,
                ramb: 0,
                cam: Box::new(Camera::new()),
            },
            0x22 => Mapper::Mbc7(Box::new(mbc7::Mbc7::new())),
            0xFE => Mapper::HuC3(Box::new(huc3::HuC3::new())),
            0xFF => Mapper::HuC1(huc1::HuC1::new()),
            0x0B..=0x0D => Mapper::Mmm01(mmm01::Mmm01::new()),
            0xFD => Mapper::Tama5(Box::new(tama5::Tama5::new())),
            t => return Err(CartridgeError::UnsupportedMapper(t)),
        };

        // Built-in RAM the header does not size: MBC2's 512 nybbles, TAMA5's 32 bytes.
        let ram_len = match mapper {
            Mapper::Mbc2 { .. } => 512,
            Mapper::Tama5(_) => tama5::TAMA5_RAM_LEN,
            _ => ram_len,
        };

        Ok(Cartridge {
            rom,
            ram: vec![0xFF; ram_len],
            mapper,
            has_battery: battery_backed(cart_type),
            gg: Vec::new(),
        })
    }

    /// True if this cartridge's header requests CGB mode (see [`cgb_flag`]).
    /// Read from the header the boot ROM sees ([`boot_header`]).
    pub fn supports_cgb(&self) -> bool {
        cgb_flag(boot_header(&self.rom)[0x143])
    }

    /// True if the header unlocks SGB functions: SGB flag (0x146) == 0x03
    /// *and* old licensee code (0x14B) == 0x33 (Pan Docs "SGB flag": the
    /// SGB ignores command packets otherwise; SameBoy's HLE BIOS checks
    /// exactly these two header bytes, Core/sgb.c).
    pub fn supports_sgb(&self) -> bool {
        crate::GameBoy::rom_supports_sgb(&self.rom)
    }
}

/// Types with a battery behind their RAM (or EEPROM, flash, clock). 0x20
/// (MBC6): the type byte doesn't say "+BATTERY", but the only MBC6 cart
/// (Net de Get) has battery-backed SRAM. 0xFE (HuC3) likewise: its coin cell
/// backs the RAM and the RTC, as TAMA5's (0xFD) backs the MCU RAM and the RTC.
fn battery_backed(cart_type: u8) -> bool {
    matches!(
        cart_type,
        0x03 | 0x06
            | 0x09
            | 0x0D
            | 0x0F
            | 0x10
            | 0x13
            | 0x1B
            | 0x1E
            | 0x20
            | 0x22
            | 0xFC
            | 0xFD
            | 0xFE
            | 0xFF
    )
}
