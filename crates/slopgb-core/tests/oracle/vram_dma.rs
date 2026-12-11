// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Richard Moch

//! The VRAM DMA fuzz's exempt case (`docs/rederivation/vram-dma.md`
//! §De-bias item 1).

use super::*;

/// The `oracle_fuzz` case exempted by docs/rederivation/vram-dma.md §De-bias
/// item 1: seed 3 on the CGB family. Its FF55 write `$E5` (after FF51-FF52 =
/// `$7EB0`) starts an HBlank transfer that runs on from the cartridge into
/// `8000`, where no device answers the copy's source read. The copy reads
/// the undriven external bus (gbctr §3.1), still holding the last cartridge
/// byte for the first bytes of a block; the oracle reads `$FF`.
pub(super) fn vram_dma_exempt(rom: &Path, model: &str) -> bool {
    rom.file_name().is_some_and(|n| n == "io_seed3.gbc") && CGB_FAMILY.contains(&model)
}

/// Whether `diffs` ([`dump_diffs`] of an `oracle_fuzz` case) is the exempt
/// signature: only `F` lines (the dumped frame's own and the later frames'),
/// each differing in `vram=` or `oam=` alone, and the first in `vram=` (the
/// copied bytes 0-1 of each block read past `7FFF`). `oam=` follows once, from
/// the OAM DMA that ran while such a block was copied and took the same bus
/// byte.
pub(super) fn vram_dma_signature(diffs: &[(String, String)]) -> bool {
    let only_vram_oam = |(a, b): &(String, String)| {
        a.starts_with("F ")
            && b.starts_with("F ")
            && a.split(' ').count() == b.split(' ').count()
            && a.split(' ').zip(b.split(' ')).all(|(x, y)| {
                x == y
                    || (x.starts_with("vram=") && y.starts_with("vram="))
                    || (x.starts_with("oam=") && y.starts_with("oam="))
            })
    };
    diffs.iter().all(only_vram_oam)
        && diffs.first().is_some_and(|(a, b)| {
            a.split(' ')
                .zip(b.split(' '))
                .any(|(x, y)| x.starts_with("vram=") && x != y)
        })
}
