// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The OAM DMA fuzz's exempt case and the shared exempt-case runner
//! (`docs/rederivation/oam-dma.md`).

use super::*;

/// The `oracle_oam_dma_fuzz` case exempted by docs/rederivation/oam-dma.md
/// §De-bias item 7: seed 11 on the CGB family. After an FF46 rewrite moves a
/// running transfer onto `$E0-$FF`, the first read there follows a cartridge
/// `$00`; here it reads the undriven cartridge bus, the oracle `$FF`.
pub(super) fn oam_dma_exempt(rom: &Path, model: &str) -> bool {
    rom.file_name().is_some_and(|n| n == "oamdma_seed11.gbc") && CGB_FAMILY.contains(&model)
}

/// Whether `diffs` ([`dump_diffs`] of an `oracle_oam_dma_fuzz` case) is the
/// exempt signature: one `F` line, the dumped frame's own, whose `oam=` hash
/// is the only field that differs.
pub(super) fn oam_dma_signature(diffs: &[(String, String)]) -> bool {
    let [(a, b)] = diffs else { return false };
    a.starts_with("F ")
        && b.starts_with("F ")
        && a.split(' ').count() == b.split(' ').count()
        && a.split(' ')
            .zip(b.split(' '))
            .all(|(x, y)| x == y || (x.starts_with("oam=") && y.starts_with("oam=")))
}

/// Run an exempt case: it must differ from the oracle only in `signature`'s
/// sense, and must still differ.
pub(super) fn exempt_case(
    rom: &Path,
    model: &str,
    frames: u32,
    signature: fn(&[(String, String)]) -> bool,
) -> Result<(), String> {
    let Err(err) = compare_frames(rom, model, frames) else {
        return Err("exempt but matches the oracle: drop the exemption".to_owned());
    };
    let frame =
        error_frame(&err).ok_or_else(|| format!("exempt, but differs unexpectedly: {err}"))?;
    let diffs = dump_diffs(rom, model, frames, frame)?;
    if signature(&diffs) {
        Ok(())
    } else {
        Err(format!(
            "exempt, but differs beyond its signature ({} lines, first: {:.200?}): {err}",
            diffs.len(),
            diffs.first()
        ))
    }
}
