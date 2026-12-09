# Super Game Boy (SGB) presentation

The SNES-side colorization, borders and sound state driven by SGB command
packets, and the ICD2 command-packet receiver in `joypad.rs`. Only
`Model::Sgb` / `Model::Sgb2` with an SGB-flagged cartridge
(`Cartridge::supports_sgb`: header 0x146 == 0x03 and 0x14B == 0x33) activate
the receiver.

**Built from Pan Docs, fullsnes and oracle runs** (`docs/rederivation/sgb-hle.md`,
"Specification" and "Implementation (as built)"), in two halves that follow
the hardware split. The ICD2's side is `joypad.rs`: `Receiver` (a pulse
sampler on P14/P15 that takes one level per pulse and is held until the lines
return to Space), `SgbPort` (the 16-byte packet, the multi-packet command
assembly with the count taken from the header byte, the player select and
MLT_REQ ID, the mailbox of raw packets for an installed coprocessor). The
SNES BIOS's side is `ppu/sgb/hle.rs` and `hle/`: `palettes.rs` (PAL01-12,
PAL_SET, PAL_TRN and the title-table seam), `attributes.rs` (ATTR_BLK,
LIN, DIV, CHR, SET, ATTR_TRN), `capture.rs` (the `*_TRN` capture of the
shades as 2bpp tiles) and `composite.rs` (the 32x28 border map walk, SNES
4bpp tiles, flips, palettes 4-7, colour-0 transparency). Behaviour Pan Docs
leaves open is oracle-only and tagged so in the plan; two gaps (the receiver's
malformed packets, the border's reserved map bits) are specified for a
hardware capture in
`docs/rederivation/sgb-hle/capture-rom-receiver.md` and
`capture-rom-border.md`.

## Wiring

At the interconnect P1 write site (`memory.rs` `io_write`, `0xFF00`),
`Joypad::take_sgb_command()` is drained after the write and forwarded to
`Ppu::sgb_command(&cmd)`. `Ppu::sgb` is an `Option<SgbView>`
(`crate::ppu::sgb`), `Some` on Sgb/Sgb2 and, on a non-SGB model, **only** when
the frontend explicitly calls `GameBoy::enable_sgb_border` /
`install_sgb_border` (the border-only "GBC + initial SGB border" mode, where the
inner screen keeps rendering GBC color). Absent that call every non-SGB model
is a no-op end to end.

`SgbView` (`ppu/sgb.rs`) keeps: the `*_TRN` capture-window clock
(`trn_countdown`, `TRN_CAPTURE_DELAY` = 70_224 cycles = one GB frame, ticked
from `GameBoy::step` through `Ppu::sgb_tick_trn` on the machine clock whatever
the GB LCD is doing), the recomposited `border_fb`, the boot-intro/cross-fade
state (`fade`, `fade_from`, `fade_pending`), the ICD2 `char_rows` queue and
`data_trn_seq` counter the coprocessor drains, and the sound/flag/JUMP/payload
state. The command-driven state is `SgbHle` (four palettes with a shared
colour 0, the 20x18 attribute map, the mask, the last rendered shades, the
pending `Transfer`, the system palettes, the attribute files, the border
tiles and map). Files: `ppu/sgb.rs` (struct, wrappers, frame boundary),
`ppu/sgb/hle.rs` and `hle/` (the commands and the composite),
`transfer.rs` (capture clock, queues), `fade.rs`, `defaults.rs`.

## Default border (original — no BIOS needed)

On real hardware the SGB's built-in border lives in the SNES-side firmware and
is uploaded by SNES code. The border is **core** HLE: core runs no SNES CPU at
all, and even with the SGB coprocessor plugins installed the SNES firmware ROM
is not shipped and never executes (the coprocessor installs clean-room firmware
into the `$8000-$FFFF` program area instead), so a plain DMG game would
otherwise show no border. `ppu/sgb/defaults.rs`'s `default_composite` instead
draws an **original**, procedurally-generated frame (a neutral slate backdrop, a
steel-blue beveled bezel around the GB inset, and a thin outer edge line — plain
rectangle fills, `outline()`). **No Nintendo artwork is embedded or copied.**
Seeded in `SgbView::new()` so `sgb_border()` is valid from power-on. Shown until
a ROM's CHR_TRN+PCT_TRN lands, then the ROM border takes over.

## Boot intro & cross-fade (presentational)

`ppu/sgb/fade.rs::apply_fade` blends the border in over `FADE_LEN` (24) frames
at the frame boundary, driven by a `fade` counter (linear, settles exactly at
100% target). Two triggers:

- **Boot intro** — `new()` sets `fade = FADE_LEN`, `fade_from = black`, so the
  default border fades up from black over the first ~0.4 s.
- **Cross-fade** — every CHR_TRN or PCT_TRN capture that lands (at its
  window's end, or run early by the next `*_TRN` command), and a BIOS border
  install, sets `fade_pending`; the next frame boundary snapshots the old
  surface into `fade_from` and restarts the fade, cross-fading old → new. A
  half landing alone fades too, though the built-in border still shows (only
  the inset moves). Oracle only: probes F01-F18 in
  `docs/rederivation/sgb-hle/oracle-probes.tsv`.

The blend covers the whole surface (inset included) — the intended "fade the
border in" effect, and a brief, barely-visible ghost of the live screen during
a mid-game border swap (games change borders rarely). It is **purely
presentational**: nothing is serialized (a loaded state resolves to a settled
border — a load leaves `fade` at 0), and it never touches `frame()`.

`ATRC_EN` ($0C) — the SGB "attraction" flag — is decoded and exposed via
`sgb_flags()`. Its documented role is the firmware's idle attraction *demo*
(a SNES-side animation slopgb does not emulate), **not** the per-border fade, so
the boot intro / cross-fade is not gated on it (it always plays).

## Optional user-supplied SGB BIOS

`GameBoy::load_sgb_bios(&[u8])` (`lib/sgb_api.rs`) is the single BIOS entry
point; the frontend loads a user-owned SGB image (`--sgb-bios <path>` /
`SLOPGB_SGB_BIOS`) and hands the bytes here. The image goes to whatever fills
the SNES coprocessor slot (`AudioCoprocessor::load_bios`, see
[sgb-audio.md](sgb-audio.md)); the border and title-to-palette half would reach
`Ppu::sgb_install_border` / `Ppu::sgb_apply_bios_palette`, but the two locators
(`sgb_bios_border` / `sgb_bios_palette` in `lib/sgb_api.rs`) return `None`
because a checked structure of the firmware image is not documented, so the
original default border and neutral palette stand. Nothing Nintendo-derived is
committed to this repo. Pinned by
`lib_tests/sgb.rs::load_sgb_bios_keeps_default_border_off_sgb_noop`.

## The audio + SNES-RAM seams (where core stops)

Core **decodes and queues; it never synthesizes**, because it emulates no SNES
chip. Every SNES-side capability arrives as a wasm plugin: with no
`spc700.wasm` + `w65c816.wasm` in the `--plugins` dir (or either disabled in
Options→Plugins) the coprocessor slot stays empty and an SGB machine plays no
SGB music. The Game-Boy-side SGB presentation (border, palettes, MASK_EN,
ATTR/PAL, MLT_REQ) is `joypad.rs` and `ppu/sgb/hle.rs` above and does not
depend on the coprocessor slot. Pinned by
`sgb_commands_are_consumed_cleanly_with_no_coprocessor` and
`gb_audio_plays_and_sgb_sound_commands_add_nothing_with_no_coprocessor`. The
plugin side is [sgb-audio.md](sgb-audio.md); the ICD2 crossing is
[sgb-icd2.md](sgb-icd2.md).

Exposed on `GameBoy`, read-only / drain:

- `sgb_take_sound_event() -> Option<SgbSound>` — drains the SOUND ($08) queue.
- `sgb_sou_trn_data() -> Option<&[u8]>` — the SOU_TRN SPC700 program.
- `sgb_take_data_snd() -> Option<Vec<u8>>` — drains DATA_SND ($0F) packets.
- `sgb_data_trn_data()` / `sgb_obj_trn_data()` — DATA_TRN / OBJ_TRN payloads.
- `sgb_flags() -> Option<SgbFlags>` — ATRC_EN/TEST_EN/ICON_EN/PAL_PRI + JUMP.

An installed coprocessor reaches the same state through a trait rather than
those accessors: `poll` hands it a `&mut dyn sgb::SgbCommandSource`
(`sgb/mod.rs`), which mirrors the list above and adds three seams no `GameBoy`
accessor exposes — `take_packet` (the raw 16-byte ICD2 packet tee),
`take_char_row` (the `$7800` character-row stream) and `data_trn_seq` (the
DATA_TRN change counter, so a consumer re-hashes a 4 KB payload only on an
edge).

## Save-states

The view's portion of the PPU stream is `SgbView::write_view_state` /
`read_view_state` (palettes, attribute map, mask, shades, pending transfer
tag, capture window, system palettes, attribute files, border tiles and map,
the OBJ / SOU / DATA seams, the DATA_SND and SOUND queues, the flags, JUMP);
the port's portion of the joypad stream is `Sgb::write_sgb_state` /
`read_sgb_state` (the command buffer, bit index, receiver latch, players,
mailbox). Both keep the layout of the v4, v7, v9 and v10 SGB fixtures, which
load and run on. The border surface and the fade
are derived, not saved (the surface is recomposited after a load, a loaded
state resolves to a settled border); the SNES-fed pad bytes are transient;
`char_rows` and `data_trn_seq` are transient too (a live coprocessor
re-streams every frame). The whole-machine stream is `STATE_VERSION` 33
(`docs/ui-state/save-states-and-link.md` § Format versions).

## Golden-safety

`Ppu::sgb` is `None` on every model the golden set runs (`Dmg` / `Cgb`): the
golden path builds a plain `GameBoy::new` and never calls `enable_sgb_border`
(pinned by `cgb_border_enables_a_border_surface_off_the_golden_path`). Every
SGB path (`dmg_shade`, the shade record, `sgb_frame_boundary`, `sgb_tick_trn`,
the border) is gated on that `Some`, and the state stream carries a
single `bool(false)` when `None`, so DMG/CGB output is byte-identical.

## Deferred / not emulated here

- **Boot jingle**: the SNES boot sound, not emulated (the border boot intro is).
- **Real firmware border/palette extraction**: the `--sgb-bios` plumbing is wired
  through to the two `Ppu` seams; only the locators are missing.
- **Per-game Nintendo palette table**: deliberately not shipped (legal).
