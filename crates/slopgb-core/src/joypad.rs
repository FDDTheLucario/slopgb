// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Joypad matrix (FF00 P1) and the SGB command-packet/multiplayer port.
//!
//! P1 exposes a 2x4 key matrix: bit 4 selects the d-pad column, bit 5 the
//! button column (both active low). The low nibble is the AND of all
//! selected columns (pressed = 0). The joypad interrupt fires on any
//! high-to-low transition of the P10-P13 input lines — whether caused by a
//! button press or by a select-line write that exposes an already-held
//! button (Pan Docs "Joypad Input" / "INT $60").
//!
//! On SGB/SGB2 the ICD2 also listens to P1 writes (command packets,
//! multiplayer joypad IDs). See [`Sgb`].

/// A Game Boy button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Right,
    Left,
    Up,
    Down,
    A,
    B,
    Select,
    Start,
}

impl Button {
    /// The joypad code the CGB boot ROM reads for `buttons` (`$021D`): the
    /// d-pad lines in the high nibble, the button lines in the low one.
    pub(crate) fn boot_code(buttons: &[Button]) -> u8 {
        buttons.iter().fold(0, |code, b| match b.line() {
            (true, mask) => code | mask << 4,
            (false, mask) => code | mask,
        })
    }

    /// (is_dpad_column, active-low line mask within the low nibble).
    fn line(self) -> (bool, u8) {
        match self {
            Button::Right => (true, 0x01),
            Button::Left => (true, 0x02),
            Button::Up => (true, 0x04),
            Button::Down => (true, 0x08),
            Button::A => (false, 0x01),
            Button::B => (false, 0x02),
            Button::Select => (false, 0x04),
            Button::Start => (false, 0x08),
        }
    }
}

/// Bytes in one SGB command packet.
const SGB_PACKET_BYTES: usize = crate::sgb::SGB_PACKET_LEN;

/// Data bits in a packet before its stop slot (Pan Docs "Command Packet
/// Transfers": 16 bytes, LSB first, then a `0` stop bit).
const PACKET_BITS: u8 = 128;

/// Packets a command spans at most (Pan Docs "Command Packet Transfers":
/// length 1-7), which is also the save-state command buffer's size.
const COMMAND_PACKETS: usize = 7;

/// Accepted packets the ICD2 mailbox keeps for the SNES-side coprocessor;
/// with none attached the oldest are dropped past this.
const MAILBOX_PACKETS: usize = 16;

/// MLT_REQ's command code (Pan Docs "SGB Command $11").
const MLT_REQ: u8 = 0x11;

/// The P14/P15 levels (JOYP bits 4 and 5 as written). Pan Docs "Command
/// Packet Transfers": both low resets and starts the receiver, P14 low
/// alone is a `0`, P15 low alone a `1`, both high the space between pulses.
const SPACE: u8 = 0x30;
const START: u8 = 0x00;
const DATA0: u8 = 0x20;
const P15: u8 = 0x20;

/// The ICD2's packet receiver, clocked by changes of the P14/P15 lines. It
/// takes at most one level per pulse: the first write that leaves Space
/// (both lines high) is taken, Data0 or Data1 as the next bit, Start as a
/// restart, the 129th as the stop slot, and nothing more until the lines are
/// back at Space. Taking every change would take bits on Data1 -> Data0 and
/// on Start -> Data, which the oracle rows R14, R15, R17 and R18 show it does
/// not; taking the return to Space would miss a stop slot held low, which
/// R16 accepts. While waiting for a start only Start is a level: a data
/// level is not taken and leaves the receiver free, so Data -> Start starts
/// (R23-R28), but the stop slot was taken, so a start straight after it,
/// with no Space between, is not (R32). The ICD2's internals are
/// undocumented, so this is the structure those rows force
/// (docs/rederivation/sgb-hle.md, Receiver).
#[derive(Clone, Default)]
struct Receiver {
    /// Data bits taken into `shift` this packet (0-128), `None` while
    /// waiting for a start: at power-on and after every stop slot.
    taken: Option<u8>,
    /// The packet's 128 bits, LSB of byte 0 first.
    shift: [u8; SGB_PACKET_BYTES],
    /// A level was taken and the lines have not been at Space since (the
    /// receiver is held, not free): no other is taken until they are.
    in_pulse: bool,
}

