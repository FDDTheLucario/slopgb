// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! `interconnect_tests` — hdma tests (split for file size).

use super::*;

/// A GDMA write only *requests* the transfer; the copy steals the bus
/// at the head of the CPU's next machine cycle — 8 M-cycles per block
/// (2 bytes per M-cycle at normal speed) plus one teardown M-cycle
/// (gambatte memory.cpp dma(): `cc += 2 + 2 * doubleSpeed` per byte,
/// `cc += 4` at the end; see `service_vram_dma` for the seam).
#[test]
fn gdma_steals_the_next_machine_cycle_plus_teardown() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x40);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    let before = b.cycles();
    b.write(0xFF55, 0x03); // 4 blocks = 64 bytes, requested
    assert_eq!(b.cycles() - before, 4, "the write cycle only flags");
    assert_eq!(b.peek_no_io(0x8000), 0x00, "nothing copied yet");
    let before = b.cycles();
    b.tick(); // the steal precedes this op's own cycle
    b.run_dma();
    assert_eq!(b.cycles() - before, (4 * 8 + 1 + 1) * 4, "stall + teardown");
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.peek_no_io(0x803F), 0x7F);
    assert_eq!(b.read(0xFF55), 0xFF, "completed");
    // HDMA1-4 are write-only.
    assert_eq!(b.read(0xFF51), 0xFF);
    assert_eq!(b.read(0xFF54), 0xFF);
}

/// The opcode fetch samples before a flagged block takes the bus: SameBoy's
/// `GB_cpu_run` reads the opcode, then calls `GB_hdma_run`. `dma/hdma_pc_7ffe`
/// and `late_gdma_pc_7ffe_1` arm a transfer with the `ldh (FF55),a` at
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

/// FF51-FF54 write straight into the *live* DMA address counters
/// (gambatte memory.cpp cases 0x51-0x54: `dmaSource_ = data << 8 |
/// (dmaSource_ & 0xFF)` etc.; SameBoy's GB_IO_HDMA1-4 handlers agree):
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
/// itself (SameBoy GB_hdma_run only drives the bus for ROM/SRAM/WRAM
/// sources; everything else yields the idle data-bus value).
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
/// wrap back into VRAM (gambatte memory.cpp dma(): `if (dmaDest +
/// length >= 0x10000) { length = 0x10000 - dmaDest; ioamhram_[0x155]
/// |= 0x80; }`, hardware-captured by gambatte dma/dma_dst_wrap_2;
/// FF53 keeps the full high byte, masked only at the VRAM write).
/// This replaces the earlier SameBoy-derived wrap-to-0x8000 model,
/// which that capture contradicts.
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
    // length (gambatte dma(): `if (!(lcdc & en) && gdmaReqFlagged)
    // dmaLength = 0`), reading back $FF.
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
    // Run into the glitched line's hblank; the block transfer steals
    // 8 M-cycles + 1 teardown at the next boundary.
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
/// FF55 write replaces the live count before the cancel takes effect
/// (gambatte memory.cpp case 0x55: `ioamhram_[0x155] = data & 0x7F`
/// precedes the `|= 0x80`; SameBoy sets hdma_steps_left first, too).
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
/// and leaves the transfer armed (gambatte video.cpp enableHdma's
/// LCD-off branch flags a request at once; SameBoy GB_IO_HDMA5:
/// `(STAT & 3) == 0 && display_state != 7 → hdma_on = true`).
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
/// in that same hblank; within 3 dots of the line end it waits for
/// the next one (gambatte video.cpp enableHdma →
/// `isHdmaPeriod(...)`: `ly < 144 && cc + 3 + 3 * ds <
/// lyCounter.time() && cc >= m0TimeOfCurrentLy`).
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

/// The arm's window closes one dot before the line wrap: SameBoy
/// (memory.c `GB_IO_HDMA5`) fires the first block at once while STAT reads
/// mode 0 and the PPU is not in the line-start dot that precedes mode 2
/// (`display_state != 7`), which is our dot 455. In double speed an arm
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

