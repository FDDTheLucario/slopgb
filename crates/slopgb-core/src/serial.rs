// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Serial port (FF01 SB, FF02 SC), the harness output capture and the
//! link-cable plumbing. No link cable peer: incoming bits read as 1
//! (Pan Docs "Serial Data Transfer", Disconnects).
//!
//! The internal shift clock follows the DMG-CPU-B die trace (furrtek,
//! DMG-CPU-Inside "SERIAL LINK" page): a toggle flip-flop (COTY) halves a
//! DIV-counter tap and is held reset by every FF02 write; a mux picks it or
//! the external clock pin by SC bit 0; SC bit 7 gates the result, which
//! clocks the shift register and a bit counter whose carry clears SC bit 7
//! and requests the interrupt. A bit shifts when the flip-flop goes high to
//! low, so a transfer ends on the 16th falling edge of the tap after its
//! start. The tap is DIV-counter bit 7 (8192 Hz shifts), and bit 2 in CGB
//! mode with SC bit 1 set (262144 Hz; Pan Docs "Internal Clock"); the
//! counter runs twice as fast in double speed, so both rates double there.
//! The 16 edges are pinned by gambatte `serial/start_wait_read_if_{1,2}`
//! (E0 / E8, IF read one M-cycle either side of the completion) on DMG and
//! CGB, the double-speed `_ds` rows and mooneye `serial/boot_sclk_align`.

use std::collections::VecDeque;

/// Cap on each link byte queue. Several transfers can complete (or arrive) in
/// one emulated frame, so the link bytes are queued — but bounded, so a peer
/// flooding faster than the frontend drains can't grow them without limit.
const LINK_QUEUE_CAP: usize = 256;

/// Cap on the harness output capture ([`Serial::take_output`]).
const OUT_BUF_CAP: usize = 64 * 1024;

/// DIV-counter tap of the internal clock: 16384 Hz into the toggle, so
/// 8192 Hz shifts (Pan Docs "Internal Clock").
const TAP_NORMAL: u16 = 1 << 7;
/// The CGB high-speed tap (SC bit 1 in CGB mode): 262144 Hz shifts.
const TAP_FAST: u16 = 1 << 2;

/// The internal shift clock and the transfer in flight.
#[derive(Clone, Default)]
struct SerialClock {
    /// Shift edges counted since the last FF02 write or completion, 0..8:
    /// the bit counter, whose eighth count ends the transfer (an FF02
    /// write's own edge shifts SB uncounted, [`Serial::write_sc`]).
    shifts: u8,
    /// The toggle flip-flop halving the tap. Free-running: it toggles on
    /// every falling edge of the tap, transfer or not, and only an FF02
    /// write resets it.
    toggle: bool,
    /// The DIV counter at the last sample; a falling edge of the tap bit
    /// between it and the next sample toggles [`Self::toggle`].
    last_div: u16,
    /// The bits shifted out, the oldest highest: after the eighth shift,
    /// the byte the transfer sent.
    sent: u8,
}

#[derive(Clone)]
pub struct Serial {
    cgb: bool,
    sb: u8,
    sc: u8,
    /// The shift clock and transfer progress.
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
    pub fn tick(&mut self, div: u16) -> u8 {
        let fell = self.clock.last_div & !div & self.tap() != 0;
        self.clock.last_div = div;
        if fell { self.tap_fell() } else { 0 }
    }

    /// FF04 (DIV) write: the timer's counter snaps to 0 inside the write's
    /// own M-cycle. `div_before` is the counter value being reset (this
    /// cycle's post-increment value, i.e. what the last `tick` saw). The
    /// caller ORs the returned IF bits like `tick`'s.
    ///
    /// A tap bit that was high falls with the reset, an ordinary edge for
    /// the toggle: it can shift, and end a transfer. Pinned by gambatte
    /// `serial/start_late_div_write_wait_read_if_*` (SC at counter 44, one
    /// bit left): `_4` writes at $F80 and the reset's edge ends the
    /// transfer; `_2b` writes at $E80 and its edge raises the toggle, so the
    /// last bit shifts 256 counts after the reset; `_1a`/`_3a`, at $E7C and
    /// $F7C with bit 7 low, get no edge. The fast tap is high again by the
    /// next sample, so the edge must be taken here
    /// (`start83_late_div_write_wait_read_if_2b`).
    pub fn div_write(&mut self, div_before: u16) -> u8 {
        self.clock.last_div = 0;
        if div_before & self.tap() != 0 {
            self.tap_fell()
        } else {
            0
        }
    }

    /// The DIV-counter bit the toggle divides: [`TAP_FAST`] in CGB mode with
    /// SC bit 1 set, else [`TAP_NORMAL`]: a DMG has no bit 1 (gambatte
    /// `serial/nopx*_start83_wait_read_if_*` complete at the slow rate on
    /// dmg08, at the fast one on cgb04c); a CGB in DMG mode ignores it too
    /// (Pan Docs "Internal Clock": 8192 Hz only in Non-CGB Mode), which no
    /// row runs.
    fn tap(&self) -> u16 {
        if self.cgb && self.sc & 0x02 != 0 {
            TAP_FAST
        } else {
            TAP_NORMAL
        }
    }

    /// A falling edge of the tap: the toggle flips, and its high-to-low
    /// transition clocks a shift.
    fn tap_fell(&mut self) -> u8 {
        self.clock.toggle = !self.clock.toggle;
        if self.clock.toggle {
            0
        } else {
            self.internal_clock_edge()
        }
    }

