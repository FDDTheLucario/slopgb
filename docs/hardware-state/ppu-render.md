# PPU — window, fetch, OAM scan, mealybug, OAM bug

## Dot-serial OAM scan

`ppu/mod.rs` §Dot-serial OAM scan.

- Entry `i` is latched + evaluated at dot `2i+3` (gbctr; `scan_latch_dot` anchoring pinned by gambatte oamdma/late_sp* + sprites/late_sizechange* per-slot races).
- Per-entry LCDC.2 sampling, off a one-dot-old snapshot (`Ppu::scan_obj_size`,
  taken at the end of each dot in `Ppu::tick`) rather than the live `eff` bit.
  **DMG reads the snapshot alone; CGB reads it OR'd with the live bit.** Our FF40
  commit lands two dots earlier on DMG than on CGB, so the snapshot puts the DMG
  scan sample on the same phase relative to the write that CGB's live read
  already sits on — a write on an entry's own latch dot loses the race on DMG.
  On CGB the OR only differs from the live bit on the dot the commit lands, and
  there it resolves TALL whichever way the bit moved. Pinned by the gambatte
  `late_sizechange*` / `late_sizechange2*` per-slot ladders (sp00/sp01/sp02/sp39
  = latch dots 3/5/7/81, write dot stepped 4 per rung, both write directions);
  the four boundary rungs `late_sizechange_{sp01,sp39}_2` (shrink) and
  `late_sizechange2_{sp01,sp39}_1` (grow) sit at the same write and latch dots —
  their ROMs differ only in the two swapped LCDC constants — and all four select
  the sprite, which is what forces the OR rather than a second sample dot. Whole
  family green: 20/20 DMG, 20/20 CGB. Unit test:
  `oam_scan_obj_size_sample_lags_the_commit_on_dmg`.
- The *fetch*-time LCDC.2 re-read belongs to the object fetch, being rederived (see "Mode-3 fetch grid").
- Double speed: the scan reads the live bit alone. Entry `n` takes an LCDC.2
  write sampled at `p = 3 + 2n` and misses one at `5 + 2n`, shrinking or
  growing — the single-speed cut-off in `p` (gambatte
  `late_sizechange{,_sp00,_sp01,_sp39}_ds_{1,2}` and
  `late_sizechange2_sp{00,01,39}_ds_{1,2}` [cgb04c]). Unit test:
  `ds_obj_size_write_reaches_entry_n_when_sampled_by_p_3_plus_2n`.

The cgb04c-only late_sp rows run on the post-boot LCDC `$91` (objects off) and still read an object-length mode 3: CGB fetches objects whatever LCDC.1 says (see "CGB fetches with LCDC.1 clear" below). strikethrough's 7-px residue is an undocumented glitch sprite (see `smallsuites.rs`) — don't chase it.

## Window machine

`ppu/render/window.rs`.

- **A mid-line LCDC.5 clear ends the window on the next fetch's first dot.**
  SameBoy decides window-or-BG on the fetch's first dot, so a fetch already past
  its first dot when the render view takes the clear still draws the window
  (`Render::win_end_pending`; traced on gambatte `on_screen/wx17_weoff_wxA5_weon`
  [Cgb] line 16: the clear lands on cfl 200, the fetch whose first dot was 199
  is a window tile, x 104-111). Lifted that row (+1/−0). The arms that abandon
  a window fetch which has not put out a pixel yet stay: SameBoy keeps that
  fetch too and so reads mode 3 on `late_disable_scx{2,3,5}_1` and
  `late_disable_{,scx5_}ds_1` [Cgb], where the CGB captures want mode 0 — the
  early-abort behaviour is hardware, not SameBoy.

- WX comparator runs every dot, including the 8-dot prefill. Match position by WX value:

  | WX value | Match dot/column |
  |---|---|
  | WX 0-7 | pause-aware dot `WX+6` (sprite stalls shift it via `pos_dot`) |
  | WX >= 8 | `lx == WX-7` |
  | WX <= 166 | (upper bound; above this never matches) |

