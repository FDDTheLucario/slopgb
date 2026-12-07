# Game Boy Camera input

What the Game Boy Camera cart's sensor sees. The hardware model (MBC, registers,
capture timing, sensor processing) is in
[`docs/hardware-state/camera.md`](../hardware-state/camera.md); this file covers
the frontend side: `crates/slopgb/src/camera.rs` (+ `camera/image.rs`,
`camera/webcam.rs`).

## Sources

Every source ends as one 128×128 8-bit luminance frame (0 = black) passed to
`GameBoy::set_camera_image`. The controller keeps sensor rows 8-119.

| Source | Setting value | What it does |
|---|---|---|
| Test pattern (default) | `pattern` | Built-in, deterministic: a left-to-right ramp through every level (rows 0-63) over four bars at 00/55/AA/FF, each holding a square of the opposite level for hard edges (rows 64-127) |
| Still image | `image:<path>` | A PGM/PPM (P5/P6 binary, P2/P3 ASCII, 8- or 16-bit samples) or uncompressed BMP (8-bit paletted, 24-bit, 32-bit; top-down or bottom-up). No PNG/JPEG: each needs a real inflate/IDCT, so convert first |
| USB camera | `device:<id>` | Live capture (`webcam` cargo feature): a `/dev/video*` node over V4L2 on Linux; a `slopcam` device id on Windows (Media Foundation) and macOS (AVFoundation) |

Fitting any picture to the sensor (`camera::to_sensor`): crop the centred
square (the sensor is square; a 4:3 or 16:9 frame loses its sides), then
area-average down, or repeat pixels up, to 128×128. RGB becomes luminance as
`(2R + 5G + B) / 8` (AntonioND, "Game Boy Camera Technical Information" §4).
No mirroring: the picture is the scene as the camera sees it.

## Feeding the core

`App::feed_camera` runs once per wake in `about_to_wait`, after the idle guard
and before the pacers. `CameraInput::feed` pushes the current frame only when
the loaded cart is a camera (`GameBoy::has_camera`) and only when
`GameBoy::frame_count` changed since the last push: at most once per emulated
frame, and a reset or ROM load (which restarts the count) gets the image again.
Any other cart gets nothing and stops the capture worker, so the run loop of a
non-camera game is unchanged (golden-safe) and the USB camera only runs while a
camera cart does.

`--headless` runs never call `feed_camera`: a camera cart under slopscript
sees the core's default flat mid-grey field.

## Live USB camera

- Behind the `webcam` cargo feature (on by default):
  `cargo build -p slopgb --no-default-features` builds without it, and so does
  any OS other than Linux, Windows and macOS. There the menu shows
  `(USB cameras: not in this build)` and a persisted device source falls back.
- Capture runs on a `slopgb-webcam` worker thread that converts each frame
  with `to_sensor` and leaves only the newest in a mutex slot. The run loop
  polls the slot and never blocks; dropping the handle sets a stop flag and
  detaches (no join). The old worker closes the camera after its next frame,
  so re-picking the same camera within a frame of leaving it can report it
  busy and fall back; picking it again works.
- Failure (missing, busy, permission refused, no usable format) arrives
  through the same slot. The input then falls back to the still image if one
  was loaded, else the test pattern, and the message shows in a "Camera" info
  box (`App::show_error`).
- `webcam::list()` returns `(id, menu label)` pairs, read each time the Camera
  submenu opens.

### Linux: `linuxvideo`

- `linuxvideo` 0.3 (V4L2, pure Rust over `ioctl`; no bindgen, no C library),
  an optional Linux-only dependency. Our code stays `forbid(unsafe_code)`; the
  `unsafe` ioctl/mmap code lives in the dependency (as `gilrs`'s and `cpal`'s
  does).
- The worker opens the node, picks GREY, else YUYV (taking the Y plane;
  `webcam::y_plane`), asks for 320×240 (the driver picks its nearest size) and
  streams over mmap. An MJPEG-only camera is refused.
