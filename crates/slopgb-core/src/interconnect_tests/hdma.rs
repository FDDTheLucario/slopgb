// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — hdma tests (split for file size).

use super::*;

/// A GDMA write only *requests* the transfer; the copy comes at the CPU's
/// next service ([`Bus::run_dma`]).
#[test]
fn gdma_copies_at_the_next_service() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x40);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x03); // 4 blocks = 64 bytes, requested
    assert_eq!(b.peek_no_io(0x8000), 0x00, "nothing copied yet");
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.peek_no_io(0x803F), 0x7F);
    assert_eq!(b.read(0xFF55), 0xFF, "completed");
    // HDMA1-4 are write-only.
    assert_eq!(b.read(0xFF51), 0xFF);
    assert_eq!(b.read(0xFF54), 0xFF);
}

/// The opcode fetch samples before a flagged block takes the bus.
/// `dma/hdma_pc_7ffe` and `late_gdma_pc_7ffe_1` arm a transfer with the `ldh (FF55),a` at
/// `$7FFE`, so the next fetch comes from `$8000` — the block's destination —
/// and runs the old byte (`$FA`, `ld a,(nnnn)`) with copied operands.
#[test]
fn opcode_fetch_samples_before_the_block() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0x8000, 0xFA);
    b.write(0xFF55, 0x00); // one GDMA block, flagged
    assert_eq!(b.fetch(0x8000), 0xFA, "the fetch sees the pre-block byte");
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40, "the block follows the fetch");
}

#[test]
fn gdma_continues_from_incremented_addresses() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x00, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x00); // one block
    b.tick();
    b.run_dma();
    b.write(0xFF55, 0x00); // next block continues at +0x10
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0x8010), 0x10);
    assert_eq!(b.read(0x801F), 0x1F);
}

/// FF51-FF54 write straight into the *live* DMA address counters:
/// rewriting only FF51 after blocks have copied keeps the incremented
/// low byte, so the next transfer reads from (new high byte | live low
/// byte), not from a fresh xx00.
#[test]
fn hdma_partial_src_rewrite_blends_live_counter() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x00, 0x30);
    fill_wram(&mut b, 0xD030, 0xA0, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x02); // 3 blocks: src counter is then 0xC030
    b.tick();
    b.run_dma();
    b.write(0xFF51, 0xD0); // rewrite the high byte only
    b.write(0xFF55, 0x00); // 1 block: src 0xD030.., dst continues at 0x30
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0x8030), 0xA0, "live low byte kept: src 0xD030");
    assert_eq!(b.read(0x803F), 0xAF);
}

/// VRAM and 0xE000+ are not valid VRAM-DMA sources (Pan Docs "CGB
/// DMA"); the engine copies 0xFF instead of looping VRAM back into
/// itself.
#[test]
fn gdma_invalid_sources_fill_destination_with_ff() {
    for src in [0x8000u16, 0x9000, 0xE000, 0xF000] {
        let mut b = ic_cgb_mode();
        // Distinct data at the would-be source and the destination.
        b.write(0x8000, 0x12);
        b.write(0x9000, 0x34);
        for i in 0..16 {
            b.write(0x9800 + i, 0x55);
        }
        setup_gdma_regs(&mut b, src, 0x1800);
        b.write(0xFF55, 0x00); // one block
        b.tick();
        b.run_dma();
        for i in 0..16 {
            assert_eq!(b.read(0x9800 + i), 0xFF, "src {src:04X} byte {i}");
        }
    }
}

/// The destination is a full 16-bit counter: a transfer reaching
/// 0x10000 terminates there with FF55 bit 7 latched — it does *not*
/// wrap back into VRAM (hardware-captured by gambatte dma/dma_dst_wrap_2;
/// FF53 keeps the full high byte, masked only at the VRAM write).
#[test]
fn gdma_terminates_at_dest_0x10000_crossing() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0xFFF0);
    b.write(0xFF55, 0x01); // 2 blocks requested, only one fits
    b.tick();
    b.run_dma();
    assert_eq!(
        b.peek_no_io(0x9FF0),
        0x40,
        "dest 0xFFF0 masks to VRAM 0x1FF0"
    );
    assert_eq!(b.peek_no_io(0x9FFF), 0x4F);
    assert_eq!(b.peek_no_io(0x8000), 0x00, "no wrap into a second block");
    // With the display off the truncated GDMA still retires its whole
    // length, reading back $FF.
    assert_eq!(b.read(0xFF55), 0xFF);
}

