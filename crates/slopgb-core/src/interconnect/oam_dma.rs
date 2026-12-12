// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! OAM DMA (FF46) as bus ownership (docs/rederivation/oam-dma.md
//! §Specification). The controller drives the address of the bus its source
//! page sits on, one byte per M-cycle; a CPU access that decodes onto that
//! bus in the same M-cycle cannot place its own address. Which bus a page or
//! a CPU address uses is [`cpu_bus`] / [`OamDma::source_bus`]; the conflict
//! outcomes follow from it, with no per-page table.
//!
//! Timeline, W being the M-cycle of the FF46 write: byte `k` (0-159) is read
//! from `page:k` in W+2+k and stored to OAM index `k` at the head of the
//! next M-cycle. The source bus and the CPU's OAM gate are owned in W+2 …
//! W+161 (gambatte `oamdma/oamdma_src*_busyread*` `_1`/`_2` rungs bracket
//! both edges; mooneye `acceptance/oam_dma_start` runs an opcode from OAM at
//! W+1 and reads `$FF` at W+2). The PPU's scan is cut off one M-cycle later,
//! W+3 … W+162: a registered copy of "a byte was read" ([`Self::oam_dma_tick`]).
//! Both edges are bracketed: starting at W+2 fails `oamdma/late_sp{00,01,
//! 02,39}x_2` and W+4 their `_1`; ending after W+161 fails `late_sp*y_2` and
//! after W+163 their `_1` (each rung moves the FF46 write one M-cycle
//! against a fixed STAT read, docs/rederivation/oam-dma/debias-census.tsv).

use super::*;
use crate::state::{Reader, StateError, Writer};

/// The places a byte can travel (spec item 3): the cartridge pins (on the
/// DMG family also the board WRAM), the video bus, the CGB's own WRAM bus,
/// OAM, and the SoC-internal FF00-FFFF.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BusKind {
    External,
    Video,
    Wram,
    Oam,
    Internal,
}

/// The bus a CPU access to `addr` uses. DMG-CPU-06 wires the WRAM chip's
/// /CE1 to the cartridge /CS and its CE2 to A14, so on the DMG family
/// C000-FDFF is on the external bus; the CGB puts WRAM on a bus of its own.
fn cpu_bus(cgb: bool, addr: u16) -> BusKind {
    match addr {
        0x8000..=0x9FFF => BusKind::Video,
        0xC000..=0xFDFF if cgb => BusKind::Wram,
        0xFE00..=0xFEFF => BusKind::Oam,
        0xFF00..=0xFFFF => BusKind::Internal,
        _ => BusKind::External,
    }
}

/// CPU CGB C extra OAM RAM: FEA0-FEFF keeps 24 bytes, three 8-byte blocks
/// each mirrored four times (address bits 3-4 ignored, `addr & $E7`): the
/// hwtests `fexx_ffxx_dumper_cgb.bin` dump repeats one 8-byte block through
/// each of FEA0-FEBF, FEC0-FEDF and FEE0-FEFF, and the cgb04c
/// `busypush{FEA1,FF01}` rows read their FEA0/FEFF markers back.
const EXTRA_OAM_LEN: usize = 24;

/// The extra OAM RAM cell behind OAM index `index` ($A0-$FF): the block from
/// address bits 5-6 (A0, C0, E0), the byte from bits 0-2.
fn extra_oam_cell(index: u8) -> usize {
    usize::from((index >> 5 & 3) - 1) * 8 + usize::from(index & 7)
}

