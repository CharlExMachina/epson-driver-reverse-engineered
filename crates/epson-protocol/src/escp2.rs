//! ESC/P2 print command encoder, CMYK Floyd-Steinberg halftoner, and PackBits RLE compressor
//! for the EPSON L3150 Series.
//!
//! Sequence verified via REA + Kuna from `ESCPLib`:
//! - `CLFPESCP2CommandManager::SendJobInitializeCommand` (`0x7d7b8`)
//! - `CLFPESCP2CommandManager::SendPrintSettingCommand` (`0x7db34`)
//! - `CESCP2RasterManager::WriteRasterData` (`0x879cc`)
//! - `EP18C0405A.data/PrinterInfo.xml` & `EP1804AA1.cmd/SNVer3.cmd`

use crate::device::{BASE_RESOLUTION_DPI, InkColor, MediaType, PaperSize, PrintQuality};
use crate::maintenance::{EJL_HEADER, REMOTE1_ENTER, REMOTE1_EXIT, encode_ti_timestamp};
use image::{Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Escp2Error {
    #[error("failed to open or decode image: {0}")]
    Image(#[from] image::ImageError),
    #[error("empty raster page ({width}x{height})")]
    EmptyImage { width: u32, height: u32 },
}

/// Complete set of L3150 print job options matching every control in `EPSON_L3150_Series.ppd`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrintSettings {
    pub paper_size: PaperSize,
    pub media_type: MediaType,
    pub quality: PrintQuality,
    pub grayscale: bool,
    pub borderless: bool,
    /// Borderless expansion (`EPIJ_exmg`: 0 = Min, 1 = Mid, 2 = Max).
    pub borderless_expansion: u8,
    /// High-speed bidirectional printing (`EPIJ_OPT_Bi_D`).
    pub high_speed_bidir: bool,
    /// Quiet Mode (`EPIJ_Silt`).
    pub quiet_mode: bool,
    /// Mirror image horizontally (`EPIJ_Hori`).
    pub mirror_image: bool,
    /// Thick paper & envelopes platen gap (`EPIJ_PGEx`).
    pub thick_paper: bool,
    /// Skip blank pages (`EPIJ_BSSv`).
    pub skip_blank_page: bool,
    /// Color adjustments (-25..=25, matching `EPIJ_Brit`/`Cont`/`Satu`/`Cyan`/`Mage`/`Yell`).
    pub brightness: i8,
    pub contrast: i8,
    pub saturation: i8,
    pub cyan_shift: i8,
    pub magenta_shift: i8,
    pub yellow_shift: i8,
    pub copies: u8,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            paper_size: PaperSize::A4,
            media_type: MediaType::PlainPaper,
            quality: PrintQuality::Standard,
            grayscale: false,
            borderless: false,
            borderless_expansion: 2,
            high_speed_bidir: true,
            quiet_mode: false,
            mirror_image: false,
            thick_paper: false,
            skip_blank_page: false,
            brightness: 0,
            contrast: 0,
            saturation: 0,
            cyan_shift: 0,
            magenta_shift: 0,
            yellow_shift: 0,
            copies: 1,
        }
    }
}

/// PackBits / TIFF RLE compression used by ESC/P2 `ESC i` (`RasterCompressType = 0`).
///
/// Control byte `n`:
/// - `0..=127`: copy the next `n + 1` literal bytes
/// - `-1..-127` (`129..=255`): repeat the following byte `1 - n` times
pub fn packbits_encode(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() + input.len() / 64 + 4);
    let mut i = 0;
    while i < input.len() {
        // Check for a run of identical bytes (length >= 3 or 2 at end).
        let mut run = 1;
        while i + run < input.len() && run < 128 && input[i + run] == input[i] {
            run += 1;
        }
        if run >= 3 {
            out.push((1i16 - run as i16) as i8 as u8);
            out.push(input[i]);
            i += run;
        } else {
            let start = i;
            let mut lit = 0;
            while i < input.len() && lit < 128 {
                let mut next_run = 1;
                while i + next_run < input.len()
                    && next_run < 3
                    && input[i + next_run] == input[i]
                {
                    next_run += 1;
                }
                if next_run >= 3 && lit > 0 {
                    break;
                }
                i += 1;
                lit += 1;
            }
            out.push((lit - 1) as u8);
            out.extend_from_slice(&input[start..start + lit]);
        }
    }
    out
}

