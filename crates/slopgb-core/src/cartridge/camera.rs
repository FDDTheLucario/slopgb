// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Game Boy Camera / Pocket Camera (cartridge type 0xFC): the MAC-GBD
//! controller and the M64282FP sensor it drives.
//!
//! Sources: Pan Docs "Game Boy Camera"; AntonioND, "Game Boy Camera
//! Technical Information" v1.1.1 (github.com/AntonioND/gbcam-rev-engineer,
//! measured on a cart): §2.1 banking, §2.2 registers, §2.3 timing, §3 the
//! sensor's edge processing, §4 the emulation model of the analog stage;
//! the M64282FP datasheet for the kernels. State and open questions:
//! docs/hardware-state/camera.md.

use super::*;

/// A000 (trigger/status), A001-A005 (sensor registers), A006-A035 (matrix).
pub(super) const CAM_REGS: usize = 0x36;
const W: usize = CAMERA_SENSOR_W;
const H: usize = CAMERA_SENSOR_H;
/// The controller drops the sensor's first and last 8 rows (§2.3.1).
const FIRST_ROW: usize = 8;
const OUT_H: usize = 112;
/// The photo lands in RAM bank 0 at A100-AEFF: 16×14 tiles, 2bpp (§4).
const OUT_OFFSET: usize = 0x100;
const OUT_LEN: usize = 16 * 14 * 16;
/// The sensor image with none set: a flat mid-grey field. Deterministic,
/// lets the camera ROM's auto-exposure settle, and shows the threshold
/// matrix's dither pattern rather than a blank frame.
const DEFAULT_LUMINANCE: u8 = 0x80;
/// Edge enhancement ratio α (A004 bits 4-6, sensor register 7 E2-E0) in
/// quarters: 50, 75, 100, 125, 200, 300, 400, 500 % (§3.1.4, datasheet).
const EDGE_RATIO_QUARTERS: [i32; 8] = [2, 3, 4, 5, 8, 12, 16, 20];

impl Camera {
    pub(super) fn new() -> Self {
        Camera {
            regs: [0; CAM_REGS],
            remaining: 0,
            pending: vec![0; OUT_LEN],
            image: vec![DEFAULT_LUMINANCE; W * H],
        }
    }

    /// A000 bit 0: set by a trigger, cleared when the capture ends or by a
    /// 0 write (§2.2.1).
    fn capturing(&self) -> bool {
        self.regs[0] & 1 != 0
    }

    /// Registers mirror every 0x80 bytes; all but A000 are write-only and
    /// read 00, and A000's bits 3-7 read 0 (§2.2, §2.2.1).
    fn read_reg(&self, addr: u16) -> u8 {
        if addr & 0x7F == 0 {
            self.regs[0] & 0x07
        } else {
            0
        }
    }

    fn write_reg(&mut self, addr: u16, value: u8) {
        match usize::from(addr & 0x7F) {
            0 => {
                self.regs[0] = value & 0x07;
                // A 1 starts a capture, or resumes a stopped one with the
                // parameters it started with even if the registers changed
                // since (§2.2.1): the sensor took its registers at the start.
                if value & 1 != 0 && self.remaining == 0 {
                    self.pending = dither(&self.regs, &sensor_output(&self.regs, &self.image));
                    self.remaining = capture_cycles(&self.regs);
                }
            }
            r @ 1..CAM_REGS => self.regs[r] = value,
            _ => {}
        }
    }

    /// One PHI cycle; true when the capture ends on it.
    fn tick(&mut self) -> bool {
        if !self.capturing() {
            return false;
        }
        self.remaining = self.remaining.saturating_sub(1);
        if self.remaining > 0 {
            return false;
        }
        self.regs[0] &= !1;
        true
    }

    pub(super) fn write_state(&self, w: &mut crate::state::Writer) {
        w.bytes(&self.regs);
        w.u32(self.remaining);
        w.bytes(&self.pending);
    }

    pub(super) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        r.bytes_into(&mut self.regs)?;
        self.remaining = r.u32()?;
        r.bytes_into(&mut self.pending)
    }
}

/// 16-bit exposure, A002 high byte, A003 low (§2.2.3).
fn exposure(regs: &[u8; CAM_REGS]) -> u32 {
    u32::from(regs[2]) << 8 | u32::from(regs[3])
}

