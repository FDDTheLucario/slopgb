// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

//! Dep-free still-image decoders for the camera source: Netpbm PGM/PPM
//! (binary P5/P6 and ASCII P2/P3, 8- or 16-bit samples) and uncompressed BMP
//! (8-bit paletted, 24- and 32-bit). Everything decodes to greyscale.
//
// ponytail: no PNG/JPEG — each needs a real inflate/IDCT; convert to PGM/BMP.

use super::{Gray, luma};

/// Decode a PGM/PPM/BMP file to greyscale.
pub(crate) fn decode(bytes: &[u8]) -> Result<Gray, String> {
    match bytes.get(..2) {
        Some(b"P2" | b"P3" | b"P5" | b"P6") => pnm(bytes),
        Some(b"BM") => bmp(bytes),
        _ => Err("not a PGM, PPM or BMP image".into()),
    }
}

/// Netpbm header: magic, width, height, maxval, whitespace-separated, `#`
/// comments to end of line. Returns the fields and the offset just past the
/// single whitespace byte that ends the header.
fn pnm_header(bytes: &[u8]) -> Result<([usize; 3], usize), String> {
    let mut fields = [0usize; 3];
    let mut i = 2;
    for f in &mut fields {
        loop {
            match bytes.get(i) {
                Some(b'#') => {
                    while bytes.get(i).is_some_and(|&c| c != b'\n') {
                        i += 1;
                    }
                }
                Some(c) if c.is_ascii_whitespace() => i += 1,
                _ => break,
            }
        }
        let start = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        *f = std::str::from_utf8(&bytes[start..i])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or("bad PGM/PPM header")?;
    }
    Ok((fields, i + 1))
}

fn pnm(bytes: &[u8]) -> Result<Gray, String> {
    let ([w, h, maxval], data) = pnm_header(bytes)?;
    if w == 0 || h == 0 || maxval == 0 || maxval > 0xFFFF {
        return Err("bad PGM/PPM size or maxval".into());
    }
    let channels = if matches!(&bytes[..2], b"P3" | b"P6") {
        3
    } else {
        1
    };
    // Header sizes are untrusted: a product that overflows is rejected.
    let too_big = || "PGM/PPM too large".to_string();
    let n = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(channels))
        .ok_or_else(too_big)?;
    let samples: Vec<usize> = if matches!(&bytes[..2], b"P5" | b"P6") {
        let wide = maxval > 255;
        let body = bytes.get(data..).unwrap_or_default();
        if body.len() < n.checked_mul(1 + usize::from(wide)).ok_or_else(too_big)? {
            return Err("truncated PGM/PPM data".into());
        }
        (0..n)
            .map(|k| {
                if wide {
                    usize::from(body[2 * k]) << 8 | usize::from(body[2 * k + 1])
                } else {
                    usize::from(body[k])
                }
            })
            .collect()
    } else {
        let text = std::str::from_utf8(bytes.get(data..).unwrap_or_default())
            .map_err(|_| "bad ASCII PGM/PPM data")?;
        let v: Vec<usize> = text
            .split_ascii_whitespace()
            .take(n)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(|_| "bad ASCII PGM/PPM sample")?;
        if v.len() < n {
            return Err("truncated PGM/PPM data".into());
        }
        v
    };
    let scale = |s: usize| (s.min(maxval) * 255 / maxval) as u8;
    let px = samples
        .chunks_exact(channels)
        .map(|c| match c {
            [r, g, b] => luma(scale(*r), scale(*g), scale(*b)),
            [v] => scale(*v),
            _ => unreachable!("chunks of 1 or 3"),
        })
        .collect();
    Ok(Gray { w, h, px })
}

fn le_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn bmp(bytes: &[u8]) -> Result<Gray, String> {
    let bad = || "bad or unsupported BMP".to_string();
    let off = le_u32(bytes, 10).ok_or_else(bad)? as usize;
    let dib = le_u32(bytes, 14).ok_or_else(bad)? as usize;
    let w = le_u32(bytes, 18).ok_or_else(bad)? as i32;
    let h = le_u32(bytes, 22).ok_or_else(bad)? as i32;
    let bpp = bytes.get(28).copied().ok_or_else(bad)?;
    let compression = le_u32(bytes, 30).ok_or_else(bad)?;
    if w <= 0 || h == 0 || compression != 0 || !matches!(bpp, 8 | 24 | 32) {
        return Err("only uncompressed 8/24/32-bit BMP is supported".into());
    }
    let (w, top_down) = (w as usize, h < 0);
    let h = h.unsigned_abs() as usize;
    let palette = bytes.get(14 + dib..off).unwrap_or_default();
    let stride = (usize::from(bpp) * w).div_ceil(32) * 4;
    let body = bytes.get(off..).unwrap_or_default();
    if body.len() < stride.checked_mul(h).ok_or_else(bad)? {
        return Err("truncated BMP data".into());
    }
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &body[if top_down { y } else { h - 1 - y } * stride..][..stride];
        for x in 0..w {
            let v = match bpp {
                8 => {
                    let e = palette.get(usize::from(row[x]) * 4..).ok_or_else(bad)?;
                    luma(*e.get(2).ok_or_else(bad)?, e[1], e[0])
                }
                _ => {
                    let p = &row[x * usize::from(bpp / 8)..];
                    luma(p[2], p[1], p[0])
                }
            };
            px.push(v);
        }
    }
    Ok(Gray { w, h, px })
}
