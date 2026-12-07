// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Read-only / debug accessor surface: model + peripheral getters, the
//! CGB-mode + double-speed views, cartridge/serial handles, the debug
//! write, and the side-effect-free `peek_no_io`. No timing; construction
//! (`new`) stays in the parent. Oracle: full mooneye + gbtr matrix.

use super::*;

impl Interconnect {
    /// True when the machine runs in native CGB mode (CGB/AGB hardware with
    /// a CGB-flagged cart, as opposed to DMG compatibility mode).
    pub(crate) fn cgb_mode(&self) -> bool {
        self.cgb_mode
    }

    pub fn model(&self) -> Model {
        self.model
    }

    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// Of [`Self::cycles`], those elapsed while HALT-gated (the GB-CPU-usage
    /// meter's numerator). Read-only diagnostic; resets to 0 on state load.
    pub fn halt_cycles(&self) -> u64 {
        self.halt_cycles
    }

    pub fn frame_count(&self) -> u64 {
        self.ppu.frame_count()
    }

    pub fn ppu(&self) -> &Ppu {
        &self.ppu
    }

    pub fn ppu_mut(&mut self) -> &mut Ppu {
        &mut self.ppu
    }

    /// Attach the PPU border surface for the "GBC + initial SGB border" mode
    /// (shows the built-in default border until a captured game border is
    /// installed via [`Self::install_sgb_border`]). Presentation-only.
    pub(crate) fn enable_sgb_border(&mut self) {
        self.ppu.enable_sgb_border();
    }

    /// Install a border captured from an initial SGB run (see
    /// [`crate::GameBoy::capture_initial_sgb_border`]) as this machine's border,
    /// so a CGB game shows its own SGB border while rendering GBC color.
    pub(crate) fn install_sgb_border(&mut self, tiles: Box<[u8; 8192]>, raw: Box<[u8; 2176]>) {
        self.ppu.sgb_restore_border(tiles, raw);
    }

    pub fn apu_mut(&mut self) -> &mut Apu {
        &mut self.apu
    }

    /// Read-only APU view (debugger wave/channel panels). Side-effect-free.
    pub fn apu(&self) -> &Apu {
        &self.apu
    }

    pub fn joypad_mut(&mut self) -> &mut Joypad {
        &mut self.joypad
    }

    /// Read-only joypad view (debugger button state). Side-effect-free.
    pub fn joypad(&self) -> &Joypad {
        &self.joypad
    }

    /// CGB double-speed mode (KEY1 bit 7) — the debugger's `spd` view.
    pub(crate) fn double_speed(&self) -> bool {
        self.double_speed
    }

    /// Enter (`true`) / leave (`false`) native CGB mode. Used by the opt-in
    /// boot-ROM path (`attach_boot_rom`) to run the CGB boot ROM in true
    /// power-on CGB mode and by the FF4C DMG-compat lock at hand-off; mirrors
    /// the DMG-compat routing `Interconnect::new` precomputes. Never reached on
    /// a `new` (no-boot) path, so it is golden-safe.
    pub(crate) fn set_cgb_mode(&mut self, on: bool) {
        self.cgb_mode = on;
        self.ppu.set_dmg_compat(self.model.is_cgb() && !on);
        self.serial.set_cgb(on);
    }

    pub fn cartridge(&self) -> &Cartridge {
        &self.cart
    }

    pub fn cartridge_mut(&mut self) -> &mut Cartridge {
        &mut self.cart
    }

    /// Overwrite the memory the boot ROM leaves uninitialised with
    /// `f(mem, offset, current byte)`: cart SRAM, WRAM, HRAM, VRAM, OAM, wave
    /// RAM, then BG and OBJ palette RAM.
    /// `power_on`: the machine is about to run a boot ROM, so every byte is
    /// filled; otherwise it sits at the post-boot hand-off and the bytes the
    /// model's boot ROM wrote ([`ram_init::boot_writes`]) are kept. Called by
    /// [`crate::GameBoy::init_ram`] and [`Self::retain_ram_from`].
    pub(crate) fn fill_uninit(&mut self, power_on: bool, mut f: impl FnMut(Mem, usize, u8) -> u8) {
        let model = self.model;
        let cgb_cart = self.cart.supports_cgb();
        let manual = self.boot_manual_palette;
        let [vram, oam, bg_pal, obj_pal] = self.ppu.video_ram_mut();
        // A DMG has no palette RAM.
        let pal_len = if model.is_cgb() { 64 } else { 0 };
        let regions: [(Mem, &mut [u8]); 8] = [
            (Mem::CartRam, self.cart.ram_mut()),
            (Mem::Wram, &mut self.wram),
            (Mem::Hram, &mut self.hram),
            (Mem::Vram, vram),
            (Mem::Oam, oam),
            (Mem::Wave, self.apu.wave_ram_mut()),
            (Mem::BgPalette, &mut bg_pal[..pal_len]),
            (Mem::ObjPalette, &mut obj_pal[..pal_len]),
        ];
        for (mem, bytes) in regions {
            // Palette RAM is drawn for every byte, kept or not, so its image
            // is the same with and without a boot ROM run.
            let always_drawn = matches!(mem, Mem::BgPalette | Mem::ObjPalette);
            for (i, b) in bytes.iter_mut().enumerate() {
                let kept = !power_on && ram_init::boot_writes(model, cgb_cart, manual, mem, i);
                if !kept || always_drawn {
                    let value = f(mem, i, *b);
                    if !kept {
                        *b = value;
                    }
                }
            }
        }
    }

