# Power-on RAM and the cartridge open bus

What every memory holds when the machine powers up, what this core reproduces
(`crates/slopgb-core/src/ram_init.rs`, `RamInit`), and how an undriven
cartridge-bus read behaves (`interconnect/memory.rs` `ext_open_bus`).

## Sources

| Tag | Source | What it gives |
|---|---|---|
| PD | Pan Docs, Power Up Sequence — <https://gbdev.io/pandocs/Power_Up_Sequence.html> | "The console's WRAM and HRAM are random on power-up." "Different models tend to exhibit different patterns, but they are random nonetheless" … "even depending on factors such as the ambient temperature." "turning the system off and on again has proven reliable enough to carry over RAM from one game to another". Cartridge RAM "usually contains random garbage data when first powered on." "the CGB0 boot ROM does not init wave RAM" … "a different title screen music in the game R-Type." |
| SND | gbdev wiki, Gameboy sound hardware §Power Control (blargg) — <https://gbdev.gg8.se/wiki/articles/Gameboy_sound_hardware> | "When the Game Boy is switched on (before the internal boot ROM executes), the values in the wave table depend on the model. On the DMG, they are somewhat random, though the particular pattern is generally the same for each individual Game Boy unit. The game R-Type doesn't initialize wave RAM and thus relies on these. One set of values is `84 40 43 AA 2D 78 92 3C 60 59 59 B0 34 B8 2E DA`. On the Game Boy Color, the values are consistently `00 FF 00 FF …`" |
| TRICKY | gbdev wiki, Tricky-to-emulate games — <https://gbdev.gg8.se/wiki/articles/Tricky-to-emulate_games> | R-Type "Does not initialize wave RAM, instead using the (unspecified) power-on pattern." Daiku no Gen-san / Tokyo Disneyland "rely on open bus in the SRAM area"; Tokyo Disneyland "relies on the value being $0A0A … not $FFFF (which is IE)." |
| GBCTR | Gekkio, Game Boy: Complete Technical Reference rev. 200, §3.1 "Undriven bus values", §15.3 — <https://gekkio.fi/files/gb-docs/gbctr.pdf> | "The Game Boy SoC has pull-up resistors on the external system bus data lines, so each data bit gets pulled towards a 1 bit when undriven. However, this change is not instant and the different data bits change independently … an undriven read returns 1 bits unless some bits were driven low shortly before, and those previously low bits can be seen as 0 or 1." MBC2: "the upper 4 data signals are not driven by the chip, so they return the undriven external bus value". |
| BH | BizHawk #2482 — <https://github.com/TASEmulators/BizHawk/issues/2482> | nitro2k01: "the last value that existed on the bus (in this case the opcode for the read) remains for a short period"; "On a DMG, the bus consistently reads back the value of the read opcode." The Tokyo Disneyland read is `ld a,[bc]` (opcode $0A): "On hardware, this typically means a value like $0A0A". CasualPokePlayer: "ld a,[xxyy] does indeed take in the last operand (ie, for reading to $A000, $A0 would be returned)"; "the results can be affected by temperature, dirt on the pins, etc." |
| MGBA | mGBA #2032 + commit 78d3a1f — <https://github.com/mgba-emu/mgba/issues/2032> | Daiku no Gen-san (GBC) fixed by "cursory cartridge open bus emulation": last cartridge byte, decaying to $FF. |
| GDMP | Four measurements, published as raw SRAM images in gambatte's `test/hwtests/`: WRAM and FE00-FFFF of a DMG-CPU-08 unit and of a CGB unit — <https://github.com/sinamas/gambatte/tree/master/test/hwtests> | Raw hardware captures: a dumper cart copies WRAM / FE00-FFFF to cart SRAM right after the boot ROM; the SRAM images were read back from the two units. A fifth measurement, one AGB unit's WRAM (a Game Boy Player), is published only as an array in the same repository's source; it is used as a measurement of that unit. |
| GPAL | One measurement of a CGB unit's OBJ palette RAM, published only as a 64-byte array in gambatte's source (its dumper ROM sources, `cgb_objp_dumper.asm` and `cgb_bgp_dumper.asm`, are in `test/hwtests/`) — <https://github.com/pokemon-speedrunning/gambatte-core/blob/master/test/hwtests/cgb_objp_dumper.asm> | The dumper is a CGB-only cart (`$143 = $C0`, MBC1+RAM+battery) that switches the LCD off, sets OCPS `$80` and reads FF6B 64 times into cart SRAM (writing each byte back to step the index). The 64 bytes were published with that repository's first commit (SVN r1, 2007-08-22; the dumper ROMs arrive in r6, 73 minutes later), unchanged since; BG palette RAM is `FF 7F` x32 beside it. No comment or commit names the unit; the suite's CGB references were tagged `cgb04c` (CPU CGB C) in 2015. A second capture from another ROM and power cycle, `fexx_ffxx_dumper_cgb.bin` (2011, `$143 = $80`), reads FF68 `$C0`, FF69 `$FF`, FF6A `$C1`, FF6B `$00`: OBJ byte 1, the same value as byte 1 of the 64-byte measurement. The same image is published for AGB; there is no AGB dump. |
| PDP | Pan Docs, Palettes — <https://gbdev.io/pandocs/Palettes.html> | "In CGB mode, the boot ROM leaves all object colors uninitialized (and thus somewhat random/unreliable), aside from setting the first byte of OBJ0 color #0 to $00, which is unused." "All background colors are initialized as white by the boot ROM". "The 16th bit, bit 15, is ignored by the rendering process." No dump cited. ISSOtm's boot ROM disassembly (`cgb.asm`, `CommitBGPalettes`) says the same: "other bytes are not, which has them random on hardware". |
| CPP | CasualPokePlayer, "Initial GBA-GBC WRAM Visualized" — <https://web.archive.org/web/20220131221108/https://twitter.com/CasualPkPlayer/status/1409752977812852736> | Three 512x512 bit-maps of 32 KiB WRAM from three units: an 8-byte checkerboard inverted every 2 KiB with notches in the last 512 bytes of each bank (the GDMP CGB structure); near-uniform noise with the boot ROM's cleared bank 2; irregular horizontal row stripes. |
| SB | SameBoy 1.0.2 power-on RAM fill (secondary: the author's per-model notes, several marked "Unverified") | Per-model bias recipes, listed below where they agree or conflict. |
| IG | InsideGadgets, MBC5 cart part 2 — <https://www.insidegadgets.com/2018/06/30/building-a-2mb-mbc5-gameboy-cart-part-2adding-the-sram/> | "when the SRAM is powered up for the first time, all the data is pretty random". |
| QPC | The quick-power-cycle reports. PD's "carry over RAM from one game to another" links MrCheeze, "A New Kind of Credits Warp" (2016, <https://www.youtube.com/watch?v=xayxmTLljr8>), which uses "memory manipulation glitches in Pokemon Red to take control of a different game entirely, Magi-Nation for the GBC". TASVideos #18607 (Patashu): "the RAM of a Gameboy Color does not clear instantly when taking out the game". CasualPokePlayer, BizHawk PR #2823 (2021, AGB): "the RAM state is consistent 99.9% of the time on hard reset (power off doesn't seem long enough for corruption in nearly every case)". | That RAM survives a short power-off, on the CGB and AGB. None gives an off-time, a decay rate, a temperature or which memories beyond WRAM were checked. |
| SKO | Skorobogatov, "Low temperature data remanence in static RAM", Cambridge UCAM-CL-TR-536 (2002) — <https://www.cl.cam.ac.uk/techreports/UCAM-CL-TR-536.pdf> | Retention of eight external SRAM chips (1987-2000, none a Game Boy part) at 24 °C with the supply shorted / floating: 12 ms / 37 ms (D4364C) to 3.5 s / 13.1 s (TC5564). "Once information loss from an SRAM chip begins, it proceeds quickly"; the temperature at which 80% survives a minute "varies widely between devices". Below room temperature the curves are plots only. |
| HBF | Holcomb, Burleson, Fu, "Power-Up SRAM State as an Identifying Fingerprint and Source of True Random Numbers", IEEE Trans. Computers 57(11) — generic SRAM | Power-up state shifts with temperature, monotonically per cell, in a direction that differs from cell to cell; min-entropy of a 512-byte image 189 / 202 / 219 bits at 273 / 293 / 323 K; "Temperature is only a minor concern". |
| BOOT | Measured here: each official boot ROM (`dmg0`, `dmg`, `mgb`, `sgb`, `sgb2`, `cgb0`, `cgb`, `cgbE`, `cgb_agb0`, `cgb_agb`) run in this core over different fills, then diffed, and read in their code | Which bytes each boot ROM writes before the hand-off, and their values ("Boot ROM residue" below). Cross-checked against GDMP: the DMG stack bytes FFFA-FFFD (`39 01 2E 00`), the CGB HRAM logo copy and stack bytes FFF2-FFFD (`71 02 4D 01 C1 FF 0D 00 D3 05 F9 00`, a CGB-flagged cart), CGB wave `00 FF`, and all 4096 bytes of WRAM bank 2 (the CGB dump and the AGB measurement, each a cart with palette ID 0: D008 `1C`, D00B `03`, D840+ `FF 7F`, the D900 offsets and DA00 palettes) all match the dumps byte for byte. Palette RAM (`cgb0`, `cgb`, `cgbE`, `cgb_agb0`, `cgb_agb`, identical): each fade step sets BCPS and OCPS to `$80`, writes one `$00` to FF6B and 64 bytes to FF69, the last step all `FF 7F`. A CGB-flagged cart is handed off there: BCPS `$C0`, OCPS `$C1`, as GPAL's second capture reads them. For a DMG-flagged cart the boot ROM then writes KEY0, sets OPRI and loads the compatibility palettes it chose (16 bytes to OBJ 0-1, 8 to BG 0; BCPS `$C8` / OCPS `$D0`, mooneye `misc/boot_hwio-C`): KEY0 takes hold at FF50 ([ppu-render.md](ppu-render.md), "Frame skip and CGB boot palettes"). |
| GAGB | An "AGB" FE00-FFFF table published in gambatte-core (TiKevin83, 2020, commit f793fba9, no source given), not used by the model | An "AGB" FE00-FFFF table. Its FF00-FFFF, HRAM included, is byte for byte the CGB table, down to FFFC `$F9`, the CGB boot ROM's return address; the AGB boot ROM leaves `$F8` there (BOOT). It is the CGB capture reused, not an AGB dump. |

