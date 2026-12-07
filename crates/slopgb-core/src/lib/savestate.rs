// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Save states on [`GameBoy`]: bgb's File → Save state / Load state, the
//! quick-save rewind ring and the crash-recovery sidecar all go through here.
//!
//! Every version since v1 loads. A component reads a field only when the
//! stream's version has it (`if r.version() >= N`); before an older stream is
//! read the machine takes a freshly built machine's state, so whatever the
//! stream lacks keeps that value. The per-version layout history is in
//! `docs/ui-state/save-states-and-link.md` § Format versions.
//!
//! Live-debugger/UI only, never on a golden/test path, so golden-safe.

use super::*;

/// The format version of a save state's bytes, read from its header.
fn version_of(bytes: &[u8]) -> Option<u16> {
    match bytes {
        [m0, m1, m2, m3, v0, v1, ..] if [*m0, *m1, *m2, *m3] == *STATE_MAGIC => {
            Some(u16::from_le_bytes([*v0, *v1]))
        }
        _ => None,
    }
}

impl GameBoy {
    /// Serialize the whole machine to bytes (bgb's File → Save state). A
    /// magic + version + ROM-fingerprint header precedes the volatile state
    /// (CPU + all peripherals). ROM bytes are *not* included — a state restores
    /// into a machine already built from the same ROM. `&self`/read-only, so it
    /// is golden-safe (never reached on a golden/test path).
    #[must_use]
    pub fn save_state(&self) -> Vec<u8> {
        let mut w = state::Writer::new();
        w.bytes(STATE_MAGIC);
        w.u16(STATE_VERSION);
        let id = self.bus.cartridge().rom_id();
        w.u32(id.len() as u32);
        w.bytes(&id);
        // Is-SGB-model flag: the ROM header pins the ROM but not the model, yet
        // the same ROM runs as SGB (whose PPU carries the SGB view) or DMG/CGB.
        // Record it so `load_state` can reject a cross-model load.
        w.bool(self.model().is_sgb());
        self.cpu.write_state(&mut w);
        self.bus.write_state(&mut w);
        // The installed SNES coprocessor's own state, appended only when the
        // slot is filled — so `Dmg`/`Cgb` (and a pluginless SGB) states carry
        // no tail at all. Its length is the coprocessor's business, so the
        // reader can only consume it with the same kind of coprocessor
        // installed; the flag lets a mismatch be rejected instead of misparsed.
        w.bool(self.sgb_apu.is_some());
        if let Some(apu) = &self.sgb_apu {
            apu.write_state(&mut w);
        }
        w.into_vec()
    }

    /// The version a save state was written in, when it is older than the one
    /// this build writes: [`Self::load_state`] migrates it. `None` for a
    /// current state or bytes that are not a save state.
    #[must_use]
    pub fn state_migrated_from(bytes: &[u8]) -> Option<u16> {
        version_of(bytes).filter(|v| (1..STATE_VERSION).contains(v))
    }

