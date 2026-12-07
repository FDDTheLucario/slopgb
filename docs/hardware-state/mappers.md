# Special-hardware mappers

MBC7, HuC1, HuC3, MMM01 and TAMA5. MBC1-6 live in [io-misc.md](io-misc.md) and the
cartridge module docs, the Game Boy Camera in [camera.md](camera.md). No golden or suite ROM uses these mappers; each is
pinned by its unit suite under `crates/slopgb-core/src/cartridge_tests/`.
No hardware-verified test ROM exists for any of them (checked: the gbtr v7.0
bundle, the mooneye/gambatte/age/mealybug/gbmicrotest/SameSuite sources).

## MBC7 (type $22, `cartridge/mbc7.rs`)

Sources: Pan Docs "MBC7", the gbdev forum thread it cites (topic 448),
Microchip DS21712C (93LC46/56/66), gbhwdb (DMG-A47-01 boards), and the
driver of Kirby Tilt 'n' Tumble (USA, CRC32 E541ACF1), disassembled and
traced (every addressing mode) through boot, calibration, the options and
level 1. Addresses are bank:address in that ROM. What the game relies on is
evidence; what it never exercises stays unknown. Command Master, the other
MBC7 game, is not in the test library, so nothing is cross-checked with it.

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
  through `GameBoy::set_tilt(x, y)`: signed offsets in sensor counts, $70
  per g. X reads lower towards the right, Y higher towards the top (Pan
  Docs); the game rolls Kirby by `ref - reading` on each axis, so X = -48
  rolls him right and Y = +48 up.
- **Not modelled:** the sensor noise when the CPU HALTs within 1.2 ms of a
  latch (HALT stops PHI, which the sensor's sampling uses); the latch is
  exact and immediate. No range clamp: the core latches whatever offset it is
  given (the frontend sends at most 1 g).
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
    to read Ready after a cycle).
- **Driver (Kirby):**

  | Routine | Access |
  |---|---|
  | 03:4E03 | per frame (from 00:0900 via 03:4DC3): $0A to $0000, $40 to $4000; X = `Ax2x \| (Ax3x & $0F) << 8`, Y likewise, each kept as 12 bits shifted left 4 (FFF3-FFF6); then $55 to Ax0x, $AA to Ax1x latch next frame's sample |
  | 03:4E57 | mirrors each reading around its reference: `2 * ref - v` (refs in FFF7-FFFA) |
  | 00:3125 | jump: the mirrored Y rose by $300 or more since the previous frame, i.e. the raw Y fell by $30 counts or more between two latches (sets FFF2) |
  | 10:55B2 / 10:55D9 | "hold your Game Boy flat, then press A" (every power-on, and Options, BALANCE): a ring of the last 32 raw readings; A is ignored until it is full, then the average, low 4 bits dropped, becomes the reference and goes to EEPROM words 2-3 (05:65AF) |
  | 10:6624 / 10:578E | Options, POSITION FLAT/GB: GB moves the Y reference by -$4F0 ($4F counts) and stores the choice in word 4 bit 8 (05:658F) |
  | 05:67DA / 05:6878 | EWEN / EWDS from pin tables (05:67BE / 05:685C): `00 00`, `80 C0` (a leading 0), `82 C2` (start), 10 bits, `80 00` |
  | 05:67EB | WRITE: start, `01`, 8 address bits, 16 data bits (each `80`/`82` then the same with CLK), `00 00` (CS falls), `80` (CS rises), then polls bit 0 until 1 (05:6854), no timeout |
  | 05:6889 | READ: start, `10`, 8 address bits, `80`, then 16 times `C0 80` and a read of bit 0 with CLK low (D15 first: the dummy 0 is never sampled); `80 00 00` |
  | 05:68FC | EWEN, WRAL with 16 data bits, polls bit 0 (05:69A1), EWDS |
  | 05:6315 | power-on: words 0-1 must read "TAMA", else WRAL $0000 and write the signature |

  EEPROM layout: words 0-1 signature, 2-3 X/Y reference, 4 POSITION,
  $08-$1F a record and $20-$43 three 12-word file slots, each block ending in
  a byte-sum checksum (05:64F1), with a copy $3C words up ($44-$7F); 05:6366
  restores a block from the copy that passes its checksum and zeroes both
  when neither does. Only $00, $80,
  $C0, $82 and $C2 are written to Ax8x; only bit 0 is ever read back
  (05:6857, 05:68E7, 05:69A4). The game sends READ, WRITE, EWEN, EWDS and
  WRAL; never ERASE or ERAL.