/// What one P1 write delivered from the receiver. A packet cut short by a
/// start, or ended by a `1` in its stop slot, delivers nothing: the receiver
/// hands on only complete packets (fullsnes "SGB Port 6002h": one flag,
/// "New 16-byte Packet Available").
enum Received {
    /// A start was taken.
    Start,
    /// A complete packet with a `0` in its stop slot.
    Packet([u8; SGB_PACKET_BYTES]),
}

impl Receiver {
    /// A start "will reset and start the ICD2 packet receiving circuit"
    /// (Pan Docs "Command Packet Transfers"): no bits taken, the buffer
    /// clear.
    fn restart(&mut self) {
        self.taken = Some(0);
        self.shift = [0; SGB_PACKET_BYTES];
    }

    /// Sample a write that leaves the lines at `new` (masked to bits 4-5).
    fn sample(&mut self, new: u8) -> Option<Received> {
        if new == SPACE {
            self.in_pulse = false;
            return None;
        }
        if self.in_pulse || (self.taken.is_none() && new != START) {
            return None;
        }
        self.in_pulse = true;
        let n = self.taken.unwrap_or(0);
        if new == START {
            self.restart();
            return Some(Received::Start);
        }
        let one = new != DATA0;
        if n < PACKET_BITS {
            let (byte, bit) = (usize::from(n / 8), n % 8);
            self.shift[byte] |= u8::from(one) << bit;
            self.taken = Some(n + 1);
            return None;
        }
        self.taken = None;
        // Oracle only (R02): a `1` in the stop slot loses the packet.
        (!one).then_some(Received::Packet(self.shift))
    }
}

/// The SGB command-packet receiver and the multiplayer joypad multiplexer:
/// the ICD2's receiver and player select, and the SNES program's assembly of
/// packets into commands, which the ICD2 leaves to it (fullsnes "SGB Port
/// 6002h" flags one packet at a time; "SGB Port 7000h-700Fh" holds it).
#[derive(Clone, Default)]
struct SgbPort {
    receiver: Receiver,
    /// The packets so far of a command whose header asked for more.
    assembly: Vec<[u8; SGB_PACKET_BYTES]>,
    /// The ICD2 player-count field (fullsnes "SGB Port 6003h" bits 4-5): 0
    /// one player, 1 two, 3 four, 2 the undocumented mode MLT_REQ 2 sets.
    mode: u8,
    /// The selected controller, 0-3.
    player: u8,
    /// Accepted packets not yet taken by the coprocessor, oldest first.
    mailbox: std::collections::VecDeque<[u8; SGB_PACKET_BYTES]>,
    /// A completed command for the presentation layer, not yet taken.
    command: Option<Vec<u8>>,
}

/// Packets the command whose first packet has header `h` spans: the low 3
/// bits, 0 counting as 1 (oracle only, probe A04), and 1 for any header with
/// bits $F1 all set. Pan Docs "Power Up Sequence": the boot ROM sends the
/// cartridge header as six packets with headers $F1, $F3 ... $FB, each a
/// command of its own; the mask over the other headers is oracle only
/// (A05, A06).
fn packets_in(h: u8) -> usize {
    if h & 0xF1 == 0xF1 {
        1
    } else {
        usize::from(h & 7).max(1)
    }
}