/// Decompress PackBits RLE (used in round-trip unit tests and protocol diagnostics).
pub fn packbits_decode(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < input.len() {
        let ctrl = input[i] as i8;
        i += 1;
        if ctrl >= 0 {
            let count = (ctrl as usize) + 1;
            let end = (i + count).min(input.len());
            out.extend_from_slice(&input[i..end]);
            i = end;
        } else if ctrl != -128 && i < input.len() {
            let count = (1i16 - ctrl as i16) as usize;
            let val = input[i];
            i += 1;
            out.resize(out.len() + count, val);
        }
    }
    out
}

/// Emit the ESC/P2 job initialization + Remote1 header (`SendJobInitializeCommand`).
pub fn encode_job_header(settings: &PrintSettings, job_name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    out.extend_from_slice(EJL_HEADER);
    out.extend_from_slice(REMOTE1_ENTER);
    out.extend_from_slice(&encode_ti_timestamp());

    // JS (Job Start)
    out.extend_from_slice(b"JS\x04\x00\x00\x00\x00\x00");

    // JH (Job Header with ASCII job name, JHCommandSpec = 1)
    let name_bytes: Vec<u8> = job_name.bytes().take(32).collect();
    let jh_len = (2 + name_bytes.len()) as u16;
    out.extend_from_slice(b"JH");
    out.extend_from_slice(&jh_len.to_le_bytes());
    out.push(0x00);
    out.push(0x00);
    out.extend_from_slice(&name_bytes);

    // SN (Select Media Type via SNVer3.cmd wire code)
    out.extend_from_slice(b"SN\x03\x00\x00\x00");
    out.push(settings.media_type.sn_wire_id());

    // MI (Media Info: paper path + quality flags)
    out.extend_from_slice(b"MI\x04\x00\x00\x01");
    out.push(if settings.borderless { 0x01 } else { 0x00 });
    out.push(if settings.quiet_mode { 0x01 } else { 0x00 });

    // PP (Paper Path from CommandSpec.xml: Command_PPm1Value = 1, Command_PPm2Value = 0)
    out.extend_from_slice(b"PP\x03\x00\x00\x01\x00");

    // US (User Settings: platen gap / thick paper)
    if settings.thick_paper {
        out.extend_from_slice(b"US\x03\x00\x00\x02\x01");
    }

    out.extend_from_slice(REMOTE1_EXIT);
    out
}

/// Emit the ESC/P2 page setup sequence matching `CLFPESCP2CommandManager::SendPrintSettingCommand`.
pub fn encode_page_header(settings: &PrintSettings) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    let (h_dpi, v_dpi) = settings.quality.dpi();
    let (w_360, h_360) = settings.paper_size.size_360dpi();

    // 1. SendInitialCommand: ESC @
    out.extend_from_slice(b"\x1b@");

    // 2. SendEnterGraphicCommand: ESC ( G 01 00 01
    out.extend_from_slice(b"\x1b(G\x01\x00\x01");

    // 3. SendUnitCommand: ESC ( U 05 00 P V H base_lo base_hi
    // Base resolution = 360 (0x0168) or 1440 (0x05A0) for higher DPIs.
    let base = BASE_RESOLUTION_DPI.max(h_dpi.max(v_dpi));
    let p_div = (base / BASE_RESOLUTION_DPI).max(1) as u8;
    let v_div = (base / v_dpi).max(1) as u8;
    let h_div = (base / h_dpi).max(1) as u8;
    out.extend_from_slice(b"\x1b(U\x05\x00");
    out.push(p_div);
    out.push(v_div);
    out.push(h_div);
    out.extend_from_slice(&base.to_le_bytes());

    // 4. SendUniDCommand: ESC U <0 = Bi-D, 1 = Uni-D>
    out.extend_from_slice(b"\x1bU");
    out.push(if settings.high_speed_bidir && !settings.quiet_mode { 0 } else { 1 });

    // 5. SendColorModeCommand: ESC ( K 02 00 00 <1=Mono, 2=Color>
    out.extend_from_slice(b"\x1b(K\x02\x00\x00");
    out.push(if settings.grayscale { 1 } else { 2 });

    // 6. SendMicroWeaveCommand: ESC ( i 01 00 <1=on>
    out.extend_from_slice(b"\x1b(i\x01\x00\x01");

    // 7. SendDotSizeCommand: ESC ( e 02 00 00 <dot_size>
    out.extend_from_slice(b"\x1b(e\x02\x00\x00");
    out.push(settings.quality.dot_size_code());

    // 8. SendResolutionCommand: ESC ( D 04 00 base_lo base_hi v_div h_div
    out.extend_from_slice(b"\x1b(D\x04\x00");
    out.extend_from_slice(&base.to_le_bytes());
    out.push(v_div);
    out.push(h_div);

    // 9. SendPageFormat: ESC ( C (page length), ESC ( c (top/bottom margins), ESC ( S (width/height)
    let scale = (base / BASE_RESOLUTION_DPI) as u32;
    let page_w = w_360 * scale;
    let page_h = h_360 * scale;
    let top_margin = if settings.borderless { 0u32 } else { 42 * scale };
    let bottom_margin = if settings.borderless { page_h } else { page_h.saturating_sub(42 * scale) };

    out.extend_from_slice(b"\x1b(C\x04\x00");
    out.extend_from_slice(&page_h.to_le_bytes());

    out.extend_from_slice(b"\x1b(c\x08\x00");
    out.extend_from_slice(&top_margin.to_le_bytes());
    out.extend_from_slice(&bottom_margin.to_le_bytes());

    out.extend_from_slice(b"\x1b(S\x08\x00");
    out.extend_from_slice(&page_w.to_le_bytes());
    out.extend_from_slice(&page_h.to_le_bytes());

    out
}

