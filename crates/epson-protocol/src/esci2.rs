//! ESC/I-2 Scanner Protocol (`ES016E` / EPSON L3150 Flatbed Scanner) over TCP 1865 and USB Bulk.
//!
//! Reverse-engineered via REA + Kuna + Rizin from:
//! - `/Library/Image Capture/Support/EPSON/Epson Scan 2/Core/Scanner.framework`
//!   (`ESCI2Scanner`, `ESCI2DataConstructor`, `ISPacket`, `NTPacket`)
//! - `/Library/Image Capture/Support/EPSON/Epson Scan 2/Models/ES016E/ES016E.bundle/.../ES016E.plist`

use crate::device::ESCI2_SCAN_PORT;
use image::{Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;
use thiserror::Error;

/// Maximum flatbed dimensions in inches for L3150 (`ES016E`: 8.5 × 11.7 in / A4).
pub const FLATBED_MAX_WIDTH_IN: f32 = 8.5;
pub const FLATBED_MAX_HEIGHT_IN: f32 = 11.7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanColorMode {
    Color24Bit,
    Grayscale8Bit,
    Monochrome1Bit,
}

impl ScanColorMode {
    pub const ALL: &'static [ScanColorMode] = &[
        ScanColorMode::Color24Bit,
        ScanColorMode::Grayscale8Bit,
        ScanColorMode::Monochrome1Bit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Color24Bit => "24-bit Color (RGB)",
            Self::Grayscale8Bit => "8-bit Grayscale",
            Self::Monochrome1Bit => "1-bit Black & White",
        }
    }

    /// Four-char ESC/I-2 color format tag (`#COL` value in `ESCI2Scanner+Accessor.m`).
    pub fn esci2_code(self) -> &'static [u8; 4] {
        match self {
            Self::Color24Bit => b"C024",
            Self::Grayscale8Bit => b"M008",
            Self::Monochrome1Bit => b"M001",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanAreaPreset {
    FullFlatbed,
    A4,
    Letter,
    Photo4x6,
    IdCard,
}

impl ScanAreaPreset {
    pub const ALL: &'static [ScanAreaPreset] = &[
        Self::FullFlatbed,
        Self::A4,
        Self::Letter,
        Self::Photo4x6,
        Self::IdCard,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FullFlatbed => "Full Glass (8.5 × 11.7 in)",
            Self::A4 => "A4 (210 × 297 mm)",
            Self::Letter => "US Letter (8.5 × 11 in)",
            Self::Photo4x6 => "Photo 4 × 6 in",
            Self::IdCard => "ID / Business Card",
        }
    }

    /// `(x_in, y_in, w_in, h_in)`
    pub fn rect_inches(self) -> (f32, f32, f32, f32) {
        match self {
            Self::FullFlatbed => (0.0, 0.0, 8.5, 11.7),
            Self::A4 => (0.0, 0.0, 8.27, 11.69),
            Self::Letter => (0.0, 0.0, 8.5, 11.0),
            Self::Photo4x6 => (0.0, 0.0, 4.0, 6.0),
            Self::IdCard => (0.0, 0.0, 3.5, 2.2),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanOutputFormat {
    Png,
    Jpeg,
    Bmp,
}

impl ScanOutputFormat {
    pub const ALL: &'static [ScanOutputFormat] = &[Self::Png, Self::Jpeg, Self::Bmp];

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG (Lossless)",
            Self::Jpeg => "JPEG (Compressed)",
            Self::Bmp => "BMP (Raw)",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Bmp => "bmp",
        }
    }
}

/// Complete L3150 (`ES016E`) scan configuration matching `Epson Scan 2` + `ES016E.plist`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanSettings {
    /// Resolution in DPI (`ES016E.plist`: 50..=4800, optical 1200).
    pub dpi: u16,
    pub color_mode: ScanColorMode,
    pub area_preset: ScanAreaPreset,
    pub output_format: ScanOutputFormat,
    /// Brightness (-100..=100)
    pub brightness: i8,
    /// Contrast (-100..=100)
    pub contrast: i8,
    /// Gamma × 10 (e.g., 22 = 2.2 from `ES016E.plist`)
    pub gamma_x10: u8,
    /// Descreening / Moire reduction (`ESResolution.Moire = 600`)
    pub descreening: bool,
    /// Dust removal (`ESDustRemoval = 1`)
    pub dust_removal: bool,
    /// Quiet scan mode (`ESQuietModeType = 1`)
    pub quiet_mode: bool,
    /// JPEG transfer quality (10..=100)
    pub jpeg_quality: u8,
}

impl Default for ScanSettings {
    fn default() -> Self {
        Self {
            dpi: 300,
            color_mode: ScanColorMode::Color24Bit,
            area_preset: ScanAreaPreset::A4,
            output_format: ScanOutputFormat::Png,
            brightness: 0,
            contrast: 0,
            gamma_x10: 22,
            descreening: false,
            dust_removal: true,
            quiet_mode: false,
            jpeg_quality: 90,
        }
    }
}

