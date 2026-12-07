// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Minimal live camera capture: list the cameras, open one, read its frames
//! as 8-bit luma. Media Foundation (`IMFSourceReader`) on Windows,
//! AVFoundation (`AVCaptureSession`) on macOS; any other platform lists no
//! cameras. The API is safe; the FFI `unsafe` lives only in the backend
//! modules `mf` and `avf`.

#![deny(unsafe_code)]

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod avf;
#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod mf;

#[cfg(target_os = "macos")]
use avf as backend;
#[cfg(target_os = "windows")]
use mf as backend;

/// No camera API on this platform: nothing to list, nothing to open.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod backend {
    use super::Frame;

    pub(crate) struct Camera;

    impl Camera {
        pub(crate) fn open(_id: &str) -> Result<Self, String> {
            Err("no camera backend on this platform".into())
        }

        pub(crate) fn frame(&mut self) -> Result<Frame, String> {
            Err("no camera backend on this platform".into())
        }
    }

    pub(crate) fn list() -> Result<Vec<super::Device>, String> {
        Ok(Vec::new())
    }
}

/// A camera the OS reports. `id` reopens it (the Media Foundation symbolic
/// link, or the AVFoundation unique ID); `name` is for people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// One frame as 8-bit luma (0 = black), row-major, `width * height` bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub luma: Vec<u8>,
}

/// The cameras present now, in the OS's order.
pub fn list() -> Result<Vec<Device>, String> {
    backend::list()
}

/// An open camera, streaming until dropped. Open and read it on one thread
/// (it holds COM / Objective-C objects, so it is not `Send`).
pub struct Camera(backend::Camera);

impl Camera {
    /// Open the camera whose [`Device::id`], else whose [`Device::name`], is
    /// `wanted`, and start streaming. Missing, busy and refused-permission
    /// cameras are errors.
    pub fn open(wanted: &str) -> Result<Self, String> {
        let devices = list()?;
        let dev = pick(&devices, wanted).ok_or("no such camera")?;
        backend::Camera::open(&dev.id).map(Camera)
    }

    /// Wait for the next frame. An unplugged or stalled camera is an error.
    pub fn frame(&mut self) -> Result<Frame, String> {
        self.0.frame()
    }
}

/// The device `wanted` names: an exact id first, then an exact name.
fn pick<'a>(devices: &'a [Device], wanted: &str) -> Option<&'a Device> {
    devices
        .iter()
        .find(|d| d.id == wanted)
        .or_else(|| devices.iter().find(|d| d.name == wanted))
}

/// The luma of a `w`×`h` frame whose luma samples sit `step` bytes apart in
/// rows `stride` bytes apart: NV12 and 4:2:0 biplanar plane 0 have step 1,
/// packed YUY2 step 2. `None` when `buf` is too short for that.
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos")),
    allow(dead_code, reason = "only the Windows and macOS backends read frames")
)]
fn luma(buf: &[u8], w: usize, h: usize, stride: usize, step: usize) -> Option<Frame> {
    if h > 0 && buf.len() < (h - 1) * stride + w * step {
        return None;
    }
    let luma = (0..h)
        .flat_map(|y| (0..w).map(move |x| buf[y * stride + x * step]))
        .collect();
    Some(Frame {
        width: w,
        height: h,
        luma,
    })
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
