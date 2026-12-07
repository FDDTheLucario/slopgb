# Save states + serial link cable

## State submenu (`SubKind::State`)

- **Quick Save / Quick Load** — snapshot/restore the whole machine in memory.
  `GameBoy: Clone` (a manual `impl` — `Box<dyn AudioCoprocessor>` isn't `Clone`, so
  the installed coprocessor deep-clones via `clone_box`; derives everywhere else in
  the core, runtime-inert / golden-safe — gbtr fingerprint byte-identical) feeds
  `Session.quick_state: Option<Box<GameBoy>>`
  (`quick_save`/`quick_load`). Survives reset (rewind past it); auto-cleared by a ROM
  change (fresh `Session`). **Click-only** — bgb's F2/F4/F3 accelerator labels are
  dropped (slopgb binds game-window F2/F3/F4 to the debugger/VRAM/iomap windows).
- **Load state...** restores an on-disk save state via the shared path modal
  (`PathPurpose::LoadState`). Select / Load-recovery stay greyed.

## On-disk save states (golden-safe)

A manual std-only binary serializer (`slopgb_core::{Writer, Reader}`, re-exported
from the shared `slopgb-snes-apu` `state` module so core and the SNES-side crates
share one format; no serde/no unsafe):

- `GameBoy::save_state(&self) → Vec<u8>` — magic+version+ROM-fingerprint header then
  every peripheral's `write_state`.
- `load_state(&mut self, &[u8]) → Result<(), StateError>` — validates the header +
  ROM key vs the loaded cart, then restores the Game Boy **atomically into a scratch
  clone**, so a bad/foreign/truncated file leaves the machine intact. An installed
  SGB coprocessor is *moved* into that scratch machine, never cloned:
  `AudioCoprocessor::clone_box` re-instantiates the plugin wasm (~4 ms with
  spc700+w65c816 loaded, vs ~0.2 ms for the whole rest of the restore), and the
  tail read overwrites the chips wholesale anyway. Cost of the move: a state whose
  coprocessor tail is truncated leaves those chips part-restored (the tail is read
  last, after the Game Boy side has already parsed cleanly).

The header carries an is-SGB-model `bool` right after the ROM-fingerprint, plus a
has-coprocessor-tail `bool` written last of all, after the CPU + bus (state v10 —
any other version is `StateError::BadVersion`, there is no migration): the same ROM
legally runs as SGB (with the SNES tail — the SPC700 and 65C816 plugins' opaque
blocks, the optional SNES-PPU block, and the mediator's own packet/pacing state —
appended only when a coprocessor is actually installed) or DMG/CGB (without). An
SGB machine with an empty coprocessor slot carries no tail either. The MSU-1 plugin
is **not** in the tail, so a load leaves a streaming track where it was. On load a
mismatch vs the target machine's model is a
clear `StateError::ModelMismatch` — never a silent tail-drop (SGB→DMG) nor an
opaque `Truncated` (DMG→SGB).

ROM bytes + the debugger fields (watch/prof/exc mask) are **not** serialized.
`App.path_purpose` routes the shared modal (Load ROM / Save state / Load state);
`Session::save_state_to`/`load_state_from` do the fs + logging. Verified by a
whole-machine round-trip oracle (save→fresh→load→run-both byte-identical across
frame/cycles/regs/memory/audio) + gbtr golden byte-identical.

## Recovery save state (crash sidecar)

Options → Misc → "Recovery save state" (see [`options.md`](options.md)) turns the
same on-disk format into a crash sidecar next to the ROM, `<rom>.recovery`:
`arm_recovery` (every load path — CLI startup + drag-drop) points at the sidecar and
restores it over the freshly-loaded machine when the file is already there (a
leftover file means the last session of this ROM crashed), `write_recovery_state`
rewrites it every `RECOVERY_INTERVAL` (10 s) from the frame loop, and
`clear_recovery_state` deletes it on a clean quit — so its mere presence is the
crash signal. With the setting off `arm_recovery` only records the path and
`write_recovery_state` does nothing; the clean-quit delete is *not* gated, so
turning the option off and quitting still clears a sidecar left by an earlier run.

## Rewind ring + reverse execution