/// The OAM DMA controller's state, and the CPU CGB C extra OAM RAM behind
/// FEA0-FEFF.
#[derive(Clone)]
pub(super) struct OamDma {
    /// FF46 was written: the counter restarts at 0 after the next M-cycle,
    /// whose read (if a transfer runs) still takes the running count
    /// (`oamdma_src8000_srcchange0000_busyread0000_{1,2}`).
    pub(super) restart: bool,
    /// The OAM index the next running M-cycle reads, or `None` when no
    /// transfer is counting.
    pub(super) next: Option<u8>,
    /// The byte read for an OAM index and not yet stored: it lands at the
    /// head of the next M-cycle (or at once, for the byte a halt wake reads).
    pub(super) in_flight: Option<(u8, u8)>,
    /// The byte the transfer has on its source bus in the M-cycle in
    /// progress, or `None` when it owns no bus: the source bus and the CPU's
    /// OAM gate belong to the transfer while this is set, and a conflicting
    /// CPU read returns it.
    pub(super) bus: Option<u8>,
    /// FEA0-FEFF on CPU CGB C ([`extra_oam_cell`]).
    pub(super) extra: [u8; EXTRA_OAM_LEN],
}

impl Default for OamDma {
    fn default() -> Self {
        Self {
            restart: false,
            next: None,
            in_flight: None,
            bus: None,
            extra: [0; EXTRA_OAM_LEN],
        }
    }
}

impl OamDma {
    /// The bus page `page` of a transfer reads from: pages $80-$9F decode
    /// onto the video bus (`A15 & !A14 & !A13`, DMG die p.4); the CGB's WRAM
    /// pages $C0-$DF are on its WRAM bus; everything else is the external
    /// bus (on the CGB $E0-$FF too, where nothing answers: see
    /// `oam_dma_source_read`).
    fn source_bus(cgb: bool, page: u8) -> BusKind {
        match page {
            0x80..=0x9F => BusKind::Video,
            0xC0..=0xDF if cgb => BusKind::Wram,
            _ => BusKind::External,
        }
    }
}

impl Interconnect {
    /// The FF46 page lines: the register drives the transfer's A8-A15
    /// directly, so a rewrite retargets a running transfer at once.
    fn oam_dma_page(&self) -> u8 {
        self.dma_reg
    }

    /// FF46 was written with `value` (`dma_reg` already holds it). Called
    /// from the I/O write dispatch, inside the write's own M-cycle.
    pub(super) fn oam_dma_ff46_write(&mut self, _value: u8) {
        self.oam_dma.restart = true;
    }

    /// Advance the controller by one M-cycle. Called by `tick_machine` at
    /// the head of every machine M-cycle, after the timer and before the
    /// cycle's PPU dots; also during HALT/STOP (`cpu_halted`) and during
    /// the byte-copy M-cycles of a VRAM DMA ([`Self::vram_dma_has_bus`]).
    ///
    /// The head of the M-cycle stores the byte read in the last running one
    /// and clocks the PPU's cut-off from that cycle's ownership. A gated
    /// core clock (HALT, STOP, the speed-switch pause) stops the controller
    /// there: the first gated M-cycle still stores, nothing reads until
    /// the clock runs again (spec item 8). A read in that first gated
    /// M-cycle fails `oamdma_late_halt_stat_1` (DMG, CGB: byte 159 would land
    /// under HALT and the scan would find the object) and mooneye
    /// madness/mgb_oam_dma_halt_sprites (bytes 0-1 copied, byte 2 frozen).
    pub(super) fn oam_dma_tick(&mut self) {
        self.ppu.set_oam_scan_cut(self.oam_dma.bus.is_some());
        self.oam_dma_store();
        if self.cpu_halted {
            // Stopped mid-transfer, the controller holds its next access
            // (bus and OAM stay its own); stopped after its last read, it
            // lets go with this store (`oamdma_late_halt_stat_2`: HALT's
            // prefetch reads byte 159, and the next line's scan finds the
            // object).
            self.oam_dma.bus = self.oam_dma_frozen_access().map(|(_, byte)| byte);
            return;
        }
        self.oam_dma_run_cycle();
    }

    /// Store the byte in flight, if any.
    fn oam_dma_store(&mut self) {
        if let Some((index, byte)) = self.oam_dma.in_flight.take() {
            self.oam_dma_store_byte(index, byte);
        }
    }

