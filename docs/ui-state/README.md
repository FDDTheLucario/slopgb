# Frontend / bgb-UI implementation state

Per-area implementation state of the `crates/slopgb` frontend (the bgb functional
clone), the UI's counterpart to [`docs/hardware-state/`](../hardware-state/README.md).
Read the relevant file before touching that UI area.

| File | Covers |
|---|---|
| [game-menu.md](game-menu.md) | Game-window right-click menu + submenus (Window size, Sound channel, Other, State, Recent ROMs), info boxes, screenshot |
| [debugger.md](debugger.md) | Debugger window: focus keys, context menus, modal prompts, menu bar, Search, Evaluate, profiler, reverse execution, symbols, CDL, freeze, memory viewer, disassembler, UX |
| [options.md](options.md) | Options dialog: 10 tabs (bgb's 8 + slopgb Theme/Plugins), live settings, Exceptions mask, Joypad rebind/SOCD, live input timing, bootrom UI, pure-bgb mode |
| [viewers.md](viewers.md) | VRAM viewer (CGB-attr-aware, resize, Palettes), I/O map, `&self` introspection accessors |
| [save-states-and-link.md](save-states-and-link.md) | Quick + on-disk save states, serial link cable (TCP: slopgb lockstep or the BGB link protocol) |
| [printer.md](printer.md) | Virtual Game Boy Printer on the link port: attach/detach, `--printer[=DIR]`, PNG printouts, continuous feed, the protocol facts + sources, the busy-time model and what is approximate |
| [mcp-server.md](mcp-server.md) | Opt-in MCP server (`--mcp-port`): 15 built-in debug tools (plus any a tier-2 tool plugin adds) over hand-rolled HTTP/JSON-RPC for an LLM agent to drive the live debugger — introspection, memory/state dump, and a parallel what-if fork (`simulate`) |
| [plugin-api.md](plugin-api.md) | Rust→wasm plugins across all three capability tiers: tier-1 `INTROSPECTION` (`--plugins`, read-only per-frame), tier-2 tool (MCP), tier-3 `SUBSYSTEM` (the SGB coprocessor's `spc700`/`w65c816`/`snes-ppu`/`msu1`, `sf2`) — the wasmi-hosted `slopgb-plugin-api`/`-host` crates, plus the UI to manage them (Options → Plugins tab, right-click Plugins submenu, per-plugin enable + reload) |
| [file-picker.md](file-picker.md) | The in-app file manager every file purpose opens: places (user dirs, mounts, recent, bookmarks), lazy directory tree, history + breadcrumbs, sortable listing, new folder / rename / trash-first delete / copy-cut-paste prompts, keys, layout collapse, bookmark persistence |
| [startup-and-boot.md](startup-and-boot.md) | No-ROM blank-LCD startup, opt-in boot-ROM execution |
| [headless.md](headless.md) | `--headless <script.slp>`: non-interactive scripted runs (exit codes, `argv`, no `EventLoop`), the `slopscript` crate's public API + language as shipped, the `gb:`/global builtin table, `within` budget semantics, the `Session::load_rom`/`restore_battery` split, `gb:set_rtc`'s save-trailer patch, golden-safe position, test inventory, known limitations |
| [pacing-and-audio.md](pacing-and-audio.md) | The three pacers (turbo/audio/timer), the audio-queue rate servo + bands, the slewed `next_frame` grid, the stall watchdog, FPS-counter semantics |
| [frontend-layout.md](frontend-layout.md) | Module split satisfying the <1000-line cap; key types/entry points |
| [camera.md](camera.md) | Game Boy Camera sensor input: test pattern / still image (PGM/PPM/BMP) / live USB camera (`webcam` feature: `linuxvideo` on Linux, `slopcam` on Windows/macOS), the right-click Camera submenu, `--camera-image` / `--camera-device`, the `[camera] source` setting, the dep licence audit |
| [theming.md](theming.md) | Light/Dark/Classic themes, the 14-role `Theme` palette (+ its `rounded` border-style flag), the Light↔Dark hotkey, persistence, and the custom-theme (`[theme.NAME]`) config API |

## Golden-safe

Every core touch made for the UI follows the golden-safe law in the root
[`CLAUDE.md`](../../CLAUDE.md): read-only `&self` introspection, or a mutating
hook gated off by default. Verify with `cargo test -p slopgb-core --test gbtr`
(`golden_fingerprint`) and the mooneye matrix.

## Never invent bgb's UI — capture it

bgb runs under wine here; clone its UI from real screenshots, never from memory.

- Real-screenshot spec + re-capture rig + gotchas:
  [`bgb-reference/`](../bgb-reference/README.md) (captured menus in `menus/`).

### Screenshot / drive rig

| To do this | How |
|---|---|
| Screenshot slopgb's own windows | `import -window "slopgb — debugger"` (by title; `-window root` misses them under a compositor) |
| Drive slopgb tab/checkbox UX | synthetic xdotool **clicks** reach winit windows; plain `xdotool key` does **not** |
| Open bgb's menus | synthetic wine clicks work — `click 3` (right-click menu), menubar `click 1` (dropdown) |
