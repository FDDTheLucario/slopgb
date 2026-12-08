// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Envelope unit behaviours (docs/rederivation/apu.md §Envelope).

use crate::apu::envelope::Envelope;

fn stopped_at(volume: u8, reg: u8, railed: bool) -> Envelope {
    Envelope {
        reg,
        volume,
        railed,
        ..Envelope::default()
    }
}

#[test]
fn an_nrx2_write_keeps_the_rail_and_a_railed_zero_period_steps_like_a_running_one() {
    // Oracle only (CPU CGB E, AGB, DMG): decrease with period 0, stopped at
    // 0, then increase with period 0: the inversion gives 15 and the railed
    // envelope also takes the old direction's step, 14; unrailed it does not.
    let mut railed = stopped_at(0, 0xF0, true);
    railed.write(0xA8, false);
    assert_eq!(railed.volume, 14);
    assert!(railed.railed, "the write leaves the rail latch set");
    let mut free = stopped_at(0, 0xF0, false);
    free.write(0xA8, false);
    assert_eq!(free.volume, 15);
}

#[test]
fn the_rail_latch_is_set_by_an_arming_that_finds_the_volume_at_its_rail() {
    // Oracle only (CPU CGB E): an increasing period-1 envelope steps to 15;
    // NRx2 = $08 twice before the next arming takes one step from 15 in the
    // old direction (an unlatched period 0), to 0. Written after that
    // arming, the same two writes leave 15: the arming latched the rail.
    let mut e = stopped_at(14, 0x09, false);
    e.arm();
    e.event(false);
    assert_eq!(e.volume, 15);
    assert!(!e.railed, "reaching the rail does not latch it");
    e.write(0x08, false);
    e.write(0x08, false);
    assert_eq!(e.volume, 0);

    let mut e = stopped_at(15, 0x09, false);
    e.arm();
    assert!(e.railed, "an arming at the rail latches it");
    e.write(0x08, false);
    e.write(0x08, false);
    assert_eq!(e.volume, 15);
}
