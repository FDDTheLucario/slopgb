// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Undriven cartridge-bus reads: the last driven byte while the bus holds
//! it, $FF once the pull-ups have drained it (gbctr §3.1).

use super::*;

/// A 32 KiB cart of `kind` (0x147) with `code` at the entry point; RAM size
/// 8 KiB unless MBC2 (built-in RAM).
fn cart(kind: u8, code: &[u8]) -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x147] = kind;
    rom[0x149] = if kind == 0x06 { 0x00 } else { 0x02 };
    rom[0x100..0x100 + code.len()].copy_from_slice(code);
    rom
}

/// Run to the `ld b,b` breakpoint and return A.
fn run_to_ld_b_b(gb: &mut GameBoy) -> u8 {
    for _ in 0..10_000 {
        if gb.debug_breakpoint_hit() {
            return gb.cpu_regs().a;
        }
        gb.step();
    }
    panic!("no ld b,b");
}

const MBC1_RAM: u8 = 0x03;
const MBC2: u8 = 0x06;

/// Tokyo Disneyland: Fantasy Tour reads a pointer from disabled SRAM with
/// `ld a,(bc)` and gets $0A0A on hardware, the opcode left on the bus
/// (gbdev "Tricky-to-emulate games"; BizHawk #2482).
#[test]
fn disabled_sram_read_returns_the_opcode_just_fetched() {
    // ld bc,A698 ; ld a,(bc) ; ld d,a ; inc bc ; ld a,(bc) ; ld e,a ; ld b,b
    let code = [0x01, 0x98, 0xA6, 0x0A, 0x57, 0x03, 0x0A, 0x5F, 0x40];
    for model in [Model::Dmg, Model::Cgb] {
        let mut gb = GameBoy::new(model, cart(MBC1_RAM, &code)).unwrap();
        run_to_ld_b_b(&mut gb);
        let r = gb.cpu_regs();
        assert_eq!((r.d, r.e), (0x0A, 0x0A), "{model:?}");
    }
}

/// `ld a,($A000)` with RAM disabled reads the operand's high byte, the last
/// byte fetched (BizHawk #2482).
#[test]
fn disabled_sram_absolute_read_returns_the_address_high_byte() {
    // ld a,(A000) ; ld b,b
    let mut gb = GameBoy::new(Model::Dmg, cart(MBC1_RAM, &[0xFA, 0x00, 0xA0, 0x40])).unwrap();
    assert_eq!(run_to_ld_b_b(&mut gb), 0xA0);
}

/// Two M-cycles after the last drive the bus has drained to $FF: `jp (hl)`
/// into HRAM, whose fetches are on the SoC's internal bus.
#[test]
fn undriven_read_after_the_hold_reads_ff() {
    // ld bc,A000 ; ld hl,FF80 ; jp (hl)   /  FF80: ld a,(bc) ; ld b,b
    let code = [0x01, 0x00, 0xA0, 0x21, 0x80, 0xFF, 0xE9];
    for model in [Model::Dmg, Model::Cgb] {
        let mut gb = GameBoy::new(model, cart(MBC1_RAM, &code)).unwrap();
        gb.debug_write(0xFF80, 0x0A);
        gb.debug_write(0xFF81, 0x40);
        assert_eq!(run_to_ld_b_b(&mut gb), 0xFF, "{model:?}");
    }
}

/// The DMG WRAM chip shares the cartridge bus, so an opcode fetched from WRAM
/// drives it; CGB WRAM sits on the SoC's own bus and does not.
#[test]
fn wram_fetches_drive_the_cart_bus_on_dmg_only() {
    // ld bc,A000 ; ld hl,C000 ; jp (hl)   /  C000: ld a,(bc) ; ld b,b
    let code = [0x01, 0x00, 0xA0, 0x21, 0x00, 0xC0, 0xE9];
    for (model, want) in [(Model::Dmg, 0x0A), (Model::Cgb, 0xFF)] {
        let mut gb = GameBoy::new(model, cart(MBC1_RAM, &code)).unwrap();
        gb.debug_write(0xC000, 0x0A);
        gb.debug_write(0xC001, 0x40);
        assert_eq!(run_to_ld_b_b(&mut gb), want, "{model:?}");
    }
}

/// MBC2 RAM is 4 bits wide: the upper nibble is the undriven bus (gbctr
/// §15.3), the opcode or operand just fetched, or $F after the hold.
#[test]
fn mbc2_upper_nibble_reads_the_undriven_bus() {
    // ld a,0A ; ld (0000),a ; ld a,05 ; ld (A000),a ; ld bc,A000 ;
    // ld a,(bc) ; ld d,a ; ld a,(A000) ; ld e,a ; ld hl,FF80 ; jp (hl)
    // FF80: ld a,(bc) ; ld b,b
    let code = [
        0x3E, 0x0A, 0xEA, 0x00, 0x00, 0x3E, 0x05, 0xEA, 0x00, 0xA0, 0x01, 0x00, 0xA0, 0x0A, 0x57,
        0xFA, 0x00, 0xA0, 0x5F, 0x21, 0x80, 0xFF, 0xE9,
    ];
    let mut gb = GameBoy::new(Model::Dmg, cart(MBC2, &code)).unwrap();
    gb.debug_write(0xFF80, 0x0A);
    gb.debug_write(0xFF81, 0x40);
    let a = run_to_ld_b_b(&mut gb);
    let r = gb.cpu_regs();
    assert_eq!((r.d, r.e, a), (0x05, 0xA5, 0xF5));
}

/// The debugger's side-effect-free view reads what the CPU would: the byte
/// on the bus mid-instruction stream, $FF once the CPU has halted.
#[test]
fn debug_read_of_disabled_sram_follows_the_bus() {
    // di ; halt (IE = 0: never wakes)
    let mut gb = GameBoy::new(Model::Dmg, cart(MBC1_RAM, &[0xF3, 0x76])).unwrap();
    gb.step();
    let mid = gb.debug_read(0xA000);
    assert!(
        [0xF3, 0x76].contains(&mid),
        "an opcode just fetched: {mid:#04X}"
    );
    gb.run_frame();
    assert_eq!(gb.debug_read(0xA000), 0xFF);
}