`Session::rewind` is a bounded ring of `(cycle, save_state())` blobs
(`REWIND_INTERVAL_FRAMES` cadence, capped by `REWIND_MAX_STATES` /
`REWIND_MAX_BYTES`; cleared on reset / ROM change). It fills while playing forward
when System → "Rewind enabled" is on *or* the debugger is open. It backs both the
player rewind (held Backspace) and the debugger's reverse controls, via the
replay engine in `reverse.rs` — the cycle key lets it pick the nearest
checkpoint before a target, then `step()` forward to land the exact instruction
(`reverse_step`), the previous frame (`reverse_frame`, the frame-exact player
rewind), or the previous breakpoint (`reverse_to_breakpoint`). Full model +
ceilings: [`debugger.md`](debugger.md) § Reverse execution.

An SGB coprocessor roughly doubles a state (566 KB vs 252 KB on the pilot), so
`REWIND_MAX_BYTES` (160 MB) binds before `REWIND_MAX_STATES` and the ring holds
~280 checkpoints instead of 600 — about half the rewind depth. Capture itself is
cheap (~0.6 ms, ~3 % of a coprocessor frame at the 2-frame cadence) and only runs
with rewind enabled or the debugger open, so fast-forward never pays it.

## Link submenu (`SubKind::Link`) — serial link cable over TCP

Rows (`main-sub-link.png`) grey by state via
`link_items(active, listening, printer, bgb)`: Listen/Connect while idle (no socket,
no printer), Disconnect while a socket is active, Cancel listen while listening,
then rows bgb does not have: **BGB protocol** (it speaks one protocol), checked
when selected, and after a separator Attach printer... / Detach printer. The
protocol row and Attach printer are live only while idle, so each greys while the
other's peer holds the port. Title bar shows the link
status (`linked`/`listening :port`/`connecting :port`, tagged `(BGB)` on the BGB
protocol), or `link dropped: <why>` after a peer close, protocol fault or timeout
until the next Listen / Connect. Connect opens a `host:port` modal
(`PathPurpose::LinkConnect`, bracket-stripped IPv6).

### Protocol choice

`link::Protocol` picks the wire protocol of the next Listen / Connect; a live link
keeps the one it started with. The menu row toggles it and saves it (`[link]
protocol = slopgb|bgb` in `slopgb.conf`, `SlopgbLinkProtocol` in an exported
bgb.ini); `--link-protocol slopgb|bgb` (or `SLOPGB_LINK_PROTOCOL`) overrides it for
one run without saving. Default `slopgb`.

- **slopgb** — the byte-level lockstep below; links only with another slopgb. Its
  `VERSION` packet carries `b4 = 'S'` (1.4 with a tag), so BGB refuses it instead of
  linking with a protocol it cannot pace, and a BGB-mode slopgb names the mismatch.
