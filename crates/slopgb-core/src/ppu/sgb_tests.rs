// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Unit tests for the SGB presentation parser ([`SgbView::sgb_command`]).
//! Packet layouts cite Pan Docs "SGB Command $xx".

use super::*;

/// Build a 16-byte command packet: `header` (command × 8 + length) then the
/// data bytes, zero-padded.
fn packet(header: u8, body: &[u8]) -> [u8; 16] {
    let mut p = [0u8; 16];
    p[0] = header;
    p[1..1 + body.len()].copy_from_slice(body);
    p
}

// ---- Sound / data / flags / jump ----

/// SOUND ($08) queues an effect event; the host drains it.
#[test]
fn sound_event_queues_and_drains() {
    let mut s = SgbView::new();
    s.sgb_command(&packet(0x08 * 8 + 1, &[0x11, 0x22, 0x33, 0x44]));
    assert_eq!(
        s.take_sound_event(),
        Some(crate::SgbSound {
            effect_a: 0x11,
            effect_b: 0x22,
            attenuation: 0x33,
            effect_bank: 0x44,
        })
    );
    assert_eq!(s.take_sound_event(), None, "queue drained");
}

/// DATA_SND ($0F) stores an inline SNES-RAM write for the host to consume.
#[test]
fn data_snd_stores_packet() {
    let mut s = SgbView::new();
    s.sgb_command(&packet(0x0F * 8 + 1, &[0xAB, 0xCD]));
    let got = s.take_data_snd().expect("packet stored");
    assert_eq!(got[0], 0xAB);
    assert_eq!(got[1], 0xCD);
    assert_eq!(s.take_data_snd(), None);
}

/// The flag commands ($0C-$0E/$19) and JUMP ($12) are stored and exposed.
#[test]
fn flags_and_jump_stored() {
    let mut s = SgbView::new();
    s.sgb_command(&packet(0x0C * 8 + 1, &[1])); // ATRC_EN
    s.sgb_command(&packet(0x0E * 8 + 1, &[1])); // ICON_EN
    s.sgb_command(&packet(0x19 * 8 + 1, &[1])); // PAL_PRI
    s.sgb_command(&packet(0x12 * 8 + 1, &[0x00, 0x80, 0x01])); // JUMP → 0x018000
    let f = s.flags();
    assert!(f.atrc_en && f.icon_en && f.pal_pri);
    assert!(!f.test_en);
    assert_eq!(f.jump, Some(0x01_8000));
}

// ---- Default border + boot intro / cross-fade ($01/§Phase-1b) ----

/// The original default border is drawn from power-on: the live GB screen is
/// blitted into the inset and the surrounding area is the (non-inset) frame.
#[test]
fn default_border_draws_frame_and_inset() {
    let mut ppu = Ppu::new(Model::Sgb);
    let inset = 0x11_2233;
    ppu.front.fill(inset);
    ppu.sgb_composite_border();
    let b = ppu
        .sgb_border()
        .expect("default border always present on SGB");
    let at = |x: usize, y: usize| b[y * crate::SGB_BORDER_W + x];
    assert_eq!(at(48, 40), inset, "inset top-left shows the GB screen");
    assert_eq!(
        at(207, 183),
        inset,
        "inset bottom-right shows the GB screen"
    );
    assert_ne!(
        at(0, 0),
        inset,
        "the border corner is the default frame, not the inset"
    );
}

/// Boot intro: the default border fades up from black. The first presented
/// frame is dimmer than the settled frame; after `FADE_LEN` boundaries it is
/// fully settled (the inset shows its true colour).
#[test]
fn boot_intro_fades_in_from_black() {
    let mut ppu = Ppu::new(Model::Sgb);
    ppu.front.fill(0xFF_FFFF); // white inset → easy brightness check
    let inset_idx = 40 * crate::SGB_BORDER_W + 48;

    ppu.sgb_frame_boundary(); // frame 1 of the fade
    let after_first = ppu.sgb_border().unwrap()[inset_idx];
    assert_ne!(
        after_first, 0xFF_FFFF,
        "first frame is mid-fade (not full brightness)"
    );
    assert!(after_first < 0xFF_FFFF, "fading up from black");

    for _ in 1..FADE_LEN {
        ppu.sgb_frame_boundary();
    }
    assert_eq!(
        ppu.sgb_border().unwrap()[inset_idx],
        0xFF_FFFF,
        "settled after FADE_LEN frames"
    );
    assert_eq!(ppu.sgb.as_ref().unwrap().fade, 0, "fade counter exhausted");
}

/// A ROM border transfer (CHR_TRN+PCT_TRN) restarts the fade — the cross-fade
/// from the previous (default) border to the new one.
#[test]
fn border_transfer_restarts_crossfade() {
    let mut ppu = Ppu::new(Model::Sgb);
    ppu.front.fill(0x40_4040);
    // Settle the boot intro first.
    for _ in 0..FADE_LEN {
        ppu.sgb_frame_boundary();
    }
    assert_eq!(ppu.sgb.as_ref().unwrap().fade, 0, "boot fade settled");

    // A CHR_TRN and a PCT_TRN land, then the frame boundary consumes them.
    {
        let s = ppu.sgb.as_mut().unwrap();
        s.sgb_command(&packet(0x13 * 8 + 1, &[0])); // CHR_TRN bank 0
        s.run_pending_transfer();
        s.sgb_command(&packet(0x14 * 8 + 1, &[])); // PCT_TRN
        s.run_pending_transfer();
        assert!(s.fade_pending, "border transfer flags a cross-fade");
    }
    ppu.sgb_frame_boundary();
    assert_eq!(
        ppu.sgb.as_ref().unwrap().fade,
        FADE_LEN - 1,
        "cross-fade started and stepped once"
    );
}
