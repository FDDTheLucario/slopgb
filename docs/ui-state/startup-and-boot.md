# No-ROM startup + opt-in boot-ROM execution

## No-ROM startup (bgb-style)

The ROM CLI arg is optional (`cli::Options.rom: Option<PathBuf>`). Launched without a
ROM, slopgb opens to a blank LCD frozen at power-on (`Session::blank`,
`App.rom_loaded=false` → `should_idle` gates emulation off) showing a solid
lightest-shade frame (`App.blank_frame`). A ROM loads later via drag-drop / Load
ROM... / Recent ROMs, which flips `rom_loaded` + `App::apply_palette`.

The default DMG palette is bgb's pale-green LCD (`SCHEMES[0]` "BGB 0.3" =
`E8FCCC ACD490 548C70 142C38`, decoded from `bgb.ini` BGR; `App::apply_palette`
pushes it at startup + each (re)load) so a fresh slopgb matches bgb; the core
power-on default stays grayscale. Title is bare `"slopgb"` with no ROM
(`window_title`).

## Plugin-contributed CLI flags (startup ordering)

`main` resolves the plugins dir (`--plugins` / `SLOPGB_PLUGINS_DIR` / persisted
`settings.plugins.dir`, via `app_boot::prescan_plugins_dir`) — reusing the one
`settings_file::load()` call already needed for `Options` — and scans it into a
`PluginRegistry` (`app_boot::build_registry`) **before** the real `cli::Options::parse`,
because that parse needs the very declared-flag table (`sf2`, `msu1`, ...) this
directory's manifests contribute; a flag exists only while its plugin is present
(`unknown option '--sf2'` otherwise, never a soft warning; `--help` mirrors the rule too).
Full contract — the generic `SLOPGB_<FLAG>` env fallback, deferred (ROM-load-time, never
startup-fatal) validation, and the duplicate-role fatal-at-startup/non-fatal-at-Options-
change split — lives in
[`docs/ui-state/plugin-api.md`](plugin-api.md#cli-flags-from-manifests-pluginregistry-present-iff).

## Opt-in boot-ROM execution

Core foundation done. `GameBoy::new_with_boot(model, rom, boot_rom)` runs a real boot
ROM (Nintendo logo scroll + chime) from power-on:

- `Registers::power_on`/`Cpu::power_on` (PC=0, regs 0); the boot ROM mapped over the
  low cart region (`interconnect/boot_rom.rs` `attach_boot_rom`/`boot_rom_byte`:
  256 B DMG-class → 0000-00FF; 2304 B CGB-class → 0000-00FF + 0200-08FF,
  0100-01FF=cart); FF50-bit0 write hands off (unmaps); no `apply_post_boot_state`.
- A CGB/AGB machine enters true power-on **CGB mode** while booting
  (`attach_boot_rom`→`set_cgb_mode(true)`) regardless of cart. The boot ROM writes
  KEY0/FF4C bit 2 *before* OPRI and the compatibility palettes, which mooneye
  `misc/boot_hwio-C` reads installed, so KEY0 is latched (`boot_key0_dmg`, writable
  only while `boot_active`) and the FF50 write applies it: DMG-compat from hand-off,
  converging to `new`'s precomputed `cgb_mode`.

**Golden-safe by opt-in** — `new` is untouched (its post-boot body is the shared
`GameBoy::post_boot`); `boot_active` defaults false so the boot-region read +
FF50-disable + FF4C + `set_cgb_mode` branches are never taken (gbtr golden
byte-identical + mooneye green). Boot ROM not serialized (mid-boot save unsupported).

### Wiring

`--boot <path>` / `SLOPGB_BOOT` (`resolve_boot_rom` → `Session::build_gb`/
`boot_size_ok`: 256 B DMG-class / 2304 B CGB-class; wrong size falls back to
post-boot, logged). Core `new_with_boot` *also* self-validates the size and falls
back to `post_boot`, so a direct caller can't build a half-mapped machine. Applied on
every ROM load via `App.boot_rom`. `Session::reset`/`set_model` **re-run** the boot
ROM (re-resolve the per-model `OwnedBootSpec` through `build_gb`), so a power-cycle /
model switch replays the logo+chime like bgb.

### Reset vs quick power cycle

`R` / "Reset gameboy" (`Action::Reset`, `Session::reset`) is a long power-off:
fresh machine, power-on RAM re-drawn, `.sav` reloaded. `Shift+R`
(`Action::QuickPowerCycle`, `Session::quick_power_cycle`, a slopgb-only hotkey with
no menu entry: bgb has no such item) switches off and straight back on: the same
rebuild, then `GameBoy::retain_ram_from` the previous machine, so every RAM cell
keeps its value except what the boot ROM (or the post-boot install) writes. Pan
Docs reports RAM surviving a quick power cycle; no decay rate has been measured,
so nothing decays ([`../hardware-state/power-on-ram.md`](../hardware-state/power-on-ram.md)).
A deferred model change applies on either key and then re-draws RAM.

### Manual CGB palette (`--cgb-palette`)

`--cgb-palette <dir>[+a|+b]` (`cli::parse_cgb_palette`; `up`, `down`, `left`,
`right`, optionally `+a` / `+b`, case-insensitive; anything else is a parse error)
picks one of the CGB boot ROM's twelve manual compatibility palettes for a DMG cart
on a CGB/AGB, as if the combination were held through the boot logo. Default: the
boot ROM's automatic choice
([`../hardware-state/ppu-render.md`](../hardware-state/ppu-render.md), "Frame skip and
CGB boot palettes"). Plumbed as `BootSpec::held` / `OwnedBootSpec::held` →
`build_gb` → `GameBoy::new_holding`, so it applies to the startup ROM, every
interactive load, `reset` / `set_model`, and headless `gb:load_rom`
(`headless::Machine::held`). A CLI flag only (no Options control, not persisted).
With a boot ROM configured the flag is unused: hold the keys during the logo, as on
hardware.

### Options System-tab bootrom UI (1:1 with `options-system.png`)

DMG/GBC/SGB path fields + `...` browse buttons (`Field::PickBootrom`→
`OptionsOutcome::PickBootrom`→a path modal over the dialog, writing into
`options.working`) + a live "bootroms enabled" checkbox. Resolved per model on ROM
load (`Session::BootSpec`, Options paths over `--boot`). SGB maps to the DMG-class
256 B boot ROM.

### Validation

`tests/bootrom.rs` runs the **real** DMG-family and CGB-family boot ROMs from
power-on and holds the direct-init post-boot install to their FF50 hand-off
(registers, HRAM and WRAM; on the CGB family I/O, LCD, DIV, VRAM, OAM and palette
RAM too); each test skips a boot ROM absent from `bootroms/`, which is gitignored —
copyrighted boot ROMs never vendored.

### Clean-room boot ROMs (committed, MIT)

`boot/` ships **original** boot ROMs built from public docs (never derived from a
copyrighted ROM) — source, build (RGBDS `make`), and provenance live in
[`boot/README.md`](../../boot/README.md):

- `slopgb_cgb_boot.bin` (2304 B) — the full CGB power-on animation + palettes.
- `slopgb_sgb_boot.bin` (256 B) — the SGB boot: logo + the six-packet SGB header
  handshake to the SNES ICD2 + the documented SGB post-boot state, unmapped via
  FF50. Unlike the copyrighted oracle this asset is committed, so
  `tests/sgb_bootrom.rs` **always** runs it from power-on and asserts the
  register/IO convergence (`boot_regs-sgb`: `A=01 F=00 BC=0014 DE=0000 HL=C060
  SP=FFFE`, `LCDC=$91 BGP=$FC P1=$30`); the packet wire format is pinned by
  `joypad::tests::sgb_boot_header_handshake_decodes`.