- **BGB** — the BGB link protocol 1.4 (<https://bgb.bircd.org/bgblink.html>), in
  `link/bgb.rs`. Both use the same socket threads and 8-byte framing.

### Core: byte-level lockstep hook on `Serial` (golden-safe)

`GameBoy::link_connect`/`link_push_recv`/`link_take_send`/`link_slave_transfer`/
`link_stalled` — all inert when disconnected (`link_in`/`link_out` + the
`link_master_waiting` stall flag are transient, NOT serialized; every branch gated on
`link_connected` so a disconnected port is fingerprint byte-identical).

- **Why lockstep:** the old 1-byte-latency model corrupted Pokémon trades — the pump
  ran once per *frame* but a master clocks many transfers *within* a frame, each
  reading an empty `link_in` → shifting in `0xFF` → uniform garbage.
- **Master:** clocks 8 bits, ships its outgoing byte once, then **stalls** at
  completion (SC bit7 held, IF withheld, DIV clocking gated, `link_stalled()` true)
  until `link_push_recv` delivers the peer byte (SB←byte, clear bit7, raise serial
  IF). `run_frame`/`run_frame_until_breakpoint` return early on the stall so the
  frontend pumps mid-frame. A SC rewrite clears the stall; disconnecting mid-stall
  completes with the cable-open `0xFF`+IF so the CPU can't hang.
- **Slave** (external clock, SC bit7 set + bit0 clear) completes via
  `link_slave_transfer` when the frontend delivers the master's byte.

### Speed: sub-frame chunking

A trade was ~10 s (the slave pumped once per frame ⇒ ~60 B/s). The frontend runs a
connected frame in `LINK_CHUNK_CYCLES`=4096 slices (`GameBoy::run_slice`), pumping
the link between each — the slave exchanges ~17 bytes/frame while still advancing a
full slice of emulated cycles per byte.

- **Don't** yield to the pump the instant the slave arms — that starves it of
  cycles/byte → it answers `0xFE` garbage and a real Crystal trade livelocks. **Do**
  give it cycles/byte via chunking (a per-byte slave yield was tried and reverted).

### Frontend (`link.rs`)

`std::net` TCP, no Cargo dep; bgb 8-byte `Packet` framing, port 8765; a socket
**reader thread + a dedicated writer thread** that sends each queued packet
immediately via `out_rx.recv_timeout` — UI over mpsc, bounded inbound
`sync_channel`+`try_send`, unbounded outbound; bounded
`connect_timeout`/`set_write_timeout`/stop-flag so a `drop`-join can't hang on a
black-holed peer. Protocol:

- `pump` ships master bytes as SYNC1; routes an incoming SYNC1 to an armed slave
  (reply SYNC2) **or** a bounded frontend `pending_master` buffer (never the core
  `link_in` — no cross-contamination); SYNC2→`push_recv` only when a master is
  stalled (stale replies dropped).
- `drain_pending` dispatches buffered bytes once the port is ready (slave arms /
  master stalls).
- `run_one_frame` (in `app_pacing.rs`, which owns `LINK_CHUNK_CYCLES`) runs the
  frame in 4096-cycle slices pumping between each — the
  master stall breaks a slice early (`pump_blocking` waits ≤16 ms `poll_blocking`/
  `recv_timeout`), the slave runs full slices; no peer ⇒ a plain `run_frame`
  (golden-safe), debugger ⇒ a single breakpoint-aware frame; a dead peer times out →
  pacers yield the partial frame (never garbage); tears down on a peer disconnect. A
  linked frame also yields after `LINK_FRAME_WALL` (64 ms of wall time), so a slow
  peer whose every reply arrives just inside `STALL_POLL` lowers the frame rate
  instead of holding the window unresponsive.

**Printer:** `Link` can hold the virtual Game Boy Printer instead of a socket
(exclusive; Link → Attach printer...): the pump answers each master byte
through it. See [`printer.md`](printer.md).

Verified by 8- and 64-byte real-socket exchanges, a 16-byte no-socket loopback and a
full live Crystal trade (2281 byte exchanges).

### BGB link protocol (`link/bgb.rs`)

`Bgb` is a socket-free session; `Link::pump_bgb` / `wait_bgb` feed it packets and
send what it queues. The core API needed no change: `cycles()` is the clock,
`run_slice` bounds a run, and the master/slave hooks above do the transfers.

- **Handshake:** both send `version` 1.4.0 on connect; `version` is answered with
  `status` (running) and our first stamp. Another version drops the link (`peer
  speaks link protocol x.y.z, not BGB 1.4`, or `peer uses the slopgb link
  protocol`), as does any packet before it.
- **Clock:** stamps are 2 MiHz ticks, `GameBoy::cycles() / 2` (the dot clock, so
  double speed keeps the rate), low 31 bits. The session's clock is monotonic: a
  backward step or one over two frames (reset, ROM change, state load) keeps the
  time. Peer stamps map onto it through the offset fixed at the first peer stamp
  (wrap-aware 31-bit difference).
- **Window:** we run at most `LEAD` = 4096 ticks (two 8192 Hz transfers) past the
  peer's latest stamp. `Link::next_slice` bounds each frame-loop slice by it,
  waiting ≤ `STALL_POLL` for a packet at the edge and else ending the frame early
  (`Link::is_held` stops the pacer's wake, like a master stall); the debugger path
  skips the frame at the edge; `apply_pending_input`'s sub-frame offset (steps run
  unpumped) is capped by `Link::window_cap`.
- **Stamps:** a `sync3` at every pump our clock moved (≈ every 2048 ticks), plus an
  answer to each peer stamp behind ours, even while our clock stands still.
- **Master:** the core releases the byte at completion, so `sync1` (SB, SC with the
  CGB fast-clock and double-speed bits, stamp) carries the completion time; `sync2`
  completes with the peer's byte, `sync3` b2=1 with the open-cable `$FF`. A `sync2`
  with no `sync1` out is dropped.
- **Slave:** a peer `sync1` lands when our clock reaches its stamp; the slice stops
  there, past the window if need be, since the peer master holds for our answer. An
  armed slave answers `sync2` (SB, `$80`, b4=1), an unarmed port `sync3` b2=1. A
  byte that arrives overdue (we ran ahead) lands only once our CPU has run, since
  the previous one landed, the gap between their stamps — two late bytes landing
  back to back left the slave program no time to re-arm (the loopback test caught
  the master reading `$FF`).
- **Ignored:** joypad (101; remote control is optional), wantdisconnect (109; we
  never reconnect on our own) and unknown commands. A peer `status` with paused or
  not running set exempts its silence from the timeout.
- **Ending:** a user disconnect sends `wantdisconnect` only if the peer's status set
  `supportreconnect` (the spec forbids it otherwise); our status never sets it. A
  peer close, protocol fault, or 10 s of silence while we wait on a running peer
  (30 s before its `version`: the OS accepts the connection before a busy
  emulator answers it) drops the link with the reason on stderr and in the title.

**Read off real BGB 1.6.4** (packet captures through a logging TCP relay, BGB under
wine; the spec is silent on these):

- BGB paces by packets, not stamps: it sends `sync3` every 2048 ticks and takes no
  further step until a peer `sync3` arrives. A stamp 100000 ticks ahead bought one
  step, then BGB stalled until more packets came, each worth one step. Hence the
  answer to every peer stamp behind ours: without it the frontend's unpumped input
  offset left slopgb ahead and silent while BGB waited (Tetris dropped after 10 s).
- BGB stamps its own `sync1` at the transfer start, keeps running about 2048 ticks
  while waiting for the answer, and lands a peer `sync1` at its stamp. Our stamps
  are completion times, so BGB's slave completes with our master; our slave lands
  BGB's byte at BGB's start stamp, a transfer early, as BGB's own slave does.
- BGB answers `sync1` with `sync2` b4=1 (the spec says 0), and sends one unprompted
  `sync2` b4=0 at link-up when its passive transfer is armed. We send b4=1 and drop
  the unprompted one (no `sync1` of ours is out).
- BGB applies a peer's joypad packets (its `RemoteJoy` setting). Button numbers
  follow its key settings' order (right, left, up, down, A, B, select, start);
  right (0) and start (7) were confirmed by driving BGB's Tetris menus over the
  link from a test relay.
- Under wine a linked BGB runs at 3–8 % speed against slopgb (1.4 % against another
  BGB under the same wine), and far slower on a loaded host: its per-step wait is
  slow there, not slopgb's pacing (64 test-ROM transfers take about a second on a
  quiet host, over a minute at load average 140).