/// Emit the ESC/P2 page & job trailer (`SendPageTerminateCommand` + `JE`).
pub fn encode_job_footer() -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.push(0x0C); // Form Feed
    out.extend_from_slice(b"\x1b@\x1b@");
    out.extend_from_slice(REMOTE1_ENTER);
    out.extend_from_slice(b"LD\x00\x00");
    out.extend_from_slice(REMOTE1_EXIT);
    out.extend_from_slice(b"\x1b@\x1b@");
    out.extend_from_slice(REMOTE1_ENTER);
    out.extend_from_slice(b"JE\x01\x00\x00");
    out.extend_from_slice(REMOTE1_EXIT);
    out
}

/// Convert an RGB image into a complete ready-to-transmit ESC/P2 byte stream for the L3150.
///
/// Applies:
/// - Optional horizontal mirror (`mirror_image`)
/// - Brightness / Contrast / Saturation / CMY balance adjustments
/// - Floyd-Steinberg error-diffusion dithering to 1-bit CMYK (or 1-bit K in grayscale)
/// - Blank-row skipping with `ESC ( v` relative vertical advances
/// - PackBits RLE compressed `ESC i` raster commands
pub fn encode_rgb_image_to_escp2(
    img: &RgbImage,
    settings: &PrintSettings,
    job_name: &str,
) -> Result<Vec<u8>, Escp2Error> {
    let width = img.width() as usize;
    let height = img.height() as usize;
    if width == 0 || height == 0 {
        return Err(Escp2Error::EmptyImage {
            width: img.width(),
            height: img.height(),
        });
    }

    // Check blank page skip
    if settings.skip_blank_page
        && img.pixels().all(|p| p[0] >= 252 && p[1] >= 252 && p[2] >= 252)
    {
        return Ok(Vec::new());
    }

    let mut out = Vec::with_capacity(width * height / 4 + 512);
    out.extend_from_slice(&encode_job_header(settings, job_name));

    let copies = settings.copies.max(1);
    let row_bytes = width.div_ceil(8);

    // Precompute CMYK 1-bit dithered planes per scanline.
    let channels: &[InkColor] = if settings.grayscale {
        &[InkColor::Black]
    } else {
        &[InkColor::Black, InkColor::Cyan, InkColor::Magenta, InkColor::Yellow]
    };

    // Error diffusion buffers [channel][x] for current & next scanline.
    let mut err_cur = vec![vec![0.0f32; width + 2]; channels.len()];
    let mut err_nxt = vec![vec![0.0f32; width + 2]; channels.len()];
    let mut page_body = Vec::with_capacity(height * row_bytes);

    let mut pending_skip_lines: u32 = 0;

    for y in 0..height {
        for buf in &mut err_nxt {
            buf.fill(0.0);
        }

        let mut plane_rows = vec![vec![0u8; row_bytes]; channels.len()];
        let mut row_has_ink = false;

        for x in 0..width {
            let src_x = if settings.mirror_image { width - 1 - x } else { x };
            let px = img.get_pixel(src_x as u32, y as u32);
            let (c, m, yel, k) = rgb_to_adjusted_cmyk(px, settings);

            let vals: &[f32] = if settings.grayscale {
                &[k]
            } else {
                &[k, c, m, yel]
            };

            for (ch_idx, &val) in vals.iter().enumerate() {
                let adjusted = (val + err_cur[ch_idx][x + 1]).clamp(0.0, 1.0);
                let dot = if adjusted >= 0.5 { 1.0 } else { 0.0 };
                let quant_err = adjusted - dot;

                if dot > 0.5 {
                    plane_rows[ch_idx][x / 8] |= 0x80 >> (x % 8);
                    row_has_ink = true;
                }

                // Floyd-Steinberg diffusion kernel: 7/16 right, 3/16 bl, 5/16 b, 1/16 br
                err_cur[ch_idx][x + 2] += quant_err * (7.0 / 16.0);
                err_nxt[ch_idx][x] += quant_err * (3.0 / 16.0);
                err_nxt[ch_idx][x + 1] += quant_err * (5.0 / 16.0);
                err_nxt[ch_idx][x + 2] += quant_err * (1.0 / 16.0);
            }
        }

        std::mem::swap(&mut err_cur, &mut err_nxt);

        if !row_has_ink {
            pending_skip_lines += 1;
            continue;
        }

        if pending_skip_lines > 0 {
            // ESC ( v 04 00 <delta_le32> — relative vertical advance
            page_body.extend_from_slice(b"\x1b(v\x04\x00");
            page_body.extend_from_slice(&pending_skip_lines.to_le_bytes());
            pending_skip_lines = 0;
        }

        // Reset horizontal position to left margin: ESC ( $ 04 00 00 00 00 00
        page_body.extend_from_slice(b"\x1b($\x04\x00\x00\x00\x00\x00");

        for (ch_idx, &color) in channels.iter().enumerate() {
            let row = &plane_rows[ch_idx];
            if row.iter().all(|&b| b == 0) {
                continue;
            }
            let compressed = packbits_encode(row);
            // ESC i <color> <compress=1> <bpp=1> <row_bytes_le16> <lines=1_le16> <data>
            page_body.extend_from_slice(b"\x1bi");
            page_body.push(color.escp2_plane_id());
            page_body.push(0x01); // RLE PackBits compressed
            page_body.push(0x01); // 1 bit per pixel
            page_body.extend_from_slice(&(row_bytes as u16).to_le_bytes());
            page_body.extend_from_slice(&1u16.to_le_bytes());
            page_body.extend_from_slice(&compressed);
        }

        // Advance 1 vertical raster step
        page_body.extend_from_slice(b"\x1b(v\x04\x00\x01\x00\x00\x00");
    }

    for copy_idx in 0..copies {
        out.extend_from_slice(&encode_page_header(settings));
        out.extend_from_slice(&page_body);
        if copy_idx + 1 < copies {
            out.push(0x0C);
        }
    }

    out.extend_from_slice(&encode_job_footer());
    Ok(out)
}

