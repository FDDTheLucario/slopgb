# Options control panel

**Options...** (F11) opens a bgb-style tabbed control panel (`windows::options`,
captures in [`../bgb-reference/options/`](../bgb-reference/options/)). A 10-tab two-row
property sheet (Graphics/System/Debug/Exceptions · Sound/GB Colors/Joypad/Misc, plus
slopgb Theme + Plugins tabs; the active tab's group sits in the bottom row, bgb's
multi-row behaviour) drawn as a
modal LCD overlay (`App.options: Option<OptionsState>`, click/key captured like the
info box, Esc=Cancel).

## Buttons + control model

OK/Cancel/Apply/Defaults over a working+baseline scratch: OK applies+closes, Cancel
reverts, Apply commits+stays-open, Defaults resets the active tab's live fields. Each
control is a `tabs::Ctrl` — one list drives both render and click hit-test, so they
can't drift. Live controls carry a `Field`; inert ones render faithfully (greyed only
where bgb itself greys them).

## Live settings (`App::apply_settings` on OK/Apply)

| Tab | Setting → effect |
|---|---|
| System | Emulated system — eight live radios (`Gameboy`/`Gameboy Color`/`Super Gameboy`/`automatic, prefer GBC`/`automatic, prefer SGB`/`SGB + GBC`/`GBC + initial SGB border`/`Gameboy or GBC` → `ModelChoice` → `ModelChoice::resolve` → `Session::set_model` rebuilds the machine on change; palette re-applied after). **automatic reset on system change** gates that rebuild: off, the choice is deferred to the next Reset. **Rewind enabled** (the save-state ring — see [`debugger.md`](debugger.md) § Reverse execution); **new uninitialized RAM each power-on** (bgb's ini-only `UninitedWRAM`, surfaced here as a checkbox → `cli::effective_ram_init` → `Session::set_ram_init`, applied on the next reset/load, never to the running machine): off (default) powers up with the hardware power-on model (`RamInit::PowerOn`, `docs/hardware-state/power-on-ram.md`) at the core's fixed seed, so every power-on is identical; on draws a new seed (wall clock) at every load and Reset. `--ram-init poweron[:seed]` / `fill:HH` / `random[:seed]` overrides it; **Save RTC in SAV file (VBA compatible)** — writes an MBC3 cart's RTC as VBA's portable `.sav` footer (raw SRAM + a wall-clock-stamped 48-byte block) instead of slopgb's own, via the golden-safe read-only `GameBoy::battery_sram` / `rtc_state` + `rtc_export::vba_footer` (`Session::save_image`; the dirty check stays on the timestamp-free image so the moving clock doesn't force redundant writes). slopgb's core already reads the VBA footer back. **Save BGB legacy RTC files** additionally writes a `<rom>.rtc` sidecar (the same shared 48-byte footer) on the same dirty edge (`Session::write_rtc_sidecar`) |
| GB Colors | scheme (`SCHEMES` presets → `GameBoy::set_dmg_palette`) |
| Sound | volume + mono (`AudioPipe::set_volume` gain/downmix). No SGB-backend control: the SGB coprocessor is a plugin — `spc700.wasm` + `w65c816.wasm` in the plugins dir (Options→Plugins / `--plugins`) fill core's coprocessor slot on an SGB machine (`Session::set_plugins_dir`); absent or disabled, the slot stays empty and there is no SNES side at all (core emulates no SNES chip). A no-op off SGB |
| Graphics | stretch (→ fullscreen-stretched window size); **frame blend** (`postfx` present filter — averages the frame with the previous one); **SGB border in screenshot** (`save_screenshot` uses the 256×224 composite when a border is loaded) |
| GB Colors | (above) plus **per-colour RGB editor** (bgb's three sliders + number readouts editing the selected shade of `dmg_palette`; **select** dropdown picks the shade; **0-31 numbers** toggles the readouts between 8-bit 0-255 and native 5-bit 0-31 — `v8>>3`, captured 1:1 from real bgb: 232/252/204→29/31/25, `docs/bgb-reference/options/options-gbcolors-031.png`; edits snap to `v5<<3` in 5-bit mode) + **DMG on GBC LCD colors** + **contrast** wheel — `postfx` per-pixel present filters (frontend-only, golden-safe) |
| Debug | lowercase-hex + lowercase-disassembler + show-counted-clocks (→ `DisasmFmt` via `tools.set_disasm_fmt`); "pressing Esc shows debugger" (`Settings.esc_shows_debugger`, default on → `handle_key` opens the debugger on Esc instead of quitting); the **"Disasm syntax:" dropdown** (one click cycles `rgbds` ↔ `no$gmb` — the single syntax control, not a checkbox; default `rgbds`); "8-bit tile hex ($7F not $17F)" (→ the VRAM viewer, see [viewers.md](viewers.md)); "memory viewer in own window"; **Registers can be edited** (→ `DebuggerState.registers_editable` via `tools.set_registers_editable`; off greys the register-edit menu); **Start in debugger** (opens the debugger window at launch); **Live update memory viewer** (`tools.request_redraw_live` skips the standalone memory window's per-frame redraw when off — it then repaints only on interaction, bgb's non-continuous refresh); **GB CPU usage meter** (the emulated CPU's non-halted duty %, from the golden-safe `GameBoy::halt_cycles` counter, shown in the window title alongside FPS) |
| Misc | fast-forward-speed + framerate-limit sliders (→ `app_pacing` `turbo_max_frames`/`frame_interval`); show-framerate (title); freeze-recent-ROMs (`push_recent` gate); pause-if-losing-focus (auto-pause on focus loss, auto-resume on refocus unless manually paused via `App.paused_by_focus`); **Show errors on ROM load** (a failed load pops an info box, default on); **Load ROM dialog on startup** (opens the picker at launch when no CLI ROM) |
| Joypad | **Screenshot button** saves↔copies (copies puts the frame on the clipboard as PNG via `clipboard::copy_image_png`); **Screenshots** format bmp↔png (`ScreenshotFormat` → `screenshot::to_bmp` / `mcp::png::encode`); **Audio** records a WAV, **Video** records an uncompressed AVI (`avi::AviWriter` streams the 160×144 LCD one frame per rendered batch, patching sizes + `idx1` on finalise; toggling off / quitting finalises); **Audio channels** records the 4 GB sound channels to separate WAVs (`slopgb-<stamp>-chN.wav`) via the golden-safe core tap `GameBoy::set_record_channels` / `drain_audio_channels` — each channel's isolated mono output, box-averaged over the mix's own window |
| Theme | Light/Dark/Classic radios → `Settings.theme` (`ThemeChoice`; the render path recolors from it each redraw — see [theming.md](theming.md)). Custom themes stay config-only. |
| Plugins | One row per discovered plugin — `name [caps]` beside a live **enable** checkbox (`Field::PluginEnable(i)` → `PluginConfig.entries[i].enabled`), for tier-1 and tier-3 plugins alike. An `apply_settings` pushes every entry's state to the live host (`PluginHost::set_enabled`), so a disabled tier-1 plugin's `on_frame` stops at the next pump; the disabled tier-3 SUBSYSTEM names go to `Session::set_disabled_plugins` (`PluginConfig::disabled_subsystem_names`) instead, so a disabled subsystem plugin (`spc700`/`w65c816`/`snes-ppu`/`msu1`) leaves its slot empty from the next reset / model switch / ROM load — never mid-run (swapping a running chip out would need live state migration). When the list holds a subsystem plugin, a note under it says so. Empty dir → an inert `(no plugins discovered)` line. Plus the **plugins dir** row — a `...` browse button (`Field::PickPluginsDir` → `OptionsOutcome::PickPluginsDir` → the shared path modal) beside the current path; a changed dir rescans on OK/Apply (`App::rebuild_plugins`) — and an **allow-mutation** toggle (`Field::PluginAllowMutation`, default off): a persisted preference only, nothing reads it yet (grep `allow_mutation`: the checkbox, the defaults reset, and the two settings writers). A tool plugin's `MUTATE` capability is gated by the plugin's own declared caps inside `LoadedTool`, not by this toggle. No bgb equivalent — see [plugin-api.md](plugin-api.md#managing-plugins-from-the-ui). |

**Pure bgb mode** (Debug tab): one toggle flips every slopgb-departure setting
(rgbds→off, memory-window→off, 8-bit-tile-hex→off) to bgb-faithful; checked while
already there, and clicking it then restores the slopgb default (rgbds back on).

## Exceptions (golden-safe core break mask)

All **seven** break conditions the tab renders are live, feeding an `exc_mask: u16` on
`Interconnect` (inert/`0` ⇒ fingerprint byte-identical; `GameBoy::set_exceptions`/
`exceptions`, the `EXC_*` bits; `App::apply_exceptions` pushes
`Settings::exception_mask` at startup/load/OK-Apply), halting the debugger free-run
via `exc_hit` in `run_frame_until_breakpoint`:

- break on ld b,b (`0x40`) / invalid opcode (the 11 undefined ops, **default-checked
  like bgb**, `options-exceptions.png`) — checked in `Bus::check_exec` at
  instruction-execute.
- break on echo-RAM (E000-FDFF) access (`check_access`) / disabling the LCD outside
  vblank (FF40 bit7→0 while on + PPU mode≠1, `check_exc_lcd`) — checked in the ticked
  bus path.
- break on OAM-DMA bad accesses (a CPU access outside HRAM while an OAM DMA is
  transferring, so the bus is contended) / 16-bit inc/dec FE00-FEFF (the address an
  `INC rr`/`DEC rr` pair drives onto the bus — the OAM-corruption trigger) / SGB
  transfer start (a command packet's first P1 reset pulse; a no-op off SGB) —
  `interconnect/debug.rs`.

Armed only while the debugger window is open (`dbg_armed`, which also requires a live
halt source). The only other controls on the tab are the two greyed
`… (as in reality)` sub-items bgb itself greys (`emulate locked ram`, `10 sprites per
line limit`). bgb's MBC / Halt+ints-disabled-bug / Inaccessible-VRAM /
Uninitialized-RAM groupboxes (`options-exceptions.png`) are **not rendered** here at
all — uninitialized RAM is instead a live System-tab checkbox (see the Live table).

## Joypad (`keymap`)

- **Configure keyboard** opens bgb's sequential key-rebind wizard
  (`keymap::KeyConfigWizard`, `docs/bgb-reference/options/joypad-keyconfig.png`):
  8 buttons right→start, each a GB illustration + "press and hold the button for X" +
  Cancel/Skip-clear/Skip-keep. A keypress binds the current button and advances; the
  App captures every game-window key while it floats over the LCD; Esc cancels,
  finishing commits. Over the rebindable `App.bindings` (`keymap::KeyBindings`,
  default Z=A/X=B/Enter=Start/RShift=Select/arrows). `handle_key` resolves a held
  button via `bindings.button_for` **before** `input::map` (which no longer carries
  `Action::Button`). The map persists like the controller one (`Settings.key_map`,
  8 comma-separated `keymap::key_name`s, `-` = unbound): the wizard's commit writes
  it and saves, boot seeds `App.bindings` via `KeyBindings::from_config`, and an
  Options apply/Defaults re-derives it. Keys `key_name` labels `"?"` don't survive
  the round-trip and fall back to the slot default.
- **Allow pressing L+R or U+D** toggles the SOCD filter (`Settings.allow_opposing`,
  default off = bgb). `keymap::socd_suppress` in `App::set_button` releases the
  opposite direction on a new press and **resurrects** a still-held one on release
  (last-input priority); verified via the golden-safe `&self` read
  `GameBoy::debug_button`→`Joypad::pressed` (tests only).
- **Game controller** (`gilrs`): a plugged controller drives the joypad through a
  rebindable `gamepad::GamepadBindings` (default South=A/East=B/D-pad+left-stick =
  directions, mapped across pads via gilrs's SDL_GameControllerDB) fed into the same
  deferred sub-frame input path as the keyboard (`App::poll_gamepad`/`set_gamepad_
  button`, polled each `about_to_wait`). **configure game controller** opens a
  rebind wizard sharing the keyboard wizard's modal (`gamepad::GamepadConfigWizard`
  → `keymap::render_rebind_wizard`; binds the next controller press per step);
  **clear game controller** unbinds everything. The map persists (`Settings.
  gamepad_map`, 8 comma-separated controller-button names). **Game controller works
  only if app has focus** (`Settings.gamepad_needs_focus`, default on) gates the
  input on window focus — meaningful because gilrs reads the device directly, unlike
  the keyboard.
- **Screenshot button** (saves↔copies), **Screenshots** (bmp↔png), **Rapid speed**,
  and the three Mappable-button-records checkboxes (Audio/Video/Audio channels) are
  all live (see the Live-settings table). The still-inert Joypad chrome is the
  joypad-0 selector, "configure extra buttons", and the
  "Keyboard works only if app has focus" check (winit only delivers keys to the
  focused window, so it is always in effect).
- **MBC7 tilt** (bgb's joystick-ID row, `tilt.rs`): the box cycles the tilt
  source on click, persisted as `Settings.tilt_source` (`tilt_source` /
  `SlopgbTiltSource`). **mouse** (default): the cursor over the game window,
  centre = level, an edge = 1 g, off the window = level. **keys**: I/J/K/L tilt up/left/down/right by
  1 g while held (they take precedence over joypad bindings only with this
  source). **stick**: the controller's right stick (left stick stays on the
  D-pad), 0.1 deadzone. Each frame `App::apply_tilt` converts the tilt in g to
  sensor counts (about $70 per g, clamped to ±1 g) and calls
  `GameBoy::set_tilt`; every non-MBC7 cart ignores it. Axis signs:
  [mappers.md](../hardware-state/mappers.md) §MBC7. bgb's numeric joystick ID
  is replaced by the source name: slopgb reads one controller. Every range
  Kirby Tilt 'n' Tumble reads fits inside 1 g. Its jump is Y falling $30
  counts or more between two frames: pressing K, releasing I, or a quick
  downward flick of the mouse or stick. Its POSITION GB option expects a
  45-degree hold (Y resting 0.7 g towards the bottom), so pick FLAT.

## Live input timing (`app_input` + `input::apply_input`)

A key press is *deferred* from the winit event to the next emulated frame and applied
at a **wall-clock-derived sub-frame T-cycle offset** (`queue_input`→
`apply_pending_input`, stepping the core to the offset before `gb.press`), so the
joypad interrupt fires on a *varied* LCD line — real-hardware input entropy (passes
`little-things-gb/tellinglys`, "Pass! Joypad interrupt timing is realistic"; a
frame-boundary-only press always hit the same line).

- **Do** drop queued presses while frozen (paused/no-ROM/broken) — a press on a
  frozen machine shouldn't register.
- **Do** still honor releases while frozen (`flush_idle_input`) so a button released
  while paused can't stick held on resume.

## System tab — bootrom UI

See [startup-and-boot.md](startup-and-boot.md). DMG/GBC/SGB path fields + `...` browse
buttons (`Field::PickBootrom`→`OptionsOutcome::PickBootrom`→a path modal over the
dialog) + a live "bootroms enabled" checkbox. `Settings` is no longer `Copy` (holds
the path strings); `DIALOG_W` 345→420 for slopgb's wider fixed font.

## Persistence (`crates/slopgb/src/settings_file/`)

`App.settings` + recent ROMs persist to disk. Loaded at startup (seeds
`settings`/`recent`; CLI `--model` still wins the session), saved on Options
Apply/OK, ROM load, and Quit. Atomic write (temp+rename) in the config dir
(`$XDG_CONFIG_HOME/slopgb/` else `~/.config/slopgb/`; `%APPDATA%\slopgb\` on
Windows).

`settings_file::save` is **inert under `cfg(test)`** (the frontend tests build real
`App`s, and every load path calls `push_recent`, which would persist — rewriting the
developer's own `slopgb.conf`); the writer is covered by driving `to_doc`/`to_ini` on
an in-memory `Doc`/`Ini`. Note the read direction is *not* stubbed: `App::new` →
`settings_file::load()` reads the ambient config.

**Native format (the default store):** `slopgb.conf` — a versioned sectioned
text file (`native.rs`): `version = 1`, `[system]`/`[sound]`/`[graphics]`/
`[debug]`/`[misc]`/`[exceptions]`/`[plugins]`/`[ui]`/`[recent]` (plus any
`[theme.NAME]` custom-theme sections, see [theming.md](theming.md)), `true`/`false`,
`0xRRGGBB` colors, comma-list palette, numbered `[recent]` POSIX paths. Unknown
keys/sections + comments preserved; missing keys default.

**bgb.ini (import/export only):** the `ini` module keeps an ordered-line
model that round-trips a real bgb.ini byte-identically (bgb's ~250 unmodelled
keys survive verbatim); `bgb.rs` maps ~19 keys (`DisasmSyntax`, `DebugHexLower`,
`Volume`, `SystemMode`↔model, `Color0..3` BGR-hex, `Recent0..9` with wine
`Z:\`↔POSIX). slopgb-only fields go under a `Slopgb` prefix bgb ignores.
**Precedence:** native wins; else a bgb.ini is migrated into the native store
once; else defaults. Game menu → Other → **Import/Export bgb.ini...** for
explicit interop. Export merges into an existing bgb.ini; one it can't
read (unreadable, or not UTF-8 — Latin-1 paths written on Windows) is left
as it is and an `Export bgb.ini failed` error box says why (only a missing
file starts empty). `model` maps to bgb `SystemMode` (System-tab radio index:
Auto↔3, Dmg↔0, Cgb↔1); an explicit CLI `--model` still wins the session.
**Recent ROMs** persist via `Recent0..9` (wine `Z:\`↔POSIX path translation),
saved on ROM load + Quit. bgb's window-geometry / open-on-start keys have no
slopgb equivalent — preserved verbatim, not acted on.

Now live (were inert): reduce-CPU-usage, recovery-save-state, auto-reset-on-
system-change, the three remaining Exceptions breaks (OAM-DMA-bad-access,
16-bit-inc/dec-FE00-FEFF, SGB-transfer-start — golden-safe core detectors),
lowercase-disassembler, the whole Sound row (soundcard / samplerate / latency /
8-bit / high-quality), Graphics doubler (scale2x) + disable-SGB-colors (golden-
safe PPU `sgb_mono`), System Rewind (Backspace, a savestate ring — frame-exact; also backs the
debugger's reverse-step / run-back-to-breakpoint, see
[`debugger.md`](debugger.md) § Reverse execution), Joypad
rapid-speed (`[`/`]` auto-fire) + Audio WAV recording + Video AVI recording +
Audio-channels recording (golden-safe per-channel APU tap) + VBA-compatible RTC
`.sav` export + BGB-legacy `.rtc` sidecar (golden-safe read-only RTC accessors) +
the GB Colors per-colour RGB editor with **0-31 numbers** (captured 1:1 from real
bgb via the wine rig). See the Live table.

## Inert

Still inert — each is a genuine hard constraint (a banned dep, absent core
hardware, the golden-safe law, or no softbuffer/desktop equivalent), NOT a
buildable control:

- **Model detection** checkboxes ("detect GB pocket / SGB2", "detect GBA",
  "GB Player" on System; "MGB auto border/colors" on Graphics) — these are bgb's
  *auto-detect-from-header* policies, and `ModelChoice` implements only one detection
  policy (`resolve`: `GameBoy::auto_model` + `rom_supports_sgb`). Core does have
  `Model::Mgb`/`Sgb2`/`Agb` — reachable via CLI `--model mgb|sgb2|agb`, and SGB2 has
  its own live radio — but no `ModelChoice` variant routes to Mgb/Agb and
  `from_model` folds them onto Dmg/Cgb. `Model::GbPlayer` does not exist.
- **Waitloop detection** — a speed hack that skips CPU wait loops → perturbs
  emulated timing → forbidden by the golden-safe law.
- **Hard-blocked**: `bpp`/`output`/`vsync` (DirectDraw-era concepts, no softbuffer
  equivalent); the joypad-0 selector (single player); "configure extra buttons"
  (maps non-Game-Boy controls — no target); the "Keyboard works only if app has focus" check (winit only
  delivers keys to the focused window). The game-controller config/clear + its
  focus gate are **now live** via `gilrs` (see the Joypad section).
