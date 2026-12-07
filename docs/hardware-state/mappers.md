# Special-hardware mappers

MBC7, HuC1, HuC3, MMM01 and TAMA5. MBC1-6 live in [io-misc.md](io-misc.md) and the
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

## MMM01 (types $0B-$0D, `cartridge/mmm01.rs`)

Sources: Pan Docs "MMM01" (from tauwasser's wiki, which was unreachable),
gbhwdb (Momotarou Collection 2: DMG-MC-SFCN-01 board, 8 Mbit ROM, 8 KiB
SRAM, MM1026A supervisor).

- **Detection:** the mapper shows the last 32 KiB at power-up, so the header
  the boot ROM checks sits at `(size - 32 KiB) + $100`; $0100 holds the first
  game's. `cartridge::boot_header` returns that header when it has the
  Nintendo logo and type $0B-$0D, else the image. The logo is required: the
  test library holds nine MBC1/MBC5 games (Balloon Kid, Megalit, Operation C,
  Pac-Attack, Tintin in Tibet, 1942, Spawn, Shadowgate Classic, The Jungle
  Book) with $0B-$0D at that offset by chance. Type, ROM/RAM size codes,
  `supports_cgb`, `supports_sgb`, `GameBoy::auto_model`, `rom_supports_sgb`,
  the save-state ROM key and the frontend's Cart info box all read
  `boot_header`. A $0B-$0D type at $0147 without that header also loads as
  MMM01.
- **Registers:** four 7-bit registers at 0000/2000/4000/6000, all $00 at
  power-up. Unmapped, every bit is writable; writing bit 6 of 0000 enters
  mapped mode, after which only the MBC1 fields (RAM enable, ROM bank low,
  RAM bank low, mode) change. The ROM bank mask (6000 bits 1-5, lowest bit
  read as 0) and RAM bank mask (0000 bits 4-5) lock their ROM/RAM bank low
  bits in both modes; 4000 bit 6 locks the mode bit.
- **Mapping:** unmapped, 0000-7FFF is the last 32 KiB. Mapped, the bank is
  ROM bank high (4000 bits 4-5) : mid (2000 bits 5-6) : low (2000 bits 0-4);
  0000-3FFF takes only the masked low bits, 4000-7FFF maps game bank 0 as 1
  (the remap looks at the unmasked bits only). RAM: RAM bank high (4000 bits
  2-3) : RAM bank low, whose unmasked bits read 0 in mode 0. Multiplex (6000
  bit 6) swaps RAM bank low and ROM bank mid; its mode 0 locks 0000-3FFF to
  game bank 0.
- **Unverified:** RAM access while unmapped (the RAM enable governs it in
  both modes here); whether ROM bank low bit 0 moves 4000-7FFF while
  unmapped (always 1 here, per the diagram); whether the write that maps the
  game also takes the RAM bank mask it carries (it does here; the one RAM
  cart writes the same mask twice).
- **Reset:** the registers only clear at power-up; a frontend reset rebuilds
  the cartridge, so the menu runs again.
- **Battery image:** plain SRAM ($0D only).
- **Real games:** none run; no MMM01 cart (Momotarou Collection 2, Taito
  Variety Pack, Mani 4 in 1) is in the test library. A unit test boots a
  synthetic 128 KiB multicart whose menu maps its second game from HRAM.

## TAMA5 (type $FD, `cartridge/tama5.rs`)

No Pan Docs page (neither the pinned copy nor upstream as of 2026-12-07).
Sources: the gbdev forum thread "TAMA5 (WIP)" (topic 469: endrift's
register map and command list, skaman's cart-reader RAM sequences,
CasualPokePlayer's and Lesserkuma's findings), tauwasser's DMG-AOMJ-JPN
schematic, gbhwdb (TAMA5 + TAMA6 + TC8521AM). Two facts come only from an
emulator's comments: MAME's `tama5.cpp` header notes trace the game reading
register $C after an RTC read, and sending command $52. Nothing was taken
from emulator code.

- **Board:** TAMA5 bus interface, TAMA6 (a Toshiba TMP47C243M 4-bit MCU
  with mask ROM: RAM, clock logic, buzzer), TC8521AM RTC, TAMA7 ROM; a CR2016
  backs the MCU and RTC. The schematic gives the TAMA5 only A15, A14, A0,
  /CS, /RD, /WR and D0-D3, and five ROM lines RA14-RA18 (512 KiB).
- **Interface:** A000-BFFF decoded on A0 alone. A001 writes select a
  register (low nybble); A000 writes it or reads it, driving only D0-D3 (the
  high nybble is open bus). Registers: 0 ROM bank RA14-17, 1 RA18 (bit 0),
  4/5 data in low/high, 6/7 command high/low (the register 7 write runs it),
  A status (reads 1, ready: the forum's $F1 / $A1), C/D data out low/high.
  ROM-area writes do nothing; 0000-3FFF is bank 0.
- **Commands:** $00-$1F write data in to RAM byte n, $20-$3F read RAM byte
  n into data out (32 bytes; skaman's ranges, which his cart reader used).
  $80-$87: transparent RTC access, bit 0 read, bits 1-2 page, register
  number in $4, value in $5; a read lands in $C. TAMA6 commands, BCD with
  tens in $5 and ones in $4: $40/$41 timer enable off/on ($41 also zeroes
  the seconds), $44/$45 set minutes/hours, $46/$47 get them, $50/$51 alarm
  enable off/on.
- **TC8521AM:** four pages of registers 0-C. Page 0 is the clock (seconds,
  minutes, hours, day of week, day, month, year as BCD digits), page 1 the
  alarm (minutes to day, bit 0 of $A = 24-hour mode, $B the 2-bit leap-year
  counter, a leap year when 0), pages 2-3 free nybbles. Unwired bits read 0.
  The PAGE register ($D) reads the enable bits (2 alarm, 3 timer) over the
  page; TEST ($E) and RESET ($F) read 0. The TAMA6 filters writes to $D and
  $F; a TEST write is dropped too. With the timer enabled the clock counts
  whole seconds from `tick_time` dots: 59 s carries into the minute, then
  the hour (00-23, or 12, 1-11 with bit 1 of the hour tens as PM), the day
  of week (0-6) and the date (month lengths, February 29 days at leap
  counter 0), the year carry stepping the leap counter.
- **Battery image:** the 32 RAM bytes, then 57 bytes: the four pages' 52
  nybbles one per byte, the PAGE enable bits, the sub-second dot counter (LE
  u32). A 32-byte `.sav` loads its RAM alone. No other emulator's TAMA5
  clock footer is read (none is described in writing).
- **Unknown, so absent or guessed (marked):** the power-on ROM bank (0
  here) and whether bank 0 maps at 4000; reads of registers other than A, C,
  D and of A001 (open bus here); where $46/$47 put their result (here tens
  in D, ones in C, mirroring the input); D after an RTC read (0 here);
  $43, $48-$4F, $52-$7F and $88-$FF (nothing here; the game sends $43
  and $52, effects unknown; $70-$7F may echo the command); the TAMA6's minute/hour caching; the alarm (it drives the MCU
  and buzzer, not the Game Boy); command latency (the status always reads
  ready); invalid BCD digits (they count on in binary; endrift's unconfirmed
  probes show other carries) and Lesserkuma's year-digit and leap-flag
  observations.
- **Real games:** none run; Game de Hakken!! Tamagotchi - Osutchi to
  Mesutchi is not in the test library.