/// Capture length in PHI (CPU M-cycle) clocks, §2.3: `32446 + (N ? 0 :
/// 512) + 16 * exposure`. The read period is 256 sensor clocks shorter with
/// N set (16128 vs 16384, §2.3.1).
fn capture_cycles(regs: &[u8; CAM_REGS]) -> u32 {
    let n_extra = if regs[1] & 0x80 != 0 { 0 } else { 512 };
    32446 + n_extra + 16 * exposure(regs)
}

/// The sensor stage for the 128×112 rows the controller keeps, on the
/// controller's 8-bit comparator scale (00 ≈ 0.8 V, FF ≈ 4.1 V, §2.2.6).
pub(super) fn sensor_output(regs: &[u8; CAM_REGS], image: &[u8]) -> Vec<u8> {
    let mut sig = exposed(regs, image);
    edge_kernel(regs, &mut sig);
    // N set hands P/M to the 3×3 kernel: no 1-D filter (§3.2.1, table 1).
    if regs[1] & 0x80 == 0 {
        one_d_kernel(regs[0], &mut sig);
    }
    sig[FIRST_ROW * W..(FIRST_ROW + OUT_H) * W]
        .iter()
        .map(|&s| (s + 128) as u8)
        .collect()
}

/// Exposure and invert, as a signal centred on 0. The analog stage follows
/// AntonioND's §4 model: charge grows linearly with exposure from a dark
/// level of 112 (`128 + (L * exposure / 0x300 - 128) / 8`), so exposure 0
/// reads optical black as the datasheet says. Gain (A001 G), zero
/// calibration and offset (A005) and Vref (A004 V) are not applied: §3.2.2
/// calls their behaviour guesswork and §4 leaves them out.
fn exposed(regs: &[u8; CAM_REGS], image: &[u8]) -> Vec<i32> {
    let e = exposure(regs) as i32;
    let invert = regs[4] & 0x08 != 0;
    image
        .iter()
        .map(|&l| {
            let v = (128 + (i32::from(l) * e / 0x300 - 128) / 8).clamp(0, 255);
            if invert { 127 - v } else { v - 128 }
        })
        .collect()
}

/// The 3×3 kernel (§3.2.1 table 1, datasheet "Edge Modes"): VH bit 0 takes
/// the west/east neighbours, bit 1 north/south (both = 2-D); E3 (A004 bit 7)
/// selects extraction `{kP - sum} × α` over enhancement `P + {kP - sum} × α`.
/// Edges clamp to the array border.
fn edge_kernel(regs: &[u8; CAM_REGS], sig: &mut [i32]) {
    let vh = (regs[1] >> 5) & 3;
    let extract = regs[4] & 0x80 != 0;
    if vh == 0 {
        // Extraction with no kernel: one colour on AntonioND's cart (§4).
        if extract {
            sig.fill(0);
        }
        return;
    }
    let alpha = EDGE_RATIO_QUARTERS[usize::from((regs[4] >> 4) & 7)];
    let src = sig.to_vec();
    let at = |x: usize, y: usize| src[y * W + x];
    for y in 0..H {
        for x in 0..W {
            let p = at(x, y);
            let (mut sum, mut k) = (0, 0);
            if vh & 1 != 0 {
                sum += at(x.saturating_sub(1), y) + at((x + 1).min(W - 1), y);
                k += 2;
            }
            if vh & 2 != 0 {
                sum += at(x, y.saturating_sub(1)) + at(x, (y + 1).min(H - 1));
                k += 2;
            }
            let edge = (k * p - sum) * alpha / 4;
            sig[y * W + x] = if extract { edge } else { p + edge }.clamp(-128, 127);
        }
    }
}

/// The vertical 1-D filter: P adds and M subtracts the rows their bits
/// select (bit 0 this row, bit 1 the row below). The controller derives
/// P/M from A000 bits 1-2 (§3.1.3): 00 negative, 01 positive, 1x edge.
fn one_d_kernel(a000: u8, sig: &mut [i32]) {
    let (p, m) = match (a000 >> 1) & 3 {
        0 => (0b00, 0b01),
        1 => (0b01, 0b00),
        _ => (0b01, 0b10),
    };
    let src = sig.to_vec();
    for y in 0..H {
        let below = (y + 1).min(H - 1);
        for x in 0..W {
            let rows = [src[y * W + x], src[below * W + x]];
            let mut v = 0;
            for (bit, row) in rows.into_iter().enumerate() {
                if p >> bit & 1 != 0 {
                    v += row;
                }
                if m >> bit & 1 != 0 {
                    v -= row;
                }
            }
            sig[y * W + x] = v.clamp(-128, 127);
        }
    }
}

