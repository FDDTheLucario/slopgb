# SGB audio — SNES S-DSP + SPC700 wiring

The Super Game Boy's sound hardware is a Super Famicom audio subsystem: the
**SPC700** (S-SMP) CPU running a sound driver out of 64 KB APU RAM, feeding the
**S-DSP** 8-voice sample synthesizer.

**`slopgb-core` emulates neither.** No plugin = no SNES, no SGB music at all: the
pluginless emulator carries no SNES-side concerns. Core exposes only the seams
(`crates/slopgb-core/src/sgb/mod.rs`) an out-of-core SNES implementation plugs
into; the implementation is the wasm coprocessor chain
(`slopgb-sgb-coprocessor` driving `spc700.wasm` + `w65c816.wasm`). With nothing
installed, the coprocessor slot is empty and the SNES side is silent and absent —
while the SGB *presentation* side (border, palettes, MLT_REQ, ATTR/PAL
colorization) is Game Boy-side PPU work and runs regardless ([sgb.md](sgb.md)).

Code: the SPC700 (`spc700/`) and the S-DSP (`dsp/`) live in
`crates/slopgb-snes-apu`, the crate the `slopgb-spc700-plugin` wasm coprocessor
is built from. `GameBoy` integration (the slot, and driving whatever fills it) is
in `lib.rs` + `lib/sgb_api.rs`. The CPU detail is [spc700.md](spc700.md).

## The `AudioCoprocessor` injection seam

`GameBoy` holds the SGB SNES side as `Option<Box<dyn sgb::AudioCoprocessor>>`
(`sgb/mod.rs`), `None` until a frontend fills it — core ships no implementation
of the trait at all. The trait is **`pub`** and **bus-agnostic**; the methods an
implementor must supply are `clock` / `poll(&mut dyn SgbCommandSource)` /
`mix_into` / `set_output_rate` / `load_bios` / `write_state` / `read_state` /
`clone_box`. Everything else is a defaulted read-only or no-op hook
(`joypad_feed` / `set_input` / `set_render_enabled` / `take_frame` /
`debug_status` / `export_spc` / `can_export_spc` / `export_spc_live` /
`manifest` / `export_ready` / `call_export`), so a coprocessor that ignores them
changes nothing.
`poll` takes the small public `SgbCommandSource` trait (`take_sound_event` /
`take_data_snd` / `sou_trn_data` / `data_trn_data` / `flags`, plus the defaulted
`take_packet` / `data_trn_seq` / `take_char_row` for the ICD2 raw-packet and
`$7800` character-row feeds) instead of the
core-private `Interconnect`, so the trait can be implemented outside
`slopgb-core`; the bus (`impl SgbCommandSource for Interconnect`, crate-private)
is the live source `GameBoy::step` passes as a `&mut dyn`, so the bus type never
leaks.

`GameBoy::set_audio_coprocessor(Box<dyn AudioCoprocessor>)` (`lib/sgb_api.rs`)
is the public injection seam — a frontend/host installs a plugin-backed
coprocessor here. It is accepted only on `Model::Sgb`/`Sgb2` (off SGB the box is
dropped); like `debug_set_reg`/load-state it is an explicit user-initiated
mutation, never taken on the passive frame loop, so `Dmg`/`Cgb` never touch the
seam (golden-safe). Pinned by
`injected_audio_coprocessor_is_driven_through_the_public_seam`,
`set_audio_coprocessor_is_a_noop_off_sgb`,
`sgb_commands_are_consumed_cleanly_with_no_coprocessor` and
`gb_audio_plays_and_sgb_sound_commands_add_nothing_with_no_coprocessor`.

**The `*_TRN` capture window is Game Boy-side, not coprocessor-side.**
`GameBoy::step` ticks `Ppu::sgb_tick_trn` on every instruction independently of
the slot — it is what completes a CHR_TRN/PCT_TRN/PAL_TRN/ATTR_TRN screen
capture, so gating it on an installed coprocessor would silently kill SGB borders
and palettes on a pluginless machine (`trn_capture_round_trips_bytes_through_the_real_renderer`,
`enhanced_game_border_loads_and_renders_end_to_end` are the pins).

## SNES-side coprocessor plugins — status + the full-integration path

The SNES-side chips exist as standalone wasm coprocessor plugins:

- **`slopgb-spc700-plugin`** wraps `slopgb-snes-apu` (SPC700 + S-DSP — the chip
  cores core itself does not carry) as a tier-3 `Coprocessor`; clocking it in wasm runs the real
  IPL ROM (`$AA`/`$BB` handshake) and the S-DSP synthesizes. It buffers the
  synthesized stereo PCM and hands it back through the ABI's `drain_pcm` path
  (see item 1). Proven in `slopgb-plugin-host/tests/spc700_roundtrip.rs`.
- **`slopgb-w65c816-plugin`** wraps the clean-room 65C816 (the SNES CPU) with a
  guest SNES-RAM + comm-port bus. Proven in `w65c816_roundtrip.rs`.

The full chain runs as a **required pair of loaded wasm plugins** — plus two
optional ones (`snes-ppu.wasm`, `msu1.wasm`) — orchestrated by
**`slopgb-sgb-coprocessor`** (`SgbCoprocessor`): it loads `spc700.wasm` +
`w65c816.wasm` through `LoadedCoprocessor`, installs the clean-room firmware into
each chip's RAM (`write_ram`/`set_pc`), mediates the four `$2140-$2143` SNES↔APU
comm ports between the two loaded plugins each pumped chunk, routes the SGB sound
commands into the chips, and mixes the drained S-DSP PCM — exposed as a
`slopgb-core` `AudioCoprocessor` a frontend injects via `set_audio_coprocessor`.
It depends on **neither** `slopgb-snes-apu` nor `slopgb-w65c816` (the plugins are
built from those); `wasmi` stays quarantined in `slopgb-plugin-host`. Plugin
pumps are **batched** (a ~4096 GB-cycle flush chunk) so the per-frame wasm
crossing count stays low — never one crossing per emulated cycle. The integration
milestones, smallest-first:

1. **A PCM-drain path in the tier-3 ABI — DONE (ABI v3).** `Coprocessor` gained
   `drain_pcm` (default: none, for a non-audio chip like the 65C816); the
   generated `slopgb_drain_pcm` export ships the stereo samples over the emit
   channel (interleaved LE `i16` L,R pairs, kind `EMIT_KIND_PCM`) and
   `LoadedCoprocessor::drain_pcm` decodes them, so the host can mix a plugin's PCM
   through the mediator's own `mix_into`. Proven in
   `spc700_roundtrip::spc700_pcm_drains_to_the_host`.
