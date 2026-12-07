// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Command-line parsing for the slopgb frontend. Kept pure (no I/O, no exit)
//! so [`Options::parse`] is unit-testable; `main` prints the help / errors.
//!
//! Plugin-contributed flags (declared in a coprocessor's manifest — see
//! `slopgb_plugin_host::FlagContribution`) are threaded in as `declared`
//! rather than hardcoded here: a flag exists **iff** its plugin is present in
//! the resolved plugins dir (present-iff rule), so the same `--foo` can be a
//! hard `unknown option` error on one run and a valid flag on the next,
//! depending only on what's in the plugins dir. `main` builds `declared` by
//! pre-scanning the plugins dir before this parse (see `app_boot`).

use std::path::PathBuf;

use slopgb_core::{Button, Model, RamInit};
use slopgb_plugin_host::FlagContribution;

const USAGE_HEAD: &str = "\
slopgb — Game Boy / Game Boy Color emulator

USAGE:
    slopgb [rom.gb|.gbc] [OPTIONS] | --headless <script.slp> [ARGS...]

Launched without a ROM, slopgb opens to a blank LCD (like bgb); load a ROM
later by dropping a file on the window or via the right-click Load ROM... menu.

OPTIONS:
    --model <MODEL>   Hardware model: dmg, dmg0, mgb, sgb, sgb2, cgb, cgbe, agb
                      (default: auto-detect from the ROM header)
    --scale <N>       Initial window scale factor, 1-16 (default: 3)
    --mute            Disable audio output
    --boot <PATH>     Execute a boot ROM from power-on (logo + chime); 256 B for
                      DMG/MGB/SGB, 2304 B for CGB/AGB. Also via SLOPGB_BOOT=<path>
    --sgb-bios <PATH> Your own SGB cartridge SNES-side ROM image (SGB models
                      only). Feeds the SGB audio driver; the Nintendo border and
                      title palette are NOT extracted from the image — the
                      default border stands. Also via SLOPGB_SGB_BIOS
    --mcp-port <N>    Host an MCP server on 127.0.0.1:<N> so an LLM agent can
                      drive the debugger (disassemble/peek/cdl/vram/breakpoint/
                      registers/expr). Also via SLOPGB_MCP_PORT=<N>
    --plugins <DIR>   Load every *.wasm plugin in <DIR>. Tier-1 introspection
                      plugins run in the per-frame pump; the SGB coprocessor
                      (spc700.wasm + w65c816.wasm, plus optional snes-ppu.wasm
                      and msu1.wasm) auto-loads from here on SGB models. Plugin
                      manifests also contribute the flags listed below — each
                      exists only while its plugin is in the dir. See
                      docs/ui-state/plugin-api.md. Also via SLOPGB_PLUGINS_DIR
    --camera-image <PATH>
                      Game Boy Camera: what the sensor sees, from a PGM/PPM/BMP
                      still (also the fallback for --camera-device)
    --camera-device <PATH>
                      Game Boy Camera: a live USB camera, e.g. /dev/video0
                      (Linux) or the camera's name (Windows, macOS). Both
                      override the right-click Camera menu choice
    --printer[=DIR]   Attach the virtual Game Boy Printer to the link port;
                      each printout is saved as a PNG in DIR (default: the
                      folder last chosen in Link -> Attach printer..., else
                      <config dir>/prints)
    --headless <PATH> Run a slopscript (.slp) case non-interactively (no
                      window); trailing arguments land in the script's argv.
                      `-` reads the script from stdin. Exit 0 = every check
                      held, 1 = a check/assert failed, 2 = a script or I/O error
";

// No `"\` opening continuation here (unlike `USAGE_HEAD`): that continuation
// trims ALL leading whitespace off the line right after it, and this tail's
// very first line legitimately needs its 4-space `OPTIONS` indent kept.
const USAGE_TAIL: &str = "    --link-protocol <P>
                      Serial link wire protocol: slopgb (default, links with
                      slopgb) or bgb (BGB link protocol 1.4, links with BGB).
                      Overrides the Link menu's saved choice for this run.
                      Also via SLOPGB_LINK_PROTOCOL
    --ram-init <SPEC> Power-on RAM: poweron[:seed] the patterns measured on
                      real hardware (default, fixed seed); fill:HH one byte
                      everywhere (fill:00 zeroes); random[:seed] unstructured
                      noise. A .sav still overrides cart SRAM.
    --cgb-palette <KEYS>
                      Colour a DMG game on a CGB/AGB as if KEYS were held
                      through the boot logo: up, down, left or right, alone or
                      with +a or +b (one of the boot ROM's twelve manual
                      palettes). Default: the boot ROM's automatic choice
    -h, --help        Print this help

