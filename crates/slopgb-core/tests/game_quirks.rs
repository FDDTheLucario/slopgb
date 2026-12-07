// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! The hardware behaviour six commercial games depend on, each reproduced by
//! a small hand-assembled kernel that copies the game's access pattern and
//! timing. The games themselves run in `tests/game_library.rs`; the code paths
//! and the evidence are in `docs/game-accuracy-targets.md`.

use slopgb_core::{GameBoy, Model, SCREEN_W};

/// A 32 KiB ROM-only cartridge: `jp $0150` at the entry point, `chunks` placed
/// at their addresses, and the CGB flag at $0143.
fn rom(cgb_flag: u8, chunks: &[(usize, &[u8])]) -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x103].copy_from_slice(&[0xC3, 0x50, 0x01]);
    rom[0x143] = cgb_flag;
    for &(addr, bytes) in chunks {
        rom[addr..addr + bytes.len()].copy_from_slice(bytes);
    }
    rom
}

/// Step until `LD B,B`; `None` if it is not reached within `max_steps`.
fn run_to_ld_b_b(gb: &mut GameBoy, max_steps: u32) -> Option<()> {
    for _ in 0..max_steps {
        if gb.debug_breakpoint_hit() {
            return Some(());
        }
        gb.step();
    }
    None
}

/// `ldh a,(reg) ; cp value ; jr nz,-6`: poll until the register reads `value`.
fn wait_reg(reg: u8, value: u8) -> [u8; 6] {
    [0xF0, reg, 0xFE, value, 0x20, 0xFA]
}

/// Mr. Do! (USA) waits for LY=LYC=$91 and turns the LCD off (00:2DF8 via
/// 00:14BA), then, with the LCD still off, calls the same wait again (00:2FAD
/// -> 00:2E02): it rewrites LYC=$91 and polls STAT bit 2 at 00:2E06. LY reads
/// 0 with the LCD off, so the loop only ends because the comparator stopped
/// with the flag set. mooneye `ppu/stat_lyc_onoff` (all models): the bit
/// keeps its value while the PPU is off and an LYC write does not reach it.
#[test]
fn mr_do_lyc_flag_holds_while_the_lcd_is_off() {
    let mut code = vec![0x3E, 0x91, 0xE0, 0x45]; // ld a,$91 ; ldh (LYC),a
    let poll = [0xF0, 0x41, 0xCB, 0x57, 0x28, 0xFA]; // ldh a,(STAT) ; bit 2,a ; jr z
    code.extend_from_slice(&poll);
    code.extend_from_slice(&[0xAF, 0xE0, 0x40]); // xor a ; ldh (LCDC),a
    code.extend_from_slice(&[0x3E, 0x91, 0xE0, 0x45]);
    code.extend_from_slice(&poll);
    code.push(0x40);
    for model in [Model::Dmg, Model::Mgb, Model::Sgb, Model::Cgb] {
        let mut gb = GameBoy::new(model, rom(0, &[(0x150, &code)])).unwrap();
        assert!(
            run_to_ld_b_b(&mut gb, 100_000).is_some(),
            "{model:?}: the second LY=LYC wait hangs with the LCD off"
        );
        assert_eq!(gb.cpu_regs().a, 0x84, "{model:?}: STAT, LCD off");
        assert_eq!(gb.debug_read(0xFF44), 0, "{model:?}: LY, LCD off");
    }
}