## Per memory and model

"Template" is the value the cell array prefers; noise rates are per bit.
Measured numbers come from the GDMP / AGB images analysed bit by bit.

| Memory | Model | Hardware evidence | Modelled (`RamInit::PowerOn`) |
|---|---|---|---|
| WRAM | DMG0, DMG, MGB, SGB, SGB2 | GDMP DMG-CPU-08: 256-byte runs alternating $00/$FF from $C000, order inverted in the upper 2 KiB of each 4 KiB, D000 half the same. Only the even bytes of $00 runs and the odd bytes of $FF runs ever differ from the run (1224 flipped bits, 647 + 577), 3.7% per bit; all other bytes exact. SB DMG-B (and SGB, "Unverified"): the same 256-byte period (address bit 8) with the opposite polarity and a weaker bias. SB SGB2: `$55` XOR sparse noise; SB MGB: unstructured. | GDMP structure for the whole family. MGB/SGB2 have no published dump; SB describes other structures for them (per-unit or per-chip). |
| WRAM | CGB (C), CGB E | GDMP CGB: in every bank, 8-byte runs of $FF where address bits 3 and 11 agree and $00 elsewhere; in the last 512 bytes of each bank bytes 2 and 10 of every 16 are inverted; 1.66% of 1-cells read 0, 0.135% of 0-cells read 1; banks 1 and 3-7 share the template with independent noise. CPP shows the same checkerboard and notches on another unit. SB CGB 0-C: the same 8-byte/2-KiB structure; SB CGB-D halves by bit 11; SB CGB-E unstructured. | GDMP structure, with the column. CGB E uses it too (no CGB-E dump published; SB disagrees). |
| WRAM | AGB | the AGB WRAM measurement (GDMP): no template; 59.8% 1-bits in the first 128 bytes of every 256, 27.1% in the second; banks share nothing. Its bank 2 matches BOOT's AGB scratch, so it is a real post-boot capture. CPP: two other GBA/GBP units show near-uniform noise and irregular row stripes. SB AGB: unstructured ("Unverified"). | The statistics of that measurement. Strongly per-unit. |
| WRAM bank 2 | CGB, AGB | BOOT: the boot ROM clears it and leaves its scratch (palette choice, fade buffer, shuffled palette tables). | The boot ROM's bytes, installed (residue below). |
| WRAM C000-C05F | SGB, SGB2 | BOOT: the boot ROM's header packets. | Installed (residue below). |
| HRAM | DMG family | GDMP DMG-CPU-08: 52.4% 1-bits, no address-bit dependence. SB DMG-B/MGB/SGB2: odd bytes mostly 1, even mostly 0 — conflicts with GDMP. BOOT: FFFA-FFFD hold the boot ROM's stack (`39 01 2E 00`; DMG0 `39 01 73 00`; SGB/SGB2 `39 01 B2 00`, FFFA following the cart's last logo byte). | Unbiased noise (GDMP); the stack bytes installed. |
| HRAM | CGB, AGB | GDMP CGB, the 66 bytes the boot ROM leaves: 29.9% 1-bits at even addresses, 68.6% at odd. SB: unstructured — conflicts. BOOT: FF80-FFAF logo copy, FFF2-FFFD stack (FFEC-FFFD after a held combination). GAGB is the CGB table again. | The GDMP parity bias; the logo copy and stack installed. AGB uses the CGB bias (no AGB dump). |
| OAM | DMG family | GDMP DMG-CPU-08: 47.6% 1-bits, no address-bit dependence. SB DMG-B/MGB/SGB: 2-byte stripes by address bit 1 — conflicts with GDMP. The DMG boot ROM never writes OAM (BOOT), so a game sees it. | Unbiased noise (GDMP). |
| OAM | CGB, AGB | BOOT + GDMP: cleared by the boot ROM. | Kept (zero). Noise before a boot ROM runs. |
| VRAM | all | BOOT: every boot ROM clears it and draws the logo before the LCD shows anything, so power-on VRAM never reaches a game. No published power-on pattern. | Kept at the post-boot install; unbiased noise before a boot ROM runs. |
| Wave RAM | DMG family | SND: per-unit, stable per unit; blargg's unit `84 40 43 AA 2D 78 92 3C 60 59 59 B0 34 B8 2E DA`; GDMP DMG-CPU-08 `71 72 D5 91 58 BB 2A FA CF 3C 54 75 48 CF 8F D9`. Neither shows a bias (39%/45% and 48%/61% 1-bits on even/odd bytes). SB DMG-B/SGB: even bytes mostly 1, odd mostly 0; MGB a weaker version — both conflict with the two published units. The DMG-family boot ROMs never write it (BOOT). | Unbiased noise: the seed stands for the unit, so one seed always gives the same pattern, as SND describes. |
| Wave RAM | CGB, AGB | SND + GDMP + BOOT: the boot ROM writes `00 FF` x8 (CGB0's does not — PD). | `00 FF` x8 installed by the post-boot state (`install_boot_wave_ram`); noise before a boot ROM runs. |
| OBJ palette RAM | CGB, CGB E, AGB | GPAL, one unit: byte 0 is the boot ROM's `$00` (BOOT). Of the other 63 bytes, those with address bit 1 clear (colours 0 and 2 of each palette) hold 80/248 = 32.3% 1-bits and those with it set (colours 1 and 3) 162/256 = 63.3%, 7 standard errors apart; within either class none of the other five address bits or the eight data bits departs by more than 2 (26 comparisons). Bit 15 of each colour is a stored cell with the same bias (set in 2/16 and 12/16 high bytes). Byte 1 read `$00` on two power cycles. PDP: "somewhat random/unreliable". SB: uniform noise ("Randomize object palettes", 2018, no source given). No second unit and no AGB dump. | Noise at those two densities by address bit 1, the seed standing for the unit; CGB E and AGB use it too. Kept at the post-boot install: byte 0 for a CGB-flagged cart, bytes 0-15 (the compatibility palettes) for a DMG-flagged one. |
| BG palette RAM | CGB, CGB E, AGB | BOOT: the boot ROM writes all 64 bytes on both paths, so its power-on contents never reach a cart. GPAL: `FF 7F` x32 after boot, FF68 `$C0` / FF69 `$FF`. PDP: "initialized as white by the boot ROM". | Kept at the post-boot install (white; BG 0 the compatibility palette for a DMG-flagged cart). Unbiased noise before a boot ROM runs. |
| Cart SRAM | all | PD, IG: random on first power-up. No published per-chip statistics. SB fills battery-less cart RAM with $FF (no source given). | Unbiased noise for every cart with RAM until a `.sav` loads (battery-less RAM is a fresh chip at every power-on). |

## The model

`RamInit::PowerOn(seed)` (the default, seed `DEFAULT_POWER_ON_SEED`) draws each
byte as `template & keep-bits | !template & rise-bits` (`Cells`): every bit of a
template 1 stays 1 with probability `keep`, every template 0 becomes 1 with
probability `rise` (1/65536 units, a xorshift64 stream seeded by the splitmix64
mix of the seed). Same seed, same image; the seed plays the role of the unit.

`Fill(b)` and `Random(seed)` write the same set of bytes. On a machine at the
post-boot hand-off (`GameBoy::new`) that set excludes what the model's boot ROM
writes (`ram_init::boot_writes`, which for OBJ palette RAM depends on the
cart's CGB flag and for the CGB HRAM stack on a held combination); on a
machine about to run a boot ROM
(`GameBoy::new_with_boot`) it is everything, and the boot ROM then clears its
own part.

Cart SRAM, WRAM, HRAM, VRAM, OAM and wave RAM are drawn in that order from one
stream, which the post-boot fill advances only for the bytes it writes: a seed
gives those memories one image at power-on and another at the hand-off.
Palette RAM (CGB/AGB only) draws from a second stream of the same seed, BG
then OBJ, and draws every byte whether or not it is kept (`ram_init::Streams`,
`Interconnect::fill_uninit`). So a seed gives one palette image on both paths
(`lib_tests/ram.rs`).

A `.sav` load replaces cart SRAM after the fill. Save states carry RAM, so a
loaded state is unaffected.

## Boot ROM residue

The post-boot install (`interconnect/boot/residue.rs`, `boot/palettes.rs`
`Choice::bank2`) writes what each boot ROM leaves, derived from its code and
held to every dumped boot ROM by `tests/bootrom.rs`: both machines start from
`Fill(0xFF)`, so HRAM and every WRAM bank must agree byte for byte, footprint
and values, for each cart path.

* The logo the boot ROMs read is the cart's own when the model's boot ROM
  accepts it, else the standard one (`Interconnect::boot_logo`): DMG0, DMG and
  MGB hang unless all 48 bytes match, CGB / AGB unless the first 24 do
  (`$00D8`), and the SGB boot ROM checks none (measured: a cart with a foreign
  logo hands off). A refused cart (test ROMs without a logo) never reaches a
  hand-off on hardware and gets a standard cart's residue. The same choice
  feeds the VRAM logo tiles: a CGB or SGB cart's own lower half shows.
* DMG family, FFFA-FFFD: the logo routine's last `push bc` (`$0098`: C after
  seven of its shift rounds on the last logo byte, `$39` for the standard
  one; B = 1) and its caller's return address (`$002E`; DMG0 `$0073`; SGB
  `$00B2`).
