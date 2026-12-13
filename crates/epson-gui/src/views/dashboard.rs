use super::*;
use epson_protocol::device::{DeviceTransportKind, InkColor};
use epson_protocol::wifi::WifiMode;

thread_local! {
    static PRINTER:Pixels=art(include_bytes!("../../assets/printer.svg"),840);
    static WAVES:Pixels={
        let mut svg=String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 900 230"><g stroke="rgb(94,154,252)" fill="none" stroke-width="1">"#);
        for i in 0..40 {
            svg+=&format!(r#"<path d="M145 {} C400 {} 380 {} 617 {} S873 {} 1020 {}"/>"#,300+i*3,300-i*5,10+i*4,100+i*4, -180+i*6,66+i*5);
        }
        svg+="</g></svg>";
        art(svg.as_bytes(),1800)
    };
}

fn hero(f: &Form) -> El {
    let k = f.k;
    let s = f.s;
    let lang = s.language();
    let t = lang.strings();
    let (status, btn, is_refresh) = match &s.active_device().transport {
        DeviceTransportKind::VirtualSimulator => {
            (t.no_printer_connected.into(), t.find_printer, false)
        }
        DeviceTransportKind::CupsQueue { queue_name } => {
            (queue_name.replace('_', " "), t.find_printers, false)
        }
        DeviceTransportKind::Usb { .. } => ("USB".into(), t.find_printers, false),
        DeviceTransportKind::Network { ip, .. } => {
            let state = lang.printer_state(s.status.state);
            (format!("{state}  ·  {ip}"), t.refresh, true)
        }
    };
    let narrow = f.width < 560.;
    let mut hero = row()
        .w_full()
        .h(if narrow { 192. } else { 232. })
        .center_y()
        .px(if narrow { 20. } else { 36. })
        .radius(18.)
        .clip_rounded(18.)
        .fill(if k.dark {
            Color::srgb(0x1d2d48)
        } else {
            Color::srgb(0xeaf2ff)
        })
        .child(WAVES.with(|p| {
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .pixels_fit(p, SurfaceFit::Stretch)
                .opacity(0.28)
        }))
        .child(
            col()
                .gap(6.)
                .grow(1.)
                .min_w(0.)
                .child(
                    text("EcoTank L3150")
                        .font(font(if narrow { 23. } else { 31. }, 650.))
                        .color(k.c.text_strong),
                )
                .child(note(k, status).color(k.c.text_base).truncate())
                .child(el().h(12.))
                .child(
                    row().child(
                        button(
                            k,
                            btn,
                            Some(if is_refresh {
                                &icons::REFRESH
                            } else {
                                &icons::SEARCH
                            }),
                            true,
                        )
                        .on_press(AppState::discover_devices)
                        .key("find-printer"),
                    ),
                ),
        );
    if f.width > 440. {
        hero =
            hero.child(PRINTER.with(|p| el().w_frac(0.47).h(208.).pixels_fit(p, SurfaceFit::Fit)));
    }
    hero
}

fn ink(f: &Form) -> El {
    let s = f.s;
    let k = f.k;
    let lang = s.language();
    let t = lang.strings();
    let live = s.status.inks.iter().any(|l| l.reported);
    let mut bars = row().w_full().gap(24.).flex_wrap();
    for level in &s.status.inks {
        let name = lang.ink_color(level.color);
        let hex = match level.color {
            InkColor::Black => {
                if k.dark {
                    0xb8c1cf
                } else {
                    0x232a35
                }
            }
            InkColor::Cyan => 0x00aae6,
            InkColor::Magenta => 0xef3487,
            InkColor::Yellow => 0xf5bc00,
        };
        let color = Color::srgb(hex);
        let value = if level.reported {
            format!("{}%", level.percent)
        } else {
            "—".into()
        };
        let mut track = el().w_full().h(7.).radius(4.).fill(k.c.border_muted);
        if level.reported {
            track = track.child(
                el().w_frac(level.percent as f32 / 100.)
                    .h_full()
                    .radius(4.)
                    .fill(color),
            );
        }
        bars = bars.child(
            col()
                .min_w(if f.width < 685. {
                    ((f.width - 74.) / 2.).max(135.)
                } else {
                    135.
                })
                .grow(1.)
                .gap(12.)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(7.)
                        .child(icon(&icons::INK, 19.).color(color))
                        .child(label(k, name))
                        .child(space())
                        .child(note(k, value)),
                )
                .child(track)
                .key(format!("ink-{:?}", level.color)),
        );
    }
    let mut heading = row()
        .w_full()
        .center_y()
        .child(title(k, t.ink_levels))
        .child(space());
    if live {
        heading = heading.child(
            link(k, t.refresh).on_press(|s: &mut AppState| s.select_device(s.selected_device)),
        );
    } else if f.width > 510. {
        heading = heading.child(
            note(
                k,
                if s.disconnected() {
                    t.connect_to_see_ink
                } else {
                    t.check_printer_tanks
                },
            )
            .font(font(13., 400.)),
        );
    }
    panel(k).child(heading).child(bars)
}

