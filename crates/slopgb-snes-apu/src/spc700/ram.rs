// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU RAM + the 64-byte IPL boot ROM overlay, and the address decoder.
//!
//! Memory map (fullsnes, "SNES APU Memory Map"):
//! - `$0000-$00EF` — RAM (direct page 0)
//! - `$00F0-$00FF` — I/O registers (see [`super::ports`])
//! - `$0100-$01FF` — RAM (page 1, stack; direct page 1 when `P=1`)
//! - `$0200-$FFBF` — RAM
//! - `$FFC0-$FFFF` — IPL ROM when `$F1` bit 7 is set, else RAM
//!
//! RAM underlies the whole space, including the IPL region: reads there return
//! the ROM while it's mapped, but writes always fall through to RAM.

use super::*;

/// The 64 bytes the SPC700 reads at `$FFC0-$FFFF` while `$F1` bit 7 is set:
/// the boot program the SNES side uploads through, which uploaded code may
/// jump back into; its last two bytes are the reset vector
/// [`Spc700::reset`] reads. Called by [`Spc700::read8`] for every read in
/// that range. The behaviour it must give, at the comm ports, in RAM and at
/// the handoff to uploaded code, is the "IPL specification" of
/// `docs/rederivation/snes-audio.md`, checked by `ipl_matches_oracle` and the
/// step-table tests in `spc700_tests/ipl.rs`.
///
/// Written in a clean room from that specification's step tables: each
/// table row is one instruction whose length (the core's cycle table, with
/// a taken branch +2) and sampling instant (its start) the row fixes. The
/// rows force 58 bytes; `$FFC0-$FFC4` and `$FFD4` are free (24 programs), and
/// the program equals the original firmware byte for byte. Every
/// cycle figure is oracle only (no test ROM exercises the boot program); a
/// CPU-side program timing the acknowledgements against a known SPC700
/// clock, or a capture of the port bus, would settle them.
///
/// ```text
///         ; Reset and the restart entry (t0): SP, then clear $00EF..$0001.
/// FFC0  CD EF     mov  x,#$EF        ; 2
/// FFC2  BD        mov  sp,x          ; 2
/// FFC3  E8 00     mov  a,#$00        ; 2
/// FFC5  C6        mov  (x),a         ; 4  RAM $00EF-i <- 0 at t0+10+10i
/// FFC6  1D        dec  x             ; 2
/// FFC7  D0 FC     bne  $FFC5         ; 4 taken, 2 after $0001: F = t0+2394
///         ; The ready announcement (F) and the wait for $CC.
/// FFC9  8F AA F4  mov  $F4,#$AA      ; 5  port 0 at F+5
/// FFCC  8F BB F5  mov  $F5,#$BB      ; 5  port 1 at F+10
/// FFCF  78 CC F4  cmp  $F4,#$CC      ; 5  R: samples port 0; C = 1 on $CC
/// FFD2  D0 FB     bne  $FFCF         ; 4 / 2
/// FFD4  2F 19     bra  $FFEF         ; 4  T = R+11
///         ; Waiting for index 0 (Z = T+27): Y <- port 0 until it is 0.
/// FFD6  EB F4     mov  y,$F4         ; 3
/// FFD8  D0 FC     bne  $FFD6         ; 4 / 2, into the compare at Z+5
///         ; The transfer loop (C): Y = the expected index, X = the command.
/// FFDA  7E F4     cmp  y,$F4         ; 3  C: samples port 0 (p)
/// FFDC  D0 0B     bne  $FFE9         ; 2 on p = y, else 4 to the sign test
/// FFDE  E4 F5     mov  a,$F5         ; 3  C+5: the data byte, N Z from it
/// FFE0  CB F4     mov  $F4,y         ; 4  the acknowledgement at C+12
/// FFE2  D7 00     mov  [$00]+y,a     ; 7  the store at C+19
/// FFE4  FC        inc  y             ; 2
/// FFE5  D0 F3     bne  $FFDA         ; 4 to the compare at C+25, 2 on wrap
/// FFE7  AB 01     inc  $01           ; 4  the page step at C+27
/// FFE9  10 EF     bpl  $FFDA         ; 4 on page < $80 or p behind, else 2
/// FFEB  7E F4     cmp  y,$F4         ; 3  S: the second sample (q)
/// FFED  10 EB     bpl  $FFDA         ; 4 on q = y or behind; 2 on q ahead
///         ; A command (T): C stays from the compare that started it.
/// FFEF  BA F6     movw ya,$F6        ; 5  ports 2-3 at T
/// FFF1  DA 00     movw $00,ya        ; 5  RAM $0000-$0001 at T+10
/// FFF3  BA F4     movw ya,$F4        ; 5  T+10: A = port 0, Y = port 1 (m)
/// FFF5  C4 F4     mov  $F4,a         ; 4  the acknowledgement at T+19
/// FFF7  DD        mov  a,y           ; 2
/// FFF8  5D        mov  x,a           ; 2  A = X = Y = m; Z = (m = 0)
/// FFF9  D0 DB     bne  $FFD6         ; 4 to Z = T+27 on a transfer
/// FFFB  1F 00 00  jmp  [$0000+x]     ; 6  execute: the target at T+31
/// FFFE  C0 FF     .word $FFC0        ; the reset vector
/// ```
///
/// Why each choice is forced, from the tables:
/// - The zero-fill's 4-2-4 loop is a store through X, a decrement and a
///   branch; the 3 two-cycle steps before it load X with `$EF`, copy it to
///   SP and load the stored zero. These six instructions take exactly the
///   9 bytes before the documented entry `$FFC9`, so the loop's exit falls
///   into it.
/// - Every sample is the start of the step that reads the port: a 5-cycle
///   compare with an immediate for `$CC` (no register is defined at
///   `$FFC9`), a 3-cycle `mov y` for index 0 (it leaves y = 0 for the
///   loop), a 3-cycle compare of Y for each index, and the 5-cycle `movw`
///   for each pair of ports read at one instant.
/// - The index test is the sign of y - p: (p - y) mod 256 in 1..128 sets N
///   (ahead), 1..127 behind clears it, so behind and ahead share one
///   `bpl`, and so does the page step, whose `inc` sets N on `$80` and up;
///   the second sample follows that one `bpl` in both cases.
/// - The handoff's C is the last compare's: `$CC` equal (1) from the ready
///   wait, y ≥ q from the second sample. The registers at a store are
///   A = the data byte, X = m and Y = y, and at an execute A = X = Y = m = 0.
/// - The address word lives only in RAM `$0000-$0001` (the store indexes
///   through it, the page step increments its high byte in place, and the
///   execute jumps through it with X = 0).
pub(super) fn ipl_rom() -> [u8; 64] {
    [
        0xCD, 0xEF, 0xBD, 0xE8, 0x00, 0xC6, 0x1D, 0xD0, // FFC0
        0xFC, 0x8F, 0xAA, 0xF4, 0x8F, 0xBB, 0xF5, 0x78, // FFC8
        0xCC, 0xF4, 0xD0, 0xFB, 0x2F, 0x19, 0xEB, 0xF4, // FFD0
        0xD0, 0xFC, 0x7E, 0xF4, 0xD0, 0x0B, 0xE4, 0xF5, // FFD8
        0xCB, 0xF4, 0xD7, 0x00, 0xFC, 0xD0, 0xF3, 0xAB, // FFE0
        0x01, 0x10, 0xEF, 0x7E, 0xF4, 0x10, 0xEB, 0xBA, // FFE8
        0xF6, 0xDA, 0x00, 0xBA, 0xF4, 0xC4, 0xF4, 0xDD, // FFF0
        0x5D, 0xD0, 0xDB, 0x1F, 0x00, 0x00, 0xC0, 0xFF, // FFF8
    ]
}

impl Spc700 {
    /// `true` when the IPL ROM is currently mapped over `$FFC0-$FFFF`.
    pub(super) fn ipl_enabled(&self) -> bool {
        self.control & 0x80 != 0
    }

    /// Read a byte with full address decoding (I/O ports + IPL overlay). In
    /// flat-memory mode every address is plain RAM (`SingleStepTests` harness).
    pub(super) fn read8(&mut self, addr: u16) -> u8 {
        if self.flat_mem {
            return self.ram[addr as usize];
        }
        match addr {
            0x00F0..=0x00FF => self.io_read(addr as u8),
            0xFFC0..=0xFFFF if self.ipl_enabled() => ipl_rom()[usize::from(addr - 0xFFC0)],
            _ => self.ram[addr as usize],
        }
    }

    /// Write a byte with full address decoding. Writes to the IPL region fall
    /// through to the underlying RAM (the ROM shadows reads only).
    pub(super) fn write8(&mut self, addr: u16, v: u8) {
        if self.flat_mem {
            self.ram[addr as usize] = v;
            return;
        }
        match addr {
            0x00F0..=0x00FF => self.io_write(addr as u8, v),
            _ => self.ram[addr as usize] = v,
        }
    }
}