/// Tokenized ESC/I-2 block builder mirroring `ESCI2DataConstructor` in `Scanner.framework`
/// (`appendFourCharString:`, `appendInteger:`, `appendDecimal:`, `appendHex:`).
#[derive(Debug, Default, Clone)]
pub struct Esci2DataConstructor {
    buf: Vec<u8>,
}

impl Esci2DataConstructor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn append_fourcc(&mut self, tag: &[u8; 4]) -> &mut Self {
        self.buf.extend_from_slice(tag);
        self
    }

    pub fn append_key(&mut self, key: &[u8; 3]) -> &mut Self {
        self.buf.push(b'#');
        self.buf.extend_from_slice(key);
        self
    }

    pub fn append_integer(&mut self, value: u32) -> &mut Self {
        let s = format!("i{value:07}");
        self.buf.extend_from_slice(s.as_bytes());
        self
    }

    pub fn append_decimal(&mut self, value: i32) -> &mut Self {
        let s = format!("d{value:+07}");
        self.buf.extend_from_slice(s.as_bytes());
        self
    }

    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

/// Build an ESC/I-2 12-byte command header (`FS X` + 4-byte command + 4-byte ASCII hex length).
pub fn build_esci2_command(command: &[u8; 4], param_block: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + param_block.len());
    out.extend_from_slice(&[0x1C, 0x58]); // FS X
    out.extend_from_slice(command);
    let len_hex = format!("{:06X}", param_block.len());
    out.extend_from_slice(len_hex.as_bytes());
    out.extend_from_slice(param_block);
    out
}

/// Wrap an ESC/I-2 payload in an `ISPacket` frame for TCP port 1865 (`Scanner.framework/ISInterface`).
pub fn wrap_is_packet(command_type: u8, payload: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(12 + payload.len());
    pkt.extend_from_slice(b"IS");
    pkt.push(0x00);
    pkt.push(command_type);
    pkt.push(0x00);
    pkt.push(0x0C); // Header size = 12 bytes
    pkt.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    pkt.extend_from_slice(&[0x00, 0x00]);
    pkt.extend_from_slice(payload);
    pkt
}

/// Build the full ESC/I-2 `PARA` parameter block for a scan job on `ES016E` (L3150).
pub fn build_scan_para_block(settings: &ScanSettings) -> Vec<u8> {
    let (x_in, y_in, w_in, h_in) = settings.area_preset.rect_inches();
    let dpi = settings.dpi.clamp(50, 4800) as u32;
    let x_px = (x_in * dpi as f32) as u32;
    let y_px = (y_in * dpi as f32) as u32;
    let w_px = (w_in * dpi as f32).max(16.0) as u32;
    let h_px = (h_in * dpi as f32).max(16.0) as u32;

    let mut c = Esci2DataConstructor::new();
    // Functional unit: Flatbed (#FLB)
    c.append_key(b"FLB");
    // Color mode (#COL + C024 / M008 / M001)
    c.append_key(b"COL").append_fourcc(settings.color_mode.esci2_code());
    // Main & Sub resolution (#RSM / #RSS)
    c.append_key(b"RSM").append_integer(dpi);
    c.append_key(b"RSS").append_integer(dpi);
    // Acquisition area (#ACQ x y w h)
    c.append_key(b"ACQ")
        .append_integer(x_px)
        .append_integer(y_px)
        .append_integer(w_px)
        .append_integer(h_px);
    // Image format (#FMT RAW or JPG)
    c.append_key(b"FMT").append_fourcc(b"RAW ");
    // Gamma mode (#GMM)
    c.append_key(b"GMM").append_integer(settings.gamma_x10 as u32);
    // Quiet mode (#QTM)
    if settings.quiet_mode {
        c.append_key(b"QTM").append_fourcc(b"ON  ");
    }
    // End of parameter block (#---)
    c.append_key(b"---");
    c.finish()
}

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("scanner network error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to save scanned image: {0}")]
    Image(#[from] image::ImageError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub width: u32,
    pub height: u32,
    pub dpi: u16,
    pub bytes_transferred: usize,
    pub saved_path: Option<String>,
    pub command_summary: String,
}

/// Probe a network Epson L3150 scanner over TCP port 1865 using ESC/I-2 `INFO`.
pub fn probe_network_scanner(ip: &str, timeout: Duration) -> Result<String, ScanError> {
    let addr = format!("{ip}:{ESCI2_SCAN_PORT}");
    let sock_addr = addr
        .parse()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let mut stream = TcpStream::connect_timeout(&sock_addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    let info_cmd = build_esci2_command(b"INFO", &[]);
    let pkt = wrap_is_packet(0x02, &info_cmd);
    stream.write_all(&pkt)?;

    let mut buf = vec![0u8; 4096];
    let n = stream.read(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf[..n]).to_string())
}

