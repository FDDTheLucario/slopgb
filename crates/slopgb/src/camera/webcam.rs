// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Live USB camera capture, on a worker thread so the run loop never blocks
//! on the device: V4L2 via `linuxvideo` on Linux, `slopcam` (Media
//! Foundation / AVFoundation) on Windows and macOS. On Linux the worker
//! negotiates an uncompressed format it can read luma from (GREY, else YUYV;
//! an MJPEG-only camera is refused); `slopcam` hands over luma directly. The
//! worker converts every frame to the sensor image and leaves only the newest
//! in a shared slot for [`Webcam::poll`].

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
use linuxvideo::format::{PixFormat, PixelFormat};
#[cfg(target_os = "linux")]
use linuxvideo::{BufType, CapabilityFlags, Device};

use super::{Gray, SensorImage, to_sensor};

/// What the worker last produced: the newest frame, or why it stopped.
type Slot = Option<Result<SensorImage, String>>;

/// The capture size asked for; the driver picks its nearest. Small enough
/// that converting a frame is cheap, comfortably above the 128×128 sensor.
#[cfg(target_os = "linux")]
const REQUEST: (u32, u32) = (320, 240);

pub(crate) struct Webcam {
    slot: Arc<Mutex<Slot>>,
    stop: Arc<AtomicBool>,
}

impl Webcam {
    /// Spawn the capture worker for `path`; failures arrive through `poll`.
    pub(crate) fn start(path: &Path) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st, path) = (Arc::clone(&slot), Arc::clone(&stop), path.to_path_buf());
        let spawned = std::thread::Builder::new()
            .name("slopgb-webcam".into())
            .spawn(move || {
                if let Err(e) = capture(&path, &s, &st) {
                    *lock(&s) = Some(Err(format!("{}: {e}", path.display())));
                }
            });
        if let Err(e) = spawned {
            *lock(&slot) = Some(Err(format!("camera thread: {e}")));
        }
        Webcam { slot, stop }
    }

    /// The newest frame since the last poll, or the worker's failure.
    pub(crate) fn poll(&self) -> Option<Result<SensorImage, String>> {
        lock(&self.slot).take()
    }
}

impl Drop for Webcam {
    /// Detach: the worker sees the flag after its current frame and closes
    /// the device. Not joined, so dropping never blocks the run loop.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// A poisoned slot only means the worker panicked mid-store; the data is
/// still a whole `Option`, so keep using it.
fn lock(slot: &Mutex<Slot>) -> std::sync::MutexGuard<'_, Slot> {
    slot.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(target_os = "linux")]
fn capture(path: &Path, slot: &Mutex<Slot>, stop: &AtomicBool) -> Result<(), String> {
    let dev = Device::open(path).map_err(|e| e.to_string())?;
    let offered: Vec<PixelFormat> = dev
        .formats(BufType::VIDEO_CAPTURE)
        .filter_map(Result::ok)
        .map(|f| f.pixel_format())
        .collect();
    let grey = PixelFormat::from_fourcc(*b"GREY");
    let (format, step) = [(grey, 1), (PixelFormat::YUYV, 2)]
        .into_iter()
        .find(|(f, _)| offered.contains(f))
        .ok_or_else(|| format!("no uncompressed format (offers {})", fourccs(&offered)))?;
    let cap = dev
        .video_capture(PixFormat::new(REQUEST.0, REQUEST.1, format))
        .map_err(|e| e.to_string())?;
    let fmt = cap.format();
    if fmt.pixel_format() != format {
        return Err(format!(
            "driver switched to {}",
            fourccs(&[fmt.pixel_format()])
        ));
    }
    let (w, h, stride) = (
        fmt.width() as usize,
        fmt.height() as usize,
        fmt.bytes_per_line() as usize,
    );
    let mut stream = cap.into_stream().map_err(|e| e.to_string())?;
    while !stop.load(Ordering::Relaxed) {
        let frame = stream
            .dequeue(|buf| Ok(y_plane(&buf, w, h, stride, step)))
            .map_err(|e| e.to_string())?;
        if let Some(g) = frame {
            *lock(slot) = Some(Ok(to_sensor(&g)));
        }
    }
    Ok(())
}

/// The Y (luma) plane of a packed frame: one sample every `step` bytes
/// (YUYV = 2, GREY = 1), rows `stride` bytes apart. `None` when `buf` is too
/// short for the stated size.
#[cfg(target_os = "linux")]
pub(crate) fn y_plane(buf: &[u8], w: usize, h: usize, stride: usize, step: usize) -> Option<Gray> {
    if h > 0 && buf.len() < (h - 1) * stride + w * step {
        return None;
    }
    let px = (0..h)
        .flat_map(|y| (0..w).map(move |x| buf[y * stride + x * step]))
        .collect();
    Some(Gray { w, h, px })
}

#[cfg(target_os = "linux")]
fn fourccs(formats: &[PixelFormat]) -> String {
    let names: Vec<String> = formats
        .iter()
        .map(|f| String::from_utf8_lossy(&f.as_fourcc()).into_owned())
        .collect();
    if names.is_empty() {
        "none".into()
    } else {
        names.join(", ")
    }
}

/// `/dev/video*` nodes that can capture video, sorted, each with its menu
/// label `card (node)`.
#[cfg(target_os = "linux")]
pub(crate) fn list() -> Vec<(PathBuf, String)> {
    let Ok(devices) = linuxvideo::list() else {
        return Vec::new();
    };
    let mut found: Vec<(PathBuf, String)> = devices
        .filter_map(Result::ok)
        .filter_map(|d| {
            let path = d.path().ok()?;
            let caps = d.capabilities().ok()?;
            let video = path.to_str()?.starts_with("/dev/video");
            (video
                && caps
                    .device_capabilities()
                    .contains(CapabilityFlags::VIDEO_CAPTURE))
            .then(|| {
                let label = format!("{} ({})", caps.card(), path.display());
                (path, label)
            })
        })
        .collect();
    found.sort();
    found
}

/// `id` is a `slopcam` device id (or name), carried in the path type the
/// Linux node uses.
#[cfg(not(target_os = "linux"))]
fn capture(id: &Path, slot: &Mutex<Slot>, stop: &AtomicBool) -> Result<(), String> {
    let mut cam = slopcam::Camera::open(&id.to_string_lossy())?;
    while !stop.load(Ordering::Relaxed) {
        let f = cam.frame()?;
        let g = Gray {
            w: f.width,
            h: f.height,
            px: f.luma,
        };
        *lock(slot) = Some(Ok(to_sensor(&g)));
    }
    Ok(())
}

/// The OS's cameras in its order, labelled by name alone: the id (a Media
/// Foundation symbolic link, an AVFoundation unique ID) means nothing to
/// people. A failed query lists none.
#[cfg(not(target_os = "linux"))]
pub(crate) fn list() -> Vec<(PathBuf, String)> {
    slopcam::list()
        .unwrap_or_default()
        .into_iter()
        .map(|d| (PathBuf::from(d.id), d.name))
        .collect()
}