    /// OAM index `index` takes `byte`. Indices past $9F only come from a
    /// VRAM DMA capture (its source address low byte) and reach the CPU CGB
    /// C extra OAM RAM.
    fn oam_dma_store_byte(&mut self, index: u8, byte: u8) {
        if index < 0xA0 {
            self.ppu.oam_dma_write(index, byte);
        } else {
            self.oam_dma.extra[extra_oam_cell(index)] = byte;
        }
    }

    /// The running half of an M-cycle: read the counted byte, then take a
    /// pending restart.
    fn oam_dma_run_cycle(&mut self) {
        self.oam_dma.bus = None;
        if let Some(k) = self.oam_dma.next {
            self.oam_dma.next = k.checked_add(1).filter(|&n| n < 0xA0);
            if self.vram_dma_has_bus() {
                // The VRAM DMA drives the data lines this M-cycle; the
                // source is not read and `oam_dma_bus_capture` latches the
                // VRAM DMA's byte. The CPU is stalled, so nothing reads this.
                self.oam_dma.bus = Some(0xFF);
            } else {
                let addr = u16::from(self.oam_dma_page()) << 8 | u16::from(k);
                let byte = self.oam_dma_source_read(addr);
                self.oam_dma.bus = Some(byte);
                self.oam_dma.in_flight = Some((k, byte));
            }
        }
        if self.oam_dma.restart {
            self.oam_dma.restart = false;
            self.oam_dma.next = Some(0);
        }
    }

    /// The transfer's read of `addr` from the device its page decodes to
    /// (spec item 3). External-bus reads drive the cartridge data lines as
    /// a CPU read does.
    ///
    /// CGB pages $E0-$FF put the address on the cartridge bus with /CS
    /// asserted (gbctr Table 9.1) and no device answers: WRAM is on its own
    /// bus, and the cgb04c `oamdma_src{E000,EF00,F000,FE00,FF00}` rows read
    /// $FF even where cartridge RAM at `addr - $4000` holds data. The
    /// transfer reads the undriven bus (gbctr §3.1, [`Self::ext_open_bus`]):
    /// $FF in every row, the last driven byte only right after a drive.
    fn oam_dma_source_read(&mut self, addr: u16) -> u8 {
        match addr >> 8 {
            0x00..=0x7F => {
                let byte = self.cart.read_rom(addr);
                self.drive_ext_bus(byte)
            }
            0x80..=0x9F => self.ppu.vram_read_raw(addr),
            0xA0..=0xBF => self.read_cart_ram(addr),
            0xE0..=0xFF if self.model.is_cgb() => self.ext_open_bus(),
            _ => self.read_wram_bus(addr),
        }
    }

    /// [`Self::oam_dma_source_read`] without its bus side effects.
    fn oam_dma_source_peek(&self, addr: u16) -> u8 {
        match addr >> 8 {
            0x00..=0x7F => self.cart.read_rom(addr),
            0x80..=0x9F => self.ppu.vram_read_raw(addr),
            0xA0..=0xBF => self.cart.read_ram(addr, self.ext_open_bus()).0,
            0xE0..=0xFF if self.model.is_cgb() => self.ext_open_bus(),
            _ => self.wram[self.wram_index(addr)],
        }
    }

    /// Whether the OAM DMA takes the CPU's access to `addr` in this
    /// M-cycle instead of the addressed memory. Queried after the cycle's
    /// `tick_machine`: by `read_no_tick` and `write_no_tick` before they
    /// decode `addr` (a taken access goes to [`Self::oam_dma_cpu_read`] /
    /// [`Self::oam_dma_cpu_write`] and nowhere else), by `Bus::write`
    /// (a taken write does not drive the cartridge bus), and by
    /// `maybe_oam_bug` (a taken access does not corrupt OAM).
    ///
    /// Taken while the transfer owns this M-cycle: OAM (the CPU gate), the
    /// source's bus, and on the CGB the WRAM bus while the transfer drives
    /// the external address lines (spec item 6). The halted CPU makes no
    /// access.
    pub(super) fn oam_dma_claims(&self, addr: u16) -> bool {
        if self.oam_dma.bus.is_none() || self.cpu_halted {
            return false;
        }
        let cgb = self.model.is_cgb();
        let source = OamDma::source_bus(cgb, self.oam_dma_page());
        match cpu_bus(cgb, addr) {
            BusKind::Oam => true,
            BusKind::Internal => false,
            BusKind::Wram if source == BusKind::External => true,
            bus => bus == source,
        }
    }