/// The block/CPU-access race has M-cycle granularity: a block flagged
/// in an earlier M-cycle steals the bus at the head of the next bus
/// operation (the racing access loses), while an access whose own
/// tick contains the trigger still commits first (the gambatte
/// hdma_late_destl/_wrambank/_length `_1`/`_2` adjacent-cycle pairs:
/// shifting the same code by one cycle flips the winner).
#[test]
fn hblank_block_race_has_machine_cycle_granularity() {
    // Calibrate: machine cycles from arming to the trigger dot.
    let lead_ticks = {
        let mut b = ic_cgb_mode();
        fill_wram(&mut b, 0xC000, 0x40, 0x10);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF40, 0x91);
        b.write(0xFF55, 0x80);
        let mut n = 0u32;
        while !b.ppu.hdma_trigger_level() {
            b.tick();
            n += 1;
        }
        n
    };
    // Trigger during tick N, dest write afterwards: the steal heads
    // the write — the block uses the old destination.
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x80);
    ticks(&mut b, lead_ticks);
    b.write(0xFF53, 0x90);
    assert_eq!(b.peek_no_io(0x8000), 0x40, "block first: old dest");
    assert_eq!(b.peek_no_io(0x9000), 0x00);
    // Trigger inside the write's own tick: the write commits first
    // and the block uses the new destination.
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x80);
    ticks(&mut b, lead_ticks - 1);
    b.write(0xFF53, 0x90); // this op's tick contains the trigger
    b.tick(); // the steal happens here
    b.run_dma();
    assert_eq!(b.peek_no_io(0x9000), 0x40, "write first: new dest");
    assert_eq!(b.peek_no_io(0x8000), 0x00);
}

/// HBlank DMA never proceeds while the core clock is gated: a block
/// flagged before HALT is deferred and re-flagged at wake (gambatte
/// Memory::halt → haltHdmaState_ = hdma_requested; video.h flagHdmaReq is
/// suppressed while halted), where it is an ordinary block, teardown
/// included — SameBoy runs the same `GB_hdma_run` after the wake.
#[test]
fn hblank_block_defers_while_core_clock_gated() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x80);
    // Stop on the tick that flags the block (the trigger leads the
    // hblank by one dot) so the clock gate lands before any bus op
    // can service the request.
    while !b.ppu.hdma_trigger_level() {
        b.tick();
    }
    b.set_cpu_halted(true);
    ticks(&mut b, 300); // crosses further hblanks: nothing copies
    assert_eq!(b.peek_no_io(0x8000), 0x00);
    assert_eq!(b.read_no_tick(0xFF55), 0x00, "still armed");
    b.set_cpu_halted(false); // wake re-flags the deferred block
    let before = b.cycles();
    b.tick(); // the steal heads this op
    b.run_dma();
    assert_eq!(b.cycles() - before, (8 + 1 + 1) * 4, "stall + teardown");
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.read_no_tick(0xFF55), 0xFF);
}

/// An hblank that begins while a block is still copying fires nothing:
/// SameBoy's `GB_hdma_run` ends each block with `hdma_on = false`, eating
/// the `hdma_on` the display raised under it. A halt-deferred block that
/// the wake starts just before the next line's mode-0 entry therefore
/// retires one block, not two (`dma/hdma_transition_halt_late_unhalt_scx1_1`,
/// want `00`).
#[test]
fn hblank_trigger_under_a_running_block_is_swallowed() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x81); // two blocks
    while !b.ppu.hdma_trigger_level() {
        b.tick();
    }
    b.set_cpu_halted(true); // the flagged block is deferred
    let line = b.ppu.scan_pos().0;
    // Wake 20 dots ahead of the next line's trigger: the 36-dot block
    // straddles it.
    while b.ppu.scan_pos().0 != line + 1 || b.ppu.scan_pos().1 < 236 {
        b.tick();
    }
    b.set_cpu_halted(false);
    b.run_dma();
    assert!(
        b.ppu.hblank_active(),
        "the next hblank began under the block"
    );
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    ticks(&mut b, 20);
    assert_eq!(b.read_no_tick(0xFF55), 0x00, "one block left");
    assert_eq!(b.peek_no_io(0x8010), 0x00, "no second block this hblank");
}

