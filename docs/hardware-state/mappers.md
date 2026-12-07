# Special-hardware mappers

MBC7, HuC1 and HuC3. MBC1-6 live in [io-misc.md](io-misc.md) and the
cartridge module docs, the Game Boy Camera in [camera.md](camera.md). No golden or suite ROM uses these mappers; each is
pinned by its unit suite under `crates/slopgb-core/src/cartridge_tests/`.
No hardware-verified test ROM exists for any of them (checked: the gbtr v7.0
bundle, the mooneye/gambatte/age/mealybug/gbmicrotest/SameSuite sources).

## MBC7 (type $22, `cartridge/mbc7.rs`)

Sources: Pan Docs "MBC7", the gbdev forum thread it cites (topic 448),
Microchip DS21712C (93LC46/56/66), gbhwdb (DMG-A47-01 boards).

- **Banking:** 2000-3FFF selects the 4000-7FFF bank, 7 bits, bank 0 maps as
  itself ("Same as for MBC5"). 6000-7FFF has no register.
- **Enables:** $0A at 0000-1FFF and $40 at 4000-5FFF, both full-byte
  compares; anything else clears that enable. With either clear the window is
  undriven (open bus).
- **Register file:** A000-AFFF decodes address bits 4-7 only. Ax0x/Ax1x
  (write-only) and Ax7x, Ax9x-AxFx read $FF, Ax6x reads $00, B000-BFFF reads
  $FF.
- **Accelerometer:** $55 to Ax0x erases both latches to $8000 and arms one
  latch; $AA to Ax1x then latches `$81D0 + offset` per axis (X at Ax2x/Ax3x,
  Y at Ax4x/Ax5x, little endian). A second $AA without an erase changes
  nothing. Power-on latches read $8000 and count as erased. Input arrives
  through `GameBoy::set_tilt(x, y)`: signed offsets in sensor counts, about
  $70 per g. Signs follow Pan Docs (X lower towards the right, Y higher
  towards the top), confirmed in Kirby Tilt 'n' Tumble: X = -48 rolls Kirby
  right, Y = +48 rolls him up.
