# slopgb game-accuracy targets

> Last verified **2026-12-06**:
>
> - Every CRC32/MD5/SHA1 below re-matched against the No-Intro DATs
>   "Nintendo - Game Boy" / "Nintendo - Game Boy Color" **v2026.11.14**
>   (libretro-database).
> - Every quirk rationale is sourced. The sources are the gbdev wiki page
>   [Tricky-to-emulate games](https://gbdev.gg8.se/wiki/articles/Tricky-to-emulate_games)
>   (revision 1236, including its "Game bugs" section) and endrift's
>   ["Holy Grail" bugs](https://mgba.io/2017/05/29/holy-grail-bugs/) /
>   [revisited](https://mgba.io/2018/03/09/holy-grail-bugs-revisited/) posts.
> - "slopgb coverage" names the test-ROM rows that exercise the same hardware
>   behaviour; current pass counts are in
>   [`hardware-state/test-status.md`](hardware-state/test-status.md).

## What this list is for

slopgb ships an automated, deterministic test-ROM battery: the mooneye
acceptance suite and the broader game-boy-test-roms collection (see
`test-status.md` for counts). Those suites are a hard pass/fail oracle for
documented CPU/PPU/APU/timer/MBC edge cases.

What they cannot cover is the behaviour of real commercial games. There is no
public golden-frame oracle for "does Pokemon Crystal's clock advance" or "does
this raster split land on the right line". This document complements the
battery with commercial (and a few homebrew/demoscene) titles whose observable
behaviour exercises tricky hardware corners, to be checked by a human running
the game.

## Legality

The CRC32/MD5/SHA1 values here are **public preservation metadata** from the
**No-Intro** datfiles as redistributed by the **libretro-database** project.
This file **does not contain, host, or link to any ROM image.** Supply your own
**legally dumped cartridges**, hash your dump, and match it against the table.
A mismatch means a different revision or region, and the notes may not apply.

---

## Titles with a documented hardware quirk

Each quirk below is the cited source's description. "slopgb coverage" names
the passing test rows that pin the same behaviour, or says where slopgb is
known short of it.

| Title | Platform | Quirk (source) | slopgb coverage | CRC32 | MD5 | SHA1 |
|---|---|---|---|---|---|---|
| Pinball Deluxe (Europe) | Game Boy | Needs STAT IRQ blocking, and dispatch to the right handler when the low bit of IF & IE changes in the first 3 cycles of interrupt processing (a VBlank landing while STAT dispatches); otherwise the playfield corrupts. (wiki; Holy Grail posts) | mooneye `ppu/stat_irq_blocking`, `interrupts/ie_push`; gambatte `irq_precedence` | 02864C32 | FA4AF656B09274E5B8139BE0A3A39A2C | A99D8A9880ED79B40766B3A532F8A165171CA450 |
| Pinball Fantasies (USA, Europe) | Game Boy | Same engine and same requirement as Pinball Deluxe. (wiki; Holy Grail posts) | **Verified in game (DMG, 2026-12-07):** plays without a crash. In play STAT=$60 (LYC=$7E for the status-bar switch in the STAT handler 00:132C, the OAM source set at 00:1248) runs beside a timer interrupt (TAC=$FC, handler 00:12E4, `ei` at 00:12E8). Two dependencies, each confirmed by forcing it off in a scratch build (the stack runs away in the STAT handler's mode wait at 00:1359): line 127's OAM rise must be blocked by line 126's LY=LYC source, and a pending timer request must lose the vector to an OAM STAT rise inside the dispatch (IF read after the low push). The VBlank-over-STAT case at line 144 also occurs but is not the one that crashes it. Kernels: `tests/game_quirks.rs` `pinball_lyc_line_blocks_the_next_lines_oam_interrupt` (gambatte `lycm2int/lycm2int_m2irq_*`), `pinball_stat_rising_during_dispatch_takes_the_vector` (gambatte `irq_precedence/late_m0irq_vs_tima_*`); game: `tests/game_library.rs` `pinball_fantasies_survives_play` | F056A911 | 3496B0CAB86AE1981142C0DDB9AE6183 | 58243F69598F2119F42DC4B35E89F04F92BB6D72 |
| Altered Space - A 3-D Alien Adventure (USA) | Game Boy | Needs STAT IRQ blocking (with several STAT sources enabled, all must be false for a cycle before another STAT IRQ gets through); otherwise graphics corrupt. (wiki; Holy Grail posts) | mooneye `ppu/stat_irq_blocking` | 141675D3 | 012EE0A196C03CCA91A43A9EADBECFB6 | CA586C59B2473A8BEC2F0F37504CB74E3A1E4D11 |
| Prehistorik Man (USA, Europe) | Game Boy | Title-screen scroll text uses mid-scanline BGP writes, shifted horizontally by sprite-evaluation delay; also uses envelope "zombie mode" to change volume without restarting a note. (wiki) | Not run in game. DMG BGP writes during mode 3 follow the rule derived from the mealybug `m3_bgp_change` photograph and age `m3-bg-bgp` (`line_clock::dmg_palette_blend_lag`); the gambatte `dmgpalette_during_m3*` ROMs are exempt, their references not being what a DMG shows (`tests/gbtr/gambatte/dmg_palette.rs`; `hardware-state/hardware-pass-plan.md` workstream B). Zombie mode: same-suite `channel_*_nrx2_glitch` pass | C5204156 | 64F43161EB16EB1BE99262C36867BC79 | 1139D6B799B8585BBB7868BD3BCA5BA9DEA4EEF5 |
| Road Rash (USA, Europe) — the **Game Boy** release | Game Boy | Runs only on monochrome systems: depends on a STAT write briefly enabling all STAT IRQ sources (fixed on CGB/AGB). (wiki) The GBC re-release is a different dump (CRC 11025EEB, MD5 F5767F97F44365B703EAE78AFB7562E6). | **Verified in game (2026-12-07):** the first race runs on DMG; on CGB the race screen stays blank. The VBlank handler writes LYC=0 (00:0BF1), IE=$03 (00:0BF5) and STAT=$40 (00:0BF9) on LY 147; on DMG the write raises a STAT interrupt there, which starts the handler chain 00:09C9 → 00:0A46 → 00:0A77 (per-line HBlank). Kernel: `tests/game_quirks.rs` `road_rash_stat_write_in_vblank_interrupts_on_monochrome_only`; game: `tests/game_library.rs` `road_rash_race_runs_its_raster_chain`. DMG FF41 write rule: gbmicrotest `stat_write_glitch_*`, gambatte `lycEnable/lcdoff_lycirqen`, `m0enable/lycdisable_ff41*` | 88EDC83D | 71AF355CBF7B8C7FE30F509803BBCED6 | 488E699490598234E762ECF864C75EDCB1BC6066 |
| Zerd no Densetsu (Japan) | Game Boy | Same monochrome-only STAT-write dependency as Road Rash. (wiki; Holy Grail posts) | as above | 492EDB36 | FD280448AE0F60BAE1D10016A87FC1ED | 8DB8AD90505D9A2B4485E903B9F5D67BB9C0C149 |
| Smurfs, The (USA, Europe) (En,Fr,De) (Rev 1) (SGB Enhanced) | Game Boy | The SGB version relies on the HALT bug's double opcode read (IME=0, interrupt pending): at $0E3A, `76 F0 8C` runs as `halt / ldh a,[$fff0] / adc h`, and the game needs the `adc h`. (wiki) | **Verified in game (SGB, 2026-12-07):** boots. About frame 35, `rst $20` (00:0020 clears $FF8C) reaches the wait at 00:0E3A with IME=0 and VBlank pending; the halt bug runs `ldh a,($F0) ; adc h` and A=$C0 ends the loop (read once, the game hangs). Kernel: `tests/game_quirks.rs` `smurfs_halt_bug_reads_the_next_opcode_twice`; game: `tests/game_library.rs` `smurfs_boot_wait_exits_through_the_halt_bug`; blargg `halt_bug`; mooneye `halt_ime0_*` | 8B5BCDE7 | A574E5F7119B31E5112221C3A0ADA813 | A0D6A85331FB034F68F05629A5FF85E13ADAB205 |
| Mr. Do! (USA) | Game Boy | Relies on the LY=LYC bit not changing from 1 to 0 while the LCD is off. (wiki) | **Verified in game (2026-12-07):** starting a game waits for LY=LYC=$91 and turns the LCD off (00:14BA → 00:2DF8), then 00:2FAD calls the same wait (00:2E02: LYC=$91, STAT bit 2 polled at 00:2E06) with the LCD still off; it returns because the bit held 1. Kernel: `tests/game_quirks.rs` `mr_do_lyc_flag_holds_while_the_lcd_is_off`; game: `tests/game_library.rs` `mr_do_starts_a_game_with_the_lcd_off`; mooneye `ppu/stat_lyc_onoff` | A1122FC0 | 65E455737DF458E59CC7B0892B95E6CD | 1262A3119E7D7CB724863AFA0AC467756F2FE611 |
| Alone in the Dark - The New Nightmare (USA) (En,Fr,Es) | Game Boy Color | Hi-colour: rewrites GBC background palettes between scanlines. (wiki) | **Verified in game (2026-12-07):** the title and opening stills draw without banding. In double speed timer interrupts, re-armed through TIMA after each burst (here every two lines), run the handler at 00:1C85, which sets BCPS=$80 (00:1C8C) and jumps to generated WRAM code that polls STAT for mode 0 and writes 32 bytes to BCPD with `ld (hl),n`, the last one or two in the next line's OAM scan; every burst lands whole. Kernel: `tests/game_quirks.rs` `alone_in_the_dark_palette_bursts_land_between_lines`; game: `tests/game_library.rs` `alone_in_the_dark_hicolour_bursts_land`; gambatte `cgbpal_m3/*` | C145C036 | D97055E4A2FD4624FC924C4834ACE35E | A348AEAC500D0D8FDAF90F5277631A026504FF44 |
| Warriors of Might and Magic (USA) (En,Fr,De) | Game Boy Color | Status bar drawn with mid-screen SCX/SCY changes; sets WX=0, which on GBC hides the window (the game fills it with garbage). (wiki) | **Verified in game (2026-12-07):** the status bar is clean. The LY=LYC handler at 00:3202 writes LCDC=$ED (BG map $9C00, window on), SCX=0 and SCY=0 in line 121's OAM scan; the VBlank code at 00:086A sets SCX, SCY, WY=0, WX=0 and LCDC=$87 (window off). The window stays hidden because WY=LY arms it only while it is enabled (gambatte `window/late_enable_afterVblank_*`), not because of WX=0: CGB does draw a WX=0 window (mealybug `m3_window_timing_wx_0`, CGB C capture). Kernel: `tests/game_quirks.rs` `warriors_status_bar_split_and_unarmed_window`; game: `tests/game_library.rs` `warriors_status_bar_hides_the_window`; gambatte `scx_during_m3/*`, `scy/*` | EF9F5BEA | F0656CF3AA3D6B539FB1B7DA0FD27617 | 06163ACAD95D6AB87FFCD56F18B37C8C9E37A6EC |
| Shantae (USA) | Game Boy Color | Plays a sound effect with GBC hardware sweep (differs from DMG), and stops it with an envelope write without a restart (zombie mode). (wiki) | same-suite APU rows on their verified CGB revisions (sweep, NRx2 write glitch) | E994B59B | 028C4262DBB49F4FC462A6EB3E514D72 | 520E48C50F6E997FCD841CA368FC9ABC1DBDDEC1 |
| Wario Land 3 (World) (En,Ja) | Game Boy Color | With VRAM accessible in mode 3, climbing a vine in Pool of Rain (when not the first level after reset) gets stuck. On pre-GBC systems its error screen needs KEY1 ($FF4D) to read $FF. (wiki) | gambatte `vram_m3/*`; mooneye `bits/unused_hwio-GS` (DMG reads unused I/O as $FF) | 480D0259 | 16BB3FB83E8CBBF2C4C510B9F50CF4EE | BB7877309834441FD03ADB7FA65738E5D5B2D7BA |
| Super Mario Land 2 - 6 Golden Coins (USA, Europe) (Rev 2) | Game Boy | Keeps the level map and most variables in SRAM, so an autosave that waits for a pause after the last SRAM write never fires. (wiki) | Not affected: slopgb autosaves battery RAM every 5 s of emulated time (`session.rs` `AUTOSAVE_CYCLES`) | 635A9112 | 4BD6E929EC716A5C7FE7DC684860D551 | D11D94FA3C36B9F72E925070B66BB4F16D31001E |
| Wario Land - Super Mario Land 3 (World) | Game Boy | Same SRAM-as-RAM pattern as Super Mario Land 2. (wiki) | as above | 40BE3889 | D9D957771484EF846D4E8D241F6F2815 | AE65800302438E37A99E623A71D1C954D73C843E |
| Tetris (World) (Rev 1) | Game Boy | A+B+Select+Start held at power-on restarts the game; an emulator that reads $FF00 as $00 before input is wired boot-loops. (wiki) | joypad reads released at boot | 46DF91AD | 982ED5D2B12A0377EB14BCDC4123744E | 74591CC9501AF93873F9A5D3EB12DA12C0723BBC |
| Super Mario Land (World) (Rev 1) | Game Boy | Same soft-reset combo as Tetris. (wiki) | as above | 2C27EC70 | B259FEB41811C7E4E1DC200167985C84 | 418203621B887CAA090215D97E3F509B79AFFD3E |
| Boxxle (USA, Europe) (Rev 1) | Game Boy | The loop at $1FB1 uses a "nitro copy": write to VRAM and loop until the write took. (wiki) | VRAM write lock: gambatte `vram_m3/prewrite*`, `vramw_m3*` | C09CEE99 | 239FD20F424EE53D2F11018DBD942DF4 | F9D5287BC9D6EDA9EC36E9B5A8DBC38CF2CFFECF |
| Daedalian Opus (USA) | Game Boy | Hangs if VBlank interrupt timing is not precise. (wiki) | mooneye `ppu/intr_*`, gambatte `m1/*` | B6B51FCE | 34B3D0F0843B83E5B0E00BC3D0669793 | 7A9294DE582F7D3FFD8D14A786774C56AF7CE7BC |
| Bouken! Puzzle Road (Japan) | Game Boy | Japanese release of Daedalian Opus; same requirement. (wiki) | as above | 9F0F3606 | 0EB1920C5559F8A87B416739F192BA98 | 16D54DE69814E1C9AAE67A59BB0DCD2A1216395B |
| Koro Dice (Japan) (En) | Game Boy | Timer glitch: a write in the second half causes an extra tick. (wiki) | mooneye `timer/*` (`div_write`, `tim*_div_trigger`, `tima_write_reloading`) | 39608C31 | DD846C4E076DD2F02FC3A4E2ECB6C940 | 17D51F459B854D1911C48418FF1592B11981CC84 |
| Dr. Rin ni Kiitemite! - Koi no Rin Fuusui (Japan) | Game Boy Color | At startup it switches CGB speed with a STOP whose second byte is an invalid opcode. (wiki) | STOP skips its operand byte, so the speed switch path does not decode it; no test row uses an invalid operand | EC168A61 | 448AF6D54CE1886456C98209F53ABDC7 | 7810EA39EDD661D2A9E95F57C9847D7E5A172FF6 |
| Tokyo Disneyland - Fantasy Tour (Japan) (SGB Enhanced) | Game Boy | One minigame reads a pointer from disabled SRAM and writes through it. It relies on the open-bus value being something like $0A0A, not $FFFF (which is IE). (wiki) | **Modelled, not verified in game:** an undriven cart read returns the last byte on the cartridge bus within one M-cycle, else $FF (`interconnect/memory.rs` `ext_open_bus`), so `ld a,(bc)` from disabled SRAM reads its own $0A opcode and the pointer is $0A0A (unit test `disabled_sram_read_returns_the_opcode_just_fetched`; [`hardware-state/power-on-ram.md`](hardware-state/power-on-ram.md) §Open bus). | 28B85584 | 6DB7AA2399E9B6723E41E47C73379216 | E413B0AB506CB12B68439CCC0A72E4664C112378 |
| Daiku no Gen-san - Kachikachi no Tonkachi ga Kachi (Japan) | Game Boy Color | Relies on open bus in the SRAM area; hangs in stage 1-4 on the block elevator. (wiki; mGBA #2032, BizHawk #2482) | **Modelled, not verified in game:** the same cartridge open bus (held one M-cycle, then $FF). The exact read sequence the game performs is not documented. | E2071293 | 7455EA4FB9BC8AC752B4E43FD6864B7F | 2D961353E7242BABCE49DDA8D017A459F4EF7609 |

### Game bugs that should be reproduced

From the wiki's "Game bugs" section: these titles look or sound wrong on real
hardware, and an emulator should match the hardware, not "fix" them.

| Title | Platform | Hardware behaviour (source) | slopgb coverage | CRC32 | MD5 | SHA1 |
|---|---|---|---|---|---|---|
| DuckTales (USA) | Game Boy | Triggers a new wave note in NR34 without stopping playback in NR30, so wave RAM bytes 4-7, 8-11 or 12-15 can be copied over bytes 0-3. (wiki) | DMG wave-RAM retrigger corruption (`apu/wave.rs`); blargg `dmg_sound` | 2BBBB54D | 785441D3D75913393807B10B3194DC48 | 93460364E33E8FB09A0659738044D0297CD4DF69 |
| R-Type (USA, Europe) | Game Boy | Does not initialise wave RAM and plays the unspecified power-on pattern. (wiki) | **Modelled, per unit:** DMG-family wave RAM powers up with unbiased per-unit noise (`RamInit::PowerOn`; the seed stands for the unit, matching the two published unit dumps), so the title music plays some real unit's pattern; CGB/AGB get the boot ROM's `00 FF` x8. Not compared against a recording. | E0F23FC0 | 972DC35B3B2BD0762999B1AE48DA94F6 | 28531A4EB668477DF98CAF0E87CEDC0E5FDFE53B |
| Panel Action Bingo (USA) | Game Boy | Score-screen sound effects stop early on CGB B. (wiki) | No CPU CGB B model (Cgb = C, CgbE = E) | D000A116 | E0B6FF29D6F0FC5B7509B70CB7C0ACA5 | 527AEAAA52722605C98314CB7E522BB3A95A3B29 |
| David Crane's The Rescue of Princess Blobette (USA) | Game Boy | Boy and blob z-fight: on monochrome systems X position, not OAM index, decides sprite priority. (wiki, as "A Boy and His Blob in The Rescue of Princess Blobette") | mooneye `manual-only/sprite_priority` (frame compare) | 8210A03F | 81F7DEE7546E630DE075A3397349EFB8 | 0A45D1B98646FD7832B5119B04BC8D6D6D0F657A |

### Listed without a documented quirk

**Thunderbirds (Europe)** (Game Boy Color; CRC B5BECECF, MD5
5164521245F41B0F3A51CFFE0704D21D, SHA1
4DF8353CBB74D368CC139899EABE5288E59ADAEB) was in an earlier "hardware-quirk"
batch, but no source names a quirk for it:
- it is in none of the 33 revisions of the gbdev wiki page;
- it is absent from both Holy Grail posts;
- a web search turned nothing up.

Keep it as a general regression title only.

---

## Special-hardware titles

The cartridge layer (`crates/slopgb-core/src/cartridge/header.rs`) accepts:

- ROM-only (`$00/$08/$09`)
- MBC1 (`$01-$03`, multicart detected)
- MBC2 (`$05/$06`)
- MMM01 (`$0B-$0D`, read from the menu header in the last 32 KiB)
- MBC3/MBC30 (`$0F-$13`; RTC on `$0F/$10`)
- MBC5 (`$19-$1E`; rumble bit latched on `$1C-$1E`)
- MBC6 (`$20`)
- MBC7 (`$22`; tilt via `GameBoy::set_tilt`, EEPROM battery image)
- Game Boy Camera (`$FC`; `docs/hardware-state/camera.md`)
- TAMA5 (`$FD`; MCU RAM + RTC, from the forum's partial reverse engineering and the game's own driver)
- HuC3 (`$FE`; RTC microcontroller, checked against Robopon's driver; IR with no partner)
- HuC1 (`$FF`; IR with no partner)

Every other mapper is rejected at load with
`CartridgeError::UnsupportedMapper`. Mapper detail:
`docs/hardware-state/mappers.md`. The MBC5 rumble bit is latched in
cartridge state, but no frontend output (controller rumble) is wired to it.

| Title | Platform | Hardware | Runs in slopgb today | CRC32 | MD5 | SHA1 |
|---|---|---|---|---|---|---|
| Kirby - Tilt 'n' Tumble (USA) | Game Boy Color | MBC7 tilt cartridge (ADXL202E accelerometer, 93LC56 EEPROM) | Yes: formats and keeps its EEPROM, calibrates, rolls and flick-jumps with tilt; driver mapped in `mappers.md` §MBC7 and replayed by `tests/mbc7_game.rs`; its driver touches no rumble register | E541ACF1 | F2E24776D93082362C9B435ABC167D89 | 6AB8D666E2BEBBB3FEE7796C8968AAB2EA21B8F9 |
| Command Master (Japan) | Game Boy Color | MBC7 tilt cartridge | Mapper supported (MBC7); not run: the ROM is not in the test library | D10B5645 | 4D3E8BF64B69EB56C5F1786CEF422C59 | F1D3A1FF7A76C49CE3E094CA994D488DBDADF9A2 |
| Pokemon - Crystal Version (USA, Europe) (Rev 1) | Game Boy Color | MBC3 + real-time clock | Yes | 3358E30A | 301899B8087289A6436B0A241FBBB474 | F2F52230B536214EF7C9924F483392993E226CFB |
| Pocket Monsters - Crystal Version (Japan) | Game Boy Color | MBC30 (larger SRAM) + RTC + Mobile Adapter GB support | Yes (MBC30 + RTC); the Mobile Adapter is not emulated | 270C4ECC | 9C3AE66BFFB28EA8ED2896822DA02992 | 95127B901BBCE2407DAF43CCE9F45D4C27EF635D |
| Pokemon - Gold Version (USA, Europe) | Game Boy Color | MBC3 + real-time clock | Yes | 6BDE3C3E | A6924CE1F9AD2228E1C6580779B23878 | D8B8A3600A465308C9953DFA04F0081C05BDCB94 |
| Game Boy Camera (USA, Europe) | Game Boy | Mitsubishi M64282FP camera sensor (custom mapper) | Untested: the mapper, registers, capture timing and sensor model are built from documentation and unit-tested (`docs/hardware-state/camera.md`); no ROM dump has been run | 4640909F | 42D2F65E2549BE9D1D126A6828B5D1C1 | 461C3C37ED270681E3E94053EFB21504B600AEF5 |
| Net de Get - Minigame @ 100 (Japan) | Game Boy Color | MBC6 (flash) + Mobile Adapter GB downloads | Loads (MBC6); the Mobile Adapter is not emulated | 6E33D509 | 77893D4574B1013A0699C4199C271B8A | 819EFDE3EBD0F52B080A8307979803914D029035 |
| Robopon - Sun Version (USA) | Game Boy Color | HuC3: real-time clock + infrared | Yes: sets the clock, saves and continues with it running, and warns of an old cartridge battery at a 512-day count (headless check, `tests/huc3_game.rs`); IR has no partner, the event tone is silent | 32CAEF11 | 398F7B60EA114B90B24503178F47E8D8 | 399C928A38A3901B7A1093BD61F5A4D8C05B9771 |
| Pokemon Card GB (Japan) | Game Boy Color | HuC1 with infrared (Card Pop!) | Mapper supported (HuC1); not run: the ROM is not in the test library; IR has no partner | 1926F570 | 1633BEC4CABEC857C0EC67C99D2F982B | 2287627C5B4D56BD9A01AAB83408C301B9CF1A6C |
| Pocket Bomberman (Japan) (SGB Enhanced) | Game Boy | HuC1 (wiki: obscure HuC mapper) | Mapper supported (HuC1); not run: the ROM is not in the test library | 212B47A5 | 50971F6CBB3E4395CB66213D7F096B46 | 83D1C2420AE69D2A7CA9880C9B84F0BA948E39EB |
| Momotarou Collection 2 (Japan) (SGB Enhanced) | Game Boy | MMM01 multicart (8 KiB battery SRAM) | Mapper supported (MMM01); not run: the ROM is not in the test library | 562C8F7F | 2B589E58D8821C59B7AF702723361DB5 | 0D6BD573AE696B337D107EFF2AEE502BB240A40C |
| Taito Variety Pack (Japan) | Game Boy | MMM01 multicart | Mapper supported (MMM01); not run: the ROM is not in the test library | 6DBAA5E8 | FC84B2E016917D5B0E7DE412D9F8C269 | 53995F1B9C8A0BF8545414BD5E5DEFEF617B7A55 |
| Game de Hakken!! Tamagotchi - Osutchi to Mesutchi (Japan) | Game Boy | TAMA5 multi-chip mapper (wiki) | Yes: sets the real-time clock, hatches a pet, saves and continues with the clock running (headless check, `tests/tama5_game.rs`); the cartridge's call alarm and buzzer are not modelled | 9694D69D | 3488999B749038EFA076EA7B2FCC99BC | E61F7FAAD888E5A1C56FFE66FA3C0330B5EE459B |
| Pokemon Pinball (USA, Australia) (Rumble Version) | Game Boy Color | MBC5 + rumble motor | Plays; the rumble bit latches but drives no output | 03CE8D9A | FBE20570C2E52C937A9395024069BA3C | 9402014D14969432142ABFDE728C6F1A10EE4DAC |
| Pocket Sonar (Japan) | Game Boy | Bandai cart with a sonar fish-finder transducer | Unverified: its mapper byte has not been checked against the supported set | D68C9F79 | E7E0943CB9B8D6DD29C18E6A41E8D346 | 788CDF148431B82B5308C68B3E45B133A7074196 |

**Harvest Moon GBC is removed from this table.** It was listed as "MBC3
real-time clock", but no source supports that:
- Gekkio's cartridge database has no board for it (`DMG-AYXE`);
- its sibling Harvest Moon GB is MBC1 + RAM + battery;
- Harvest Moon 2 GBC is MBC5.

Its in-game clock is game time, not a cartridge RTC. Until a header or board
says otherwise, it is a general title (CRC AB5738A1, MD5
498C0A50A5E5CDE16127617A97AD6162, SHA1
D407B9C20C5381F46EC460858539A5B6F559E04F).

---

## General regression titles (no quirk claimed)

These boot-and-play staples are hash-verified, but no hardware quirk is
claimed for them. The pass signal is boot to title and play without a visible
glitch (corrupt tiles, wrong palette, hangs, broken audio).

| Title | Platform | CRC32 | MD5 | SHA1 |
|---|---|---|---|---|
| Pokemon - Red Version (USA, Europe) (SGB Enhanced) | Game Boy | 9F7FDD53 | 3D45C1EE9ABD5738DF46D2BDDA8B57DC | EA9BCAE617FDF159B045185467AE58B2E4A48B9A |
| Pokemon - Yellow Version - Special Pikachu Edition (USA, Europe) | Game Boy | 7D527D62 | D9290DB87B1F0A23B89F99EE4469E34B | CC7D03262EBFAF2F06772C1A480C7D9D5F4A38E1 |
| Legend of Zelda, The - Link's Awakening DX (USA, Europe) (Rev 1) | Game Boy Color | B38EB9DE | CCBB56212E3DBAA9007D389A17E9D075 | 363D184D9B1E9FAA5A2FACD80897B7E118446164 |
| Kirby's Dream Land (USA, Europe) | Game Boy | 40F25740 | A66E4918EDCD042EC171A57FE3CE36C3 | 90979BAA1D0E24B41B5C304C5DDAF77450692D5A |
| Donkey Kong (World) (Rev 1) (SGB Enhanced) | Game Boy | F777A5D8 | 4859EC2B18C4FABF489EB570C1D7D326 | 397AD2FF25627B83E02C71B54C72BB4DEB39E0C0 |
| Thunderbirds (Europe) | Game Boy Color | B5BECECF | 5164521245F41B0F3A51CFFE0704D21D | 4DF8353CBB74D368CC139899EABE5288E59ADAEB |
| Harvest Moon GBC (USA) | Game Boy Color | AB5738A1 | 498C0A50A5E5CDE16127617A97AD6162 | D407B9C20C5381F46EC460858539A5B6F559E04F |
| Cannon Fodder (Europe) | Game Boy Color | 824C3BF3 | 3DD6B4DD7DA7F2B412F92C2509B9F1DF | 9A6901CAD65E6D0CE89AF8442688FEC6A9FEDD43 |
| Pocket Music (Europe) | Game Boy Color | 1BFB531E | 84EEDE6BB298DD354F251ECCB1259316 | 74DC5EFAB773FDE400304D3DF8034A095AF8A742 |
| Final Fantasy Adventure (USA) | Game Boy | 18C78B3A | 24CD3BDF490EF2E1AA6A8AF380ECCD78 | 8B93C55EE2660C60CF86DD70058F96ACE98782C8 |
| Klax (USA, Europe) | Game Boy Color | 7181CBD0 | 3BD0DAD0C695A534B9E89264E09E2B11 | 23B5601748BDA8E0DBA69E589FA2B6D2D79781B3 |
| Lion King, The - Simba's Mighty Adventure (USA, Europe) | Game Boy Color | D5B4B7BB | 67117CC76E2B270E65C2778C734F905F | 4FCB6698E4FD6BB03812A35ED545EC68B7C11FA7 |
| Tarzan (USA, Europe) | Game Boy Color | 4224F930 | 55FEA8E7BE17975374AB24518BD83171 | CE23EAA9AEF5909883252D1340CF94E3483652B3 |
| Toki Tori (USA, Europe) | Game Boy Color | 0A0F9289 | E1BF59102BCD5E3601F4B24B3E873FD2 | 2025275BB55710594E990AB61CDE622947A2FA8D |
| Little Mermaid II, The - Pinball Frenzy (USA) (En,Fr,De,Es,It) (Rumble Version) | Game Boy Color | 364F9CCD | 7F8C472F3C7BD1EEC56A3BAD10A2E94C | 0940A1A86127CF8228A6A015035D8189218F57DB |
| F1 Championship Season 2000 (Europe) | Game Boy Color | 5C10315E | 4448C35BEBF32629E23F64C61CC50565 | DC566028E0E86F32D99D5B0846D4B113525BE0A2 |
| NASCAR 2000 (USA, Europe) | Game Boy Color | 54D90A4C | 42E66DD2C0470D98487EF364E7DAF710 | 37D3FFB5AE9BCF4C1CAB7CECE0A19D6B0B45C3A2 |
| Toy Story Racer (USA, Europe) | Game Boy Color | D911DD97 | 01A67ED2DC935044BA69EDA42BDDEBF3 | 5DEB31321A86B260AA84CAB5E45A3FA36CE5EFBD |
| Wendy - Every Witch Way (USA, Europe) | Game Boy Color | 4AC6907B | 4E1A5F02CCE49842D4717A8B0CE501F5 | 8CA45ED882C23DF714BDA46B227A857DEDDC899F |

---

## Homebrew & demoscene (PD) — absent from No-Intro; hashes TBD

These productions deliberately stress cycle-exact timing. None is catalogued
by No-Intro (re-checked against the v2026.11.14 DATs), so record the hash of
the exact build you test.

| Title | Platform | What to watch |
|---|---|---|
| Demotronic (1.000.000 boys) | GBC | raster effects land on the intended lines |
| GBVideoPlayer | GBC | FMV plays at the intended rate |
| GBVideoPlayer 2 | GBC | FMV plays at the intended rate |
| Mental Respirator (Phantasy) | GBC | raster/timing effects |
| It Came from Planet Zilog (Phantasy) | GBC | raster/timing effects |
| Back to Color (AntonioND) | GBC | CGB palette/raster effects |
| Oh! (Snorpung) | GB | DMG raster effects |
| Is That a Demo in Your Pocket? (Snorpung) | GB | DMG raster effects |
| Gejmbåj (Snorpung & Nordlöf) | GB | DMG raster effects |

---

## Hash provenance

- Every CRC32 / MD5 / SHA1 comes from the No-Intro datfiles **"Nintendo - Game
  Boy"** and **"Nintendo - Game Boy Color"** as redistributed by
  **libretro-database**. On 2026-12-06 all 61 hash triples here (59 table rows plus 2 inline) were
  re-matched by CRC32 + MD5 + SHA1 together against v2026.11.14, with no
  mismatches. The two MMM01 rows were added on 2026-12-07 from its master
  branch.
- The title column uses the exact DAT name where it differs from the common
  name. For example, the DAT has "Pocket Sonar (Japan)": the earlier "Game de
  Hakken!!" label belongs to the Tamagotchi series.
- **TBD** means no DAT entry. This is expected for homebrew and demoscene.

## How to use this list

Commercial games have **no automated golden-frame check** in slopgb, so each
section has a pass signal a human can watch for.
Six quirk titles also have an ignored whole-game check
(`crates/slopgb-core/tests/game_library.rs`, ROMs from `SLOPGB_GAME_LIBRARY`)
and a ROM-free kernel of the same access pattern (`tests/game_quirks.rs`).

- **Documented-quirk titles:** reproduce the described behaviour, and confirm
  the game shows no symptom of getting it wrong (corrupt playfield, garbled
  sprites, a hang, wrong title-screen text). Rows marked **Short** or **Likely
  fails** are targets, not checks.
- **Game bugs:** the game should look or sound exactly as wrong as on hardware.
- **Special hardware:** where the title runs, the named peripheral should
  respond:
  - **RTC:** the clock advances in real time and persists across resets.
  - **Rumble:** the bit latches on the expected events.
  - **Tilt (MBC7):** the chosen tilt source (Options → Joypad) rolls the
    player; the EEPROM save survives a reset.

  - **Camera:** a shot taken from the still image, test pattern or webcam
    shows the scene, and the album survives a reset in the `.sav`.

  Where a supported mapper's game is not in the test library (MMM01), the
  row is a target to run when one is.
- **General regression titles:** boot to title and play without a visible
  glitch.
- **Homebrew & demoscene:** effects render on the right line, FMV plays at the
  intended rate, and music stays in sync. A torn or mis-lined effect is an
  immediate fail.
