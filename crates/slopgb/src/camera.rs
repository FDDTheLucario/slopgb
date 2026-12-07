// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Game Boy Camera input: what the cart's sensor sees, chosen from a built-in
//! test pattern, a still image (PGM/PPM/BMP, decoded in [`image`]) or a live
//! USB camera ([`webcam`], `webcam` feature: Linux, Windows, macOS). Every
//! source ends as a 128×128 8-bit luminance frame handed to the core through
//! [`GameBoy::set_camera_image`], at most once per emulated frame and only
//! while a camera cart is loaded. docs/ui-state/camera.md.

use std::path::{Path, PathBuf};

use slopgb_core::{CAMERA_SENSOR_H, CAMERA_SENSOR_W, GameBoy};

use crate::App;

mod image;
pub(crate) use image::decode;

#[cfg(all(
    feature = "webcam",
    any(target_os = "linux", target_os = "windows", target_os = "macos")
))]
#[path = "camera/webcam.rs"]
mod webcam;

/// Stand-in when live capture is not built (the `webcam` feature off, or an
/// OS without a backend): no devices, and selecting one falls back at once.
#[cfg(not(all(
    feature = "webcam",
    any(target_os = "linux", target_os = "windows", target_os = "macos")
)))]
mod webcam {
    use std::path::{Path, PathBuf};

    use super::SensorImage;

    pub(crate) struct Webcam;

    impl Webcam {
        pub(crate) fn start(_path: &Path) -> Self {
            Webcam
        }

        pub(crate) fn poll(&self) -> Option<Result<SensorImage, String>> {
            Some(Err(
                "live camera input is not built in (`webcam` feature)".into()
            ))
        }
    }

    pub(crate) fn list() -> Vec<(PathBuf, String)> {
        Vec::new()
    }
}

/// Whether live USB capture is built in (the `webcam` feature, on Linux,
/// Windows or macOS).
pub(crate) const LIVE: bool = cfg!(all(
    feature = "webcam",
    any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos"
    )
));

pub(crate) const SENSOR_PIXELS: usize = CAMERA_SENSOR_W * CAMERA_SENSOR_H;
/// One sensor frame: row-major 8-bit luminance, 0 = black.
pub(crate) type SensorImage = Box<[u8; SENSOR_PIXELS]>;

/// A decoded greyscale picture at its own size.
#[derive(Debug)]
pub(crate) struct Gray {
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) px: Vec<u8>,
}

/// RGB to the sensor's luminance, weighted `(2R + 5G + B) / 8` as AntonioND's
/// Game Boy Camera notes (§4) suggest for feeding a webcam image.
pub(crate) fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((2 * u32::from(r) + 5 * u32::from(g) + u32::from(b)) / 8) as u8
}

/// Fit any picture to the sensor: crop the centred square (the sensor is
/// square), then area-average it down (or repeat pixels up) to 128×128.
pub(crate) fn to_sensor(g: &Gray) -> SensorImage {
    let mut out: SensorImage = Box::new([0x80; SENSOR_PIXELS]);
    let side = g.w.min(g.h);
    if side == 0 {
        return out;
    }
    let (x0, y0) = ((g.w - side) / 2, (g.h - side) / 2);
    let span = |o: usize| {
        let a = o * side / CAMERA_SENSOR_W;
        (a, ((o + 1) * side / CAMERA_SENSOR_W).max(a + 1))
    };
    for oy in 0..CAMERA_SENSOR_H {
        let (ya, yb) = span(oy);
        for ox in 0..CAMERA_SENSOR_W {
            let (xa, xb) = span(ox);
            let mut sum = 0u32;
            for y in ya..yb {
                let row = (y0 + y) * g.w + x0;
                sum += g.px[row + xa..row + xb]
                    .iter()
                    .map(|&v| u32::from(v))
                    .sum::<u32>();
            }
            out[oy * CAMERA_SENSOR_W + ox] = (sum / ((yb - ya) * (xb - xa)) as u32) as u8;
        }
    }
    out
}

/// The built-in source: a left-to-right ramp through every level above four
/// bars (black, dark, light, white), each holding a square of the opposite
/// level for hard edges. Both bands sit inside the 112 rows the camera keeps.
pub(crate) fn test_pattern() -> SensorImage {
    let mut img: SensorImage = Box::new([0; SENSOR_PIXELS]);
    for (i, p) in img.iter_mut().enumerate() {
        let (x, y) = (i % CAMERA_SENSOR_W, i / CAMERA_SENSOR_W);
        *p = if y < 64 {
            (x * 255 / (CAMERA_SENSOR_W - 1)) as u8
        } else {
            let level = (x / 32) as u8 * 0x55;
            let (cx, cy) = (x % 32, y - 64);
            let square = (8..24).contains(&cx) && (20..44).contains(&cy);
            if square { 0xFF - level } else { level }
        };
    }
    img
}

/// Where the sensor image comes from (persisted as `[camera] source`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    TestPattern,
    Image(PathBuf),
    Device(PathBuf),
}

impl Source {
    /// Parse a settings value: `pattern`, `image:<path>` or `device:<path>`.
    pub(crate) fn parse(s: &str) -> Option<Self> {
        if s == "pattern" {
            return Some(Source::TestPattern);
        }
        if let Some(p) = s.strip_prefix("image:") {
            return Some(Source::Image(PathBuf::from(p)));
        }
        s.strip_prefix("device:")
            .map(|p| Source::Device(PathBuf::from(p)))
    }