    /// Restore a machine from [`Self::save_state`] bytes of this or any older
    /// version (bgb's File → Load state). Validates the magic/version/ROM
    /// fingerprint against the *loaded* ROM, then restores the volatile state.
    /// The debugger state (breakpoints, watchpoints, profiler, exception mask)
    /// is left untouched. Live-debugger/UI only.
    ///
    /// **Atomic for the Game Boy itself**: CPU + bus land in a scratch machine
    /// that only replaces `self` on full success, so any error leaves them
    /// unchanged. The installed SGB coprocessor (if any) is *moved* into that
    /// scratch machine rather than cloned — [`sgb::AudioCoprocessor::clone_box`]
    /// re-instantiates a plugin-backed coprocessor's wasm, and the tail read
    /// below overwrites the chips' state anyway, so the rebuild was pure waste on
    /// a path the player rewind runs once per rewound frame. What that costs: a
    /// state whose coprocessor tail is truncated leaves those chips part-restored
    /// (the tail is read last, after the Game Boy side is already safely parsed),
    /// and the next successful load overwrites them wholesale.
    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), StateError> {
        let mut restored = self.scratch();
        let mut result = restored.load_state_into(bytes, false);
        // v2 shipped twice: the BGB-UI line wrote it on v1's layout (only the
        // ROM key changed), the merged core on its own. Neither parses as the
        // other, so a v2 that fails is tried as v1's layout.
        if result.is_err() && version_of(bytes) == Some(2) {
            self.sgb_apu = restored.sgb_apu.take();
            restored = self.scratch();
            result = restored.load_state_into(bytes, true);
        }
        match result {
            Ok(()) => {
                *self = restored;
                Ok(())
            }
            Err(e) => {
                self.sgb_apu = restored.sgb_apu.take();
                Err(e)
            }
        }
    }

    /// A clone to load into, with the coprocessor moved over, not cloned.
    fn scratch(&mut self) -> Self {
        let apu = self.sgb_apu.take();
        let mut scratch = self.clone();
        scratch.sgb_apu = apu;
        scratch
    }

    fn load_state_into(&mut self, bytes: &[u8], v1_layout: bool) -> Result<(), StateError> {
        let mut r = state::Reader::new(bytes);
        let mut magic = [0u8; 4];
        r.bytes_into(&mut magic)?;
        if &magic != STATE_MAGIC {
            return Err(StateError::BadMagic);
        }
        let version = r.u16()?;
        if version == 0 || version > STATE_VERSION {
            return Err(StateError::BadVersion);
        }
        let id_len = r.u32()? as usize;
        let id = r.bytes_vec(id_len)?;
        let cart = self.bus.cartridge();
        let key = if version == 1 {
            cart.rom_id_v1()
        } else {
            cart.rom_id()
        };
        if id != key {
            return Err(StateError::RomMismatch);
        }
        // Reject a cross-model load before touching state: a DMG/CGB state
        // restored into SGB would silently drop that machine's PPU SGB view
        // (the PPU's own presence flag would clear it), and the reverse would
        // load SGB-only payload into a machine that has none. v7-v9 recorded
        // whether the core's SNES APU was built, which it was on SGB models;
        // v4-v6 states are checked by the PPU's SGB-view flag instead.
        if version >= 7 && r.bool()? != self.model().is_sgb() {
            return Err(StateError::ModelMismatch);
        }
        if version < STATE_VERSION {
            self.install_power_on_state()?;
            r.set_version(if v1_layout { 1 } else { version });
        }
        self.cpu.read_state(&mut r)?;
        self.bus.read_state(&mut r)?;
        if version >= 10 {
            // The SNES-coprocessor tail is only readable by a coprocessor of
            // the same kind: its length is opaque here, so a state whose tail
            // presence disagrees with this machine's slot is rejected, never
            // guessed at.
            let has_tail = r.bool()?;
            match (has_tail, self.sgb_apu.as_mut()) {
                (true, Some(apu)) => apu.read_state(&mut r)?,
                (false, None) => {}
                _ => return Err(StateError::ModelMismatch),
            }
        } else if version >= 4 && self.model().is_sgb() {
            // v4-v9 ended an SGB state with its SNES APU's block (the core's
            // own SPC700 + S-DSP, or from v7 an early plugin pair's), which
            // today's coprocessor cannot read: dropped, and an installed
            // coprocessor keeps running from where it is.
            r.skip(r.remaining())?;
        } else if r.remaining() != 0 {
            // An older state ends where its layout does; anything left over
            // means it was not the layout its version names.
            return Err(StateError::Truncated);
        }
        Ok(())
    }

    /// Give every serialized field the value a machine freshly built on this
    /// cartridge holds (post-boot), keeping everything a state does not carry
    /// (settings, debugger, the coprocessor). An older state is read over it,
    /// so a field that version lacks takes the fresh value.
    fn install_power_on_state(&mut self) -> Result<(), StateError> {
        // No button held through the boot logo, as `Self::new`.
        let fresh = Self::post_boot(self.model(), self.bus.cartridge().clone(), 0);
        let mut w = state::Writer::new();
        fresh.cpu.write_state(&mut w);
        fresh.bus.write_state(&mut w);
        let bytes = w.into_vec();
        let mut r = state::Reader::new(&bytes);
        self.cpu.read_state(&mut r)?;
        self.bus.read_state(&mut r)
    }
}