    /// The value a CPU read of `addr` returns when [`Self::oam_dma_claims`]
    /// takes it: `$FF` behind the OAM gate, the transfer's byte on its own
    /// bus, and on the CGB the WRAM cell the transfer's address lines select.
    pub(super) fn oam_dma_cpu_read(&mut self, addr: u16) -> u8 {
        let cgb = self.model.is_cgb();
        match cpu_bus(cgb, addr) {
            BusKind::Oam => 0xFF,
            BusKind::Wram if OamDma::source_bus(cgb, self.oam_dma_page()) == BusKind::External => {
                self.wram[self.oam_dma_wram_redirect(addr)]
            }
            bus => {
                if cgb && bus == BusKind::Video {
                    // CGB VRAM source: the CPU reads the byte, OAM gets $00
                    // (`oamdma_src{8000,9F00}_busypop{7FFF,9FFF}` cgb04c;
                    // DMG prints the byte). Measured on those rows; no
                    // schematic of the CGB's VRAM bus derives it.
                    if let Some((_, byte)) = self.oam_dma.in_flight.as_mut() {
                        *byte = 0x00;
                    }
                }
                self.oam_dma.bus.unwrap_or(0xFF)
            }
        }
    }

    /// The effect of a CPU write of `value` to `addr` when
    /// [`Self::oam_dma_claims`] takes it. No memory takes the write (DMG die
    /// p.8 gates /WR off while the transfer owns the external bus; the
    /// `busypush{A001,C001,8001}` rows keep their cells); OAM's byte in
    /// flight takes the table of spec item 4.
    pub(super) fn oam_dma_cpu_write(&mut self, addr: u16, value: u8) {
        let cgb = self.model.is_cgb();
        let page = self.oam_dma_page();
        let source = OamDma::source_bus(cgb, page);
        let bus = cpu_bus(cgb, addr);
        if bus == BusKind::Oam {
            return;
        }
        if bus == BusKind::Wram && source == BusKind::External {
            let i = self.oam_dma_wram_redirect(addr);
            self.wram[i] = value;
            return;
        }
        let Some((index, byte)) = self.oam_dma.in_flight else {
            return;
        };
        let stored = match source {
            // CGB WRAM bus: the write is lost (the `srcC000` push to C001).
            BusKind::Wram => byte,
            // CGB VRAM source: $00. Measured: storing the CPU's byte fails
            // the six `oamdma_src{8000,9F00}_busypush{8001,A001}*` [cgb04c]
            // rows; no schematic of the CGB's VRAM bus derives it.
            BusKind::Video if cgb => 0x00,
            // DMG board WRAM drives the internal bus with the CPU: the
            // precharged lines are pulled low by either (gbctr §3.1), so
            // the two combine as AND (the `src{C0..FF}` push rows).
            BusKind::External if !cgb && page >= 0xC0 => value & byte,
            // A cartridge device or the DMG VRAM loses to the CPU's data
            // (the `src{00..7F,A0..BF}` push rows: keeping the transfer's
            // byte fails 105 `oamdma` rows [dmg08, cgb04c]). Measured.
            _ => value,
        };
        self.oam_dma.in_flight = Some((index, stored));
    }

    /// CGB: the WRAM cell a non-conflicting C000-FDFF access reaches while
    /// the transfer drives the external address lines. The bank select is
    /// taken from those lines: their A12 is FF46 bit 4, so bit 4 set picks
    /// the SVBK bank and clear picks bank 0, whatever the CPU's own A12; the
    /// low 12 bits are the CPU's. Rows: the cgb04c push and pop rows with an
    /// external source; "always bank 0" fails 50 of them
    /// (`oamdma/oamdma_src{7F00,BF00,...}_busy{push,pop}*`).
    fn oam_dma_wram_redirect(&self, addr: u16) -> usize {
        let offset = usize::from(addr & 0x0FFF);
        if self.oam_dma_page() & 0x10 == 0 {
            offset
        } else {
            usize::from(self.svbk & 7).max(1) * 0x1000 + offset
        }
    }