impl SgbPort {
    /// A P1 write took the select lines from `old` to `new`. Returns whether
    /// a start began the first packet of a command.
    fn write(&mut self, old: u8, new: u8) -> bool {
        // Pan Docs "SGB Command $11": the next joypad is selected when P15
        // goes from low to high, whatever the receiver is doing.
        if old & P15 == 0 && new & P15 != 0 {
            self.player = (self.player + 1) & self.mode;
        }
        // The SNES program assembling commands sees only complete packets
        // (`Received`), so a packet cut by a start or lost to a bad stop
        // leaves the command being assembled waiting for its next packet. No
        // test ROM pins it; the oracle drops the command instead (probes
        // A09-A17, docs/rederivation/sgb-hle.md, De-bias).
        match self.receiver.sample(new) {
            Some(Received::Start) => self.assembly.is_empty(),
            Some(Received::Packet(p)) => {
                self.accept(p);
                false
            }
            None => false,
        }
    }

    /// A packet arrived: into the mailbox, then into the command it belongs
    /// to; the command runs on its last packet, with no timeout (A03).
    fn accept(&mut self, p: [u8; SGB_PACKET_BYTES]) {
        if self.mailbox.len() == MAILBOX_PACKETS {
            self.mailbox.pop_front();
        }
        self.mailbox.push_back(p);
        self.assembly.push(p);
        let header = self.assembly[0][0];
        if self.assembly.len() < packets_in(header) {
            return;
        }
        let cmd: Vec<u8> = self.assembly.drain(..).flatten().collect();
        if header >> 3 == MLT_REQ {
            self.select_players(cmd[1] & 3);
        } else {
            self.command = Some(cmd);
        }
    }

    /// MLT_REQ with player-count field `mode` (byte 1 AND 3; Pan Docs gives
    /// 0, 1 and 3, the mask is oracle only, M10-M13). The selected player is
    /// ANDed with the new field (Pan Docs "SGB Command $11"); entering mode 2
    /// first advances it, which SameSuite `sgb/command_mlt_req` rows 16-19
    /// pin from all four players.
    fn select_players(&mut self, mode: u8) {
        self.player = if mode == 2 {
            (self.player + 1) & 2
        } else {
            self.player & mode
        };
        self.mode = mode;
    }
}

/// ICD2-side state of the SGB: the packet/multiplayer port and the SNES-fed
/// pad bytes.
#[derive(Clone)]
struct Sgb {
    port: SgbPort,
    /// SNES-fed pad bytes, one per player: the ICD2 `$6004-$6007` controller
    /// latches (fullsnes "SGB Port 6004h-6007h"), active low, high nibble
    /// Start/Select/B/A, low nibble Down/Up/Left/Right. While fed (`Some`)
    /// they replace the local matrix; `None` until a coprocessor's SNES
    /// program writes the latches. Transient, never serialized: a live
    /// coprocessor re-installs it on the next `GameBoy::step`, and persisting
    /// it would freeze the pads on a state loaded without one.
    feed: Option<[u8; 4]>,
}

impl Sgb {
    fn new() -> Self {
        Self {
            port: SgbPort::default(),
            feed: None,
        }
    }

    /// The currently selected controller, 0-based (0 outside multiplayer).
    /// Called by `Joypad::input_lines` to pick which fed pad byte supplies
    /// the key lines.
    fn current_player(&self) -> u8 {
        self.port.player
    }

    /// The low nibble a P1 read returns when both select lines are high and
    /// multiplayer is on (the joypad ID), or `None` when such a read gives
    /// the idle key lines. Called by `Joypad::read` with `select == 0x30`.
    fn joypad_id(&self) -> Option<u8> {
        // Pan Docs "SGB Command $11": $F for player 1 down to $C for 4.
        (self.port.mode != 0).then(|| 0x0F - self.port.player)
    }

    /// Observe a P1 write: `old` and `new` are the select bits (masked
    /// `0x30`) before and after. Called by `Joypad::write` before `select`
    /// is updated. Returns whether this write started a new command transfer
    /// (the first reset pulse of a command), which the caller forwards as the
    /// debugger's "SGB transfer start" edge.
    fn joyp_write(&mut self, old: u8, new: u8) -> bool {
        self.port.write(old, new)
    }

