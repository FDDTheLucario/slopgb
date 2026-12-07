// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! APU save state (see `crate::state`). The output-stage config
//! (cycles_per_sample / max_samples) is NOT serialized: it is re-derived from
//! the live sample rate, so a state loads at the host's current rate.

use super::*;
use crate::state::{Reader, StateError};

impl Apu {
    /// The channel and sequencer portion of the stream. Written right after
    /// the machine's `cgb` flag and before the output stage's `sample_frac`
    /// (the resampler sums and the high-pass capacitor follow). Carries the
    /// outside fields `ch3` (`Wave::write_state`), `nr50`, `nr51` and
    /// `mute_mask` alongside the removed mechanism's own state.
    fn write_channel_state(&self, _w: &mut crate::state::Writer) {
        todo!("rederive: apu state")
    }

    /// Reads what [`Self::write_channel_state`] wrote, for every stream
    /// version the loader accepts; fields a version lacks keep a fresh
    /// machine's values.
    fn read_channel_state(
        &mut self,
        _r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        todo!("rederive: apu state")
    }

    pub(crate) fn write_state(&self, w: &mut crate::state::Writer) {
        w.bool(self.cgb);
        self.write_channel_state(w);
        w.u64(self.sample_frac.to_bits());
        w.u32(self.sum_l.to_bits());
        w.u32(self.sum_r.to_bits());
        w.u32(self.sum_count);
        w.u32(self.hp_charge.to_bits());
        w.u32(self.hp_cap_l.to_bits());
        w.u32(self.hp_cap_r.to_bits());
        // `samples`/`raw_samples` are the drained-per-frame OUTPUT queues, not
        // emulation state — a save must not carry them (raw_samples alone caps
        // at ~2 frames ≈ 1 MB of transient audio). Reset empty on load; the
        // stream resumes fresh, an imperceptible gap. (cf. `cycles_per_sample`,
        // also re-derived not serialized.)
    }

    pub(crate) fn read_state(
        &mut self,
        r: &mut crate::state::Reader<'_>,
    ) -> Result<(), crate::state::StateError> {
        self.cgb = r.bool()?;
        self.read_channel_state(r)?;
        self.sample_frac = f64::from_bits(r.u64()?);
        self.sum_l = f32::from_bits(r.u32()?);
        self.sum_r = f32::from_bits(r.u32()?);
        self.sum_count = r.u32()?;
        self.hp_charge = f32::from_bits(r.u32()?);
        self.hp_cap_l = f32::from_bits(r.u32()?);
        self.hp_cap_r = f32::from_bits(r.u32()?);
        if r.version() <= 2 {
            skip_output_queues(r)?;
        }
        // Output queues are not serialized (see `write_state`) — start fresh.
        self.samples.clear();
        self.raw_samples.clear();
        Ok(())
    }
}

/// v1 and v2 ended the APU with its two output queues: each a `u32` count,
/// then that many stereo `f32` pairs.
pub(super) fn skip_output_queues(r: &mut Reader<'_>) -> Result<(), StateError> {
    for _ in 0..2 {
        let pairs = r.u32()? as usize;
        r.skip(pairs.saturating_mul(8))?;
    }
    Ok(())
}
