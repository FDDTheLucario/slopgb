// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! slopgb's native settings format: a versioned, sectioned,
//! std-only text file (`slopgb.conf`) — the default store; bgb.ini is demoted to
//! import/export. Human-editable + git-diffable, forward/back compatible:
//! unknown keys/sections are preserved, missing keys default, `version` drives
//! future migrations.
//!
//! ```text
//! version = 1
//! [system]
//! model = auto        # auto | dmg | cgb
//! [sound]
//! volume = 1.0
//! [graphics]
//! palette = 0xE8FCCC, 0x90D4AC, 0x708C54, 0x382C14
//! [recent]
//! 0 = /roms/game.gbc
//! ```

use crate::link::Protocol;
use crate::tilt::TiltSource;
use crate::ui::{CustomThemes, Theme, ThemeChoice};
use crate::windows::options::{ModelChoice, PluginConfig, SCHEMES, ScreenshotFormat, Settings};

/// The current native-format version (bumped when a migration is needed).
pub const VERSION: u32 = 1;

/// One physical line: a `[section]` header, a `key = value` pair tagged with its
/// section, or a verbatim passthrough (comment / blank / unparseable).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Section(String),
    Pair {
        section: String,
        key: String,
        val: String,
    },
    Raw(String),
}

/// A parsed native config, preserving line order + unknown keys/sections.
#[derive(Clone, Debug, Default)]
pub struct Doc {
    lines: Vec<Line>,
}