/// Road Rash (USA, Europe), GB release: its VBlank handler sets LYC=0
/// (00:0BF1), IE=$03 (00:0BF5) and STAT=$40 (00:0BF9) on LY 147, then `reti`.
/// The STAT handler chain at 00:09C9 / 00:0A46 / 00:0A77 counts on the first
/// STAT interrupt arriving in VBlank, from the write itself. A monochrome
/// FF41 write enables every source for an instant (Pan Docs, "Spurious STAT
/// interrupts"; gbmicrotest `stat_write_glitch_l1_*`), so the VBlank source
/// raises it; a CGB raises nothing and the first STAT interrupt waits for
/// LY=LYC=0, one stage late.
#[test]
fn road_rash_stat_write_in_vblank_interrupts_on_monochrome_only() {
    let mut code = wait_reg(0x44, 147).to_vec();
    code.extend_from_slice(&[
        0xAF, 0xE0, 0x45, // xor a ; ldh (LYC),a
        0xE0, 0x0F, // ldh (IF),a
        0x3E, 0x03, 0xE0, 0xFF, // IE = VBlank + STAT
        0x3E, 0x40, 0xE0, 0x41, // STAT = LYC source only
        0xFB, 0x00, 0x18, 0xFE, // ei ; nop ; jr @
    ]);
    // STAT handler: the line it ran on.
    let isr = [0xF0, 0x44, 0x40]; // ldh a,(LY) ; ld b,b
    for (model, line) in [
        (Model::Dmg, 147),
        (Model::Mgb, 147),
        (Model::Sgb, 147),
        (Model::Cgb, 0),
        (Model::Agb, 0),
    ] {
        let mut gb = GameBoy::new(model, rom(0, &[(0x48, &isr), (0x150, &code)])).unwrap();
        assert!(run_to_ld_b_b(&mut gb, 100_000).is_some(), "{model:?}");
        assert_eq!(
            gb.cpu_regs().a,
            line,
            "{model:?}: LY of the first STAT interrupt"
        );
    }
}

/// The Smurfs (USA, Europe) (Rev 1) (SGB Enhanced) waits for its VBlank flag
/// at 00:0E3A with `halt ; ldh a,($8C) ; and a ; jr z` (`76 F0 8C A7 28 FA`).
/// At boot it gets there through `rst $20` (00:0020 clears $FF8C) with IME=0
/// and VBlank pending, so `halt` falls through and the next opcode is read
/// twice (Pan Docs, "halt bug"; blargg `halt_bug`): `ldh a,($F0) ; adc h`
/// leaves A = H = $C0 and the loop exits. Read once, $FF8C stays 0 and the
/// game hangs.
#[test]
fn smurfs_halt_bug_reads_the_next_opcode_twice() {
    let code = [
        0xF3, // di
        0x3E, 0x01, 0xE0, 0xFF, 0xE0, 0x0F, // IE = IF = VBlank
        0xAF, 0xE0, 0x8C, 0xE0, 0xF0, // xor a ; ($8C) = ($F0) = 0
        0x26, 0xC0, // ld h,$C0
        0x76, 0xF0, 0x8C, 0xA7, 0x28, 0xFA, // halt ; ldh a,($8C) ; and a ; jr z
        0x40,
    ];
    for model in [Model::Sgb, Model::Dmg, Model::Cgb] {
        let mut gb = GameBoy::new(model, rom(0, &[(0x150, &code)])).unwrap();
        assert!(
            run_to_ld_b_b(&mut gb, 10_000).is_some(),
            "{model:?}: the halt loop never exits"
        );
        assert_eq!(gb.cpu_regs().a, 0xC0, "{model:?}: ldh a,($F0) ; adc h");
    }
}

/// Pinball Fantasies (USA, Europe) keeps STAT=$60 during play: LY=LYC on
/// LYC=$7E (126) for the status bar switch in the handler at 00:132C, plus the
/// OAM source that 00:1248 enables. Line 127's OAM rise lands while the LYC
/// source still holds the STAT line, so it raises nothing (STAT blocking;
/// gambatte `lycm2int/lycm2int_m2irq_{1,2}`, DMG-08 and CGB). With an extra
/// interrupt there the handler re-enters mid-line, loses its line sync and
/// the stack runs away.
#[test]
fn pinball_lyc_line_blocks_the_next_lines_oam_interrupt() {
    let isr = [0xF5, 0xF0, 0x44, 0x22, 0xF1, 0xD9]; // log LY at (hl+) ; reti
    let mut code = vec![0x21, 0x00, 0xC0]; // ld hl,$C000
    code.extend_from_slice(&wait_reg(0x44, 100));
    code.extend_from_slice(&[
        0x3E, 110, 0xE0, 0x45, // LYC = 110
        0x3E, 0x60, 0xE0, 0x41, // STAT = LYC + OAM sources
        0xAF, 0xE0, 0x0F, // IF = 0
        0x3E, 0x02, 0xE0, 0xFF, 0xFB, // IE = STAT ; ei
    ]);
    code.extend_from_slice(&wait_reg(0x44, 115));
    code.extend_from_slice(&[0xF3, 0x40]);
    for model in [Model::Dmg, Model::Cgb] {
        let mut gb = GameBoy::new(model, rom(0, &[(0x48, &isr), (0x150, &code)])).unwrap();
        assert!(run_to_ld_b_b(&mut gb, 100_000).is_some(), "{model:?}");
        let n = usize::from(gb.cpu_regs().l);
        let lines: Vec<u8> = (0..n).map(|i| gb.debug_read(0xC000 + i as u16)).collect();
        assert_eq!(
            lines,
            [
                101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 112, 113, 114, 115
            ],
            "{model:?}: lines with a STAT interrupt"
        );
    }
}