- **Status of each approximation against the driver:**
  - enables: the game writes $0A and $40 before every access (03:4E0D,
    05:631A, ...) and never any other value there, so the disabling values
    and the full-byte compare stay Pan Docs' (unexercised);
  - bank 0 at 4000: the game selects bank 0 once at power-on (00:0199) and
    switches again before touching 4000-7FFF (unexercised);
  - the latch: always $55 then $AA, read back at least 15.5 ms later
    (shortest gap in a traced run). An immediate latch and one that settles
    within Pan Docs' 1.2 ms look the same to it (unexercised);
  - HALT noise: the shortest gap from a latch to the next HALT is 13.8 ms
    (57,816 dots), so the game never HALTs inside the 1.2 ms window
    (unexercised);
  - centre: the game calibrates at every power-on and works from the
    average, so the absolute centre is unconstrained; it keeps only the low
    12 bits (03:4E1E `and $0F` on the high byte), and $81D0's $1D0 sits well
    inside that field (unconstrained);
  - scale: POSITION GB is a 45-degree hold, and its Y offset is $4F counts,
    $70 x sin 45° = 79.2: the game was tuned to $70 counts per g
    (corroborated);
  - range: no clamp needed by the game. In a level it uses the signed high
    byte of `(ref - v) << 4` (16-count steps) as acceleration (00:2535 /
    00:255E); its cursor screens saturate at +$4B/-$4C counts on X and
    +$37/-$38 on Y (00:384F); a jump is a $30-count drop. All fit inside 1 g,
    the frontend's limit (unconstrained beyond);
  - EEPROM busy time: the game polls DO without a timeout, so any TWC/TWL
    works; ERASE/ERAL are never sent (TEC unexercised). Datasheet typicals
    kept;
  - Ax8x bits 2-5 (and 1, 6, 7): never read (unknown).
- **Battery image:** the 256-byte EEPROM, each word high byte first: the
  order the chip shifts bits out and mGBA's MBC7 `.sav` layout (Kirby's
  signature reads "TAMA" in it). SameBoy stores words low byte first, so its
  saves load byte-swapped. Only an exact 256-byte image is accepted.
- **Rumble:** the type byte says "+RUMBLE", but no source names a rumble
  register, and Kirby's driver touches only Ax0x, Ax1x, Ax2x-Ax5x and Ax8x
  (no B000-BFFF access either); none is modelled.
- **Real game:** Kirby Tilt 'n' Tumble (USA) on CGB (double speed): a blank
  EEPROM is formatted ("TAMA", the rest $0000); the hold-flat screen stores
  the off-level hold as its reference; in level 1 Kirby rolls with both
  axes, jumps on a 64-count flick but not a 40-count one, launches from the
  arrow holes and collects stars; POSITION GB is stored and read back after
  a power cycle, with the reference shifted. `tests/mbc7_game.rs`
  (`--ignored`, ROM from `SLOPGB_MBC7_ROM`) replays this. A level was not
  cleared, so the file-slot writes (05:661E) were not run.

## HuC3 (type $FE, `cartridge/huc3.rs`)

Sources: Pan Docs "HuC-3", the gbdev forum thread it cites (topic 744:
endrift, CasualPokePlayer and cuavas hardware probes on Robopon and Pocket
Family GB2), and the driver of Robopon - Sun Version (USA, CRC32 32CAEF11),
disassembled. Addresses are bank:address in that ROM. The game was written
against the hardware, so the protocol it relies on is evidence; what it
never exercises stays unknown. Nothing was taken from emulator code.

- **Banking:** 2000-3FFF is a 7-bit ROM bank, bank 0 maps as itself;
  4000-5FFF the RAM bank, mirrored at the RAM size.
- **Modes** (0000-1FFF, low nibble): $0 RAM read-only, $A RAM read/write,
  $B mailbox write, $C mailbox read, $D semaphore, $E IR; any other value
  leaves A000-BFFF undriven and drops writes. A12-A0 are not decoded.
  Robopon's RAM bank switch selects $A, or $0 when bit 7 of its argument
  is set (00:03D5); every MCU exchange ends in mode $0 (1F:61CF).
- **Register reads:** D7 is not connected, so bit 7 reads open bus. One
  7-bit mailbox backs $B and $C (command in bits 6-4, argument or response
  in 3-0). $D reads mailbox bits 6-2, bit 1 high and the ready bit 0; $E reads
  mailbox bits 6-2 and bits 1-0 = 0. Robopon tests only bit 0 of $D and $E
  and masks $C reads with $0F.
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
- **Battery image:** SRAM, then 132 bytes: the 256 nybbles packed two per
  byte (even address in the low half, mGBA's packing) and the sub-minute dot
  counter (LE u32). mGBA's 136-byte footer (same 128 bytes + a 64-bit host
  timestamp, ignored) also loads; an SRAM-only `.sav` loads its RAM alone.
