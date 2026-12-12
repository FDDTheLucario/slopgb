// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! Debugger/introspection accessors on [`GameBoy`]: memory watchpoints, the
//! exception-break mask, the execution profiler, the FCEUX-style
//! code/data log (CDL), and the WRAM/VRAM bank indicators.
//!
//! A second `impl GameBoy` block, split out of `lib.rs` to keep it under the
//! 1000-line cap. `use super::*` pulls in `GameBoy` and `Watchpoint`; as a
//! child module it reaches `GameBoy`'s private `cpu`/`bus` fields directly.
//!
//! Every accessor here is read-only `&self` introspection or a default-off
//! mutating debug hook (never armed on a golden/test path), so it is
//! golden-safe (the golden-safe law).

use super::*;

impl GameBoy {
    /// Set (replacing any previous) the debugger memory watchpoints the free run
    /// halts on (bgb's "Set watchpoint"). A live-debugger-only control — the list
    /// defaults empty and is never set on a golden/test path, so it is
    /// golden-safe (an empty list is a zero-overhead no-op in the access path).
    pub fn set_watchpoints(&mut self, wps: &[Watchpoint]) {
        self.bus.set_watchpoints(wps);
    }

    /// Set the debugger exception-break mask (bgb's Options → Exceptions): the
    /// free run halts when an armed `EXC_*` condition occurs. `0` (the default)
    /// disarms every check, so it is golden-safe (never set on a golden/test
    /// path; an unset mask is a zero-overhead no-op in the exec/access paths).
    pub fn set_exceptions(&mut self, mask: u16) {
        self.bus.set_exceptions(mask);
    }

    /// The current exception-break mask (`0` when no exception is armed).
    #[must_use]
    pub fn exceptions(&self) -> u16 {
        self.bus.exceptions()
    }

    /// Drop any pending watchpoint / exception-break / profiler-break hit without
    /// halting. The frontend calls this when the debugger *opens* (an armed wake
    /// begins): watchpoints and the exception mask stay armed even while the
    /// debugger is closed, so `check_access` keeps recording hits that the plain
    /// `run_frame` path never consumes — opening would otherwise replay a stale,
    /// wrongly-timed hit as a spurious halt. Golden-safe: it only `take`s the
    /// debug `Option` fields (the same accessors `run_frame_until_breakpoint`
    /// uses), advancing no cycle and touching no emulated state.
    pub fn clear_debug_hits(&mut self) {
        self.bus.take_watch_hit();
        self.bus.take_exc_hit();
        self.bus.take_prof_break_hit();
    }

    /// Enable/disable the execution profiler (bgb's "logging mode"/"stop"): a
    /// per-PC instruction tally. Off by default and never set on a golden/test
    /// path, so it is golden-safe (an unset tally is a zero-overhead no-op in
    /// the CPU fetch path).
    pub fn set_profiling(&mut self, on: bool) {
        self.bus.set_profiling(on);
    }

    /// Zero the profiler tally without disabling logging (bgb's "clear buffer").
    pub fn clear_profile(&mut self) {
        self.bus.clear_profile();
    }

    /// Enable/disable the FCEUX-style code/data log (CDL): per-CPU-address R/W/X
    /// access flags. Off by default and never set on a golden/test path, so it is
    /// golden-safe (a `None` log is a zero-overhead no-op in every access hook).
    pub fn set_cdl(&mut self, on: bool) {
        self.bus.set_cdl(on);
    }

    /// The CDL access flags at `addr` (R=1, W=2, X=4), 0 when off/unvisited.
    #[must_use]
    pub fn cdl_flag(&self, addr: u16) -> u8 {
        self.bus.cdl_flag(addr)
    }

    /// The CDL access flags at an **explicit** bank of the banked regions
    /// (ROMX / VRAM / WRAMX); elsewhere `bank` is ignored (== [`Self::cdl_flag`]).
    /// For the MCP/debug `cdl` tool. Read-only, golden-safe.
    #[must_use]
    pub fn cdl_flag_banked(&self, bank: u16, addr: u16) -> u8 {
        self.bus.cdl_flag_banked(bank, addr)
    }

    /// The whole CDL flag buffer (for a save), or `None` when the log is off.
    #[must_use]
    pub fn cdl_flags(&self) -> Option<&[u8]> {
        self.bus.cdl_flags()
    }