**Interop:**

| Peer | Result |
|---|---|
| BGB 1.6.4 (wine) | Test ROM (master probes until it reads a byte other than `$FF`, then 64 bytes each way, both sides check): passes on both screens in all four combinations — slopgb listening or connecting, as master or slave. Tetris (World) (Rev 1) 2-player, both ways: slopgb connecting and pressing START as master (608 transfers answered, 0 `sync3` nacks), and slopgb listening with BGB as master (861 transfers answered, 0 nacks). Each reached the title handshake, music select, MARIO vs LUIGI height select and the game screen on both; with BGB as master the first piece falls with the same next piece on both. |
| slopgb (BGB mode) | `two_machines_exchange_a_block_through_the_bgb_protocol` (32 bytes each way through the real frame loop over localhost). |
| Others | Not tested. Source implementing the protocol: the Rust emulators vibeEmu, missingno and lameboy and the C3 emulator wer, plus printer and Pokémon trade servers (mwpenny/gbplay, PokemonGB_Online_Trades_and_Battles, pyBGBLink). Emulicious is closed source and its docs do not say; unverified. |

**Ceilings:** our `status` always says running (a paused slopgb just stops stamping,
which BGB waits out); joypad remote control is not sent or applied.

## Format versions

`STATE_VERSION` (`crates/slopgb-core/src/lib.rs`) is bumped on any layout
change; older states are rejected, there is no migration.