- **Driver (bank 1F, reached by `rst $08; db $80+n` through the table at
  1F:4000):**

  | Routine | Exchange |
  |---|---|
  | 1F:61AF | send: select $D, poll until bit 0 = 1, wait about 49 M-cycles (1F:61BF), $B = command, $D = $FE, mode $0 |
  | 1F:61D7 | send, then poll $D again and read the response from $C |
  | 1F:619B | access address: $5 (high nybble), then $4 (low) |
  | 1F:6211 ($9E) | the frame-paced clock read: one step per call ($60, $50, $40, then $00-$05 by six $10), each step only when $D reads ready, else undone and retried on the next call (1F:6285, 1F:6243) |
  | 1F:61F1 | runs that read to its end before any other exchange |
  | 1F:64C2 ($99) | status: $62 until it answers 1, then reads $00-$06; Z when all seven are $F |
  | 1F:62C4 ($92) / 1F:62E9 ($9A) | time ($60, $00-$05, or the frame-paced read's result) / MCU day count ($60, $03-$05) |
  | 1F:631B ($9B) | set: $00-$05 by $3x (minute, day), $31 ($06 = 1), $61; first writes the game's day base to SRAM bank 0 $A000 |
  | 1F:630C ($93) | set keeping the MCU day count: $9A, base = day - count, then the set at 1F:631E |
  | 1F:6476 ($94) / 1F:6487 ($95) | read / write a run of nybbles |
  | 1F:6603, 1E:690B, 1E:694B | IR: mode $E, LED $01/$00, light = bit 0 |

  The game's date is the MCU day count plus that SRAM day base; the MCU
  minute is its time of day. Callers:
  - **Power-on** (24:7C22 from 01:4041): $99. All $F in $00-$06 means a
    cold MCU: clear the alarm list and set day 0, minute 0 with base $6D66
    (2000-11-03). Otherwise write $07 = 0 (24:7C3D) and read the day count;
    at 512 or more it shows "Please replace Game Pak battery" and, on
    "Changed.", moves the days into the base and sets the count to 0 ($92,
    $9B). Then, with no "Robopon" signature in SRAM bank 2, it clears the
    list, sets 2000-11-03 0:00 ($93) and writes the signature (24:70EA).
  - **Every frame** the game waits on (00:0465 calls 00:1AF8, while
    C3A3 is set): one step of the frame-paced read; each finished read
    stores day and minute at C92C-C931 and starts the next (about every 11
    frames). On a new minute
    it compares the clock with its next event; when one is due it writes
    the event's tone and enable nybbles to $26/$27 and sends $6E twice
    (00:1B74-00:1B84), the tone call Pan Docs describes.
  - **Set Date/Time** (24:7DA0): $93, three frames, $93 again with the same
    time, then waits for a fresh frame-paced read (24:73C3).
  - **Save** (24:745C): the event table goes to the MCU alarm list, 8
    nybbles per entry from $20 (minute, day, tone, enable; entries 2-10 at
    $30-$77 in the runs); entry 10's third nybble gets bit 3 (24:7481), so
    a cleared list is 8 at $72, the
    terminator CasualPokePlayer describes. The game never reads the list
    back, nor any address past $06.
- **Unknown, so absent or guessed (marked):**
  - command latency: commands finish at once here, so $D never reads busy.
    Robopon polls before every command and before every response, with no
    timeout, and its frame-paced read is built to wait out a busy MCU, so
    any latency works; its length is not visible;
  - the tone generator: silent, no source gives its waveforms. The game's
    request is $26 = tone, $27 = enable, then $6E twice; no event was
    scheduled in the run, so the tone values it sends were not seen;
  - alarms: not modelled (they fire off console power, or with $07 set).
    Robopon clears $07 at power-on and rings its own events while
    running, and emulated time passes only while powered, so for this game
    the absence is exact;
  - whether $61 moves the whole alarm list: in Robopon's layout $58-$5F
    is list entry 7, so the "event time" is probably one entry. Only
    $58-$5D moves here; the game never reads the list back, and its
    512-day rebase leaves the list as it is;
  - what a cold MCU holds: Robopon treats $F in all of $00-$06 as one, a
    hint the firmware fills them with $F; both power-on paths leave a fresh
    cart in the same state, so this stays zero;
  - the firmware bookkeeping in $08-$1F (alarm pointers, last tone): not
    modelled, never read by the game;
  - IR: no partner, so bit 0 of $E reads 0 and writes reach nothing.
- **Real game:** Robopon Sun (CGB, headless): the status check passes,
  Set Date/Time sets 23:59 and the minute rolls into the next day, New
  Game runs the intro to the first save, the battery image reloads with
  Continue offered and the clock running on, and an image with a 512-day
  count brings up the battery warning and its rebase.
  `tests/huc3_game.rs` (`--ignored`, ROM from `SLOPGB_HUC3_ROM`) replays
  this.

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
schematic, gbhwdb (TAMA5 + TAMA6 + TC8521AM), and the driver of the one
TAMA5 game, Game de Hakken!! Tamagotchi - Osutchi to Mesutchi (Japan, CRC32
9694D69D), disassembled. Addresses are bank:address in that ROM. The game
was written against the hardware, so the protocol it relies on is evidence;
what it never exercises stays unknown. Nothing was taken from emulator code.

- **Board:** TAMA5 bus interface, TAMA6 (a Toshiba TMP47C243M 4-bit MCU
  with mask ROM: RAM, clock logic, buzzer), TC8521AM RTC, TAMA7 ROM; a CR2016
  backs the MCU and RTC. The schematic gives the TAMA5 only A15, A14, A0,
  /CS, /RD, /WR and D0-D3, and five ROM lines RA14-RA18 (512 KiB).
- **Interface:** A000-BFFF decoded on A0 alone. A001 writes select a
  register (low nybble); A000 writes it or reads it, driving only D0-D3 (the
  high nybble is open bus). Registers: 0 ROM bank RA14-17, 1 RA18 (bit 0),
  4/5 data in low/high, 6/7 command high/low (the register 7 write runs it),
  A status (reads 1, ready: the forum's $F1 / $A1), C/D data out low/high.
  ROM-area writes do nothing; 0000-3FFF is bank 0. The game waits for status
  bits 0-1 = 01 before every exchange, bank switches included (00:1A7D:
  select $A, read, `and $03`, `cp $01`), and reads C/D only after such a
  wait. It masks every C/D read with $0F but one: 00:1A35 compares the whole
  byte with $0F after a $52, which the open-bus high nybble ($A after
  `ld a,($A000)`) never satisfies, so the register 8 writes behind it
  (00:1A4C: 4, then 0) and the second $52 do not run on hardware.
- **Driver (bank 0):**

  | Routine | Exchange |
  |---|---|
  | 00:1A7D | wait for ready |
  | 00:1A8C | ROM bank: $0 = bits 0-3, $1 = bit 4 |
  | 00:1AAF / 00:1AEA | RAM write $00-$1F (data low in $4, high in $5) / read $20-$3F (D high, C low) |
  | 00:1B23-00:1C7F | RTC page 0-3 write $80/$82/$84/$86 (register in $4, value in $5) / read $81/$83/$85/$87 (result in C) |
  | 00:1CC7 / 00:1CAF | $40 / $41 |
  | 00:1CDF | set time: $44 minutes, $45 hours (tens in $5, ones in $4), then $42 |
  | 00:1D51 | get time: $43, then $46 and $47, each read as ones in C, tens in D |
  | 00:1DE9 / 00:1DD1 | $50 / $51 |
  | 00:1E01 | $50, $53, then $60-$6F with $FF |
  | 00:1E51 / 00:1EAF | event n: write $60+2n (minutes) and $61+2n (hours) / read them back with $70+2n and $71+2n |
  | 00:1A16 | $52 and the dead $0F compare above |

  Callers: 0A:400D (and its copy 15:4620) initialises a cart: 1A16, $40,
  $50, 1E01, TEST = 0, 24-hour mode, year 75 with leap counter 3, 01/01,
  00:00 through 1CDF, seconds 00, timer left off. 04:5B46 sets the clock
  from the time screen the same way with the player's date, then $41.
  04:7419 runs on continue: $52; a count of 8 or more takes its own path,
  1-7 reads that many events (1EAF) and sorts each by bits 2-3 of its
  hour-tens nybble (table 04:7807). 0A:40A9 and 15:4CB5 send $54 with $5 =
  0/4/8/C. The game reads the seconds through $81 every frame and does its
  per-minute work when they read 00 (00:2A35), reads day and month through
  $81 (00:2BC6-00:2BF9), and reads minutes and hours only through 1D51. It
  writes the year and pages 2-3 but never reads them back.
- **Commands:** $00-$1F write data in to RAM byte n, $20-$3F read RAM byte
  n into data out (32 bytes; skaman's ranges and the game's). $80-$87:
  transparent RTC access, bit 0 read, bits 1-2 page, register number in $4,
  value in $5; a read lands in C (00:1B56). TAMA6 commands: $40/$41 timer
  enable off/on ($41 also zeroes the seconds, endrift); $44/$45 put minutes
  /hours (BCD, tens in $5) in a TAMA6 buffer and $42 writes the buffer to
  the clock; $43 loads the buffer from the clock and $46/$47 read it into
  data out (tens in D). The game always brackets the buffer this way
  (1CDF, 1D51), and endrift saw $46/$47 lag direct writes to the clock
  ("the TAMA6 seems to cache the minutes and hours"). $50/$51 alarm enable
  off/on. $60-$6F store data in to a 16-byte event table and $70-$7F read
  it back (1E51 / 1EAF; 04:7419 acts on the value read). $52 puts the number
  of events that fired in data out; no event comparator is modelled, so
  it is always 0.
- **TC8521AM:** four pages of registers 0-C. Page 0 is the clock (seconds,
  minutes, hours, day of week, day, month, year as BCD digits), page 1 the
  alarm (minutes to day, bit 0 of $A = 24-hour mode, $B the 2-bit leap-year
  counter, a leap year when 0), pages 2-3 free nybbles. Unwired bits read 0.
  The PAGE register ($D) reads the enable bits (2 alarm, 3 timer) over the
  page; TEST ($E) and RESET ($F) read 0. The TAMA6 filters writes to $D and
  $F; a TEST write is dropped too (the game writes only TEST = 0). With the
  timer enabled the clock counts whole seconds from `tick_time` dots: 59 s
  carries into the minute, then the hour (00-23, or 12, 1-11 with bit 1 of
  the hour tens as PM), the day of week (0-6) and the date (month lengths,
  February 29 days at leap counter 0), the year carry stepping the leap
  counter. The game sets 24-hour mode; 12-hour mode is untested by it.
- **Battery image:** the 32 RAM bytes, then 75 bytes: the four pages' 52
  nybbles one per byte, the PAGE enable bits, the sub-second dot counter (LE
  u32), the TAMA6's minute/hour buffer and its 16-byte event table. A
  32-byte `.sav` loads its RAM alone; an image that ends after the clock
  (the first layout) leaves the TAMA6 part as it was. No other emulator's
  TAMA5 clock footer is read (none is described in writing).
- **Unknown, so absent or guessed (marked):**
  - the power-on ROM bank (0 here) and whether bank 0 maps at 4000. The
    game's first cartridge access is `ld a,($4000)` at 00:07E3 (its far
    call saving the current bank; bank n holds n at $4000), which only
    feeds the bank restored after a call into bank-0 code (from 00:01E1);
    any power-on bank boots it;
  - reads of registers other than A, C, D, and of A001 (open bus here): the
    game makes none; D after an RTC read or $52 (the game reads only C);
  - whether the TAMA6 refreshes its minute/hour buffer by itself (endrift:
    it "will not update ... until it thinks they might have rolled over");
  - the event comparator and buzzer: when an event fires, in which order,
    what resets the count ($53, sent before the table is cleared, is the
    candidate), the call tone. $52 reports 0;
  - $70-$7F: endrift saw them "echo the address back"; the game's read-back
    of what $60-$6F stored is modelled instead;
  - $53, $54 and register 8 (the game sends them, effects unknown),
    $48-$4F, $55-$5F, $88-$FF (never sent: nothing here);
  - command latency: the game polls for ready, so a busy state exists, but
    its length is not known (always ready here);
  - invalid BCD digits (they count on in binary; endrift's unconfirmed
    probes show other carries; the time screen wrote year tens $F for 1997,
    04:5B67, but the game never reads the year) and Lesserkuma's
    year-digit and leap-flag observations.
- **Real game:** Game de Hakken!! Tamagotchi (DMG, headless): the intro and
  title run; a new game picks real time, accepts 1997-01-01 0:00 (04:5B46),
  hatches an egg and names the pet; the room clock advances with emulated
  minutes and rolls 23:59 into 0:00 of the next day; the battery image
  reloads with "continue" preselected and the clock running on from the
  saved time. `tests/tama5_game.rs` (`--ignored`, ROM from
  `SLOPGB_TAMA5_ROM`) replays this.
