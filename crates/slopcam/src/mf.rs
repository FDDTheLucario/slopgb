// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Windows backend: Media Foundation. Lists the video-capture sources
//! (`MFEnumDeviceSources`) and reads one through a synchronous
//! `IMFSourceReader` set to NV12 (else YUY2); advanced video processing
//! decodes and converts whatever the camera sends, MJPEG included.
//!
//! The three Media Foundation DLLs are loaded from System32 at first use
//! instead of imported, so the program still starts where they are missing
//! (Windows N without the Media Feature Pack, Server Core) and only the
//! camera reports it.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;

use windows::Win32::Foundation::{HMODULE, RPC_E_CHANGED_MODE};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSample, IMFSourceReader,
    MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READERF_ERROR, MF_VERSION, MFMediaType_Video, MFSTARTUP_FULL, MFVideoFormat_NV12,
    MFVideoFormat_YUY2,
};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, HRESULT, HSTRING, Interface, PCSTR, PCWSTR, PWSTR, s, w};

use crate::{Device, Frame};

/// `MF_SOURCE_READER_FIRST_VIDEO_STREAM` as the stream index the reader takes.
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0.cast_unsigned();

type Out = *mut *mut c_void;

/// The flat Media Foundation calls, typed as the Windows SDK declares them
/// (mfapi.h, mfidl.h, mfreadwrite.h), COM pointers as raw `*mut c_void`.
struct Api {
    startup: unsafe extern "system" fn(u32, u32) -> HRESULT,
    shutdown: unsafe extern "system" fn() -> HRESULT,
    create_attributes: unsafe extern "system" fn(Out, u32) -> HRESULT,
    create_media_type: unsafe extern "system" fn(Out) -> HRESULT,
    enum_device_sources: unsafe extern "system" fn(*mut c_void, *mut Out, *mut u32) -> HRESULT,
    create_device_source: unsafe extern "system" fn(*mut c_void, Out) -> HRESULT,
    create_source_reader: unsafe extern "system" fn(*mut c_void, *mut c_void, Out) -> HRESULT,
}

fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(load).as_ref().map_err(Clone::clone)
}

fn load() -> Result<Api, String> {
    let plat = library(w!("mfplat.dll"))?;
    let mf = library(w!("mf.dll"))?;
    let rw = library(w!("mfreadwrite.dll"))?;
    // SAFETY: each field's type is that function's SDK prototype.
    unsafe {
        Ok(Api {
            startup: symbol(plat, s!("MFStartup"))?,
            shutdown: symbol(plat, s!("MFShutdown"))?,
            create_attributes: symbol(plat, s!("MFCreateAttributes"))?,
            create_media_type: symbol(plat, s!("MFCreateMediaType"))?,
            enum_device_sources: symbol(mf, s!("MFEnumDeviceSources"))?,
            create_device_source: symbol(mf, s!("MFCreateDeviceSource"))?,
            create_source_reader: symbol(rw, s!("MFCreateSourceReaderFromMediaSource"))?,
        })
    }
}

/// Load a system DLL, from System32 only (never a planted copy beside the
/// program). It is never freed: the functions above point into it.
fn library(name: PCWSTR) -> Result<HMODULE, String> {
    // SAFETY: `name` is a NUL-terminated literal from `w!`.
    unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.map_err(|e| {
        // SAFETY: as above.
        let dll = unsafe { name.to_string() }.unwrap_or_default();
        format!("Media Foundation is not installed ({dll}: {e})")
    })
}

/// # Safety
/// `F` must be the `extern "system"` fn-pointer type of `name`'s prototype.
unsafe fn symbol<F: Copy>(lib: HMODULE, name: PCSTR) -> Result<F, String> {
    // SAFETY: `lib` stays loaded; `name` is a NUL-terminated literal from `s!`.
    let Some(f) = (unsafe { GetProcAddress(lib, name) }) else {
        // SAFETY: as above.
        return Err(format!("missing {}", unsafe { name.display() }));
    };
    assert_eq!(size_of::<F>(), size_of_val(&f), "F must be a fn pointer");
    // SAFETY: both are fn pointers of one size, and the caller vouches for
    // the prototype.
    Ok(unsafe { std::mem::transmute_copy(&f) })
}

/// The system's message for `e`, with its HRESULT (just the code when the
/// system has no text, as for many `MF_E_*` codes).
fn err(e: windows::core::Error) -> String {
    e.to_string()
}

