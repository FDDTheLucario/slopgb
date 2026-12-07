// SPDX-License-Identifier: GPL-2.0-only
// Copyright (C) 2026 Richard Moch

use super::*;
use crate::mcp::png::tests::decode as decode_png;

/// One whole packet as the Game Boy sends it: magic, header, `data`, the
/// little-endian checksum, then the two `$00` bytes that clock in the alive
/// and status replies.
fn packet(cmd: u8, compressed: bool, data: &[u8]) -> Vec<u8> {
    let len = data.len() as u16;
    let mut body = vec![cmd, u8::from(compressed), len as u8, (len >> 8) as u8];
    body.extend_from_slice(data);
    let sum = body.iter().fold(0u16, |s, &b| s.wrapping_add(u16::from(b)));
    let mut p = vec![0x88, 0x33];
    p.extend(body);
    p.extend(sum.to_le_bytes());
    p.extend([0, 0]);
    p
}

/// Send `bytes` one per transfer at time `now`, returning every reply.
fn send(p: &mut Printer, bytes: &[u8], now: u64) -> Vec<u8> {
    bytes.iter().map(|&b| p.exchange(b, now)).collect()
}

/// Send a packet and return its (alive, status) reply pair, checking every
/// earlier reply byte is `$00`.
fn reply(p: &mut Printer, cmd: u8, data: &[u8], now: u64) -> (u8, u8) {
    let r = send(p, &packet(cmd, false, data), now);
    let (head, tail) = r.split_at(r.len() - 2);
    assert!(head.iter().all(|&b| b == 0), "header/data replies are $00");
    (tail[0], tail[1])
}

/// A unique, empty scratch directory for one test's printouts, removed
/// when the guard drops.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("slopgb-printer-{tag}-{}", std::process::id()));
    Scratch(dir)
}

/// The PNGs a printer wrote into `dir`, sorted by name.
fn printouts(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// A 640-byte band (two tile rows) whose every tile line is `lo`,`hi`.
fn band(lo: u8, hi: u8) -> Vec<u8> {
    [lo, hi].repeat(320)
}

const PRINT_1_0_E4_40: [u8; 4] = [1, 0x00, 0xE4, 0x40];
const T0: u64 = 1_000;

#[test]
fn detection_packet_gets_the_alive_byte_then_status() {
    // Pan Docs "Detection": 88 33 0F 00 00 00 0F 00, then $00 → $81.
    let dir = scratch("detect");
    let mut p = Printer::new(dir.0.clone());
    let r = send(&mut p, &[0x88, 0x33, 0x0F, 0, 0, 0, 0x0F, 0, 0, 0], T0);
    assert_eq!(r, [0, 0, 0, 0, 0, 0, 0, 0, 0x81, 0x00]);
}

#[test]
fn bytes_outside_a_packet_reply_zero_and_do_not_frame() {
    let dir = scratch("noise");
    let mut p = Printer::new(dir.0.clone());
    assert_eq!(send(&mut p, &[0x00, 0x12, 0x33, 0x88, 0x88], T0), [0; 5]);
    // A repeated $88 still starts the packet: `88 88 33 0F ...` frames.
    let r = send(&mut p, &packet(CMD_STATUS, false, &[])[1..], T0);
    assert_eq!(r[r.len() - 2..], [0x81, 0x00]);
}

#[test]
fn checksum_mismatch_sets_bit_0_and_drops_the_command() {
    let dir = scratch("sum");
    let mut p = Printer::new(dir.0.clone());
    let mut bad = packet(CMD_DATA, false, &band(0xFF, 0xFF));
    let n = bad.len();
    bad[n - 4] ^= 1; // corrupt the checksum's low byte
    let r = send(&mut p, &bad, T0);
    assert_eq!(r[n - 2..], [0x81, STATUS_CHECKSUM]);
    assert!(
        p.image.is_empty(),
        "a bad packet's data never reaches the buffer"
    );
    // The next good packet clears the error.
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x00));
}

#[test]
fn rle_decompression_matches_the_documented_example() {
    // gb-printer.txt worked example (16 bytes ↔ 12 encoded bytes).
    let enc = [
        0x82, 0x00, 0x06, 0xFF, 0x00, 0xFF, 0x00, 0x00, 0xFF, 0x00, 0x83, 0xFF,
    ];
    let dec = [
        0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0x00, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
        0xFF,
    ];
    assert_eq!(decompress(&enc), dec);
    // A truncated run or literal stops at the end of the input.
    assert_eq!(decompress(&[0x85]), Vec::<u8>::new());
    assert_eq!(decompress(&[0x03, 1, 2]), [1, 2]);
}