/// A halt that begins *outside* the hblank window fires a block on a
/// wake landing inside one; a halt that begins inside it does not
/// retrigger the same hblank (gambatte haltHdmaState_ low vs high).
#[test]
fn halt_wake_inside_hblank_window_fires_block_once() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x10);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF55, 0x80);
    // Halt right after arming, before the first hblank (state Low).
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
    // began inside the window (state High) — no retrigger.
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
/// concerned (the same reason arming while already off copies immediately —
/// `hdma5_write`), so the pending block lands, but nothing further copies even
/// after the display returns, and FF55 keeps reading "active".
///
/// The block is hardware-pinned by `gambatte/dma/hdma_disable_display_1`
/// [Cgb], which arms `$80`, disables the LCD and reads the destination back
/// wanting the copied value; its `_2` sibling, one M-cycle later, wants the
/// pre-copy value and still passes. This test previously asserted no block at
/// all, read off gambatte's lcdcChange source rather than the ROM.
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

/// The pending-block × speed-switch matrix (gambatte Memory::stop):
/// entering double speed the request survives into the pause and the
/// gated service aborts the transfer with the count latched; leaving
/// double speed it is deferred and completes normally after the pause
/// (hdma_transition_speedchange_hdmalen*_hdma5 = $80|len vs
/// hdma_late_m3speedchange_hdma5_*_ds_1 = still active).
#[test]
fn speed_switch_aborts_pending_hblank_block_entering_double_speed() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF4D, 0x01); // arm first: any later bus op would
    b.write(0xFF55, 0x81); // service the request (2 blocks)
    while !b.ppu.hdma_trigger_level() {
        b.tick();
    }
    // The request flagged during the last tick is still pending when
    // STOP executes (gambatte: prefetched = hdmaReqFlagged).
    assert!(b.stop(0x0000, false));
    assert_eq!(b.peek_no_io(0x8000), 0x40, "the block still copied");
    assert_eq!(b.peek_no_io(0x800F), 0x4F);
    assert_eq!(b.read(0xFF55), 0x81, "aborted: bit 7 + armed count");
    ticks(&mut b, 300);
    assert_eq!(b.peek_no_io(0x8010), 0x00, "no further blocks");
}

/// A block the STOP opcode's own M-cycle flags is still pending at the STOP:
/// SameBoy's `stop()` flushes that cycle before `enter_stop_mode` sets
/// `stopped`, so the display's `hdma_on` survives; one flagged a cycle later
/// is suppressed. Entering double speed the pending block fires inside the
/// pause, where the gated service copies it and aborts the transfer
/// (`dma/hdma_late_m3speedchange_read_hdmadst00_scx2_2` reads the copied
/// `$9F`, `_hdma5_scx2_2` reads `$80`; their `_1` siblings flag one cycle
/// later and read neither).
#[test]
fn speed_switch_takes_the_block_its_own_cycle_flags() {
    let setup = || {
        let mut b = ic_cgb_mode();
        fill_wram(&mut b, 0xC000, 0x40, 0x20);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF40, 0x91);
        b.write(0xFF4D, 0x01);
        b.write(0xFF55, 0x81); // two blocks
        b
    };
    let lead = {
        let mut b = setup();
        let mut n = 0u32;
        while !b.ppu.hdma_trigger_level() {
            b.tick();
            n += 1;
        }
        n
    };
    // `lead - 1` idle cycles: the skipped-byte read (the STOP's own cycle in
    // SameBoy's frame) raises the trigger. `lead - 2`: the cycle after it.
    for (idle, taken) in [(lead - 1, true), (lead - 2, false)] {
        let mut b = setup();
        for _ in 0..idle {
            b.tick();
        }
        assert!(b.stop(0x0000, false));
        assert_eq!(b.peek_no_io(0x8000) == 0x40, taken, "{idle} idle cycles");
        let ff55 = b.read_no_tick(0xFF55);
        assert_eq!(ff55 == 0x81, taken, "{idle}: aborted with bit 7 + count");
    }
}