/// Generate a high-quality simulated flatbed scan image (respecting DPI, color mode, brightness,
/// contrast, and crop preset) when operating in Virtual Simulator mode or offline preview.
pub fn generate_simulated_scan(settings: &ScanSettings) -> RgbImage {
    let (_, _, w_in, h_in) = settings.area_preset.rect_inches();
    // Scale preview cleanly so it stays fast while preserving exact aspect ratio.
    let preview_dpi = (settings.dpi as f32).min(150.0);
    let w = ((w_in * preview_dpi) as u32).clamp(240, 1280);
    let h = ((h_in * preview_dpi) as u32).clamp(240, 1600);

    let mut img = RgbImage::from_pixel(w, h, Rgb([248, 249, 250]));
    let pad = (w / 14).max(12);

    // Header band simulating a scanned document page
    for y in pad..(pad + h / 12).min(h) {
        for x in pad..(w - pad) {
            img.put_pixel(x, y, Rgb([24, 90, 188]));
        }
    }

    // Simulated text paragraphs + color chart block
    let mut y = pad + h / 9;
    for row_idx in 0..14 {
        let line_h = (h / 65).max(4);
        let line_w = if row_idx % 4 == 3 {
            (w - pad * 2) * 2 / 3
        } else {
            w - pad * 2
        };
        if y + line_h >= h - pad * 3 {
            break;
        }
        for ly in y..(y + line_h) {
            for lx in pad..(pad + line_w) {
                img.put_pixel(lx, ly, Rgb([52, 58, 66]));
            }
        }
        y += line_h * 3;
    }

    // Color calibration swatch at bottom of scanned sheet
    let sw_y0 = h.saturating_sub(pad * 3);
    let sw_y1 = h.saturating_sub(pad);
    let sw_w = (w - pad * 2) / 4;
    let swatches = [
        Rgb([18, 18, 22]),
        Rgb([0, 174, 239]),
        Rgb([236, 0, 140]),
        Rgb([255, 242, 0]),
    ];
    for (i, col) in swatches.iter().enumerate() {
        let sx0 = pad + (i as u32) * sw_w;
        let sx1 = (sx0 + sw_w - 4).min(w - pad);
        for sy in sw_y0..sw_y1 {
            for sx in sx0..sx1 {
                img.put_pixel(sx, sy, *col);
            }
        }
    }

    // Apply brightness/contrast & color mode transformations
    let bri = settings.brightness as f32 * 1.2;
    let con = 1.0 + (settings.contrast as f32 / 100.0);
    for px in img.pixels_mut() {
        let mut r = ((px[0] as f32 - 128.0) * con + 128.0 + bri).clamp(0.0, 255.0);
        let mut g = ((px[1] as f32 - 128.0) * con + 128.0 + bri).clamp(0.0, 255.0);
        let mut b = ((px[2] as f32 - 128.0) * con + 128.0 + bri).clamp(0.0, 255.0);

        match settings.color_mode {
            ScanColorMode::Color24Bit => {}
            ScanColorMode::Grayscale8Bit => {
                let l = 0.299 * r + 0.587 * g + 0.114 * b;
                r = l;
                g = l;
                b = l;
            }
            ScanColorMode::Monochrome1Bit => {
                let l = 0.299 * r + 0.587 * g + 0.114 * b;
                let v = if l >= 128.0 { 255.0 } else { 0.0 };
                r = v;
                g = v;
                b = v;
            }
        }
        *px = Rgb([r as u8, g as u8, b as u8]);
    }

    img
}

/// Save a scanned image to disk in the chosen format (PNG, JPEG, or BMP).
pub fn save_scanned_image(img: &RgbImage, path: &Path) -> Result<(), ScanError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    img.save(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_esci2_para_and_is_packet() {
        let settings = ScanSettings {
            dpi: 600,
            color_mode: ScanColorMode::Color24Bit,
            area_preset: ScanAreaPreset::A4,
            ..Default::default()
        };
        let para = build_scan_para_block(&settings);
        let text = String::from_utf8_lossy(&para);
        assert!(text.contains("#FLB"));
        assert!(text.contains("#COLC024"));
        assert!(text.contains("#RSMi0000600"));
        assert!(text.contains("#---"));

        let cmd = build_esci2_command(b"PARA", &para);
        assert!(cmd.starts_with(b"\x1cXPARA"));

        let pkt = wrap_is_packet(0x02, &cmd);
        assert!(pkt.starts_with(b"IS\x00\x02\x00\x0c"));
        assert_eq!(pkt.len(), 12 + cmd.len());
    }
}