KEYS (Game Boy buttons are rebindable — Options -> Joypad; defaults shown):
    Z = A        X = B        Enter = Start    RShift = Select
    Arrow keys = D-pad        Tab (hold) = turbo    [ / ] (hold) = rapid A/B
    P = pause    R = reset    T = theme    Esc = debugger    F9 = break/resume
    Backspace (hold) = rewind (needs Options -> Rewind enabled; off by default)
    F2 = debugger    F3 = VRAM viewer    F4 = I/O map  (bgb-style debug windows)

When the debugger window is focused its keys follow bgb: F2 toggle breakpoint,
F3 step over, F4 run to cursor, F6 jump to cursor, F7 trace (step), F8 step out,
Ctrl+G go to, F5/F10 open the VRAM viewer / I/O map. Right-click a debugger pane
for its context menu.

A ROM file dropped onto the window is loaded in place of the current one.
Set SLOPGB_OPEN_TOOLS=debugger,vram,iomap to open debug windows at startup.
Serial link cable: open the game-window right-click Link menu (Listen / Connect,
BGB protocol), or set SLOPGB_LINK_LISTEN=1 / SLOPGB_LINK_CONNECT=host:port to
link at startup.
";

/// The full `--help` text: the built-in `OPTIONS` block plus whatever the
/// current plugins dir's manifests declared (`declared`, in scan order),
/// spliced in where the flags they replaced (`--sf2` / `--msu1`) used to be
/// documented. With no plugins scanned, byte-identical to the old fixed
/// `USAGE` constant.
pub(crate) fn usage(declared: &[FlagContribution]) -> String {
    let mut extra = String::new();
    for f in declared {
        extra.push_str(&flag_usage_block(f));
    }
    format!("{USAGE_HEAD}{extra}{USAGE_TAIL}")
}

/// Column the right (help) side of an `OPTIONS` row starts at — 4-space
/// indent + an 18-wide left field, matching the hand-formatted built-ins.
const HELP_COLUMN: usize = 22;
/// Wrapped-help content width (so the full line stays close to the built-ins'
/// ~80-column wrap).
const HELP_WIDTH: usize = 80 - HELP_COLUMN;

