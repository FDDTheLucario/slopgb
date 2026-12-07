// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! gambatte suite harness (`gambatte/`, 3524 ROMs).
//!
//! Protocol per `gambatte/game-boy-test-roms-howto.md` and the upstream
//! reference checker `test/testrunner.cpp` of pokemon-speedrunning/
//! gambatte-core @ d819bad196 (the exact revision the howto cites; the
//! original sinamas/gambatte repository has been emptied upstream):
//!
//! * **Run length**: every ROM runs ~15 LCD frames from power-on with no
//!   completion signal — 15 × 70224 = 1 053 360 T-cycles (~252 ms). The
//!   harness runs to that exact dot count, then one further frame: the
//!   testrunner's `while (samplesLeft >= 0)` loop performs `biosLength +
//!   15 + 1` one-frame iterations (post-boot start ⇒ 16), and both its
//!   frame buffer and its audio buffer are evaluated after that final
//!   iteration. `GameBoy::cycles()` counts normal-speed dots (2 per
//!   M-cycle in CGB double speed), so the dot target measures LCD frames
//!   correctly for the `_ds` ROMs that switch speed themselves.
//! * **Models** (ARCHITECTURE.md §CGB revision policy): `dmg08` tags and
//!   `_dmg08.png` references run on [`Model::Dmg`]; `cgb04c` and
//!   `_cgb04c.png` on [`Model::Cgb`] (which models exactly that CGB-CPU-04
//!   / CPU CGB C silicon). The testrunner's AGB leg reuses the CGB
//!   expectations under a literal `FIXME: Actual AGB results` comment and
//!   the only AGB-specific references are the 17 `_gba.png` screenshots —
//!   no verified AGB expectation exists, so no [`Model::Agb`] cases are
//!   produced and `_gba.png` files are ignored.
//! * **Expectations**: `_out<HEX>` compares the top 8 pixel rows against
//!   hex glyphs ([`check_hex_screen`]); `_outaudio0`/`_outaudio1` expect
//!   the final frame's *raw* (pre-resample, pre-high-pass) audio samples
//!   to be all-identical / not ([`check_audio`], the testrunner's
//!   raw-stream sample-equality semantics); otherwise a sibling reference
//!   PNG is compared via
//!   [`harness::expect_frame_png`]. An `x` prefix on a tag or PNG suffix
//!   (`xout…`, `_xdmg08.png`, `_xcgb.png`) marks the expectation
//!   unverified-on-hardware: the testrunner's substring searches can never
//!   match it, so that side is never run (the other side still is).
//! * **Bare PNGs** (`<stem>.png`, 57 files): used as the reference for the
//!   model implied by the ROM extension (`.gb` → Dmg, `.gbc` → Cgb) when
//!   that side has no tagged PNG. 14 ROMs have both `<stem>.png` and
//!   `<stem>_dmg08.png`; the tagged reference wins there and the bare file
//!   goes unused, exactly like in the upstream testrunner (which never
//!   opens bare PNGs at all).
//! * **DMG palette kernels** (12 ROMs): eight `_dmg08.png` and four bare
//!   PNGs are not what a DMG shows. These ROMs plan no matrix case; the
//!   evidence is at the lists in [`dmg_palette`].
//!   One bare picture is superseded by a tagged capture of the same kernel
//!   and is no reference ([`SUPERSEDED_BARE_PNG`]).
//! * **`_dmg08_cgb_blank`** (2 halt ROMs): no `_out` tag and no PNG — the
//!   name documents that the ROM prints no result on either model (it
//!   halts forever). Run on both models expecting the top tile row — the
//!   print area — to be all white ([`check_blank`]); the rest of the
//!   screen shows boot-ROM VRAM leftovers on hardware.
//!
//! Result keys are `gambatte/<rel> [Model]`; the known-failure baseline
//! lives in `baselines/gambatte.txt` (one key per line, `#` comments).

use std::path::{Path, PathBuf};

use slopgb_core::{CYCLES_PER_FRAME, GameBoy, Model, SCREEN_W};

use crate::common::{self, framecmp, framecmp::CgbColorMap};
use crate::harness::{self, CaseResult};

/// The howto's exit condition: 15 LCD frames = 1 053 360 T-cycles.
const RUN_DOTS: u64 = 15 * CYCLES_PER_FRAME as u64;

/// Known-failure baseline (see `harness::assert_against_baseline`).
const BASELINE_TXT: &str = include_str!("baselines/gambatte.txt");

// ---------------------------------------------------------------------------
// filename-tag parsing (mirrors testrunner.cpp `main` + `evaluateStrTestResults`)
// ---------------------------------------------------------------------------

/// One side's machine-checkable expectation from the filename tags.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StrExpect {
    /// `_out<HEX>`: the screen's top tile row shows these hex digits.
    Hex(String),
    /// `_outaudio<0|1>`: expect silence (`false`) or sound (`true`).
    Audio(bool),
}

/// Decode the text following an `_out` marker, mirroring
/// `evaluateStrTestResults`: a literal `audio0`/`audio1` prefix is an audio
/// expectation; otherwise the maximal leading run of hex digits is the
/// expected screen value (the testrunner's `tileFromChar` stops at the
/// first non-hex character). An empty run means no expectation.
fn decode_out(rest: &str) -> Option<StrExpect> {
    if rest.starts_with("audio0") {
        return Some(StrExpect::Audio(false));
    }
    if rest.starts_with("audio1") {
        return Some(StrExpect::Audio(true));
    }
    let hex: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
    (!hex.is_empty()).then_some(StrExpect::Hex(hex))
}