#[test]
fn hblank_dma_one_block_per_hblank() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91); // LCD on: glitched line, hblank from ~dot 250
    b.write(0xFF55, 0x81); // hblank DMA, 2 blocks (PPU at dot 4)
    assert_eq!(b.read(0xFF55), 0x01, "2 blocks remaining reads 1");
    assert_eq!(b.peek_no_io(0x8000), 0x00, "nothing copied before hblank");
    // Run into the glitched line's hblank and its block.
    ticks(&mut b, 90); // ~dot 400 incl. the stall
    assert_eq!(b.read(0xFF55), 0x00, "one block left");
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.peek_no_io(0x800F), 0x4F);
    assert_eq!(
        b.peek_no_io(0x8010),
        0x00,
        "second block waits for next hblank"
    );
    // Run well into line 1's hblank.
    ticks(&mut b, 100);
    assert_eq!(b.read(0xFF55), 0xFF, "done");
    assert_eq!(b.peek_no_io(0x8010), 0x50);
    assert_eq!(b.peek_no_io(0x801F), 0x5F);
}

/// Cancelling latches bit 7 plus the *written* length bits — the
/// FF55 write replaces the live count before the cancel takes effect.
#[test]
fn hblank_dma_cancel_sets_bit7_and_latches_written_length() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x80);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x87); // 8 blocks
    ticks(&mut b, 90); // first hblank: one block done
    assert_eq!(b.read(0xFF55), 0x06);
    b.write(0xFF55, 0x02); // cancel, writing length bits 0x02
    assert_eq!(b.read(0xFF55), 0x82, "bit 7 + the written length bits");
    ticks(&mut b, 101); // into line 1's hblank
    assert_eq!(b.peek_no_io(0x8010), 0x00, "no further blocks after cancel");
}

/// Enabling HBlank DMA with the LCD off copies one block immediately
/// and leaves the transfer armed.
#[test]
fn hblank_enable_with_lcd_off_copies_one_block_immediately() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x81); // LCD is off
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.peek_no_io(0x800F), 0x4F);
    assert_eq!(b.peek_no_io(0x8010), 0x00, "exactly one block");
    assert_eq!(b.read(0xFF55), 0x00, "armed, one block left");
    // The remaining block fires at the first mode-0 entry after the
    // display comes on.
    b.write(0xFF40, 0x91);
    ticks(&mut b, 90);
    assert_eq!(b.peek_no_io(0x8010), 0x50);
    assert_eq!(b.read(0xFF55), 0xFF, "completed");
}

/// Enabling HBlank DMA inside the hblank window fires the first block
/// in that same hblank.
#[test]
fn hblank_enable_inside_window_fires_immediately() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    while !b.ppu.hblank_active() {
        b.tick();
        b.run_dma();
    }
    b.write(0xFF55, 0x80); // 1 block, enabled mid-hblank
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.read(0xFF55), 0xFF, "completed in the same hblank");
}

/// The arm's window closes one dot before the line wrap. In double speed an arm
/// committing at dot 454 fires (`dma/hdma_late_enable_ds_1`, want 1) and
/// one committing at the wrap waits for the next hblank (`_ds_2`, want 0).
#[test]
fn hblank_enable_fires_until_the_dot_before_the_line_wrap() {
    for (commit_dot, fires) in [(454u16, true), (456, false)] {
        let mut b = ic_cgb_mode();
        b.write(0xFF4D, 0x01);
        b.stop(0x0000, true); // double speed, instantly
        fill_wram(&mut b, 0xC000, 0x40, 0x10);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF40, 0x91);
        // The write's own M-cycle advances two dots before it commits.
        let mut guard = 0;
        while b.ppu.scan_pos() != (1, commit_dot - 2) {
            b.tick();
            guard += 1;
            assert!(guard < 1000, "line 1 dot {} never reached", commit_dot - 2);
        }
        b.write(0xFF55, 0x80);
        b.tick();
        b.run_dma();
        let copied = b.peek_no_io(0x8000) == 0x40;
        assert_eq!(copied, fires, "arm committing at line 1 dot {commit_dot}");
    }
}

/// A halt that begins *outside* the hblank window fires a block on a
/// wake landing inside one; a halt that begins inside it does not
/// retrigger the same hblank.
#[test]
fn halt_wake_inside_hblank_window_fires_block_once() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x80);
    // Halt right after arming, before the first hblank.
    b.set_cpu_halted(true);
    while !b.ppu.hblank_active() {
        b.tick();
        b.run_dma();
    }
    b.set_cpu_halted(false); // wake inside the window: block fires
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    // Re-arm inside the same hblank, halt, wake immediately: the halt
    // began inside the window — no retrigger.
    setup_gdma_regs(&mut b, 0xC000, 0x0010);
    assert!(b.ppu.hblank_active());
    b.write(0xFF55, 0x80);
    // (the enable itself fired a request: let it run, then re-halt)
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8010), 0x40);
}