    /// Every continuous span of logged (non-`.`) CPU addresses, one
    /// [`CdlRange`](crate::CdlRange) per span (bank-tagged for the banked
    /// regions). Empty when the log is off. For the MCP/debug `cdl-ranges` tool.
    /// Read-only, golden-safe.
    #[must_use]
    pub fn cdl_logged_ranges(&self) -> Vec<crate::CdlRange> {
        self.bus.cdl_logged_ranges()
    }

    /// Zero the CDL flags without disabling logging.
    pub fn cdl_clear(&mut self) {
        self.bus.cdl_clear();
    }

    /// Load a physical CDL flag buffer (a decoded `.cdl` file), enabling the
    /// log. Returns false (leaving the log unchanged) if the buffer's length
    /// doesn't match this machine's layout — a `.cdl` from another ROM/RAM
    /// configuration.
    #[must_use]
    pub fn load_cdl(&mut self, flags: &[u8]) -> bool {
        self.bus.load_cdl(flags)
    }

    /// The live WRAM bank at `0xD000-0xDFFF` (CGB SVBK, 1 on DMG), for the
    /// memory-viewer bank indicator.
    #[must_use]
    pub fn wram_bank(&self) -> usize {
        self.bus.wram_bank()
    }

    /// The live VRAM bank (CGB VBK, 0 on DMG), for the viewer bank indicator.
    #[must_use]
    pub fn vram_bank(&self) -> usize {
        self.bus.vram_bank()
    }

    /// Arm/disarm profiler "break mode": the free run halts the first time each
    /// address executes (bgb's coverage break). Only meaningful with profiling
    /// on; live-debugger-only, golden-safe.
    pub fn set_profile_break(&mut self, on: bool) {
        self.bus.set_profile_break(on);
    }

    /// Whether profiler break mode is armed.
    #[must_use]
    pub fn profile_break(&self) -> bool {
        self.bus.profile_break()
    }

    /// Whether the execution profiler is currently logging.
    #[must_use]
    pub fn profiling(&self) -> bool {
        self.bus.profiling()
    }

    /// Times the instruction at `pc` has executed since the last clear (0 if
    /// unseen or profiling is off).
    #[must_use]
    pub fn profile_count(&self, pc: u16) -> u64 {
        self.bus.profile_count(pc)
    }

    /// Distinct instruction addresses the profiler has seen since the last clear
    /// (bgb's "N addresses seen").
    #[must_use]
    pub fn profile_seen(&self) -> usize {
        self.bus.profile_seen()
    }

    /// Arm (`Some(addrs)`) or disarm (`None`) the per-M-cycle trace. Armed,
    /// every M-cycle appends `addrs.len() + 4` bytes once the rest of the
    /// machine has advanced through it: each address in `addrs` read through
    /// [`Self::debug_read`], then the CPU's access that cycle as kind (0 none,
    /// 1 read, 2 write), address low byte, high byte, and the value moved.
    /// Off by default and never armed on a golden/test path; an unarmed trace
    /// is a no-op, so it is golden-safe.
    pub fn set_mcycle_trace(&mut self, addrs: Option<Vec<u16>>) {
        self.bus.set_mcycle_trace(addrs);
    }

    /// The per-M-cycle records taken since the last call (empty when off).
    pub fn take_mcycle_trace(&mut self) -> Vec<u8> {
        self.bus.take_mcycle_trace()
    }

    /// The CPU's sleep state as `(halted, stopped)`.
    #[must_use]
    pub fn cpu_sleep(&self) -> (bool, bool) {
        self.cpu.sleep()
    }

    /// Whether a window started on the PPU's current line, its first tile
    /// fetch stalling the pixel counter. Read-only; the oracle differential
    /// uses it to place a window line's mode-0 rise.
    #[must_use]
    pub fn ppu_window_started(&self) -> bool {
        self.bus.ppu().window_started()
    }

    /// Whether an object fetch started on the PPU's current line (an aborted
    /// one included). Read-only; the oracle differential uses it to place the
    /// lines where the oracle's mode-0 rise leads this tree's by a dot
    /// (`tests/oracle/object_lead.rs`).
    #[must_use]
    pub fn ppu_object_fetched(&self) -> bool {
        self.bus.ppu().object_fetched()
    }
}