    /// A completed command other than MLT_REQ, its bytes in full (header
    /// byte included), or `None`. Called by `Joypad::take_sgb_command`
    /// straight after each P1 write, which hands it to the PPU's SGB
    /// presentation layer.
    fn take_command(&mut self) -> Option<Vec<u8>> {
        self.port.command.take()
    }

    /// The oldest accepted 16-byte packet not yet taken, or `None`. Called
    /// by `Joypad::take_sgb_packet` for the SNES-side coprocessor's ICD2
    /// mailbox; every accepted packet is delivered, MLT_REQ and mid-command
    /// packets included (fullsnes "SGB Port 7000h"). With no coprocessor
    /// nothing drains them, so the backlog must stay bounded.
    fn take_packet(&mut self) -> Option<[u8; SGB_PACKET_BYTES]> {
        self.port.mailbox.pop_front()
    }

    /// The port's portion of the joypad's save-state stream: it follows the
    /// `bool` that says an SGB port exists and is the last thing in the
    /// joypad's portion. `feed` is not saved.
    fn write_sgb_state(&self, w: &mut crate::state::Writer) {
        let p = &self.port;
        // A 7-packet command buffer: the assembled packets, then the one
        // being received, addressed by one bit index.
        let mut buf = [0u8; COMMAND_PACKETS * SGB_PACKET_BYTES];
        for (k, packet) in p.assembly.iter().enumerate() {
            buf[k * SGB_PACKET_BYTES..][..SGB_PACKET_BYTES].copy_from_slice(packet);
        }
        let mut index = p.assembly.len() * usize::from(PACKET_BITS);
        if let Some(n) = p.receiver.taken
            && let Some(dst) = buf.get_mut(p.assembly.len() * SGB_PACKET_BYTES..)
        {
            dst[..SGB_PACKET_BYTES].copy_from_slice(&p.receiver.shift);
            index += usize::from(n);
        }
        w.bytes(&buf);
        w.u16(index as u16);
        // Two bytes this port keeps no state for (0 in every state the oracle
        // wrote; skipped on read), then whether the receiver is free to take
        // a level: 0 inside a pulse (probe R33, the oracle's saved states).
        w.bytes(&[0, 0, u8::from(!p.receiver.in_pulse)]);
        w.bool(p.receiver.taken.is_some());
        w.bool(p.receiver.taken == Some(PACKET_BITS));
        w.u8(p.mode + 1); // the player count, 1-4
        w.u8(p.player);
        w.u8(p.mailbox.len() as u8);
        for packet in &p.mailbox {
            w.bytes(packet);
        }
    }

    /// Reads what [`Self::write_sgb_state`] writes, for every stream version
    /// that loads. A corrupt stream is an error, never a later panic.
    fn read_sgb_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        use crate::state::StateError::Truncated;
        let mut buf = [0u8; COMMAND_PACKETS * SGB_PACKET_BYTES];
        r.bytes_into(&mut buf)?;
        let index = usize::from(r.u16()?);
        r.skip(2)?;
        let in_pulse = !r.bool()?;
        let receiving = r.bool()?;
        let at_stop = r.bool()?;
        let mode = r.u8()?.checked_sub(1).filter(|&m| m < 4).ok_or(Truncated)?;
        let player = r.u8()?;
        let bits = usize::from(PACKET_BITS);
        // While waiting for the stop slot the index has counted all 128 bits
        // of the packet being received.
        let (packets, taken) = match (receiving, at_stop) {
            (false, _) => (index / bits, None),
            (true, true) => (
                index.checked_sub(bits).ok_or(Truncated)? / bits,
                Some(PACKET_BITS),
            ),
            (true, false) => (index / bits, Some((index % bits) as u8)),
        };
        if packets >= COMMAND_PACKETS || player > 3 {
            return Err(Truncated);
        }
        let mut chunks = buf.chunks_exact(SGB_PACKET_BYTES).map(|c| {
            let mut packet = [0; SGB_PACKET_BYTES];
            packet.copy_from_slice(c);
            packet
        });
        let p = &mut self.port;
        p.assembly = chunks.by_ref().take(packets).collect();
        p.receiver = Receiver {
            taken,
            shift: chunks.next().unwrap_or_default(),
            in_pulse,
        };
        (p.mode, p.player) = (mode, player);
        p.mailbox.clear();
        if r.version() >= 8 {
            let n = usize::from(r.u8()?);
            if n > MAILBOX_PACKETS {
                return Err(Truncated);
            }
            for _ in 0..n {
                let mut packet = [0; SGB_PACKET_BYTES];
                r.bytes_into(&mut packet)?;
                p.mailbox.push_back(packet);
            }
        }
        p.command = None;
        Ok(())
    }
}

