// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;

fn dev(id: &str, name: &str) -> Device {
    Device {
        id: id.into(),
        name: name.into(),
    }
}

#[test]
fn luma_takes_every_step_th_byte_of_each_stride() {
    // 2×2 YUY2 with a 6-byte stride (2 bytes of row padding).
    let yuy2 = [10, 1, 20, 2, 0, 0, 30, 3, 40, 4, 0, 0];
    let f = luma(&yuy2, 2, 2, 6, 2).unwrap();
    assert_eq!((f.width, f.height, f.luma), (2, 2, vec![10, 20, 30, 40]));
    // NV12: the luma plane comes first; the chroma plane after it is ignored.
    let nv12 = [7, 8, 9, 10, 128, 128];
    assert_eq!(luma(&nv12, 2, 2, 2, 1).unwrap().luma, [7, 8, 9, 10]);
}

#[test]
fn luma_rejects_a_short_buffer_and_allows_an_empty_frame() {
    assert!(luma(&[1, 2, 3], 2, 2, 2, 1).is_none());
    // The last row needs no padding after its last sample.
    assert!(luma(&[1, 2, 0, 0, 3, 4], 2, 2, 4, 1).is_some());
    assert!(luma(&[], 0, 0, 0, 1).unwrap().luma.is_empty());
}

#[test]
fn pick_matches_an_id_before_a_name() {
    let devices = [dev("a", "b"), dev("b", "Cam")];
    assert_eq!(pick(&devices, "b").unwrap().name, "Cam", "id wins");
    assert_eq!(pick(&devices, "Cam").unwrap().id, "b");
    assert_eq!(pick(&devices, "a").unwrap().id, "a");
    assert!(pick(&devices, "cam").is_none(), "exact match only");
}

/// Runs on every CI OS: no camera has this id, and a machine without the
/// camera API (Windows without Media Foundation) fails the listing instead.
#[test]
fn opening_a_missing_camera_is_an_error() {
    assert!(Camera::open("slopcam-no-such-camera").is_err());
}
