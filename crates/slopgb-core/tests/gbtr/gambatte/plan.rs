// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Which check each model's side of a ROM gets, from the file names alone
//! (the howto's "Game Boy Devices" and "Test Success/Failure" sections; the
//! name grammar and its counts in
//! `docs/rederivation/gambatte-suite-harness.md`, "Specification").

use super::*;

/// One side's verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Check {
    /// `out<hex>`: the top tile row prints these digits ([`check_hex_screen`]).
    Hex(String),
    /// The reference picture `<stem><suffix>.png` beside the ROM.
    Png(&'static str),
    /// `outaudio1` (true) or `outaudio0` (false).
    Audio(bool),
    /// `blank`: the ROM never prints ([`check_blank`]).
    Blank,
}

/// A ROM's `(dmg, cgb)` checks; `None` runs no case on that model.
pub(super) type Plan = (Option<Check>, Option<Check>);

/// What a result word in a name says.
enum Said {
    /// A value to judge.
    Value(Check),
    /// `blank`: no print, on every model named.
    Blank,
    /// `x`-marked: a result no side is judged on.
    XMarked,
}

/// A result word: `out<hex>`, `outaudio0`, `outaudio1`, `blank`, or any word
/// starting `xout`.
fn result_word(word: &str) -> Option<Said> {
    if word == "blank" {
        return Some(Said::Blank);
    }
    if word.starts_with("xout") {
        return Some(Said::XMarked);
    }
    let value = word.strip_prefix("out")?;
    Some(Said::Value(match value {
        "audio0" => Check::Audio(false),
        "audio1" => Check::Audio(true),
        _ if !value.is_empty() && value.chars().all(|c| c.is_ascii_hexdigit()) => {
            Check::Hex(value.to_owned())
        }
        _ => return None,
    }))
}

/// The `(dmg, cgb)` checks a name's words state. A result word applies to
/// the model words since the previous result word: `dmg08` (DMG), `cgb04c`
/// (CPU CGB C) and `cgb` (a CGB of no named revision, claimed only by
/// `blank`).
fn name_checks(stem: &str) -> Plan {
    let (mut dmg, mut cgb) = (None, None);
    let (mut dmg08, mut cgb04c, mut cgb_any) = (false, false, false);
    for word in stem.split('_') {
        match word {
            "dmg08" => dmg08 = true,
            "cgb04c" => cgb04c = true,
            "cgb" => cgb_any = true,
            _ => {
                let Some(said) = result_word(word) else {
                    continue;
                };
                match said {
                    Said::Value(check) => {
                        if dmg08 {
                            dmg = Some(check.clone());
                        }
                        if cgb04c {
                            cgb = Some(check);
                        }
                    }
                    Said::Blank => {
                        if dmg08 {
                            dmg = Some(Check::Blank);
                        }
                        if cgb04c || cgb_any {
                            cgb = Some(Check::Blank);
                        }
                    }
                    Said::XMarked => {}
                }
                (dmg08, cgb04c, cgb_any) = (false, false, false);
            }
        }
    }
    (dmg, cgb)
}

/// The `(dmg, cgb)` reference pictures: `<stem>_dmg08.png`,
/// `<stem>_cgb04c.png`, and a bare `<stem>.png` for the model the extension
/// names (`gb` DMG, `gbc` CGB) when that side has no tagged picture. No
/// other suffix (`_xdmg08`, `_xcgb`, `_gba`) is a reference.
fn png_checks(ext: &str, exists: impl Fn(&str) -> bool) -> Plan {
    let tagged = |suffix: &'static str| exists(suffix).then_some(Check::Png(suffix));
    let (mut dmg, mut cgb) = (tagged("_dmg08"), tagged("_cgb04c"));
    let bare_side = if ext == "gb" { &mut dmg } else { &mut cgb };
    if bare_side.is_none() && exists("") {
        *bare_side = Some(Check::Png(""));
    }
    (dmg, cgb)
}

/// A side takes its name's result, else its picture. No v7.0 ROM has both
/// a result word and a picture.
fn plan_rom(stem: &str, ext: &str, exists: impl Fn(&str) -> bool) -> Plan {
    let (name_dmg, name_cgb) = name_checks(stem);
    let (png_dmg, png_cgb) = png_checks(ext, exists);
    (name_dmg.or(png_dmg), name_cgb.or(png_cgb))
}

