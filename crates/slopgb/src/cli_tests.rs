// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

/// Declared-flag table matching one real manifest (`msu1.wasm`'s), for tests
/// exercising the plugin-flag path without a live scan.
fn declared_msu1() -> Vec<FlagContribution> {
    vec![FlagContribution {
        name: "msu1".into(),
        arg: "dir".into(),
        help: "Load an MSU-1 streaming-audio pack from DIR".into(),
        default: "$rom_dir".into(),
    }]
}

fn declared_sf2() -> Vec<FlagContribution> {
    vec![FlagContribution {
        name: "sf2".into(),
        arg: "path".into(),
        help: "Supply the SGB N-SPC sample bank from a standard SoundFont-2 file".into(),
        default: String::new(),
    }]
}

fn parse(args: &[&str]) -> Result<ParseOutcome, String> {
    Options::parse(args.iter().map(ToString::to_string), &[])
}

fn parse_declared(args: &[&str], declared: &[FlagContribution]) -> Result<ParseOutcome, String> {
    Options::parse(args.iter().map(ToString::to_string), declared)
}

/// Parse args expected to yield a run (not help).
fn parse_run(args: &[&str]) -> Result<Options, String> {
    match parse(args)? {
        ParseOutcome::Run(opts) => Ok(opts),
        ParseOutcome::Help => panic!("unexpected help outcome for {args:?}"),
    }
}

#[test]
fn ram_init_parses_fill_and_random() {
    use slopgb_core::RamInit;
    assert_eq!(
        parse_run(&["g.gb"]).unwrap().ram_init,
        None,
        "default: none"
    );
    assert_eq!(
        parse_run(&["--ram-init", "fill:0xA5", "g.gb"])
            .unwrap()
            .ram_init,
        Some(RamInit::Fill(0xA5))
    );
    assert_eq!(
        parse_run(&["--ram-init", "fill:ff", "g.gb"])
            .unwrap()
            .ram_init,
        Some(RamInit::Fill(0xFF)),
        "bare hex byte"
    );
    assert_eq!(
        parse_run(&["--ram-init", "random:42", "g.gb"])
            .unwrap()
            .ram_init,
        Some(RamInit::Random(42))
    );
    // Bare `random` must resolve to the fixed DEFAULT_RAM_SEED, not a wildcard:
    // the documented contract (cli.rs) is cross-run reproducibility, so a
    // regression to an entropy/time seed must fail here.
    assert_eq!(
        parse_run(&["--ram-init", "random", "g.gb"])
            .unwrap()
            .ram_init,
        Some(RamInit::Random(DEFAULT_RAM_SEED))
    );
    assert_eq!(
        parse_run(&["--ram-init", "poweron", "g.gb"])
            .unwrap()
            .ram_init,
        Some(RamInit::PowerOn(slopgb_core::DEFAULT_POWER_ON_SEED))
    );
    assert_eq!(
        parse_run(&["--ram-init", "poweron:7", "g.gb"])
            .unwrap()
            .ram_init,
        Some(RamInit::PowerOn(7))
    );
    assert!(parse(&["--ram-init", "poweron:x", "g.gb"]).is_err());
    assert!(parse(&["--ram-init", "bogus", "g.gb"]).is_err());
    assert!(parse(&["--ram-init", "fill:zz", "g.gb"]).is_err());
    assert!(parse(&["--ram-init"]).is_err(), "missing value");
}

#[test]
fn effective_ram_init_cli_beats_uninited_wram_setting() {
    use slopgb_core::RamInit;
    // No CLI, setting off → default (None).
    assert_eq!(effective_ram_init(None, false), None);
    // No CLI, bgb UninitedWRAM on → the power-on model at a fresh seed.
    assert!(matches!(
        effective_ram_init(None, true),
        Some(RamInit::PowerOn(_))
    ));
    let seeds: std::collections::HashSet<_> =
        (0..4).map(|_| effective_ram_init(None, true)).collect();
    assert!(seeds.len() > 1, "a new seed per power-on");
    // An explicit --ram-init overrides the persisted toggle.
    assert_eq!(
        effective_ram_init(Some(RamInit::Fill(0)), true),
        Some(RamInit::Fill(0)),
        "CLI wins over UninitedWRAM"
    );
}