/// Disabling the display retires ONE block of an armed HBlank transfer and
/// then kills the arming: the LCD-off state is an HBlank as far as the DMA is
/// concerned (the same reason arming while already off copies immediately),
/// so the pending block lands, but nothing further copies even
/// after the display returns, and FF55 keeps reading "active".
///
/// The block is hardware-pinned by `gambatte/dma/hdma_disable_display_1`
/// [Cgb], which arms `$80`, disables the LCD and reads the destination back
/// wanting the copied value; its `_2` sibling, one M-cycle later, wants the
/// pre-copy value.
#[test]
fn lcd_disable_retires_one_block_then_kills_the_arming() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x81); // armed with the LCD on, before any hblank
    b.write(0xFF40, 0x11); // display off
    ticks(&mut b, 300);
    assert_eq!(
        b.peek_no_io(0x8000),
        0x40,
        "the pending block retires into the LCD-off hblank"
    );
    // One of the two armed blocks copied, so the stale-active count is one
    // lower than it was armed with ($81 -> one block left, bit 7 clear).
    assert_eq!(
        b.read(0xFF55),
        0x00,
        "FF55 reads active (stale), one block spent"
    );
    b.write(0xFF40, 0x91); // re-enabling does not revive it
    ticks(&mut b, 500);
    assert_eq!(
        b.peek_no_io(0x8010),
        0x00,
        "no FURTHER block copies once the display returns"
    );
}

/// An OAM DMA running while a VRAM DMA owns the bus (hardware-pinned
/// by dma/hdma_transition_oamdma_1's 50 9E 52 9C and
/// oamdma/oamdmasrcC000_hdmasrc0000's single 94 capture).
#[test]
fn vram_dma_steal_advances_oam_dma_capturing_the_bus() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x50, 0xA0);
    for i in 0..0xA0 {
        b.write(0xFE00 + i, 0xF0);
    }
    setup_gdma_regs(&mut b, 0x1000, 0x0000); // ROM pattern i ^ 0x5A
    b.write(0xFF46, 0xC0); // cycle W: OAM DMA from WRAM
    ticks(&mut b, 4); // W+2..W+4 copy idx 0..2
    b.write(0xFF55, 0x00); // W+5 copies idx 3, then flags 1 GDMA block
    b.tick(); // W+6 copies idx 4; the boundary below hosts the steal
    b.run_dma();
    for _ in 0..160 {
        b.tick(); // let the transfer finish
        b.run_dma();
    }
    let rom = |i: u8| i ^ 0x5A;
    assert_eq!(b.peek_no_io(0xFE00), 0x50);
    assert_eq!(b.peek_no_io(0xFE02), 0x52);
    assert_eq!(b.peek_no_io(0xFE04), 0x54);
    assert_eq!(b.peek_no_io(0xFE01), rom(0x01), "capture over earlier copy");
    assert_eq!(b.peek_no_io(0xFE03), rom(0x03), "capture over earlier copy");
    assert_eq!(b.peek_no_io(0xFE05), rom(0x05));
    assert_eq!(b.peek_no_io(0xFE07), rom(0x07));
    assert_eq!(b.peek_no_io(0xFE09), rom(0x09));
    assert_eq!(b.peek_no_io(0xFE0B), rom(0x0B));
    for i in [0x06u16, 0x08, 0x0A, 0x0C] {
        assert_eq!(b.peek_no_io(0xFE00 + i), 0xF0, "idx {i:#x} skipped");
    }
    assert_eq!(b.peek_no_io(0xFE0D), 0x5D);
    assert_eq!(b.peek_no_io(0xFE0F), 0x5F);
    assert_eq!(b.peek_no_io(0xFE10), 0x60);
    assert_eq!(b.peek_no_io(0xFE9F), 0xEF);
}

/// A VRAM DMA from source offsets ≥ 0xA0 while an OAM DMA runs, on the
/// CGB-C extra OAM RAM behind FEA0-FEFF: the hwtests hardware images
/// `oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_{1,2}.dump` hold $B9, $BB,
/// $BD, $BF in FEA1-FEA7's odd cells (source offsets $B9-$BF, the last of
/// each cell's four aliases).
#[test]
fn vram_dma_steal_capture_reaches_extra_oam_ram() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x50, 0xA0);
    setup_gdma_regs(&mut b, 0x10A0, 0x0000);
    b.write(0xFF46, 0xC0);
    ticks(&mut b, 5);
    b.write(0xFF55, 0x00);
    b.tick();
    b.run_dma();
    for _ in 0..170 {
        b.tick(); // transfer done, OAM idle again
        b.run_dma();
    }
    assert_eq!(b.read(0xFEA1), 0xA9 ^ 0x5A);
    assert_eq!(b.read(0xFEA3), 0xAB ^ 0x5A);
    assert_eq!(b.read(0xFEA9), 0xA9 ^ 0x5A, "bits 3-4 alias");
}