- **Not modelled:** the sensor noise when the CPU HALTs within 1.2 ms of a
  latch (HALT stops PHI, which the sensor's sampling uses); the latch is
  exact. No range clamp: the core latches whatever offset it is given.
- **EEPROM:** a 93LC56 wired x16 (128 words); gbhwdb lists an LC56 on the
  Command Master board too, so every MBC7 cart gets 256 bytes. Ax8x pins:
  bit 7 CS, bit 6 CLK, bit 1 DI, bit 0 DO. Reads return the pin state, bits
  2-5 read 0 (unverified). Protocol per the datasheet:
  - a start bit is CS and DI high on a CLK rise; leading zeros are ignored;
  - 2 opcode + 8 address bits (top address bit ignored) follow;
  - READ outputs a dummy 0 after the last address bit, then D15..D0, then
    the next word with no dummy bit (sequential read wraps at word $7F);
  - WRITE/WRAL take 16 data bits; WRITE/ERASE/ERAL/WRAL start on CS falling,
    only under EWEN (the chip powers up in EWDS) and only when fully clocked;
  - the self-timed cycle runs for the typical TWC 4 ms (WRITE/ERASE),
    TEC 8 ms (ERAL), TWL 16 ms (WRAL) of wall time (`tick_time` dots);
    raising CS again shows Ready/Busy on DO; a busy chip ignores start bits;
  - DO floats when not driving and reads 1 (the datasheet needs a pull-up
    to read Ready; Kirby's save routine waits for DO = 1).
- **Battery image:** the 256-byte EEPROM, each word high byte first: the
  order the chip shifts bits out and mGBA's MBC7 `.sav` layout (Kirby's
  signature reads "TAMA" in it). SameBoy stores words low byte first, so its
  saves load byte-swapped. Only an exact 256-byte image is accepted.
- **Rumble:** the type byte says "+RUMBLE", but no source names a rumble
  register; none is modelled.
- **Real game:** Kirby Tilt 'n' Tumble (USA) boots on CGB, passes the
  "hold flat" calibration, writes its EEPROM, reaches level 1 and rolls with
  tilt; the saved EEPROM reloads unchanged; a save state round-trips.

## HuC3 (type $FE, `cartridge/huc3.rs`)

Sources: Pan Docs "HuC-3" and the gbdev forum thread it cites (topic 744:
endrift, CasualPokePlayer and cuavas hardware probes on Robopon and Pocket
Family GB2).

- **Banking:** 2000-3FFF is a 7-bit ROM bank, bank 0 maps as itself;
  4000-5FFF the RAM bank, mirrored at the RAM size.
- **Modes** (0000-1FFF, low nibble): $0 RAM read-only, $A RAM read/write,
  $B mailbox write, $C mailbox read, $D semaphore, $E IR; any other value
  leaves A000-BFFF undriven and drops writes. A12-A0 are not decoded.
- **Register reads:** D7 is not connected, so bit 7 reads open bus. One
  7-bit mailbox backs $B and $C (command in bits 6-4, argument or response
  in 3-0). $D reads mailbox bits 6-2, bit 1 high and the ready bit 0; $E reads
  mailbox bits 6-2 and bits 1-0 = 0.
- **MCU commands** (a $D write with bit 0 clear runs the mailbox): $0/$1
  read the nybble at the access address (into the response; $1 then
  increments), $2/$3 write the argument ($3 increments), $4/$5 set the
  address's low/high nybble, $6 extended, $7 nothing. $08-$1F ignore
  writes; $07 keeps only bit 0.
- **Extended:** $0 copies the clock ($10-$15) into $00-$05; $1 loads the
  clock from $00-$05 only when $06 = 1 and $07 = 0, then clears $06, moves the
  event time ($58-$5D) by the same delta, and restarts the minute; $2
  answers 1 (the games refuse to start otherwise); $E and the rest do nothing.
- **Clock:** minute of day ($10-$12, rolls at 1440) and a 12-bit day count
  ($13-$15) that wraps, advanced from `tick_time` dots, never the host clock.
- **Power-on memory:** all zero except the read-only constants seen in a
  hardware dump: $09 = 1, $1E = $E, $1F = 1.
- **Approximations:** commands finish at once, so the semaphore never reads
  busy (hardware latency varies and was never measured). The tone generator
  is silent: no source gives its waveforms. Alarms are not modelled (they
  fire off console power, or with $07 set). The other firmware bookkeeping in $08-$1F
  (alarm pointers, last tone) is not modelled.
- **IR:** no partner: bit 0 of $E reads 0. Writes to $E reach nothing.
- **Battery image:** SRAM, then 132 bytes: the 256 nybbles packed two per
  byte (even address in the low half, mGBA's packing) and the sub-minute dot
  counter (LE u32). mGBA's 136-byte footer (same 128 bytes + a 64-bit host
  timestamp, ignored) also loads; an SRAM-only `.sav` loads its RAM alone.
- **Real game:** Robopon Sun (USA) boots on CGB, passes the status check,
  opens Set Date/Time and reaches gameplay from New Game. It writes 8 to
  $72 (the alarm-list terminator the forum describes) and latches the
  running clock: after about 160 s its $00 scratch holds minute 2.

## HuC1 (type $FF, `cartridge/huc1.rs`)

Sources: Pan Docs "HuC1" and the jrra.zone article it cites.

- **Banking:** 2000-3FFF is a 6-bit ROM bank, 4000-5FFF a 2-bit RAM bank
  (Pan Docs: "at least" 6 and 2 bits). Bank 0 maps as itself at 4000
  (unverified; HuC3, its successor, does so). 6000-7FFF does nothing.
- **No RAM enable:** 0000-1FFF only picks the A000-BFFF mode, comparing the
  full byte: $0E is IR, anything else RAM (so the $0A/$00 some games write
  both mean RAM).
- **IR register:** reads $C1 when light is seen, $C0 when not; with no
  partner it always reads $C0. Writes ($01 transmitter on, $00 off) reach no
  receiver and never touch RAM.
- **Battery image:** plain SRAM (type $FF is HuC1+RAM+BATTERY).
- **Real games:** none run; Pokémon Card GB and Pocket Bomberman (Japan)
  are not in the test library (their USA releases are MBC5).

## Not implemented: MMM01, TAMA5

Both still fail with `UnsupportedMapper`; no test ROM or library game
exercises either.

- **MMM01** ($0B-$0D): Pan Docs "MMM01" specifies it fully, but its
  power-on header sits in the last 32 KiB (unmapped mode), so detection and
  the header-flag reads (`supports_cgb`/`supports_sgb`, `GameBoy::auto_model`,
  `rom_supports_sgb`) must look there instead of at $0100.
- **TAMA5** ($FD): the pinned Pan Docs copy has no TAMA5 page.