fn rgb_to_adjusted_cmyk(px: &Rgb<u8>, s: &PrintSettings) -> (f32, f32, f32, f32) {
    let mut r = px[0] as f32 / 255.0;
    let mut g = px[1] as f32 / 255.0;
    let mut b = px[2] as f32 / 255.0;

    // Brightness (-25..=25 -> -0.25..=0.25)
    let bri = s.brightness as f32 / 100.0;
    // Contrast (-25..=25 -> factor 0.5..=1.5)
    let con = 1.0 + (s.contrast as f32 / 50.0);
    r = ((r - 0.5) * con + 0.5 + bri).clamp(0.0, 1.0);
    g = ((g - 0.5) * con + 0.5 + bri).clamp(0.0, 1.0);
    b = ((b - 0.5) * con + 0.5 + bri).clamp(0.0, 1.0);

    // Saturation adjustment
    if s.saturation != 0 {
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        let sat = 1.0 + (s.saturation as f32 / 50.0);
        r = (luma + (r - luma) * sat).clamp(0.0, 1.0);
        g = (luma + (g - luma) * sat).clamp(0.0, 1.0);
        b = (luma + (b - luma) * sat).clamp(0.0, 1.0);
    }

    if s.grayscale {
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        return (0.0, 0.0, 0.0, (1.0 - luma).clamp(0.0, 1.0));
    }

    let c0 = 1.0 - r;
    let m0 = 1.0 - g;
    let y0 = 1.0 - b;
    let k = c0.min(m0).min(y0);

    let (mut c, mut m, mut y) = if k >= 0.999 {
        (0.0, 0.0, 0.0)
    } else {
        let denom = 1.0 - k;
        ((c0 - k) / denom, (m0 - k) / denom, (y0 - k) / denom)
    };

    c = (c + s.cyan_shift as f32 / 100.0).clamp(0.0, 1.0);
    m = (m + s.magenta_shift as f32 / 100.0).clamp(0.0, 1.0);
    y = (y + s.yellow_shift as f32 / 100.0).clamp(0.0, 1.0);
    (c, m, y, k)
}