    /// One M-cycle of a VRAM DMA that owns the bus: the (address, byte)
    /// pairs it moved, in order (two at single speed, one in double speed,
    /// fewer on a transfer's last cycle). Called after that cycle's
    /// `tick_machine`, also while `cpu_halted` (the speed-switch pause).
    ///
    /// A transfer that counted this M-cycle did not read its source: it
    /// latches the last byte the VRAM DMA put on the bus, for the OAM index
    /// that byte's address low byte selects (spec item 9). Rows:
    /// `oamdmasrcC000_hdmasrc0000` (OAM $0B = ROM $000B), `dma/
    /// hdma_transition_oamdma_1` (the first byte of the pair fails both).
    /// The hwtests `oamdmasrcC000_gdmasrc*_oamdumper*.dump` hardware images
    /// pin the rest: the double-speed dumps (`_ds_1`-`_ds_3`) need the
    /// capture of the single byte, and in `gdmasrcC000_gdmalen13_oamdumper_
    /// {1,2}` and `gdmasrcC0F0_gdmalen13_oamdumper_1` the odd cells of the
    /// extra OAM RAM hold the bytes of source offsets $B9-$BF, $D9-$DF and
    /// $F9-$FF: captures past $9F land at `index & $E7`, the last one wins
    /// (docs/rederivation/oam-dma/debias-dumps.tsv).
    pub(super) fn oam_dma_bus_capture(&mut self, bus: &[(u16, u8)]) {
        if self.oam_dma.bus.is_none() || self.cpu_halted {
            return;
        }
        if let Some(&(addr, byte)) = bus.last() {
            self.oam_dma.bus = Some(byte);
            self.oam_dma.in_flight = Some((addr as u8, byte));
        }
    }

    /// A HALT or STOP wake released the core clock (`set_cpu_halted(false)`).
    /// Not called when the speed-switch pause ends.
    ///
    /// The M-cycle that observed the wake ticked with the clock still gated,
    /// yet it is the CPU's first running M-cycle: the controller takes it
    /// here (`oamdmasrc80_halt_{m2irq,lycirq}_read8000` `out81`: 0 advancing
    /// M-cycles inside the HALT span print 82, 2 print 80), and its byte is
    /// stored at once (`halt_wake_advances_oam_dma_one_catchup_cycle`; oracle
    /// only: the spec allows either and no ROM row tells them apart; a ROM
    /// that reads FE05 in the release's own M-cycle would settle it). The speed-switch
    /// pause ends ahead of an ordinary running
    /// M-cycle instead (`oamdmasrcC0_speedchange_readC000` `out11`).
    pub(super) fn oam_dma_wake(&mut self) {
        self.oam_dma_run_cycle();
        self.oam_dma_store();
    }

    /// For the PPU when the core clock stops: the OAM index the transfer
    /// was about to store and the byte it read for it, or `None` when no
    /// store is in progress (see `Ppu::set_oam_dma_freeze`).
    ///
    /// The clock stops with the counter on its next index and that byte on
    /// the source bus: `ldh (DMA),a / nop / halt` leaves bytes 0-1 copied
    /// and byte 2 mid-access (mooneye madness/mgb_oam_dma_halt_sprites.s).
    pub(super) fn oam_dma_frozen_access(&self) -> Option<(u8, u8)> {
        let k = self.oam_dma.next?;
        let addr = u16::from(self.oam_dma_page()) << 8 | u16::from(k);
        Some((k, self.oam_dma_source_peek(addr)))
    }

    /// A transfer is in progress. Read only by the debugger's "OAM DMA bad
    /// access" exception break.
    pub(super) fn oam_dma_running(&self) -> bool {
        self.oam_dma.bus.is_some() || self.oam_dma.next.is_some()
    }