/// [`plan_rom`] for a ROM on disk, its pictures looked up beside it.
pub(super) fn plan_rom_on_disk(rom_path: &Path) -> Plan {
    let stem = rom_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let ext = rom_path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let dir = rom_path.parent().unwrap_or(Path::new(""));
    plan_rom(stem, ext, |suffix| {
        dir.join(format!("{stem}{suffix}.png")).is_file()
    })
}

/// A name's grammar words: model words kept, values abstracted, other words
/// dropped.
fn name_shape(stem: &str) -> String {
    let words: Vec<&str> = stem
        .split('_')
        .filter_map(|word| match (word, result_word(word)) {
            ("dmg08" | "cgb04c" | "cgb", _) => Some(word),
            (_, Some(Said::Value(Check::Hex(_)))) => Some("out<hex>"),
            (_, Some(Said::Value(Check::Audio(_)))) => Some("outaudio<n>"),
            (_, Some(Said::Blank)) => Some("blank"),
            (_, Some(Said::XMarked)) => Some("xout…"),
            _ => None,
        })
        .collect();
    words.join("_")
}

/// The ROMs of the suite on disk, or `None` without the bundle.
fn suite_on_disk(test: &str) -> Option<Vec<PathBuf>> {
    let Some(root) = common::gbtr_root() else {
        common::skip_or_fail_gbtr(test, "game-boy-test-roms collection not present");
        return None;
    };
    Some(suite_roms(&root))
}

/// Every name shape of v7.0 with its ROM count, and what an example of it
/// plans. A shape the table lacks, or a count that moves, fails.
#[test]
fn each_name_shape_plans_its_sides() {
    let hex = |v: &str| Some(Check::Hex(v.into()));
    let audio = |sound| Some(Check::Audio(sound));
    let blank = Some(Check::Blank);
    #[rustfmt::skip]
    let shapes: [(&str, usize, &str, Plan); 18] = [
        ("cgb04c_out<hex>", 1425, "m2_late_m1disable_ly0_ds_2_cgb04c_out0", (None, hex("0"))),
        ("dmg08_cgb04c_out<hex>", 1207, "tc00_late_tc01_8_dmg08_cgb04c_outFF", (hex("FF"), hex("FF"))),
        ("dmg08_out<hex>_cgb04c_out<hex>", 390, "late_wy_10to0_ly1_2_dmg08_out3_cgb04c_out0", (hex("3"), hex("0"))),
        ("dmg08_cgb04c_outaudio<n>", 65, "ch1_init_pos_6_dmg08_cgb04c_outaudio0", (audio(false), audio(false))),
        ("dmg08_out<hex>", 49, "tc00_start_3_dmg08_outF0", (hex("F0"), None)),
        ("cgb04c_outaudio<n>", 42, "ch1_duty0_pos6_to_pos7_timing_ds_2_cgb04c_outaudio1", (None, audio(true))),
        ("dmg08_outaudio<n>_cgb04c_outaudio<n>", 22, "ch2_init_reset_length_counter_timing_7_dmg08_outaudio0_cgb04c_outaudio1", (audio(false), audio(true))),
        ("dmg08_out<hex>_cgb_xout…", 4, "m2int_wxA6_oambusyread_3_dmg08_out5_cgb_xout1", (hex("5"), None)),
        ("dmg08_cgb_blank", 2, "ime_noie_nolcdirq_readstat_dmg08_cgb_blank", (blank.clone(), blank)),
        ("dmg08_outaudio<n>_cgb_xout…", 2, "ch1_init_reset_sweep_counter_timing_11_dmg08_outaudio0_cgb_xoutaudio1lowpitch", (audio(false), None)),
        ("dmg08_xout…_cgb04c_outaudio<n>", 2, "ch1_init_reset_sweep_counter_timing_2_dmg08_xoutaudio1lowpitch_cgb04c_outaudio1", (None, audio(true))),
        ("dmg08_cgb_dmg08_out<hex>", 1, "m2disable_dmg08_cgb_dmg08_out0", (hex("0"), None)),
        ("dmg08_xout…_cgb04c_out<hex>", 1, "postread_scx3_2_dmg08_xout1_cgb04c_out0", (None, hex("0"))),
        ("dmg08_cgb_xout…", 1, "ch1_duty0_to_duty3_pos3_1_dmg08_cgb_xoutaudio1", (None, None)),
        ("dmg08_xout…", 1, "sprite_late_enable_spx19_2_dmg08_xout0", (None, None)),
        ("xout…", 1, "lycdisable_ff45_ds_2_xout0", (None, None)),
        ("cgb", 2, "cgb_objp_dumper", (None, None)),
        ("", 307, "late_wx_ds_1", (None, None)),
    ];
    for (shape, _, example, plan) in &shapes {
        assert_eq!(name_shape(example), *shape, "{example}");
        assert_eq!(name_checks(example), *plan, "{example}");
    }
    let Some(roms) = suite_on_disk("each_name_shape_plans_its_sides") else {
        return;
    };
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for rom in &roms {
        let stem = rom.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        *counts.entry(name_shape(stem)).or_default() += 1;
    }
    let want: std::collections::BTreeMap<String, usize> = shapes
        .iter()
        .map(|(s, n, ..)| ((*s).to_owned(), *n))
        .collect();
    assert_eq!(counts, want, "name shapes of v7.0 moved");
}