#[test]
fn speed_switch_defers_pending_hblank_block_leaving_double_speed() {
    let mut b = ic_cgb_mode();
    b.write(0xFF4D, 0x01);
    assert!(b.stop(0x0000, true)); // enter double speed instantly
    fill_wram(&mut b, 0xC000, 0x40, 0x20);
    setup_gdma_regs(&mut b, 0xC000, 0x0000);
    b.write(0xFF40, 0x91);
    b.write(0xFF4D, 0x01); // arm first (see the abort test above)
    b.write(0xFF55, 0x81);
    while !b.ppu.hdma_trigger_level() {
        b.tick();
    }
    assert!(b.stop(0x0000, false)); // back to normal speed, with pause
    assert_eq!(b.read_no_tick(0xFF55), 0x01, "still active");
    assert_eq!(
        b.peek_no_io(0x8000),
        0x00,
        "block deferred across the pause"
    );
    b.tick();
    b.run_dma();
    assert_eq!(b.peek_no_io(0x8000), 0x40);
    assert_eq!(b.read_no_tick(0xFF55), 0x00);
}

/// While a VRAM DMA owns the bus, a concurrently running OAM DMA keeps
/// advancing one position per M-cycle but performs no source reads of
/// its own: each advance latches the VRAM DMA's bus traffic instead,
/// writing the stolen byte to OAM[hdma_src & 0xFF] — the *address* the
/// VRAM DMA drove, not the OAM DMA's own position (gambatte-core
/// memory.cpp `dma()`: `ioamhram_[src & 0xFF] = data` once per 4 cc,
/// gated `cc - 3 > lOamDmaUpdate`, which at normal speed lands the
/// advance on the *second* byte of each 2-byte stolen M-cycle —
/// hardware-pinned by dma/hdma_transition_oamdma_1's 50 9E 52 9C and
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
    // steal: 8 M-cycles (idx 5..12 advance) + teardown (idx 13)
    b.run_dma();
    for _ in 0..160 {
        b.tick(); // let the transfer finish
        b.run_dma();
    }
    let rom = |i: u8| i ^ 0x5A;
    // Positions copied normally before the steal, even slots: kept.
    assert_eq!(b.peek_no_io(0xFE00), 0x50);
    assert_eq!(b.peek_no_io(0xFE02), 0x52);
    assert_eq!(b.peek_no_io(0xFE04), 0x54);
    // Captures land at OAM[src & 0xFF] of the second stolen byte of
    // each M-cycle — the odd HDMA source offsets — overwriting the
    // earlier normal copies of idx 1/3.
    assert_eq!(b.peek_no_io(0xFE01), rom(0x01), "capture over earlier copy");
    assert_eq!(b.peek_no_io(0xFE03), rom(0x03), "capture over earlier copy");
    // Positions 5..12 advanced during the steal without copying their
    // own source: odd ones hold captures, even ones keep the prefill.
    assert_eq!(b.peek_no_io(0xFE05), rom(0x05));
    assert_eq!(b.peek_no_io(0xFE07), rom(0x07));
    assert_eq!(b.peek_no_io(0xFE09), rom(0x09));
    assert_eq!(b.peek_no_io(0xFE0B), rom(0x0B));
    for i in [0x06u16, 0x08, 0x0A, 0x0C] {
        assert_eq!(b.peek_no_io(0xFE00 + i), 0xF0, "idx {i:#x} skipped");
    }
    // Captures at offsets 0x0D/0x0F are overwritten again by the
    // normal copies resuming at idx 13 (teardown cycle onward).
    assert_eq!(b.peek_no_io(0xFE0D), 0x5D);
    assert_eq!(b.peek_no_io(0xFE0F), 0x5F);
    assert_eq!(b.peek_no_io(0xFE10), 0x60);
    assert_eq!(b.peek_no_io(0xFE9F), 0xEF);
}