/// The handler a dispatch reached (`$48` or `$50`), the IF&IE it started
/// from, and IF as the handler read it; `None` if no dispatch happened.
fn dispatch_after_delay(delay: usize) -> Option<(u8, u8, u8)> {
    // Handlers record their vector and IF, then stop.
    let handler = |v: u8| {
        [
            0x3E, v, 0xEA, 0x00, 0xC0, 0xF0, 0x0F, 0xEA, 0x01, 0xC0, 0x40,
        ]
    };
    let mut code = vec![
        0xF3, 0x3E, 0x20, 0xE0, 0x41, // di ; STAT = OAM source
        0x3E, 0x02, 0xE0, 0xFF, // IE = STAT
    ];
    code.extend_from_slice(&wait_reg(0x44, 50));
    code.extend_from_slice(&[
        0xAF, 0xE0, 0x0F, 0x76, // IF = 0 ; halt until line 51's OAM rise
        0x3E, 0x04, 0xE0, 0x0F, // IF = timer only
        0x3E, 0x06, 0xE0, 0xFF, // IE = STAT + timer
    ]);
    code.extend(std::iter::repeat_n(0x00, delay));
    code.extend_from_slice(&[0xFB, 0x00, 0x18, 0xFE]); // ei ; nop ; jr @
    let rom = rom(
        0,
        &[
            (0x48, &[0xC3, 0x00, 0x02]),
            (0x50, &[0xC3, 0x10, 0x02]),
            (0x150, &code),
            (0x200, &handler(0x48)),
            (0x210, &handler(0x50)),
        ],
    );
    let mut gb = GameBoy::new(Model::Dmg, rom).unwrap();
    for _ in 0..20_000 {
        let pending = gb.debug_read(0xFF0F) & gb.debug_read(0xFFFF) & 0x1F;
        gb.step();
        if matches!(gb.cpu_regs().pc, 0x200 | 0x210) {
            run_to_ld_b_b(&mut gb, 100)?;
            return Some((gb.debug_read(0xC000), pending, gb.debug_read(0xC001)));
        }
    }
    None
}

/// Pinball Fantasies (USA, Europe) runs its sound driver from a timer
/// interrupt (TAC=$FC, handler 00:12E4) alongside the per-line OAM STAT
/// interrupts (handler 00:132C). When the timer request is pending and the
/// line's OAM source rises during the dispatch, the CPU must still take the
/// STAT vector and leave the timer pending: IE is read after the high push
/// and IF after the low push (SameBoy `sm83_cpu.c`; gambatte
/// `irq_precedence/late_m0irq_vs_tima_*`, DMG-08 and CGB). Vectoring to the
/// timer there crashes the game: its stack runs away in the STAT handler's
/// mode wait (00:1359).
#[test]
fn pinball_stat_rising_during_dispatch_takes_the_vector() {
    let mut late_switches = 0;
    for delay in 0..128 {
        let Some((vector, pending, if_in_isr)) = dispatch_after_delay(delay) else {
            panic!("delay {delay}: no dispatch");
        };
        if pending == 0x04 && vector == 0x48 {
            late_switches += 1;
            assert_eq!(if_in_isr & 0x04, 0x04, "delay {delay}: timer still pending");
        }
    }
    // The rise is seen in the aborted opcode fetch, the two internal cycles
    // and both pushes.
    assert_eq!(late_switches, 5);
}

/// 5-bit to 8-bit channel expansion of the core's framebuffer.
fn xrgb(word: u16) -> u32 {
    let c = |v: u16| u32::from(((v << 3) | (v >> 2)) & 0xFF);
    (c(word & 0x1F) << 16) | (c((word >> 5) & 0x1F) << 8) | c((word >> 10) & 0x1F)
}