/// Format one declared flag as an `OPTIONS` row: `--name <ARG>` (or bare
/// `--name` for `arg == "none"`, matching `--mute`) in the left column, its
/// help word-wrapped into the right column at [`HELP_COLUMN`].
fn flag_usage_block(f: &FlagContribution) -> String {
    let left = if f.arg == "none" || f.arg.is_empty() {
        format!("    --{}", f.name)
    } else {
        format!("    --{} <{}>", f.name, f.arg.to_ascii_uppercase())
    };
    let pad = " ".repeat(HELP_COLUMN.saturating_sub(left.len()).max(1));
    let mut out = String::new();
    let lines = wrap_help(&f.help, HELP_WIDTH);
    if lines.is_empty() {
        out.push_str(&left);
        out.push('\n');
        return out;
    }
    for (i, line) in lines.iter().enumerate() {
        if i == 0 {
            out.push_str(&left);
            out.push_str(&pad);
        } else {
            out.push_str(&" ".repeat(HELP_COLUMN));
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Greedy word-wrap of `text` into lines at most `width` columns wide.
fn wrap_help(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[derive(Debug)]
pub(crate) struct Options {
    /// ROM to load at startup, or `None` to boot to a blank LCD (bgb-style) and
    /// load one later via drag-drop / the Load ROM... menu.
    pub(crate) rom: Option<PathBuf>,
    pub(crate) model: Option<Model>,
    pub(crate) scale: u32,
    pub(crate) mute: bool,
    /// Optional boot ROM to execute from power-on (bgb's boot ROM: logo + chime).
    /// `--boot <path>`; falls back to the `SLOPGB_BOOT` env var (resolved in
    /// `main`). `None` = the direct post-boot install (default).
    pub(crate) boot: Option<PathBuf>,
    /// Optional user-supplied SGB BIOS (the SGB cartridge's SNES-side ROM
    /// image). `--sgb-bios <path>`; falls back to `SLOPGB_SGB_BIOS` (resolved in
    /// `main`). `None` = SGB audio silent for the default bank, default border.
    pub(crate) sgb_bios: Option<PathBuf>,
    /// Port for the opt-in MCP debug server (`--mcp-port`; falls back to
    /// `SLOPGB_MCP_PORT`, resolved in `main`). `None` = no server (default).
    pub(crate) mcp_port: Option<u16>,
    /// Directory of `*.wasm` plugins to load (`--plugins`; falls back to
    /// `SLOPGB_PLUGINS_DIR`, resolved in `main`). `None` = no plugins (default,
    /// golden path untouched).
    pub(crate) plugins_dir: Option<PathBuf>,
    /// Power-on RAM initialisation (`--ram-init poweron[:seed]` / `fill:HH` /
    /// `random[:seed]`). `None` = `GameBoy::new`'s default, the hardware power-on
    /// model at its fixed seed.
    pub(crate) ram_init: Option<RamInit>,
    /// Game Boy Camera still image (`--camera-image`): the sensor input, and
    /// the fallback when a `--camera-device` fails. `None` = the persisted
    /// choice (default: the test pattern).
    pub(crate) camera_image: Option<PathBuf>,
    /// Game Boy Camera live USB camera (`--camera-device`): a node on Linux,
    /// a `slopcam` id or name on Windows and macOS.
    pub(crate) camera_device: Option<PathBuf>,
    /// Buttons held through the CGB boot logo (`--cgb-palette`), picking a
    /// manual compatibility palette for a DMG cart. Empty = the boot ROM's
    /// automatic choice.
    pub(crate) cgb_palette: Vec<Button>,
    /// Values for CLI flags a scanned plugin's manifest declared (present iff
    /// that plugin is in the resolved plugins dir — see the module doc), keyed
    /// by the flag's declared `name` (no dashes). The plugin consumes its own
    /// value (`Session::set_plugin_flags`); the frontend keeps no typed field.
    /// A flag with `arg == "none"` is recorded with an empty value.
    pub(crate) plugin_flags: Vec<(String, String)>,
    /// `--link-protocol slopgb|bgb`: the serial link's wire protocol for this
    /// run (`None` = the saved Link menu choice).
    pub(crate) link_protocol: Option<crate::link::Protocol>,
    /// The slopscript case to run non-interactively (`--headless <path>`).
    /// `PathBuf::from("-")` means "read the script from stdin" — the runner
    /// interprets that literal, `parse` just stores it. `None` = the normal
    /// windowed run (default).
    pub(crate) headless: Option<PathBuf>,
    /// Attach the virtual printer at startup: `--printer` (`Some(None)`: the
    /// saved or default folder) or `--printer=DIR` (`Some(Some(DIR))`).
    /// `None` = not asked for on the command line.
    pub(crate) printer: Option<Option<PathBuf>>,
    /// The bare trailing arguments handed to the script as `argv`, present
    /// only when `--headless` was given (see the positional-handling note in
    /// `parse`). Empty otherwise.
    pub(crate) argv: Vec<String>,
}

/// What a successful argument parse asks the program to do. Printing the
/// help text (and exiting) is the caller's job, keeping `parse` pure and
/// testable. Built once at startup, so `Run`'s size doesn't matter (on
/// Windows its paths are wider and clippy flags the gap).
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum ParseOutcome {
    Run(Options),
    Help,
}

impl Options {
    /// Parse `args` against the built-in flags plus whatever `declared`
    /// plugin flags the current plugins dir contributed. An unmatched `--foo`
    /// not named in `declared` is a hard `unknown option` error — a flag
    /// exists only while its declaring plugin is present (see module doc).
    pub(crate) fn parse(
        mut args: impl Iterator<Item = String>,
        declared: &[FlagContribution],
    ) -> Result<ParseOutcome, String> {
        let mut model = None;
        let mut scale = 3u32;
        let mut mute = false;
        let mut boot = None;
        let mut sgb_bios = None;
        let mut mcp_port = None;
        let mut plugins_dir = None;
        let mut ram_init = None;
        let mut camera_image = None;
        let mut camera_device = None;
        let mut cgb_palette = Vec::new();
        let mut plugin_flags = Vec::new();
        let mut headless = None;
        let mut printer = None;
        let mut link_protocol = None;
        // Every bare argument, in order; what it means (a ROM path, or the
        // headless script's argv) is decided once at the end, since
        // `--headless` may appear before or after them.
        let mut positional: Vec<String> = Vec::new();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => return Ok(ParseOutcome::Help),
                "--mute" => mute = true,
                "--boot" => boot = path_value(&mut args, "--boot")?,
                "--sgb-bios" => sgb_bios = path_value(&mut args, "--sgb-bios")?,
                "--mcp-port" => {
                    let v = args.next().ok_or("--mcp-port requires a port number")?;
                    mcp_port = Some(
                        v.parse::<u16>()
                            .map_err(|_| format!("invalid --mcp-port '{v}' (expected 0-65535)"))?,
                    );
                }
                "--plugins" => {
                    let v = args.next().ok_or("--plugins requires a directory")?;
                    plugins_dir = Some(PathBuf::from(v));
                }
                "--camera-image" => camera_image = path_value(&mut args, "--camera-image")?,
                "--camera-device" => camera_device = path_value(&mut args, "--camera-device")?,
                "--headless" => {
                    let v = args.next().ok_or("--headless requires a script path")?;
                    headless = Some(PathBuf::from(v));
                }
                s if s.starts_with("--printer") => printer = Some(printer_dir(s)?),
                "--model" => model = Some(parse_model(&value(&mut args, "--model")?)?),
                "--link-protocol" => {
                    link_protocol =
                        Some(parse_link_protocol(&value(&mut args, "--link-protocol")?)?)
                }
                "--ram-init" => ram_init = Some(parse_ram_init(&value(&mut args, "--ram-init")?)?),
                "--cgb-palette" => {
                    cgb_palette = parse_cgb_palette(&value(&mut args, "--cgb-palette")?)?
                }
                "--scale" => {
                    let v = args.next().ok_or("--scale requires a value")?;
                    scale = v
                        .parse::<u32>()
                        .ok()
                        .filter(|n| (1..=16).contains(n))
                        .ok_or_else(|| format!("invalid --scale '{v}' (expected 1-16)"))?;
                }
                s if s.starts_with('-') => {
                    let found = s
                        .strip_prefix("--")
                        .and_then(|name| declared.iter().find(|f| f.name == name));
                    match found {
                        Some(f) if f.arg == "none" => {
                            plugin_flags.push((f.name.clone(), String::new()));
                        }
                        Some(f) => {
                            let v = args
                                .next()
                                .ok_or_else(|| format!("--{} requires a value", f.name))?;
                            plugin_flags.push((f.name.clone(), v));
                        }
                        None => return Err(format!("unknown option '{s}'")),
                    }
                }
                _ => positional.push(arg),
            }
        }
        let (rom, argv) = rom_and_argv(headless.is_some(), positional)?;
        // A missing ROM is no longer an error: slopgb boots to a blank LCD and
        // loads one later (bgb behaviour — the CLI execution dependency is gone).
        Ok(ParseOutcome::Run(Self {
            rom,
            model,
            scale,
            mute,
            boot,
            sgb_bios,
            mcp_port,
            plugins_dir,
            ram_init,
            camera_image,
            camera_device,
            cgb_palette,
            plugin_flags,
            printer,
            link_protocol,
            headless,
            argv,
        }))
    }
}

/// What the bare arguments mean. A headless run: the script names its own ROM
/// (via gb:load_rom), so every bare argument is the script's argv and there is
/// no separate rom slot. Otherwise: unchanged from before --headless existed —
/// the first bare argument is the ROM, a second is an error naming
/// `positional[1]`, the second bare argument, exactly as the pre-`--headless`
/// code named the second one it encountered.
fn rom_and_argv(
    headless: bool,
    positional: Vec<String>,
) -> Result<(Option<PathBuf>, Vec<String>), String> {
    if headless {
        return Ok((None, positional));
    }
    if positional.len() > 1 {
        return Err(format!("unexpected extra argument '{}'", positional[1]));
    }
    Ok((positional.into_iter().next().map(PathBuf::from), Vec::new()))
}

/// The path argument after `flag`, or the "`flag` requires a path" error.
fn path_value(
    args: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<Option<PathBuf>, String> {
    let v = args
        .next()
        .ok_or_else(|| format!("{flag} requires a path"))?;
    Ok(Some(PathBuf::from(v)))
}

/// The folder of a `--printer[=DIR]` argument: `None` for a bare
/// `--printer`; anything else starting `--printer` is an unknown option.
fn printer_dir(arg: &str) -> Result<Option<PathBuf>, String> {
    if arg == "--printer" {
        return Ok(None);
    }
    match arg.strip_prefix("--printer=") {
        Some(dir) if !dir.is_empty() => Ok(Some(PathBuf::from(dir))),
        _ => Err(format!(
            "unknown option '{arg}' (expected --printer or --printer=DIR)"
        )),
    }
}

/// The value after `flag`, or the "requires a value" error.
fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

/// Parse a `--link-protocol` value.
fn parse_link_protocol(v: &str) -> Result<crate::link::Protocol, String> {
    crate::link::Protocol::from_key(v)
        .ok_or_else(|| format!("invalid --link-protocol '{v}' (expected slopgb or bgb)"))
}

/// Default xorshift seed for a bare `--ram-init random` — a fixed value so
/// "random" RAM stays reproducible.
pub(crate) const DEFAULT_RAM_SEED: u64 = 0xA5A5_A5A5_A5A5_A5A5;

/// The effective power-on RAM init: an explicit `--ram-init` (CLI) wins; else
/// bgb's persisted `UninitedWRAM` draws the hardware power-on model at a new
/// seed on every call (every power-on); else `None`, the core default.
pub(crate) fn effective_ram_init(cli: Option<RamInit>, uninited_wram: bool) -> Option<RamInit> {
    cli.or_else(|| uninited_wram.then(|| RamInit::PowerOn(fresh_seed())))
}

/// A seed that differs per call: the wall clock in nanoseconds.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// Parse `--ram-init`: `poweron[:seed]` (the hardware power-on model; bare
/// `poweron` uses the core's default seed), `fill:HH` (one byte everywhere) or
/// `random[:seed]` (unstructured noise; bare `random` uses a fixed seed).
pub(crate) fn parse_ram_init(s: &str) -> Result<RamInit, String> {
    let (kind, arg) = s.split_once(':').map_or((s, None), |(k, v)| (k, Some(v)));
    let seed = |default: u64| match arg {
        Some(v) => parse_u64(v).ok_or_else(|| format!("invalid --ram-init {kind} seed '{v}'")),
        None => Ok(default),
    };
    match kind.to_ascii_lowercase().as_str() {
        "poweron" => Ok(RamInit::PowerOn(seed(slopgb_core::DEFAULT_POWER_ON_SEED)?)),
        "fill" => {
            let v = arg.ok_or("--ram-init fill requires a byte, e.g. fill:0xFF")?;
            Ok(RamInit::Fill(parse_hex_u8(v)?))
        }
        "random" => Ok(RamInit::Random(seed(DEFAULT_RAM_SEED)?)),
        _ => Err(format!(
            "unknown --ram-init '{s}' (expected poweron[:seed], fill:HH or random[:seed])"
        )),
    }
}

/// Parse `--cgb-palette`: a d-pad direction, optionally `+a` or `+b` — the
/// twelve combinations the CGB boot ROM's manual palette choice reads.
pub(crate) fn parse_cgb_palette(s: &str) -> Result<Vec<Button>, String> {
    let lower = s.to_ascii_lowercase();
    let (dir, button) = lower
        .split_once('+')
        .map_or((lower.as_str(), None), |(d, b)| (d, Some(b)));
    let dir = match dir {
        "up" => Button::Up,
        "down" => Button::Down,
        "left" => Button::Left,
        "right" => Button::Right,
        _ => {
            return Err(format!(
                "invalid --cgb-palette '{s}' (expected up, down, left or right, optionally +a or +b)"
            ));
        }
    };
    match button {
        None => Ok(vec![dir]),
        Some("a") => Ok(vec![dir, Button::A]),
        Some("b") => Ok(vec![dir, Button::B]),
        Some(_) => Err(format!(
            "invalid --cgb-palette '{s}' (the button is +a or +b)"
        )),
    }
}

/// Parse a byte written as `0xHH` or `HH` (two hex digits — the `fill:HH` form).
fn parse_hex_u8(s: &str) -> Result<u8, String> {
    let h = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u8::from_str_radix(h, 16).map_err(|_| format!("invalid byte '{s}' (expected hex 00-FF)"))
}

/// Parse a u64 seed as `0x…` hex or plain decimal. `None` if malformed.
fn parse_u64(s: &str) -> Option<u64> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => s.parse::<u64>().ok(),
    }
}

pub(crate) fn parse_model(s: &str) -> Result<Model, String> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "dmg" => Model::Dmg,
        "dmg0" => Model::Dmg0,
        "mgb" => Model::Mgb,
        "sgb" => Model::Sgb,
        "sgb2" => Model::Sgb2,
        "cgb" => Model::Cgb,
        "cgbe" => Model::CgbE,
        "agb" => Model::Agb,
        _ => {
            return Err(format!(
                "unknown model '{s}' (expected dmg, dmg0, mgb, sgb, sgb2, cgb, cgbe or agb)"
            ));
        }
    })
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