impl Doc {
    /// Parse `text`. Top-level pairs (before any `[section]`) get section `""`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut lines = Vec::new();
        let mut section = String::new();
        for raw in text.lines() {
            let t = raw.trim();
            if t.is_empty() || t.starts_with('#') {
                lines.push(Line::Raw(raw.to_string()));
            } else if let Some(name) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = name.trim().to_string();
                lines.push(Line::Section(section.clone()));
            } else if let Some((k, v)) = t.split_once('=') {
                lines.push(Line::Pair {
                    section: section.clone(),
                    key: k.trim().to_string(),
                    val: v.trim().to_string(),
                });
            } else {
                lines.push(Line::Raw(raw.to_string()));
            }
        }
        Self { lines }
    }

    /// Serialize back to text (LF-terminated lines).
    #[must_use]
    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            match line {
                Line::Section(s) => out.push_str(&format!("[{s}]")),
                Line::Pair { key, val, .. } => out.push_str(&format!("{key} = {val}")),
                Line::Raw(r) => out.push_str(r),
            }
            out.push('\n');
        }
        out
    }

    /// Value of `key` in `section` (`""` = top-level), or `None`.
    #[must_use]
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.lines.iter().find_map(|l| match l {
            Line::Pair {
                section: s,
                key: k,
                val,
            } if s == section && k == key => Some(val.as_str()),
            _ => None,
        })
    }

    /// All `(key, value)` pairs in `section`, in order (for `[recent]`).
    #[must_use]
    pub fn section_pairs(&self, section: &str) -> Vec<(&str, &str)> {
        self.lines
            .iter()
            .filter_map(|l| match l {
                Line::Pair {
                    section: s,
                    key,
                    val,
                } if s == section => Some((key.as_str(), val.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Every distinct `[section]` name that starts with `prefix`, in file
    /// order — e.g. `"theme."` finds every `[theme.NAME]` custom-theme
    /// section without the names being known ahead of time. Borrows from
    /// `self` (no cloning) like [`Self::section_pairs`].
    #[must_use]
    pub fn section_names_with_prefix(&self, prefix: &str) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for line in &self.lines {
            if let Line::Section(s) = line
                && s.starts_with(prefix)
                && !out.contains(&s.as_str())
            {
                out.push(s.as_str());
            }
        }
        out
    }

    /// Set `key` in `section`: overwrite in place, else append at the end of the
    /// section (creating the section header if absent). Preserves everything else.
    pub fn set(&mut self, section: &str, key: &str, val: &str) {
        for line in &mut self.lines {
            if let Line::Pair {
                section: s,
                key: k,
                val: v,
            } = line
                && s == section
                && k == key
            {
                *v = val.to_string();
                return;
            }
        }
        let pair = Line::Pair {
            section: section.to_string(),
            key: key.to_string(),
            val: val.to_string(),
        };
        // Insert after the section's last line (header or pair), else create it.
        let last = self.lines.iter().rposition(|l| match l {
            Line::Section(s) => s == section,
            Line::Pair { section: s, .. } => s == section,
            Line::Raw(_) => false,
        });
        match last {
            Some(i) => self.lines.insert(i + 1, pair),
            // A top-level key must come before the first `[section]` header,
            // or the next parse files it under that section.
            None if section.is_empty() => self.lines.insert(0, pair),
            None => {
                self.lines.push(Line::Section(section.to_string()));
                self.lines.push(pair);
            }
        }
    }

    /// Replace every pair in `section` with `values` (numbered `0..`) — the
    /// `[recent]` / `[bookmarks]` path lists.
    pub fn set_list(&mut self, section: &str, values: &[String]) {
        self.lines
            .retain(|l| !matches!(l, Line::Pair { section: s, .. } if s == section));
        for (i, v) in values.iter().enumerate() {
            self.set(section, &i.to_string(), v);
        }
    }

    /// The non-empty values of `section`, in order (a [`Self::set_list`] list).
    #[must_use]
    pub fn list(&self, section: &str) -> Vec<String> {
        self.section_pairs(section)
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(_, v)| v.to_string())
            .collect()
    }
}

// --- typed codecs (native encodings: true/false, 0xRRGGBB) -----------------

fn parse_bool(v: &str) -> Option<bool> {
    match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn fmt_hex(xrgb: u32) -> String {
    format!("0x{:06X}", xrgb & 0xFF_FFFF)
}

fn parse_hex(v: &str) -> Option<u32> {
    let h = v.trim().trim_start_matches("0x").trim_start_matches("0X");
    u32::from_str_radix(h, 16).ok()
}

// --- Settings <-> Doc ------------------------------------------------------

/// Read `Settings` from a parsed native doc; any absent/unparseable key takes its
/// `Settings::default()` value. Unknown `version`/keys are ignored (preserved on
/// the next save).
#[must_use]
#[expect(clippy::too_many_lines, reason = "reads every setting key")]
pub fn from_doc(d: &Doc) -> (Settings, Vec<String>) {
    let def = Settings::default();
    let b = |sec: &str, k: &str, dv: bool| d.get(sec, k).and_then(parse_bool).unwrap_or(dv);
    let i = |sec: &str, k: &str, dv: i64| {
        d.get(sec, k)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(dv)
    };
    let s =
        |sec: &str, k: &str, dv: &str| d.get(sec, k).map_or_else(|| dv.to_string(), str::to_string);

    // palette: 4 comma-separated hex; fall back to default if malformed.
    let mut dmg_palette = def.dmg_palette;
    if let Some(list) = d.get("graphics", "palette") {
        let parsed: Vec<u32> = list.split(',').filter_map(parse_hex).collect();
        if parsed.len() == 4 {
            dmg_palette.copy_from_slice(&parsed);
        }
    }
    let scheme = SCHEMES
        .iter()
        .position(|s| s.colors == dmg_palette)
        .unwrap_or(def.scheme);

    let settings = Settings {
        model: match d.get("system", "model") {
            Some("dmg") => ModelChoice::Dmg,
            Some("cgb") => ModelChoice::Cgb,
            Some("sgb") => ModelChoice::Sgb,
            Some("sgb2") => ModelChoice::Sgb2,
            Some("auto-sgb") => ModelChoice::AutoSgb,
            Some("cgb-border") => ModelChoice::CgbBorder,
            Some("auto-nosgb") => ModelChoice::AutoNoSgb,
            _ => ModelChoice::Auto,
        },
        stretch: b("graphics", "stretch", def.stretch),
        disable_sgb_colors: b("graphics", "disable_sgb_colors", def.disable_sgb_colors),
        frame_blend: b("graphics", "frame_blend", def.frame_blend),
        doubler: b("graphics", "doubler", def.doubler),
        dmg_gbc_lcd: b("graphics", "dmg_gbc_lcd", def.dmg_gbc_lcd),
        contrast: d
            .get("graphics", "contrast")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(def.contrast),
        sgb_border_screenshot: b(
            "graphics",
            "sgb_border_screenshot",
            def.sgb_border_screenshot,
        ),
        screenshot_format: d
            .get("misc", "screenshot_format")
            .map_or(def.screenshot_format, ScreenshotFormat::from_key),
        screenshot_copies: b("misc", "screenshot_copies", def.screenshot_copies),
        volume: d
            .get("sound", "volume")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(def.volume),
        mono: b("sound", "mono", def.mono),
        audio_device: s("sound", "audio_device", &def.audio_device),
        audio_sample_rate: i(
            "sound",
            "audio_sample_rate",
            i64::from(def.audio_sample_rate),
        )
        .max(0) as u32,
        audio_latency: d
            .get("sound", "audio_latency")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(def.audio_latency),
        audio_8bit: b("sound", "audio_8bit", def.audio_8bit),
        audio_hq: b("sound", "audio_hq", def.audio_hq),
        lowercase_disasm: b("debug", "lowercase_disasm", def.lowercase_disasm),
        lowercase_hex: b("debug", "lowercase_hex", def.lowercase_hex),
        show_clocks: b("debug", "show_clocks", def.show_clocks),
        rgbds_disasm: b("debug", "rgbds_disasm", def.rgbds_disasm),
        tile_hex_8bit: b("debug", "tile_hex_8bit", def.tile_hex_8bit),
        memory_window: b("debug", "memory_window", def.memory_window),
        esc_shows_debugger: b("debug", "esc_shows_debugger", def.esc_shows_debugger),
        registers_editable: b("debug", "registers_editable", def.registers_editable),
        start_in_debugger: b("debug", "start_in_debugger", def.start_in_debugger),
        mem_live_update: b("debug", "mem_live_update", def.mem_live_update),
        cpu_usage_meter: b("debug", "cpu_usage_meter", def.cpu_usage_meter),
        ff_speed: i("misc", "ff_speed", i64::from(def.ff_speed)).clamp(1, 20) as u32,
        framerate_limit: i("misc", "framerate_limit", i64::from(def.framerate_limit)).max(0) as u32,
        show_framerate: b("misc", "show_framerate", def.show_framerate),
        link_protocol: d
            .get("link", "protocol")
            .and_then(Protocol::from_key)
            .unwrap_or(def.link_protocol),
        freeze_recent: b("misc", "freeze_recent", def.freeze_recent),
        pause_on_focus_loss: b("misc", "pause_on_focus_loss", def.pause_on_focus_loss),
        show_errors_on_rom_load: b(
            "misc",
            "show_errors_on_rom_load",
            def.show_errors_on_rom_load,
        ),
        load_rom_dialog_on_startup: b(
            "misc",
            "load_rom_dialog_on_startup",
            def.load_rom_dialog_on_startup,
        ),
        reduce_cpu: b("misc", "reduce_cpu", def.reduce_cpu),
        recovery_save_state: b("misc", "recovery_save_state", def.recovery_save_state),
        scheme,
        dmg_palette,
        palette_edit_shade: i(
            "graphics",
            "palette_edit_shade",
            def.palette_edit_shade as i64,
        )
        .clamp(0, 3) as usize,
        palette_0_31: b("graphics", "palette_0_31", def.palette_0_31),
        allow_opposing: b("misc", "allow_opposing", def.allow_opposing),
        gamepad_map: s("misc", "gamepad_map", &def.gamepad_map),
        key_map: s("misc", "key_map", &def.key_map),
        gamepad_needs_focus: b("misc", "gamepad_needs_focus", def.gamepad_needs_focus),
        tilt_source: TiltSource::from_name(&s("misc", "tilt_source", def.tilt_source.name())),
        rapid_speed: i("misc", "rapid_speed", i64::from(def.rapid_speed)).clamp(1, 4) as u32,
        record_audio: b("misc", "record_audio", def.record_audio),
        record_video: b("misc", "record_video", def.record_video),
        record_audio_channels: b("misc", "record_audio_channels", def.record_audio_channels),
        uninited_wram: b("system", "uninited_wram", def.uninited_wram),
        rtc_vba_sav: b("system", "rtc_vba_sav", def.rtc_vba_sav),
        rtc_bgb_legacy: b("system", "rtc_bgb_legacy", def.rtc_bgb_legacy),
        break_ld_b_b: b("exceptions", "break_ld_b_b", def.break_ld_b_b),
        break_invalid_op: b("exceptions", "break_invalid_op", def.break_invalid_op),
        break_echo_ram: b("exceptions", "break_echo_ram", def.break_echo_ram),
        break_lcd_off_vblank: b(
            "exceptions",
            "break_lcd_off_vblank",
            def.break_lcd_off_vblank,
        ),
        break_oam_dma_bad: b("exceptions", "break_oam_dma_bad", def.break_oam_dma_bad),
        break_incdec_fexx: b("exceptions", "break_incdec_fexx", def.break_incdec_fexx),
        break_sgb_transfer: b("exceptions", "break_sgb_transfer", def.break_sgb_transfer),
        auto_reset_on_system_change: b(
            "system",
            "auto_reset_on_system_change",
            def.auto_reset_on_system_change,
        ),
        rewind_enabled: b("system", "rewind_enabled", def.rewind_enabled),
        bootroms_enabled: b("system", "bootroms_enabled", def.bootroms_enabled),
        bootrom_dmg: s("system", "bootrom_dmg", &def.bootrom_dmg),
        bootrom_gbc: s("system", "bootrom_gbc", &def.bootrom_gbc),
        bootrom_sgb: s("system", "bootrom_sgb", &def.bootrom_sgb),
        theme: d
            .get("ui", "theme")
            .map(ThemeChoice::from_key)
            .unwrap_or_default(),
        plugins: PluginConfig::from_persisted(
            s("plugins", "dir", ""),
            b("plugins", "allow_mutation", false),
            d.get("plugins", "disabled").unwrap_or(""),
            d.get("plugins", "disabled_subsystems").unwrap_or(""),
        ),
    };
    (settings, d.list("recent"))
}

/// Update `d` in place from `settings` + `recent`: set the version + every mapped
/// key, preserving any unknown keys/sections already present.
#[expect(clippy::too_many_lines, reason = "writes every setting key")]
pub fn to_doc(settings: &Settings, recent: &[String], d: &mut Doc) {
    let Settings {
        model: _,
        stretch: _,
        disable_sgb_colors: _,
        frame_blend: _,
        doubler: _,
        dmg_gbc_lcd: _,
        contrast: _,
        sgb_border_screenshot: _,
        screenshot_format: _,
        screenshot_copies: _,
        volume: _,
        mono: _,
        audio_device: _,
        audio_sample_rate: _,
        audio_latency: _,
        audio_8bit: _,
        audio_hq: _,
        lowercase_disasm: _,
        lowercase_hex: _,
        show_clocks: _,
        rgbds_disasm: _,
        tile_hex_8bit: _,
        memory_window: _,
        esc_shows_debugger: _,
        registers_editable: _,
        start_in_debugger: _,
        mem_live_update: _,
        cpu_usage_meter: _,
        ff_speed: _,
        framerate_limit: _,
        show_framerate: _,
        link_protocol: _,
        freeze_recent: _,
        pause_on_focus_loss: _,
        show_errors_on_rom_load: _,
        load_rom_dialog_on_startup: _,
        reduce_cpu: _,
        recovery_save_state: _,
        scheme: _,
        dmg_palette: _,
        palette_edit_shade: _,
        palette_0_31: _,
        allow_opposing: _,
        gamepad_map: _,
        key_map: _,
        gamepad_needs_focus: _,
        tilt_source: _,
        rapid_speed: _,
        record_audio: _,
        record_video: _,
        record_audio_channels: _,
        uninited_wram: _,
        rtc_vba_sav: _,
        rtc_bgb_legacy: _,
        auto_reset_on_system_change: _,
        rewind_enabled: _,
        break_ld_b_b: _,
        break_invalid_op: _,
        break_echo_ram: _,
        break_lcd_off_vblank: _,
        break_oam_dma_bad: _,
        break_incdec_fexx: _,
        break_sgb_transfer: _,
        bootroms_enabled: _,
        bootrom_dmg: _,
        bootrom_gbc: _,
        bootrom_sgb: _,
        theme: _,
        plugins: _,
    } = settings;
    let fb = |b: bool| if b { "true" } else { "false" };
    d.set("", "version", &VERSION.to_string());
    d.set(
        "system",
        "model",
        match settings.model {
            ModelChoice::Dmg => "dmg",
            ModelChoice::Cgb => "cgb",
            ModelChoice::Sgb => "sgb",
            ModelChoice::Sgb2 => "sgb2",
            ModelChoice::Auto => "auto",
            ModelChoice::AutoSgb => "auto-sgb",
            ModelChoice::CgbBorder => "cgb-border",
            ModelChoice::AutoNoSgb => "auto-nosgb",
        },
    );
    d.set("system", "bootroms_enabled", fb(settings.bootroms_enabled));
    d.set("system", "bootrom_dmg", &settings.bootrom_dmg);
    d.set("system", "bootrom_gbc", &settings.bootrom_gbc);
    d.set("system", "bootrom_sgb", &settings.bootrom_sgb);
    d.set("sound", "volume", &settings.volume.to_string());
    d.set("sound", "mono", fb(settings.mono));
    d.set("sound", "audio_device", &settings.audio_device);
    d.set(
        "sound",
        "audio_sample_rate",
        &settings.audio_sample_rate.to_string(),
    );
    d.set(
        "sound",
        "audio_latency",
        &settings.audio_latency.to_string(),
    );
    d.set("sound", "audio_8bit", fb(settings.audio_8bit));
    d.set("sound", "audio_hq", fb(settings.audio_hq));
    d.set("graphics", "stretch", fb(settings.stretch));
    d.set(
        "graphics",
        "disable_sgb_colors",
        fb(settings.disable_sgb_colors),
    );
    d.set("graphics", "frame_blend", fb(settings.frame_blend));
    d.set("graphics", "doubler", fb(settings.doubler));
    d.set("graphics", "dmg_gbc_lcd", fb(settings.dmg_gbc_lcd));
    d.set("graphics", "contrast", &settings.contrast.to_string());
    d.set(
        "graphics",
        "sgb_border_screenshot",
        fb(settings.sgb_border_screenshot),
    );
    d.set(
        "misc",
        "screenshot_format",
        settings.screenshot_format.ext(),
    );
    d.set("misc", "screenshot_copies", fb(settings.screenshot_copies));
    let palette = settings
        .dmg_palette
        .iter()
        .map(|&c| fmt_hex(c))
        .collect::<Vec<_>>()
        .join(", ");
    d.set("graphics", "palette", &palette);
    d.set(
        "graphics",
        "palette_edit_shade",
        &settings.palette_edit_shade.to_string(),
    );
    d.set("graphics", "palette_0_31", fb(settings.palette_0_31));
    d.set("debug", "lowercase_disasm", fb(settings.lowercase_disasm));
    d.set("debug", "lowercase_hex", fb(settings.lowercase_hex));
    d.set("debug", "show_clocks", fb(settings.show_clocks));
    d.set("debug", "rgbds_disasm", fb(settings.rgbds_disasm));
    d.set("debug", "tile_hex_8bit", fb(settings.tile_hex_8bit));
    d.set("debug", "memory_window", fb(settings.memory_window));
    d.set(
        "debug",
        "esc_shows_debugger",
        fb(settings.esc_shows_debugger),
    );
    d.set(
        "debug",
        "registers_editable",
        fb(settings.registers_editable),
    );
    d.set("debug", "start_in_debugger", fb(settings.start_in_debugger));
    d.set("debug", "mem_live_update", fb(settings.mem_live_update));
    d.set("debug", "cpu_usage_meter", fb(settings.cpu_usage_meter));
    d.set("misc", "ff_speed", &settings.ff_speed.to_string());
    d.set(
        "misc",
        "framerate_limit",
        &settings.framerate_limit.to_string(),
    );
    d.set("misc", "show_framerate", fb(settings.show_framerate));
    d.set("link", "protocol", settings.link_protocol.key());
    d.set("misc", "freeze_recent", fb(settings.freeze_recent));
    d.set(
        "misc",
        "pause_on_focus_loss",
        fb(settings.pause_on_focus_loss),
    );
    d.set(
        "misc",
        "show_errors_on_rom_load",
        fb(settings.show_errors_on_rom_load),
    );
    d.set(
        "misc",
        "load_rom_dialog_on_startup",
        fb(settings.load_rom_dialog_on_startup),
    );
    d.set("misc", "reduce_cpu", fb(settings.reduce_cpu));
    d.set(
        "misc",
        "recovery_save_state",
        fb(settings.recovery_save_state),
    );
    d.set("misc", "allow_opposing", fb(settings.allow_opposing));
    d.set("misc", "gamepad_map", &settings.gamepad_map);
    d.set("misc", "key_map", &settings.key_map);
    d.set(
        "misc",
        "gamepad_needs_focus",
        fb(settings.gamepad_needs_focus),
    );
    d.set("misc", "tilt_source", settings.tilt_source.name());
    d.set("misc", "rapid_speed", &settings.rapid_speed.to_string());
    d.set("misc", "record_audio", fb(settings.record_audio));
    d.set("misc", "record_video", fb(settings.record_video));
    d.set(
        "misc",
        "record_audio_channels",
        fb(settings.record_audio_channels),
    );
    d.set("system", "uninited_wram", fb(settings.uninited_wram));
    d.set("system", "rtc_vba_sav", fb(settings.rtc_vba_sav));
    d.set("system", "rtc_bgb_legacy", fb(settings.rtc_bgb_legacy));
    d.set(
        "system",
        "auto_reset_on_system_change",
        fb(settings.auto_reset_on_system_change),
    );
    d.set("system", "rewind_enabled", fb(settings.rewind_enabled));
    d.set("exceptions", "break_ld_b_b", fb(settings.break_ld_b_b));
    d.set(
        "exceptions",
        "break_invalid_op",
        fb(settings.break_invalid_op),
    );
    d.set("exceptions", "break_echo_ram", fb(settings.break_echo_ram));
    d.set(
        "exceptions",
        "break_lcd_off_vblank",
        fb(settings.break_lcd_off_vblank),
    );
    d.set(
        "exceptions",
        "break_oam_dma_bad",
        fb(settings.break_oam_dma_bad),
    );
    d.set(
        "exceptions",
        "break_incdec_fexx",
        fb(settings.break_incdec_fexx),
    );
    d.set(
        "exceptions",
        "break_sgb_transfer",
        fb(settings.break_sgb_transfer),
    );
    d.set("ui", "theme", &settings.theme.to_key());
    d.set("plugins", "dir", &settings.plugins.dir);
    d.set(
        "plugins",
        "allow_mutation",
        fb(settings.plugins.allow_mutation),
    );
    d.set("plugins", "disabled", &settings.plugins.disabled_joined());
    d.set(
        "plugins",
        "disabled_subsystems",
        &settings.plugins.disabled_subsystems_joined(),
    );
    d.set_list("recent", recent);
}

/// Every `[theme.NAME]` section as a registered custom theme (the theming
/// API): each section's `role = 0xRRGGBB` pairs feed [`Theme::from_pairs`]. A
/// section with an unknown role or a bad value is skipped (logged, not
/// fatal) so one bad custom theme can't break loading the rest.
#[must_use]
pub fn custom_themes(d: &Doc) -> CustomThemes {
    let mut out = CustomThemes::default();
    for section in d.section_names_with_prefix("theme.") {
        let Some(name) = section.strip_prefix("theme.").filter(|n| !n.is_empty()) else {
            continue;
        };
        match Theme::from_pairs(&d.section_pairs(section)) {
            Ok(theme) => out.insert(name, theme),
            Err(e) => eprintln!("slopgb: custom theme '{name}' in [{section}]: {e}"),
        }
    }
    out
}

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
