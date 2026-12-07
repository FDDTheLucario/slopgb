// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Serial port (FF01 SB, FF02 SC), being re-derived
//! (docs/rederivation/small-items.md). The shift clock and the SC write
//! semantics are removed; what remains is the register storage, the
//! harness output capture, the link-cable plumbing and the entry points
//! the rest of the emulator calls. No link cable peer: incoming bits read
//! as 1.

use std::collections::VecDeque;

/// Cap on each link byte queue. Several transfers can complete (or arrive) in
/// one emulated frame, so the link bytes are queued — but bounded, so a peer
/// flooding faster than the frontend drains can't grow them without limit.
const LINK_QUEUE_CAP: usize = 256;

/// The serial shift clock and the transfer in flight. Defined by the
/// rederivation.
#[derive(Clone, Default)]
struct SerialClock {}

#[derive(Clone)]
pub struct Serial {
    cgb: bool,
    sb: u8,
    sc: u8,
    /// The shift clock and transfer progress. Defined by the rederivation.
    #[expect(
        dead_code,
        reason = "rederive: small-items, read once the entry points are implemented"
    )]
    clock: SerialClock,
    /// Completed internal-clock transfer bytes awaiting [`Self::take_output`]
    /// (test-harness hook: blargg ROMs print via SB/SC).
    out_buf: Vec<u8>,
    /// --- Link cable (frontend TCP peer; all golden-safe / inert when off) ---
    /// Whether a link peer is attached. Defaults `false`; only the frontend
    /// `GameBoy::link_connect` ever sets it, so every golden path keeps it off.
    link_connected: bool,
    /// Peer bytes to shift into upcoming internal-clock (master) transfers,
    /// MSB-first, one consumed per completed transfer. **Empty** ⇒ the no-peer
    /// path: 1s shift in, exactly as the cable-disconnected hardware. The
    /// connected incoming-bit branch is gated on the front being present, so a
    /// disconnected (empty-queue) port is byte-identical. A queue (not a single
    /// slot) so multiple peer bytes arriving in one frame aren't lost.
    link_in: VecDeque<u8>,
    /// Bytes master transfers shifted out, awaiting [`Self::take_link_send`]
    /// for the frontend to ship to the peer. Only pushed while
    /// [`Self::link_connected`]; queued (not a single slot) so multiple
    /// completions in one frame aren't lost.
    link_out: VecDeque<u8>,
    /// Lockstep stall: a connected internal-clock master clocked all 8 bits but
    /// had no peer byte buffered, so the transfer is **paused** at completion —
    /// SC bit 7 still set, IF not yet raised — until the frontend delivers the
    /// peer's byte ([`Self::push_link_in`]). While set, the transfer makes no
    /// further progress. Only ever set while
    /// [`Self::link_connected`]; defaults false ⇒ every golden path is
    /// byte-identical. Transient (not serialized).
    link_master_waiting: bool,
}

impl Serial {
    // Deliberately no `Default` (unlike Timer/Joypad): construction needs the
    // CGB-mode flag, and there is no sensible model-independent default.
    pub fn new(cgb: bool) -> Self {
        Self {
            cgb,
            sb: 0,
            sc: 0,
            clock: SerialClock::default(),
            out_buf: Vec::new(),
            link_connected: false,
            link_in: VecDeque::new(),
            link_out: VecDeque::new(),
            link_master_waiting: false,
        }
    }

    /// Switch CGB ↔ DMG serial mode (the fast-clock bit + SC read mask). Only
    /// the boot ROM's KEY0/FF4C DMG-lock flips this at runtime; otherwise the
    /// mode is fixed at construction.
    pub fn set_cgb(&mut self, cgb: bool) {
        self.cgb = cgb;
    }

    /// Advance one M-cycle. Called by `tick_machine` once per machine
    /// M-cycle (also in double speed, where DIV runs twice as fast).
    /// `div` is the timer's internal 16-bit DIV counter *after* this
    /// cycle's increment. The caller ORs the returned IF bits (bit 3 =
    /// serial) into IF. An internal-clock transfer that completes clears
    /// SC bit 7 and appends the byte it shifted out to `out_buf` (bounded
    /// to 64 KiB, later completions dropped). With a link peer attached
    /// the completion follows the link fields: ship the outgoing byte to
    /// `link_out`, then complete with the front of `link_in` or stall in
    /// `link_master_waiting` until `push_link_in` delivers it.
    pub fn tick(&mut self, _div: u16) -> u8 {
        todo!("rederive: small-items")
    }

    /// FF04 (DIV) write: the timer's counter snaps to 0 inside the write's
    /// own M-cycle. `div_before` is the counter value being reset (this
    /// cycle's post-increment value, i.e. what the last `tick` saw). The
    /// caller ORs the returned IF bits like `tick`'s.
    pub fn div_write(&mut self, _div_before: u16) -> u8 {
        todo!("rederive: small-items")
    }

    /// Forget the progress of the transfer in flight. Called by the link
    /// paths that finish or cancel a transfer outside the clock
    /// ([`Self::set_link_connected`] unplugging a stalled master,
    /// [`Self::push_link_in`] completing one, [`Self::link_slave_transfer`]).
    fn reset_transfer_progress(&mut self) {
        todo!("rederive: small-items")
    }

    /// FF02 (SC) write of `value`. Called from [`Self::write`] inside the
    /// write's own M-cycle. Stores SC (DMG implements bits 7 and 0, CGB
    /// adds bit 1) as a start, restart or abort of a transfer, and clears
    /// `link_master_waiting`: a fresh SC write redefines the transfer, so
    /// a lockstep stall must not freeze it.
    fn write_sc(&mut self, _value: u8) {
        todo!("rederive: small-items")
    }

