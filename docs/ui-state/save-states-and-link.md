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

Rows (`main-sub-link.png`) grey by state via `link_items(active, listening)`:
Listen/Connect while idle, Disconnect while a socket is active, Cancel listen while
listening. Title bar shows the link status (`linked`/`listening :port`/`connecting
:port`). Connect opens a `host:port` modal (`PathPurpose::LinkConnect`,
bracket-stripped IPv6).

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
  pacers yield the partial frame (never garbage); tears down on a peer disconnect.

**Printer:** `Link` can hold the virtual Game Boy Printer instead of a socket
(exclusive; Link → Attach printer...): the pump answers each master byte
through it. See [`printer.md`](printer.md).

**Scope:** slopgb↔slopgb linking with the bgb packet *format* + byte-level lockstep
(verified by 8- and 64-byte real-socket exchanges + a 16-byte no-socket loopback + a
full live Crystal trade — 2281 byte exchanges). Next step: timestamp-precise bgb-wire
lockstep (SYNC3 keep-alive + cycle-accurate completion) for real-bgb interop.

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