/// The same in double speed, where the VRAM DMA copies one byte per
/// stolen M-cycle (the hwtests `oamdmasrcC000_gdmasrc*_oamdumper_ds_*.dump`
/// hardware images; reading the transfer's own source instead breaks all
/// five).
#[test]
fn vram_dma_steal_captures_every_byte_in_double_speed() {
    let mut b = ic_cgb_mode();
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, true)); // enter double speed instantly
    fill_wram(&mut b, 0xC000, 0x50, 0xA0);
    for i in 0..0xA0 {
        b.write(0xFE00 + i, 0xF0);
    }
    setup_gdma_regs(&mut b, 0x1000, 0x0000);
    b.write(0xFF46, 0xC0);
    ticks(&mut b, 4);
    b.write(0xFF55, 0x00);
    b.tick(); // the boundary below hosts the steal
    b.run_dma();
    for _ in 0..160 {
        b.tick();
        b.run_dma();
    }
    for i in 0..16u16 {
        assert_eq!(b.peek_no_io(0xFE00 + i), (i as u8) ^ 0x5A, "offset {i:#x}");
    }
    for i in 16..21u16 {
        assert_eq!(b.peek_no_io(0xFE00 + i), 0xF0, "idx {i:#x} skipped");
    }
    assert_eq!(b.peek_no_io(0xFE15), 0x65, "normal copies resume at idx 21");
}

/// A VRAM DMA steal during the OAM DMA setup delay.
#[test]
fn vram_dma_steal_counts_oam_dma_startup_delay() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x50, 0xA0);
    for i in 0..0xA0 {
        b.write(0xFE00 + i, 0xF0);
    }
    setup_gdma_regs(&mut b, 0x1000, 0x0000);
    b.write(0xFF46, 0xC0); // cycle W: delay = 1 at commit
    b.write(0xFF55, 0x00); // W+1 ticks delay to 0, then flags the GDMA
    b.run_dma();
    for _ in 0..170 {
        b.tick();
        b.run_dma();
    }
    assert_eq!(b.peek_no_io(0xFE00), 0xF0, "byte 0's copy was stolen");
    assert_eq!(b.peek_no_io(0xFE01), 0x01 ^ 0x5A, "capture during promote");
    assert_eq!(b.peek_no_io(0xFE03), 0x03 ^ 0x5A);
    assert_eq!(b.peek_no_io(0xFE02), 0xF0, "idx 2 skipped (capture at 3)");
    assert_eq!(b.peek_no_io(0xFE07), 0x07 ^ 0x5A);
    assert_eq!(b.peek_no_io(0xFE08), 0x58, "normal copies resume at idx 8");
    assert_eq!(b.peek_no_io(0xFE09), 0x59, "capture at 9 re-copied");
}

/// A flagged block waits for the next opcode fetch — a data or operand read
/// in between does not let it in (mealybug `dma/hdma_timing-C`: an
/// `ldh a,(FF55)` whose operand cycle takes the HBlank request still reads
/// the block pending).
#[test]
fn a_block_waits_for_the_opcode_fetch() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x00); // one GDMA block, flagged
    assert_ne!(b.read(0x8000), 0x40, "data read");
    let _ = b.fetch(0x0000);
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40, "after the fetch");
}

// ---- The specification's behaviours (docs/rederivation/vram-dma.md
// §Specification), one test each. `p` is the line clock of
// docs/hardware-state/line-start-timeline.md: an M-cycle's read sample sits two
// dots past the PPU's dot counter after the M-cycle's ticks in single speed,
// one in double speed.

/// A CGB-mode interconnect with SCX = `scx` and the LCD switched on, in double
/// speed if `ds`: the aligned grid of either speed.
pub(super) fn lcd_on_grid(ds: bool, scx: u8) -> Interconnect {
    let mut b = ic_cgb_mode();
    if ds {
        b.write(0xFF4D, 0x01);
        assert!(b.stop(0x0000, true));
    }
    b.write(0xFF43, scx);
    b.write(0xFF40, 0x91);
    b
}

/// The read sample `p` of the M-cycle just ticked.
fn sample_p(b: &Interconnect) -> u16 {
    b.ppu.scan_pos().1 + if b.double_speed { 1 } else { 2 }
}

