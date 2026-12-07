// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch
// Portions from snes_spc 0.9.0 SPC_DSP.cpp, Copyright (C) 2007 Shay Green,
// LGPL-2.1-or-later, used under GPL-2.0 by LGPL-2.1 section 3; translated
// to Rust and modified. See THIRD_PARTY_LICENSES.md.

//! The SNES **S-DSP** — the 8-voice sample/echo synthesizer that turns the
//! SPC700's register writes + APU RAM into a 32 kHz stereo stream.
//!
//! The DSP produces one stereo sample every 32 SPC700 cycles (1.024 MHz ÷ 32 =
//! 32 kHz). Its 128-byte register file (`$00-$7F`) is written through the
//! SPC700's `$F2`/`$F3` port (wired by the SGB APU seam in `slopgb-core`);
//! the DSP shares the SPC700's 64 KB APU RAM for BRR sample data and the echo
//! buffer.
//!
//! The mechanism behind this boundary is defined by the rederivation
//! (`docs/rederivation/snes-audio.md`); every entry point below is
//! `todo!("rederive: snes-audio")` until it lands.

/// The S-DSP's whole state. Defined by the rederivation.
#[derive(Clone, Default)]
pub(crate) struct DspState {}

/// The complete S-DSP: register file, 8 voices, echo unit, and the shared
/// noise/rate state, all inside [`DspState`].
#[derive(Clone)]
pub struct SDsp {
    #[expect(
        dead_code,
        reason = "rederive: snes-audio, read once the entry points are implemented"
    )]
    state: DspState,
}

impl Default for SDsp {
    fn default() -> Self {
        Self::new()
    }
}

impl SDsp {
    /// Power-on state. Called once when the SPC700 plugin builds its chip, and
    /// by `Default`; the caller owns the returned DSP for the plugin's life.
    /// The register file starts in the documented power-on state.
    pub fn new() -> Self {
        todo!("rederive: snes-audio")
    }

    /// The raw 128-byte register file `$00-$7F` as last written. Called by
    /// `build_spc_file` for the `.spc` dump (not [`Self::read`]: the dump wants
    /// the stored bytes, not the live-computed ones). Read-only.
    pub fn regs(&self) -> &[u8; 128] {
        todo!("rederive: snes-audio")
    }

    /// Read a DSP register. `addr` is the raw `$F2` value (bit 7 selects the
    /// read-only mirror, same data). Called by the SPC700 on a `$F3` read; the
    /// SPC700 returns the byte to the program. The live-computed registers
    /// (`ENVX`, `OUTX`, `ENDX`) return the current voice state.
    pub fn read(&self, _addr: u8) -> u8 {
        todo!("rederive: snes-audio")
    }

    /// Write a DSP register. `addr` is the raw `$F2` value; writes with bit 7
    /// set (the read-only mirror) are ignored. Called by the SPC700 on a `$F3`
    /// write, and by tests; register writes with side effects (key-on, ENDX
    /// clear, soft reset) take effect through this call.
    pub fn write(&mut self, _addr: u8, _val: u8) {
        todo!("rederive: snes-audio")
    }

    /// Produce one 32 kHz stereo sample `(left, right)`. Called by the
    /// `slopgb-spc700-plugin` every 32 SPC700 cycles; the caller queues the
    /// pair as audio. Reads BRR data and the sample directory from `ram`, and
    /// reads and writes the echo buffer there.
    pub fn sample(&mut self, _ram: &mut [u8; 0x1_0000]) -> (i16, i16) {
        todo!("rederive: snes-audio")
    }

    /// Write the DSP's portion of the plugin's save-state stream. Called by
    /// `Spc700Cop::save_state` after the SPC700's own state and before the
    /// host-side cycle counter, the DSP divider and the sample counter (all
    /// held outside the DSP). The registers are part of what it carries.
    pub fn write_state(&self, _w: &mut crate::state::Writer) {
        todo!("rederive: snes-audio state")
    }

    /// Read back what [`Self::write_state`] wrote, from the same stream
    /// position (after the SPC700 state, before the host-side counters).
    /// Called by `Spc700Cop::load_state`; a truncated buffer is an `Err`.
    pub fn read_state(
        &mut self,
        _r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::StateError> {
        todo!("rederive: snes-audio state")
    }
}

#[cfg(test)]
#[path = "dsp_tests.rs"]
mod tests;