/// The controller's matrix (§2.2.6): pixel (x, y) compares against the
/// three thresholds of cell (x mod 4, y mod 4) at A006 + (4y + x) * 3;
/// below the first is black, then dark grey, light grey, white. A reversed
/// or repeated threshold skips its shade. Packs 2bpp tiles, 16 per row.
pub(super) fn dither(regs: &[u8; CAM_REGS], levels: &[u8]) -> Vec<u8> {
    let mut tiles = vec![0u8; OUT_LEN];
    for (i, &v) in levels.iter().enumerate() {
        let (x, y) = (i % W, i / W);
        let cell = 6 + ((y & 3) * 4 + (x & 3)) * 3;
        let t = &regs[cell..cell + 3];
        let colour = if v < t[0] {
            3
        } else if v < t[1] {
            2
        } else if v < t[2] {
            1
        } else {
            0
        };
        let byte = ((y / 8) * 16 + x / 8) * 16 + (y % 8) * 2;
        let bit = 0x80 >> (x % 8);
        if colour & 1 != 0 {
            tiles[byte] |= bit;
        }
        if colour & 2 != 0 {
            tiles[byte + 1] |= bit;
        }
    }
    tiles
}

impl Cartridge {
    /// True for a Game Boy Camera cart (type 0xFC).
    #[must_use]
    pub fn has_camera(&self) -> bool {
        matches!(self.mapper, Mapper::Camera { .. })
    }

    /// Set what the camera sensor sees (8-bit luminance, 0 = black, row-major
    /// [`CAMERA_SENSOR_W`]×[`CAMERA_SENSOR_H`]); the next trigger captures
    /// it. No-op on other carts.
    pub fn set_camera_image(&mut self, image: &[u8; CAMERA_SENSOR_W * CAMERA_SENSOR_H]) {
        if let Mapper::Camera { cam, .. } = &mut self.mapper {
            cam.image.copy_from_slice(image);
        }
    }

    /// Advance PHI-clocked cartridge hardware by one CPU M-cycle: the PHI
    /// pin runs at the CPU clock (1 MiHz, 2 MiHz in double speed). Only the
    /// camera's capture timer uses it; when a capture ends its photo lands
    /// in RAM bank 0 at A100.
    pub fn tick_phi(&mut self) {
        if let Mapper::Camera { cam, .. } = &mut self.mapper {
            if cam.tick() {
                if let Some(dst) = self.ram.get_mut(OUT_OFFSET..OUT_OFFSET + OUT_LEN) {
                    dst.copy_from_slice(&cam.pending);
                }
            }
        }
    }

    /// A000-BFFF reads: the registers with RAMB bit 4 set, else RAM, which
    /// reads 00 while a capture runs (§2.1, §2.2.1). Reads ignore RAMG.
    pub(super) fn camera_read_ram(&self, addr: u16, open_bus: u8) -> (u8, bool) {
        let Mapper::Camera { ramb, cam, .. } = &self.mapper else {
            unreachable!("camera_read_ram on a non-camera cart");
        };
        if ramb & 0x10 != 0 {
            return (cam.read_reg(addr), true);
        }
        if cam.capturing() {
            return (0x00, true);
        }
        self.ram_index(usize::from(ramb & 0x0F), addr)
            .map_or((open_bus, false), |i| (self.ram[i], true))
    }

    /// A000-BFFF writes: registers are always writable; RAM needs RAMG and
    /// ignores writes while a capture runs (§2.1, §2.2.1).
    pub(super) fn camera_write_ram(&mut self, addr: u16, value: u8) {
        let Mapper::Camera {
            ramg, ramb, cam, ..
        } = &mut self.mapper
        else {
            unreachable!("camera_write_ram on a non-camera cart");
        };
        if *ramb & 0x10 != 0 {
            cam.write_reg(addr, value);
            return;
        }
        if !*ramg || cam.capturing() {
            return;
        }
        let bank = usize::from(*ramb & 0x0F);
        if let Some(i) = self.ram_index(bank, addr) {
            self.ram[i] = value;
        }
    }
}
