// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The HALT latches v26 re-meant and the STOP countdown v28 added.

use super::*;

fn machine() -> Interconnect {
    Interconnect::new(Model::Dmg, Cartridge::from_bytes(vec![0; 0x8000]).unwrap())
}

/// The block [`Interconnect::read_halt_latches`] reads: the HALT-entry IF
/// latch 0x55, up to v35 the five retired fields between (non-zero here),
/// the HALT-exit gate 0x66, and from v28 the STOP countdown 7.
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
    w.u8(0x66);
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
    assert_eq!(ic.halt_exit_gate, fresh.halt_exit_gate);
    assert_eq!(ic.stop_div_reset_in, fresh.stop_div_reset_in);
}

#[test]
fn halt_latches_from_v26_and_the_stop_countdown_from_v28_are_read() {
    let ic = read_as(26);
    assert_eq!((ic.halt_entry_if, ic.halt_exit_gate), (0x55, 0x66));
    assert_eq!(ic.stop_div_reset_in, machine().stop_div_reset_in);
    assert_eq!(read_as(28).stop_div_reset_in, 7);
}

#[test]
fn state_v35_with_nonzero_dropped_fields_loads() {
    let (old, new) = (read_as(35), read_as(36));
    assert_eq!((old.halt_entry_if, old.halt_exit_gate), (0x55, 0x66));
    assert_eq!(old.stop_div_reset_in, new.stop_div_reset_in);
    assert_eq!((new.halt_entry_if, new.halt_exit_gate), (0x55, 0x66));
}
