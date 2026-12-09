// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Battery-backed save images (RAM + serialized RTC) and RTC/rumble hooks.

use super::*;

impl Cartridge {
    /// The external RAM bytes, for the power-on fill
    /// ([`crate::GameBoy::init_ram`]). A `.sav` load
    /// ([`Self::load_save_data`]) overwrites them afterwards.
    pub(crate) fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.ram
    }

    /// The external RAM bytes, read-only.
    pub(crate) fn ram(&self) -> &[u8] {
        &self.ram
    }

    fn rtc(&self) -> Option<&Rtc> {
        match &self.mapper {
            Mapper::Mbc3 { rtc, .. } => rtc.as_ref(),
            _ => None,
        }
    }

    /// The battery SRAM alone, without the RTC trailer [`Self::save_data`]
    /// appends. `None` with no battery. Read-only.
    pub fn battery_sram(&self) -> Option<Vec<u8>> {
        self.has_battery.then(|| self.ram.clone())
    }

    /// The MBC3 RTC `(live, latched)` register files, each `[S, M, H, DL, DH]`,
    /// or `None` with no RTC. Read-only.
    pub fn rtc_state(&self) -> Option<([u8; 5], [u8; 5])> {
        self.rtc().map(|r| (r.regs, r.latched))
    }

    /// Battery-backed RAM image (+ serialized RTC for MBC3, + the flash for
    /// MBC6), None if the cartridge has no battery.
    ///
    /// Format: the raw RAM contents (MBC2: 512 bytes, low nibble valid),
    /// followed — for RTC carts (types 0x0F/0x10) — by a 16-byte block:
    /// live S,M,H,DL,DH; latched S,M,H,DL,DH; sub-second T-cycle counter as
    /// little-endian u32; the last latch register write; one zero pad byte.
    /// For MBC6 the trailer is instead the non-volatile flash chip: the
    /// 1 MiB array, the 256-byte hidden region, and one protect-flag byte
    /// (Pan Docs "MBC6": the Protect Sector 0 state "is stored non-volatile").
    /// For MBC7 (no SRAM) the image is the 256-byte EEPROM, each 16-bit word
    /// high byte first — mGBA's MBC7 `.sav` layout. HuC3 appends its RTC
    /// microcontroller: the 256 memory nybbles packed two per byte (even
    /// address in the low half, mGBA's packing) and the sub-minute dot
    /// counter as LE u32. TAMA5 (32 bytes of RAM) appends its clock: the
    /// TC8521's four pages of 13 nybbles one per byte, the PAGE enable bits
    /// and the sub-second dot counter as LE u32, then the TAMA6's
    /// minute/hour buffer and 16-byte event table.
    pub fn save_data(&self) -> Option<Vec<u8>> {
        if !self.has_battery {
            return None;
        }
        let mut data = self.ram.clone();
        if let Some(rtc) = self.rtc() {
            data.extend_from_slice(&rtc.regs);
            data.extend_from_slice(&rtc.latched);
            data.extend_from_slice(&rtc.subsec.to_le_bytes());
            // latch_prev so an armed 0x00 -> 0x01 latch sequence survives a
            // save taken between the two writes.
            data.extend_from_slice(&[rtc.latch_prev, 0]);
        }
        if let Mapper::Mbc6 { flash, .. } = &self.mapper {
            data.extend_from_slice(&flash.data);
            data.extend_from_slice(&flash.hidden);
            data.push(u8::from(flash.protect));
        }
        if let Mapper::Mbc7(m) = &self.mapper {
            data.extend_from_slice(m.eeprom());
        }
        if let Mapper::HuC3(h) = &self.mapper {
            data.extend_from_slice(&h.save_block());
        }
        if let Mapper::Tama5(t) = &self.mapper {
            data.extend_from_slice(&t.save_block());
        }
        Some(data)
    }

    /// Restore a [`Self::save_data`] image; also accepts the de-facto .sav
    /// layouts of other emulators. Returns whether anything was restored.
    ///
    /// The RAM prefix is loaded whenever `data` is at least RAM-sized; the
    /// trailing block is then interpreted as RTC state if the cartridge has
    /// an RTC: either our own 16-byte block ([`Self::save_data`]) or the
    /// 44/48-byte footer written by VBA-compatible tools (five 4-byte LE
    /// live registers, five 4-byte LE latched registers, 32/64-bit
    /// timestamp). An unknown trailer size skips only the RTC restore, so
    /// e.g. a Pokemon G/S/C save imported from another tool never loses
    /// its RAM. MBC6, MBC7, HuC3 and TAMA5 trailers parse the same way (see
    /// [`Self::save_data`]). Data shorter than the RAM is rejected.
    pub fn load_save_data(&mut self, data: &[u8]) -> bool {
        if !self.has_battery || data.len() < self.ram.len() {
            return false;
        }
        let (ram, trailer) = data.split_at(self.ram.len());
        self.ram.copy_from_slice(ram);
        let trailer_restored = self.load_rtc_trailer(trailer)
            || self.load_mbc6_trailer(trailer)
            || self.load_mbc7_trailer(trailer)
            || self.load_huc3_trailer(trailer)
            || self.load_tama5_trailer(trailer);
        !self.ram.is_empty() || trailer_restored
    }

    /// Parse the post-RAM trailer of an MBC6 save image into the flash
    /// chip (see [`Self::save_data`]). An unknown trailer size (e.g. a
    /// foreign SRAM-only .sav) skips only the flash restore, leaving a
    /// fresh all-0xFF chip. Returns whether flash state was restored.
    fn load_mbc6_trailer(&mut self, trailer: &[u8]) -> bool {
        let Mapper::Mbc6 { flash, .. } = &mut self.mapper else {
            return false;
        };
        if trailer.len() != MBC6_FLASH_SIZE + 256 + 1 {
            return false;
        }
        flash.data.copy_from_slice(&trailer[..MBC6_FLASH_SIZE]);
        flash
            .hidden
            .copy_from_slice(&trailer[MBC6_FLASH_SIZE..MBC6_FLASH_SIZE + 256]);
        flash.protect = trailer[MBC6_FLASH_SIZE + 256] != 0;
        true
    }

    /// Restore an MBC7 EEPROM image (see [`Self::save_data`]). Only the
    /// exact 256-byte size is accepted.
    fn load_mbc7_trailer(&mut self, trailer: &[u8]) -> bool {
        let Mapper::Mbc7(m) = &mut self.mapper else {
            return false;
        };
        let Ok(image) = trailer.try_into() else {
            return false;
        };
        *m.eeprom_mut() = image;
        true
    }

    /// Restore a HuC3 RTC block: ours, or mGBA's footer (see
    /// [`Self::save_data`]).
    fn load_huc3_trailer(&mut self, trailer: &[u8]) -> bool {
        match &mut self.mapper {
            Mapper::HuC3(h) => h.load_block(trailer),
            _ => false,
        }
    }

    /// Restore a TAMA5 clock block (see [`Self::save_data`]).
    fn load_tama5_trailer(&mut self, trailer: &[u8]) -> bool {
        match &mut self.mapper {
            Mapper::Tama5(t) => t.load_block(trailer),
            _ => false,
        }
    }

    /// Set the MBC7 accelerometer input: signed offsets from the 0 g reading
    /// on each axis, in sensor counts (about 0x70 per g, Pan Docs "MBC7").
    /// The cart latches `0x81D0 + offset`; Pan Docs: X reads lower towards
    /// the right, Y lower towards the bottom. Ignored by other mappers.
    pub fn set_tilt(&mut self, x: i16, y: i16) {
        if let Mapper::Mbc7(m) = &mut self.mapper {
            m.set_tilt(x, y);
        }
    }

    /// Parse the post-RAM trailer of a save image into the RTC, if any.
    /// Returns whether RTC state was restored.
    fn load_rtc_trailer(&mut self, trailer: &[u8]) -> bool {
        let Mapper::Mbc3 { rtc: Some(rtc), .. } = &mut self.mapper else {
            return false;
        };
        match trailer.len() {
            // Our own block, see `save_data`.
            RTC_SAVE_LEN => {
                for (i, (reg, mask)) in rtc.regs.iter_mut().zip(RTC_MASKS).enumerate() {
                    *reg = trailer[i] & mask;
                }
                for (i, (reg, mask)) in rtc.latched.iter_mut().zip(RTC_MASKS).enumerate() {
                    *reg = trailer[5 + i] & mask;
                }
                let subsec = u32::from_le_bytes(trailer[10..14].try_into().unwrap());
                rtc.subsec = subsec % CYCLES_PER_SECOND;
                rtc.latch_prev = trailer[14];
                true
            }
            // De-facto VBA footer (shared by the VBA-compatible tools): each register is
            // stored as a 4-byte LE word (only the low byte is meaningful),
            // five live then five latched, then a 32- or 64-bit host
            // timestamp we ignore (our RTC is deterministic and never reads
            // the host clock).
            44 | 48 => {
                for (i, (reg, mask)) in rtc.regs.iter_mut().zip(RTC_MASKS).enumerate() {
                    *reg = trailer[4 * i] & mask;
                }
                for (i, (reg, mask)) in rtc.latched.iter_mut().zip(RTC_MASKS).enumerate() {
                    *reg = trailer[20 + 4 * i] & mask;
                }
                rtc.subsec = 0;
                true
            }
            _ => false,
        }
    }

    /// Advance the cartridge's wall-time devices by `t_cycles` T-cycles
    /// (dots) of wall-clock time (4_194_304 per second; in CGB double speed
    /// mode pass dots, not CPU cycles, so wall time stays correct): the
    /// MBC3, HuC3 and TAMA5 real-time clocks and the MBC6 flash / MBC7 EEPROM busy
    /// timers. Deterministic — never reads the host clock. No-op for carts
    /// without such a device.
    pub fn tick_time(&mut self, t_cycles: u32) {
        match &mut self.mapper {
            Mapper::Mbc3 { rtc: Some(rtc), .. } => rtc.tick_cycles(t_cycles),
            Mapper::Mbc6 { flash, .. } => {
                flash.busy = flash.busy.saturating_sub(t_cycles);
            }
            Mapper::Mbc7(m) => m.tick(t_cycles),
            Mapper::HuC3(h) => h.tick(t_cycles),
            Mapper::Tama5(t) => t.tick(t_cycles),
            _ => {}
        }
    }

    /// Rumble motor state (MBC5 rumble carts, types 0x1C-0x1E); always false
    /// for other cartridges.
    pub fn rumble(&self) -> bool {
        matches!(self.mapper, Mapper::Mbc5 { rumble: true, .. })
    }
}
