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
/// CGB-C extra OAM RAM behind FEA0-FEFF.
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
/// stolen M-cycle.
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