- v3 dropped the APU output queues (`samples`/`raw_samples`) from the payload.
- v6 dropped two retired clock-mode flag bytes from the interconnect + PPU payloads.
- v7 records an is-SGB-model flag byte right after the header, so a cross-model load is rejected with `StateError::ModelMismatch` instead of silently dropping SGB-only payload.
- v8 appends the SGB raw-packet tee queue to the joypad payload (the ICD2 mailbox feed; the SNES-fed pad latches stay transient — a live coprocessor re-feeds them on the next step).
- v10 moves the SNES-coprocessor tail behind its own presence flag at the very end, since the tail exists only when a coprocessor is installed, not per model.
- v11 adds the PPU's pure-LYC STAT halt mask.
- v12 adds the renderer's object-fetch abort countdown.
- v13 adds the OAM scan's one-dot-lagged LCDC.2 snapshot.
- v18 adds the APU's granule-grid lag and its pending DIV-APU edge.
- v19 drops the PPU's dispatch-late STAT mask.
- v20 adds the CGB `tile_sel` glitch countdown.
- v21 reads each object plane on its own dot.
- v22 re-shapes the noise channel (SameBoy 1.0.2 counter, `delta`) and adds the square channels' pending trigger delay.
- v23 adds the CGB fetch step's address latches (map select, SCX, SCY).
- v24 adds the double-speed `tile_sel` glitch's last-data-byte latch.
- v25 adds the pending window end (an LCDC.5 clear after a window fetch's first dot).
- v26 changes no layout: the derived line clock became the default, and the clock is not serialized. A v25 state was recorded on the legacy clock, whose line-start events (VBlank IF, the LYC and OAM rises, the LY change) sit 2-4 dots from the derived ones, so one resumed inside that gap would lose or repeat the event; it is rejected instead.
- v27 adds the CPU's HALT prefetch latch (the byte read in the M-cycle after a HALT opcode, kept while the halt holds).
- v28 adds the countdown to the DIV reset of a speed switch taken with an interrupt pending (it lands one or two M-cycles after the STOP).
- v30 adds the cartridge data bus's last driven byte and the cycle it was driven (an undriven cart read sees it while the bus holds it — `docs/hardware-state/power-on-ram.md` §Open bus).
- v29 changes no layout: with the LCD off the PPU's LYC interrupt latch and its STAT line level now hold the stopped comparator's result (they were cleared every dot before, the result living in the legacy level fields). A v28 state saved with the LCD off would read a clear LYC flag and could raise a false STAT edge at the next enable; it is rejected instead.
- v31 also changes, with no layout change: on a CGB the stored object plane dots are the dots the plane addresses form on, one before the reads they used to name, and the tile-data latch holds the last byte read in the $8000 addressing mode (it held the last high-plane byte). A v29 state saved inside an object fetch, or between an LCDC.4 clear and the set that reads the latch, would draw that object or tile from the wrong byte; it is rejected instead.
- v31 adds the pulse channels' trigger restart hold (the 2 MHz cycles after a trigger during which an envelope clock is lost) and the APU's record of pulse steps in the latest two 2 MHz cycles (what CPU CGB C's PCM12 hides); the APU's grid offset is counted in dots, and its 1 MHz phase keeps running while the APU is off on CPU CGB C.
- v32 adds the Game Boy Camera mapper payload: RAMG, ROMB, RAMB, the A000-A035 register file, the PHI cycles left in a running or stopped capture, and the photo that capture will write (taken at the trigger). The sensor image is external input and is not saved.
- v33 adds the MBC7 mapper state (enables, ROM bank, tilt input and latches, the EEPROM array, pins, instruction phase, EWEN latch and busy timer) and the HuC3 state (mode, banks, mailbox, the 256 MCU nybbles, access address, sub-minute counter) and the HuC1 state (IR mode, banks).
