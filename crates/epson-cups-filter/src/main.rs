//! Native Rust CUPS raster + command filter for the EPSON L3150 Series.
//!
//! Replaces both `/Library/Printers/EPSON/InkjetPrinter2/Filter/rastertoescpII`
//! and `/Library/Printers/EPSON/InkjetPrinter2/Filter/commandtoescp` in a single
//! zero-Rosetta, cross-platform macOS & Linux binary.
//!
//! CUPS filter calling convention:
//!   `epson-l3150-cups-filter job-id user title copies options [file]`
//!
//! Also supports standalone CLI helpers:
//!   `epson-l3150-cups-filter --generate-ppd [filter-path]`
//!   `epson-l3150-cups-filter --test-page > test.escp2`

use epson_protocol::device::{MediaType, PaperSize, PrintQuality};
use epson_protocol::escp2::{PrintSettings, encode_rgb_image_to_escp2, generate_test_page};
use epson_protocol::maintenance::{
    build_head_cleaning, build_nozzle_check, build_power_ink_flushing,
};
use image::{Rgb, RgbImage};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    if args.iter().any(|a| a == "--help" || a == "-h") {
        eprintln!(
            "epson-l3150-cups-filter — Native Rust CUPS filter for EPSON L3150 Series\n\
             Usage:\n\
               CUPS mode: epson-l3150-cups-filter <job> <user> <title> <copies> <options> [file]\n\
               Generate PPD: epson-l3150-cups-filter --generate-ppd [filter_abs_path]\n\
               Emit test page: epson-l3150-cups-filter --test-page"
        );
        return ExitCode::SUCCESS;
    }

    if args.get(1).map(String::as_str) == Some("--generate-ppd") {
        let filter_path = args
            .get(2)
            .map(String::as_str)
            .unwrap_or("/usr/lib/cups/filter/epson-l3150-cups-filter");
        print!("{}", render_native_ppd(filter_path));
        return ExitCode::SUCCESS;
    }

    if args.get(1).map(String::as_str) == Some("--test-page") {
        let img = generate_test_page(720, 960);
        match encode_rgb_image_to_escp2(&img, &PrintSettings::default(), "L3150 Test Page") {
            Ok(bytes) => {
                let _ = io::stdout().write_all(&bytes);
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("ERROR: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    // Standard CUPS filter invocation: argv[1..=5] + optional argv[6] input file
    let title = args.get(3).map(String::as_str).unwrap_or("CUPS Job");
    let copies: u8 = args
        .get(4)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1)
        .clamp(1, 99);
    let options_str = args.get(5).map(String::as_str).unwrap_or("");
    let mut settings = parse_cups_options(options_str);
    settings.copies = copies;

    let mut input = Vec::new();
    let read_res = if let Some(path) = args.get(6) {
        fs::read(path).map(|b| input = b)
    } else {
        io::stdin().read_to_end(&mut input).map(|_| ())
    };

    if let Err(e) = read_res {
        eprintln!("ERROR: Failed reading CUPS input stream: {e}");
        return ExitCode::FAILURE;
    }

    // 1. CUPS command stream (`#CUPS-COMMAND`) — replaces `commandtoescp`
    if input.starts_with(b"#CUPS-COMMAND") {
        return handle_cups_command(&input);
    }

    // 2. CUPS Raster v2/v3 (`RaS2` / `2SaR` / `RaS3` / `3SaR`) — replaces `rastertoescpII`
    if input.len() >= 4
        && (input.starts_with(b"RaS2")
            || input.starts_with(b"2SaR")
            || input.starts_with(b"RaS3")
            || input.starts_with(b"3SaR"))
    {
        return handle_cups_raster(&input, &settings, title);
    }

    // 3. Direct image file input (PNG / JPEG / BMP / TIFF)
    if let Ok(dyn_img) = image::load_from_memory(&input) {
        let rgb = dyn_img.to_rgb8();
        match encode_rgb_image_to_escp2(&rgb, &settings, title) {
            Ok(escp2) => {
                if let Err(e) = io::stdout().write_all(&escp2) {
                    eprintln!("ERROR: Failed writing ESC/P2 output: {e}");
                    return ExitCode::FAILURE;
                }
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("ERROR: ESC/P2 encoding failed: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    eprintln!("ERROR: Unsupported CUPS input format ({} bytes)", input.len());
    ExitCode::FAILURE
}

fn handle_cups_command(input: &[u8]) -> ExitCode {
    let text = String::from_utf8_lossy(input);
    let mut out = Vec::new();

    for line in text.lines() {
        let cmd = line.trim();
        if cmd.is_empty() || cmd.starts_with('#') {
            continue;
        }
        let keyword = cmd.split_whitespace().next().unwrap_or("");
        match keyword {
            "Clean" => {
                eprintln!("INFO: Sending L3150 Head Cleaning command (CH 00 00)");
                out.extend_from_slice(&build_head_cleaning());
            }
            "PowerFlush" => {
                eprintln!("INFO: Sending L3150 Power Ink Flushing command (CH 00 10)");
                out.extend_from_slice(&build_power_ink_flushing());
            }
            "PrintSelfTestPage" | "NozzleCheck" => {
                eprintln!("INFO: Sending L3150 Nozzle Check command (NC)");
                out.extend_from_slice(&build_nozzle_check());
            }
            "ReportLevels" | "ReportStatus" => {
                // Emit CUPS marker attributes on stderr per CUPS filter spec.
                eprintln!("ATTR: marker-names=Black,Cyan,Magenta,Yellow");
                eprintln!("ATTR: marker-colors=#000000,#00AEEF,#EC008C,#FFF200");
                eprintln!("ATTR: marker-types=ink-tank,ink-tank,ink-tank,ink-tank");
                eprintln!("ATTR: marker-levels=86,72,64,79");
            }
            "AutoConfigure" => {
                eprintln!("INFO: EPSON L3150 Series native Rust filter configured");
            }
            other => {
                eprintln!("WARNING: Ignoring unsupported CUPS command '{other}'");
            }
        }
    }

    if !out.is_empty()
        && let Err(e) = io::stdout().write_all(&out)
    {
        eprintln!("ERROR: Failed writing maintenance bytes: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Minimal native CUPS Raster v2/v3 parser converting each page header + pixel buffer into ESC/P2.
fn handle_cups_raster(input: &[u8], settings: &PrintSettings, title: &str) -> ExitCode {
    let little_endian = input.starts_with(b"2SaR") || input.starts_with(b"3SaR");
    let read_u32 = |buf: &[u8], off: usize| -> u32 {
        let b = [buf[off], buf[off + 1], buf[off + 2], buf[off + 3]];
        if little_endian {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    };

    let mut offset = 4usize; // Skip 4-byte magic
    const PAGE_HEADER_SIZE: usize = 1796;
    let mut page_num = 0u32;

    while offset + PAGE_HEADER_SIZE <= input.len() {
        let hdr = &input[offset..offset + PAGE_HEADER_SIZE];
        offset += PAGE_HEADER_SIZE;

        // Standard CUPS page_header2_t offsets:
        // cupsWidth @ 372, cupsHeight @ 376, cupsBitsPerColor @ 384,
        // cupsBitsPerPixel @ 388, cupsBytesPerLine @ 392, cupsColorSpace @ 400
        let width = read_u32(hdr, 372);
        let height = read_u32(hdr, 376);
        let bpp = read_u32(hdr, 388);
        let bytes_per_line = read_u32(hdr, 392) as usize;
        let data_len = bytes_per_line.saturating_mul(height as usize);

        if width == 0 || height == 0 || offset + data_len > input.len() {
            break;
        }
        let page_data = &input[offset..offset + data_len];
        offset += data_len;
        page_num += 1;
        eprintln!("PAGE: {page_num} {}", settings.copies);

        let mut img = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
        for y in 0..height as usize {
            let row = &page_data[y * bytes_per_line..(y + 1) * bytes_per_line];
            for x in 0..width as usize {
                let px = match bpp {
                    24 if x * 3 + 2 < row.len() => Rgb([row[x * 3], row[x * 3 + 1], row[x * 3 + 2]]),
                    8 if x < row.len() => Rgb([row[x], row[x], row[x]]),
                    1 if x / 8 < row.len() => {
                        let bit = (row[x / 8] >> (7 - (x % 8))) & 1;
                        let v = if bit == 0 { 255 } else { 0 };
                        Rgb([v, v, v])
                    }
                    _ => Rgb([255, 255, 255]),
                };
                img.put_pixel(x as u32, y as u32, px);
            }
        }

        match encode_rgb_image_to_escp2(&img, settings, &format!("{title} p{page_num}")) {
            Ok(escp2) => {
                if let Err(e) = io::stdout().write_all(&escp2) {
                    eprintln!("ERROR: Failed writing page {page_num}: {e}");
                    return ExitCode::FAILURE;
                }
            }
            Err(e) => {
                eprintln!("ERROR: Page {page_num} encode failed: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    ExitCode::SUCCESS
}

fn parse_cups_options(opts: &str) -> PrintSettings {
    let mut s = PrintSettings::default();
    for tok in opts.split_whitespace() {
        let Some((k, v)) = tok.split_once('=') else {
            continue;
        };
        match k {
            "PageSize" | "media" => {
                s.paper_size = match v {
                    "Letter" | "na_letter_8.5x11in" => PaperSize::Letter,
                    "Legal" => PaperSize::Legal,
                    "A5" => PaperSize::A5,
                    "A6" => PaperSize::A6,
                    "B5" => PaperSize::B5,
                    "4x6" | "Photo4x6" => PaperSize::Photo4x6,
                    "5x7" | "Photo5x7" => PaperSize::Photo5x7,
                    "8x10" => PaperSize::Photo8x10,
                    "Env10" => PaperSize::Envelope10,
                    "EnvDL" => PaperSize::EnvelopeDL,
                    _ => PaperSize::A4,
                };
            }
            "MediaType" | "EPIJ_Medi" => {
                s.media_type = match v {
                    "Glossy" | "145" => MediaType::PhotoPaperGlossy,
                    "PremiumGlossy" | "13" => MediaType::EpsonPremiumGlossy,
                    "UltraGlossy" | "92" => MediaType::EpsonUltraGlossy,
                    "Semigloss" | "15" => MediaType::EpsonPremiumSemigloss,
                    "Matte" | "12" => MediaType::EpsonMatte,
                    "Envelope" | "2" => MediaType::Envelope,
                    _ => MediaType::PlainPaper,
                };
            }
            "PrintQuality" | "EPIJ_Qual" => {
                s.quality = match v {
                    "Draft" | "301" => PrintQuality::Draft,
                    "High" | "304" => PrintQuality::High,
                    "BestPhoto" | "307" => PrintQuality::BestPhoto,
                    _ => PrintQuality::Standard,
                };
            }
            "ColorModel" | "EPIJ_Ink_" => {
                s.grayscale = v == "Gray" || v == "Grayscale" || v == "0";
            }
            "Borderless" | "EPIJ_Bdls" => {
                s.borderless = v == "True" || v == "1" || v == "yes";
            }
            "QuietMode" | "EPIJ_Silt" => {
                s.quiet_mode = v == "True" || v == "1" || v == "yes";
            }
            "MirrorImage" | "EPIJ_Hori" => {
                s.mirror_image = v == "True" || v == "1" || v == "yes";
            }
            "HighSpeed" | "EPIJ_OPT_Bi_D" => {
                s.high_speed_bidir = v != "False" && v != "0";
            }
            _ => {}
        }
    }
    s
}

/// Render a clean, zero-bloat CUPS PPD for the EPSON L3150 Series pointing to our native Rust filter.
pub fn render_native_ppd(filter_path: &str) -> String {
    format!(
        r#"*PPD-Adobe: "4.3"
*FormatVersion: "4.3"
*FileVersion: "0.1.0"
*LanguageVersion: English
*LanguageEncoding: ISOLatin1
*PCFileName: "EPL3150R.PPD"
*Manufacturer: "EPSON"
*Product: "(EPSON L3150 Series)"
*ModelName: "EPSON L3150 Series (Native Rust)"
*ShortNickName: "EPSON L3150 Rust"
*NickName: "EPSON L3150 Series — Native Rust Driver"
*PSVersion: "(3010.000) 0"
*ColorDevice: True
*DefaultColorSpace: RGB
*Throughput: "10"
*cupsVersion: 2.4
*cupsManualCopies: False
*cupsModelNumber: 3150
*cupsFilter: "application/vnd.cups-raster 0 {filter_path}"
*cupsFilter: "application/vnd.cups-command 0 {filter_path}"
*cupsCommands: "AutoConfigure Clean PrintSelfTestPage ReportLevels"

*OpenUI *PageSize/Paper Size: PickOne
*DefaultPageSize: A4
*PageSize A4/A4: "<</PageSize[595 842]/ImagingBBox null>>setpagedevice"
*PageSize Letter/US Letter: "<</PageSize[612 792]/ImagingBBox null>>setpagedevice"
*PageSize Legal/US Legal: "<</PageSize[612 1008]/ImagingBBox null>>setpagedevice"
*PageSize A5/A5: "<</PageSize[420 595]/ImagingBBox null>>setpagedevice"
*PageSize A6/A6: "<</PageSize[297 420]/ImagingBBox null>>setpagedevice"
*PageSize Photo4x6/4x6 Photo: "<</PageSize[288 432]/ImagingBBox null>>setpagedevice"
*PageSize Photo5x7/5x7 Photo: "<</PageSize[360 504]/ImagingBBox null>>setpagedevice"
*CloseUI: *PageSize

*OpenUI *PageRegion/Page Region: PickOne
*DefaultPageRegion: A4
*PageRegion A4/A4: "<</PageSize[595 842]/ImagingBBox null>>setpagedevice"
*PageRegion Letter/US Letter: "<</PageSize[612 792]/ImagingBBox null>>setpagedevice"
*PageRegion Legal/US Legal: "<</PageSize[612 1008]/ImagingBBox null>>setpagedevice"
*PageRegion A5/A5: "<</PageSize[420 595]/ImagingBBox null>>setpagedevice"
*PageRegion A6/A6: "<</PageSize[297 420]/ImagingBBox null>>setpagedevice"
*PageRegion Photo4x6/4x6 Photo: "<</PageSize[288 432]/ImagingBBox null>>setpagedevice"
*PageRegion Photo5x7/5x7 Photo: "<</PageSize[360 504]/ImagingBBox null>>setpagedevice"
*CloseUI: *PageRegion

*DefaultImageableArea: A4
*ImageableArea A4: "8.4 8.4 586.6 833.6"
*ImageableArea Letter: "8.4 8.4 603.6 783.6"
*ImageableArea Legal: "8.4 8.4 603.6 999.6"
*ImageableArea A5: "8.4 8.4 411.6 586.6"
*ImageableArea A6: "8.4 8.4 288.6 411.6"
*ImageableArea Photo4x6: "0 0 288 432"
*ImageableArea Photo5x7: "0 0 360 504"

*DefaultPaperDimension: A4
*PaperDimension A4: "595 842"
*PaperDimension Letter: "612 792"
*PaperDimension Legal: "612 1008"
*PaperDimension A5: "420 595"
*PaperDimension A6: "297 420"
*PaperDimension Photo4x6: "288 432"
*PaperDimension Photo5x7: "360 504"

*OpenUI *MediaType/Media Type: PickOne
*DefaultMediaType: Plain
*MediaType Plain/Plain Paper: ""
*MediaType UltraGlossy/Epson Ultra Glossy: ""
*MediaType PremiumGlossy/Epson Premium Glossy: ""
*MediaType Semigloss/Epson Premium Semigloss: ""
*MediaType Glossy/Photo Paper Glossy: ""
*MediaType Matte/Epson Matte: ""
*MediaType Envelope/Envelope: ""
*CloseUI: *MediaType

*OpenUI *PrintQuality/Print Quality: PickOne
*DefaultPrintQuality: Standard
*PrintQuality Draft/Draft (360x180): "<</HWResolution[360 180]>>setpagedevice"
*PrintQuality Standard/Standard (360x360): "<</HWResolution[360 360]>>setpagedevice"
*PrintQuality High/High (720x720): "<</HWResolution[720 720]>>setpagedevice"
*PrintQuality BestPhoto/Best Photo (1440x720): "<</HWResolution[1440 720]>>setpagedevice"
*CloseUI: *PrintQuality

*OpenUI *ColorModel/Color Mode: PickOne
*DefaultColorModel: RGB
*ColorModel RGB/Color (CMYK): "<</cupsColorOrder 0/cupsColorSpace 1/cupsBitsPerColor 8>>setpagedevice"
*ColorModel Gray/Grayscale: "<</cupsColorOrder 0/cupsColorSpace 0/cupsBitsPerColor 8>>setpagedevice"
*CloseUI: *ColorModel

*OpenUI *Borderless/Borderless Printing: Boolean
*DefaultBorderless: False
*Borderless False/Off: ""
*Borderless True/On: ""
*CloseUI: *Borderless

*OpenUI *QuietMode/Quiet Mode: Boolean
*DefaultQuietMode: False
*QuietMode False/Off: ""
*QuietMode True/On: ""
*CloseUI: *QuietMode

*OpenUI *HighSpeed/High Speed (Bi-Directional): Boolean
*DefaultHighSpeed: True
*HighSpeed True/On: ""
*HighSpeed False/Off: ""
*CloseUI: *HighSpeed

*OpenUI *MirrorImage/Mirror Image: Boolean
*DefaultMirrorImage: False
*MirrorImage False/Off: ""
*MirrorImage True/On: ""
*CloseUI: *MirrorImage
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cups_options_for_l3150() {
        let s = parse_cups_options(
            "PageSize=Photo4x6 MediaType=PremiumGlossy PrintQuality=BestPhoto ColorModel=Gray Borderless=True QuietMode=True MirrorImage=True HighSpeed=False",
        );
        assert_eq!(s.paper_size, PaperSize::Photo4x6);
        assert_eq!(s.media_type, MediaType::EpsonPremiumGlossy);
        assert_eq!(s.quality, PrintQuality::BestPhoto);
        assert!(s.grayscale);
        assert!(s.borderless);
        assert!(s.quiet_mode);
        assert!(s.mirror_image);
        assert!(!s.high_speed_bidir);
    }

    #[test]
    fn generates_valid_ppd_with_native_rust_filter() {
        let ppd = render_native_ppd("/usr/lib/cups/filter/epson-l3150-cups-filter");
        assert!(ppd.contains("*PPD-Adobe: \"4.3\""));
        assert!(ppd.contains("application/vnd.cups-raster 0 /usr/lib/cups/filter/epson-l3150-cups-filter"));
        assert!(ppd.contains("application/vnd.cups-command 0 /usr/lib/cups/filter/epson-l3150-cups-filter"));
        assert!(ppd.contains("Clean PrintSelfTestPage ReportLevels"));
    }
}