/// Double speed, then wait for VBlank, switch the LCD off and zero $9000-$9FFF
/// (tile data from $9000, both maps) in VRAM banks 1 and 0 with the routine at
/// $1000.
const SETUP: [u8; 22] = [
    0x3E, 0x01, 0xE0, 0x4D, 0x10, 0x00, // KEY1 = 1 ; stop
    0xF0, 0x44, 0xFE, 0x90, 0x20, 0xFA, // wait LY = 144
    0xAF, 0xE0, 0x40, // LCD off
    0x3C, 0xE0, 0x4F, 0xCD, 0x00, 0x10, // VBK = 1 ; call clear
    0xAF, // xor a (then VBK = 0 and clear again, in the caller)
];
const CLEAR: [u8; 10] = [0x21, 0x00, 0x90, 0xAF, 0x22, 0xCB, 0x6C, 0x28, 0xFB, 0xC9];

fn setup_then(code: &[u8]) -> Vec<u8> {
    let mut v = SETUP.to_vec();
    v.extend_from_slice(&[0xE0, 0x4F, 0xCD, 0x00, 0x10]); // VBK = 0 ; call clear
    v.extend_from_slice(code);
    v
}

/// The bytes band `k` writes: palette 0 colour 0 carries its colour.
fn band(k: u8) -> [u8; 32] {
    std::array::from_fn(|i| {
        let b = k.wrapping_mul(37).wrapping_add((i as u8).wrapping_mul(11));
        if i % 2 == 1 { b & 0x7F } else { b }
    })
}

/// Alone in the Dark - The New Nightmare (USA) draws its stills in double
/// speed by rewriting BG palettes 0-3 every two lines: a timer interrupt
/// (handler 00:1C85) sets BCPS=$80 (00:1C8C) and jumps to generated WRAM code
/// that polls STAT for mode 0 and then issues 32 `ld (hl),n` to BCPD, the last
/// one or two in the next line's OAM scan. Palette RAM is closed to the CPU
/// only in mode 3 (Pan Docs, "Palettes"; gambatte `cgbpal_m3/*`), so every
/// byte lands and the next two lines draw with the new colours.
#[test]
fn alone_in_the_dark_palette_bursts_land_between_lines() {
    let mut code = vec![
        0x3E, 0x80, 0xE0, 0x68, 0x06, 0x40, 0xAF, // BCPS=$80 ; 64 zero bytes
        0xE0, 0x69, 0x05, 0x20, 0xFB, //
        0x3E, 0x81, 0xE0, 0x40, // LCD on, tile data $8800, map $9800
        0x21, 0x69, 0xFF, // ld hl,BCPD
    ];
    // The first frame after the LCD comes on is not shown.
    code.extend_from_slice(&wait_reg(0x44, 144));
    for k in 0..8u8 {
        code.extend_from_slice(&wait_reg(0x44, 20 + 2 * k));
        code.extend_from_slice(&[0x3E, 0x80, 0xE0, 0x68]); // BCPS = $80
        code.extend_from_slice(&[0xF0, 0x41, 0xE6, 0x03, 0x20, 0xFA]); // wait mode 0
        for b in band(k) {
            code.extend_from_slice(&[0x36, b]);
        }
    }
    code.extend_from_slice(&[0x40, 0x18, 0xFE]);
    let rom = rom(0xC0, &[(0x150, &setup_then(&code)), (0x1000, &CLEAR)]);
    let mut gb = GameBoy::new(Model::Cgb, rom).unwrap();
    assert!(run_to_ld_b_b(&mut gb, 1_000_000).is_some());
    assert!(gb.double_speed());
    assert_eq!(&gb.cgb_palette_ram().0[..32], &band(7), "the last burst");
    gb.run_frame();
    let row = |y: usize| gb.frame()[y * SCREEN_W..(y + 1) * SCREEN_W].to_vec();
    for k in 0..8u8 {
        let b = band(k);
        let want = xrgb(u16::from_le_bytes([b[0], b[1]]));
        for y in [21 + 2 * usize::from(k), 22 + 2 * usize::from(k)] {
            assert!(row(y).iter().all(|&p| p == want), "row {y}: band {k}");
        }
    }
}

