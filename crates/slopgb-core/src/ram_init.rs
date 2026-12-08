// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Power-on RAM contents: [`RamInit`] and the hardware-derived model behind
//! [`RamInit::PowerOn`]. The measurements, their sources and what varies per
//! unit: `docs/hardware-state/power-on-ram.md`.

use crate::model::Model;

/// Seed of the default power-on image ([`RamInit::default`]): a fixed value,
/// so a default machine powers up identically on every run.
pub const DEFAULT_POWER_ON_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// How to fill the memory the boot ROM leaves uninitialised: cartridge SRAM,
/// work RAM, HRAM, OAM, video RAM, wave RAM and CGB palette RAM.
/// [`GameBoy::new`] applies
/// [`RamInit::default`]; [`GameBoy::init_ram`] re-fills with another choice.
///
/// Every variant writes the same set of bytes. On a machine built at the
/// post-boot hand-off ([`GameBoy::new`]) the bytes the model's boot ROM
/// overwrote keep their post-boot values (`boot_writes`: VRAM, the HRAM
/// stack bytes, the SGB header packets, and on CGB/AGB also OAM, wave RAM,
/// WRAM bank 2, the HRAM logo buffer, BG palette RAM and the first bytes of
/// OBJ palette RAM). On a machine about to run a boot ROM
/// ([`GameBoy::new_with_boot`]) every byte is filled.
///
/// [`GameBoy::new`]: crate::GameBoy::new
/// [`GameBoy::init_ram`]: crate::GameBoy::init_ram
/// [`GameBoy::new_with_boot`]: crate::GameBoy::new_with_boot
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RamInit {
    /// The structure measured on real units, drawn from a xorshift64 stream
    /// seeded by the value: stripe templates with weak-cell noise in work
    /// RAM, biased or unbiased noise elsewhere. The default.
    PowerOn(u64),
    /// One constant byte everywhere (`Fill(0x00)` zeroes RAM).
    Fill(u8),
    /// Unstructured noise: each byte drawn uniformly from a xorshift64
    /// stream seeded by the value.
    Random(u64),
}

impl Default for RamInit {
    fn default() -> Self {
        Self::PowerOn(DEFAULT_POWER_ON_SEED)
    }
}

impl RamInit {
    /// The streams this choice draws from (unused by [`Self::Fill`]).
    /// [`Self::PowerOn`] spreads its seed with the splitmix64 finaliser
    /// first, so small or adjacent seeds give unrelated images;
    /// [`Self::Random`] seeds xorshift64 directly. Palette RAM draws from a
    /// second stream of the same seed.
    pub(crate) fn rng(self) -> Streams {
        let seed = match self {
            Self::Fill(_) => 0,
            Self::Random(seed) | Self::PowerOn(seed) => seed,
        };
        Streams {
            ram: XorShift64::new(match self {
                Self::PowerOn(seed) => splitmix64(seed),
                _ => seed,
            }),
            palette: XorShift64::new(splitmix64(!seed)),
        }
    }

    /// The power-on byte at `offset` of `mem` on `model`.
    pub(crate) fn byte(self, model: Model, rng: &mut Streams, mem: Mem, offset: usize) -> u8 {
        let rng = match mem {
            Mem::BgPalette | Mem::ObjPalette => &mut rng.palette,
            _ => &mut rng.ram,
        };
        match self {
            Self::Fill(byte) => byte,
            Self::Random(_) => rng.next_u8(),
            Self::PowerOn(_) => cells(model, mem, offset).draw(rng),
        }
    }
}

/// A memory the power-on fill covers. The offset passed with it is the byte's
/// index in that memory's backing array (WRAM: `bank * 0x1000 + (addr &
/// 0xFFF)`; HRAM: `addr - 0xFF80`; VRAM: `bank * 0x2000 + (addr & 0x1FFF)`;
/// palette RAM: the BCPS / OCPS index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mem {
    CartRam,
    Wram,
    Hram,
    Vram,
    Oam,
    Wave,
    BgPalette,
    ObjPalette,
}