/// Run a creator that writes one new COM pointer, and own it as `T`.
fn create<T: Interface>(call: impl FnOnce(Out) -> HRESULT) -> Result<T, String> {
    let mut raw = null_mut();
    call(&mut raw).ok().map_err(err)?;
    if raw.is_null() {
        return Err("Media Foundation returned no object".into());
    }
    // SAFETY: on success the creator handed over one reference to a `T`.
    Ok(unsafe { T::from_raw(raw) })
}

/// COM and Media Foundation started on this thread, stopped again on drop.
/// Declared last in any struct holding MF objects, so it drops after them.
struct Started {
    api: &'static Api,
    com: bool,
    mf: bool,
}

impl Started {
    fn new() -> Result<Self, String> {
        let api = api()?;
        // SAFETY: initialises COM on this thread; a success is undone in drop.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // A UI thread may already run single-threaded COM; MF works there too.
        if hr.is_err() && hr != RPC_E_CHANGED_MODE {
            return Err(err(hr.into()));
        }
        let mut started = Started {
            api,
            com: hr.is_ok(),
            mf: false,
        };
        // SAFETY: MFStartup is reference-counted; a success is undone in drop.
        unsafe { (api.startup)(MF_VERSION, MFSTARTUP_FULL) }
            .ok()
            .map_err(err)?;
        started.mf = true;
        Ok(started)
    }

    fn attributes(&self, count: u32) -> Result<IMFAttributes, String> {
        // SAFETY: MFCreateAttributes with a valid out-pointer.
        create(|p| unsafe { (self.api.create_attributes)(p, count) })
    }

    /// Attributes naming the video-capture device class.
    fn vidcap(&self) -> Result<IMFAttributes, String> {
        let a = self.attributes(2)?;
        // SAFETY: `a` is a live attribute store; both GUIDs are statics.
        unsafe {
            a.SetGUID(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
            )
        }
        .map_err(err)?;
        Ok(a)
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // SAFETY: each call pairs a success in `new`, after the owner's MF
        // objects were released (they drop before this field).
        unsafe {
            if self.mf {
                let _ = (self.api.shutdown)();
            }
            if self.com {
                CoUninitialize();
            }
        }
    }
}

pub(crate) fn list() -> Result<Vec<Device>, String> {
    let started = Started::new()?;
    let attrs = started.vidcap()?;
    let (mut array, mut count): (*mut *mut c_void, u32) = (null_mut(), 0);
    // SAFETY: `attrs` is live and both out-pointers are valid for writes.
    unsafe { (started.api.enum_device_sources)(attrs.as_raw(), &mut array, &mut count) }
        .ok()
        .map_err(err)?;
    if array.is_null() {
        return Ok(Vec::new());
    }
    // SAFETY: on success `array` is a CoTaskMem block of `count` pointers,
    // each one owned IMFActivate reference.
    let raw = unsafe { std::slice::from_raw_parts(array, count as usize) };
    let activates: Vec<IMFActivate> = raw
        .iter()
        .filter(|p| !p.is_null())
        // SAFETY: takes over that reference, released when dropped.
        .map(|&p| unsafe { IMFActivate::from_raw(p) })
        .collect();
    // SAFETY: frees the block itself; its references now live in `activates`.
    unsafe { CoTaskMemFree(Some(array.cast_const().cast())) };
    // A device that cannot name itself is skipped, not the whole list.
    Ok(activates
        .iter()
        .filter_map(|a| {
            Some(Device {
                id: string(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK).ok()?,
                name: string(a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME).ok()?,
            })
        })
        .collect())
}

fn string(a: &IMFActivate, key: &GUID) -> Result<String, String> {
    let (mut p, mut len) = (PWSTR::null(), 0);
    // SAFETY: valid out-pointers; on success `p` is a CoTaskMem string we own.
    unsafe { a.GetAllocatedString(key, &mut p, &mut len) }.map_err(err)?;
    if p.is_null() {
        return Ok(String::new());
    }
    // SAFETY: `p` is a NUL-terminated UTF-16 string, freed right after.
    let text = String::from_utf16_lossy(unsafe { p.as_wide() });
    // SAFETY: as above; `text` is a copy.
    unsafe { CoTaskMemFree(Some(p.0.cast_const().cast())) };
    Ok(text)
}

/// A media source, shut down on drop so the camera is free for others
/// (the reader also does this when released; a second shutdown just fails).
struct Source(IMFMediaSource);

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: shutting down a live source; later calls on it just fail.
        let _ = unsafe { self.0.Shutdown() };
    }
}

pub(crate) struct Camera {
    reader: IMFSourceReader,
    _source: Source,
    /// Bytes between luma samples: NV12 1, YUY2 2.
    step: usize,
    /// Width, height, row stride in bytes.
    geometry: (usize, usize, usize),
    _started: Started,
}