#[test]
fn parse_rom_only_defaults() {
    let opts = parse_run(&["game.gb"]).unwrap();
    assert_eq!(opts.rom, Some(PathBuf::from("game.gb")));
    assert_eq!(opts.model, None);
    assert_eq!(opts.scale, 3);
    assert!(!opts.mute);
}

#[test]
fn parse_no_rom_starts_blank() {
    // bgb starts with no ROM: a bare invocation is a valid run, not an error
    // (the CLI execution dependency is removed — a ROM loads later via the menu).
    let opts = parse_run(&[]).unwrap();
    assert_eq!(opts.rom, None);
    assert_eq!(opts.scale, 3);
    // Options without a ROM still parse — only the positional is optional.
    let opts = parse_run(&["--scale", "4", "--mute"]).unwrap();
    assert_eq!(opts.rom, None);
    assert_eq!(opts.scale, 4);
    assert!(opts.mute);
}

#[test]
fn parse_all_options() {
    let opts = parse_run(&[
        "--model", "cgb", "--scale", "5", "--mute", "--boot", "boot.bin", "x.gbc",
    ])
    .unwrap();
    assert_eq!(opts.rom, Some(PathBuf::from("x.gbc")));
    assert_eq!(opts.model, Some(Model::Cgb));
    assert_eq!(opts.scale, 5);
    assert!(opts.mute);
    assert_eq!(opts.boot, Some(PathBuf::from("boot.bin")));
}

#[test]
fn parse_boot_path_and_default() {
    // `--boot <path>` records the boot ROM; absent, it defaults to None.
    let opts = parse_run(&["--boot", "/roms/dmg_boot.bin", "game.gb"]).unwrap();
    assert_eq!(opts.boot, Some(PathBuf::from("/roms/dmg_boot.bin")));
    assert_eq!(parse_run(&["game.gb"]).unwrap().boot, None);
    // A missing value is an error (like --model/--scale).
    assert!(parse(&["--boot"]).is_err());
}

#[test]
fn parse_sgb_bios_path_and_default() {
    // `--sgb-bios <path>` records the SGB BIOS image; absent, it defaults to None.
    let opts = parse_run(&["--sgb-bios", "/roms/sgb.bin", "game.gb"]).unwrap();
    assert_eq!(opts.sgb_bios, Some(PathBuf::from("/roms/sgb.bin")));
    assert_eq!(parse_run(&["game.gb"]).unwrap().sgb_bios, None);
    // A missing value is an error (like --boot).
    assert!(parse(&["--sgb-bios"]).is_err());
}

/// The present-iff rule: `--sf2` is not a built-in flag — it is manifest-declared
/// (`sf2.wasm`) and present iff that plugin is in the scanned plugins dir. This is
/// an ACCEPTED regression for a user with a valid `<hash>.smpl` cache and no
/// plugins dir: their cache hit used to need no plugin at all
/// (`session::load_or_import_sf2`); now `--sf2` itself hard-errors with no
/// `sf2.wasm` present. Do not "fix" this back to a built-in flag — it's the locked
/// contract, not a bug.
#[test]
fn parse_sf2_is_declared_not_builtin() {
    // Empty declared table (no plugins scanned, or sf2.wasm absent): unknown
    // option, same as any other unrecognized flag.
    assert_eq!(
        parse(&["--sf2", "/roms/bank.sf2", "game.gb"]).unwrap_err(),
        "unknown option '--sf2'"
    );
    // With sf2.wasm's manifest declared: the value lands in `plugin_flags`,
    // keyed by the flag's name, not a typed `Options` field.
    let declared = declared_sf2();
    let opts = match parse_declared(&["--sf2", "/roms/bank.sf2", "game.gb"], &declared).unwrap() {
        ParseOutcome::Run(o) => o,
        ParseOutcome::Help => panic!("unexpected help"),
    };
    assert_eq!(
        opts.plugin_flags,
        vec![("sf2".to_string(), "/roms/bank.sf2".to_string())]
    );
    // A missing value is still an error.
    assert_eq!(
        parse_declared(&["--sf2"], &declared).unwrap_err(),
        "--sf2 requires a value"
    );
}