/// Tick M-cycles (NOP fetches, serviced) until the next M-cycle samples at
/// `p` of `line`.
fn run_to_sample(b: &mut Interconnect, line: u8, p: u16) {
    let back = if b.double_speed { 3 } else { 6 };
    let mut guard = 0;
    while b.ppu.scan_pos() != (line, p - back) {
        b.tick();
        b.run_dma();
        guard += 1;
        assert!(guard < 200_000, "line {line} sample {p} never reached");
    }
}

/// The first sample on the grid at or past `p`.
fn grid_at_or_past(ds: bool, p: u16) -> u16 {
    let (step, phase) = if ds { (2, 1) } else { (4, 2) };
    (p..).find(|q| q % step == phase).unwrap()
}

/// FF52 and FF54 drop their low nibble, and the destination's bits 15-13 do not
/// reach VRAM (Pan Docs "LCD VRAM DMA Transfers"; SameSuite `dma/gdma_addr_mask`
/// writes `$68 / $0F` and lands its tile at `8800`).
#[test]
fn address_registers_drop_the_low_nibble_and_vram_takes_13_bits() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    b.write(0xFF51, 0xC0);
    b.write(0xFF52, 0x0F); // C000, not C00F
    b.write(0xFF53, 0x68); // 6800 & 1FFF = 0800
    b.write(0xFF54, 0x0F);
    b.write(0xFF55, 0x00);
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8800), 0x40);
    assert_eq!(b.peek_no_io(0x880F), 0x4F);
}

/// The source counter runs on from `FFFF` to `0000` (`dma_src_wrap`: the second
/// block is read from the ROM at `0000`); the `FFF0` block reads `$FF`.
#[test]
fn source_counter_wraps_and_the_transfer_goes_on() {
    let mut b = ic_cgb_mode();
    setup_gdma_regs(&mut b, 0xFFF0, 0x0000);
    b.write(0xFF55, 0x01); // two blocks
    b.tick();
    b.run_dma();
    assert_eq!(
        b.peek_no_io(0x8000),
        0xFF,
        "FFF0-FFFF are not on the source bus"
    );
    assert_eq!(b.peek_no_io(0x8010), b.cart.read_rom(0x0000));
    assert_eq!(b.peek_no_io(0x801F), b.cart.read_rom(0x000F));
}

/// The destination counts 16 bits: `DFF0` goes on into `E000`, whose low 13
/// bits are VRAM `8000` (`dma_dst_wrap_1`, want 1); only the carry out of bit
/// 15 stops (`dma_dst_wrap_2`, `gdma_terminates_at_dest_0x10000_crossing`).
#[test]
fn destination_dff0_goes_on_into_the_next_block() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0xDFF0);
    b.write(0xFF55, 0x01);
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x9FF0), 0x40);
    assert_eq!(b.peek_no_io(0x8000), 0x50, "the second block lands at 8000");
}

/// HRAM and the I/O page are not on the copy's source bus: `$FF`
/// (`dma_hiram_read_result`, want `(8007) = $FF`).
#[test]
fn hram_source_copies_ff() {
    let mut b = ic_cgb_mode();
    for i in 0..16 {
        b.write(0xFF80 + i, 0x12);
    }
    setup_gdma_regs(&mut b, 0xFF80, 0x0000);
    b.write(0xFF55, 0x00);
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8007), 0xFF);
}

/// The WRAM bank is the one selected when the block reads, not at the FF55
/// write (`hdma_late_wrambank_{1,2}`).
#[test]
fn source_bank_is_read_when_the_block_runs() {
    let mut b = ic_cgb_mode();
    b.write(0xFF70, 1);
    fill_wram(&mut b, 0xD000, 0x10, 0x10);
    b.write(0xFF70, 2);
    fill_wram(&mut b, 0xD000, 0x20, 0x10);
    b.write(0xFF70, 1);
    setup_gdma_regs(&mut b, 0xD000, 0x0000);
    b.write(0xFF55, 0x00);
    b.write(0xFF70, 2); // before the block takes the bus
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x20);
}

/// Block cost: 16 bytes at one per 2 dots at either speed (8 M-cycles single
/// speed, 16 double), then one trailing M-cycle per transfer
/// (`gdma_cycles_{short,long}{,_ds}_{1,2}`; Pan Docs' bus captures).
#[test]
fn general_transfer_costs_its_blocks_plus_one_mcycle() {
    for ds in [false, true] {
        for blocks in [1u64, 2, 128] {
            let mut b = ic_cgb_mode();
            if ds {
                b.write(0xFF4D, 0x01);
                assert!(b.stop(0x0000, true));
            }
            setup_gdma_regs(&mut b, 0xC000, 0x0000);
            b.write(0xFF55, (blocks - 1) as u8);
            b.tick();
            let before = b.cycles;
            b.run_dma();
            let mcycles = if ds { 16 * blocks + 1 } else { 8 * blocks + 1 };
            let dots = if ds { 2 } else { 4 };
            assert_eq!(
                b.cycles - before,
                mcycles * dots,
                "ds {ds}, {blocks} blocks"
            );
            assert_eq!(b.read(0xFF55), 0xFF);
        }
    }
}