- Rising-edge only (`win_match_prev`); checked **before** the same-dot sprite trigger (window start wins).
- `win_line` is the window's row counter (`0xFF` at frame start, `++` per activation, so same-line retriggers draw the next row).
- LCDC.5 off mid-line aborts at the eff commit, with the BG resuming on the live column `(scx+x+1-cgb)/8` (`window_abort_render`; `window_abort_flags` carries the pre-draw / DMG-abort classification).
- A pre-draw abort needs a window armed for the line (`wy_triggered`): with WY never matched an LCDC.5 clear changes nothing. Without that guard the CGB pre-draw arm skipped `SCX&7` pixels on unarmed lines — cgb-acid-hell line 71 (6 of its 8 px).
- WX=166 on DMG never starts in-line — instead a 2-dot freeze + carryover into the next line's mode-3 start (`win_start_pending`, window drawn from col 1).
- A WX match while drawing injects one color-0 pixel when it lands on a window tile boundary (mealybug "reactivation").
- WX=0 start adds `SCX&7+1` discards.

### WY sampling

- The window-Y latch is SameBoy's frame-sticky `wy_triggered`, set by
  `Ppu::wy_check` when the window is enabled and WY equals the line. The
  compare runs every fourth dot from the LY change
  (`line_clock::wy_compare_dot`; CGB skips line 0's first), so a mid-line WY
  write still reaches this line's window; a CGB WY write or LCDC.5 enable
  lands two dots after its M-cycle ends (`Ppu::wy_check_scheduled_tick`).
  Rules and evidence in [`ppu-window-wy.md`](ppu-window-wy.md).

### Mid-mode-3 palette writes

- DMG: a palette register reads `old | new` on the dot its write is sampled on (`p`; the pixel popping on that dot) and the written value from the next, the dot an LCDC write lands on (`line_clock::dmg_palette_blend_lag`). Read off the mealybug `m3_bgp_change` DMG-blob photograph: pulses to a darker shade are thirteen pixels wide, to a lighter one eleven.
- DMG: the first pixel is latched after the write of its own dot. It shows a palette write's value where any other pixel shows the blend, and an LCDC.0 write a dot ahead (`Ppu::first_pixel_latch`): age `m3-bg-bgp-dmgC.png` lines 9, 21, 32, 44, gambatte `dmgpalette_during_m3_scx1_4` [dmg08], mealybug `m3_lcdc_bg_en_change` (DMG-blob photograph, lines 16-23). The latch is the pixel's: OBP0/OBP1 and LCDC.1 (both directions) go through it too, on every DMG-family model, with no capture of their own (docs/rederivation/ppu-pipeline.md, "De-bias: ROM-source analysis").
- Eight gambatte `dmgpalette_during_m3` ROMs [Dmg] differ from that rule by the blend pixel of their `$FF` → `$00` write and nothing else: a `_dmg08.png` is gambatte's own single-instant frame, not a capture, and cannot hold the blend the photograph shows. The four `halt/lycint_dmgpalette_during_m3` ROMs have only an untagged `.png` that `Model::Cgb` reproduces pixel for pixel (CGB HALT wake, CGB palette instant). All twelve are exempt from the gambatte matrix (`tests/gbtr/gambatte/dmg_palette.rs` lists them with the evidence). Evidence and row tables: [`line-start-timeline.md`](line-start-timeline.md), "Palette writes on the DMG".
- CPU CGB D/E (`Model::CgbE`, `Model::Agb`), single speed: a palette write shows one pixel earlier than on CPU CGB C — see [`line-start-timeline.md`](line-start-timeline.md) "CGB E and the AGB".
- WX commits to the pipeline 1 dot later than the palette strobe (`stage_write` FF4B dots+1, pinned by m3_wx_4/5/6_change).

## Mode-3 fetch grid

`ppu/render/mode0.rs` `fetcher_step`. The pipeline's register-sampling
instants, the object fetch's dots and abort rules, the fine-scroll discard and
the mode-3 end anchors are being rederived
([`docs/rederivation/ppu-pipeline.md`](../rederivation/ppu-pipeline.md));
their entry points are in `ppu/render/pipeline.rs`. What stays as built:

- LCDC.1 gates sprite pixels at the mix as well as the fetch
  (m3_lcdc_obj_en_change).
- **DMG with LCDC.1 clear: the line times bare.** The OAM scan still selects
  objects, but none is fetched, so every object-keyed rule asks whether
  objects are *fetched*, not merely selected: `Ppu::line_fetches_objects`
  (the late-WX un-catch in `window.rs`). CGB keeps the selection, since it
  fetches regardless of LCDC.1. Invisible while OAM powered up zeroed; real
  DMG OAM powers up as noise ([power-on-ram.md](power-on-ram.md)), and the
  gambatte `scx_during_m3` and `window/late_wx_scx{3_2,5_1}` [dmg08]
  references (OBJ off) were captured on a unit whose power-on OAM puts entry
  37 (Y=14) on lines 0-5. Unit test: `dmg_obj_off_frame_ignores_power_on_oam`.
- **CGB fetches with LCDC.1 clear.** CGB always fetches a line's selected
  objects; LCDC.1 only hides their pixels at the mixer (`output_pixel`), so
  mode 3's length does not depend on it (`Ppu::obj_fetch_enabled`). Ten
  cgb04c rows read an object-length mode 3 with the bit clear and none reads
  a short one: `sprites/late_disable_ds_1` (clear since VBlank),
  `sprites/enable/late_disable_ds_{3,4}` (cleared a line earlier), and the
  `oamdma/late_sp*` rows, which never set it (LCDC stays the boot `$91`).
- The OBJ **alignment** penalty is measured off whichever tile grid the fetcher
  is on (`Ppu::penalty_pos`). A **WX 0-7** window owns the fetcher from before
  the first pixel pops, so its own column (origin `WX - 7`) sets the tile phase
  for the whole line. Pinned by the gambatte `space/10spritesPrLine_wx{0..7}_m3stat_ds`
  ladder: ten sprites one tile apart shed exactly 10 dots per step of WX.
  Unit test: `obj_alignment_follows_a_left_edge_window_grid`. A mid-line
  window start moves objects onto the window's grid; evidence table in
  [`line-start-timeline.md`](line-start-timeline.md) ("Mode-3 exit on object
  and window lines"). Unit tests: `ppu/render_tests/derived_exit.rs`.
- The BG fetcher free-runs through every sprite stall (prefill included), with
  the line's first push waiting for the pause-aware startup walk
  (`push_allowed`).
- The CGB `tile_sel` glitch read (`Ppu::tile_data_read`, armed by
  `tile_sel_glitch` on the dot the render view takes an LCDC.4 change): the
  read on that dot returns the tile number when the step formed its address in
  the $8000 area and the last byte read in that area otherwise. Pinned by age
  `m3-bg-lcdc` line 64 and mealybug `m3_lcdc_tile_sel{,_win}_change2` [Cgb].

## Mealybug ppu state

Status of the `m3_*` ppu_state tests:

| Status | Tests |
|---|---|
| Pixel-perfect | every leg with a reference (`_dmg_blob` for [Dmg], `_cgb_c` for [Cgb]) |

The mid-mode-3 LCDC legs follow the pipeline's sampling schedule, being
rederived ([`docs/rederivation/ppu-pipeline.md`](../rederivation/ppu-pipeline.md)).
The photos behind each cut-off are tabulated in
[`line-start-timeline.md`](line-start-timeline.md), "Render-register writes".

## DMG OAM corruption bug

- Implemented via `Ppu::oam_bug` + `Bus::tick_addr` / `read_inc`.
- DMG-family only; suppressed while halted / during OAM DMA.
- Window + patterns are CRC-calibrated against blargg `oam_bug/` — all green. The 7-timing_effect single overruns its own text buffer and is exempt (`DEFECTIVE` in `tests/gbtr/blargg.rs`); its test passes in the combined ROM, and in the single with the text mirror stubbed.
- A read corrupts only the accessed row: its first word becomes `b | (a & c)` and its tail copies the preceding row, as a write does (Pan Docs "OAM Corruption Bug": read corruption "works similarly to a write corruption"; objects 0 and 1 are not affected). `oam_bug_read_pattern` used to write the glitched word into the preceding row too; no hardware ROM pins that (blargg `oam_bug` 1-6 and 8 trace byte-identical OAM either way), and on power-on OAM it rewrote row 0 from rows 1-2 under age `oam-read-dmgC-cgbBC`, which passes on hardware. Pinned by `oam_bug_read_on_row_one_leaves_row_zero_intact`.
- Read during increase (`oam_bug_read_increase`): Pan Docs' pattern, the preceding-row rewrite on rows 4-18 only, then the read pattern; oracle probes on every row agree.
- The DMG write that lands in a line's first M-cycle (dots 0-3, the scan's row 0; `oam_write_line_start_glitch`): row 0 takes Pan Docs' write formula with b = the written row's first word and c = the word written, and the written row's other three words. The operands are oracle probes ([rederivation/small-items.md](../rederivation/small-items.md)); age `oam-write-dmgC` pins only that the glitch exists.
- The internal cycle of CALL, RST and LD SP,HL drives SP (after LD SP,HL's move) onto the address bus (`push_internal_cycle`; gbctr).

## Post-boot VRAM (boot logo)

- Post-boot VRAM holds the boot logo *tile data* (incl. the (R) tile `$19`, except on the DMG0, whose boot ROM has no ® (Pan Docs, Power Up Sequence); `install_boot_logo_vram`), decompressed from the logo the boot ROM accepts (`Interconnect::boot_logo`: the standard one for a cart without it).
- Do: leave the DMG logo tile-**map** rows uninstalled — the pinned gambatte reference PNGs predate initial-VRAM modelling (see the doc comment; installing them fails the 14 `scx_during_m3/old` [Dmg] rows, `docs/rederivation/boot-and-power-on-data.md` de-bias item 17), and gambatte's `_blank` halt ROMs are judged on the top tile row only.

## Frame skip and CGB boot palettes

- The first frame after an LCD enable is presented blank (`Ppu::frame_skip`, Pan Docs LCDC.7 / SameBoy frame-skip) — frame-compare harnesses must sample >=2 vblanks after the ROM's re-enable.
- A DMG cart on a CGB / AGB gets the compatibility palettes the boot ROM chooses (`interconnect/boot/palettes.rs`; Pan Docs "Power Up Sequence", "Compatibility palettes"). The choice, read out of the dumped `cgb_boot.bin` (the tables are identical at the same addresses in `cgbE`, `cgb0`, `cgb_agb`, `cgb_agb0`):
  - **Licensee** (`$0475`): old licensee `$01`, or `$33` with new licensee "01". Every other cart gets palette ID 0: BG `7FFF 1BEF 6180 0000`, OBJ0 and OBJ1 `7FFF 421F 1CF2 0000`.
  - **Title checksum** (`$0490`): the 16 bytes `$0134-$0143`, the CGB flag included, summed mod 256 and kept at `$D000`. Its position in the 79-entry table at `$06C7` is the palette ID; not listed → ID 0.
  - **Fourth letter** (`$04AF`): entries 65-78 also look up `$0137` in three rows of 14 at `$0716`; a match in row `r` gives ID `entry + 14r` while that is below 94, no match gives ID 0.
  - **Palettes** (`$04D0`, `$04E9`, `$0564`): the ID's byte at `$0733` picks one of 29 OBJ0/OBJ1/BG triples at `$0791` (offsets into the colour table at `$07E8`, a few straddling two of its palettes) and, in bits 5-7, whether OBJ0 takes its own palette or BG's and OBJ1 its own, OBJ0's or BG's. `$05E6` loads OBJ0 + OBJ1 then BG0 (BCPS `$C8` / OCPS `$D0`, mooneye `misc/boot_hwio-C`); every BG palette is already white from the logo's fade. "TETRIS" sums to `$DB`, entry 5: `7FFF 03FF 001F 0000` on every layer.
  - **Manual choice** (`$0589`, every logo frame): a held d-pad direction alone or with A or B (joypad code at `$08E4`) installs the palette byte at `$08F0` instead. `GameBoy::new_holding` takes the held buttons; the frontend's `--cgb-palette` ([`../ui-state/startup-and-boot.md`](../ui-state/startup-and-boot.md)). Any held button also sets IF bit 4 (the boot ROM's joypad read selects each row).
  - **Logo map** (`$05F5`): a Nintendo cart whose checksum is `$58` or `$43` also gets the DMG logo's tile map (`$03DA`: tiles `$01-$0C` at `$9904`, `$0D-$18` at `$9924`, `$19` at `$9910`), and hands off with HL `$991A`. B holds the checksum for any Nintendo cart (`$00` otherwise); the AGB's `inc b` adds 1 and sets Z/H from it.
  - The choice runs for every cart before the LCD is on and its tail after the last frame wait, so it moves the hand-off: [`ppu-timing.md`](ppu-timing.md), "The palette choice".
  - HRAM (the logo copy at `$FF80-$FFAF`, the stack) and WRAM bank 2 (the scratch, including the 30 shuffled sets and the 96 palette windows they address): installed as the boot ROM leaves them ([power-on-ram.md](power-on-ram.md), "Boot ROM residue").
- Hand-off palette RAM splits on the **cart's** CGB flag, not the hardware (`apply_post_boot_state`). A DMG-flagged cart takes the compatibility palettes and leaves BCPS `$C8` / OCPS `$D0`; a CGB-flagged cart never reaches that code and inherits the logo's last frame (`$0262` in the fade at `$031C`, in vblank): every BG palette white, BCPS wrapped to `$C0` by its 64 writes, one OBJ byte cleared (byte 0, the low byte of palette 0 colour 0), OCPS `$C1`. The OBJ bytes the boot ROM never writes (all but byte 0 for a CGB-flagged cart, palettes 2-7 for a DMG one) hold power-on contents, drawn by the power-on RAM model ([power-on-ram.md](power-on-ram.md)). `misc/boot_hwio-C` is itself DMG-flagged, so it pins only the compat arm; `tests/bootrom.rs` holds both to the dumped boot ROMs, and `cgb_flagged_cart_keeps_the_boot_logo_palettes` to the values. (A CGB cart's BG palette 0 had been `0000 5294 2108 FFFF`, BCPS `$C8`: what the gambatte ROMs write themselves at line 0 dot 0, not the hand-off.)
- `tests/bootrom.rs` (`cgb_boot_rom_hands_off_like_the_direct_install`) runs the dumped CGB, CGB E and AGB boot ROMs from power-on over a cart down each path above, and on the CGB over every palette ID and held combination, and holds the post-boot install to their hand-off: registers, LCD position, DIV, I/O, VRAM, OAM, palette RAM, HRAM and WRAM, both machines starting from RAM filled with `$FF`. Pan Docs' "If the ID is either $43 or $58" is the title checksum (`$D000`), not the ID.

## PPU interrupt raising

- The PPU raises STAT/VBlank IRQs via `Ppu::write`'s return value (single drain).
- When adding a PPU register path, OR the returned IF bits into `intf` like the existing interconnect call sites.

## Mid-mode-3 SCY, SCX and the BG map

The sampling of SCX and SCY by the fetcher, the BG map column and the
fine-scroll discard are being rederived
([`docs/rederivation/ppu-pipeline.md`](../rederivation/ppu-pipeline.md)); the
entry points are in `ppu/render/pipeline.rs`. The photos and gambatte rows
behind each cut-off are in the plan's evidence map.