/// Whether `model`'s boot ROM writes byte `offset` of `mem` before handing
/// off to a cart whose header does (`cgb_cart`) or does not ask for CGB mode,
/// `manual` if a held combination picked a CGB / AGB compatibility palette.
/// Measured by running each official boot ROM over seeded RAM and diffing:
/// every boot ROM clears VRAM; the DMG-family stack holds FFFA-FFFD; the SGB
/// header packets fill C000-C05F; the CGB/AGB boot ROM clears OAM, writes wave
/// RAM, uses WRAM bank 2 as scratch, copies the logo to FF80-FFAF, leaves its
/// stack at FFF2-FFFD (from FFEC after a manual palette) and writes all of BG
/// palette RAM, but of OBJ palette RAM only byte 0, or the two compatibility
/// palettes it loads for a DMG cart.
pub(crate) fn boot_writes(
    model: Model,
    cgb_cart: bool,
    manual: bool,
    mem: Mem,
    offset: usize,
) -> bool {
    let stack = if manual { 0x6C } else { 0x72 };
    match mem {
        Mem::CartRam => false,
        Mem::Vram | Mem::BgPalette => true,
        Mem::Oam | Mem::Wave => model.is_cgb(),
        Mem::ObjPalette => offset < if cgb_cart { 1 } else { 16 },
        Mem::Wram if model.is_cgb() => (0x2000..0x3000).contains(&offset),
        Mem::Wram => model.is_sgb() && offset < 0x60,
        Mem::Hram if model.is_cgb() => offset < 0x30 || (stack..0x7E).contains(&offset),
        Mem::Hram => (0x7A..0x7E).contains(&offset),
    }
}

/// The two streams a fill draws from. The post-boot fill advances `ram` only
/// for the bytes it writes, so a seed gives those memories one image at
/// power-on and another at the hand-off. `palette` is drawn for every palette
/// byte, kept or not (`Interconnect::fill_uninit`), so a seed gives the same
/// palette image on both paths, and running a boot ROM over it leaves what the
/// post-boot install does.
pub(crate) struct Streams {
    ram: XorShift64,
    palette: XorShift64,
}