    pub(crate) fn to_setting(&self) -> String {
        match self {
            Source::TestPattern => "pattern".into(),
            Source::Image(p) => format!("image:{}", p.display()),
            Source::Device(p) => format!("device:{}", p.display()),
        }
    }

    fn label(&self) -> String {
        match self {
            Source::TestPattern => "the test pattern".into(),
            Source::Image(p) | Source::Device(p) => p.display().to_string(),
        }
    }
}

/// The live sensor input: the chosen source, the still frame a failed USB
/// camera falls back to, and the frame the core gets next.
pub(crate) struct CameraInput {
    active: Source,
    /// The fallback: the last still image loaded, else the test pattern.
    still_source: Source,
    still: SensorImage,
    /// What the core is fed: the newest webcam frame, or `still`.
    pub(crate) image: SensorImage,
    /// The capture worker; started only while a camera cart runs.
    webcam: Option<webcam::Webcam>,
    /// `GameBoy::frame_count` at the last push (a reset or ROM load restarts
    /// the count, so the new machine gets the image again).
    last_fed: Option<u64>,
    status: Option<String>,
    /// USB cameras found when the menu last opened: `(id, menu label)`.
    pub(crate) devices: Vec<(PathBuf, String)>,
}

impl Default for CameraInput {
    fn default() -> Self {
        let still = test_pattern();
        CameraInput {
            active: Source::TestPattern,
            still_source: Source::TestPattern,
            image: still.clone(),
            still,
            webcam: None,
            last_fed: None,
            status: None,
            devices: Vec::new(),
        }
    }
}

impl CameraInput {
    /// The startup source: `--camera-image` sets the still (and fallback),
    /// `--camera-device` the live camera; with neither, the persisted choice.
    /// Errors go to stderr (no window yet).
    pub(crate) fn from_startup(
        image: Option<&Path>,
        device: Option<&Path>,
        persisted: Option<&str>,
    ) -> Self {
        let mut cam = CameraInput::default();
        let mut picks: Vec<Source> = Vec::new();
        picks.extend(image.map(|p| Source::Image(p.to_path_buf())));
        picks.extend(device.map(|p| Source::Device(p.to_path_buf())));
        if picks.is_empty() {
            picks.extend(persisted.and_then(Source::parse));
        }
        for src in picks {
            if let Err(e) = cam.select(src) {
                eprintln!("slopgb: camera: {e}");
            }
        }
        cam
    }

    pub(crate) fn active(&self) -> &Source {
        &self.active
    }

    /// Switch source. A still image that fails to load leaves everything as
    /// it was; a USB camera starts on the next feed and reports a failure
    /// asynchronously (see [`Self::fall_back`]).
    pub(crate) fn select(&mut self, src: Source) -> Result<(), String> {
        match &src {
            Source::TestPattern => self.set_still(src.clone(), test_pattern()),
            Source::Image(p) => {
                let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
                let g = decode(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
                self.set_still(src.clone(), to_sensor(&g));
            }
            Source::Device(_) => {}
        }
        self.webcam = None;
        self.active = src;
        Ok(())
    }

    fn set_still(&mut self, src: Source, img: SensorImage) {
        self.still_source = src;
        self.image = img.clone();
        self.still = img;
    }

    /// The USB camera failed (missing, busy, no usable format): drop it and
    /// show the still fallback, leaving a status message for the UI.
    pub(crate) fn fall_back(&mut self, why: &str) {
        self.webcam = None;
        self.active = self.still_source.clone();
        self.image = self.still.clone();
        self.status = Some(format!("{why}; using {}", self.still_source.label()));
    }

    /// Start the worker for a chosen device if needed, and take its newest
    /// frame or failure. Never blocks.
    pub(crate) fn poll_webcam(&mut self) {
        let Source::Device(path) = &self.active else {
            return;
        };
        let cam = self
            .webcam
            .get_or_insert_with(|| webcam::Webcam::start(path));
        match cam.poll() {
            Some(Ok(frame)) => self.image = frame,
            Some(Err(e)) => self.fall_back(&e),
            None => {}
        }
    }

    pub(crate) fn take_status(&mut self) -> Option<String> {
        self.status.take()
    }

    pub(crate) fn refresh_devices(&mut self) {
        self.devices = webcam::list();
    }

    /// Hand the current image to a camera cart, at most once per emulated
    /// frame. Other carts get nothing (golden-safe) and stop any capture
    /// worker, so the USB camera only runs while a camera cart does. Returns
    /// whether it pushed.
    pub(crate) fn feed(&mut self, gb: &mut GameBoy) -> bool {
        if !gb.has_camera() {
            self.webcam = None;
            self.last_fed = None;
            return false;
        }
        self.poll_webcam();
        let frame = gb.frame_count();
        if self.last_fed == Some(frame) {
            return false;
        }
        gb.set_camera_image(&self.image);
        self.last_fed = Some(frame);
        true
    }
}

impl App {
    /// Per wake, before emulating: feed the camera cart and surface any
    /// capture failure.
    pub(crate) fn feed_camera(&mut self) {
        self.camera.feed(&mut self.session.gb);
        if let Some(msg) = self.camera.take_status() {
            self.show_error("Camera", msg);
        }
    }

    /// A source picked from the Camera menu: switch, then persist the choice.
    pub(crate) fn select_camera(&mut self, src: Source) {
        let setting = src.to_setting();
        if let Err(e) = self.camera.select(src) {
            self.show_error("Camera", e);
            return;
        }
        if let Err(e) = crate::settings_file::save_camera(&setting) {
            self.show_error("Camera", format!("choice not saved: {e}"));
        }
    }
}

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;