/// While a general-purpose transfer runs FF55 reads the written length with bit
/// 7 clear; it reads `$FF` from the CPU's first M-cycle after the trailing one.
#[test]
fn ff55_reads_the_running_length_until_the_transfer_ends() {
    let mut b = ic_cgb_mode();
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x7F);
    assert_eq!(b.debug_read(0xFF55), 0x7F);
}

/// An HBlank block costs 9 M-cycles single speed and 17 double
/// (`hdma_cycles*_{1,2}`), and decrements the length; the last block sets
/// bit 7 (`$FF`, Pan Docs; mealybug `hdma_timing-C` sub-tests 6-8).
#[test]
fn hblank_block_costs_nine_or_seventeen_mcycles() {
    for ds in [false, true] {
        let mut b = ic_cgb_mode();
        if ds {
            b.write(0xFF4D, 0x01);
            assert!(b.stop(0x0000, true));
        }
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF55, 0x81); // LCD off: requested at once
        b.tick();
        let before = b.cycles;
        b.run_dma();
        let (m, dots) = if ds { (17, 2) } else { (9, 4) };
        assert_eq!(b.cycles - before, m * dots, "ds {ds}");
        assert_eq!(b.read(0xFF55), 0x00, "one block left");
    }
}

/// `T`: the HBlank level rises one dot after the line's mode-0 interrupt
/// rise, single speed `p (256, 257] + SCX&7`, double `(255, 256] + SCX&7`. The
/// first fetch whose sample sees it is followed by the block (mealybug
/// `hdma_timing-C` 6 / 14, 30 / 38; `hdma_start_scx*`).
#[test]
fn hblank_level_rises_one_dot_after_the_mode0_interrupt() {
    for ds in [false, true] {
        for scx in 0..8u8 {
            let mut b = lcd_on_grid(ds, scx);
            fill_wram(&mut b, 0xC000, 0x40, 0x10);
            setup_gdma_regs(&mut b, 0xC000, 0x0000);
            run_to_sample(&mut b, 1, grid_at_or_past(ds, 10));
            b.write(0xFF55, 0x80);
            let mut served = None;
            for _ in 0..200 {
                b.tick();
                let p = sample_p(&b);
                b.run_dma();
                if b.peek_no_io(0x8000) == 0x40 {
                    served = Some(p);
                    break;
                }
            }
            let t = if ds { 256 } else { 257 } + u16::from(scx);
            assert_eq!(served, Some(grid_at_or_past(ds, t)), "ds {ds} scx {scx}");
        }
    }
}

/// `E`: an arm sampled up to `p = 454` single speed (`455` double) is served
/// at the next fetch; one sampled after it waits for the next line's `T`
/// (`hdma_late_enable{,_ds}_{1,2}`).
#[test]
fn hblank_level_ends_at_the_last_sample_before_the_line_end() {
    for (ds, p, now) in [
        (false, 450, true),
        (false, 454, true),
        (true, 453, true),
        (true, 455, true),
    ] {
        let mut b = lcd_on_grid(ds, 0);
        fill_wram(&mut b, 0xC000, 0x40, 0x10);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        run_to_sample(&mut b, 1, p);
        b.write(0xFF55, 0x80);
        b.tick();
        b.run_dma();
        assert_eq!(b.peek_no_io(0x8000) == 0x40, now, "ds {ds} arm at {p}");
    }
    // One M-cycle later the arm samples on the next line, before its `T`.
    for ds in [false, true] {
        let mut b = lcd_on_grid(ds, 0);
        fill_wram(&mut b, 0xC000, 0x40, 0x10);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        run_to_sample(&mut b, 1, if ds { 455 } else { 454 });
        b.tick();
        b.write(0xFF55, 0x80);
        assert_eq!(b.ppu.scan_pos().0, 2);
        b.tick();
        b.run_dma();
        assert_ne!(b.peek_no_io(0x8000), 0x40, "ds {ds}: waits for line 2's T");
    }
}