#[test]
fn compressed_data_packet_decodes_into_the_buffer() {
    let dir = scratch("rle");
    let mut p = Printer::new(dir.0.clone());
    // 4 runs of 129 (the 7-bit maximum + 2) plus one of 124 = 640 bytes.
    let mut enc = [0xFF, 0xAA].repeat(4);
    enc.extend([0x80 | (124 - 2), 0xAA]);
    let r = send(&mut p, &packet(CMD_DATA, true, &enc), T0);
    assert_eq!(r[r.len() - 2..], [0x81, 0x00]);
    assert_eq!(p.image, vec![0xAA; 640]);
}

#[test]
fn status_replies_follow_the_sniffed_pokemon_crystal_capture() {
    // GameboyPrinterSniffer RealCapture/Pokémon Crystal.txt (real GB + real
    // printer): INIT 00, INQY 00, DATA 00, INQY 00, empty DATA 00, INQY 04,
    // PRNT 04, INQY 06 while printing, INQY 04 when done, INIT 00.
    let dir = scratch("crystal");
    let mut p = Printer::new(dir.0.clone());
    assert_eq!(reply(&mut p, CMD_INIT, &[], T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_DATA, &band(0, 0), T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_DATA, &[], T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x04));
    assert_eq!(
        reply(&mut p, CMD_PRINT, &[1, 0x10, 0xE4, 0x40], T0),
        (0x81, 0x04)
    );
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x06));
    let done = T0 + busy_cycles(16, 1);
    assert_eq!(reply(&mut p, CMD_STATUS, &[], done), (0x81, 0x04));
    assert_eq!(reply(&mut p, CMD_INIT, &[], done), (0x81, 0x00));
}

#[test]
fn status_replies_follow_the_sniffed_game_boy_camera_capture() {
    // RealCapture/Game Boy Camera.txt: a DATA sent straight after a DATA sees
    // the unprocessed bit ($08); an inquiry in between clears it.
    let dir = scratch("camera");
    let mut p = Printer::new(dir.0.clone());
    let b = band(0, 0);
    assert_eq!(reply(&mut p, CMD_INIT, &[], T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_DATA, &b, T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_DATA, &b, T0), (0x81, 0x00));
    assert_eq!(reply(&mut p, CMD_DATA, &b, T0), (0x81, 0x08));
    assert_eq!(reply(&mut p, CMD_DATA, &[], T0), (0x81, 0x08));
    assert_eq!(
        reply(&mut p, CMD_PRINT, &[1, 0x13, 0xE4, 0x7F], T0),
        (0x81, 0x08)
    );
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x06));
}

#[test]
fn print_without_the_end_of_data_packet_is_ignored() {
    // Pan Docs: "An empty command 4 packet must be sent before command 2, or
    // the print command is ignored."
    let dir = scratch("noend");
    let mut p = Printer::new(dir.0.clone());
    reply(&mut p, CMD_INIT, &[], T0);
    reply(&mut p, CMD_DATA, &band(0xFF, 0xFF), T0);
    reply(&mut p, CMD_PRINT, &PRINT_1_0_E4_40, T0);
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x00), "not busy");
    assert!(printouts(&dir.0).is_empty());
}

#[test]
fn busy_lasts_the_modeled_print_time() {
    let dir = scratch("busy");
    let mut p = Printer::new(dir.0.clone());
    reply(&mut p, CMD_INIT, &[], T0);
    reply(&mut p, CMD_DATA, &band(0, 0), T0);
    reply(&mut p, CMD_DATA, &[], T0);
    reply(&mut p, CMD_PRINT, &[1, 0x13, 0xE4, 0x40], T0);
    let end = T0 + busy_cycles(16, 4);
    assert_eq!(reply(&mut p, CMD_STATUS, &[], end - 1), (0x81, 0x06));
    assert_eq!(reply(&mut p, CMD_STATUS, &[], end), (0x81, 0x04));
    // Longer prints take longer: more lines, more feeds.
    assert!(busy_cycles(144, 0) > busy_cycles(16, 0));
    assert!(busy_cycles(16, 2) > busy_cycles(16, 1));
}

