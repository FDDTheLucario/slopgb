// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Joypad matrix (FF00 P1) and the SGB command-packet/multiplayer port
//! (being re-derived, docs/rederivation/sgb-hle.md).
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

/// The SGB command-packet receiver and the multiplayer joypad multiplexer.
/// Defined by the rederivation.
#[derive(Clone, Default)]
struct SgbPort {}

/// ICD2-side state of the SGB: the packet/multiplayer port being re-derived
/// (docs/rederivation/sgb-hle.md) and the SNES-fed pad bytes.
#[derive(Clone)]
struct Sgb {
    #[expect(
        dead_code,
        reason = "rederive: sgb-hle, read once the entry points are implemented"
    )]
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
        todo!("rederive: sgb-hle")
    }

    /// The low nibble a P1 read returns when both select lines are high and
    /// multiplayer is on (the joypad ID), or `None` when such a read gives
    /// the idle key lines. Called by `Joypad::read` with `select == 0x30`.
    fn joypad_id(&self) -> Option<u8> {
        todo!("rederive: sgb-hle")
    }

    /// Observe a P1 write: `old` and `new` are the select bits (masked
    /// `0x30`) before and after. Called by `Joypad::write` before `select`
    /// is updated. Returns whether this write started a new command transfer
    /// (the first reset pulse of a command), which the caller forwards as the
    /// debugger's "SGB transfer start" edge.
    fn joyp_write(&mut self, _old: u8, _new: u8) -> bool {
        todo!("rederive: sgb-hle")
    }

    /// A completed command other than MLT_REQ, its bytes in full (header
    /// byte included), or `None`. Called by `Joypad::take_sgb_command`
    /// straight after each P1 write, which hands it to the PPU's SGB
    /// presentation layer.
    fn take_command(&mut self) -> Option<Vec<u8>> {
        todo!("rederive: sgb-hle")
    }

    /// The oldest accepted 16-byte packet not yet taken, or `None`. Called
    /// by `Joypad::take_sgb_packet` for the SNES-side coprocessor's ICD2
    /// mailbox; every accepted packet is delivered, MLT_REQ and mid-command
    /// packets included (fullsnes "SGB Port 7000h"). With no coprocessor
    /// nothing drains them, so the backlog must stay bounded.
    fn take_packet(&mut self) -> Option<[u8; SGB_PACKET_BYTES]> {
        todo!("rederive: sgb-hle")
    }

    /// The port's portion of the joypad's save-state stream: it follows the
    /// `bool` that says an SGB port exists and is the last thing in the
    /// joypad's portion. `feed` is not saved.
    fn write_sgb_state(&self, _w: &mut crate::state::Writer) {
        todo!("rederive: sgb-hle state")
    }

    /// Reads what [`Self::write_sgb_state`] writes, for every stream version
    /// that loads. A corrupt stream is an error, never a later panic.
    fn read_sgb_state(
        &mut self,
        _r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        todo!("rederive: sgb-hle state")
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