    /// [`Self::fill_uninit`] from `previous`'s RAM, byte for byte; a byte
    /// `previous` lacks keeps its current value
    /// ([`crate::GameBoy::retain_ram_from`]).
    pub(crate) fn retain_ram_from(&mut self, power_on: bool, previous: &Interconnect) {
        let (bg_pal, obj_pal) = previous.ppu.debug_palette_ram();
        let pal_len = if previous.model.is_cgb() { 64 } else { 0 };
        let wave = previous.apu.wave_ram();
        let old: [(Mem, &[u8]); 8] = [
            (Mem::CartRam, previous.cart.ram()),
            (Mem::Wram, &previous.wram),
            (Mem::Hram, &previous.hram),
            (Mem::Vram, previous.ppu.debug_vram()),
            (Mem::Oam, previous.ppu.debug_oam()),
            (Mem::Wave, &wave),
            (Mem::BgPalette, &bg_pal[..pal_len]),
            (Mem::ObjPalette, &obj_pal[..pal_len]),
        ];
        self.fill_uninit(power_on, |mem, i, now| {
            old.iter()
                .find(|(m, _)| *m == mem)
                .and_then(|(_, bytes)| bytes.get(i).copied())
                .unwrap_or(now)
        });
    }

    /// Drain captured serial output (test-harness hook; see
    /// `Serial::take_output`).
    pub(crate) fn take_serial_output(&mut self) -> Vec<u8> {
        self.serial.take_output()
    }

    /// Debugger memory write: store `value` at `addr` with no M-cycle timing
    /// (the symmetric counterpart of [`Self::peek_no_io`] / the debug read path).
    /// Used by [`crate::GameBoy::debug_call`] to push a return address — a
    /// live-debugger-only `&mut` path, never on a golden/test run.
    pub fn debug_write(&mut self, addr: u16, value: u8) {
        self.write_no_tick(addr, value);
    }

    /// Side-effect-free, time-free view of memory for test harnesses:
    /// `&self` guarantees no peripheral ticks and no read side effects.
    ///
    /// Deliberately omniscient — unlike a CPU read it ignores PPU
    /// mode-based VRAM/OAM lockout and OAM DMA bus conflicts.
    /// ROM/VRAM/cart-RAM/WRAM follow the live banking; disabled cart RAM
    /// reads the undriven cartridge bus like a real access
    /// (`Cartridge::read_ram`). IO registers (FF00-FF7F) are *not*
    /// peekable — their values are computed from live peripheral state
    /// under the tick-then-access
    /// contract, and reading them out of band would mislead harnesses —
    /// and the FEA0-FEFF prohibited area has no stable content; both read
    /// $FF here.
    ///
    /// For live IO-register values (FF00-FF7F resolved from peripheral state)
    /// use [`Self::debug_read`], which delegates the non-IO ranges back here.
    pub(crate) fn peek_no_io(&self, addr: u16) -> u8 {
        match addr {
            // Show the mapped boot ROM in the debugger views too (inert / cart
            // when no boot ROM is active — golden-safe).
            0x0000..=0x7FFF => self
                .boot_rom_byte(addr)
                .unwrap_or_else(|| self.cart.read_rom(addr)),
            0x8000..=0x9FFF => self.ppu.vram_read_raw(addr),
            0xA000..=0xBFFF => self.cart.read_ram(addr, self.ext_open_bus()).0,
            0xC000..=0xFDFF => self.wram[self.wram_index(addr)],
            0xFE00..=0xFE9F => self.ppu.oam_read_raw(addr),
            0xFEA0..=0xFF7F => 0xFF,
            0xFF80..=0xFFFE => self.hram[usize::from(addr - 0xFF80)],
            0xFFFF => self.ie,
        }
    }
}
