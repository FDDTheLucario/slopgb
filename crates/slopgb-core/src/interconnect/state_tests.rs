// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The HALT latches v26 re-meant, the STOP countdown v28 added, the OAM DMA
//! portion v37 re-laid and the VRAM DMA portion v39 re-laid.

use super::*;

fn machine() -> Interconnect {
    Interconnect::new(Model::Dmg, Cartridge::from_bytes(vec![0; 0x8000]).unwrap())
}

/// The block [`Interconnect::read_halt_latches`] reads: the HALT-entry IF
/// latch 0x55, up to v35 the five retired fields between (non-zero here),
/// up to v38 the VRAM DMA engine's HALT byte 0x66, and from v28 the STOP
/// countdown 7.
fn block(version: u16) -> Vec<u8> {
    let mut w = Writer::new();
    w.u8(0x55);
    if version < 36 {
        w.u64(1);
        w.u32(2);
        w.u64(3);
        w.bool(true);
        w.u64(4);
    }
    if version < 39 {
        w.u8(0x66);
    }
    if version >= 28 {
        w.u8(7);
    }
    w.into_vec()
}

fn read_as(version: u16) -> Interconnect {
    let bytes = block(version);
    let mut r = Reader::new(&bytes);
    r.set_version(version);
    let mut ic = machine();
    ic.read_halt_latches(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "v{version} reads the whole block");
    ic
}

#[test]
fn halt_latches_before_v26_keep_the_fresh_values() {
    let fresh = machine();
    let ic = read_as(25);
    assert_eq!(ic.halt_entry_if, fresh.halt_entry_if);
    assert_eq!(ic.stop_div_reset_in, fresh.stop_div_reset_in);
}

#[test]
fn halt_latches_from_v26_and_the_stop_countdown_from_v28_are_read() {
    let ic = read_as(26);
    assert_eq!(ic.halt_entry_if, 0x55);
    assert_eq!(ic.stop_div_reset_in, machine().stop_div_reset_in);
    assert_eq!(read_as(28).stop_div_reset_in, 7);
}

#[test]
fn state_v35_with_nonzero_dropped_fields_loads() {
    let (old, new) = (read_as(35), read_as(36));
    assert_eq!(old.halt_entry_if, 0x55);
    assert_eq!(old.stop_div_reset_in, new.stop_div_reset_in);
    assert_eq!(new.halt_entry_if, 0x55);
}

/// A v36 OAM DMA portion: FF46 $10; the running count (source address,
/// next index); the reset latch (source address, M-cycles to the reset); the
/// retired flag; the byte in flight; `cpu_halted`; this M-cycle's access
/// (kind, page, index, byte); the extra OAM RAM 0..24.
fn oam_dma_v36(
    run: Option<u8>,
    reset_in: Option<u8>,
    in_flight: Option<(u8, u8)>,
    halted: bool,
    access: Option<u8>,
) -> Interconnect {
    let mut w = Writer::new();
    w.u8(0x10);
    w.write_opt(&run, |w, &k| {
        w.u16(0x1000);
        w.u8(k);
    });
    w.write_opt(&reset_in, |w, &n| {
        w.u16(0x1000);
        w.u8(n);
    });
    w.bool(true);
    w.write_opt(&in_flight, |w, &(i, b)| {
        w.u8(i);
        w.u8(b);
    });
    w.bool(halted);
    w.write_opt(&access, |w, &b| {
        w.u8(0);
        w.u8(0x10);
        w.u8(0);
        w.u8(b);
    });
    let extra: Vec<u8> = (0..24).collect();
    w.bytes(&extra);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    r.set_version(36);
    let mut ic = machine();
    ic.read_oam_dma_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "the whole v36 portion is read");
    ic
}

#[test]
fn oam_dma_v36_running_transfer_translates() {
    let ic = oam_dma_v36(Some(0x12), None, Some((0x11, 0xAB)), false, Some(0xAB));
    let d = &ic.oam_dma;
    assert_eq!(ic.dma_reg, 0x10);
    assert!(!ic.cpu_halted && !d.restart);
    assert_eq!(d.next, Some(0x12));
    assert_eq!(d.in_flight, Some((0x11, 0xAB)));
    assert_eq!(d.bus, Some(0xAB));
    assert_eq!(d.extra[23], 23);
    // After the last read the count is gone.
    assert_eq!(
        oam_dma_v36(None, None, Some((0x9F, 1)), false, Some(1))
            .oam_dma
            .next,
        None
    );
}