/// No HBlank level on lines 144-153: an arm on line 153 is served at line 0's
/// `T` (`hdma_start_ly0_{1,2}`).
#[test]
fn no_hblank_level_in_vblank() {
    let mut b = lcd_on_grid(false, 0);
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    run_to_sample(&mut b, 144, 10);
    b.write(0xFF55, 0x80);
    loop {
        b.tick();
        let (line, _) = b.ppu.scan_pos();
        let p = sample_p(&b);
        b.run_dma();
        if b.peek_no_io(0x8000) == 0x40 {
            assert_eq!((line, p), (0, 258));
            break;
        }
        assert!(line >= 144 || line == 0, "served on line {line}");
    }
}

/// Each line's `T` requests one block of a running transfer
/// (`hdma_late_length_2`; mealybug sub-tests 21-24).
#[test]
fn a_running_transfer_takes_one_block_per_line() {
    let mut b = lcd_on_grid(false, 0);
    fill_wram(&mut b, 0xC000, 0x40, 0x30);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    run_to_sample(&mut b, 1, 10);
    b.write(0xFF55, 0x82);
    run_to_sample(&mut b, 2, 10);
    assert_eq!(b.read(0xFF55), 0x01);
    assert_eq!(b.peek_no_io(0x8010), 0x00);
    run_to_sample(&mut b, 3, 10);
    assert_eq!(b.read(0xFF55), 0x00);
    assert_eq!(b.peek_no_io(0x8010), 0x50);
}

/// A cancel (bit 7 clear while active) sets bit 7 and loads the written
/// length; a request latched before it is still served, none after it
/// (`hdma_late_disable_{1,2}`; SameSuite `dma/hdma_mode0`). The served block
/// counts the length down as any block does (oracle: `hdma_late_disable_2`
/// reads `$80` after its cancel and `$FF` after the block).
#[test]
fn cancel_keeps_a_latched_request() {
    let mut b = lcd_on_grid(false, 0);
    fill_wram(&mut b, 0xC000, 0x40, 0x30);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    run_to_sample(&mut b, 1, 10);
    b.write(0xFF55, 0x82);
    run_to_sample(&mut b, 1, 258);
    b.tick(); // samples at 258: sees `T`; no fetch, so no service yet
    b.write(0xFF55, 0x05);
    assert_eq!(b.read(0xFF55), 0x85);
    let _ = b.fetch(0x0000);
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40, "the latched block still lands");
    assert_eq!(b.read(0xFF55), 0x84, "and counts the length down");
    run_to_sample(&mut b, 3, 10);
    assert_eq!(b.peek_no_io(0x8010), 0x00, "nothing after the cancel");
}

/// Rewriting FF55 with bit 7 set while active loads the length and requests
/// nothing (`hdma_late_length_1`: `$81` rewritten to `$80` copies one block).
#[test]
fn bit7_rewrite_of_an_active_transfer_requests_nothing() {
    let mut b = ic_cgb_mode(); // LCD off: the level stays high
    fill_wram(&mut b, 0xC000, 0x40, 0x30);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF55, 0x83);
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0xFF55), 0x02);
    b.write(0xFF55, 0x87);
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0xFF55), 0x07, "no block on the rewrite");
    assert_eq!(b.peek_no_io(0x8010), 0x00);
    b.write(0xFF55, 0x00); // cancel
    assert_eq!(b.read(0xFF55), 0x80);
    b.write(0xFF55, 0x82); // re-arm: the level rises under the write
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0xFF55), 0x01);
    assert_eq!(b.peek_no_io(0x8010), 0x50);
}

/// The destination carry ends an HBlank transfer after the block that carried:
/// bit 7 set, length decremented (oracle only, probe `overflow`: `$82` after
/// four blocks armed to `FFF0`).
#[test]
fn hblank_destination_carry_stops_with_the_length_decremented() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x30);
    setup_gdma_regs(&mut b, 0xC000, 0xFFF0);
    b.write(0xFF55, 0x83);
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0xFF55), 0x82);
    assert_eq!(b.peek_no_io(0x9FF0), 0x40);
}

/// A general-purpose transfer that carries stops after that block: the stall
/// ends there and FF55 reads `$FF` (oracle only, probe `overflow`: 4 blocks to
/// `FFE0` stall 17 M-cycles).
#[test]
fn general_destination_carry_stops_the_stall() {
    let mut b = ic_cgb_mode();
    setup_gdma_regs(&mut b, 0xC000, 0xFFE0);
    b.write(0xFF55, 0x03);
    b.tick();
    let before = b.cycles;
    b.run_dma();
    assert_eq!(b.cycles - before, 17 * 4);
    assert_eq!(b.read(0xFF55), 0xFF);
}