pub fn view(f: &mut Form) -> El {
    let k = f.k;
    let s = f.s;
    let lang = s.language();
    let t = lang.strings();
    let mut page = col().w_full().gap(25.).child(hero(f));
    if s.devices.len() > 1 {
        let devices: Vec<_> = s
            .devices
            .iter()
            .map(|d| match &d.transport {
                DeviceTransportKind::Network { ip, .. } => format!("{} · {ip}", d.model),
                DeviceTransportKind::Usb { serial, .. } => format!("USB · {serial}"),
                DeviceTransportKind::CupsQueue { queue_name } => queue_name.replace('_', " "),
                DeviceTransportKind::VirtualSimulator => unreachable!(),
            })
            .collect();
        page = page.child(f.select(
            "Printer",
            t.printer_label,
            &devices.iter().map(String::as_str).collect::<Vec<_>>(),
            s.selected_device,
            AppState::select_device,
        ));
    }
    if let Some(error) = &s.status.error {
        page =
            page.child(note(k, lang.printer_error_remediation(error.code)).color(k.c.warning.fg));
    }
    let mut actions = row().w_full().flex_wrap().gap(15.);
    type Action = (&'static str, &'static str, &'static Icon, fn(&mut AppState));
    let shortcuts: [Action; 5] = [
        ("qa-print-test", t.qa_print_test_page, &icons::TEST, |s| {
            let prev = s.use_test_page;
            s.use_test_page = true;
            s.run_print_job();
            s.use_test_page = prev;
        }),
        ("qa-quick-scan", t.qa_quick_scan, &icons::SCANNER, |s| {
            s.navigate(NavTab::Scan);
            s.run_scan(None);
        }),
        (
            "qa-nozzle",
            t.qa_nozzle_check,
            &icons::NOZZLE,
            AppState::run_nozzle_check,
        ),
        (
            "qa-clean",
            t.qa_head_cleaning,
            &icons::CLEAN,
            AppState::run_head_cleaning,
        ),
        ("qa-wifi-direct", t.qa_wifi_direct, &icons::DIRECT, |s| {
            s.navigate(NavTab::Wifi);
            s.one_click_apply_wifi(WifiMode::WifiDirect);
        }),
    ];
    for (key, name, glyph, run) in shortcuts {
        actions = actions.child(
            interactive(k, name)
                .min_w(if f.width < 729. {
                    ((f.width - 31.) / 3.).max(148.)
                } else {
                    148.
                })
                .grow(1.)
                .h(113.)
                .px(10.)
                .radius(14.)
                .border(1., k.c.border_muted)
                .hover_border(k.c.text_accent.alpha(0.4))
                .justify_center()
                .child(
                    col()
                        .items_center()
                        .gap(14.)
                        .child(icon(glyph, 26.).color(k.c.text_accent))
                        .child(label(k, name)),
                )
                .on_press(run)
                .key(key),
        );
    }
    page.child(ink(f))
        .child(section(k, t.quick_actions).child(actions))
}