/// A captured bus byte whose address low byte is ≥ 0xA0 lands in the
/// CGB-C extra OAM RAM behind FEA0-FEFF, decoded with the same bits
/// 3-4 alias (gambatte memory.cpp dma(): `ioamhram_[p & 0xE7] = data`
/// for `p >= oam_size`, skipped on AGB).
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
    // Captures land at odd offsets 0xA1..0xAF; the bits-3/4 alias
    // folds 0xA9/0xAB onto the 0xA1/0xA3 cells, so the later capture
    // wins each cell.
    assert_eq!(b.read(0xFEA1), 0xA9 ^ 0x5A);
    assert_eq!(b.read(0xFEA3), 0xAB ^ 0x5A);
    assert_eq!(b.read(0xFEA9), 0xA9 ^ 0x5A, "bits 3-4 alias");
}

/// In double speed the VRAM DMA copies one byte per stolen M-cycle, so
/// *every* stolen byte advances the OAM DMA and is captured (gambatte
/// dma(): `cc += 2 + 2 * doubleSpeed` per byte vs the 4-cc advance
/// period).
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
    // steal: 16 M-cycles, one advance + capture per byte
    b.run_dma();
    for _ in 0..160 {
        b.tick();
        b.run_dma();
    }
    // All 16 block offsets captured — including 0..=4, whose earlier
    // normal copies are overwritten; positions 5..=20 advanced during
    // the steal, so none of the captures is re-copied afterwards.
    for i in 0..16u16 {
        assert_eq!(b.peek_no_io(0xFE00 + i), (i as u8) ^ 0x5A, "offset {i:#x}");
    }
    // Positions 16..=20 advanced during the steal too: no capture
    // (the block only drove offsets 0..=15), no copy — prefill stays.
    for i in 16..21u16 {
        assert_eq!(b.peek_no_io(0xFE00 + i), 0xF0, "idx {i:#x} skipped");
    }
    assert_eq!(b.peek_no_io(0xFE15), 0x65, "normal copies resume at idx 21");
}

/// A block serviced while the core clock is gated (the speed-switch
/// pause) advances nothing: the OAM DMA controller is frozen with the
/// CPU (gambatte dma(): the advance is gated on `!halted()`).
#[test]
fn vram_dma_steal_does_not_advance_a_halt_frozen_oam_dma() {
    let mut b = ic_cgb_mode();
    fill_wram(&mut b, 0xC000, 0x50, 0xA0);
    for i in 0..0xA0 {
        b.write(0xFE00 + i, 0xF0);
    }
    setup_gdma_regs(&mut b, 0x1000, 0x0000);
    b.write(0xFF46, 0xC0);
    ticks(&mut b, 5); // idx 0..3 copied
    b.set_cpu_halted(true);
    b.vram_dma_req = Some(VramDmaReq::Gdma);
    b.run_vram_dma();
    assert_eq!(b.peek_no_io(0xFE01), 0x51, "no capture while frozen");
    assert_eq!(b.peek_no_io(0xFE05), 0xF0, "no position consumed");
    assert_eq!(b.dma_run.unwrap().idx, 4, "frozen position kept");
    b.set_cpu_halted(false);
    ticks(&mut b, 170);
    assert_eq!(b.peek_no_io(0xFE05), 0x55, "transfer resumed normally");
    assert_eq!(b.peek_no_io(0xFE9F), 0xEF);
}

/// The OAM DMA setup delay keeps counting during a steal: the start
/// promotion happens on a stolen advance, which captures instead of
/// copying byte 0 (gambatte dma(): `if (oamDmaPos_ == oamDmaStartPos_)
/// startOamDma(...)` inside the steal loop).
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
    // The steal lands on the boundary below; the start promotes inside it.
    b.run_dma();
    for _ in 0..170 {
        b.tick();
        b.run_dma();
    }
    // Steal advance 1 (2nd stolen byte, offset 1): promote, idx 0
    // consumed by the capture at OAM[1]. Advances 2..8: idx 1..7
    // consumed, captures at offsets 3/5/7/9/B/D/F. Normal copies
    // resume at idx 8 (teardown cycle), overwriting captures 9/B/D/F.
    assert_eq!(b.peek_no_io(0xFE00), 0xF0, "byte 0's copy was stolen");
    assert_eq!(b.peek_no_io(0xFE01), 0x01 ^ 0x5A, "capture during promote");
    assert_eq!(b.peek_no_io(0xFE03), 0x03 ^ 0x5A);
    assert_eq!(b.peek_no_io(0xFE02), 0xF0, "idx 2 skipped (capture at 3)");
    assert_eq!(b.peek_no_io(0xFE07), 0x07 ^ 0x5A);
    assert_eq!(b.peek_no_io(0xFE08), 0x58, "normal copies resume at idx 8");
    assert_eq!(b.peek_no_io(0xFE09), 0x59, "capture at 9 re-copied");
}