impl Camera {
    pub(crate) fn open(id: &str) -> Result<Self, String> {
        let started = Started::new()?;
        let api = started.api;
        let attrs = started.vidcap()?;
        // SAFETY: `attrs` is live; the key is a static and the value copied.
        unsafe {
            attrs.SetString(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                &HSTRING::from(id),
            )
        }
        .map_err(err)?;
        // SAFETY: MFCreateDeviceSource with live attributes and an out-pointer.
        let source = Source(create(|p| unsafe {
            (api.create_device_source)(attrs.as_raw(), p)
        })?);
        let opts = started.attributes(1)?;
        // SAFETY: `opts` is a live attribute store; the key is a static.
        unsafe { opts.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1) }
            .map_err(err)?;
        // SAFETY: a live source and attributes, and an out-pointer.
        let reader: IMFSourceReader =
            create(|p| unsafe { (api.create_source_reader)(source.0.as_raw(), opts.as_raw(), p) })?;
        let step = configure(api, &reader)?;
        let geometry = geometry(&reader, step)?;
        Ok(Camera {
            reader,
            _source: source,
            step,
            geometry,
            _started: started,
        })
    }

    pub(crate) fn frame(&mut self) -> Result<Frame, String> {
        loop {
            let (mut flags, mut sample) = (0u32, None);
            // SAFETY: a synchronous read on the reader's thread, valid out-pointers.
            unsafe {
                self.reader
                    .ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))
            }
            .map_err(err)?;
            let stopped = MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0;
            if flags & stopped.cast_unsigned() != 0 {
                return Err("the camera stopped".into());
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0.cast_unsigned() != 0 {
                self.geometry = geometry(&self.reader, self.step)?;
            }
            // No sample is a stream gap: wait for the next one.
            if let Some(sample) = sample {
                return self.read(&sample);
            }
        }
    }

    fn read(&self, sample: &IMFSample) -> Result<Frame, String> {
        // SAFETY: `sample` is a live sample the reader handed over.
        let buf = unsafe { sample.ConvertToContiguousBuffer() }.map_err(err)?;
        let (mut p, mut len) = (null_mut(), 0u32);
        // SAFETY: valid out-pointers; unlocked below.
        unsafe { buf.Lock(&mut p, None, Some(&mut len)) }.map_err(err)?;
        let (w, h, stride) = self.geometry;
        let frame = if p.is_null() {
            None
        } else {
            // SAFETY: until Unlock, `p` addresses `len` readable bytes.
            let bytes = unsafe { std::slice::from_raw_parts(p, len as usize) };
            crate::luma(bytes, w, h, stride, self.step)
        };
        // SAFETY: pairs the Lock; the slice above is no longer used.
        let _ = unsafe { buf.Unlock() };
        frame.ok_or_else(|| format!("short frame: {len} bytes for {w}x{h}"))
    }
}

/// Ask the reader for NV12, else YUY2; returns the luma step of the one it
/// took. Only the subtype is set, so the camera keeps its own frame size.
fn configure(api: &Api, reader: &IMFSourceReader) -> Result<usize, String> {
    for (subtype, step) in [(MFVideoFormat_NV12, 1), (MFVideoFormat_YUY2, 2)] {
        // SAFETY: MFCreateMediaType with a valid out-pointer.
        let t: IMFMediaType = create(|p| unsafe { (api.create_media_type)(p) })?;
        // SAFETY: `t` is a live media type; keys and values are statics.
        unsafe {
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|()| t.SetGUID(&MF_MT_SUBTYPE, &subtype))
        }
        .map_err(err)?;
        // SAFETY: a live reader and media type.
        if unsafe { reader.SetCurrentMediaType(VIDEO, None, &t) }.is_ok() {
            return Ok(step);
        }
    }
    Err("the camera offers no format that converts to NV12 or YUY2".into())
}

/// The output's width, height and row stride. A missing stride means rows
/// are packed; a negative one (bottom-up rows) never occurs for YUV.
fn geometry(reader: &IMFSourceReader, step: usize) -> Result<(usize, usize, usize), String> {
    // SAFETY: a live reader; the attribute reads use static keys.
    let t = unsafe { reader.GetCurrentMediaType(VIDEO) }.map_err(err)?;
    // SAFETY: as above.
    let size = unsafe { t.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(err)?;
    let (w, h) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize);
    // SAFETY: as above.
    let stride = match unsafe { t.GetUINT32(&MF_MT_DEFAULT_STRIDE) } {
        Ok(s) => usize::try_from(s.cast_signed()).map_err(|_| "bottom-up frames")?,
        Err(_) => w * step,
    };
    Ok((w, h, stride))
}
