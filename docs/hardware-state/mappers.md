# Special-hardware mappers

MBC7, HuC1 and HuC3. MBC1-6 live in [io-misc.md](io-misc.md) and the
cartridge module docs. No golden or suite ROM uses these mappers; each is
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
