// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Hardware check: list the cameras, then grab a frame from the camera named
//! by the argument (an id or a name; default the first) and save it as
//! `slopcam.pgm` in the current directory.
//!
//! ```sh
//! cargo run -p slopcam --example grab [-- "<camera id or name>"]
//! ```

fn main() -> Result<(), String> {
    let devices = slopcam::list()?;
    for d in &devices {
        println!("{}  ({})", d.name, d.id);
    }
    let wanted = match std::env::args().nth(1) {
        Some(a) => a,
        None => devices.first().ok_or("no cameras")?.id.clone(),
    };
    let mut cam = slopcam::Camera::open(&wanted)?;
    let mut f = cam.frame()?;
    // Keep about a second's worth, so auto-exposure has settled.
    for _ in 0..30 {
        f = cam.frame()?;
    }
    let mut pgm = format!("P5\n{} {}\n255\n", f.width, f.height).into_bytes();
    pgm.extend_from_slice(&f.luma);
    std::fs::write("slopcam.pgm", pgm).map_err(|e| e.to_string())?;
    println!("saved a {}x{} frame to slopcam.pgm", f.width, f.height);
    Ok(())
}