/// Mirror of the testrunner `main` loop's outstr selection: returns the
/// `(dmg, cgb)` string expectations for a filename stem.
///
/// * `dmg08_cgb04c_out…` → the same expectation on both models;
/// * else `dmg08_out…` → DMG side, plus a CGB side iff `cgb04c_out…` is
///   also present;
/// * else a bare `_out…` → CGB side only (this is how `_cgb04c_out…`-only
///   names are matched; an `x` prefix breaks all of these searches, which
///   is exactly how unverified sides are skipped upstream).
fn str_expectations(stem: &str) -> (Option<StrExpect>, Option<StrExpect>) {
    if let Some(i) = stem.find("dmg08_cgb04c_out") {
        let e = decode_out(&stem[i + "dmg08_cgb04c_out".len()..]);
        return (e.clone(), e);
    }
    if let Some(i) = stem.find("dmg08_out") {
        let dmg = decode_out(&stem[i + "dmg08_out".len()..]);
        let cgb = stem
            .find("cgb04c_out")
            .and_then(|j| decode_out(&stem[j + "cgb04c_out".len()..]));
        return (dmg, cgb);
    }
    if let Some(i) = stem.find("_out") {
        return (None, decode_out(&stem[i + "_out".len()..]));
    }
    (None, None)
}

// ---------------------------------------------------------------------------
// per-ROM case planning (string tags + reference PNGs + blank tag)
// ---------------------------------------------------------------------------

/// The verdict procedure for one (ROM × model) case.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Check {
    Hex(String),
    Audio(bool),
    /// Reference PNG `<stem><suffix>.png` next to the ROM.
    Png(&'static str),
    Blank,
}

/// Reference-PNG suffixes for the (dmg, cgb) sides. `png_exists` is given
/// the suffix (`""` for the bare `<stem>.png`).
///
/// The testrunner first tries `<stem>_dmg08_cgb04c.png` for *both* models,
/// then `_cgb04c.png` / `_dmg08.png` per side; v7.0 ships no
/// `_dmg08_cgb04c.png` (the inventory pin would catch one appearing). The
/// bare `<stem>.png` fallback keyed on the ROM extension is this
/// collection's convention for the 57 untagged screenshots (the upstream
/// runner ignores them; the howto says they "match the test rom's file
/// name").
fn png_refs(
    ext: &str,
    png_exists: impl Fn(&str) -> bool,
) -> (Option<&'static str>, Option<&'static str>) {
    if png_exists("_dmg08_cgb04c") {
        return (Some("_dmg08_cgb04c"), Some("_dmg08_cgb04c"));
    }
    let dmg = if png_exists("_dmg08") {
        Some("_dmg08")
    } else {
        (ext == "gb" && png_exists("")).then_some("")
    };
    let cgb = if png_exists("_cgb04c") {
        Some("_cgb04c")
    } else {
        (ext == "gbc" && png_exists("")).then_some("")
    };
    (dmg, cgb)
}

/// Checks for the (Dmg, Cgb) sides of one ROM; `None` = that side never
/// runs. No ROM in v7.0 carries both a string tag and a PNG for the same
/// side (verified during planning; the testrunner would run both) — the
/// string tag takes precedence here.
fn plan_rom(
    stem: &str,
    ext: &str,
    png_exists: impl Fn(&str) -> bool,
) -> (Option<Check>, Option<Check>) {
    let (str_dmg, str_cgb) = str_expectations(stem);
    let (png_dmg, png_cgb) = png_refs(ext, png_exists);
    // The two halt ROMs named `…_dmg08_cgb_blank` document an all-white
    // screen on both models and ship neither an _out tag nor a PNG.
    let blank = stem.ends_with("dmg08_cgb_blank");
    let side = |s: Option<StrExpect>, p: Option<&'static str>| {
        s.map(|e| match e {
            StrExpect::Hex(h) => Check::Hex(h),
            StrExpect::Audio(a) => Check::Audio(a),
        })
        .or(p.map(Check::Png))
        .or(blank.then_some(Check::Blank))
    };
    (side(str_dmg, png_dmg), side(str_cgb, png_cgb))
}

/// `plan_rom` driven by the filesystem next to `rom_path`.
fn plan_rom_on_disk(rom_path: &Path) -> (Option<Check>, Option<Check>) {
    let stem = rom_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let ext = rom_path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let dir = rom_path.parent().unwrap_or(Path::new(""));
    plan_rom(stem, ext, |suffix| {
        dir.join(format!("{stem}{suffix}.png")).is_file()
    })
}

// ---------------------------------------------------------------------------
// hex-screen comparator (mirrors testrunner.cpp `tileFromChar` /
// `tilesAreEqual` / `frameBufferMatchesOut`)
// ---------------------------------------------------------------------------

/// The 0-F hex glyph bitmaps the result value is rendered with, one byte
/// per row, bit 7 = leftmost pixel, 1 = ink (black), 0 = background
/// (white).
///
/// Provenance: transcribed from the `tiles` array in `tileFromChar`,
/// test/testrunner.cpp lines 65-220 of pokemon-speedrunning/gambatte-core
/// @ d819bad196 (`_` = 0xF8F8F8 background, `O` = 0x000000 ink).
const GLYPHS: [[u8; 8]; 16] = [
    [0x00, 0x7F, 0x41, 0x41, 0x41, 0x41, 0x41, 0x7F], // 0
    [0x00, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08], // 1
    [0x00, 0x7F, 0x01, 0x01, 0x7F, 0x40, 0x40, 0x7F], // 2
    [0x00, 0x7F, 0x01, 0x01, 0x3F, 0x01, 0x01, 0x7F], // 3
    [0x00, 0x41, 0x41, 0x41, 0x7F, 0x01, 0x01, 0x01], // 4
    [0x00, 0x7F, 0x40, 0x40, 0x7E, 0x01, 0x01, 0x7E], // 5
    [0x00, 0x7F, 0x40, 0x40, 0x7F, 0x41, 0x41, 0x7F], // 6
    [0x00, 0x7F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10], // 7
    [0x00, 0x3E, 0x41, 0x41, 0x3E, 0x41, 0x41, 0x3E], // 8
    [0x00, 0x7F, 0x41, 0x41, 0x7F, 0x01, 0x01, 0x7F], // 9
    [0x00, 0x08, 0x22, 0x41, 0x7F, 0x41, 0x41, 0x41], // A
    [0x00, 0x7E, 0x41, 0x41, 0x7E, 0x41, 0x41, 0x7E], // B
    [0x00, 0x3E, 0x41, 0x40, 0x40, 0x40, 0x41, 0x3E], // C
    [0x00, 0x7E, 0x41, 0x41, 0x41, 0x41, 0x41, 0x7E], // D
    [0x00, 0x7F, 0x40, 0x40, 0x7F, 0x40, 0x40, 0x7F], // E
    [0x00, 0x7F, 0x40, 0x40, 0x7F, 0x40, 0x40, 0x40], // F
];

