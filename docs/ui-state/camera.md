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
| USB camera | `device:<path>` | Live V4L2 capture from a `/dev/video*` node (Linux, `webcam` cargo feature) |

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

- Crate: `linuxvideo` 0.3 (V4L2, pure Rust over `ioctl`; no bindgen, no C
  library), an optional Linux-only dependency behind the `webcam` cargo feature
  (on by default). `cargo build -p slopgb --no-default-features` builds without
  it; so does every non-Linux target, where the menu shows
  `(USB cameras: Linux build only)` and a persisted device source falls back.
  Our code stays `forbid(unsafe_code)`; the `unsafe` ioctl/mmap code lives in
  the dependency (as `gilrs`'s and `cpal`'s does).
- Capture runs on a `slopgb-webcam` worker thread. It opens the node, picks
  GREY, else YUYV (taking the Y plane; `webcam::y_plane`), asks for 320×240
  (the driver picks its nearest size), streams over mmap, converts each frame
  with `to_sensor` and leaves only the newest in a mutex slot. The run loop
  polls the slot and never blocks; dropping the handle sets a stop flag and
  detaches (no join). The old worker closes the node after its next frame, so
  re-picking the same camera within a frame of leaving it can report it busy
  and fall back; picking it again works.
- Failure (no such node, busy, permission, no uncompressed format: an
  MJPEG-only camera is refused) arrives through the same slot. The input then
  falls back to the still image if one was loaded, else the test pattern, and
  the message shows in a "Camera" info box (`App::show_error`).
- Device list: `/dev/video*` nodes whose device capabilities include
  `VIDEO_CAPTURE` (metadata nodes like a UVC camera's second node are skipped),
  read each time the Camera submenu opens.
- Checked on this machine: `/dev/video0` ("1080P Pro Stream", YUYV + MJPG)
  streams; the ignored test `camera::tests::live_usb_camera_delivers_frames`
  (`cargo test -p slopgb --bins live_usb_camera -- --ignored`) passes.

### Dependency licence audit

The project is GPL-2.0-only, so every crate the feature pulls in must be
GPL-2.0-compatible (`cargo tree -p linuxvideo -e normal -f "{p} {l}"`):

| Crate | Version | Licence | New to the lockfile |
|---|---|---|---|
| linuxvideo | 0.3.5 | 0BSD | yes |
| uoctl | 1.0.1 | 0BSD | yes |
| bitflags | 1.3.2 | MIT/Apache-2.0 | no |
| libc | 0.2 | MIT OR Apache-2.0 | no |
| log | 0.4 | MIT OR Apache-2.0 | no |

Rejected: `nokhwa` (Apache-2.0 only, incompatible with GPLv2), `eye-hal`
(native openpnp/libuvc builds on macOS/Windows), `v4l` (runs bindgen at build
time, needs libclang), `rscam` (unmaintained since 2019). No GPL-compatible
crate covers Windows/macOS without a native library, so those platforms get the
still/pattern sources only.

## UI

- Right-click → **Camera** (a slopgb addition after Plugins): Test pattern /
  Still image... / one row per USB camera (`card (/dev/videoN)`), the active
  source check-marked; `(no USB cameras)` greyed when none.
- Still image... opens the in-app file picker
  (`PathPurpose::CameraImage`, filter pgm/ppm/pnm/bmp).
- bgb's own Other → "Camera control..." stays greyed: its dialog is not in
  [`docs/bgb-reference/`](../bgb-reference/README.md), so it is not imitated.

## CLI and settings

- `--camera-image <PATH>`: the still image (and the fallback for a device).
- `--camera-device <PATH>`: the live camera node, e.g. `/dev/video0`.
- With neither flag, the persisted choice applies: native settings file
  `[camera] source = pattern | image:<path> | device:<path>`
  (`settings_file::save_camera`, written on every menu pick; bgb.ini has no
  equivalent). Startup errors print to stderr.