    /// Drain the bytes shifted out by completed internal-clock transfers
    /// (test-harness hook; the rederivation must bound the buffer).
    pub(crate) fn take_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out_buf)
    }

    // --- Link cable (frontend TCP peer; inert when disconnected) ------------

    /// Attach/detach a link peer. Detaching also clears any pending peer bytes
    /// and queued sends so a later reconnect starts clean. If a master was
    /// **stalled** awaiting the peer (lockstep), unplugging completes that
    /// transfer with the cable-open value (SB ← 0xFF, SC bit7 cleared) and
    /// returns the serial IF bits (`0x08`) so the emulated CPU's serial wait
    /// can't hang; otherwise returns `0`.
    pub(crate) fn set_link_connected(&mut self, on: bool) -> u8 {
        self.link_connected = on;
        if on {
            return 0;
        }
        let iff = if self.link_master_waiting {
            self.sb = 0xFF; // open cable reads 1s
            self.sc &= 0x7F;
            self.reset_transfer_progress();
            self.link_master_waiting = false;
            0x08
        } else {
            0
        };
        self.link_in.clear();
        self.link_out.clear();
        iff
    }

    /// Whether a link peer is attached.
    pub(crate) fn link_connected(&self) -> bool {
        self.link_connected
    }

    /// Whether a connected master transfer is paused awaiting the peer byte
    /// (lockstep stall). Always false when disconnected — the run loop uses
    /// this to yield control to the frontend pump. See [`Self::link_master_waiting`].
    pub(crate) fn link_master_waiting(&self) -> bool {
        self.link_master_waiting
    }

    /// Deliver a peer byte. If a master is **stalled** awaiting it (lockstep),
    /// complete that transfer now — SB ← `byte`, clear SC bit 7, clear the
    /// stall — and return the serial IF bits (`0x08`). Otherwise enqueue it
    /// (MSB-first, FIFO; bounded by [`LINK_QUEUE_CAP`]) for an upcoming master
    /// transfer to shift in, returning `0`.
    pub(crate) fn push_link_in(&mut self, byte: u8) -> u8 {
        if self.link_master_waiting {
            self.sb = byte;
            self.sc &= 0x7F; // transfer done
            self.reset_transfer_progress();
            self.link_master_waiting = false;
            return 0x08;
        }
        if self.link_in.len() < LINK_QUEUE_CAP {
            self.link_in.push_back(byte);
        }
        0
    }

    /// Drain the next byte a completed master transfer shifted out (for the
    /// frontend to ship to the peer), oldest first. `None` when nothing is
    /// queued.
    pub(crate) fn take_link_send(&mut self) -> Option<u8> {
        self.link_out.pop_front()
    }

    /// Complete a pending **external-clock** (slave) transfer with the peer's
    /// (master's) byte: a slave is armed when SC bit 7 is set and bit 0 is
    /// clear (external clock) — with no peer it never advances. Swaps SB with
    /// `master_byte` (the slave receives the master's byte and its own old SB
    /// goes back out), clears the transfer-in-progress flag, and returns
    /// `(outgoing_byte, IF bits)`. When not armed it is a no-op returning
    /// `(None, 0)` — so a disconnected/idle port is unchanged.
    pub(crate) fn link_slave_transfer(&mut self, master_byte: u8) -> (Option<u8>, u8) {
        // Armed slave: transfer in progress (bit 7) on the external clock
        // (bit 0 clear). On CGB the fast-clock bit (1) is don't-care here.
        if self.sc & 0x81 != 0x80 {
            return (None, 0);
        }
        let outgoing = self.sb;
        self.sb = master_byte;
        self.sc &= 0x7F; // transfer done
        self.reset_transfer_progress();
        (Some(outgoing), 0x08)
    }

    /// Read FF01/FF02.
    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            0xFF01 => self.sb,
            // SC unused bits read 1: DMG implements bits 7 and 0 only,
            // CGB adds bit 1 (fast clock).
            0xFF02 => {
                if self.cgb {
                    0x7C | self.sc
                } else {
                    0x7E | self.sc
                }
            }
            _ => 0xFF,
        }
    }

    /// Write FF01/FF02.
    pub fn write(&mut self, addr: u16, value: u8) {
        match addr {
            0xFF01 => self.sb = value,
            0xFF02 => self.write_sc(value),
            _ => {}
        }
    }
}

// --- Save state (manual serialization; see `crate::state`) ---
impl Serial {
    pub(crate) fn write_state(&self, w: &mut crate::state::Writer) {
        w.bool(self.cgb);
        w.u8(self.sb);
        w.u8(self.sc);
        self.write_clock_state(w);
        w.u32(self.out_buf.len() as u32);
        w.bytes(&self.out_buf);
    }
    pub(crate) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.cgb = r.bool()?;
        self.sb = r.u8()?;
        self.sc = r.u8()?;
        self.read_clock_state(r)?;
        let n = r.u32()? as usize;
        self.out_buf = r.bytes_vec(n)?;
        Ok(())
    }

    /// The shift clock's part of the stream: written right after `sc` and
    /// before the length-prefixed `out_buf`. It carries no outside field.
    /// Older stream versions must keep loading (crates/slopgb-core/CLAUDE.md
    /// "Save states").
    fn write_clock_state(&self, _w: &mut crate::state::Writer) {
        todo!("rederive: small-items state")
    }

    /// Reads what [`Self::write_clock_state`] wrote. A malformed value is
    /// rejected with `StateError`, not trusted.
    fn read_clock_state(
        &mut self,
        _r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        todo!("rederive: small-items state")
    }
}

#[cfg(test)]
#[path = "serial_tests.rs"]
mod tests;