/// The splitmix64 finaliser of `seed`.
fn splitmix64(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Tiny non-cryptographic xorshift64 PRNG. std-only; deterministic per seed.
pub(crate) struct XorShift64(u64);

impl XorShift64 {
    pub(crate) fn new(seed: u64) -> Self {
        // A zero state is a xorshift fixed point; force it non-zero.
        Self(seed | 1)
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub(crate) fn next_u8(&mut self) -> u8 {
        (self.next_u64() >> 24) as u8
    }
}

/// A probability in 1/65536ths.
type P16 = u32;
const NEVER: P16 = 0;
const ALWAYS: P16 = 1 << 16;
const HALF: P16 = 1 << 15;

/// DMG work RAM weak-cell flip rate: 3.70% of the bits in the noisy bytes.
const DMG_WEAK_FLIP: P16 = 2425;
/// CGB work RAM: 1.66% of 1-cells read 0, 0.135% of 0-cells read 1.
const CGB_FALL: P16 = 1087;
const CGB_RISE: P16 = 89;
/// AGB work RAM 1-bit density: 59.8% in the first 128 bytes of every 256,
/// 27.1% in the second.
const AGB_LOW_ROWS: P16 = 39190;
const AGB_HIGH_ROWS: P16 = 17760;
/// CGB HRAM 1-bit density: 29.9% at even addresses, 68.6% at odd.
const CGB_HRAM_EVEN: P16 = 19595;
const CGB_HRAM_ODD: P16 = 44958;
/// CGB OBJ palette RAM 1-bit density: 32.3% where address bit 1 is clear,
/// 63.3% where it is set.
const CGB_OBJP_BIT1_CLEAR: P16 = 21141;
const CGB_OBJP_BIT1_SET: P16 = 41472;

/// How one byte's cells settle at power-on: the `template` the array prefers,
/// the chance a 1-cell of it still reads 1 (`keep`) and the chance a 0-cell
/// reads 1 (`rise`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cells {
    template: u8,
    keep: P16,
    rise: P16,
}

impl Cells {
    /// No known structure: every bit a fair coin.
    const NOISE: Self = Self::biased(HALF);

    const fn biased(ones: P16) -> Self {
        Self {
            template: 0x00,
            keep: NEVER,
            rise: ones,
        }
    }

    fn draw(self, rng: &mut XorShift64) -> u8 {
        let kept = if self.template == 0 {
            0
        } else {
            self.template & bits(rng, self.keep)
        };
        let risen = if self.template == 0xFF {
            0
        } else {
            !self.template & bits(rng, self.rise)
        };
        kept | risen
    }
}

/// A byte whose bits are each 1 with probability `p`.
fn bits(rng: &mut XorShift64, p: P16) -> u8 {
    match p {
        NEVER => 0x00,
        ALWAYS.. => 0xFF,
        _ => {
            let mut out = 0;
            for half in 0..2 {
                let mut r = rng.next_u64();
                for bit in 0..4 {
                    if (r & 0xFFFF) < u64::from(p) {
                        out |= 1 << (half * 4 + bit);
                    }
                    r >>= 16;
                }
            }
            out
        }
    }
}

/// The power-on cell law of byte `offset` of `mem` on `model`. Memories with
/// no published measurement are unstructured noise.
fn cells(model: Model, mem: Mem, offset: usize) -> Cells {
    match mem {
        Mem::Wram if model == Model::Agb => agb_wram(offset),
        Mem::Wram if model.is_cgb() => cgb_wram(offset),
        Mem::Wram => dmg_wram(offset),
        Mem::Hram if model.is_cgb() => Cells::biased(if offset & 1 == 0 {
            CGB_HRAM_EVEN
        } else {
            CGB_HRAM_ODD
        }),
        // Measured on one CGB unit (OCPD read through OCPS auto-increment, 64
        // bytes): the two bytes of each colour share a density and alternate colours differ, bit 15 included.
        Mem::ObjPalette => Cells::biased(if offset & 2 == 0 {
            CGB_OBJP_BIT1_CLEAR
        } else {
            CGB_OBJP_BIT1_SET
        }),
        _ => Cells::NOISE,
    }
}

/// DMG-family work RAM (measured: WRAM $C000-$DFFF copied to cart SRAM right
/// after the boot ROM on a DMG-CPU-08 unit): 256-byte runs alternating $00/$FF from $C000, the order inverted in
/// the upper 2 KiB of each 4 KiB. Only the even bytes of $00 runs and the odd
/// bytes of $FF runs are noisy; the rest read their run's value exactly.
fn dmg_wram(offset: usize) -> Cells {
    let half_page = (offset >> 8) & 0x0F;
    let ones = (half_page & 1 == 1) != (half_page >= 8);
    let noisy = ones == (offset & 1 == 1);
    match (ones, noisy) {
        (false, false) => Cells::biased(NEVER),
        (false, true) => Cells::biased(DMG_WEAK_FLIP),
        (true, noisy) => Cells {
            template: 0xFF,
            keep: if noisy {
                ALWAYS - DMG_WEAK_FLIP
            } else {
                ALWAYS
            },
            rise: NEVER,
        },
    }
}

/// CGB work RAM (measured: the same WRAM dump on a CGB unit): in every 4 KiB bank,
/// 8-byte runs of $FF where address bits 3 and 11 agree and $00 where they
/// differ, except that the last 512 bytes of each bank invert bytes 2 and 10
/// of every 16; mostly 1-to-0 noise on top.
fn cgb_wram(offset: usize) -> Cells {
    let column = offset & 0xE00 == 0xE00 && offset & 7 == 2;
    let ones = ((offset >> 3) & 1 == (offset >> 11) & 1) != column;
    Cells {
        template: if ones { 0xFF } else { 0x00 },
        keep: ALWAYS - CGB_FALL,
        rise: CGB_RISE,
    }
}

/// AGB work RAM (measured: a WRAM dump of one AGB unit, a Game Boy Player): no
/// template; the 1-bit density depends on address bit 7 alone.
fn agb_wram(offset: usize) -> Cells {
    Cells::biased(if offset & 0x80 == 0 {
        AGB_LOW_ROWS
    } else {
        AGB_HIGH_ROWS
    })
}