#[test]
fn oam_dma_v36_reset_latch_translates() {
    // Written this M-cycle: the running count still takes the next one.
    let ic = oam_dma_v36(Some(0x50), Some(1), None, false, None);
    assert!(ic.oam_dma.restart);
    assert_eq!(ic.oam_dma.next, Some(0x50));
    // The M-cycle after the write: byte 0 comes next.
    let ic = oam_dma_v36(Some(0x51), Some(0), Some((0x50, 7)), false, Some(7));
    assert!(!ic.oam_dma.restart);
    assert_eq!(ic.oam_dma.next, Some(0));
    assert_eq!(ic.oam_dma.bus, Some(7));
}

#[test]
fn oam_dma_v36_frozen_transfer_holds_its_next_access() {
    // A zero ROM: the frozen access reads $00 from page $10.
    let ic = oam_dma_v36(Some(0x0D), None, None, true, None);
    assert!(ic.cpu_halted);
    assert_eq!(ic.oam_dma.bus, Some(0x00));
    // Halted after the last store: nothing held.
    assert_eq!(oam_dma_v36(None, None, None, true, None).oam_dma.bus, None);
}

#[test]
fn oam_dma_state_round_trips() {
    let mut ic = machine();
    ic.dma_reg = 0x9F;
    ic.cpu_halted = true;
    ic.oam_dma.restart = true;
    ic.oam_dma.next = Some(0x42);
    ic.oam_dma.in_flight = Some((0xA9, 0x5A));
    ic.oam_dma.bus = Some(0x5A);
    ic.oam_dma.extra[5] = 0x77;
    let mut w = Writer::new();
    ic.write_oam_dma_state(&mut w);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    r.set_version(37);
    let mut back = machine();
    back.read_oam_dma_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    assert_eq!((back.dma_reg, back.cpu_halted), (0x9F, true));
    let (a, b) = (&ic.oam_dma, &back.oam_dma);
    assert_eq!(
        (a.restart, a.next, a.in_flight, a.bus),
        (b.restart, b.next, b.in_flight, b.bus)
    );
    assert_eq!(a.extra, b.extra);
}

/// A v1-v37 VRAM DMA portion: source C120, destination 8340, the FF55 byte,
/// the arming, the latched request and the four dropped HALT bytes (non-zero).
fn vram_dma_v37(ff55: u8, arming: u8, request: Option<u8>) -> Interconnect {
    let mut w = Writer::new();
    w.u16(0xC120);
    w.u16(0x8340);
    w.u8(ff55);
    w.u8(arming);
    w.write_opt(&request, |w, &k| w.u8(k));
    w.bytes(&[1, 2, 3, 4]);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    r.set_version(37);
    let mut ic = machine();
    ic.read_vram_dma_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0, "the whole v37 portion is read");
    ic
}

#[test]
fn vram_dma_v37_portion_translates() {
    // Armed with the LCD off, a block latched (oracle state after the arm).
    let ic = vram_dma_v37(0x05, 1, Some(0));
    assert_eq!(ic.vram_dma_read_ff55(), 0x05);
    assert_eq!((ic.vram_dma.src, ic.vram_dma.dst), (0xC120, 0x8340));
    assert!(ic.vram_dma.hblank);
    assert!(ic.vram_dma.seen, "the LCD is off: the level is high");
    let mut ic = ic;
    ic.service_vram_dma();
    assert_eq!(ic.vram_dma_read_ff55(), 0x04, "the latched block runs");
    // A general-purpose transfer latched.
    let mut ic = vram_dma_v37(0x02, 0, Some(2));
    ic.service_vram_dma();
    assert_eq!(ic.vram_dma_read_ff55(), 0xFF);
    assert_eq!(ic.vram_dma.dst, 0x8370);
    // Disarmed by the LCD going off, FF55 still reading it running.
    let ic = vram_dma_v37(0x04, 0, None);
    assert!(!ic.vram_dma.hblank);
    assert_eq!(ic.vram_dma_read_ff55(), 0x04);
}

#[test]
fn vram_dma_state_round_trips() {
    let mut ic = machine();
    ic.vram_dma_write(0xFF51, 0xC1);
    ic.vram_dma_write(0xFF52, 0x20);
    ic.vram_dma_write(0xFF53, 0x83);
    ic.vram_dma_write(0xFF54, 0x40);
    ic.vram_dma_write(0xFF55, 0x85);
    let mut w = Writer::new();
    ic.write_vram_dma_state(&mut w);
    let bytes = w.into_vec();
    let mut r = Reader::new(&bytes);
    r.set_version(39);
    let mut back = machine();
    back.read_vram_dma_state(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    let (a, b) = (&ic.vram_dma, &back.vram_dma);
    assert_eq!(
        (a.src, a.dst, a.len, a.stopped, a.hblank),
        (b.src, b.dst, b.len, b.stopped, b.hblank)
    );
    assert_eq!((a.level, a.seen), (b.level, b.seen));
    assert!(a.request == b.request);
    back.service_vram_dma();
    assert_eq!(
        back.vram_dma_read_ff55(),
        0x04,
        "the arm's latched block runs"
    );
}