    /// The internal clock's shift edge reaches the shift register only
    /// while SC selects the internal clock and bit 7 enables the gate. A
    /// lockstep stall holds the transfer where it is.
    fn internal_clock_edge(&mut self) -> u8 {
        if !self.internal_clock_open() {
            return 0;
        }
        self.shift()
    }

    /// Whether SC passes the internal clock on to the shift register and
    /// the bit counter: bit 7 set, bit 0 selecting the internal clock, and
    /// no lockstep stall.
    fn internal_clock_open(&self) -> bool {
        self.sc & 0x81 == 0x81 && !self.link_master_waiting
    }

    /// Shift one bit and count it. The eighth shift completes the
    /// transfer.
    fn shift(&mut self) -> u8 {
        self.shift_register();
        let n = self.clock.shifts;
        if n < 7 {
            self.clock.shifts = n + 1;
            return 0;
        }
        self.clock.shifts = 0;
        self.complete()
    }

    /// SB's top bit goes out, the incoming bit comes in at the bottom (Pan
    /// Docs "FF01 — SB"). The bit counter is not touched.
    fn shift_register(&mut self) {
        let n = self.clock.shifts;
        // A queued peer byte supplies the incoming bits MSB-first; with
        // none the open line reads 1.
        let incoming = self.link_in.front().map_or(1, |&b| b >> (7 - n) & 1);
        self.clock.sent = self.clock.sent << 1 | self.sb >> 7;
        self.sb = self.sb << 1 | incoming;
    }

    /// The eighth shift: capture the byte sent, then clear SC bit 7 and
    /// request the interrupt — or, with a peer attached and no peer byte
    /// yet, stall in `link_master_waiting` until [`Self::push_link_in`].
    fn complete(&mut self) -> u8 {
        let sent = self.clock.sent;
        if self.out_buf.len() < OUT_BUF_CAP {
            self.out_buf.push(sent);
        }
        if self.link_connected {
            if self.link_out.len() < LINK_QUEUE_CAP {
                self.link_out.push_back(sent);
            }
            // The peer byte's bits are already in SB.
            if self.link_in.pop_front().is_none() {
                self.link_master_waiting = true;
                return 0;
            }
        }
        self.sc &= 0x7F;
        0x08
    }

    /// Forget the progress of the transfer in flight. Called by the link
    /// paths that finish or cancel a transfer outside the clock
    /// ([`Self::set_link_connected`] unplugging a stalled master,
    /// [`Self::push_link_in`] completing one, [`Self::link_slave_transfer`]).
    fn reset_transfer_progress(&mut self) {
        self.clock.shifts = 0;
    }

    /// FF02 (SC) write of `value`. Called from [`Self::write`] inside the
    /// write's own M-cycle. Stores SC (DMG implements bits 7 and 0, CGB
    /// adds bit 1) as a start, restart or abort of a transfer, and clears
    /// `link_master_waiting`: a fresh SC write redefines the transfer, so
    /// a lockstep stall must not freeze it.
    ///
    /// The write's strobe (UWAM, the FF02 write decode) holds the toggle
    /// and the bit counter in reset for its whole length (die trace: it
    /// drives COTY's reset, and the counter flip-flops' reset through
    /// CARO), while SC still holds its old value (ETAF and CULY latch at
    /// the strobe's end). A toggle that was high falls, which is a shift
    /// edge for a transfer running on the internal clock: SB shifts one
    /// bit, but the counter, held in reset, does not count it, so the
    /// transfer the write starts still takes eight shifts. gambatte
    /// `serial/start_wait_stop_read_if_1` and `start_wait_sc80_read_if_1`
    /// write in the toggle's high half one M-cycle before the 16th tap fall
    /// and read IF clear: the edge does not complete the old transfer. No
    /// row reads SB after such a write or times the restarted transfer
    /// (`start_wait_restart_*` restarts with the toggle low); an SB read
    /// and an IF wait after an FF02 write in the toggle's high half would
    /// settle the uncounted shift.
    fn write_sc(&mut self, value: u8) {
        let toggle_fell = self.clock.toggle;
        self.clock.toggle = false;
        self.clock.shifts = 0;
        if toggle_fell && self.internal_clock_open() {
            self.shift_register();
        }
        self.sc = value & if self.cgb { 0x83 } else { 0x81 };
        self.link_master_waiting = false;
    }

    /// Drain the bytes shifted out by completed internal-clock transfers
    /// (test-harness hook; bounded by [`OUT_BUF_CAP`]).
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
    /// The layout is the one every version since v1 has: the bit count
    /// (u8), the toggle (bool), the last DIV sample (u16), the bits sent
    /// (u8), so no version gate is needed.
    fn write_clock_state(&self, w: &mut crate::state::Writer) {
        w.u8(self.clock.shifts);
        w.bool(self.clock.toggle);
        w.u16(self.clock.last_div);
        w.u8(self.clock.sent);
    }

    /// Reads what [`Self::write_clock_state`] wrote. A bit count past 7
    /// is rejected as corrupt.
    fn read_clock_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        let shifts = r.u8()?;
        if shifts > 7 {
            return Err(crate::state::StateError::Truncated);
        }
        self.clock = SerialClock {
            shifts,
            toggle: r.bool()?,
            last_div: r.u16()?,
            sent: r.u8()?,
        };
        Ok(())
    }
}

#[cfg(test)]
#[path = "serial_tests.rs"]
mod tests;