/// The halt-entry HBlank snapshot trails the line wrap by two dots, so a halt
/// in a line's first two dots still counts the hblank it just left and the
/// wake does not re-trigger the armed block ([`Ppu::hdma_period_halt`]).
/// gambatte `hdma_late_m0halt_1` halts at dot 0 and defers its second block a
/// whole line; `_2`, one M-cycle later at dot 4, takes it at the wake.
#[test]
fn halt_at_a_line_wrap_still_counts_the_hblank_it_left() {
    for (dot, want) in [(0u16, HaltHdmaState::High), (4, HaltHdmaState::Low)] {
        let mut b = ic_cgb_mode();
        b.write(0xFF40, 0x80); // LCD on
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF55, 0xFF); // arm the HBlank engine, 128 blocks
        assert_eq!(b.hdma_mode, HdmaMode::ArmedLcdOn);
        for _ in 0..600 {
            if b.ppu.line_dot() == (2, dot) {
                break;
            }
            b.tick();
            b.run_dma();
        }
        assert_eq!(b.ppu.line_dot(), (2, dot), "reached ly 2 dot {dot}");
        b.set_cpu_halted(true);
        assert_eq!(b.halt_hdma, want, "halt snapshot at ly 2 dot {dot}");
    }
}

/// The wake-side window carries the same two-dot wrap lag, and only on the
/// halt wake: waking in a line's first two dots still lands inside the hblank
/// it is leaving and fires the armed block (gambatte
/// `hdma_late_m0unhalt_2`), while a wake one M-cycle later at dot 4 does not
/// (`_1`). The speed-switch pause exit keeps the un-lagged window
/// (`hdma_late_m3speedchange_tima_scx1_ds_{1,2}`).
#[test]
fn only_the_halt_wake_carries_the_line_wrap_lag() {
    for (dot, halt_wake, want) in [(0u16, true, true), (4, true, false), (0, false, false)] {
        let mut b = ic_cgb_mode();
        b.write(0xFF40, 0x80); // LCD on
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF55, 0xFF); // arm the HBlank engine, 128 blocks
        for _ in 0..600 {
            if b.ppu.line_dot() == (2, dot) {
                break;
            }
            b.tick();
            b.run_dma();
        }
        assert_eq!(b.ppu.line_dot(), (2, dot), "reached ly 2 dot {dot}");
        b.halt_hdma = HaltHdmaState::Low;
        b.vram_dma_req = None;
        b.vram_dma_unhalt(halt_wake);
        assert_eq!(
            b.vram_dma_req.is_some(),
            want,
            "ly 2 dot {dot}, halt_wake {halt_wake}"
        );
    }
}

/// Derived clock: a switching STOP whose operand cycle meets an HBlank-DMA
/// request hands the operand back to run as an opcode; one cycle earlier or
/// later it is skipped as usual (gambatte
/// `dma/hdma_late_m3speedchange_inc_scx1_{1,2,3}`, A = 1, 2, 1). The legacy
/// clock always skips it.
#[test]
fn switching_stop_keeps_the_operand_an_hblank_request_meets() {
    use crate::debug::LineClock;
    let setup = |clock| {
        let mut b = ic_cgb_mode();
        b.ppu.set_line_clock(clock);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF40, 0x91);
        b.write(0xFF4D, 0x01);
        b.write(0xFF55, 0x81);
        b
    };
    let lead = {
        let mut b = setup(LineClock::Derived);
        let mut n = 0u32;
        while !b.ppu.hdma_trigger_level() {
            b.tick();
            n += 1;
        }
        n
    };
    // `lead - 1` idle cycles put the request in the operand's own cycle.
    for (clock, idle, kept) in [
        (LineClock::Derived, lead - 1, true),
        (LineClock::Derived, lead - 2, false),
        (LineClock::Derived, lead, false),
        (LineClock::Legacy, lead - 1, false),
    ] {
        let mut b = setup(clock);
        for _ in 0..idle {
            b.tick();
        }
        b.run_dma();
        assert!(b.stop(0x1000, false));
        let want = kept.then_some(0x5A); // `test_rom` byte at $1000
        assert_eq!(b.stop_operand_kept(), want, "{clock:?}, {idle} idle");
        assert_eq!(b.stop_operand_kept(), None, "one-shot");
    }
}