/// Re-encode one emulator pixel the way the testrunner sees its own frame
/// buffer, then apply the 0xF8F8F8 mask `tilesAreEqual` compares under.
///
/// CGB frames go through gambatte's CGB-to-RGB conversion first
/// ([`framecmp::gambatte_rgb`], the lut built in `runTestRom`). DMG frames
/// already use the FF/AA/55/00 greys the testrunner's `setDmgPaletteColor`
/// calls configure; the mask drops their low bits (and any X byte), so no
/// separate 24-bit truncation is needed.
fn masked_pixel(px: u32, cgb: bool) -> u32 {
    let v = if cgb { framecmp::gambatte_rgb(px) } else { px };
    v & 0x00F8_F8F8
}

const WHITE: u32 = 0x00F8_F8F8;

/// The masked 8×8 tile at glyph slot `i` (columns `i*8..i*8+8` of the top
/// 8 pixel rows — `frameBufferMatchesOut` walks `framebuf + i * 8`).
fn screen_tile(frame: &[u32], i: usize, cgb: bool) -> [u32; 64] {
    let mut tile = [0u32; 64];
    for y in 0..8 {
        for x in 0..8 {
            tile[y * 8 + x] = masked_pixel(frame[y * SCREEN_W + i * 8 + x], cgb);
        }
    }
    tile
}

fn glyph_pixel(glyph: &[u8; 8], y: usize, x: usize) -> u32 {
    if glyph[y] & (0x80 >> x) != 0 {
        0
    } else {
        WHITE
    }
}

