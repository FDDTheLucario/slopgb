// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Game Boy Camera input on [`GameBoy`]: the sensor image is external input
//! like the joypad, set by the frontend. Inert on every other cart, so
//! non-camera output stays byte-identical (the golden-safe law).

use super::*;

impl GameBoy {
    /// True when the loaded cart is a Game Boy Camera (type 0xFC).
    #[must_use]
    pub fn has_camera(&self) -> bool {
        self.bus.cartridge().has_camera()
    }

    /// Set what the camera sensor sees: 8-bit luminance (0 = black),
    /// row-major [`CAMERA_SENSOR_W`]×[`CAMERA_SENSOR_H`]. The controller
    /// keeps the middle 112 rows. The next capture trigger takes it; with
    /// none set the sensor sees a flat mid-grey field. No-op on other carts.
    pub fn set_camera_image(&mut self, image: &[u8; CAMERA_SENSOR_W * CAMERA_SENSOR_H]) {
        self.bus.cartridge_mut().set_camera_image(image);
    }
}