2. **Decouple `AudioCoprocessor` from `Interconnect` — DONE.** `poll` now takes
   the public `SgbCommandSource` trait instead of the core-private `Interconnect`,
   so the trait is `pub` and implementable outside core; the throttle +
   edge-detection moved out with it into `SgbCoprocessor::poll`.
3. **A public `GameBoy` injection API — DONE.** `set_audio_coprocessor` installs
   a plugin-backed `AudioCoprocessor` (core can't depend on `wasmi`; the adapter
   lives in the host and forwards to the wasm plugin, calling `drain_pcm` each
   frame from item 1). SGB-only, golden-safe (see the injection-seam section).
4. **Combine the 65C816 + SPC700 + DSP into one SNES coprocessor — DONE
   (`slopgb-sgb-coprocessor`).** The injected `SgbCoprocessor` drives both loaded
   plugins: DATA_SND ($0F) lands in SNES work RAM (`write_ram` on the CPU plugin),
   JUMP ($12) redirects the 65C816 (`set_pc`), and the host mediates the four
   `$2140-$2143` comm ports between the SNES CPU and the SPC700 plugins. It
   installs an **original clean-room
   firmware** (owned as byte arrays here, poked into the chips' RAM) in place of
   the (unshipped, copyrighted) SGB system ROM: a 65C816 shim that forwards a
   SNES-RAM sound mailbox to the SPC700 ports, and a SPC700 driver that waits on a
   port and keys the S-DSP. So a bare SGB `SOUND ($08)` command produces audio
   with no game-supplied driver, and a `SOU_TRN` game driver still plays (the
   upload replaces the resident driver). Save-state / clone ride the tier-3
   `save_state`/`load_state` ABI (v5); clone re-instantiates fresh plugin
   instances and loads the snapshot. Proven end to end
   (`sound_command_drives_the_firmware_chain_to_audio`,
   `injected_coprocessor_makes_a_gameboy_sound_command_audible`) — a SOUND packet
   through a real `GameBoy` yields non-zero PCM. **Honest limits:** the SNES↔GB
   clock ratio is a loose HLE approximation (not cycle-exact), the SOUND→note
   mapping is an original clean-room interpretation (the real SGB
   effect-code→driver semantics live in the unread system ROM), and
   the tone is a synthesized square, not the SGB sample bank. The DATA_SND wire
   layout itself is documented (Pan Docs "SGB Command 0Fh": dest lo/hi/bank,
   count 1-11, data) and `apply_data_snd` follows it.
5. **Runtime plugin loading — DONE.** The SGB
   coprocessor auto-loads from the plugins dir (`--plugins` / `SLOPGB_PLUGINS_DIR`,
   or the Options→Plugins browse): on an SGB machine, when the dir holds both
   `spc700.wasm` + `w65c816.wasm`, `Session::apply_sgb_coprocessor` builds the
   coprocessor (`Session::load_sgb_coprocessor`, which folds in `snes-ppu.wasm` and
   `msu1.wasm` when they too are present and enabled) and
   injects the `SgbCoprocessor` via `set_audio_coprocessor` after every machine
   build; a missing required plugin (or non-SGB machine, or a plugin the user turned off in
   Options → Plugins) leaves the slot **empty** — no SNES side at all — silently,
   since absence is the norm, not an error. The `slopgb` binary neither builds nor
   bundles the wasm — `cargo xtask stage-plugins` builds and stages it into a dir
   the user then points `--plugins` at. The dir is held by `Session::set_plugins_dir`
   (`plugins_dir`) and the off set by `Session::set_disabled_plugins`
   (`disabled_plugins`), both re-applied on power-cycle / model switch. There is
   no `--sgb-coprocessor` flag and no Sound-tab backend selector: drop the plugin
   in the dir and it runs. Proven in
   `session::tests::sgb_coprocessor_plugin_in_the_dir_swaps_the_audio_backend`
   (silent with no plugins, audible with the coprocessor loaded).

## Sources

Every table and quirk is a verbatim port of a cited reference:

- **Blargg `snes_spc/SPC_DSP.cpp`** — the reference S-DSP used by higan/bsnes/
  snes9x. Source of the BRR decode + predictor forms, the 512-entry Gaussian
  table + interpolation, the ADSR/GAIN per-step arithmetic, and the
  rate-counter tables. snes_spc 0.9.0, Copyright (C) 2007 Shay Green,
  LGPL-2.1-or-later, used under GPL-2.0 (`THIRD_PARTY_LICENSES.md`).
- **nocash fullsnes** ("SNES APU DSP …") — register map, BRR block layout, the
  shift ≥ 13 quirk, echo buffer addressing, and the SGB command packet formats.
- **bsnes** `dsp` — echo FIR + feedback path. bsnes is GPL-3.0-or-later; its
  `sfc/dsp` today is the same snes_spc file (`THIRD_PARTY_LICENSES.md`).

## Clocking (SPC700 ↔ DSP ↔ Game Boy)

The SPC700 runs at 1.024 MHz, the Game Boy at 4.194304 MHz, so **1 GB T-cycle =
125/512 SPC cycle** exactly. `GameBoy::step` calls `AudioCoprocessor::clock` with
each instruction's T-cycles; the mediator banks them and pumps the plugins once per
`FLUSH_CHUNK` (4096 GB cycles), converting the span to each chip's cycle target
with an exact fractional carry (`spc_acc += span * 125`, advance
`spc_acc / 512`, keep the `1/512`-cycle remainder — likewise `5/8` for the
65C816). The S-DSP emits **one 32 kHz stereo sample every 32 SPC cycles**
(1.024 MHz ÷ 32). That 32 kHz stream is zero-order-held up to the Game Boy APU's
output rate (48 kHz by default) using the *same* accumulator law as the GB APU,
so the two streams emit an equal sample count per drain and mix sample-for-sample
in `GameBoy::drain_audio`. The DSP↔SPC seam is the `Dsp` trait
(`slopgb-snes-apu`'s `spc700/ports.rs`): `$F2`/`$F3` route to the S-DSP;
synthesis (which needs APU RAM) is driven by the plugin's clocking loop, not from
the trait's `tick`.

## S-DSP register map (`$00-$7F`)

Per voice `v` (base `v<<4`):

| off | reg | | off | reg |
|--|--|--|--|--|
| +0/+1 | `VOLL`/`VOLR` (signed) | | +5 | `ADSR1` (bit7 ADSR-enable, AR, DR) |
| +2/+3 | `PL`/`PH` (14-bit pitch) | | +6 | `ADSR2` (SR, SL) |
| +4 | `SRCN` (directory index) | | +7 | `GAIN` |
| +8 | `ENVX` (RO, `env>>4`) | | +9 | `OUTX` (RO, sample>>8) |
| +F | `FIR` (echo tap) | | | |

Globals: `MVOLL 0C` `MVOLR 1C` `EVOLL 2C` `EVOLR 3C` `KON 4C` `KOF 5C`
`FLG 6C` `ENDX 7C` `EFB 0D` `PMON 2D` `NON 3D` `EON 4D` `DIR 5D` `ESA 6D`
`EDL 7D`. Writes to `$80-$FF` (the read-only mirror) are ignored.

## Models

### BRR decode (`dsp/brr.rs`)

9-byte blocks: header `SSSS FF LE` (shift, filter, loop, end) + 16 signed 4-bit
nibbles. Ported verbatim from Blargg (half-scale internal arithmetic, stored at
full 16-bit): nibble → `(n<<shift)>>1` (shift ≥ 13 → sign only, the fullsnes
quirk) → one of four linear predictors → clamp-16 → `*2` wrap to 15-bit. The four
predictors are the documented coefficients (filter 1 ≈ 0.9375·p1; filter 2 ≈
1.906·p1 − 0.9375·p2; filter 3 ≈ 1.797·p1 − 0.8125·p2). Loop/end drive `ENDX`;
end-without-loop mutes the voice.

### Gaussian interpolation (`dsp/gaussian.rs`)

The 512-entry SNES Gaussian table (max 1305, byte-identical to the DSP mask ROM /
higan `gauss[512]`). The pitch counter's fraction (bits 4-11) is the 8-bit index
`i`; four taps `gauss[255-i] gauss[511-i] gauss[256+i] gauss[i]` weight the four
newest samples, `>> 11` each, with an intermediate 16-bit wrap after the first
three taps, a final clamp, and the low bit cleared (the output is always even).
The coefficients sum to ≈ 2048 → unity gain.

### Envelope: ADSR + GAIN (`dsp/envelope.rs`)

11-bit envelope. **ADSR** (`ADSR1` bit 7): attack `+0x20`/step (`+0x400` at the
max rate), exponential decay/sustain (`env -= 1 + (env>>8)`), release `-8`/step.
**GAIN**: direct (`env = (gain&0x7F)<<4`), linear ±`0x20`, exponential decrease,
and bent increase (`+0x20` below `0x600`, else `+0x8`). Every step is gated by a
global rate counter (period `0x7800`) via `(counter + OFFSET[rate]) % RATE[rate]
== 0`; rate 0 is frozen. `RATE`/`OFFSET` are Blargg's `counter_rates`/
`counter_offsets`.

### Echo (`dsp/echo.rs`)

Ring buffer in APU RAM at `ESA<<8`, length `(EDL&0xF)*2 KiB` (latched at the ring
start). Each sample: read one stereo slot, push through the 8-tap `FIR0-7` (÷128),
add scaled by `EVOL(L/R)` to the master mix, and — unless `FLG` bit 5 (ECEN)
disables writes — write `echo_bus + FIR*EFB/128` back.

### Noise / pitch-mod / key-on

`FLG` bits 0-4 clock a 15-bit noise LFSR; a voice with its `NON` bit reads noise
instead of BRR. `PMON` modulates a voice's pitch by the previous voice's output.
`KON` is edge-triggered (0→1) with a **1-sample latch delay**; `KOF` is
level-sensitive (release). `FLG` bit 6 mutes, bit 7 soft-resets.

## SGB command routing (`slopgb-sgb-coprocessor/src/commands.rs`)

The Game Boy decodes and queues the SGB commands (`ppu/sgb/`); the installed
coprocessor drains the seams each step through `SgbCommandSource`. **With an
empty slot nothing drains them and nothing happens** — the queues are capped
rings (`SOUND_QUEUE_CAP`, the 8-deep char-row ring, `SGB_PACKET_QUEUE_CAP`), so a
reader-less run drops the oldest instead of growing
(`sgb_commands_are_consumed_cleanly_with_no_coprocessor`).

With the coprocessor loaded:

- **SOU_TRN ($09)** — a 4096-byte self-describing block (`[u16 len, u16 dest,
  data…]` descriptors, per fullsnes / SBN2SPC). `SgbCoprocessor::upload_transfer`
  copies each descriptor into APU RAM and starts the SPC700 at the first load
  address (typically the Program Area `0x0400`). This is the path that produces
  **real audio with no BIOS** for a game that ships its own SPC700 driver +
  samples. With a resident N-SPC engine installed the block is *song data* for
  the already-running engine, so the entry point is **not** re-entered (that
  would restart the chip and drop the driver state).
- **SOUND ($08)** — two paths in `apply_sound`. With a resident N-SPC engine
  (`nspc_resident`), the fields are queued as the engine's command word and
  `nspc_flush` writes them to the four SNES↔APU comm ports. Otherwise the
  clean-room firmware path deposits `[effect_a, trigger]` in the 65C816's
  `MB_NOTE` mailbox (`$0200`) and enters the resident square driver at
  `SPC_PROG_ORG` (`$0400`) — never while a SOU_TRN game driver owns the chip.
  See "unverified" below.
- **DATA_SND ($0F)** — written into SNES *work RAM* on the 65C816 plugin.
- **JUMP ($12)** — redirects the 65C816 (`set_pc`), via a native-mode
  `CLC`/`XCE`/`JML` trampoline.
- **DATA_TRN ($10)** and the raw 16-byte packet tee are also drained here (into
  the ICD2 mailbox deposit queue), not just the sound commands — see
  [sgb-icd2.md](sgb-icd2.md).

## BIOS gating — what does and doesn't make sound

The SGB's **default sound driver + sample bank live in the SGB cartridge's SNES
ROM**, which slopgb does not ship. `slopgb-core` itself runs no SNES CPU — the
65C816 arrives as `w65c816.wasm`, so with that plugin loaded the SNES CPU does
execute. Consequences, stated honestly:

| Scenario | Result |
|---|---|
| **No coprocessor plugin loaded** (or one turned off in Options → Plugins) | **No SNES side at all** — silent, whatever the game does. Border/palettes still work. |
| Game uploads its own driver via **SOU_TRN** (e.g. Space Invaders) | **Real audio, no BIOS needed** — the uploaded SPC700 program runs on the SPC700 plugin and the S-DSP synthesizes it. |
| Game uses only **SOUND ($08)** / **SOU_TRN** song data, no BIOS and no `--sf2` | **Silent for real music** — a game that ships only song data (Animaniacs et al.) relies on the SGB's *resident* sound driver, which the clean-room square firmware does not implement. |
| Same game, sample bank supplied via **`--sf2`** | **Real audio** — `--sf2` with no `--sgb-bios` forces the clean-room N-SPC engine and overrides the three sample regions, so no SGB ROM is needed (see "SF2 soundfont sample bank"). |
| Game uses song data, **BIOS supplied via `--sgb-bios`** (coprocessor path) | **Real audio** — the resident N-SPC driver is extracted from the supplied SGB ROM and uploaded to the SPC700 (see below). |
| `Dmg`/`Cgb` | Subsystem absent; output byte-identical. |

`GameBoy::load_sgb_bios(&[u8])` mirrors the opt-in boot-ROM **bytes** API — an
embedder supplies the SGB SNES ROM image. Core forwards it to whatever fills the
coprocessor slot via `AudioCoprocessor::load_bios` (with an empty slot it goes
nowhere) and runs its own border / title-palette locators on the image. It is
**not** how the resident driver gets installed: `SgbCoprocessor::load_bios` is a
deliberate no-op, and the `--sgb-bios` path instead has the frontend read the ROM
itself and call `SgbCoprocessor::install_nspc` on the coprocessor directly
(`Session::apply_sgb_coprocessor`) — see below.

## Resident N-SPC driver from `--sgb-bios` (coprocessor extract+upload path)

Games like **Animaniacs** ship only *song data* and rely on the SGB's resident
sound driver — the **N-SPC engine** (sneslab.net/wiki/N-SPC_Engine) plus its
sample "soundfont", both living in the SGB system ROM. With that ROM supplied via
`--sgb-bios` on an SGB machine with the coprocessor plugins loaded,
`SgbCoprocessor::install_nspc` (`slopgb-sgb-coprocessor/src/samples.rs`, called
from `Session::apply_sgb_coprocessor`; `install_sgb_bios` is the ROM-only
wrapper over it) makes it play. This
is a **local convenience path** — the copyrighted ROM is the user's, nothing is
committed; the clean-room engine is the upstreamable version (parked below).

Everything reaches the SPC700 through the plugin ABI (`write_ram`/`set_pc`/
`port_read`/`port_write`) — the plugin boundary stays clean; ROM parsing is
host-side. The pieces, all reverse-engineered from a real SGB1 `program.rom`:

- **Driver upload.** The SGB stores its resident SPC700 program as a standard SNES
  APU block table (`[u16 len, u16 dest, len bytes]*` then `[0000, entry]`) at
  LoROM `$06:8000` (`TABLE_OFF`). `install_sgb_bios` — a thin wrapper over
  `install_nspc` — parses it (`parse_sgb_apu_blocks`, validated: an
  unparseable ROM returns false and the clean-room firmware stays), uploads the 5
  blocks (engine `$0400`, quant/velocity tables `$4C10`, instrument table
  `$4C30`, sample dir `$4B00`, ~40 KB BRR soundfont `$4DB0`) into APU RAM, and
  execs the table's own entry address.
- **Song upload = SOU_TRN ($09).** The game renders SBN into VRAM tiles; the SGB
  screen-capture delivers the 4 KB to `upload_transfer`, which writes the SBN
  blocks into APU RAM (song base `$2B00`) **without** re-execing the running
  engine. SBN header order is **`[len, dest]`** (SBN2SPC; the ROM's loader at
  `$00:AC6C`) — not `[dest, len]`.
- **Play trigger = SOUND ($08).** Byte 4 (Music Score Code) selects the song. The
  SGB BIOS forms a command word (command = `score | effect_a<<8`, data =
  `effect_b | attr<<8`; `program.rom $00:C554`) and delivers it to the engine over
  comm ports `$2140-$2143`. On real hardware that delivery is a 16-bit
  **echo-ack handshake** (BIOS `$00:BAC4`): send the word, wait for the engine to
  echo it back, retry otherwise. `nspc_flush` deliberately does **not** gate on
  the echo — it writes the four ports and latches `nspc_shadow`, last write wins.
  A gate could wedge forever if the engine's post-fade idle state stopped echoing
  the last word, leaving every later play command undelivered (permanent silence).
  It runs at the throttled poll
  cadence; `nspc_cmd`/`nspc_shadow`/`nspc_pending` hold its state (serialized).
- **Mix balance.** The SNES DSP feed is lifted slightly above unity
  (`MIX_SCALE = 1.2/32768`): real N-SPC songs mix conservatively (master volume,
  few active voices), so their DSP output sits well below full scale and needs
  lifting to match a normal GB game's loudness. The GB feed is attenuated
  (`GB_GAIN = 0.6`) in `mix_into` while `nspc_resident` **or** an MSU-1 track is
  playing, mirroring the SGB routing GB below the SNES level. With neither, GB
  audio is untouched.

The `coprocessor` MCP tool's status line reports the resident-driver state and
SOUND/SOU_TRN/DATA_SND counts + DSP peak for diagnosing this path.

## MSU-1 over the SGB bridge

MSU-1 (near/byuu's open homebrew streaming-audio chip) is wired the
**real-hardware way**: as part of the SGB coprocessor, at SNES `$2000-$2007`. Real
Game Boy MSU-1 hacks (e.g. the Pokémon Red MSU-1 hack) reach the chip only through
**Super Game Boy mode** — the game's SGB driver uploads a resident **65C816
handler** into SNES WRAM via `DATA_SND` packets and `JUMP`s to it; that handler
runs each SNES NMI, reads a mailbox the game fills with more `DATA_SND` packets, and
drives the MSU-1 registers. slopgb already ran that handler
(`slopgb-sgb-coprocessor`); the MSU-1 piece at `$2000-$2007` is now wired in.

- **Plugin + pack loading.** The coprocessor optionally loads `msu1.wasm`
  (`crates/slopgb-msu1-plugin`) from the **plugins dir** — the same dir as
  `spc700.wasm` / `w65c816.wasm` / the optional snes-ppu — via
  `SgbCoprocessor::attach_msu`, and points it at a `.pcm` **pack dir** via
  `set_msu_pack`. The frontend's `--msu1 <DIR>` / `SLOPGB_MSU1` selects the pack dir
  only (not the wasm); absent, the pack **defaults to the loaded ROM's directory**
  (threaded via `Session::set_plugin_flags` / `apply_sgb_coprocessor`). Every
  `*.pcm` is keyed by its trailing track number → the plugin host-file key; the
  `.msu` data file is **optional**. Presence (`S-MSU1`) is advertised only when ≥1
  `.pcm` track loads. Requires an SGB model + the coprocessor plugins.
- **Register capture / read shadow (w65c816 plugin, `mmio.rs` + `lib.rs`).** The
  65C816 plugin captures resident-handler writes to `$2000-$2007` into its MMIO ring
  (drained each flush) and serves CPU reads from a host-fed 8-byte shadow at the
  `HW_MSU` host-window: `$2000` = MSU_STATUS, `$2002-$2007` = the `S-MSU1` id. Absent
  a pack the shadow is all-zero (never `S-MSU1`, so a presence check finds no chip).
- **Coprocessor drive (`apply_mmio` / `pump_msu`).** `apply_mmio` routes each
  captured `$2000-$2007` write to the plugin (comm port `n` == `$2000 + n`). Each
  flush, `pump_msu` advances the chip (GB T-cycles → 44.1 kHz via the same
  fractional-carry ratio law as the SPC/CPU), drains its PCM into the mix queue, and
  refreshes the `$2000-$2007` read shadow — MSU_STATUS from the plugin's
  `port_read(0)` plus the `S-MSU1` id (only when a pack is present).
- **Mix (`emit_output` / `mix_into`).** The 44.1 kHz MSU-1 source rides the output
  timeline alongside the S-DSP; it mixes at `MSU_MIX_SCALE = 2.0/32768` (≈ 2×) and,
  while a track plays, the GB channels duck by `GB_GAIN` — so the streamed music
  sits above the GB SFX (an MSU-1 game mutes its own GB music on SGB, leaving only
  effects). An underrun drops to silence (pop-or-zero) so a finished track leaves no
  held-DC click.
- **Known limitation — `$2001` data-read not live-served.** The read shadow only
  pre-images `$2000` (MSU_STATUS) and `$2002-$2007` (the id) — those are pure /
  pre-shadowable. `$2001`, the auto-incrementing data-ROM read port, can't be
  pre-shadowed over the bridge, so the `.msu` data file is optional and **SGB MSU-1
  is audio-only**. The plugin's own `port_read(1)` data path is proven in
  `msu1_roundtrip.rs`; it just isn't reachable through the SGB read shadow.

### Spec adherence (vs `MSU-1-Docs/MSU-1.MD`)

Checked `crates/slopgb-msu1-plugin/src/lib.rs` + the coprocessor `$2000` wiring
against the MSU-1-Docs reference; all conform:

- **Read/write register split** (MSU-1.MD "Register Chart"): reads serve
  MSU_STATUS (`$2000`), the data port (`$2001`), and the id (`$2002-$2007`); writes
  take the 32-bit seek (`$2000-$2003`, committed on `$2003`), the 16-bit track
  (`$2004-$2005`, committed on `$2005`), volume (`$2006`), and control (`$2007`) —
  `port_write`/`port_read` match 1:1.
- **`S-MSU1` id at `$2002-$2007`** (MSU-1.MD "Chip Identification"): `ID = "S-MSU1"`,
  `port_read(p) = ID[p-2]`, so `$2002`→'S' … `$2007`→'1'. Advertised only when a pack
  loads.
- **MSU_STATUS bit layout** (MSU-1.MD "Chip Status Port"): revision in bits 0-2
  (reports **1**), track-missing bit 3, audio-playing bit 4, audio-repeat bit 5. The
  data-busy (7) / audio-busy (6) bits are **always clear**, matching MSU-1.MD
  "Emulator Behavior": *no emulator (bar ZSNES 2) emulates the busy bits; they are
  never updated and always cleared.* (Reporting revision 1 while still honoring the
  rev-2 resume bit is explicitly allowed: *"some emulators report a revision of 1 and
  still support this feature."*)
- **Volume `$00-$FF`** (MSU-1.MD "Audio Volume Control", `$00` off / `$FF` max):
  `scale_sample` does `(sample * volume) >> 8`, so `$00` mutes and `$FF` ≈ unity.
- **MSU_CONTROL** (MSU-1.MD "Audio State Control"): `write_control` reads bit 0
  (play — restarts from the top), bit 1 (repeat → loop to the header loop point), and
  bit 2 (resume — keeps position). A missing track forces stop.
- **`.pcm` format** (MSU-1.MD "`.pcm` Format"): `parse_pcm_header` requires the
  8-byte header — 4-byte `MSU1` magic + 32-bit LE loop point in samples — and streams
  interleaved 16-bit LE stereo (left first) samples at 44.1 kHz. A bad magic → track
  missing.
- **Deliberate gap:** the `$2001` data-read port is not live-served over the SGB
  bridge (above) → SGB MSU-1 is audio-only. This is per the task scope, not a spec
  divergence in the chip model.

## SPC export (right-click → "Export SPC")

Writes the playing song as a 66048-byte `.spc` (SPC700 Sound File v0.30) —
`slopgb-<unix-millis>.spc` in the working dir. `slopgb_snes_apu::build_spc_file`
assembles the header (CPU regs), the 64 KB ARAM, and the 128-byte DSP register
file; it also writes the `$F0-$FF` I/O registers from a non-destructive
`Spc700::io_snapshot` (control + timer targets). Those live in struct fields, not
ARAM — omitting them left the timers disabled, so a timer-paced N-SPC dump came
back frozen/silent.

**From the top, not mid-song.** The coprocessor arms a capture when the resident
engine receives a music play command (score code, bit 7 = stop) and grabs the
snapshot one frame later (`SONG_START_CAPTURE_DELAY` ≈ 17k SPC cycles), once
song-init has set the timers and reset the sequencer. So the export reproduces
the song from its opening no matter when the user clicks — no restart handshake
is reverse-engineered; the driver re-inits itself and we just wait.

**Availability gate.** That captured snapshot is also the recognition signal:
`export_spc` / `can_export_spc` are `Some`/true only for a recognized resident
engine (ROM via `--sgb-bios`, or the clean-room engine) that has started a song.
The UI greys "Export SPC" otherwise — a game-uploaded foreign engine, or no song
yet — so it never yields a broken dump.
This stands in for literal ARAM fingerprinting and is more robust (any N-SPC
variant, no per-game hashes).

**Live state, for debugging.** The from-start capture is the UI's job; the MCP
`dump-spc` tool instead defaults to `mode: live` — the driver's *current* state,
snapshotted on demand, so a driver stuck on a note or mis-advancing a pattern can
be dumped at the exact moment and played back / inspected (`mode: start` gives the
same from-top snapshot the UI exports). `AudioCoprocessor::export_spc_live`
assembles it from the live chip via the SPC700 plugin's `dump_spc`; with an empty
slot there is no SPC700 to dump and the tool says so.

Plumbing: the SPC700 plugin's `dump_spc` export assembles the file guest-side
(the CPU/DSP/`$F0-$FF` state the ARAM-only `read_ram` ABI can't reach) and ships
it over the emit channel under `EMIT_KIND_SPC` — the ABI v7 addition, and
`ABI_VERSION` is 7. `AudioCoprocessor::export_spc` / `can_export_spc` /
`export_spc_live` carry it through `GameBoy` to the MCP `dump-spc` tool.

**The mediator declares the menu row, not the plugin.** The right-click "Export
SPC" row is no longer hardcoded in the frontend — it is a manifest contribution.
`AudioCoprocessor` carries three more read-only defaults (`manifest`,
`export_ready`, `call_export`; empty/false/`None` — never advance a cycle or
mutate state), and `GameBoy` mirrors them as `coprocessor_manifest` /
`coprocessor_export_ready` / `coprocessor_export`. `SgbCoprocessor`
(`crates/slopgb-sgb-coprocessor/src/audio_coprocessor.rs`) is the only
implementor that overrides them: its `MANIFEST` const declares one menu record
(`menu\tExport SPC\texport_spc\tspc`), `export_ready`/`call_export` delegate to
the existing `can_export_spc`/`export_spc`. The export name is `export_spc`,
deliberately **not** `dump_spc` — the plugin's live dump stays a separate,
distinct entry point (see the MCP paragraph above), so declaring the row on
`spc700.wasm` would silently downgrade the exported file to a mid-song dump.
Consequence: no plugins loaded ⇒ empty coprocessor slot ⇒
`coprocessor_manifest` is empty ⇒ the frontend's menu-row table is empty ⇒ the
row is **absent entirely**, not greyed; plugins loaded but no
song captured yet ⇒ the row is **present and greyed** (`export_ready` false).
The frontend (`crates/slopgb/src/app_menu.rs` `build_plugin_menu_rows`,
`crates/slopgb/src/app_run.rs` `run_plugin_menu`) contains no SPC-specific
string or logic — it parses the manifest generically and dispatches by the
declared `export` name.

## Save states

Two independent flags sit in the state (since format **v10**; an older state
still loads, its SGB model checked by v7-v9's SNES-APU flag or the PPU's
SGB-view flag, and a v4-v9 SNES-APU tail dropped —
`docs/ui-state/save-states-and-link.md` § Format versions):

- an **is-SGB-model** byte right after the header — the PPU carries an SGB view
  on `Model::Sgb`/`Sgb2` and not elsewhere, so a cross-model load is rejected as
  `StateError::ModelMismatch` rather than silently dropping it
  (`load_state_rejects_cross_model_sgb_vs_dmg`);
- a **coprocessor-tail present** byte at the very end, before the installed
  coprocessor's own payload. The tail exists only while a coprocessor is
  installed, and only that coprocessor knows its length, so a state whose tail
  presence disagrees with this machine's slot is rejected, never guessed at.

`GameBoy` is cloned for the atomic restore, so an `AudioCoprocessor` must supply
`clone_box`.

## What's tested

- **BRR** (`brr_tests.rs`): silence, shift-only decode, sign extension, the
  filter-1 predictor slope vs the float coefficient, end/loop parse, predictor
  threading.
- **Envelope** (`envelope_tests.rs`): rate-counter firing, attack ramp +
  attack→decay, slow-rate stepping, release floor, all GAIN modes, ENVX.
- **Gaussian** (`gaussian_tests.rs`): table endpoints, the **unity-gain
  property at every index**, constant-input passthrough, even output.
- **Echo** (`echo_tests.rs`): silence, FIR/EVOL passthrough, ECEN write-disable,
  ring wrap at the EDL length.
- **Voice** (`voice_tests.rs`): key-on playback, envelope gating, startup delay,
  pitch-zero hold, end-without-loop → ENDX + mute, noise override.
- **DSP** (`dsp_tests.rs`): register R/W + mirror, live ENVX/OUTX/ENDX, key-on →
  audio end-to-end, FLG mute, save-state round-trip.
- **Oracle differential** (`tests/dsp_oracle.rs`, ignored): seeded write
  streams through `SDsp` and a frozen `dsp_trace` build, every sample's
  stereo output, ENVX, OUTX, ENDX and the final RAM compared
  (`docs/rederivation/snes-audio/oracle-traces/README.md`).
- **The empty slot** (`lib_tests/sgb.rs`): SOUND/SOU_TRN/DATA_SND/JUMP are
  consumed cleanly with no coprocessor (bounded queues, colorization and the
  latched JUMP still live), and Game Boy audio with SGB SOUND commands is
  sample-for-sample identical to the same run without them.
- **Integration** (`lib_tests/savestate.rs`): SGB save-state round-trip through
  `GameBoy` (`save_state_round_trips_sgb`) + the cross-model reject
  (`load_state_rejects_cross_model_sgb_vs_dmg`);
  mooneye 439/439 unchanged (the SGB seams do not perturb GB timing).

## What's unverified / parked

- **No hardware capture in this environment.** The BRR/Gaussian/envelope/echo
  math is a verbatim port of Blargg's reference and is validated by
  self-consistency + the unity-gain and coefficient-slope properties, **not**
  against real DSP output vectors. If a canned bsnes/higan trace becomes
  available, add it as a golden vector.
- **SOUND ($08) → comm-port encoding.** For the ROM's resident engine the layout
  is reverse-engineered from a real `program.rom` (`$00:C554`, see the resident
  section) — not guessed, but not publicly documented either. Off that path
  `apply_sound` speaks our own host↔firmware protocol (the `MB_NOTE` mailbox), not
  the SGB's. Neither is canonical for a third-party resident driver.
- **SOU_TRN entry point** is best-effort (first load address / Program Area
  `0x0400`); fullsnes documents the load regions but not a fixed public entry.
- **The SGB system-ROM APU table offset is pinned to the known dump.**
  `TABLE_OFF` is a fixed LoROM `$06:8000` for the SGB1/SGB2 `program.rom`; a
  different revision would need the boot loader's own source pointer
  (`$00:AC43`) followed instead. An unparseable table returns false rather than
  guessing, so a mismatched ROM falls back to the clean-room firmware.
- **KON is edge-on-write** (documented "write 0 then 1 to restart") with a
  1-sample latch, not the full multi-sample DSP pipeline; the per-voice 32-step
  pipeline phase and the exact ~5-sample decode startup are approximated.
- **Bent GAIN** uses `env` for the `0x600` test rather than a separate hidden
  envelope shadow (a minor curve difference).

## Clean-room N-SPC engine (opt-in, work-in-progress)

An **original** SPC700 N-SPC engine that replaces the SGB ROM's copyrighted engine
code, so SGB music becomes upstreamable — only the *samples* need the user's ROM.
**Default is the ROM's own engine** (authentic, accurate); set the env var
`SLOPGB_NSPC_CLEANROOM` to run the clean-room engine instead.

- **Where / build.** `crates/slopgb-sgb-coprocessor/nspc/`: `engine.asm` (source),
  `driver.bin` (built artifact, `include_bytes!` as `NSPC_ENGINE` in `lib.rs`),
  `Makefile`, `linkfile`, `README.md`, `spec/SPEC.md` (design specs). Built with
  **WLA-DX** (`wla-spc700` + `wlalink` on `PATH`), run `make` in `nspc/`. Commit
  both `engine.asm` **and** `driver.bin`. It loads at
  APU `$0400`; `install_sgb_bios` uploads it over `$0400` and uploads the ROM's
  sound DATA (`$4B00` sample dir, `$4C10` pitch/velocity tables, `$4C30` instrument
  table, `$4DB0` BRR) from `--sgb-bios`.
- **Clean-room process.** Written by a walled subagent from `nspc/spec/SPEC.md`
  ONLY — never the ROM or any disassembly. The (dirty) coordinator produced those
  behavioral specs from ROM disassembly and relayed only black-box test results.
  Keep this wall if resuming: never feed the ROM/disassembly to the engine author.
- **Works:** plays Animaniacs' intro + title + level songs, correct pattern
  sequence (song-list loop controls), tempo `(500*tempo)/256`, all 8 channels,
  correct pitch, `$00`-terminated tracks, velocity + quantization + instrument
  tables, comm-port play/stop protocol. Verified against the ROM engine by A/B via
  the MCP `dump-spc` tool (decode the `.spc`'s DSP voice registers per engine).
- **Behaviors the engine implements**, each a spec error corrected then
  re-implemented from the spec (clean-room wall kept), with the disproven
  alternative recorded so it is not retried:
  1. **VCMD map**: `$E1`=pan, `$EA`=per-channel transpose, `$ED`=channel volume
     (were mis-assigned; the title lead's `$EA +12` was dropped → octave-low, and
     the transpose value corrupted channel volume → quiet).
  2. **Octave**: `OCT_REF` 6 → 5 (everything was exactly one octave low).
  3. **Song-list loop freeze**: a `movw ya, wptr` left `Y`=hi(ptr) so the
     loop-target read derailed the cursor to garbage (SPC700 flag/reg-carryover).
  4. **SFX faded the music**: music is score-code-only (port0); the SFX-attributes
     byte (port3) is not a fade trigger; score `$00` = no music change.
  5. **Frame model** (the tricky one): the *conductor* model — a track's `$00`
     stops only that channel, the frame advances when **channel 0** ends, and a
     null (`0`) frame track pointer leaves a channel running so a long melody spans
     frames. (Earlier wrong guesses: "wait for all tracks" dropped the
     accompaniment; "loop every short track" made a track repeat itself.)
  6. **Play/transfer race** (silent start): the play score can reach the engine
     before the `SOU_TRN` copy of the song into `$2B00` lands, so `start_song` read
     an all-zero pointer, walked zero-page into a `$0000` end-word, and latched
     silence — and edge-triggered `poll_comm` never retried. Fix: reject a `0`
     song-pointer high byte as not-ready and re-poll until the data lands.
  7. **Master volume** (was near-mute): `$E5 $F8` was written straight to DSP MVOL,
     which is **signed** (`$F8` = −8 ≈ mute). Fix: `$E5` is a *software* per-voice
     scalar (`songvol`); the DSP main volume is the SGB hardware master. `0` only at
     boot, it slews up to `$60` on the base-tick timer (boot-only fade-in — a song
     playing during that ramp catches it; one starting after starts at full). Once
     it has reached `$60` (`booted`), a play command **snaps** to `$60` (no per-song
     fade-in). Software `$E5` per-voice master + boot/`$80` DSP-master fades.
  8. **Fade-out** (`port0` `$80`–`$FF`): NOT an instant stop — slew DSP MVOL down to
     `0` while the music keeps playing (reference keeps sequencing new notes as it
     fades), then idle. Trigger was `port0` bit 7, confirmed by A/B (`$80` → MVOL
     `$60`→`0`). It must be quick (`FADE_OUT_RATE`, ~0.8 s): the host reloads `$2B00`
     with the next song mid-transition, so the fade has to stop the old song before
     that reload or the sequencer reads the new bytes through stale cursors → a
     stuck garbage note. (Rate is a tight by-ear margin: too slow ⇒ garbage.)
  9. **Per-voice volume formula** (was ~1.6× too loud, quiet drums audible, loud
     songs clipping): **disassembled the ROM engine's volume routine** (from an ARAM
     dump, coordinator-side) and RE'd the exact chain — numerically reproduces every
     voice's `VOLL`/`VOLR`. Per side: `t = pan_gain`;
     `t = (t*songvol)>>8` (`$E5`, ONCE); `t = (t*VELTAB[vel])>>8`; `t =
     (t*chvol)>>8`; **`t = (t*t)>>8` (final square)**. The square is the real
     attenuation — earlier black-box fits (a bogus "apply songvol twice") only held
     when velocity/chvol matched. `CHVOL_DEFAULT` → `$FF` (reference inits every
     channel to `$FF`; `$ED` overrides). `VELTAB`/`QUANTTAB` verified identical to
     the reference (`$4C18`/`$4C10`). Off-center pan curve is a further refinement.
- **Left to do (behind the flag):** echo/reverb — `$F5`/`$F7` operands are consumed
  but the DSP echo path is off; the ROM engine runs EON=`$07`, EVOL=`$C0`.
- **Diagnostics.** The `coprocessor` MCP tool's status shows `ENG(clean-room)
  songlp/tempo/tickacc/state/activemask/tdurrem` when the flag is set. A/B against
  ground truth by toggling the env var (unset = ROM engine); `dump-spc` (UI or MCP)
  writes a `.spc` whose DSP register file gives per-voice pitch/vol/SRCN.
- **Tunables** (top of `engine.asm`): `REF_NOTE`, `OCT_REF`, `PITCH_OUT_SHIFT`
  (pitch); `TIMER_DIV`, `TEMPO_DEFAULT` (tempo); `CHVOL_DEFAULT` (per-voice level),
  `SGB_MASTER` (`$60` DSP-master target), `FADE_IN_RATE` (base ticks per master step).
- **Bring-up bugs fixed** (mostly SPC700 flag-clobber + spec errors): SBN block
  header is `[len,dest]` not `[dest,len]`; per-instrument pitch base is big-endian;
  `$F7`/`$F5` take 3 operands; two `MOV`/`INCW`-before-branch flag clobbers (froze
  ch0's tempo to 0; made `$00` end-of-track unreachable so frames never advanced).

## SF2 soundfont sample bank (`--sf2`)

A standard SoundFont-2 importer and exporter for the N-SPC sample bank, decoupling
the playable audio (samples + instrument table) from the engine code and the ROM.
Any standard RIFF SF2 can be imported; the output is uploadable to APU RAM at the
fixed N-SPC sample destinations (`$4B00`/`$4C30`/`$4DB0`). Plays with either the
ROM engine (requires `--sgb-bios`) or the clean-room engine (no ROM needed).

**Engine and sample source are independent axes** (controlled separately):
- **Engine:** the ROM's resident engine code (via `--sgb-bios`, default when present)
  OR the clean-room `NSPC_ENGINE` (set `SLOPGB_NSPC_CLEANROOM`, or forced when `--sf2`
  is given with no `--sgb-bios`).
- **Samples:** the ROM's own `$4B00` directory + `$4C30` instrument table + `$4DB0`
  BRR data, OR an SF2-derived bank that **overrides** all three regions.

**Three combinations** (all route through [`SgbCoprocessor::install_nspc`] in
`crates/slopgb-sgb-coprocessor/src/samples.rs`):
1. `--sgb-bios` alone → ROM engine + ROM samples.
2. `--sf2` alone → clean-room engine + SF2 samples (BIOS not required).
3. `--sf2` + `--sgb-bios` → ROM engine + SF2 samples (or clean-room if the env is also set).

**The importer runs as a tier-3 wasm subsystem plugin** (`sf2.wasm`, crate
`slopgb-sf2-plugin`), riding the generic coprocessor ABI — not a plugin-host change.
The conversion logic itself still lives in the shared `slopgb-sf2` crate (std-only,
zero external deps, `forbid(unsafe_code)`), compiled *into* `sf2.wasm` for the guest
side and still linked natively for the exporter (below) and the frontend's `.smpl`
(de)serialize:
- Takes a standard RIFF SF2 file (INFO/sdta/pdta chunks), parses it, and produces
  the three N-SPC memory regions.
- Resamples PCM to the SPC700's rate, BRR-encodes each sample (9-byte blocks,
  brute-force filter×shift per block, minimum error, predictor state threaded).
- Builds the sample directory at `$4B00` (64 entries × 4 bytes: start_lo, start_hi,
  loop_lo, loop_hi, absolute APU addresses) and the instrument table at `$4C30`
  (64 entries × 6 bytes: SRCN, ADSR1, ADSR2, GAIN, base16_hi, base16_lo — base16
  is big-endian, default `$1000`).
- **Not carried by SF2:** the quant/velocity table at `$4C10` is an **engine** table,
  baked into the ROM engine or the clean-room engine; the SF2 does not carry it,
  and [`import_sf2`]/[`export_sf2`] ignore it.

**The `.smpl` cache** (`crates/slopgb-sf2/src/cache.rs`) is the seam between the
cache-hit fast path and the plugin:
- The frontend hashes the SF2 (a 64-bit `std::hash::DefaultHasher` over the
  **content bytes**, hex-encoded, so editing the SF2 in place never serves stale
  cache) and checks `<hash>.smpl` next to the SF2
  file first — a cache **hit** needs no plugin at all: `sf2.wasm` doesn't even have
  to be present, since the cache is just deserialized directly.
- On a cache **miss**, the frontend loads `<plugins_dir>/sf2.wasm` as a
  `slopgb_plugin_host::LoadedCoprocessor`, `set_file`s the SF2 bytes, and calls
  `run_until`; the guest converts via `slopgb_sf2::import_sf2` + `cache::serialize`
  internally, and the frontend pulls the resulting `.smpl` payload back out through
  the coprocessor's `save_state` blob channel and writes it to `<hash>.smpl` before
  deserializing it into the three regions — same on-disk format as before.
- If `--sf2` is given, the cache misses, and `sf2.wasm` is absent or fails to load,
  the frontend logs `--sf2 given but sf2.wasm not found in the plugins dir; no SF2
  samples loaded` and the run proceeds without SF2 samples (ROM/clean-room engine
  samples, if any, are used instead).
- This is a distinct plugin seam from the SGB coprocessor's `spc700.wasm` +
  `w65c816.wasm`: `sf2.wasm` is driven directly by the frontend on `--sf2`, not
  auto-loaded as part of SGB machine bring-up.
- **Format:** magic `SMP1` (4 bytes) + u8 version (currently 1) + three regions in order:
  for each region (dir, instr, brr): u16 dest LE + u32 len LE + `len` bytes.

**The exporter stays native** (`cargo xtask gen-sf2 <program.rom> <out.sf2>` — only
the runtime *import* path moved to the `sf2.wasm` plugin, export did not):
- Decodes a ROM's resident SPC700 BRR samples back to PCM and writes a standard,
  playable SF2 file (loads in fluidsynth/simpler; not GM-compatible).
- Reverses the importer: reads the APU upload table from the ROM, assembles APU RAM,
  and exports referenced samples + instrument table via [`export_sf2`].
- The example soundfont is generated to a scratch path outside the repo (never
  committed, user-ROM-derived); regenerate with this command whenever the source
  ROM changes.

**Known ceilings** (from `crates/slopgb-sf2/src/mapping.rs`):
- Single sample zone per SF2 instrument (no velocity/key splits).
- Mono samples only (stereo not supported).
- No 24-bit `sm24` samples.
- Linear-interpolation resampler (not band-limited).
- ADSR1/ADSR2/GAIN ↔ SF2 volume envelope mapping is lossy (documented in `adsr.rs`).
- Echo/reverb not modeled.
- 64-sample directory maximum (hard limit on N-SPC layout).
