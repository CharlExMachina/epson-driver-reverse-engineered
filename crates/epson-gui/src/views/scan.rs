use super::*;
use epson_protocol::esci2::{ScanAreaPreset, ScanColorMode, ScanOutputFormat};

const DPI: [u16; 7] = [75, 150, 300, 600, 1200, 2400, 4800];

pub fn view(f: &mut Form) -> El {
    let k = f.k;
    let s = f.s;
    let lang = s.language();
    let t = lang.strings();
    let sc = &s.scan;
    thread_local! {static SHEET:Pixels=art(include_bytes!("../../assets/scan.svg"),400);}
    let image = if let Some(ref pixels) = s.scan_preview {
        el().pixels_fit(pixels, SurfaceFit::Fit)
    } else {
        SHEET.with(|p| {
            el().center()
                .child(el().size(164., 170.).pixels_fit(p, SurfaceFit::Fit))
        })
    };
    let source = col()
        .w_full()
        .gap(16.)
        .child(preview(
            k,
            image,
            if s.scan_preview.is_some() {
                t.sample_scan
            } else {
                t.scan_preview
            },
        ))
        .child(
            secondary(k, t.preview_sample)
                .w_full()
                .on_press(|s: &mut AppState| s.run_scan(None))
                .key("btn-scan-preview"),
        );
    let more = col()
        .w_full()
        .gap(16.)
        .child(adjustment(
            k,
            "scan-bri",
            t.brightness,
            sc.brightness,
            100,
            |s, v| s.scan.brightness = v,
        ))
        .child(adjustment(
            k,
            "scan-con",
            t.contrast,
            sc.contrast,
            100,
            |s, v| s.scan.contrast = v,
        ))
        .child(toggle(
            k,
            "Remove dust",
            t.remove_dust,
            sc.dust_removal,
            |s| s.scan.dust_removal = !s.scan.dust_removal,
        ))
        .child(toggle(
            k,
            "Reduce moiré",
            t.reduce_moire,
            sc.descreening,
            |s| s.scan.descreening = !s.scan.descreening,
        ))
        .child(toggle(k, "Quiet mode", t.quiet_mode, sc.quiet_mode, |s| {
            s.scan.quiet_mode = !s.scan.quiet_mode
        }));
    let areas = ScanAreaPreset::ALL
        .iter()
        .map(|a| lang.scan_area(*a))
        .collect::<Vec<_>>();
    let colors = ScanColorMode::ALL
        .iter()
        .map(|c| lang.scan_color(*c))
        .collect::<Vec<_>>();
    let dpis = lang.scan_dpi_options();
    let formats = ScanOutputFormat::ALL
        .iter()
        .map(|fmt| lang.scan_format(*fmt))
        .collect::<Vec<_>>();
    let options = col()
        .w_full()
        .gap(19.)
        .child(f.select(
            "Scan area",
            t.scan_area,
            &areas,
            index(ScanAreaPreset::ALL, sc.area_preset),
            AppState::set_scan_area_idx,
        ))
        .child(f.select(
            "Color",
            t.color,
            &colors,
            index(ScanColorMode::ALL, sc.color_mode),
            AppState::set_scan_color_idx,
        ))
        .child(f.select(
            "Resolution",
            t.resolution,
            &dpis,
            index(&DPI, sc.dpi),
            |s, i| s.scan.dpi = DPI[i],
        ))
        .child(f.select(
            "File type",
            t.file_type,
            &formats,
            index(ScanOutputFormat::ALL, sc.output_format),
            AppState::set_scan_format_idx,
        ))
        .child(advanced(k, s, more))
        .child(
            primary(k, t.save_sample_btn)
                .w_full()
                .on_press(AppState::save_scan)
                .key("btn-scan-save"),
        )
        .child(note(k, t.sample_only_note));
    f.split(source, options)
}