* SGB / SGB2, C000-C05F: the six packets carrying header `$0104-$014F`, each
  `$F1 + 2n`, the sum of its 14 data bytes, the data (zero past `$014F`).
* CGB / AGB, FF80-FFAF: the logo copy. FFF2-FFFD: `71 02 4D 01 de FF 0D 00 rr
  rr mm 00`, the fade's last `$0262` frame (BC, DE, HL = `$014D`, return
  `$0271`) under the hand-off routine's frame wait (`push hl` = `$000D`) and
  return addresses: `de` `$C1` for a CGB-flagged cart, `$00` for a DMG one;
  `rr rr` `$05D3` (CGB-flagged), `$0603` (title checksum `$58` / `$43`, the
  logo map), `$05F5` (other DMG carts); `mm` `$F9`, `$F8` on the AGB. A held
  combination (manual palette) adds FFEC-FFF1 `75 05 01 bb 3F 05` (`bb` the
  palette's bits 5-7) and widens the footprint (`boot_writes`, flagged by
  `Interconnect::boot_manual_palette`).
* CGB / AGB, WRAM bank 2: cleared, then D000 the title checksum (Nintendo
  licensee), D003 the joypad code (DMG carts), D005 / D007 / D00A a held
  combination's index and the automatic set and bits it replaced, D008 / D00B
  the palette's set and bits 5-7, D840-D87F white (`FF 7F`), D900 the 30
  shuffled sets' offsets (the 30th read from the colour table's first bytes)
  and six clear bytes, DA00-DCFF the 96 eight-byte windows those offsets
  address in the colour table, which runs on into the manual codes. CGB,
  CGB E and AGB leave the same bank. `cgb0` (no model of its own) uses other
  D00x addresses.