/// `frameBufferMatchesOut`: every digit of `hex` must appear as its glyph
/// in the corresponding top-row tile slot. Failure reports what the screen
/// actually shows (via [`read_hex_screen`]) for triage.
fn check_hex_screen(frame: &[u32], hex: &str, cgb: bool) -> Result<(), String> {
    debug_assert!(hex.len() <= SCREEN_W / 8, "hex value wider than the screen");
    for (i, c) in hex.chars().enumerate() {
        let glyph = &GLYPHS[usize::from(hex_val(c))];
        let tile = screen_tile(frame, i, cgb);
        for y in 0..8 {
            for x in 0..8 {
                if tile[y * 8 + x] != glyph_pixel(glyph, y, x) {
                    return Err(format!(
                        "hex screen mismatch: want \"{hex}\", screen shows \"{}\" \
                         (first diff in digit {i} '{c}' at pixel ({},{y}))",
                        read_hex_screen(frame, cgb),
                        i * 8 + x,
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Numeric value of a hex digit character (caller guarantees validity).
fn hex_val(c: char) -> u8 {
    c.to_digit(16).expect("hex digit") as u8
}

/// Diagnostic only: OCR the top tile row back into hex digits. Unmatched
/// tiles become `?`; trailing all-background tiles are trimmed.
fn read_hex_screen(frame: &[u32], cgb: bool) -> String {
    let mut out = String::new();
    for i in 0..SCREEN_W / 8 {
        let tile = screen_tile(frame, i, cgb);
        let glyph_of = |g: &[u8; 8]| (0..64).all(|p| tile[p] == glyph_pixel(g, p / 8, p % 8));
        match GLYPHS.iter().position(glyph_of) {
            Some(v) => out.push(char::from_digit(v as u32, 16).unwrap().to_ascii_uppercase()),
            None if tile.iter().all(|&p| p == WHITE) => out.push(' '),
            None => out.push('?'),
        }
    }
    out.trim_end().to_string()
}

// ---------------------------------------------------------------------------
// audio + blank comparators
// ---------------------------------------------------------------------------

/// Audio verdict over the final frame's *raw* samples
/// ([`GameBoy::drain_audio_raw`]: the per-dot mixer output, before the
/// box-average resampler and high-pass filter), mirroring the testrunner's
/// `std::count(audiobuf, audiobuf + samples_per_frame, audiobuf[0]) ==
/// samples_per_frame` silence test on gambatte's own raw stream: silence ⇔
/// every sample is bit-identical to the first (an empty capture would be a
/// harness bug, not silence). The filtered [`GameBoy::drain_audio`] stream
/// must not be judged instead: its decaying high-pass tail reads a silent
/// DC level as "sound" (false `_outaudio0` fail) and its filter can
/// flatten genuinely varying output (false `_outaudio1` pass).
fn check_audio(samples: &[(f32, f32)], expect_sound: bool) -> Result<(), String> {
    let Some(&first) = samples.first() else {
        return Err("no audio samples captured in the final frame".into());
    };
    let bits = |(l, r): (f32, f32)| (l.to_bits(), r.to_bits());
    let has_sound = samples.iter().any(|&s| bits(s) != bits(first));
    match (expect_sound, has_sound) {
        (true, false) => Err(format!(
            "expected sound, got constant output over {} samples",
            samples.len()
        )),
        (false, true) => Err(format!(
            "expected silence, got varying output over {} samples",
            samples.len()
        )),
        _ => Ok(()),
    }
}

/// Blank verdict for the `_dmg08_cgb_blank` ROMs (two `halt/` tests that
/// sleep forever): "blank" names the *result*, not the panel — the ROM
/// never reaches its print routine, so the top tile row where every
/// gambatte test renders its hex digits stays empty. The rest of the
/// screen is not white on hardware: these ROMs never touch VRAM, so the
/// LCD keeps showing the boot ROM's leftover logo (see
/// `Interconnect::install_boot_logo_vram`). Under the testrunner's
/// 0xF8F8F8 mask, masked-white identifies exactly DMG shade 0 (0xFFFFFF)
/// and CGB color (31,31,31) on both color maps, so one mask check covers
/// both models.
fn check_blank(frame: &[u32]) -> Result<(), String> {
    let print_area = &frame[..8 * SCREEN_W];
    let non_white = print_area.iter().filter(|&&px| px & WHITE != WHITE).count();
    if non_white == 0 {
        Ok(())
    } else {
        Err(format!(
            "{non_white} non-white pixel(s) in the top tile row, want no printed result"
        ))
    }
}

// ---------------------------------------------------------------------------
// case runner
// ---------------------------------------------------------------------------

/// Advance to an absolute dot (normal-speed T-cycle) position;
/// instruction-granular, so the target is overshot by at most one
/// instruction — irrelevant for these static end-state screens.
fn run_to_dot(gb: &mut GameBoy, dot: u64) {
    while gb.cycles() < dot {
        gb.step();
    }
}

/// OBJ palette RAM of the unit gambatte's CGB references are defined on:
/// `cgbObjpDump` (`libgambatte/src/initstate.cpp`), read after boot through
/// FF6B by hwtests `cgb_objp_dumper.asm`. gambatte starts every CGB run from
/// these bytes and its reference PNGs are its own frames, so a ROM that shows
/// an OBJ colour it never wrote shows them: `scx_during_m3_spx2*` want
/// `#21926C` at x = 0, bytes 4-5 (`$4261`) through gambatte's colour
/// conversion.
const REFERENCE_OBJ_PALETTE_RAM: [u8; 64] = [
    0x00, 0x00, 0xF2, 0xAB, 0x61, 0xC2, 0xD9, 0xBA, 0x88, 0x6E, 0xDD, 0x63, 0x28, 0x27, 0xFB, 0x9F,
    0x35, 0x42, 0xD6, 0xD4, 0x50, 0x48, 0x57, 0x5E, 0x23, 0x3E, 0x3D, 0xCA, 0x71, 0x21, 0x37, 0xC0,
    0xC6, 0xB3, 0xFB, 0xF9, 0x08, 0x00, 0x8D, 0x29, 0xA3, 0x20, 0xDB, 0x87, 0x62, 0x05, 0x5D, 0xD4,
    0x0E, 0x08, 0xFE, 0xAF, 0x20, 0x02, 0xD7, 0xFF, 0x07, 0x6A, 0x55, 0xEC, 0x83, 0x40, 0x0B, 0x77,
];

/// Build the suite's machine. A CGB-flagged cart on CGB starts on the
/// reference unit's OBJ palette RAM instead of the power-on model's draw for
/// another unit (docs/hardware-state/power-on-ram.md): power-on palette cells
/// are per unit, and the references show this one's. OCPS ends at the boot
/// ROM's `$81`. A DMG-flagged cart cannot show them (the boot ROM loaded its
/// two OBJ palettes).
fn boot_on_reference_unit(rom: &[u8], model: Model) -> GameBoy {
    let mut gb = harness::boot(rom, model);
    if model.is_cgb() && rom[0x143] & 0x80 != 0 {
        gb.debug_write(0xFF6A, 0x80);
        for byte in REFERENCE_OBJ_PALETTE_RAM {
            gb.debug_write(0xFF6B, byte);
        }
        gb.debug_write(0xFF6A, 0x81);
        assert_eq!(
            gb.cgb_palette_ram().1,
            &REFERENCE_OBJ_PALETTE_RAM,
            "OBJ palette install dropped a write"
        );
    }
    gb
}

fn run_case(rom: &[u8], model: Model, check: &Check, rom_path: &Path) -> Result<(), String> {
    let mut gb = boot_on_reference_unit(rom, model);
    // 15 frames per the howto, then the testrunner's final loop iteration
    // (one more frame) whose frame/audio buffers are what gets evaluated.
    run_to_dot(&mut gb, RUN_DOTS);
    match check {
        Check::Audio(expect_sound) => {
            let mut samples = Vec::new();
            gb.drain_audio_raw(&mut samples); // discard frames 1..=15
            samples.clear();
            run_to_dot(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
            gb.drain_audio_raw(&mut samples);
            check_audio(&samples, *expect_sound)
        }
        check => {
            run_to_dot(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
            match check {
                Check::Hex(hex) => check_hex_screen(gb.frame(), hex, model.is_cgb()),
                Check::Png(suffix) => {
                    let stem = rom_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let png = rom_path
                        .parent()
                        .unwrap_or(Path::new(""))
                        .join(format!("{stem}{suffix}.png"));
                    // DMG references are common-palette greys (identity);
                    // CGB references are rendered through gambatte's
                    // CGB-to-RGB conversion (howto §Screenshot Colors).
                    let map = if model.is_cgb() {
                        CgbColorMap::Gambatte
                    } else {
                        CgbColorMap::Identity
                    };
                    harness::expect_frame_png(&gb, &png, map)
                }
                Check::Blank => check_blank(gb.frame()),
                Check::Audio(_) => unreachable!("handled above"),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// suite walk + inventory
// ---------------------------------------------------------------------------

/// Every ROM under `gambatte/`, sorted (collect_roms order).
fn suite_roms(root: &Path) -> Vec<PathBuf> {
    let dir = root.join("gambatte");
    let mut roms = Vec::new();
    common::collect_roms(&dir, true, &mut roms)
        .unwrap_or_else(|e| panic!("cannot enumerate ROMs under {}: {e}", dir.display()));
    assert!(
        !roms.is_empty(),
        "gambatte/ exists but contains no ROMs — corrupt checkout?"
    );
    roms
}

/// Bare `<stem>.png` pictures that are not references: each is superseded by
/// a tagged capture of the same kernel that this harness runs.
///
/// `old/offset_3/scx_during_m3_ds_3.png` is a 2007 drawing (svn r6, "Add
/// hwtests"): alone among the directory's `_ds` pictures it carries GIMP's
/// 72.009 dpi tag, and its white is #FFFFFF painted over a gambatte
/// screenshot whose #F8F8F8 survives on two pixels of line 0. No upstream
/// runner has ever opened it (`testrunner.cpp` reads only `_dmg08` / `_cgb`
/// tagged PNGs, from its first PNG-reading revision, svn r246, on). That
/// same r246 ("tons of re (cgb _and_ dmg)", 2011-07-23) moved the directory
/// to `old/` and added `scx_0360c0/`, the same seven handlers rung for rung
/// (SCX 3 at `$1000`, `$60` at `$101E + n`, `$C0` at `$106A - n`) over tiles
/// that show the pixel grid, with `_cgb.png` references — `_cgb04c.png`
/// since "hwtests: indicate cgb revision tested" (2015-03-23). Mapped onto
/// the old ROM's two tiles, those captures equal the old pictures on six
/// rungs and differ from this one on lines 1-143, x 141-143: it draws the
/// tile grid three pixels left, where the `_cgb04c` capture has it on the
/// 8-pixel grid. `scx_0360c0/scx_during_m3_ds_3` [Cgb] passes.
const SUPERSEDED_BARE_PNG: &[&str] =
    &["gambatte/scx_during_m3/old/offset_3/scx_during_m3_ds_3.gbc"];

/// The planned (model, check) cases of one ROM.
fn rom_cases(rom_path: &Path) -> Vec<(Model, Check)> {
    if dmg_palette::judged_apart(rom_path) {
        return Vec::new();
    }
    let (mut dmg, mut cgb) = plan_rom_on_disk(rom_path);
    if SUPERSEDED_BARE_PNG
        .iter()
        .any(|rel| rom_path.ends_with(rel))
    {
        dmg = dmg.filter(|c| *c != Check::Png(""));
        cgb = cgb.filter(|c| *c != Check::Png(""));
    }
    let mut cases = Vec::new();
    if let Some(check) = dmg {
        cases.push((Model::Dmg, check));
    }
    if let Some(check) = cgb {
        cases.push((Model::Cgb, check));
    }
    cases
}

pub fn inventory() -> (Vec<String>, Vec<String>) {
    let Some(root) = common::gbtr_root() else {
        return (Vec::new(), Vec::new());
    };
    let mut claimed = Vec::new();
    let mut exempted = Vec::new();
    for rom_path in suite_roms(&root) {
        let rel = harness::rel_unix(&root, &rom_path);
        if rom_cases(&rom_path).is_empty() {
            exempted.push(rel);
        } else {
            claimed.push(rel);
        }
    }
    (claimed, exempted)
}

/// The 51 ROMs that produce no machine-checkable case, by category. The
/// howto defines exactly three verdict mechanisms (audio tag, hex tag,
/// reference PNG); these ROMs have none, or only `x`-marked (unverified)
/// ones the upstream testrunner never runs either, or only a bare picture
/// that a tagged capture supersedes ([`SUPERSEDED_BARE_PNG`]). The twelve of
/// [`dmg_palette`] are exempt on top of these.
const EXEMPT: &[&str] = &[
    // Fully x-marked PNG references (unverified `_xcgb.png` only).
    "gambatte/bgtiledata/bgtiledata_spx08_ds_1.gbc",
    "gambatte/bgtiledata/bgtiledata_spx08_ds_2.gbc",
    // Root-level dumper / manual-inspection ROMs: they render or store
    // hardware state for a human (or write SRAM) and ship no expectation.
    "gambatte/cgb_bgp_dumper.gbc",
    "gambatte/cgb_objp_dumper.gbc",
    "gambatte/fexx_ffxx_dumper.gbc",
    "gambatte/fexx_read_reset_set_dumper.gbc",
    "gambatte/ioregs_reset_dumper.gbc",
    "gambatte/jpadirq_1.gbc",
    "gambatte/jpadirq_2.gbc",
    // Fully x-marked string tag (`_xout0`, no other expectation).
    "gambatte/m0enable/lycdisable_ff45_ds_2_xout0.gbc",
    // OAM/VRAM dumper ROMs: dump DMA results to the screen for manual
    // comparison; no expectation files exist.
    "gambatte/oamdma/oamdma_src80_oambusy_dumper_1.gbc",
    "gambatte/oamdma/oamdma_srcC0_oambusy_dumper_1.gbc",
    "gambatte/oamdma/oamdmasrc8000_gdmasrcC000_2xgdmalen09_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrc8000_gdmasrcC000_2xgdmalen09_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen04_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen04_oamdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen13_oamdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrc0000_gdmalen13_vramdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_2xgdmalen09_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_2xgdmalen09_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen09_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen09_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_2.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_ds_2.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_oamdumper_ds_3.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_vramdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC000_gdmalen13_vramdumper_ds_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC0F0_gdmalen13_oamdumper_1.gbc",
    "gambatte/oamdma/oamdmasrcC000_gdmasrcC0F0_gdmalen13_vramdumper_1.gbc",
    // Its only picture is superseded (`SUPERSEDED_BARE_PNG`).
    "gambatte/scx_during_m3/old/offset_3/scx_during_m3_ds_3.gbc",
    // Fully x-marked audio tag on both sides (`_dmg08_cgb_xoutaudio1`).
    "gambatte/sound/ch1_duty0_to_duty3_pos3_1_dmg08_cgb_xoutaudio1.gbc",
    // Manual sprite-inspection ROMs: no tag, no reference image.
    "gambatte/sprites/11spritesPrLine_10xposA8.gbc",
    "gambatte/sprites/late_disable_group_image_1.gb",
    "gambatte/sprites/late_disable_group_image_2.gb",
    "gambatte/sprites/late_disable_group_image_3.gb",
    "gambatte/sprites/late_disable_group_image_4.gb",
    "gambatte/sprites/late_disable_group_image_5.gb",
    "gambatte/sprites/late_disable_group_image_6.gb",
    "gambatte/sprites/late_disable_group_image_7.gb",
    "gambatte/sprites/late_disable_group_image_8.gb",
    "gambatte/sprites/late_disable_group_image_9.gb",
    "gambatte/sprites/late_disable_scx5_1.gb",
    "gambatte/sprites/late_disable_scx5_2.gb",
    "gambatte/sprites/late_disable_sp00x18_1.gb",
    "gambatte/sprites/late_disable_sp00x18_2.gb",
    // Fully x-marked string tag (`_dmg08_xout0`, no CGB expectation).
    "gambatte/sprites/sprite_late_enable_spx19_2_dmg08_xout0.gb",
    // More root-level dumpers.
    "gambatte/sram.gbc",
    "gambatte/vram_dumper.gbc",
    "gambatte/wram_dumper.gbc",
];

// ---------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------

// The twelve DMG palette ROMs `rom_cases` plans no case for, and their tests.
mod dmg_palette;

// ---- pinned-behavior tests relocated to child modules (pure code motion) ----
mod agreement;
mod eager_web;
mod misc;
mod oam_vram;
mod plan;
mod plan_pin;
mod reference_unit;
mod verdict;
mod window;

#[test]
fn gambatte_matrix() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr("gambatte", "game-boy-test-roms collection not present");
        return;
    };
    let roms: Vec<_> = suite_roms(&root)
        .into_iter()
        .filter(|p| !rom_cases(p).is_empty()) // exempt; pinned by gambatte_inventory_is_exact
        .collect();
    let full = roms.len();
    // `SLOPGB_GBTR_FILTER=<substring>` narrows the run to matching paths — a
    // developer loop over one family instead of the whole 5259-case matrix. The
    // count pin below is skipped when it is set, so a filtered run can never be
    // mistaken for a clean matrix.
    let filter = std::env::var("SLOPGB_GBTR_FILTER").ok();
    let roms: Vec<_> = match &filter {
        Some(f) => roms
            .into_iter()
            .filter(|p| harness::rel_unix(&root, p).contains(f.as_str()))
            .collect(),
        None => roms,
    };
    let results = harness::run_cases_parallel(&roms, |rom_path| {
        let rel = harness::rel_unix(&root, rom_path);
        let rom =
            std::fs::read(rom_path).unwrap_or_else(|e| panic!("read {}: {e}", rom_path.display()));
        rom_cases(rom_path)
            .into_iter()
            .map(|(model, check)| CaseResult {
                key: harness::case_key(&rel, model),
                result: harness::catch_case(|| run_case(&rom, model, &check, rom_path)),
            })
            .collect()
    });
    if let Some(f) = &filter {
        println!(
            "gambatte: FILTERED to {f:?} — {}/{full} roms, count pin skipped",
            roms.len()
        );
    } else {
        // Routing pin: 5259 cases = 4674 hex + 361 png + 220 audio + 4 blank
        // over 3461 claimed ROMs (see module docs for the per-rule census).
        assert_eq!(results.len(), 5259, "case-matrix drift");
    }
    let passed = results.iter().filter(|c| c.result.is_ok()).count();
    println!("gambatte: {passed}/{} cases pass", results.len());
    harness::assert_against_baseline("gambatte", &results, &harness::parse_baseline(BASELINE_TXT));
}

/// The pixel-reference pin for the render-reclock rows.
fn assert_pixel_leg_eager(root: &Path, rel: &str, model: Model) {
    assert_pixel_leg(root, rel, model, harness::boot, "eager");
}

/// Shared body of the render-reclock pixel pins: boot via `boot`, render the
/// suite's evaluated frame, and assert it matches the sibling reference PNG.
fn assert_pixel_leg(
    root: &Path,
    rel: &str,
    model: Model,
    boot: fn(&[u8], Model) -> GameBoy,
    clock: &str,
) {
    let path = root.join(rel);
    let rom = std::fs::read(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
    let mut gb = boot(&rom, model);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let (png, map) = if rel.starts_with("mealybug-tearoom-tests/") {
        // Mealybug protocol: run to LD B,B then one settled frame; Identity map.
        harness::run_until_breakpoint(&mut gb, common::TIMEOUT_TCYCLES)
            .unwrap_or_else(|e| panic!("{rel} [{model:?}] no breakpoint: {e}"));
        harness::run_for_frames(&mut gb, 1);
        let suffix = if model.is_cgb() {
            "_cgb_c"
        } else {
            "_dmg_blob"
        };
        (
            path.with_file_name(format!("{stem}{suffix}.png")),
            CgbColorMap::Identity,
        )
    } else {
        // Gambatte protocol: 15-frame warmup + 1 evaluated frame; Png ref via
        // `plan_rom_on_disk`; DMG Identity, CGB Gambatte colour map.
        run_to_dot(&mut gb, RUN_DOTS + u64::from(CYCLES_PER_FRAME));
        let (dmg, cgb) = plan_rom_on_disk(&path);
        let Some(Check::Png(suffix)) = (if model.is_cgb() { cgb } else { dmg }) else {
            panic!("{rel} [{model:?}] is not a Png-reference leg");
        };
        let map = if model.is_cgb() {
            CgbColorMap::Gambatte
        } else {
            CgbColorMap::Identity
        };
        (
            path.parent()
                .unwrap_or(Path::new(""))
                .join(format!("{stem}{suffix}.png")),
            map,
        )
    };
    harness::expect_frame_png(&gb, &png, map)
        .unwrap_or_else(|e| panic!("{rel} [{model:?}] {clock} render: {e}"));
}

/// Self-verifying inventory: claimed ∩ exempted = ∅ and claimed ∪ exempted
/// covers the on-disk ROM set exactly, with the exemptions pinned to the
/// documented lists: [`EXEMPT`] and the twelve of [`dmg_palette`].
#[test]
fn gambatte_inventory_is_exact() {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(
            "gambatte_inventory_is_exact",
            "game-boy-test-roms collection not present",
        );
        return;
    };
    let (claimed, exempted) = inventory();
    let mut on_disk: Vec<String> = suite_roms(&root)
        .iter()
        .map(|p| harness::rel_unix(&root, p))
        .collect();
    on_disk.sort();
    let mut union: Vec<String> = claimed.iter().chain(&exempted).cloned().collect();
    union.sort();
    assert_eq!(union, on_disk, "claimed ∪ exempted ≠ on-disk ROM set");
    assert!(
        claimed.iter().all(|c| !exempted.contains(c)),
        "claimed ∩ exempted ≠ ∅"
    );
    let mut exempted_sorted = exempted.clone();
    exempted_sorted.sort();
    let mut expected: Vec<&str> = EXEMPT.to_vec();
    expected.extend(dmg_palette::NO_BLEND_PIXEL);
    expected.extend(dmg_palette::CGB_PICTURE);
    expected.sort_unstable();
    assert_eq!(
        exempted_sorted, expected,
        "exempt set drifted from the documented list"
    );
    assert_eq!(claimed.len(), 3461, "claimed-ROM count drift");
    assert_eq!(on_disk.len(), 3524, "gambatte suite ROM count drift");
}

// --- pure-function unit tests --------------------------------------------

/// Table-driven check of the tag parser against real v7.0 stems covering
/// every pattern: both-model hex, split hex, single-side hex, the bare
/// `_out` CGB-only branch, audio on each side, x-marked sides, the `cgb`
/// (not `cgb04c`) decoy tag, `_ds` infixes, long/lowercase hex values and
/// no-tag stems.
#[test]
fn gambatte_str_expectation_parser() {
    use StrExpect::{Audio, Hex};
    let hex = |s: &str| Some(Hex(s.into()));
    #[rustfmt::skip]
    let table: &[(&str, Option<StrExpect>, Option<StrExpect>)] = &[
        // dmg08_cgb04c_out<V>: same value both models
        ("lcdcenable_lyc0irq_1_dmg08_cgb04c_out2", hex("2"), hex("2")),
        ("scx_m3_extend_1_dmg08_cgb04c_out3", hex("3"), hex("3")),
        ("ifandie_ei_halt_sra_dmg08_cgb04c_out0A", hex("0A"), hex("0A")),
        ("lyc153int_m2irq_late_retrigger_2_dmg08_cgb04c_out0", hex("0"), hex("0")),
        ("oamdma_src0000_busyrst0002_dmg08_cgb04c_outFF8DFA9E", hex("FF8DFA9E"), hex("FF8DFA9E")),
        // dmg08_out<V1>_cgb04c_out<V2>: split values
        ("late_m0int_halt_m0stat_scx3_1b_dmg08_out0_cgb04c_out2", hex("0"), hex("2")),
        ("preread_2_dmg08_out3_cgb04c_out0", hex("3"), hex("0")),
        ("tc00_irq_late_retrigger_2_dmg08_outE4_cgb04c_outE0", hex("E4"), hex("E0")),
        ("oamdma_src8000_busypush8001_dmg08_out55761234_cgb04c_out00761234", hex("55761234"), hex("00761234")),
        // dmg08_out<V>: DMG only
        ("start_inc_1_dmg08_outAB", hex("AB"), None),
        ("m2disable_dmg08_cgb_dmg08_out0", hex("0"), None),
        ("oamdma_srcF000_busyreadC000_dmg08_out6_cgb_xoutblank", hex("6"), None),
        ("m2int_wxA6_oambusyread_3_dmg08_out5_cgb_xout1", hex("5"), None),
        // cgb04c_out<V> alone: matched through the bare `_out` branch,
        // CGB only (exactly like the testrunner)
        ("hdma_late_enable_lcdoffset3_1_cgb04c_out1", None, hex("1")),
        ("cgbpal_m3start_ds_1_cgb04c_out1", None, hex("1")),
        ("hdma_vs_m0_scx2_cgb04c_out0183", None, hex("0183")),
        // x-marked side is dead, the other still parses
        ("postread_scx3_2_dmg08_xout1_cgb04c_out0", None, hex("0")),
        ("sprite_late_enable_spx19_2_dmg08_xout0", None, None),
        ("lycdisable_ff45_ds_2_xout0", None, None),
        // audio tags
        ("ch1_duty0_pattern_pos0_dmg08_cgb04c_outaudio0", Some(Audio(false)), Some(Audio(false))),
        ("ch1_duty0_pattern_pos7_dmg08_cgb04c_outaudio1", Some(Audio(true)), Some(Audio(true))),
        ("ch1_init_reset_sweep_counter_timing_11_dmg08_outaudio0_cgb_xoutaudio1lowpitch", Some(Audio(false)), None),
        ("ch1_init_reset_sweep_counter_timing_8_dmg08_outaudio1_cgb_xoutaudio1lowpitch", Some(Audio(true)), None),
        ("ch1_init_reset_sweep_counter_timing_2_dmg08_xoutaudio1lowpitch_cgb04c_outaudio1", None, Some(Audio(true))),
        ("ch1_duty0_to_duty3_pos3_1_dmg08_cgb_xoutaudio1", None, None),
        ("ch1_init_pos_1_dmg08_outaudio0_cgb04c_outaudio1", Some(Audio(false)), Some(Audio(true))),
        ("ch1_init_pos_4_dmg08_outaudio1_cgb04c_outaudio0", Some(Audio(true)), Some(Audio(false))),
        // long + lowercase hex values
        ("disable_display_regs_2_dmg08_cgb04c_out66e06666006666666666", hex("66e06666006666666666"), hex("66e06666006666666666")),
        ("disable_display_regs_3_dmg08_cgb04c_out91e06666006666666666", hex("91e06666006666666666"), hex("91e06666006666666666")),
        // no tags at all
        ("ime_noie_nolcdirq_readstat_dmg08_cgb_blank", None, None),
        ("vram_dumper", None, None),
        ("late_wx_ds_1", None, None),
    ];
    for (stem, dmg, cgb) in table {
        assert_eq!(
            &str_expectations(stem),
            &(dmg.clone(), cgb.clone()),
            "stem: {stem}"
        );
    }
}

#[test]
fn gambatte_png_ref_resolution() {
    // Tagged references win; the bare PNG only backs the extension's model.
    let set = |suffixes: &'static [&'static str]| move |s: &str| suffixes.contains(&s);
    assert_eq!(png_refs("gb", set(&["_dmg08"])), (Some("_dmg08"), None));
    assert_eq!(png_refs("gbc", set(&["_cgb04c"])), (None, Some("_cgb04c")));
    assert_eq!(
        png_refs("gbc", set(&["_dmg08", "_cgb04c"])),
        (Some("_dmg08"), Some("_cgb04c"))
    );
    // Bare fallback by extension (scx_during_m3/old, window/on_screen…).
    assert_eq!(png_refs("gb", set(&[""])), (Some(""), None));
    assert_eq!(png_refs("gbc", set(&[""])), (None, Some("")));
    // dmgpalette_during_m3_1.gb: bare + _dmg08 → tagged wins, bare unused.
    assert_eq!(png_refs("gb", set(&["", "_dmg08"])), (Some("_dmg08"), None));
    // x-marked PNGs are never offered by the caller (they fail is_file
    // lookups for the verified suffixes), so nothing resolves.
    assert_eq!(png_refs("gbc", set(&["_xcgb"])), (None, None));
    // The testrunner's combined reference applies to both sides.
    assert_eq!(
        png_refs("gb", set(&["_dmg08_cgb04c"])),
        (Some("_dmg08_cgb04c"), Some("_dmg08_cgb04c"))
    );
}

#[test]
fn gambatte_plan_combines_tags_pngs_and_blank() {
    let none = |_: &str| false;
    assert_eq!(
        plan_rom("foo_dmg08_out1_cgb04c_outaudio0", "gbc", none),
        (Some(Check::Hex("1".into())), Some(Check::Audio(false)))
    );
    assert_eq!(
        plan_rom("late_wx_ds_1", "gbc", |s: &str| s.is_empty()),
        (None, Some(Check::Png("")))
    );
    assert_eq!(
        plan_rom("ime_noie_nolcdirq_readstat_dmg08_cgb_blank", "gb", none),
        (Some(Check::Blank), Some(Check::Blank))
    );
    assert_eq!(plan_rom("vram_dumper", "gbc", none), (None, None));
}

/// Render `hex` into a synthetic frame through the vendored glyph table
/// with the given ink/background colors.
#[cfg(test)]
fn synthetic_hex_frame(hex: &str, ink: u32, background: u32) -> Vec<u32> {
    let mut frame = vec![background; slopgb_core::SCREEN_PIXELS];
    for (i, c) in hex.chars().enumerate() {
        let glyph = &GLYPHS[usize::from(hex_val(c))];
        for y in 0..8 {
            for x in 0..8 {
                if glyph[y] & (0x80 >> x) != 0 {
                    frame[y * SCREEN_W + i * 8 + x] = ink;
                }
            }
        }
    }
    frame
}

#[test]
fn gambatte_hex_screen_dmg_roundtrip() {
    // DMG palette: FF/AA/55/00 greys, identity mapping + 0xF8F8F8 mask.
    let frame = synthetic_hex_frame("0123456789ABCDEF", 0x0000_0000, 0x00FF_FFFF);
    check_hex_screen(&frame, "0123456789ABCDEF", false).unwrap();
    // Lowercase expectation digits map to the same glyphs.
    check_hex_screen(&frame, "0123456789abcdef", false).unwrap();
    assert_eq!(read_hex_screen(&frame, false), "0123456789ABCDEF");
    // A prefix of the digits is also accepted — extra screen content to
    // the right is never inspected (frameBufferMatchesOut stops at the
    // expectation's end).
    check_hex_screen(&frame, "012", false).unwrap();
    // Wrong digit somewhere → mismatch naming the offending digit.
    let err = check_hex_screen(&frame, "1123", false).unwrap_err();
    assert!(err.contains("want \"1123\""), "{err}");
    assert!(err.contains("screen shows \"0123456789ABCDEF\""), "{err}");
    // A mid-grey pixel inside a glyph cell fails even though it is neither
    // ink nor background (mask keeps 0xA8A8A8 distinct from both).
    let mut grey = frame.clone();
    grey[SCREEN_W + 1] = 0x00AA_AAAA;
    assert!(check_hex_screen(&grey, "0", false).is_err());
}

#[test]
fn gambatte_hex_screen_cgb_uses_gambatte_color_space() {
    // Core CGB pixels: (31,31,31) → 0xFFFFFF, (0,0,0) → 0. Through the
    // testrunner's gbcToRgb32 + 0xF8F8F8 mask they become the tile table's
    // 0xF8F8F8 / 0x000000 exactly.
    let frame = synthetic_hex_frame("9A", 0x0000_0000, 0x00FF_FFFF);
    check_hex_screen(&frame, "9A", true).unwrap();
    assert_eq!(read_hex_screen(&frame, true), "9A");
    // Near-black (0,0,1) (core pixel 0x000008) masks to black in gambatte
    // color space — gbcToRgb32 maps it to 0x000205 — but NOT under the
    // identity (DMG) mapping. Mirrors the testrunner exactly.
    let near_black = synthetic_hex_frame("7", 0x0000_0008, 0x00FF_FFFF);
    check_hex_screen(&near_black, "7", true).unwrap();
    assert!(check_hex_screen(&near_black, "7", false).is_err());
    // Near-white below (31,31,31) is not background in either space.
    let near_white = synthetic_hex_frame("7", 0x0000_0000, 0x00FF_FFF7);
    assert!(check_hex_screen(&near_white, "7", true).is_err());
}

#[test]
fn gambatte_audio_verdicts() {
    let silent = vec![(0.25f32, -0.5f32); 100];
    check_audio(&silent, false).unwrap();
    assert!(check_audio(&silent, true).is_err());
    let mut varying = silent.clone();
    varying[57].0 += 0.01;
    check_audio(&varying, true).unwrap();
    assert!(check_audio(&varying, false).is_err());
    // An empty capture is a harness failure, never a silence verdict.
    assert!(check_audio(&[], false).is_err());
    assert!(check_audio(&[], true).is_err());
}

#[test]
fn gambatte_blank_verdict() {
    // DMG white (FFFFFF) and CGB white (F8F8F8 after the gambatte map,
    // FFFFFF raw) are both masked-white; any other shade in the top tile
    // row (the print area) fails. Pixels below the print area are
    // ignored: hardware shows the boot ROM's leftover VRAM there.
    let white = vec![0x00FF_FFFFu32; slopgb_core::SCREEN_PIXELS];
    check_blank(&white).unwrap();
    let mut speck = white.clone();
    speck[3] = 0x00AA_AAAA;
    let err = check_blank(&speck).unwrap_err();
    assert!(err.contains("1 non-white"), "{err}");
    // Non-white outside the print area is fine (boot logo leftovers).
    let mut logo = white.clone();
    logo[70 * SCREEN_W + 4] = 0x0000_0000;
    check_blank(&logo).unwrap();
}