- Device list: `/dev/video*` nodes whose device capabilities include
  `VIDEO_CAPTURE` (metadata nodes like a UVC camera's second node are
  skipped), sorted, labelled `card (/dev/videoN)`.
- Checked on this machine: `/dev/video0` ("1080P Pro Stream", YUYV + MJPG)
  streams; the ignored test `camera::tests::live_usb_camera_delivers_frames`
  (`cargo test -p slopgb --bins live_usb_camera -- --ignored`) passes.

### Windows and macOS: `slopcam`

`crates/slopcam` is an in-tree crate written for this (no existing crate
qualified; see the search below). Its safe API is `list()`,
`Camera::open(id or name)` and a blocking `Camera::frame()` that returns 8-bit
luma; the frontend wraps it as a `Gray` for `to_sensor`. The FFI `unsafe` is
confined to its two backend modules (`crates/slopcam/CLAUDE.md`); the
frontend stays `forbid(unsafe_code)`.

- Windows (`mf.rs`): `MFEnumDeviceSources` lists video-capture sources (id =
  the symbolic link, label = the friendly name). `open` makes the device
  source and a synchronous `IMFSourceReader` with advanced video processing,
  asks for NV12 (else YUY2) without a frame size, so the reader decodes and
  converts whatever the camera sends (MJPEG included) at the camera's own
  size, and reads the luma plane of each sample. The Media Foundation DLLs
  load from System32 at first use rather than by import, so slopgb still
  starts on Windows N without the Media Feature Pack and on Server Core; the
  camera then reports "Media Foundation is not installed".
- macOS (`avf.rs`): `devicesWithMediaType:` lists every video device (id =
  `uniqueID`, label = `localizedName`). `open` asks for camera access if
  undecided and waits for the answer (macOS attributes the prompt to the
  terminal for an unbundled binary; an app bundle needs
  `NSCameraUsageDescription`), then runs an `AVCaptureSession` at the 640×480
  preset into an `AVCaptureVideoDataOutput` set to full-range 4:2:0
  biplanar; the delegate copies plane 0. A refusal, or no frame for 5 s, is
  an error.
- Menu rows show the name alone (the ids mean nothing to people);
  `--camera-device` takes the id or the exact name.
- Tested: both backends type-check and pass `clippy -D warnings` for
  `x86_64-pc-windows-gnu`, `aarch64-apple-darwin` and `x86_64-apple-darwin`,
  and the platform-independent parts (luma extraction, id/name matching) have
  unit tests. **Neither backend has run against a real camera yet**; on a
  Windows or Mac machine, `cargo run -p slopcam --example grab` lists the
  cameras and saves a frame to `slopcam.pgm`.

### Dependency licence audit

The project is GPL-2.0-only, so every crate the feature pulls in must be
GPL-2.0-compatible
(`cargo tree -p <crate> --target <triple> -e normal,build -f "{p} {l}"`):

| Crate | Version | Licence | Platform | Only there for the camera |
|---|---|---|---|---|
| linuxvideo | 0.3.5 | 0BSD | Linux | yes |
| uoctl | 1.0.1 | 0BSD | Linux | yes |
| bitflags | 1.3.2 | MIT/Apache-2.0 | Linux | no |
| libc | 0.2 | MIT OR Apache-2.0 | Linux | no |
| log | 0.4 | MIT OR Apache-2.0 | Linux | no |
| windows (+ windows-core, -result, -targets) | 0.54.0 | MIT OR Apache-2.0 | Windows | no (cpal, gilrs) |
| objc2, objc2-encode | 0.6.4, 4.1.0 | MIT | macOS | no |
| objc2-foundation | 0.3.2 | MIT | macOS | no |
| objc2-core-foundation, dispatch2 | 0.3.2, 0.3.1 | Zlib OR Apache-2.0 OR MIT | macOS | no |
| bitflags | 2.13 | MIT OR Apache-2.0 | macOS | no |
| block2 | 0.6.2 | MIT | macOS | yes |
| objc2-av-foundation, objc2-core-media, objc2-core-video | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS | yes |