/// A request waits out an interrupt dispatch: it is served at the handler's
/// first opcode fetch (`irq_precedence/late_hdma_vs_{ei,ie,tima}`).
#[test]
fn no_block_inside_a_dispatch() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.set_dispatching(true);
    b.write(0xFF55, 0x00);
    b.tick();
    b.run_dma();
    assert_ne!(b.peek_no_io(0x8000), 0x40);
    b.set_dispatching(false);
    let _ = b.fetch(0x0040);
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40);
}

/// The LCD going off under an active transfer outside the HBlank level is
/// served at once, once (`hdma_disable_display_{1,2}`).
#[test]
fn lcd_off_outside_the_level_requests_one_block() {
    let mut b = lcd_on_grid(false, 0);
    fill_wram(&mut b, 0xC000, 0x40, 0x30);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    run_to_sample(&mut b, 1, 10);
    b.write(0xFF55, 0x82);
    b.write(0xFF40, 0x11);
    let _ = b.fetch(0x0000);
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.read(0xFF55), 0x01);
    ticks(&mut b, 200);
    assert_eq!(b.peek_no_io(0x8010), 0x00, "nothing more with the LCD off");
}

/// Oracle only (probe `hblank_lcdoff`): the LCD going off inside the HBlank
/// whose block was already taken requests one more block.
#[test]
fn lcd_off_after_the_lines_block_requests_one_more() {
    let mut b = lcd_on_grid(false, 0);
    fill_wram(&mut b, 0xC000, 0x40, 0x30);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    run_to_sample(&mut b, 1, 270);
    b.write(0xFF55, 0x83);
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0xFF55), 0x02, "the arm inside the level is served");
    b.write(0xFF40, 0x11);
    b.tick();
    b.run_dma();
    assert_eq!(b.read(0xFF55), 0x01);
    ticks(&mut b, 50);
    assert_eq!(b.read(0xFF55), 0x01, "then none");
}

/// Oracle only (probes q2, q3 in docs/rederivation/vram-dma.md §7's terms):
/// the LCD-off write disarms the transfer while FF55 keeps reading it running,
/// so the next FF55 write is taken as one with no transfer active: `$00`
/// starts a general-purpose transfer, a bit-7 write arms afresh (a block at
/// once, the level being high with the LCD off).
#[test]
fn lcd_off_disarms_while_ff55_reads_running() {
    for (write, ff55_after) in [(0x00u8, 0xFF), (0x85, 0x04)] {
        let mut b = lcd_on_grid(false, 0);
        fill_wram(&mut b, 0xC000, 0x40, 0x30);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        run_to_sample(&mut b, 144, 10);
        b.write(0xFF55, 0x87);
        b.write(0xFF40, 0x11);
        let _ = b.fetch(0x0000);
        b.run_dma();
        assert_eq!(b.read(0xFF55), 0x06, "one block at the LCD-off write");
        b.write(0xFF55, write);
        let _ = b.fetch(0x0000);
        b.run_dma();
        assert_eq!(b.read(0xFF55), ff55_after, "after writing {write:02X}");
        assert_eq!(b.peek_no_io(0x8010), 0x50, "after writing {write:02X}");
    }
}

/// Oracle only (probes `ov_on` / `ov_off`): a general-purpose transfer that
/// carries leaves its counted-down length with bit 7 set when the LCD is on,
/// `$FF` when it is off (4 blocks to `FFE0`: two run).
#[test]
fn general_carry_leaves_the_counted_down_length_with_the_lcd_on() {
    for (lcd_on, want) in [(true, 0x81), (false, 0xFF)] {
        let mut b = if lcd_on {
            lcd_on_grid(false, 0)
        } else {
            ic_cgb_mode()
        };
        setup_gdma_regs(&mut b, 0xC000, 0xFFE0);
        b.write(0xFF55, 0x03);
        b.tick();
        b.run_dma();
        assert_eq!(b.read(0xFF55), want, "LCD on: {lcd_on}");
    }
}

/// FF55 as the debugger sees it inside the stall: the transfer's running
/// length, with bit 7 set from the first stolen M-cycle when the destination
/// will carry before the transfer ends (oracle only: the VRAM DMA fuzz
/// programs; the CPU cannot read FF55 there).
#[test]
fn ff55_during_the_stall_shows_a_coming_carry() {
    for (dst, during) in [(0x0000u16, 0x03u8), (0xFFE0, 0x83)] {
        let mut b = ic_cgb_mode();
        setup_gdma_regs(&mut b, 0xC000, dst);
        b.write(0xFF55, 0x03);
        b.tick();
        b.set_mcycle_trace(Some(vec![0xFF55]));
        b.run_dma();
        let trace = b.take_mcycle_trace();
        // Each record: the FF55 read, then four access bytes.
        assert!(trace.chunks(5).all(|r| r[0] == during), "dst {dst:04X}");
    }
}