#[test]
fn parse_help_returns_outcome_instead_of_exiting() {
    assert!(matches!(parse(&["-h"]), Ok(ParseOutcome::Help)));
    assert!(matches!(parse(&["--help"]), Ok(ParseOutcome::Help)));
    // Help wins even when mixed with other (even bogus) arguments.
    assert!(matches!(parse(&["x.gb", "--help"]), Ok(ParseOutcome::Help)));
}

#[test]
fn parse_mcp_port() {
    assert_eq!(
        parse_run(&["--mcp-port", "8123", "g.gb"]).unwrap().mcp_port,
        Some(8123)
    );
    assert_eq!(parse_run(&["g.gb"]).unwrap().mcp_port, None);
    assert!(parse(&["--mcp-port"]).is_err()); // value missing
    assert!(parse(&["--mcp-port", "notaport"]).is_err());
}

#[test]
fn parse_link_protocol() {
    use crate::link::Protocol;
    assert_eq!(
        parse_run(&["--link-protocol", "bgb", "g.gb"])
            .unwrap()
            .link_protocol,
        Some(Protocol::Bgb)
    );
    assert_eq!(
        parse_run(&["--link-protocol", "SLOPGB"])
            .unwrap()
            .link_protocol,
        Some(Protocol::Slopgb)
    );
    assert_eq!(parse_run(&["g.gb"]).unwrap().link_protocol, None);
    assert!(parse(&["--link-protocol"]).is_err()); // value missing
    assert!(parse(&["--link-protocol", "vba"]).is_err());
}

#[test]
fn parse_plugins_dir() {
    use std::path::PathBuf;
    assert_eq!(
        parse_run(&["--plugins", "/opt/plugins", "g.gb"])
            .unwrap()
            .plugins_dir,
        Some(PathBuf::from("/opt/plugins"))
    );
    assert_eq!(parse_run(&["g.gb"]).unwrap().plugins_dir, None);
    assert!(parse(&["--plugins"]).is_err()); // value missing
}

#[test]
fn parse_rejects_bad_input() {
    assert!(parse(&["--model", "snes", "x.gb"]).is_err());
    assert!(parse(&["--scale", "0", "x.gb"]).is_err());
    assert!(parse(&["--scale", "huge", "x.gb"]).is_err());
    assert!(parse(&["--frobnicate", "x.gb"]).is_err());
    assert!(parse(&["a.gb", "b.gb"]).is_err());
    assert!(parse(&["--model"]).is_err()); // value missing
}

#[test]
fn parse_headless_collects_trailing_args_and_clears_rom() {
    let opts = parse_run(&["--headless", "case.slp", "game.gbc", "in.sav", "out.sav"]).unwrap();
    assert_eq!(opts.headless, Some(PathBuf::from("case.slp")));
    assert_eq!(
        opts.argv,
        vec![
            "game.gbc".to_string(),
            "in.sav".to_string(),
            "out.sav".to_string()
        ]
    );
    assert_eq!(opts.rom, None);
}