/// Every picture shape of the 309 ROMs whose names carry no result word: the
/// extension and the picture suffixes beside the ROM, with ROM counts and
/// what each plans.
#[test]
fn each_picture_shape_plans_its_sides() {
    let png = |suffix| Some(Check::Png(suffix));
    #[rustfmt::skip]
    let shapes: [(&str, &[&str], usize, Plan); 13] = [
        ("gbc", &["_dmg08", "_cgb04c"], 112, (png("_dmg08"), png("_cgb04c"))),
        ("gbc", &["_cgb04c"], 84, (None, png("_cgb04c"))),
        ("gbc", &[], 32, (None, None)),
        ("gbc", &[""], 25, (None, png(""))),
        ("gb", &[""], 14, (png(""), None)),
        ("gb", &["", "_dmg08", "_gba"], 13, (png("_dmg08"), None)),
        ("gb", &[], 13, (None, None)),
        ("gb", &["", "_gba"], 4, (png(""), None)),
        ("gbc", &["_dmg08", "_xcgb"], 4, (png("_dmg08"), None)),
        ("gb", &["_dmg08"], 3, (png("_dmg08"), None)),
        ("gbc", &["_cgb04c", "_xdmg08"], 2, (None, png("_cgb04c"))),
        ("gbc", &["_xcgb"], 2, (None, None)),
        ("gb", &["", "_dmg08"], 1, (png("_dmg08"), None)),
    ];
    for (ext, present, _, plan) in &shapes {
        let planned = plan_rom("no_result_word", ext, |s| present.contains(&s));
        assert_eq!(planned, *plan, "{ext} {present:?}");
    }
    let Some(roms) = suite_on_disk("each_picture_shape_plans_its_sides") else {
        return;
    };
    let suffixes = ["", "_dmg08", "_cgb04c", "_xdmg08", "_xcgb", "_gba"];
    let mut counts = std::collections::BTreeMap::<(String, Vec<&str>), usize>::new();
    for rom in &roms {
        let stem = rom.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem.split('_').any(|word| result_word(word).is_some()) {
            continue;
        }
        let ext = rom.extension().and_then(|s| s.to_str()).unwrap_or("");
        let present = suffixes
            .iter()
            .copied()
            .filter(|s| rom.with_file_name(format!("{stem}{s}.png")).is_file())
            .collect();
        *counts.entry((ext.to_owned(), present)).or_default() += 1;
    }
    let want: std::collections::BTreeMap<(String, Vec<&str>), usize> = shapes
        .iter()
        .map(|(ext, present, n, ..)| (((*ext).to_owned(), present.to_vec()), *n))
        .collect();
    assert_eq!(counts, want, "picture shapes of v7.0 moved");
}