#[derive(Clone)]
pub struct Joypad {
    /// P1 bits 4-5 as last written (active low; 1 = column not selected).
    select: u8,
    /// D-pad column, active low (bit 0 Right, 1 Left, 2 Up, 3 Down).
    dpad: u8,
    /// Button column, active low (bit 0 A, 1 B, 2 Select, 3 Start).
    buttons: u8,
    /// Latched IF bits not yet collected by `take_irq`.
    irq: u8,
    /// SGB packet/multiplayer port, present on SGB/SGB2 when the cartridge
    /// header unlocks SGB functions (`Cartridge::supports_sgb`).
    sgb: Option<Sgb>,
}

impl Joypad {
    /// `sgb` enables the ICD2 command-packet/multiplayer port (SGB/SGB2
    /// with an SGB-flagged cartridge only).
    pub fn new(sgb: bool) -> Self {
        Self {
            // Both columns selected: P1 reads 0xCF with nothing pressed,
            // the DMG/CGB post-boot value.
            select: 0x00,
            dpad: 0x0F,
            buttons: 0x0F,
            irq: 0,
            sgb: sgb.then(Sgb::new),
        }
    }

    /// The P10-P13 input lines: AND of every selected column, 1 when idle.
    /// While SNES-fed pads are present (the ICD2 `$6004-$6007` return path),
    /// the currently selected player's fed byte supplies both columns in
    /// place of the local matrix — on real hardware those latches *are* the
    /// GB's pad lines (fullsnes "SGB Port 6004h-6007h").
    fn input_lines(&self) -> u8 {
        let (dpad, buttons) = match &self.sgb {
            Some(
                sgb @ Sgb {
                    feed: Some(pads), ..
                },
            ) => {
                let b = pads[usize::from(sgb.current_player() & 3)];
                (b & 0x0F, b >> 4)
            }
            _ => (self.dpad, self.buttons),
        };
        let mut lines = 0x0F;
        if self.select & 0x10 == 0 {
            lines &= dpad;
        }
        if self.select & 0x20 == 0 {
            lines &= buttons;
        }
        lines
    }

    /// The physical active-low line nibbles `(dpad, buttons)` the frontend
    /// set — the SGB feed override does not apply here; this is the GB-side
    /// input source the SNES joypad autopoll consumes.
    pub(crate) fn local_matrix(&self) -> (u8, u8) {
        (self.dpad, self.buttons)
    }

    /// Install the SNES-fed pad bytes (ICD2 `$6004-$6007`, one per player) —
    /// the coprocessor return path. A fed line drop latches the joypad
    /// interrupt exactly like a physical press. A no-op off SGB. There is no
    /// runtime path back to the un-fed matrix (real latches never un-write);
    /// only a reset or a state load clears the feed.
    pub(crate) fn set_sgb_feed(&mut self, pads: [u8; 4]) {
        if self.sgb.is_none() {
            return;
        }
        let before = self.input_lines();
        if let Some(s) = self.sgb.as_mut() {
            s.feed = Some(pads);
        }
        self.latch_edges(before);
    }

