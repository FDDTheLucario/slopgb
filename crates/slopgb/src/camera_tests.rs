// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

fn gray(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Gray {
    let px = (0..w * h).map(|i| f(i % w, i / w)).collect();
    Gray { w, h, px }
}

fn pnm(magic: &str, w: usize, h: usize, maxval: u32, data: &[u8]) -> Vec<u8> {
    let mut v = format!("{magic}\n# a comment\n{w} {h}\n{maxval}\n").into_bytes();
    v.extend_from_slice(data);
    v
}

// --- conversion ---

#[test]
fn luma_weights_follow_2r_5g_1b() {
    assert_eq!(luma(255, 255, 255), 255);
    assert_eq!(luma(0, 0, 0), 0);
    assert_eq!(luma(80, 0, 0), 20);
    assert_eq!(luma(0, 80, 0), 50);
    assert_eq!(luma(0, 0, 80), 10);
}

#[test]
fn to_sensor_center_crops_to_square() {
    // 256×128: the middle 128 columns are white, the side bands black.
    let g = gray(
        256,
        128,
        |x, _| if (64..192).contains(&x) { 255 } else { 0 },
    );
    let s = to_sensor(&g);
    assert!(s.iter().all(|&v| v == 255), "side bands cropped away");
    // Portrait: crop rows.
    let g = gray(
        128,
        256,
        |_, y| if (64..192).contains(&y) { 200 } else { 0 },
    );
    assert!(to_sensor(&g).iter().all(|&v| v == 200));
}

#[test]
fn to_sensor_area_averages_when_shrinking() {
    // A 256×256 checkerboard of single pixels averages to mid-grey.
    let g = gray(256, 256, |x, y| if (x + y) % 2 == 0 { 0 } else { 200 });
    assert!(to_sensor(&g).iter().all(|&v| v == 100));
    // Exact 2:1 block mapping keeps a left/right split sharp.
    let g = gray(256, 256, |x, _| if x < 128 { 10 } else { 250 });
    let s = to_sensor(&g);
    assert_eq!(s[63], 10);
    assert_eq!(s[64], 250);
}

#[test]
fn to_sensor_upscales_small_images_and_survives_empty() {
    let g = gray(2, 2, |x, y| (x * 100 + y * 50) as u8);
    let s = to_sensor(&g);
    assert_eq!(s[0], 0);
    assert_eq!(s[127], 100);
    assert_eq!(s[127 * 128], 50);
    assert_eq!(s[SENSOR_PIXELS - 1], 150);
    let empty = Gray {
        w: 0,
        h: 0,
        px: Vec::new(),
    };
    assert!(to_sensor(&empty).iter().all(|&v| v == 0x80));
}

#[cfg(all(feature = "webcam", target_os = "linux"))]
#[test]
fn y_plane_takes_luma_from_yuyv_and_grey() {
    use webcam::y_plane;
    // 2×2 YUYV with a 6-byte stride (2 bytes of padding per row).
    let yuyv = [10, 1, 20, 2, 0, 0, 30, 3, 40, 4, 0, 0];
    let g = y_plane(&yuyv, 2, 2, 6, 2).unwrap();
    assert_eq!(g.px, [10, 20, 30, 40]);
    let grey = [7, 8, 9, 10];
    assert_eq!(y_plane(&grey, 2, 2, 2, 1).unwrap().px, [7, 8, 9, 10]);
    assert!(
        y_plane(&grey, 2, 3, 2, 1).is_none(),
        "short buffer rejected"
    );
}

#[test]
fn test_pattern_is_deterministic_and_spans_every_shade() {
    let a = test_pattern();
    assert_eq!(a, test_pattern());
    // The ramp (sensor rows 8-63) and the bars (64-119) are inside the 112
    // rows the controller keeps.
    let kept = &a[8 * 128..120 * 128];
    assert_eq!(kept.iter().min(), Some(&0));
    assert_eq!(kept.iter().max(), Some(&255));
    for level in [0x00, 0x55, 0xAA, 0xFF] {
        assert!(kept.contains(&level), "{level:#x}");
    }
}

// --- still-image decoders ---

#[test]
fn decodes_binary_pgm_and_ppm() {
    let g = decode(&pnm("P5", 2, 1, 255, &[0, 200])).unwrap();
    assert_eq!((g.w, g.h, g.px), (2, 1, vec![0, 200]));
    let g = decode(&pnm("P6", 1, 1, 255, &[80, 80, 80])).unwrap();
    assert_eq!(g.px, [80]);
    // 16-bit samples, big-endian, rescaled from maxval.
    let g = decode(&pnm("P5", 1, 1, 1023, &[0x03, 0xFF])).unwrap();
    assert_eq!(g.px, [255]);
}

#[test]
fn decodes_ascii_pgm_and_ppm() {
    let g = decode(&pnm("P2", 2, 1, 15, b"0 15")).unwrap();
    assert_eq!(g.px, [0, 255]);
    let g = decode(&pnm("P3", 1, 1, 255, b"0 255 0")).unwrap();
    assert_eq!(g.px, [luma(0, 255, 0)]);
}

#[test]
fn decodes_24_bit_bmp_from_the_screenshot_writer() {
    // Top-left red, top-right white, bottom row black.
    let frame = [0x00FF_0000, 0x00FF_FFFF, 0, 0];
    let g = decode(&crate::screenshot::to_bmp(&frame, 2, 2)).unwrap();
    assert_eq!((g.w, g.h), (2, 2));
    assert_eq!(g.px, [luma(255, 0, 0), 255, 0, 0]);
}

/// A minimal BMP: 14-byte file header + 40-byte info header + `palette` +
/// `rows` (already padded, in file order).
fn bmp(w: i32, h: i32, bpp: u16, palette: &[u8], rows: &[u8]) -> Vec<u8> {
    let off = 54 + palette.len() as u32;
    let mut v = b"BM".to_vec();
    v.extend_from_slice(&(off + rows.len() as u32).to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend_from_slice(&off.to_le_bytes());
    v.extend_from_slice(&40u32.to_le_bytes());
    v.extend_from_slice(&w.to_le_bytes());
    v.extend_from_slice(&h.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&bpp.to_le_bytes());
    v.extend_from_slice(&[0; 24]); // BI_RGB, sizes, DPI, colours used = 0
    v.extend_from_slice(palette);
    v.extend_from_slice(rows);
    v
}

#[test]
fn decodes_32_bit_top_down_and_8_bit_paletted_bmp() {
    // 32-bit BGRX, negative height = top-down.
    let g = decode(&bmp(1, -2, 32, &[], &[0, 0, 255, 0, 255, 255, 255, 0])).unwrap();
    assert_eq!(g.px, [luma(255, 0, 0), 255]);
    // 8-bit: a 256-entry palette (index 1 = white); 1-pixel rows pad to 4.
    let mut pal = vec![0u8; 256 * 4];
    pal[4..8].copy_from_slice(&[255, 255, 255, 0]);
    let g = decode(&bmp(1, 2, 8, &pal, &[1, 0, 0, 0, 0, 0, 0, 0])).unwrap();
    assert_eq!(
        g.px,
        [0, 255],
        "bottom-up: the first file row is the bottom"
    );
}

#[test]
fn rejects_unknown_truncated_and_compressed_images() {
    assert!(decode(b"\x89PNG\r\n").is_err());
    assert!(decode(&pnm("P5", 4, 4, 255, &[0; 3])).is_err());
    assert!(decode(&pnm("P5", 0, 4, 255, &[])).is_err());
    let mut rle = bmp(1, 1, 24, &[], &[0, 0, 0, 0]);
    rle[30] = 1; // BI_RLE8
    assert!(decode(&rle).is_err());
}

#[test]
fn rejects_sizes_that_overflow_instead_of_panicking() {
    let huge = format!("P6\n{} {}\n255\n", usize::MAX / 2, 4);
    assert!(decode(huge.as_bytes()).is_err());
    let huge = format!("P5\n{} {}\n65535\n", usize::MAX / 2, 1);
    assert!(decode(huge.as_bytes()).is_err());
    assert!(decode(&bmp(i32::MAX, i32::MIN, 32, &[], &[])).is_err());
}

// --- sources ---

#[test]
fn source_settings_round_trip() {
    for s in [
        Source::TestPattern,
        Source::Image(PathBuf::from("/pics/me.pgm")),
        Source::Device(PathBuf::from("/dev/video0")),
    ] {
        assert_eq!(Source::parse(&s.to_setting()), Some(s));
    }
    assert_eq!(Source::parse("bogus"), None);
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("slopgb-camera-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn a_bad_still_image_keeps_the_current_source() {
    let mut cam = CameraInput::default();
    let err = cam.select(Source::Image(tmp("missing.pgm"))).unwrap_err();
    assert!(err.contains("missing.pgm"), "{err}");
    assert_eq!(cam.active(), &Source::TestPattern);
}

#[test]
fn a_still_image_becomes_the_sensor_input() {
    let path = tmp("flat.pgm");
    std::fs::write(&path, pnm("P5", 2, 2, 255, &[42; 4])).unwrap();
    let mut cam = CameraInput::default();
    cam.select(Source::Image(path.clone())).unwrap();
    assert_eq!(cam.active(), &Source::Image(path));
    assert!(cam.image.iter().all(|&v| v == 42));
}

#[test]
fn a_failed_device_falls_back_to_the_still_image_with_a_status() {
    let path = tmp("fallback.pgm");
    std::fs::write(&path, pnm("P5", 1, 1, 255, &[7])).unwrap();
    let mut cam = CameraInput::default();
    cam.select(Source::Image(path.clone())).unwrap();
    cam.select(Source::Device(PathBuf::from("/dev/video99")))
        .unwrap();
    cam.fall_back("no such device");
    assert_eq!(cam.active(), &Source::Image(path));
    assert!(cam.image.iter().all(|&v| v == 7));
    let msg = cam.take_status().unwrap();
    assert!(
        msg.contains("no such device") && msg.contains("fallback.pgm"),
        "{msg}"
    );
    assert!(cam.take_status().is_none());
}

#[test]
fn a_missing_device_reports_and_falls_back_through_the_worker() {
    let mut cam = CameraInput::default();
    cam.select(Source::Device(PathBuf::from("/dev/slopgb-no-such-video")))
        .unwrap();
    // The worker reports asynchronously; poll as the run loop would.
    for _ in 0..200 {
        cam.poll_webcam();
        if cam.active() == &Source::TestPattern {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(cam.active(), &Source::TestPattern);
    assert!(cam.take_status().is_some());
    assert_eq!(*cam.image, *test_pattern());
}

/// A 32 KiB Game Boy Camera ROM (type 0xFC, 128 KiB RAM) of NOPs.
fn camera_rom() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x147] = 0xFC;
    rom[0x149] = 0x04;
    rom
}

#[test]
fn feed_pushes_once_per_emulated_frame_and_only_to_camera_carts() {
    let mut cam = CameraInput::default();
    let mut gb = slopgb_core::GameBoy::new(slopgb_core::Model::Dmg, camera_rom()).unwrap();
    assert!(cam.feed(&mut gb));
    assert!(!cam.feed(&mut gb), "same frame: no second push");
    gb.run_frame();
    assert!(cam.feed(&mut gb));
    let mut plain = slopgb_core::GameBoy::new(slopgb_core::Model::Dmg, vec![0; 0x8000]).unwrap();
    assert!(!cam.feed(&mut plain), "no camera cart: never fed");
}

/// Hardware check, not run by default: `cargo test -p slopgb --bins
/// live_usb_camera -- --ignored` with a USB camera at /dev/video0.
#[test]
#[ignore = "needs a USB camera at /dev/video0"]
fn live_usb_camera_delivers_frames() {
    let node = PathBuf::from("/dev/video0");
    assert!(webcam::list().iter().any(|(p, _)| *p == node), "listed");
    let mut cam = CameraInput::default();
    cam.select(Source::Device(node.clone())).unwrap();
    let pattern = test_pattern();
    for _ in 0..500 {
        cam.poll_webcam();
        if cam.image != pattern {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(cam.take_status(), None);
    assert_eq!(cam.active(), &Source::Device(node));
    assert_ne!(cam.image, pattern, "a live frame arrived");
}
