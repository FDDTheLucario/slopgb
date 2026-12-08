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
has-coprocessor-tail `bool` written last of all, after the CPU + bus (since v10;
every older version still loads, see [Format versions](#format-versions)): the same ROM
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
`Session::save_state_to`/`load_state_from` do the fs + logging (an older state
prints `slopgb: migrated a vN save state from <path>`). Verified by a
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
`link_items(active, listening, printer)`: Listen/Connect while idle (no socket,
no printer), Disconnect while a socket is active, Cancel listen while listening,
then, after a separator, rows bgb does not have: Attach printer... / Detach
printer. Attach printer is live only while idle, so it greys while a socket holds
the port. Title bar shows the link status (`linked`/`listening :port`/`connecting
:port`), or `link dropped: <why>` after a peer close, protocol fault or timeout
until the next Listen / Connect. Connect opens a `host:port` modal
(`PathPurpose::LinkConnect`, bracket-stripped IPv6).

### Protocol

Listen and Connect speak the BGB link protocol 1.4
(<https://bgb.bircd.org/bgblink.html>, `link/bgb.rs`), the only wire protocol: a
slopgb links with BGB, with the emulators that implement its protocol, and with
another slopgb. There is no protocol setting. A config from before the BGB-only
link may still hold `[link] protocol` (`slopgb.conf`) or `SlopgbLinkProtocol` (an
exported bgb.ini); both load as unknown keys and are ignored
(`a_retired_link_protocol_key_is_ignored`). `--link-protocol` is gone, so passing
it is an `unknown option` error. A slopgb from before the change, set to its own
protocol, sends version 1.4 with `b4 = 'S'`, which drops the link with `peer speaks
link protocol 1.4.83, not BGB 1.4`.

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
black-holed peer. Lifecycle:

- The first `pump` after the socket connects attaches the core peer and starts the
  BGB session (`Link::bgb`, which also marks the link attached); later pumps
  re-attach a fresh machine after a reset or ROM change and hand the packets to
  `pump_bgb` (below). A dead socket (peer close, or a worker that exited before
  connecting) drops the link with its reason.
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

### BGB link protocol (`link/bgb.rs`)

`Bgb` is a socket-free session; `Link::pump_bgb` / `wait_bgb` feed it packets and
send what it queues. The core API needed no change: `cycles()` is the clock,
`run_slice` bounds a run, and the master/slave hooks above do the transfers.

- **Handshake:** both send `version` 1.4.0 on connect; `version` is answered with
  `status` (running) and our first stamp. Another version drops the link (`peer
  speaks link protocol x.y.z, not BGB 1.4`), as does any packet before it.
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
| slopgb | `two_machines_exchange_a_block_through_the_bgb_protocol` (64 bytes each way through the real frame loop over localhost). |
| Others | Not tested. Source implementing the protocol: the Rust emulators vibeEmu, missingno and lameboy and the C3 emulator wer, plus printer and Pokémon trade servers (mwpenny/gbplay, PokemonGB_Online_Trades_and_Battles, pyBGBLink). Emulicious is closed source and its docs do not say; unverified. |

**Ceilings:** our `status` always says running (a paused slopgb just stops stamping,
which BGB waits out); joypad remote control is not sent or applied.

## Format versions

`STATE_VERSION` (`crates/slopgb-core/src/lib.rs`) is bumped on any layout or
meaning change, and **every version since v1 loads** (`lib/savestate.rs`).

- **Rule for a new field:** append it in `write_state`, read it behind
  `if r.version() >= N` (the new `STATE_VERSION`), add its line to the table
  below and a fixture for the version it retires (`regen.sh`, below). A
  dropped field is read and discarded for the versions that have it
  (`r.skip`); a field whose meaning changes is converted when the old value
  says exactly what the new one is, otherwise dropped. Never reject an older
  version.
- **How a field an older stream lacks gets its value:** before reading an older
  stream, `load_state` installs the serialized state of a machine freshly built
  on the same cartridge and model (post-boot) — so every absent field holds a
  fresh machine's value, never the live machine's — then reads the stream over
  it, each component reading only the fields `r.version()` has. Settings,
  debugger state and the coprocessor (none of them serialized) stay as they were.
- **Checks:** the magic; the version (`1..=STATE_VERSION`, else `BadVersion`);
  the ROM key (v1's has no mapper-shape bytes, `Cartridge::rom_id_v1`); the
  model (the header flag from v7; the PPU's SGB-view flag for v4-v6); and an
  older stream must end exactly where its layout does (else `Truncated`), which
  is what tells v2's two layouts apart.
- The frontend prints `slopgb: migrated a vN save state from <path>`
  (`GameBoy::state_migrated_from`); quick-save, rewind and the recovery sidecar
  always hold the current version and take the same path as before.

Each version's layout is the one the last commit writing it had; the commit is
the one `regen.sh` builds. Components: CPU, cart, PPU (`ppu/state.rs`), render
(`ppu/render/state.rs`), APU (`apu/state.rs` + channels), joypad, interconnect
(IC).

| v | Last commit | Change |
|---|---|---|
| 1 | `fc83c952` | First format (BGB-UI line). ROM key: title, header + global checksum, ROM length (23 bytes). APU ends with its two output queues. |
| 2 | `855b650b` | BGB-UI line: v1's layout, the ROM key gains cartridge type + ROM/RAM size (26 bytes). |
| 2 | `f2ec2947` | Merged core (same number, own layout). IC: the cycle clock, two clock-mode flags, the HALT/ack block (`m0_halt_hold` … `halt_ly_phase`), the deferred squash flag. PPU: `lcd_regs_written`, the STAT engine's fields, `dhalf` / `lcd_phase_hd` / the LCD alignment shadow / `lcd_shift_dots`, `stat_rise_oam` / `stat_rise_m0` / `read_carried`, `flip_dot` / `vis_early` / `vis_hold_until`, the STAT line's fields, the two clock-mode flags, the access flips as dot offsets (flags in v1), `pal_open_dot`, the window-Y shadows, the STOP anchors + `lcd_enable_in_ds`, `vram_wr_line/dot`, `render_lcdc`, `render_lcdc_pending`. Render: the fine-scroll lock dot, the window machine's write-dot latches. |
| 3 | `ef5ece70` | Drops the APU output queues. |
| 4 | `64defa29` | PPU: the SGB view behind a presence flag. SGB models end with the SNES APU's block (the core's SPC700 + S-DSP; from v7 a plugin pair could stand in). |
| 5 | `51f635fc` | Drops one clock-mode flag (IC + PPU; the PPU's slot holds the eager-value flag). PPU: `halt_refetch`, `l153_lyc_write_dot`, and a STAT engine slot. |
| 6 | `261203b7` | Drops the other clock-mode flag (IC + PPU) and the eager-value flag. |
| 7 | `d2f453b1` | Header: SNES-APU-present flag after the ROM key (set on SGB models). |
| 8 | `708a2002` | Joypad: the SGB raw packet tee queue. |
| 9 | `95729dc0` | SGB view: the `*_TRN` capture countdown. Cart: the MBC6 mapper (MBC6 carts only). |
| 10 | `cf525aab` | Header flag becomes is-SGB-model; the core's SNES tail goes; the coprocessor tail sits behind a presence flag at the end. |
| 11 | `049634e8^` | PPU: `lyc_rise` (the pure-LYC STAT halt mask). |
| 12 | `529015e5^` | Render: the object-fetch abort window. PPU: `obj_en_lag`. |
| 13 | `f6159046^` | PPU: `scan_obj_size` (the OAM scan's lagged LCDC.2). |
| 14 | `642b8611^` | PPU: the window-Y latch state replaces the sampled latches and the WY shadows. Render: window state. |
| 15 | `d4b10eab^` | Render: window state. |
| 16 | `1ae91f1b^` | PPU: window state. |
| 17 | `8f729584^` | PPU: `irq_done`. |
| 18 | `b0a85ad3^` | APU: channel and sequencer state; layout re-derived in `rederivation/apu.md`. |
| 19 | `c8403fb8^` | Drops the PPU's late STAT flag and the IC's late STAT IF copy. |
| 20 | `e3f31223^` | PPU: the CGB `tile_sel_glitch` countdown. |
| 21 | `eda73bb4^` | Render: each object's plane dots and low byte. |
| 22 | `3906dc69^` | APU: channel state; layout re-derived in `rederivation/apu.md`. |
| 23 | `e50f5360^` | Render: the CGB fetch address latches. |
| 24 | `36c0e5e6^` | Render: `sel_glitch_data` (the double-speed `tile_sel` glitch's data byte). |
| 25 | `b48c24f2^` | Render: window state. Late in v25 the IC's `m0_halt_hold` / `halt_ly_phase` bytes were re-meant in place as the HALT-entry latch and the halt-exit gate. |
| 26 | `8e2a4698^` | No layout change: the derived line clock became the default (the clock is not serialized). |
| 27 | `6c266f90^` | CPU: the HALT prefetch latch `halt_ir`. |
| 28 | `26e38286^` | IC: the countdown of a pending-IRQ speed switch's DIV reset. |
| 29 | `02e99331^` | No layout change: with the LCD off the LYC latch and STAT line hold the stopped comparator (they were held low, the result in `cmp`). |
| 30 | `fd9483d4^` | IC: the cart data bus's last byte + its cycle (`ext_bus`, `ext_bus_at`). Late in v30, on a CGB, the object plane dots became the address dots and the tile-data latch the last $8000-mode byte. |
| 31 | `2c4a54af^` | APU: pulse envelope hold, pulse-rise history, clock-grid offset counted in dots. |
| 32 | `48898c65^` | Cart: the Game Boy Camera mapper (Camera carts only). |
| 33 | `163f0fea` | Cart: the MBC7 (enables, ROM bank, tilt input and latches, the EEPROM array, pins, instruction phase, EWEN latch, busy timer), HuC3 (mode, banks, mailbox, the 256 MCU nybbles, access address, sub-minute counter) and HuC1 (IR mode, banks) mappers. Those carts were rejected before, so no older state holds them. |
| 34 | `6c9febf1` | Cart: the MMM01 (its four registers) and TAMA5 (register select, ROM bank, data in, command high nybble, data out, the clock block of the battery image) mappers. Those carts were rejected before, so no older state holds them. |
| 35 | `ae416de7` | Cart: TAMA5 appends the TAMA6 minute/hour buffer and event table (18 bytes) to its clock block; an older stream leaves them fresh. |
| 36 | 1cd500b3 | Stops writing retired fields (older streams carry them and the reader skips them). Interconnect: dot_phase, ack_squash_deadline_t, wake_skew, machine_now, a VRAM-DMA request copy, stat_vis_from_t, deferred_squash, pal_access_edge, and two retired stamps, and the deferred-commit cycle clock (u64 + u32). PPU: vis_early, vis_hold_until, pal_access_flip, m0_rise_dot, staged_ds, one window latch, and the retired constant slots (lcd_phase_hd, lcd_shift_dots, cmp, stat_line, stat_rise_*, read_carried, halt_refetch, lyc_*, stat_ev*, stop_*, vram_wr_*, obj_en_lag, two window dot latches, and others). |
| 37 | `cd4beeb4` | IC: the OAM DMA portion takes the bus-ownership controller's own fields (FF46, `cpu_halted`, the restart latch, the next index, the byte in flight, the byte on the source bus, the extra OAM RAM). The PPU's OAM DMA byte (the scan cut-off) keeps its slot and meaning. |
| 38 | `92718864` | Render: the pixel pipeline's fields (the fine scroll, the fetch steps' register samples, the object fetch queue) follow the block as one portion; up to v37 they sat after `pos_dot`, after `t_hi`, after `fetched` and before `wx_match_dot`. |
| 39 | `340ab322` | IC: the VRAM DMA portion is the rederived engine's (source and destination counters, FF55, the HBlank arming, the latched request, the request latch, the unheld-HALT countdown; since the VRAM DMA de-bias that last byte is written 0 and skipped on load). The PPU's VRAM DMA byte and the HALT group's VRAM DMA byte are no longer written. |
| 40 | `3da35975` | IC: the acknowledge / HALT / STOP block becomes the rederived state (a write commit's run-ahead clock steps and their IF rises, the first-gated-M-cycle flag, the deferred divider clear; 4 bytes for the 6 of v39, 7 of v36-v38, 39-42 of v19-v27, 40-43 of v2-v18 and v28-v35, 8-11 of v1, the older lengths by their three optional fields; the HBlank-DMA gate is the VRAM DMA portion's from v39). PPU: the LCD half-dot count takes the span after `dhalf` (1 byte, the same field since v2); the two retired bytes after `pending_if` and `lyc_interrupt_line` (every version below 40, v1 included) are gone. |
| 41 | `e7716774` | PPU: the window machine's state is one block after `pal_open_dot` (`ppu/render/window/state.rs`); the render block no longer holds window fields, `scx_write_dot` (the pipeline's) alone following `sp_fifo`. |
| 42 | `49cb27ab` | PPU: the STAT interrupt engine (`ppu/stat_engine.rs`): after `stat_en`, the enables the line sees and a CGB FF41 write on its way (one byte); after `m0_src`, the line's level, the LYC register and the mode-0 source. The two mode-source bytes v36-v41 carried there are no longer written. |
| 43 | `90153e81` | APU: the channel block re-laid for the derived channel units (`apu/state.rs`): the units' own counters (pulse start delay and period countdown, tick history, envelope hold, the noise divider's realignment and rise age), the clock (real-time dot count, power-on instant, the 2 MHz and 1 MHz grid anchors, the dots a switch's pause adds), the sequencer's input, divider, events and power-on window, and the sweep's timer, shift register, latches and calculation instant; the wave channel's block, NR50, NR51 and the mute mask move behind them. |
| 44 | current | APU: each pulse channel's block drops the "last tick raised the output" byte after `since_tick` and appends `since_rise` after `loaded`: the 2 MHz cycles since a tick last raised the output latch, which a trigger does not reset (CPU CGB C's PCM12 rise lag through a retrigger, `rederivation/apu.md` §Implementation round 5). v43 converts exactly but for a trigger inside the lag, which it cannot hold: the byte set gives `since_tick`, clear none. |

**Migrations that are not a plain default** (everything else absent takes the
fresh machine's value):

| Field | Versions | Choice |
|---|---|---|
| `render_lcdc`, the STAT engine's enable view | 1 | Converted: v1 had one LCDC / STAT copy, so the new copies start equal to `lcdc` / `stat_en`. |
| the access flips | 1 | Dropped: v1's flags say nothing about the dot offsets that replaced them. |
| the v2 tie | 2 | The merged layout is tried first; a stream that does not end where it should is read again as the BGB-UI line's (v1's layout, v2's key). |
| the SNES tail | 4-9 (SGB) | Dropped: today's coprocessor cannot read that block. An installed coprocessor keeps running from where it is. |
| WY latches | 1-13 | Dropped: the sampled latches do not convert to the new latch; it is set again at the next frame. |
| noise counter flags | 1-21 | Dropped: none of the four maps onto 1.0.2's `delta`. |
| the HALT-entry latch, the halt-exit gate | 2-25 | Dropped: up to v25 the bytes may hold the HALT state they replaced. |
| line clock | 1-25 | Loads on the derived clock as saved: a state taken within the 2-4 dots where the earlier clock's line-start events (VBlank IF, the LYC and OAM rises, the LY change) differ loses or repeats that one event. |
| the LYC latch, STAT line | 1-28 | Converted (LCD off, derived clock): both take the comparator result `cmp` held. |
| the object plane dots | 21-30 | Converted (CGB, derived clock): one dot earlier, the address dot. |
| `sel_glitch_data` | 24-30 | Dropped (derived clock): a high-plane byte cannot be told from a $8000-mode one. |
| the earlier line clock's fields (`lcd_shift_dots`, `lcd_phase_hd`, `cmp`, `cmp_irq`, `stat_line`, the delayed enable copies, `lyc_event`, `lyc_if_delay`, `l153_lyc_write_dot`, `halt_refetch`, `lyc_rise`, `m0_access_flip` / `m0_access_edge`, `vram_wr_*`, `obj_en_lag`, `lyc_ev_m`, the staged FF41 write's final value / level / mode) | 1-31 | Dropped: retired 2026-12-07 with that clock. They keep their slot (written as constants, read and ignored), so the layout is unchanged; v28's `cmp` still feeds the LCD-off conversion above. |
| the FF41 read-law table's fields (`stat_rise_oam`, `stat_rise_m0`, `read_carried`, `m0_stat_flip`, the FF41 mode-bit stamp, `stop_anchor_set`, `stop_anchor_midframe`, `stop_leave_lcd_on`, `stop_leave_k`, `lcd_enable_in_ds`, two window dot latches) | 2-31 (the stamp 1-31) | Dropped: retired 2026-12-07 with the read laws. They keep their slot (written as constants, read and ignored), so the layout is unchanged. |
| the window machine's start mode-3 dot (`u16`) and its clear-past-the-first-load flag (`bool`) | 41-44 | Dropped: retired 2026-12-08 with the CGB call-off on the restart's third dot and the window flip lead (docs/rederivation/ppu-window.md, De-bias D6, D2). They keep their slot (written as constants, read and ignored), so the layout is unchanged. |
| the OAM DMA portion (FF46, running count, start latch, the stored-and-read flag, byte in flight, `cpu_halted`, the M-cycle's source access, extra OAM RAM) | 1-36 | Converted exactly (`read_oam_dma_state_v36`): the next index is the count's, or 0 once the start latch reaches 0; the restart is a latch still at 1; the byte on the bus is the access's, or for a frozen transfer the source byte at its next index. The flag and the access's kind, page and index are dropped (they follow from the rest). |
| the pipeline's fields | 1-37 | Converted: the fine scroll's value, lock flag and lock dot, a CGB fetch step's latched LCDC, SCX and SCY, and each object whose high plane is still to be read (its plane dot becomes its place in the fetch queue). What they did not hold (the comparator's count, the X counter's base, the register history of the last three fetch steps) is set as the line would have it with no stall and no SCX write since mode 3 began. The v1-v37 one-byte window slot and the object fetch's abort window are dropped. |
| the VRAM DMA portion (counters, FF55, the arming with the LCD on or off, the latched request, four HALT bytes), the PPU's VRAM DMA byte, the HALT group's VRAM DMA byte | 1-38 | Converted (`read_vram_dma_state_v38`): the counters, FF55, the arming (either kind is armed) and the latched request (a block, or a general-purpose transfer). The first HALT byte is the halt's view of the request latch (0 none or a halt begun outside the HBlank level, 1 a halt begun inside it, 2 a request HALT's prefetch latched: the latch at 1, and a block request); outside a halt the latch is rebuilt as the arming AND the PPU's level. The HALT group's byte (v26 on) is the unheld-HALT countdown, dropped since the engine has no such gate (`read_vram_dma_halt_byte_v38`; docs/rederivation/vram-dma.md §De-bias 6). The other three HALT bytes and the PPU's byte are dropped (the level, and two bytes no state of the oracle runs set). Both meanings were read from the oracle's states inside the halts of the `gambatte/dma` rows. |
| the acknowledge / HALT / STOP block (IC) and the PPU's halt-mask bytes | 1-39 | v25-v39: the HALT-entry IF snapshot (byte 1, non-zero at the boundary after a held HALT's prefetch; on DMG bit 7 marks it) becomes the first-gated-M-cycle flag; v28-v39: the deferred divider clear (byte 32 of v28-v35, 3 of v36-v38, 2 of v39) is kept; the HBlank-DMA gate (byte 2 of v36-v38, byte 31 of v26-v35) goes to the VRAM DMA portion (row above); the rest is dropped. v1-v35: the three optional fields are walked by their tags (docs/rederivation/interrupts-halt-stop.md "Frozen save-state layouts (old versions)"). PPU, v2-v39: the LCD alignment shadow becomes the LCD half-dot count (same value); the late-halt tag after `pending_if` and the mode-0 rise flag after `lyc_interrupt_line` (v1-v39) are dropped. A state taken right after an FF0F / FF41 write resumes without the run-ahead dot (no stream had it). |
| the STAT engine (`Ppu::read_stat_enables_state`, `Ppu::read_stat_line_state`) | 1-41 | v2-v41: a CGB FF41 write on its way is kept with the enables stored beside it, landing on the next dot (v2-v25, whose earlier clock landed it in two parts, give it its final value; v26-v41 its first, the written value; the rest of its payload is dropped); with none on its way, and in v1, the enables are `stat_en`. v5-v35: a DMG write on line 153 still on its way (two half-dots late in the earlier clock) lands at load: FF41 and the enables take its value, its delay is dropped. The LYC register: v36-v41 keep it; v29-v35 keep it with the LCD off (the stopped comparator FF41 bit 2 reads); with the LCD on v1-v35 take FF41's flag, and with it off v1-v28 keep the conversion above. Every version below v42: the mode-0 source is derived from the line clock and the render's IRQ-side flag, and the level from the sources and the enables (`Ppu::stat_state_from_older`); a stored level is dropped (v36-v41's was low on instants where these sources are up, which raised IF bit 1 on the first dot after the load). v36-v41's two mode-source bytes are dropped; v2-v35's other slots are dropped: a mode byte, the optional line and dot of the last double-speed write that dropped the LYC enable (a record of a past write; this engine's line depends on none), seven bytes. |
| APU channel and sequencer state, NR50, NR51, wave RAM | 1-42 | Converted (`apu/state.rs` `read_old_channels`, mapping in `rederivation/apu.md` §Save states): an older block is rewritten into the v31-v42 form, its pending sequencer edge (tag and offset, from v18) taken at load; the channel counters map one to one; the sweep keeps NR10 and its shadow period and restarts its timer. |
| a pulse channel's "last tick raised the output" flag | 43 | Converted (`apu/state.rs` `Pulse::read_state`): set, `since_rise` takes `since_tick`; clear, none. A trigger inside CPU CGB C's PCM12 rise lag is not in a v43 stream: the read after it shows the output. |

**Not loadable:** layouts that only lived beside a version's main one — the
half-dot branch's v3 (`16ebf557`), the four hours v4 had after the July merge
(`a87c9fb8`, v5's half-dot fields with v4's flags), and the first MBC6 build's
v9 (MBC6 carts only, before `busy`). They fail the end-of-stream check; an SGB
one, whose old SNES tail is dropped unchecked, may load wrong.

**Fixtures:** `crates/slopgb-core/tests/savestate_fixtures/` holds a real state
recorded by each version's own code (`regen.sh` extracts each commit above with
`git archive`, builds `mkstate.rs` against it and runs the fixture ROM in
`fixture.rs` to a mid-line save point) for v1-v42, both v2 layouts, DMG and CGB,
plus SGB for v4, v7, v9 and v10: 90 states, packed by `mkstate.rs` to ~290 KB in
all. `tests/savestate_migration.rs` loads each, checks it restores the recorded
machine (counters, registers, frame, every RAM, the plain IO registers) and runs
it 30 frames to the same frame, registers and cycle count as the newest
fixture; that the stream's absent fields come out the same whatever machine it
was loaded into; and that every version below the current one has a fixture.
When `STATE_VERSION` is bumped, add the retired version's line to `regen.sh`
(its last commit) and run `regen.sh <label>`.