#[test]
fn break_stops_printing() {
    let dir = scratch("break");
    let mut p = Printer::new(dir.0.clone());
    reply(&mut p, CMD_DATA, &band(0, 0), T0);
    reply(&mut p, CMD_DATA, &[], T0);
    reply(&mut p, CMD_PRINT, &PRINT_1_0_E4_40, T0);
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x06));
    assert_eq!(reply(&mut p, CMD_BREAK, &[], T0), (0x81, 0x06));
    assert_eq!(reply(&mut p, CMD_STATUS, &[], T0), (0x81, 0x00));
}

#[test]
fn a_gap_longer_than_the_packet_timeout_restarts_framing() {
    // Pan Docs: packets time out after 100 ms. A packet abandoned half-way
    // must not swallow the start of the next one.
    let dir = scratch("timeout");
    let mut p = Printer::new(dir.0.clone());
    send(&mut p, &[0x88, 0x33, CMD_DATA, 0, 0x80, 0x02, 1, 2, 3], T0);
    let later = T0 + PACKET_TIMEOUT_CYCLES + 1;
    assert_eq!(reply(&mut p, CMD_STATUS, &[], later), (0x81, 0x00));
}

#[test]
fn a_clock_that_runs_backwards_ends_a_print_in_progress() {
    // A reset or ROM load replaces the machine: its cycle counter restarts.
    let dir = scratch("rewind");
    let mut p = Printer::new(dir.0.clone());
    reply(&mut p, CMD_DATA, &band(0, 0), T0);
    reply(&mut p, CMD_DATA, &[], T0);
    reply(&mut p, CMD_PRINT, &PRINT_1_0_E4_40, T0);
    assert_eq!(reply(&mut p, CMD_STATUS, &[], 0), (0x81, 0x04));
}

#[test]
fn render_maps_each_tile_pixel_through_the_palette() {
    // lo=$55 hi=$33 → pixel values 0,1,2,3,0,1,2,3 across every tile line.
    let img = band(0x55, 0x33);
    let shades = shade_table(0x40);
    let px = render(&img, 0xE4, 0x40);
    assert_eq!(px.len(), WIDTH * 16, "640 bytes = 160×16 pixels");
    let first: Vec<u32> = px[..8].to_vec();
    assert_eq!(first, [0, 1, 2, 3, 0, 1, 2, 3].map(|s| shades[s]));
    // Palette $1B reverses the order (bits 1-0 map value 0, like BGP).
    let rev = render(&img, 0x1B, 0x40);
    assert_eq!(rev[..4], [3, 2, 1, 0].map(|s| shades[s]));
    // Palette $00 prints as the default $E4.
    assert_eq!(render(&img, 0x00, 0x40), px);
}

#[test]
fn render_lays_out_twenty_tiles_per_row_then_eight_lines() {
    // Tile 1 of tile row 0 is solid black; everything else is white.
    let mut img = vec![0u8; 640];
    img[16..32].fill(0xFF);
    let px = render(&img, 0xE4, 0x40);
    let black = shade_table(0x40)[3];
    for y in 0..16 {
        for x in 0..WIDTH {
            let want = y < 8 && (8..16).contains(&x);
            assert_eq!(px[y * WIDTH + x] == black, want, "pixel ({x},{y})");
        }
    }
}

#[test]
fn exposure_scales_darkness_and_keeps_paper_white() {
    let light = shade_table(0x00);
    let normal = shade_table(0x40);
    let dark = shade_table(0x7F);
    assert_eq!(normal, [0xFF_FFFF, 0xAA_AAAA, 0x55_5555, 0]);
    for s in 1..3 {
        assert!(light[s] > normal[s] && normal[s] > dark[s], "shade {s}");
    }
    assert_eq!([light[0], dark[0]], [0xFF_FFFF; 2], "no ink on white");
    assert_eq!(shade_table(0x80), normal, "$80 and up select the default");
}