No build scripts on either side: no `cc`, no bindgen, nothing native to
install. The objc2 crates are used with default features off, and nothing
enables `objc2/exception` (which would compile an Objective-C helper).

### Crate search (December 2026)

| Crate | Licence | Verdict |
|---|---|---|
| `nokhwa` 0.10 (+ `nokhwa-bindings-windows`, `-macos`, `nokhwa-core`) | Apache-2.0 | rejected: Apache-2.0 only |
| `cameras` 0.3.2 | MIT OR Apache-2.0 | nearest miss: clean licences on Windows/macOS, but its macOS build enables `objc2/exception` (compiles an Objective-C file with `cc`), it pulls `windows` 0.58 next to our 0.54 and the full default-feature AVFoundation bindings, its Linux `v4l` path puts bindgen and `clang-sys` (Apache-2.0 only) in the lockfile, and it has had no release since May 2026 |
| `kessel-video` 0.1.9 | MIT OR Apache-2.0 | rejected: a month-old video/codec/screen-capture framework; its README says camera capture is untested on hardware on both Windows and macOS |
| `media-device` 0.9 / `video-capture` 0.1 | MIT OR Apache-2.0 | rejected: about 80 crates (rayon, pic-scale, yuv, num, strum, toml_edit), old objc2 0.5 |
| `camera-rs` 0.5 | MIT OR Apache-2.0 | rejected: `cc` build script |
| `kamera` 0.0.2 | MIT/Apache-2.0 | rejected: unmaintained since 2023, deprecated `icrate` |
| `camera-stream` 0.5, `avcapture` 0.7 | MIT OR Apache-2.0 | macOS only |
| `ironrdp-rdpecam-native` 0.2 | MIT OR Apache-2.0 | Windows only, part of IronRDP |
| `openlogi-camera` 0.9 | MIT OR Apache-2.0 | rejected: needs Rust 1.99 |
| `oximedia-capture` 0.2 | Apache-2.0 | rejected: Apache-2.0 only |
| `crabcamera`, `waterkit-camera`, `istmo-camera` | MIT OR Apache-2.0 | rejected: depend on `nokhwa` |
| `escapi` 4.0, `camera_capture` 0.5 | non-standard / MIT | rejected: a C++ DLL, last release 2017–2019 |
| `ccap-rs`, `wincam`, `uvc`, `cameraunit` | various | rejected: bindgen + C++, OpenCV, libuvc, cfitsio |
| `moq-video`, `ferroui-media-camera-*` | MIT (OR Apache-2.0) | rejected: large media/UI frameworks |
| `eye-hal`, `v4l`, `rscam` | — | rejected earlier: native openpnp/libuvc, bindgen, unmaintained |

## UI

- Right-click → **Camera** (a slopgb addition after Plugins): Test pattern /
  Still image... / one row per USB camera (`card (/dev/videoN)` on Linux, the
  camera's name on Windows and macOS), the active
  source check-marked; `(no USB cameras)` greyed when none.
- Still image... opens the in-app file picker
  (`PathPurpose::CameraImage`, filter pgm/ppm/pnm/bmp).
- bgb's own Other → "Camera control..." stays greyed: its dialog is not in
  [`docs/bgb-reference/`](../bgb-reference/README.md), so it is not imitated.

## CLI and settings

- `--camera-image <PATH>`: the still image (and the fallback for a device).
- `--camera-device <PATH>`: the live camera: a node such as `/dev/video0` on
  Linux, a `slopcam` id or the camera's exact name on Windows and macOS.
- With neither flag, the persisted choice applies: native settings file
  `[camera] source = pattern | image:<path> | device:<id>` (a node, or the
  `slopcam` id: a Media Foundation symbolic link or an AVFoundation unique ID)
  (`settings_file::save_camera`, written on every menu pick; bgb.ini has no
  equivalent). Startup errors print to stderr.
