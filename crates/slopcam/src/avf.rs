// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! macOS backend: AVFoundation. An `AVCaptureSession` feeds an
//! `AVCaptureVideoDataOutput` set to full-range 4:2:0 biplanar ('420f'),
//! whose delegate copies plane 0 (the luma) into a slot that
//! [`Camera::frame`] waits on.
//!
//! Camera access needs the user's consent: an undecided status is asked for
//! (macOS shows its prompt, attributed to the terminal for an unbundled
//! binary) and the open waits for the answer; a refusal is an error.

use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceInput,
    AVCaptureOutput, AVCaptureSession, AVCaptureSessionPreset640x480, AVCaptureVideoDataOutput,
    AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaTypeVideo,
};
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferGetHeightOfPlane, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidthOfPlane,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVReturnSuccess,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

use crate::{Device, Frame};

/// How long [`Camera::frame`] waits before calling the camera stalled.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The newest frame (or why it could not be read), and its doorbell.
type Shared = (Mutex<Option<Result<Frame, String>>>, Condvar);

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Sink` has no
    // `Drop` impl.
    #[unsafe(super(NSObject))]
    #[name = "SlopcamFrameSink"]
    #[ivars = Arc<Shared>]
    struct Sink;

    // SAFETY: NSObjectProtocol has no extra requirements.
    unsafe impl NSObjectProtocol for Sink {}

    // SAFETY: the method below has the protocol's selector and signature.
    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Sink {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn did_output(&self, _out: &AVCaptureOutput, buf: &CMSampleBuffer, _c: &AVCaptureConnection) {
            let (slot, bell) = &**self.ivars();
            *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(read(buf));
            bell.notify_one();
        }
    }
);

impl Sink {
    fn new(shared: Arc<Shared>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(shared);
        // SAFETY: NSObject's plain `init` on a freshly allocated object.
        unsafe { msg_send![super(this), init] }
    }
}

/// Copy plane 0 of a 4:2:0 biplanar frame ('420f' is asked for in `open`;
/// '420v' has its luma in the same place) as the luma.
fn read(buf: &CMSampleBuffer) -> Result<Frame, String> {
    // SAFETY: `buf` is the live sample buffer of this delegate call.
    let px = unsafe { buf.image_buffer() }.ok_or("frame without pixels")?;
    let format = CVPixelBufferGetPixelFormatType(&px);
    if format != kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
        && format != kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
    {
        return Err("the camera ignored the pixel format".into());
    }
    let flags = CVPixelBufferLockFlags::ReadOnly;
    // SAFETY: `px` is a live pixel buffer; unlocked below.
    if unsafe { CVPixelBufferLockBaseAddress(&px, flags) } != kCVReturnSuccess {
        return Err("could not lock the frame".into());
    }
    let w = CVPixelBufferGetWidthOfPlane(&px, 0);
    let h = CVPixelBufferGetHeightOfPlane(&px, 0);
    let stride = CVPixelBufferGetBytesPerRowOfPlane(&px, 0);
    let base = CVPixelBufferGetBaseAddressOfPlane(&px, 0).cast::<u8>();
    let frame = if base.is_null() {
        None
    } else {
        // SAFETY: while locked, plane 0 is `h` rows of `stride` bytes at `base`.
        let plane = unsafe { std::slice::from_raw_parts(base, stride * h) };
        crate::luma(plane, w, h, stride, 1)
    };
    // SAFETY: pairs the lock above with the same flags; the slice is unused now.
    unsafe { CVPixelBufferUnlockBaseAddress(&px, flags) };
    frame.ok_or_else(|| "unreadable frame".into())
}

fn video() -> Result<&'static NSString, String> {
    // SAFETY: reads an immutable AVFoundation constant.
    unsafe { AVMediaTypeVideo }.ok_or_else(|| "AVFoundation has no video media type".into())
}

pub(crate) fn list() -> Result<Vec<Device>, String> {
    autoreleasepool(|_| {
        let media = video()?;
        // `AVCaptureDeviceDiscoverySession` would need a device-type list
        // whose external-camera entry changed in macOS 14; this call still
        // returns every video device on every version.
        // SAFETY: `media` is AVMediaTypeVideo.
        #[expect(deprecated, reason = "the one device list that spans macOS versions")]
        let devices = unsafe { AVCaptureDevice::devicesWithMediaType(media) };
        Ok(devices
            .iter()
            .map(|d| Device {
                // SAFETY: plain property reads on a live device.
                id: unsafe { d.uniqueID() }.to_string(),
                // SAFETY: as above.
                name: unsafe { d.localizedName() }.to_string(),
            })
            .collect())
    })
}

/// Ask for camera access if undecided (blocking until the user answers);
/// `Ok` once granted.
fn authorize(media: &NSString) -> Result<(), String> {
    // SAFETY: `media` is AVMediaTypeVideo, one of the two types it accepts.
    let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) };
    let granted = if status == AVAuthorizationStatus::NotDetermined {
        let (tx, rx) = mpsc::channel();
        let done = RcBlock::new(move |ok: Bool| {
            let _ = tx.send(ok.as_bool());
        });
        // SAFETY: as above; the block owns its sender and may run on any thread.
        unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &done) };
        rx.recv() == Ok(true)
    } else {
        status == AVAuthorizationStatus::Authorized
    };
    if granted {
        Ok(())
    } else {
        Err("camera access refused (System Settings > Privacy & Security > Camera)".into())
    }
}

pub(crate) struct Camera {
    session: Retained<AVCaptureSession>,
    output: Retained<AVCaptureVideoDataOutput>,
    shared: Arc<Shared>,
}

impl Camera {
    pub(crate) fn open(id: &str) -> Result<Self, String> {
        autoreleasepool(|_| {
            let media = video()?;
            authorize(media)?;
            // SAFETY: a lookup by a plain string.
            let device = unsafe { AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)) }
                .ok_or("the camera is gone")?;
            // SAFETY: `device` is a live capture device.
            let input = unsafe { AVCaptureDeviceInput::deviceInputWithDevice_error(&device) }
                .map_err(|e| e.localizedDescription().to_string())?;
            // SAFETY: plain object creation.
            let (session, output) =
                unsafe { (AVCaptureSession::new(), AVCaptureVideoDataOutput::new()) };
            let shared = Arc::new((Mutex::new(None), Condvar::new()));
            let sink = Sink::new(Arc::clone(&shared));
            let queue = DispatchQueue::new("slopcam", None);
            // SAFETY: reads an immutable CoreVideo constant.
            let key: &NSString = unsafe { kCVPixelBufferPixelFormatTypeKey }.as_ref();
            let format = NSNumber::new_u32(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange);
            let value: &AnyObject = &format;
            let settings = NSDictionary::from_slices(&[key], &[value]);
            // SAFETY: configuring objects this thread just created and owns:
            // the session takes the input and output, the output a settings
            // dictionary of a pixel-format key and an NSNumber, and a serial
            // queue with the delegate (which the output retains).
            unsafe {
                if !session.canAddInput(&input) {
                    return Err("the camera is in use".into());
                }
                session.addInput(&input);
                if session.canSetSessionPreset(AVCaptureSessionPreset640x480) {
                    session.setSessionPreset(AVCaptureSessionPreset640x480);
                }
                output.setVideoSettings(Some(&settings));
                output.setAlwaysDiscardsLateVideoFrames(true);
                output.setSampleBufferDelegate_queue(
                    Some(ProtocolObject::from_ref(&*sink)),
                    Some(&queue),
                );
                if !session.canAddOutput(&output) {
                    return Err("the camera cannot stream video".into());
                }
                session.addOutput(&output);
                session.startRunning();
            }
            Ok(Camera {
                session,
                output,
                shared,
            })
        })
    }

    pub(crate) fn frame(&mut self) -> Result<Frame, String> {
        let (slot, bell) = &*self.shared;
        let guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) = bell
            .wait_timeout_while(guard, TIMEOUT, |s| s.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .take()
            .unwrap_or_else(|| Err(format!("no frame for {} s", TIMEOUT.as_secs())))
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: stopping a session this struct owns; once it returns no
        // more frames arrive, and the delegate is detached.
        unsafe {
            self.session.stopRunning();
            self.output.setSampleBufferDelegate_queue(None, None);
        }
    }
}