#[test]
fn parse_headless_after_bare_args_matches_headless_before() {
    // `--headless` may appear anywhere: the positional/argv decision is made
    // once, at the end of the parse loop.
    let opts = parse_run(&["game.gbc", "in.sav", "out.sav", "--headless", "case.slp"]).unwrap();
    assert_eq!(opts.headless, Some(PathBuf::from("case.slp")));
    assert_eq!(
        opts.argv,
        vec![
            "game.gbc".to_string(),
            "in.sav".to_string(),
            "out.sav".to_string()
        ]
    );
    assert_eq!(opts.rom, None);
}

#[test]
fn parse_headless_dash_reads_script_from_stdin() {
    let opts = parse_run(&["--headless", "-"]).unwrap();
    assert_eq!(opts.headless, Some(PathBuf::from("-")));
    assert!(opts.argv.is_empty());
}

#[test]
fn parse_headless_missing_value_is_an_error() {
    assert_eq!(
        parse(&["--headless"]).unwrap_err(),
        "--headless requires a script path"
    );
}

#[test]
fn parse_without_headless_keeps_today_s_rom_and_extra_argument_behaviour() {
    // One bare arg is still the ROM.
    assert_eq!(
        parse_run(&["game.gb"]).unwrap().rom,
        Some(PathBuf::from("game.gb"))
    );
    // A second bare arg is still the same error, byte-identical text.
    assert_eq!(
        parse(&["a.gb", "b.gb"]).unwrap_err(),
        "unexpected extra argument 'b.gb'"
    );
}

#[test]
fn parse_argv_and_headless_default_empty_and_none() {
    let opts = parse_run(&["game.gb"]).unwrap();
    assert_eq!(opts.headless, None);
    assert!(opts.argv.is_empty());
}

#[test]
fn usage_documents_headless() {
    assert!(usage(&[]).contains("--headless"));
}

#[test]
fn parse_model_accepts_every_variant() {
    for (s, m) in [
        ("dmg", Model::Dmg),
        ("dmg0", Model::Dmg0),
        ("mgb", Model::Mgb),
        ("sgb", Model::Sgb),
        ("sgb2", Model::Sgb2),
        ("cgb", Model::Cgb),
        ("cgbe", Model::CgbE),
        ("agb", Model::Agb),
    ] {
        assert_eq!(parse_model(s).unwrap(), m);
    }
}

/// The present-iff rule: a plugin-contributed flag exists only while its plugin
/// is present in the resolved plugins dir. With an empty declared table (no
/// plugins dir, or the plugin absent from it), `--msu1` is a hard `unknown option`
/// error — never a soft warning, and never silently accepted.
#[test]
fn undeclared_plugin_flag_is_a_hard_unknown_option_error() {
    assert_eq!(
        parse(&["--msu1", "/roms", "game.gb"]).unwrap_err(),
        "unknown option '--msu1'"
    );
}

#[test]
fn declared_plugin_flag_parses_into_plugin_flags() {
    let declared = declared_msu1();
    let opts = match parse_declared(&["--msu1", "/roms/pack", "game.gb"], &declared).unwrap() {
        ParseOutcome::Run(o) => o,
        ParseOutcome::Help => panic!("unexpected help"),
    };
    assert_eq!(opts.rom, Some(PathBuf::from("game.gb")));
    assert_eq!(
        opts.plugin_flags,
        vec![("msu1".to_string(), "/roms/pack".to_string())]
    );
    // A missing value is still an error, same as a built-in flag.
    assert_eq!(
        parse_declared(&["--msu1"], &declared).unwrap_err(),
        "--msu1 requires a value"
    );
}

#[test]
fn declared_flag_with_arg_none_needs_no_value() {
    let declared = vec![FlagContribution {
        name: "verbose-chip".into(),
        arg: "none".into(),
        help: "h".into(),
        default: String::new(),
    }];
    let opts = match parse_declared(&["--verbose-chip", "game.gb"], &declared).unwrap() {
        ParseOutcome::Run(o) => o,
        ParseOutcome::Help => panic!("unexpected help"),
    };
    assert_eq!(opts.rom, Some(PathBuf::from("game.gb")));
    assert_eq!(
        opts.plugin_flags,
        vec![("verbose-chip".to_string(), String::new())]
    );
}