/// Generate a crisp built-in L3150 CMYK calibration & alignment test page image (RGB).
pub fn generate_test_page(width: u32, height: u32) -> RgbImage {
    let mut img = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
    let margin = (width / 16).max(8);

    // Border rectangle
    for x in margin..width.saturating_sub(margin) {
        for dy in 0..3 {
            if margin + dy < height {
                img.put_pixel(x, margin + dy, Rgb([20, 20, 20]));
            }
            if height > margin + dy {
                img.put_pixel(x, height - margin - 1 - dy, Rgb([20, 20, 20]));
            }
        }
    }
    for y in margin..height.saturating_sub(margin) {
        for dx in 0..3 {
            if margin + dx < width {
                img.put_pixel(margin + dx, y, Rgb([20, 20, 20]));
            }
            if width > margin + dx {
                img.put_pixel(width - margin - 1 - dx, y, Rgb([20, 20, 20]));
            }
        }
    }

    // 4 horizontal CMYK gradient bars
    let bar_h = (height / 10).max(16);
    let inner_w = width.saturating_sub(margin * 4).max(1);
    let x0 = margin * 2;
    let colors: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],   // Black
        [0.0, 1.0, 1.0],   // Cyan
        [1.0, 0.0, 1.0],   // Magenta
        [1.0, 1.0, 0.0],   // Yellow
    ];

    for (idx, target) in colors.iter().enumerate() {
        let y0 = margin * 2 + (idx as u32) * (bar_h + margin / 2);
        for y in y0..(y0 + bar_h).min(height.saturating_sub(margin)) {
            for x in x0..(x0 + inner_w).min(width.saturating_sub(margin)) {
                let t = (x - x0) as f32 / inner_w as f32;
                let r = ((1.0 - t) * 255.0 + t * (target[0] * 255.0)) as u8;
                let g = ((1.0 - t) * 255.0 + t * (target[1] * 255.0)) as u8;
                let b = ((1.0 - t) * 255.0 + t * (target[2] * 255.0)) as u8;
                img.put_pixel(x, y, Rgb([r, g, b]));
            }
        }
    }

    // Fine resolution crosshair grid at bottom
    let grid_y0 = (height * 2 / 3).min(height.saturating_sub(margin * 2));
    let grid_y1 = height.saturating_sub(margin * 2);
    for y in grid_y0..grid_y1 {
        for x in x0..(x0 + inner_w).min(width.saturating_sub(margin)) {
            if (x - x0) % 16 == 0 || (y - grid_y0) % 16 == 0 {
                img.put_pixel(x, y, Rgb([40, 40, 40]));
            }
        }
    }

    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packbits_roundtrip_mixed_runs_and_literals() {
        let sample: Vec<u8> = vec![
            0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 0xFF, 0xFF, 0xFF, 0xFF, 0xAA, 0xBB, 0xCC,
        ];
        let enc = packbits_encode(&sample);
        let dec = packbits_decode(&enc);
        assert_eq!(dec, sample);
    }

    #[test]
    fn generates_valid_escp2_stream_from_test_page() {
        let img = generate_test_page(128, 96);
        let settings = PrintSettings::default();
        let stream = encode_rgb_image_to_escp2(&img, &settings, "L3150 Test Page").unwrap();
        assert!(stream.starts_with(EJL_HEADER));
        assert!(stream.windows(5).any(|w| w == b"\x1b(G\x01\x00"));
        assert!(stream.windows(3).any(|w| w == b"\x1b(U"));
        assert!(stream.windows(2).any(|w| w == b"\x1bi"));
        assert!(stream.windows(5).any(|w| w == b"JE\x01\x00\x00"));
    }
}