/// Derived clock: a block whose request met HALT's prefetch waits for the
/// wake, and a wake that resumes on the held prefetch runs it with no
/// trailing M-cycle (gambatte `dma/hdma_late_m3halt_m2unhalt_ly_scx{1,2}_
/// {3,4}`: the doubled byte and the block together cost what the block
/// alone does; `hdma_late_ei_m3halt_m2unhalt_ly_scx1_{3,4}`: the same with
/// the fetch a dispatch aborts). A block the sleep itself deferred keeps
/// the cycle.
#[test]
fn held_prefetch_block_has_no_trailing_cycle() {
    for held in [true, false] {
        let mut b = ic_cgb_mode();
        fill_wram(&mut b, 0xC000, 0x40, 0x10);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF40, 0x91);
        b.write(0xFF55, 0x80);
        while !b.ppu.hdma_trigger_level() {
            b.tick();
        }
        b.set_cpu_halted(true);
        ticks(&mut b, 300);
        if held {
            assert!(b.halt_prefetch_held());
        }
        b.set_cpu_halted(false);
        let before = b.cycles();
        b.run_dma();
        assert_eq!(b.cycles() - before, (8 + u64::from(!held)) * 4);
        assert_eq!(b.peek_no_io(0x800F), 0x4F, "the block copied");
        assert!(!b.halt_prefetch_held(), "nothing held once awake");
    }
}

/// Derived clock: an HBlank that starts in the first M-cycle after a speed
/// switch's pause starts no block (gambatte
/// `dma/hdma_m0speedchange_late_m3wakeup_scx{1,2}_{1,2}`).
#[test]
fn first_cycle_after_a_switch_pause_takes_no_hblank_request() {
    use crate::debug::LineClock;
    for (clock, gate) in [(LineClock::Derived, 1), (LineClock::Legacy, 0)] {
        let mut b = ic_cgb_mode();
        b.ppu.set_line_clock(clock);
        b.write(0xFF4D, 0x01);
        assert!(b.stop(0x0000, false));
        assert_eq!(b.halt_exit_gate, gate, "{clock:?}");
        b.tick();
        assert_eq!(b.halt_exit_gate, 0, "{clock:?}: one cycle only");
    }
}

/// Derived clock: a flagged block waits for the next opcode fetch — a data
/// or operand read in between does not let it in (mealybug
/// `dma/hdma_timing-C`: an `ldh a,(FF55)` whose operand cycle takes the
/// HBlank request still reads the block pending). The legacy clock lets it
/// in ahead of the read.
#[test]
fn a_block_waits_for_the_opcode_fetch() {
    use crate::debug::LineClock;
    for (clock, yields) in [(LineClock::Derived, false), (LineClock::Legacy, true)] {
        let mut b = ic_cgb_mode();
        b.ppu.set_line_clock(clock);
        fill_wram(&mut b, 0xC000, 0x40, 0x10);
        setup_gdma_regs(&mut b, 0xC000, 0x0000);
        b.write(0xFF55, 0x00); // one GDMA block, flagged
        let v = b.read(0x8000);
        assert_eq!(v == 0x40, yields, "{clock:?}: data read");
        let _ = b.fetch(0x0000);
        b.run_dma();
        assert_eq!(b.peek_no_io(0x8000), 0x40, "{clock:?}: after the fetch");
    }
}