#[test]
fn print_writes_a_png_with_its_margins_as_blank_paper() {
    let dir = scratch("png");
    let mut p = Printer::new(dir.0.clone());
    let img = band(0x55, 0x33);
    reply(&mut p, CMD_INIT, &[], T0);
    reply(&mut p, CMD_DATA, &img, T0);
    reply(&mut p, CMD_DATA, &[], T0);
    reply(&mut p, CMD_PRINT, &[1, 0x11, 0xE4, 0x40], T0);
    let files = printouts(&dir.0);
    assert_eq!(files.len(), 1);
    let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        name.starts_with("print-") && name.ends_with(".png"),
        "{name}"
    );
    let (w, h, px) = decode_png(&std::fs::read(&files[0]).unwrap());
    let feed = FEED_LINES * WIDTH;
    assert_eq!((w, h), (WIDTH, 16 + 2 * FEED_LINES));
    assert!(px[..feed].iter().all(|&c| c == 0xFF_FFFF), "top margin");
    assert_eq!(px[feed..feed + 16 * WIDTH], render(&img, 0xE4, 0x40)[..]);
    assert!(
        px[feed + 16 * WIDTH..].iter().all(|&c| c == 0xFF_FFFF),
        "bottom"
    );
}

#[test]
fn prints_without_an_after_margin_continue_one_strip() {
    // A Pokédex entry is two prints: margins $10 then $03 (sniffed capture).
    let dir = scratch("strip");
    let mut p = Printer::new(dir.0.clone());
    let job = |p: &mut Printer, lo: u8, margins: u8| {
        reply(p, CMD_INIT, &[], T0);
        reply(p, CMD_DATA, &band(lo, 0), T0);
        reply(p, CMD_DATA, &[], T0);
        reply(p, CMD_PRINT, &[1, margins, 0xE4, 0x40], T0);
    };
    job(&mut p, 0xFF, 0x10);
    assert_eq!(
        printouts(&dir.0).len(),
        1,
        "the open strip is already on disk"
    );
    job(&mut p, 0x00, 0x03);
    let files = printouts(&dir.0);
    assert_eq!(files.len(), 1, "the second print extends the same file");
    let (_, h, px) = decode_png(&std::fs::read(&files[0]).unwrap());
    assert_eq!(h, FEED_LINES + 16 + 16 + 3 * FEED_LINES);
    let light = shade_table(0x40)[1];
    assert_eq!(px[FEED_LINES * WIDTH], light, "first print's band");
    assert_eq!(
        px[(FEED_LINES + 16) * WIDTH],
        0xFF_FFFF,
        "second print's band"
    );
    // The after-margin closed the strip: the next print is a new file.
    job(&mut p, 0xFF, 0x00);
    assert_eq!(printouts(&dir.0).len(), 2);
}

#[test]
fn a_feed_only_print_writes_no_file() {
    let dir = scratch("feed");
    let mut p = Printer::new(dir.0.clone());
    reply(&mut p, CMD_DATA, &[], T0);
    reply(&mut p, CMD_PRINT, &[0, 0x03, 0xE4, 0x40], T0);
    assert!(printouts(&dir.0).is_empty());
}

#[test]
fn a_socket_cannot_take_the_port_from_the_printer() {
    let dir = scratch("exclusive");
    let mut gb = slopgb_core::GameBoy::new(slopgb_core::Model::Dmg, vec![0; 0x8000]).unwrap();
    let mut link = crate::link::Link::new();
    link.attach_printer(&mut gb, dir.0.clone());
    assert!(link.listen_on(0).is_err());
    assert!(link.connect("localhost".to_owned(), 1).is_err());
    assert!(link.is_printer() && !link.is_active() && gb.link_connected());
}

