# Game Boy Printer

A virtual Game Boy Printer on the serial port. Games that print (Game Boy
Camera, Pokémon Gold/Silver/Crystal/Yellow, Link's Awakening DX, Pokémon
TCG, ...) print to it, and every printout is saved as a PNG.

## Using it

- **Menu:** game-window right-click → Link → **Attach printer...** opens a
  folder browser; the chosen folder receives the printouts (the browser
  opens at the last ROM's folder). **Detach printer** unplugs it. The printer
  and a TCP link share the one port: Listen/Connect grey out (and
  `Link::listen_on`/`connect` refuse) while the printer is attached, and
  Attach printer greys out while a socket is up, as does the BGB-protocol
  row while the printer is attached. The printer rows sit after a separator
  below bgb's four Link rows and slopgb's BGB-protocol row (bgb has no
  printer).
- **CLI:** `--printer` attaches it at startup using the saved folder (else
  the default); `--printer=DIR` prints into `DIR` for that run.
- **Persistence:** attaching or detaching from the menu writes `[printer]`
  `attached` and `dir` to `slopgb.conf`; a printer left attached at quit is
  attached again at the next launch. The CLI flag does not persist.
- **Default folder:** `<config dir>/prints` (`~/.config/slopgb/prints` on
  Linux; `prints/` in the working directory if no config dir is found).
- **Files:** `print-<unix-millis>.png` (a `-N` suffix if two land in the same
  millisecond), 160 px wide. Each save prints `slopgb: printed <path>` and the
  title bar shows `printer: saved <name>` (or `printer: save failed`).

## Where it lives

`crates/slopgb/src/printer.rs` (protocol, image assembly, PNG output; tests
in `printer_tests.rs`). `link::Link` holds it as an `Option<Printer>` next to
the socket: `pump`/`pump_blocking` answer every master byte through it,
`is_connected` reports it as a peer so `app_pacing` runs the chunked linked
frame, and `status_label` puts it in the title. Frontend only: it uses the
core link API (`link_connect`, `link_take_send`, `link_push_recv`) unchanged.

**Same-transfer reply:** a connected master stalls at the end of each
transfer until its peer byte arrives (see
[`save-states-and-link.md`](save-states-and-link.md)); the pump takes the
byte the Game Boy shifted out, runs the printer, and pushes the reply, which
lands in SB on that same transfer. The printer is a slave only: an
external-clock transfer on the Game Boy never completes, as on hardware.

**Golden-safe:** nothing runs until the user attaches the printer; with it
detached `Link` behaves exactly as before (no socket, no printer ⇒ plain
`run_frame`).

A reset or ROM load builds a fresh machine with the port unplugged, so the
pump re-asserts `link_connect(true)` while the printer is attached; the
machine's cycle counter restarting (or a rewind) drops any packet and print
in flight.

## Protocol facts and sources

| Fact | Source |
|---|---|
| Packet `$88 $33`, command, compression flag, LE length, data, LE checksum, two `$00`; replies `$00` then `$81` (alive) and status | Pan Docs "Game Boy Printer" |
| Checksum = 16-bit sum of command through data | Pan Docs; gb-printer.txt |
| Commands INIT `$01`, PRINT `$02`, DATA `$04`, STATUS `$0F` | Pan Docs |
| BREAK `$08` "forcibly stops printing" | Game Boy Programming Manual, as quoted in mofosyne's `gameboy_printer_protocol.h` |
| Status bits 7..0: low battery, other error, paper jam, packet error, unprocessed data, image data full, busy, checksum error | Pan Docs |
| RLE: bit 7 set ⇒ next byte × (`n & $7F`) + 2; clear ⇒ `n` + 1 literal bytes; worked example | gb-printer.txt (mikrocontroller.net), shonumi's printer article |
| DATA = 2bpp tiles, 20 per row, `$280` bytes = 160×16 dots; empty DATA must precede PRINT or the print is ignored | Pan Docs |
| 8 KiB image RAM (160×200 dots between prints) | Pan Docs |
| PRINT bytes: sheets (0 = feed only), margins (high nibble before, low after), palette, exposure | Pan Docs |
| Palette maps like BGP (`$FF47`): bits 1-0 for value 0; `$00` is the default `$E4` | gb-printer.txt ("corresponds to 0xFF47"); Programming Manual "default is 00" (mofosyne); Raphaël Boichot's decoder treats `$00` as `$E4` |
| Exposure `$00` = −25 %, `$7F` = +25 % darkness, default `$40`; `$80`+ = default | Pan Docs; Programming Manual via mofosyne |
| One feed = 2.64 mm | Programming Manual via mofosyne |
| Packet timeout 100 ms | Pan Docs |
| Zero after-margin = continuous printing (multi-part images) | Pan Docs tips; gb-printer.txt; shonumi (Pokédex entries are two prints) |

**Status timing** follows the sniffed real-printer captures in
[mofosyne/GameboyPrinterSniffer](https://github.com/mofosyne/GameboyPrinterSniffer)
(`RealCapture/Pokémon Crystal.txt`, `Game Boy Camera.txt`: a real Game Boy
talking to a real printer):

- INIT clears the printer before its status byte goes out: it answers `$00`
  even right after a `$04`.
- DATA and PRINT report the state from before them; their effect lands
  after the status byte.
- A DATA band leaves the unprocessed bit (`$08`) set; a STATUS packet
  answers with it already clear. So a packet sent straight after a DATA sees
  `$08` (the Camera's back-to-back bands), a STATUS poll never does
  (Crystal's 8 polls between bands all read `$00`).
- After the empty DATA the image-full bit (`$04`) shows, but not while a band
  is still unprocessed (the Camera's PRINT reads `$08`, not `$0C`).
- While printing STATUS reads `$06` (busy + full), then `$04` until INIT.

The Pan Docs example sequence shows `$08` on the STATUS right after a DATA;
the real captures show `$00`, and slopgb follows the captures.

## What is approximate

- **Busy time:** PRINT keeps the busy bit up for 217/320 STATUS polls per
  printed dot line and 3584/320 polls per margin feed, at Pokémon Crystal's
  poll period of 6 frames (measured by running Crystal against this printer:
  8 polls between bands, as in the capture, every 6.00 frames). That is
  ~68 ms a line and ~1.1 s a feed, so a 128-line Pokédex page with one feed
  is ~9.8 s and a Camera photo (144 lines, margins `$13`) ~14.3 s. The two
  constants solve the two sniffed Crystal prints exactly (128 lines + 1 feed
  ⇒ 98 polls busy, 64 lines + 3 feeds ⇒ 77); the Camera capture (140 polls)
  agrees within 2 % if the Camera polls at the same rate, and a feed comes
  out as the time of ~16.5 printed lines, the same ratio as its 2.64 mm to a
  0.16 mm dot line. A model of the capture data, not of the mechanism.
- **Margins:** each margin unit adds 16 blank (white) dot lines to the
  printout: 2.64 mm per feed over ~0.16 mm per dot line (a 144-line print is
  about 23 mm tall, per Wikipedia's printed-size figure).
- **Exposure:** modeled as ink coverage scaled linearly from 0.75× (`$00`) to
  1.25× (`$7F`) on the shades white / light / dark / black = 0 / ⅓ / ⅔ / 1;
  at the default `$40` the shades are `#FFFFFF #AAAAAA #555555 #000000`.
  Paper stays white.
- **Sheets:** any non-zero count prints the buffer once (every sniffed game
  sends 1); 0 only feeds the margins.
- **Timeout:** a gap over 100 ms only restarts packet framing; the image
  buffer and flags are kept (Pan Docs says the real printer also clears its
  buffer, but some games are reported to pause far longer between packets).
- **Not modeled:** low battery, paper jam, other error and packet error
  (always clear); the Mario Artist 320-byte / 5-byte PRINT variants are
  accepted (320 bytes is one tile row; extra PRINT bytes are ignored).

## Continuous feed

The open printout (the "strip") collects every line since the last
after-margin. A PRINT whose low margin nibble is 0 leaves the paper in the
printer, and the next PRINT continues the same strip, so a Pokédex entry
(margins `$10` then `$03`) is one PNG. The strip's file is rewritten on every
PRINT, so nothing is lost if the game never sends an after-margin; a non-zero
after-margin closes it, and the next print starts a new file. A strip with
only fed (blank) lines is never written.
