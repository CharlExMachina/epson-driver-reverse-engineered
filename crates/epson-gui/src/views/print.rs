use super::*;
use epson_protocol::device::{MediaType, PaperSize, PrintQuality};

pub fn view(f: &mut Form) -> El {
    let k = f.k;
    let s = f.s;
    let lang = s.language();
    let t = lang.strings();
    let p = &s.print;
    let (img, caption) = match (&s.image_preview, &s.image_path, s.use_test_page) {
        (Some(image), Some(path), false) => (
            image,
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(t.image_fallback),
        ),
        _ => (&s.test_page, t.test_page),
    };
    let mut source = col()
        .w_full()
        .gap(16.)
        .child(preview(k, el().pixels_fit(img, SurfaceFit::Fit), caption))
        .child(
            button(k, t.choose_image_btn, Some(&icons::FOLDER), false)
                .w_full()
                .on_press(AppState::choose_image)
                .key("choose-image"),
        );
    if !s.use_test_page {
        source = source.child(
            row().justify_center().child(
                link(k, t.use_test_page)
                    .on_press(|s: &mut AppState| s.use_test_page = true)
                    .key("use-test-page"),
            ),
        );
    }
    let paper = PaperSize::ALL
        .iter()
        .map(|p| lang.paper_size(*p))
        .collect::<Vec<_>>();
    let types = MediaType::ALL
        .iter()
        .map(|m| lang.media_type(*m))
        .collect::<Vec<_>>();
    let qualities = PrintQuality::ALL
        .iter()
        .map(|q| lang.print_quality(*q))
        .collect::<Vec<_>>();
    let copies = row()
        .w_full()
        .center_y()
        .child(label(k, t.copies))
        .child(space())
        .child(
            secondary(k, "−")
                .px(12.)
                .h(33.)
                .label(t.fewer_copies)
                .on_press(|s: &mut AppState| {
                    s.print.copies = s.print.copies.saturating_sub(1).max(1)
                })
                .key("copies-dec"),
        )
        .child(
            row()
                .w(48.)
                .justify_center()
                .child(label(k, p.copies.to_string())),
        )
        .child(
            secondary(k, "+")
                .px(12.)
                .h(33.)
                .label(t.more_copies)
                .on_press(|s: &mut AppState| s.print.copies = (s.print.copies + 1).min(99))
                .key("copies-inc"),
        );
    let options = col()
        .w_full()
        .gap(19.)
        .child(f.select(
            "Paper size",
            t.paper_size,
            &paper,
            index(PaperSize::ALL, p.paper_size),
            AppState::set_paper_size_idx,
        ))
        .child(f.select(
            "Paper type",
            t.paper_type,
            &types,
            index(MediaType::ALL, p.media_type),
            AppState::set_media_type_idx,
        ))
        .child(f.select(
            "Quality",
            t.quality,
            &qualities,
            index(PrintQuality::ALL, p.quality),
            AppState::set_quality_idx,
        ))
        .child(copies)
        .child(toggle(k, "Grayscale", t.grayscale, p.grayscale, |s| {
            s.print.grayscale = !s.print.grayscale
        }))
        .child(toggle(k, "Borderless", t.borderless, p.borderless, |s| {
            s.print.borderless = !s.print.borderless
        }))
        .child(advanced(k, s, more(f)))
        .child(
            button(
                k,
                if s.use_test_page {
                    t.print_test_page
                } else {
                    t.print_image
                },
                Some(&icons::PRINTER),
                true,
            )
            .w_full()
            .on_press(AppState::run_print_job)
            .key("btn-print-now"),
        );
    f.split(source, options)
}

fn more(f: &Form) -> El {
    let k = f.k;
    let t = f.s.strings();
    let p = &f.s.print;
    col()
        .w_full()
        .gap(16.)
        .child(toggle(
            k,
            "High speed",
            t.high_speed,
            p.high_speed_bidir,
            |s| s.print.high_speed_bidir = !s.print.high_speed_bidir,
        ))
        .child(toggle(k, "Quiet mode", t.quiet_mode, p.quiet_mode, |s| {
            s.print.quiet_mode = !s.print.quiet_mode
        }))
        .child(toggle(
            k,
            "Mirror image",
            t.mirror_image,
            p.mirror_image,
            |s| s.print.mirror_image = !s.print.mirror_image,
        ))
        .child(toggle(
            k,
            "Thick paper or envelopes",
            t.thick_paper,
            p.thick_paper,
            |s| s.print.thick_paper = !s.print.thick_paper,
        ))
        .child(toggle(
            k,
            "Skip blank pages",
            t.skip_blank_pages,
            p.skip_blank_page,
            |s| s.print.skip_blank_page = !s.print.skip_blank_page,
        ))
        .child(line(k))
        .child(adjustment(
            k,
            "print-bri",
            t.brightness,
            p.brightness,
            25,
            |s, v| s.print.brightness = v,
        ))
        .child(adjustment(
            k,
            "print-con",
            t.contrast,
            p.contrast,
            25,
            |s, v| s.print.contrast = v,
        ))
        .child(adjustment(
            k,
            "print-sat",
            t.saturation,
            p.saturation,
            25,
            |s, v| s.print.saturation = v,
        ))
        .child(
            link(k, t.reset_adjustments)
                .on_press(|s: &mut AppState| {
                    s.print.brightness = 0;
                    s.print.saturation = 0;
                    s.print.contrast = 0;
                    s.print.cyan_shift = 0;
                    s.print.magenta_shift = 0;
                    s.print.yellow_shift = 0;
                })
                .key("btn-reset-color"),
        )
}