/// A hand-assembled master: send `TABLE` (the whole print job) byte by byte
/// over the serial port, storing each reply from `$C000` up, then poll the
/// printer with STATUS packets forever, each reply landing at `$D000..$D009`.
fn printer_driver_rom(table: &[u8]) -> Vec<u8> {
    const STATUS_AT: u16 = 0x0200;
    const TABLE_AT: u16 = 0x0300;
    let lo = |v: u16| v as u8;
    let hi = |v: u16| (v >> 8) as u8;
    let len = table.len() as u16;
    let mut rom = vec![0u8; 0x8000];
    rom[0x0100..0x0104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]); // jp $0150
    #[rustfmt::skip]
    let code = [
        0x31, 0xFE, 0xFF,                            // $150 ld sp, $FFFE
        0x21, lo(TABLE_AT), hi(TABLE_AT),            // $153 ld hl, TABLE
        0x11, 0x00, 0xC0,                            // $156 ld de, $C000
        0x01, lo(len), hi(len),                      // $159 ld bc, len
        0xCD, 0x6D, 0x01,                            // $15C call SEND
        0x21, lo(STATUS_AT), hi(STATUS_AT),          // $15F ld hl, STATUS
        0x11, 0x00, 0xD0,                            // $162 ld de, $D000
        0x01, 0x0A, 0x00,                            // $165 ld bc, 10
        0xCD, 0x6D, 0x01,                            // $168 call SEND
        0x18, 0xF2,                                  // $16B jr $15F
        0x2A,                                        // $16D SEND: ld a, [hl+]
        0xE0, 0x01,                                  //      ldh [SB], a
        0x3E, 0x81,                                  //      ld a, $81
        0xE0, 0x02,                                  //      ldh [SC], a
        0xF0, 0x02,                                  // $174 ldh a, [SC]
        0xCB, 0x7F,                                  //      bit 7, a
        0x20, 0xFA,                                  //      jr nz, $174
        0xF0, 0x01,                                  //      ldh a, [SB]
        0x12,                                        //      ld [de], a
        0x13,                                        //      inc de
        0x0B,                                        //      dec bc
        0x78,                                        //      ld a, b
        0xB1,                                        //      or c
        0x20, 0xEA,                                  //      jr nz, SEND
        0xC9,                                        //      ret
    ];
    rom[0x0150..0x0150 + code.len()].copy_from_slice(&code);
    let status = packet(CMD_STATUS, false, &[]);
    rom[usize::from(STATUS_AT)..usize::from(STATUS_AT) + 10].copy_from_slice(&status);
    rom[usize::from(TABLE_AT)..usize::from(TABLE_AT) + table.len()].copy_from_slice(table);
    rom
}

#[test]
fn a_game_boy_master_prints_through_the_link() {
    // End to end: a real core runs a ROM that clocks INIT, DATA, empty DATA,
    // PRINT and STATUS out as serial master; the link pump answers each byte
    // on the same transfer. The poll loop then waits out the busy state.
    let img = band(0x55, 0x33);
    let mut table = packet(CMD_INIT, false, &[]);
    table.extend(packet(CMD_DATA, false, &img));
    table.extend(packet(CMD_DATA, false, &[]));
    table.extend(packet(CMD_PRINT, false, &[1, 0x01, 0xE4, 0x40]));
    table.extend(packet(CMD_STATUS, false, &[]));
    let dir = scratch("e2e");
    let mut gb = slopgb_core::GameBoy::new(slopgb_core::Model::Dmg, printer_driver_rom(&table))
        .expect("test ROM");
    let mut link = crate::link::Link::new();
    link.attach_printer(&mut gb, dir.0.clone());
    assert!(link.is_connected() && link.is_printer());
    // The poll replies land at $D008/$D009: clear the power-on RAM there.
    gb.debug_write(0xD008, 0);
    gb.debug_write(0xD009, 0);

    let mut statuses = Vec::new();
    for _ in 0..600 {
        let target = gb.frame_count() + 1;
        while gb.frame_count() < target {
            gb.run_slice(4096);
            link.pump(&mut gb);
        }
        let s = gb.peek_no_io(0xD009);
        if gb.peek_no_io(0xD008) == 0x81 && statuses.last() != Some(&s) {
            statuses.push(s);
        }
        if statuses.last() == Some(&0x04) {
            break;
        }
    }
    let at = |i: usize| gb.peek_no_io(0xC000 + i as u16);
    let tails: Vec<(u8, u8)> = [10, 660, 670, 684, 694]
        .iter()
        .map(|&end| (at(end - 2), at(end - 1)))
        .collect();
    assert_eq!(
        tails,
        [
            (0x81, 0x00),
            (0x81, 0x00),
            (0x81, 0x08),
            (0x81, 0x08),
            (0x81, 0x06)
        ],
        "INIT, DATA, empty DATA, PRINT, STATUS replies (back-to-back, as the Camera sends)"
    );
    assert_eq!(statuses, [0x06, 0x04], "busy while printing, then done");
    let files = printouts(&dir.0);
    assert_eq!(files.len(), 1);
    let (w, h, px) = decode_png(&std::fs::read(&files[0]).unwrap());
    assert_eq!((w, h), (WIDTH, 16 + FEED_LINES));
    assert_eq!(px[..16 * WIDTH], render(&img, 0xE4, 0x40)[..]);
    link.disconnect(&mut gb);
    assert!(!link.is_connected() && !gb.link_connected());
}