/// Warriors of Might and Magic (USA) draws its status bar from an LY=LYC
/// interrupt on line 121 (handler 00:3202): LCDC=$ED at 00:3204 (BG map $9C00,
/// window enabled), SCX=0 at 00:3207, SCY=0 at 00:3209, all in the line's OAM
/// scan. Its VBlank code (00:086A) sets SCX=$59, WY=0, WX=0 and LCDC=$87 with
/// the window disabled. WY=LY only arms the window while it is enabled
/// (gambatte `window/late_enable_afterVblank_*`, DMG-08 and CGB), so at line
/// 121 the window never starts and the garbage in its map stays hidden. The
/// window does draw at WX=0 on CGB once armed (mealybug
/// `m3_window_timing_wx_0`, CGB C capture), so WX=0 is not what hides it.
#[test]
fn warriors_status_bar_split_and_unarmed_window() {
    // ld hl,addr ; ld bc,len ; fill with a (via the routine at $1010)
    let fill = |addr: u16, len: u16, a: u8| {
        let [al, ah] = addr.to_le_bytes();
        let [ll, lh] = len.to_le_bytes();
        [0x21, al, ah, 0x01, ll, lh, 0x3E, a, 0xCD, 0x10, 0x10]
    };
    let mut code = Vec::new();
    code.extend_from_slice(&fill(0x9010, 16, 0xFF)); // tile 1: colour 3
    code.extend_from_slice(&fill(0x9020, 16, 0xFF)); // tile 2: colour 1 or 3
    code.extend_from_slice(&fill(0x9021, 1, 0x00));
    for i in (0x9023..0x9030).step_by(2) {
        code.extend_from_slice(&fill(i, 1, 0x00)); // tile 2: colour 1
    }
    code.extend_from_slice(&fill(0x9C00, 15 * 32, 0x02)); // window rows: tile 2
    for r in 15..18u16 {
        code.extend_from_slice(&fill(0x9C00 + r * 32, 1, 0x01)); // column 0: tile 1
    }
    code.extend_from_slice(&[
        0x3E, 0x80, 0xE0, 0x68, // BCPS = $80: white, red, -, black
        0x3E, 0xFF, 0xE0, 0x69, 0x3E, 0x7F, 0xE0, 0x69, 0x3E, 0x1F, 0xE0, 0x69, 0xAF, 0xE0, 0x69,
        0xE0, 0x69, 0xE0, 0x69, 0xE0, 0x69, 0xE0, 0x69, //
        0x3E, 121, 0xE0, 0x45, 0x3E, 0x40, 0xE0, 0x41, // LYC = 121, STAT = LYC source
        0xAF, 0xE0, 0x0F, 0x3E, 0x02, 0xE0, 0xFF, 0xFB, // IE = STAT ; ei
        0x3E, 0x85, 0xE0, 0x40, // LCD on
    ]);
    // Each VBlank: the game's 00:086A register set, window disabled.
    let frame = code.len();
    code.extend_from_slice(&wait_reg(0x44, 144));
    code.extend_from_slice(&[
        0xAF, 0xE0, 0x42, 0xE0, 0x4A, 0xE0, 0x4B, // SCY = WY = WX = 0
        0x3E, 0x59, 0xE0, 0x43, 0x3E, 0x85, 0xE0, 0x40, // SCX = $59 ; LCDC = $85
    ]);
    code.extend_from_slice(&wait_reg(0x44, 145));
    let back = i8::try_from(frame as isize - (code.len() as isize + 2)).unwrap();
    code.extend_from_slice(&[0x18, back as u8]);
    let isr = [
        0xF5, 0x3E, 0xED, 0xE0, 0x40, 0xAF, 0xE0, 0x43, 0xE0, 0x42, 0xF1, 0xD9,
    ];
    // fill: ld (hl+),a ; dec bc ; ld d,a ; ld a,b ; or c ; ld a,d ; jr nz ; ret
    let fill_fn = [0x22, 0x0B, 0x57, 0x78, 0xB1, 0x7A, 0x20, 0xF8, 0xC9];
    let rom = rom(
        0xC0,
        &[
            (0x48, &isr),
            (0x150, &setup_then(&code)),
            (0x1000, &CLEAR),
            (0x1010, &fill_fn),
        ],
    );
    let mut gb = GameBoy::new(Model::Cgb, rom).unwrap();
    for _ in 0..8 {
        gb.run_frame();
    }
    let (white, black) = (xrgb(0x7FFF), xrgb(0x0000));
    let f = gb.frame();
    for y in 0..144 {
        for x in 0..SCREEN_W {
            let want = if y >= 121 && x < 8 { black } else { white };
            assert_eq!(f[y * SCREEN_W + x], want, "pixel ({x}, {y})");
        }
    }
}