## Open bus

An undriven cartridge-bus read (cart RAM disabled or absent, beyond the chip,
the upper nibble of MBC2 RAM, an MBC3 register gap) returns the last byte driven
on the cartridge data bus if that drive was within `EXT_BUS_HOLD_DOTS` (4 dots,
one single-speed M-cycle), else $FF.

* Drivers: every CPU read of ROM or of cart RAM that answers, every CPU write
  to 0000-7FFF / A000-BFFF, OAM DMA and VRAM DMA source reads of ROM / cart RAM,
  and on the DMG family WRAM reads and writes (its WRAM chip shares the
  cartridge bus; CGB WRAM sits on the SoC's own bus). The halted CPU's idle
  fetches, debugger pokes and a CPU write an OAM DMA conflict derails drive
  nothing (gambatte `oamdma_src{A000,BF00}_busypushA001_2` [dmg08, cgb04c]:
  after a derailed `push` to $A000 the transfer's next read of absent cart
  RAM still sees $FF).
* Evidence for the hold: BH (DMG: the read opcode comes back; `ld a,($A000)`
  returns $A0), TRICKY ($0A0A from `ld a,(bc)`), MGBA (a GBC game needing the
  same). Evidence for the drain: GBCTR (pull-ups; values from more than a
  moment ago drift to 1), and mooneye `emulator-only/mbc2/ram` — verified on
  hardware — reads $xF from disabled MBC2 RAM two M-cycles after a `push`
  to WRAM.
* Not modelled: the analog, per-bit, temperature-dependent drain between one
  and two M-cycles (GBCTR, BH). Double speed keeps the same 4-dot hold, i.e.
  two CPU M-cycles; no measurement exists.
* State: the byte and its cycle stamp are serialized (since `STATE_VERSION` 30).
* MBC3 RTC registers are not open bus: their unused bits read 0. rtc3test
  `tests.md` "Valid bits" ("should always read back as 0") passes on an
  original MBC3 (krikzz forum, "x7 MBC3 RTC implementation bugs"); undriven
  bits would carry the preceding opcode ($5E/$56/$4E/$7E/$0A) and fail it.
  `RTC_MASKS`, pinned by `mbc3_rtc_register_write_masks`.

## Tests, golden and harness pins

* Model tests (`lib_tests/ram.rs`): each memory/model's generated bytes
  against the measured structure within tolerance (DMG stripes exact on the
  strong bytes, weak flips 3.3-4.1%; CGB template with the column, 1->0
  1.4-1.9%, 0->1 0.07-0.2%; AGB 58-62% / 25-29% by address bit 7; DMG OAM and
  HRAM 47-53% with no parity bias; CGB HRAM 26-34% even / 65-73% odd; DMG wave
  40-60%; CGB wave exactly `00 FF` x8; cart SRAM 48-52%; CGB/AGB OBJ palette
  RAM 30-34.5% / 61-65.5% by address bit 1 over 32 seeds, no parity bias), the
  boot footprint (palette RAM per cart flag, and `Fill` / `Random` reaching
  the rest of OBJ palette RAM), determinism per seed, and that a re-init
  depends only on the last choice, and that a seed draws one palette image
  with and without a boot ROM, and that `retain_ram_from` carries every
  byte over. `tests/bootrom.rs` `cgb_boot_rom_hands_off_like_the_direct_install`
  holds the installed palette RAM, HRAM and WRAM to the dumped CGB, CGB E and
  AGB boot ROMs' hand-off, `dmg_boot_rom_converges_to_post_boot` HRAM and
  WRAM to the DMG0, DMG, MGB, SGB and SGB2 ones; `lib_tests/boot.rs`
  `boot_hram_residue_matches_the_hardware_dumps` holds the DMG and CGB HRAM
  residue to GDMP, `boot_bank2_residue_matches_the_hardware_dumps` bank 2 to
  the CGB and AGB WRAM dumps, and `sgb_boot_stack_follows_the_carts_last_logo_byte`
  the SGB stack to `sgb_boot.bin`, without the boot ROMs present.
  Open bus (`lib_tests/open_bus.rs`): `ld a,(bc)` reads $0A0A, `ld a,($A000)`
  reads $A0, a read two M-cycles after the drive reads $FF, DMG WRAM fetches
  drive the bus and CGB ones do not, MBC2's upper nibble, the debugger view.
* Golden and suites pin their own init: `RamInit::PowerOn(PINNED_RAM_SEED)`
  (`tests/common/mod.rs`; `SLOPGB_RAM_SEED` overrides it for a seed sweep).
  `golden_machine_applies_the_pinned_power_on_ram` and
  `golden_fingerprint_is_independent_of_prior_ram_init` prove a default
  change or user setting (fills, noise, the model at five other seeds) moves
  nothing.
* No suite runs on zeroed RAM. Twenty DMG ROMs depend on OAM they never
  write and get an OAM-only clear after boot (`harness::clear_oam`), listed
  with the reason at the pin:
  * gbmicrotest `ppu_sprite0_scx{0..7}_b`, `sprite4_{0..7}_b`,
    `sprite_{0,1}_b` (`OAM_CLEARED`): they enable objects, write at most four
    entries and read STAT on line 1 after an object-free mode 3; any
    unwritten entry with a visible Y and X < 168 lengthens it (Pan Docs OAM,
    "Rendering overview"). The DMG-CPU-08 post-boot OAM (GDMP
    `fexx_ffxx_dumper_dmg08.bin`) fails all 18 (entry 37, Y 14 X 4, sits on
    line 1); without entry 37 they pass. The suite's references came from a
    flash cart that restarts the console through /RES without a power cycle
    (MetroBoy README; gb-live32 `main.rs`), so they were never taken over
    power-on OAM. Their `_a` siblings need no clear: extra objects only
    lengthen mode 3 further, which `_a` expects.
  * age `oam/oam-write-dmgC` and `stat-mode-sprites-dmgC-cgbBCE` [Dmg]
    (`DMG_OAM_CLEARED`): oam-write's line-start row-0 write glitch copies
    FE0C-FE0F, never written, into FE04-FE07, which its table needs at 0;
    stat-mode-sprites leaves 24 entries unwritten with objects on. Both fail
    over the dmg08 OAM and at every seed, and pass with OAM cleared. The age
    capture setup is undocumented.
* The gambatte suite starts every CGB-flagged cart on CGB with OBJ palette 0
  colour 2 = `$4261` (`SHOWN_OBJ_COLOURS`,
  `tests/gbtr/gambatte/reference_unit.rs`, written through FF6A/FF6B at
  hand-off, OCPS restored): the one power-on OBJ colour a reference shows,
  read back from the reference pixel through the howto's colour conversion.
  The references are frames over one unit's cells, so a ROM that shows an
  OBJ colour it never wrote shows that unit's; the model draws another
  unit's. Three ROMs show it, the `scx_during_m3` `spx2` rows of the seed
  sweep. Complementing all 64 OBJ palette bytes changes no other judged
  frame (2026-12-07), so the other entries and bit 15 keep the model. The
  core, the golden and the other suites are not touched: there the seed
  decides.
* gbmicrotest's protocol: each verdict is one `test_end2` store to $FF82
  (`macros.inc`) and an endless loop, with no "not done" value, so every ROM
  runs the howto's two frames (`is_if_set_during_ime0`: 0.6 s) and $FF82 is
  read once. All 13 `poweron_oam_*` ROMs read unwritten $FE35, and six of
  them (`000`, `005`, `070`, `119`, `184`, `233`) pass only if it is not $FF;
  two `poweron_obp*` ROMs read registers `RamInit` does not cover. These are
  per-unit values the pinned seed happens to satisfy.
* `roms/mbc6` exerciser test 4 checked "disabled RAM reads $FF" with
  `ld a,[$A000]`, which on hardware reads its $A0 operand; it now checks the
  read misses the stored byte.
* Exposed core fix: a DMG with LCDC.1 clear selects but never fetches objects,
  so the object-keyed timing laws key on fetched objects
  (`Ppu::line_fetches_objects`; [ppu-render.md](ppu-render.md));
  gambatte `scx_during_m3` and `window/late_wx_scx{3_2,5_1}` [dmg08] pin it
  over the dmg08 unit's real OAM (`dmg_obj_off_frame_ignores_power_on_oam`).

## Seed sweep

`SLOPGB_RAM_SEED=<seed> cargo test -p slopgb-core --test gbtr` (+ mooneye) at
seeds 1, 0xDEADBEEF, 42, 0x123456789ABCDEF0 and u64::MAX against the pinned
census. Mooneye holds at every seed. The only seed-sensitive census rows are
the gambatte `oamdma/oamdma_srcFF00_{busyread0000,busyreadA000,busyreadC000,readFE00}`
[Dmg] ROMs (all four fail at seeds 1 and 42; `readFE00` alone at the other
three). An OAM DMA from $FF00 on DMG copies WRAM $DF00-$DF9F (a $00 run whose
even bytes are weak cells) into OAM, and the printed byte depends on the
noise those cells carry (the exact path — the copied byte itself or a
mode-2 OAM read mixing the noisy rows — is not traced). The expected output encodes the dmg08 unit's cells; another unit's weak cells
differ, so the variation is hardware, and the pinned seed is a unit on which
they agree. No other row moves.

Palette RAM adds none. Three rows read power-on OBJ palette RAM, gambatte
`scx_during_m3/scx_during_m3_spx2`, `scx_during_m3_spx2_ds` and
`scx_attrib_during_m3_spx2_ds` [Cgb]: an object at x = 2 puts OBJ palette 0
colour 2, which the ROM never writes, on x = 0 of lines 0-7. Their reference
PNGs are that suite's own frames over that OBJ palette measurement and want that unit's word,
`$4261` (bytes 4-5). The model draws another word per seed (`$0462` at the
pinned one), so over the model alone all three fail at the pinned seed and at
all five, by those 8 pixels' colour alone; the chance a seed draws that
15-bit word is 1 in 14 000. The gambatte suite therefore installs that word
(below), and the three pass at every seed.

`cargo test -p slopgb-core --test gbtr golden_seed_sweep -- --ignored
--nocapture` lists the golden lines that move with the seed (the cases that
show power-on RAM on screen): 57 of 9020, all frame hashes —
39 gbmicrotest DMG sprite ROMs (`sprite_*`, `sprite4_*`, `ppu_sprite0_*`,
`ppu_spritex_vs_scx`, `ppu_win_vs_wx`, `ppu_sprite_testbench`) and age
`stat-mode-sprites` [Dmg] and gambatte `sprites/11spritesPrLine_10xposA8`
[Dmg] (objects on, OAM entries left unwritten: power-on OAM shows as
sprites); gambatte `oamdma_src{F000,FE00,FF00}_*` and
`oamdmasrcC000_hdmasrc0000` (WRAM copied to OAM or the screen); mooneye /
wilbertpol `utils/dump_boot_hwio` [Dmg] (prints wave RAM and HRAM); wilbertpol
`intr_0_timing` [Dmg] and `intr_1_timing` [Dmg, Cgb] (their end screen
reads RAM they never wrote); the three gambatte `spx2` ROMs above [Cgb]
(power-on OBJ palette RAM as an object's colour), the only ones in the
collection that show palette RAM. The golden pins one seed, so these are fixed
there; five of them feed `golden_fingerprint_is_independent_of_prior_ram_init`.

Recapturing the golden for the palette model moved three frame hashes and no
audio hash: the `spx2` ROMs [Cgb]. Every other CGB-flagged ROM hashes the same
with OBJ palette RAM at `$FF` and with the model.

## Accuracy against the measured units

Bit and byte agreement of the default image with the actual dumps (the
ceiling for a model that does not copy one unit's weak-cell positions is
about 96% for DMG WRAM and 98% for CGB WRAM; independent biased noise peaks
at 56-58%):

| Memory | `PowerOn` bits / bytes | `Random` | `Fill(0)` |
|---|---|---|---|
| DMG WRAM vs dmg08 | 96.5% / 78.4% | 50.0% / 0.4% | 49.9% / 43.7% |
| CGB WRAM vs cgb (banks 0-1, 3-7) | 98.2% / 87.5% | 50.0% / 0.3% | 50.8% / 49.5% |
| AGB WRAM vs the AGB WRAM measurement | 56.0% / 1.2% | 49.9% / 0.4% | 56.6% / 3.9% |
| DMG OAM + HRAM vs dmg08 | 50.4% / 1.4% | 48.3% / 0% | 50.4% / 0.4% |
| CGB HRAM (untouched bytes) vs cgb | 55.1% / 0% | 51.5% / 0% | 50.8% / 3.0% |
| CGB OBJ palette RAM (bytes 1-63) vs the OBJ palette measurement (GPAL) | 59.1% / 1.6% (55.1% mean over 512 seeds) | 47.6% / 0% | 52.0% / 3.2% |

The structured memories sit at that ceiling; the noise-only ones can only
match in distribution, which the model tests check.

## Quick power cycle

QPC: RAM survives switching off and on again (PD; on the CGB, Patashu; on
the AGB, "consistent 99.9% of the time on hard reset").
`GameBoy::retain_ram_from(previous)` builds that machine: it fills
the memory `init_ram` fills (cart RAM, WRAM, HRAM, VRAM, OAM, wave RAM, CGB
palette RAM) from the previous machine, byte for byte, and the boot ROM or
the post-boot install then writes its own footprint as at any power-on. A
byte the previous machine lacks (another model's extra banks) keeps the fresh
fill. Every cell is kept: no Game Boy measurement of off-time against loss
exists, and SKO shows retention spanning 12 ms to 13 s across SRAM parts and
collapsing quickly once it starts, so no decay curve is modelled. The QPC
reports do not say which memories they checked; every array is kept alike.
The frontend's `Shift+R` uses it
([`../ui-state/startup-and-boot.md`](../ui-state/startup-and-boot.md), "Reset vs
quick power cycle"); `R` keeps its meaning, a long power-off that re-draws RAM.

## Temperature

PD says power-on contents are "random nonetheless, even depending on factors
such as the ambient temperature", with no source; the linked visualisation
(CPP) does not mention temperature. HBF measures generic SRAM: the power-up state of individual cells
shifts with temperature, in directions that differ per cell, and the image
stays largely the same. SKO: remanence lengthens as temperature falls, by an
amount that varies widely between chips. Nothing quantifies either for a Game
Boy's RAM, so neither is modelled: the seed stands for one unit at one
temperature.

## What remains unit-specific or unknown

* Everything noisy is per unit: polarity of the DMG stripes (GDMP vs SB),
  the CGB-E and AGB structure, MGB/SGB/SGB2 WRAM, HRAM/OAM/wave bias (GDMP vs
  SB). MGB, SGB and SGB2 have no published dump of any memory; the AGB has
  the AGB WRAM measurement only (GAGB's HRAM is the CGB table).
* How fast RAM decays with time off, and how temperature moves power-on
  contents or remanence on Game Boy hardware: unmeasured.
* CGB0's power-on wave RAM (its boot ROM leaves it): unknown; noise when the
  `cgb0` boot ROM runs.
* OBJ palette RAM rests on one unit of unrecorded revision: whether the
  address-bit-1 bias holds on every CGB revision and on the AGB, how many
  cells settle the same way at each power-on (one byte was read twice and
  agreed), and what BG palette RAM and OBJ byte 0 hold before the boot ROM
  writes them (no cart can read that) are all unmeasured. The dumper needs a
  cart with SRAM and its loader is not recorded; colours written by software
  would not carry bit 15 at the two class densities, so the image reads as
  settled cells.
* The open-bus drain profile between one and two M-cycles, and at double
  speed.
* Whether the age DMG unit's OAM was power-on noise: `oam-write` and
  `stat-mode-sprites` pass on hardware only over a harmless OAM, so the
  capture likely ran after earlier code had cleared it. `oam-read` no longer
  needs that: its failure came from the read corruption also writing the
  preceding row, which Pan Docs does not describe ([ppu-render.md](ppu-render.md),
  "DMG OAM corruption bug").