    /// CPU CGB C ([`Model::Cgb`]) read of the extra OAM RAM at `addr`
    /// (FEA0-FEFF), the PPU's OAM lock already checked by the caller.
    pub(super) fn cgb_extra_oam_read(&self, addr: u16) -> u8 {
        self.oam_dma.extra[extra_oam_cell(addr as u8)]
    }

    /// CPU CGB C write of the extra OAM RAM, the PPU's OAM lock already
    /// checked by the caller.
    pub(super) fn cgb_extra_oam_write(&mut self, addr: u16, value: u8) {
        self.oam_dma.extra[extra_oam_cell(addr as u8)] = value;
    }

    /// The OAM DMA portion of the interconnect's save-state stream, between
    /// the acknowledge-window bytes and the VRAM DMA counters. It carries
    /// this module's state, the extra OAM RAM, `dma_reg` and `cpu_halted`.
    pub(super) fn write_oam_dma_state(&self, w: &mut Writer) {
        let d = &self.oam_dma;
        w.u8(self.dma_reg);
        w.bool(self.cpu_halted);
        w.bool(d.restart);
        w.write_opt(&d.next, |w, &k| w.u8(k));
        w.write_opt(&d.in_flight, |w, &(index, byte)| {
            w.u8(index);
            w.u8(byte);
        });
        w.write_opt(&d.bus, |w, &byte| w.u8(byte));
        w.bytes(&d.extra);
    }

    /// Reads what [`Self::write_oam_dma_state`] writes, for every stream
    /// version that loads.
    pub(super) fn read_oam_dma_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        if r.version() < 37 {
            return self.read_oam_dma_state_v36(r);
        }
        self.dma_reg = r.u8()?;
        self.cpu_halted = r.bool()?;
        self.oam_dma.restart = r.bool()?;
        self.oam_dma.next = r.read_opt(Reader::u8)?.filter(|&k| k < 0xA0);
        self.oam_dma.in_flight = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.oam_dma.bus = r.read_opt(Reader::u8)?;
        r.bytes_into(&mut self.oam_dma.extra)
    }

    /// The layout up to v36 (read off states the earlier build saved),
    /// translated exactly. It held the FF46 value; the running count as
    /// (source address, next index); the start latch as (source address,
    /// M-cycles to the count's reset: 1 after the write, 0 after the next
    /// M-cycle); a flag set in the M-cycles that both stored and read; the
    /// byte awaiting its store; `cpu_halted`; this M-cycle's source access as
    /// (source kind, page, index, byte), absent while frozen; and the 24 extra
    /// OAM RAM bytes in [`extra_oam_cell`] order. Both addresses repeat FF46,
    /// and the flag and the access's kind, page and index follow from the
    /// rest, so they are dropped.
    fn read_oam_dma_state_v36(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.dma_reg = r.u8()?;
        let run = r.read_opt(|r| Ok((r.u16()?, r.u8()?)))?;
        let reset_in = r.read_opt(|r| Ok((r.u16()?, r.u8()?)))?.map(|(_, n)| n);
        r.skip(1)?;
        self.oam_dma.in_flight = r.read_opt(|r| Ok((r.u8()?, r.u8()?)))?;
        self.cpu_halted = r.bool()?;
        let access = r.read_opt(|r| {
            r.skip(3)?;
            r.u8()
        })?;
        r.bytes_into(&mut self.oam_dma.extra)?;
        self.oam_dma.restart = reset_in.is_some_and(|n| n > 0);
        self.oam_dma.next = if reset_in == Some(0) {
            Some(0)
        } else {
            run.map(|(_, k)| k).filter(|&k| k < 0xA0)
        };
        // A frozen transfer kept no access; this one holds its next.
        self.oam_dma.bus = match access {
            Some(byte) => Some(byte),
            None if self.cpu_halted => self.oam_dma_frozen_access().map(|(_, byte)| byte),
            None => None,
        };
        Ok(())
    }
}
