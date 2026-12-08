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