/// `--help` splices in declared plugin flags' help lines and omits them when
/// the table is empty — the built-in text otherwise stays byte-identical.
#[test]
fn help_includes_declared_flags_and_excludes_them_when_empty() {
    let bare = usage(&[]);
    assert!(!bare.contains("--msu1"));
    assert!(!bare.contains("--sf2"));
    // The built-in OPTIONS/KEYS text survives untouched around the splice
    // point (where --sf2/--msu1 used to be hardcoded).
    assert!(bare.contains("--plugins <DIR>"));
    // The exact 4-space `OPTIONS`-column indent survives the head/tail splice
    // (regression check: a stray `"\` continuation on `USAGE_TAIL` once ate it).
    assert!(bare.contains("\n    --ram-init <SPEC>"));

    let declared = declared_msu1();
    let with_msu1 = usage(&declared);
    assert!(with_msu1.contains("--msu1 <DIR>"));
    assert!(with_msu1.contains("Load an MSU-1 streaming-audio pack from DIR"));
    // Still doesn't invent a flag that wasn't declared.
    assert!(!with_msu1.contains("--sf2"));
}

#[test]
fn parse_camera_image_and_device() {
    let opts = parse_run(&[
        "cam.gb",
        "--camera-image",
        "/pics/me.pgm",
        "--camera-device",
        "/dev/video0",
    ])
    .unwrap();
    assert_eq!(opts.camera_image, Some(PathBuf::from("/pics/me.pgm")));
    assert_eq!(opts.camera_device, Some(PathBuf::from("/dev/video0")));
    let opts = parse_run(&["cam.gb"]).unwrap();
    assert_eq!((opts.camera_image, opts.camera_device), (None, None));
    assert!(parse(&["--camera-image"]).is_err());
    assert!(parse(&["--camera-device"]).is_err());
}

#[test]
fn printer_flag_takes_an_optional_folder() {
    assert_eq!(parse_run(&["g.gb"]).unwrap().printer, None, "default: off");
    let bare = parse_run(&["--printer", "g.gb"]).unwrap();
    assert_eq!(bare.printer, Some(None), "bare: the saved/default folder");
    assert_eq!(
        bare.rom,
        Some(PathBuf::from("g.gb")),
        "the ROM is not eaten"
    );
    assert_eq!(
        parse_run(&["--printer=/tmp/prints"]).unwrap().printer,
        Some(Some(PathBuf::from("/tmp/prints")))
    );
    assert!(parse_run(&["--printer="]).is_err(), "an empty folder");
    assert!(parse_run(&["--printers"]).is_err(), "not a prefix match");
    assert!(usage(&[]).contains("--printer[=DIR]"));
}

#[test]
fn cgb_palette_parses_a_direction_and_an_optional_button() {
    use slopgb_core::Button::{A, B, Left, Up};
    assert!(
        parse_run(&["g.gb"]).unwrap().cgb_palette.is_empty(),
        "default: automatic"
    );
    assert_eq!(
        parse_run(&["--cgb-palette", "up", "g.gb"])
            .unwrap()
            .cgb_palette,
        [Up]
    );
    assert_eq!(
        parse_run(&["--cgb-palette", "Left+B", "g.gb"])
            .unwrap()
            .cgb_palette,
        [Left, B]
    );
    assert_eq!(
        parse_run(&["--cgb-palette", "up+a"]).unwrap().cgb_palette,
        [Up, A]
    );
    for bad in ["a", "up+start", "up+a+b", "north", "", "up+"] {
        assert!(
            parse_run(&["--cgb-palette", bad]).is_err(),
            "'{bad}' is not one of the twelve combinations"
        );
    }
    assert!(parse_run(&["--cgb-palette"]).is_err(), "needs a value");
}