    /// Latch the joypad interrupt on any 1 -> 0 input line transition.
    /// `before` is a prior `input_lines()` value, so both operands are
    /// already confined to the low nibble.
    fn latch_edges(&mut self, before: u8) {
        if before & !self.input_lines() != 0 {
            self.irq |= 0x10;
        }
    }

    pub fn press(&mut self, b: Button) {
        let before = self.input_lines();
        let (dpad, mask) = b.line();
        if dpad {
            self.dpad &= !mask;
        } else {
            self.buttons &= !mask;
        }
        self.latch_edges(before);
    }

    pub fn release(&mut self, b: Button) {
        let (dpad, mask) = b.line();
        if dpad {
            self.dpad |= mask;
        } else {
            self.buttons |= mask;
        }
        // Releases only produce rising edges; no interrupt.
    }

    /// Whether `b` is currently held, for the debugger's joypad view.
    pub fn pressed(&self, b: Button) -> bool {
        let (dpad, mask) = b.line();
        let col = if dpad { self.dpad } else { self.buttons };
        col & mask == 0
    }

    /// IF bits requested since the last call (bit 4 = joypad), then clears.
    pub fn take_irq(&mut self) -> u8 {
        let irq = self.irq;
        self.irq = 0;
        irq
    }

    /// Drain a completed non-MLT_REQ SGB command for the interconnect to
    /// forward to the PPU/SGB presentation layer. `None` on a non-SGB joypad
    /// or when no command has completed since the last drain.
    pub(crate) fn take_sgb_command(&mut self) -> Option<Vec<u8>> {
        self.sgb.as_mut().and_then(Sgb::take_command)
    }

    /// Drain one raw teed 16-byte packet for the SNES-side coprocessor's ICD2
    /// mailbox, oldest first. `None` on a non-SGB joypad or an empty queue.
    pub(crate) fn take_sgb_packet(&mut self) -> Option<[u8; SGB_PACKET_BYTES]> {
        self.sgb.as_mut().and_then(Sgb::take_packet)
    }

    /// Read FF00. Unselected/unused bits read 1; in SGB multiplayer mode a
    /// read with both select lines high returns the joypad ID.
    pub fn read(&self) -> u8 {
        if self.select == 0x30
            && let Some(sgb) = &self.sgb
            && let Some(id) = sgb.joypad_id()
        {
            return 0xF0 | id;
        }
        0xC0 | self.select | self.input_lines()
    }

    /// Write FF00 (select lines only; on SGB the ICD2 snoops the write).
    /// Returns whether an SGB command transfer just started (always `false` off
    /// SGB) — the "SGB transfer start" exception edge.
    pub fn write(&mut self, value: u8) -> bool {
        let before = self.input_lines();
        let sgb_started = match &mut self.sgb {
            Some(sgb) => sgb.joyp_write(self.select, value & 0x30),
            None => false,
        };
        self.select = value & 0x30;
        // Newly exposing a held button drops a P1 line: interrupt.
        self.latch_edges(before);
        sgb_started
    }
}

impl Default for Joypad {
    fn default() -> Self {
        Self::new(false)
    }
}

// --- Save state (manual serialization; see `crate::state`) ---
impl Joypad {
    pub(crate) fn write_state(&self, w: &mut crate::state::Writer) {
        w.u8(self.select);
        w.u8(self.dpad);
        w.u8(self.buttons);
        w.u8(self.irq);
        match &self.sgb {
            Some(s) => {
                w.bool(true);
                s.write_sgb_state(w);
            }
            None => w.bool(false),
        }
    }
    pub(crate) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.select = r.u8()?;
        self.dpad = r.u8()?;
        self.buttons = r.u8()?;
        self.irq = r.u8()?;
        if r.bool()? {
            let mut sgb = Sgb::new();
            sgb.read_sgb_state(r)?;
            self.sgb = Some(sgb);
        } else {
            self.sgb = None;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "joypad_tests.rs"]
mod tests;
