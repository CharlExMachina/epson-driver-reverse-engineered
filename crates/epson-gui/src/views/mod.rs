//! Shared window, typography and form controls.
mod dashboard;
mod maintenance;
mod print;
mod scan;
mod settings;
mod wifi;

use crate::icons;
use crate::state::{AppState, NavTab};
use rune::{
    Color, Cx, El, Icon, Pixels, ScrollSpec, SurfaceFit, TextStyle, col, el, icon, row, text,
};
use rune_kit::{ControlSize, Kit, Select, SelectAppearance, Slider, Switch};

fn theme(dark: bool) -> Kit {
    let mut k = Kit::neutral(dark).with_text_scale(1.08);
    let c = &mut k.c;
    let pair = |light, night| Color::srgb(if dark { night } else { light });
    c.bg_base = pair(0xffffff, 0x15171c);
    c.layer_01 = pair(0xf6f8fb, 0x1b1e25);
    c.layer_02 = pair(0xeff3fa, 0x242933);
    c.layer_03 = pair(0xe3edff, 0x24395c);
    c.text_strong = pair(0x161e2d, 0xf4f6fc);
    c.text_base = pair(0x374253, 0xd6dce8);
    c.text_muted = pair(0x657185, 0xa8b2c3);
    c.text_accent = pair(0x1659d6, 0x8cb5ff);
    c.bg_accent = pair(0x175de0, 0x306fea);
    c.icon_accent = c.text_accent;
    c.border_focus = c.text_accent;
    c.layer_04 = pair(0xcbd2df, 0x4b5361);
    c.knob = Color::WHITE;
    c.knob_on = Color::WHITE;
    c.border_muted = pair(0xe3e7ee, 0x303641);
    c.border_base = pair(0xd6dce6, 0x414854);
    k
}

fn font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh((size * 1.38).round())
}
fn title(k: &Kit, t: &str) -> El {
    text(t).font(font(19., 620.)).color(k.c.text_strong)
}
fn label(k: &Kit, t: impl Into<String>) -> El {
    text(t.into()).font(font(14., 530.)).color(k.c.text_strong)
}
fn note(k: &Kit, t: impl Into<String>) -> El {
    text(t.into())
        .wrap()
        .font(font(14., 400.))
        .color(k.c.text_muted)
}
fn line(k: &Kit) -> El {
    el().h(1.).w_full().fill(k.c.border_muted)
}
fn space() -> El {
    el().grow(1.)
}
fn panel(k: &Kit) -> El {
    col()
        .w_full()
        .padding(24.)
        .gap(20.)
        .radius(16.)
        .border(1., k.c.border_muted)
}
fn section(k: &Kit, name: &str) -> El {
    col().w_full().gap(16.).child(title(k, name))
}
fn field(k: &Kit, name: &str, control: El) -> El {
    col().w_full().gap(8.).child(label(k, name)).child(control)
}
fn interactive(k: &Kit, name: &str) -> El {
    row()
        .center_y()
        .gap(9.)
        .radius(9.)
        .role("button")
        .focusable(true)
        .label(name)
        .hover(k.c.text_accent.alpha(0.06))
        .press(k.c.text_accent.alpha(0.12))
}
fn button(k: &Kit, name: &str, glyph: Option<&'static Icon>, primary: bool) -> El {
    let mut b = interactive(k, name).h(39.).px(16.).justify_center();
    let fg = if primary {
        Color::WHITE
    } else {
        k.c.text_strong
    };
    b = if primary {
        b.fill(k.c.bg_accent)
            .hover(Color::BLACK.alpha(0.08))
            .press(Color::BLACK.alpha(0.16))
    } else {
        b.fill(k.c.bg_base).border(1., k.c.border_base)
    };
    if let Some(g) = glyph {
        b = b.child(icon(g, 17.).color(fg));
    }
    b.child(text(name).font(font(14., 570.)).color(fg))
}
fn primary(k: &Kit, name: &str) -> El {
    button(k, name, None, true)
}
fn secondary(k: &Kit, name: &str) -> El {
    button(k, name, None, false)
}
fn link(k: &Kit, name: &str) -> El {
    interactive(k, name)
        .py(5.)
        .child(text(name).font(font(14., 540.)).color(k.c.text_accent))
}
fn toggle(k: &Kit, id: &str, name: &str, value: bool, change: fn(&mut AppState)) -> El {
    row()
        .w_full()
        .center_y()
        .gap(12.)
        .child(label(k, name).grow(1.).shrink())
        .child(
            Switch::new(value)
                .label(name)
                .hide_label()
                .flat()
                .control_size(ControlSize::Regular)
                .on_toggle(change)
                .build(k)
                .key(format!("switch-{id}")),
        )
}
fn adjustment(
    k: &Kit,
    key: &'static str,
    name: &str,
    value: i8,
    max: i8,
    change: fn(&mut AppState, i8),
) -> El {
    let scale = max as f32;
    row()
        .w_full()
        .center_y()
        .gap(10.)
        .child(label(k, name).w(98.))
        .child(
            Slider::new(key, (value as f32 / scale + 1.) * 0.5)
                .value_text(value.to_string())
                .on_change(move |s: &mut AppState, v, _| {
                    change(s, ((v * 2. - 1.) * scale).round() as i8)
                })
                .build(k)
                .label(name)
                .grow(1.)
                .shrink(),
        )
        .child(note(k, value.to_string()).w(32.))
}
fn disclosure(k: &Kit, name: &str, open: bool) -> El {
    interactive(k, name)
        .w_full()
        .py(6.)
        .child(label(k, name))
        .child(space())
        .child(icon(if open { &icons::DOWN } else { &icons::NEXT }, 17.).color(k.c.text_muted))
}
fn advanced(k: &Kit, s: &AppState, content: El) -> El {
    let mut group = col().w_full().gap(14.).child(line(k)).child(
        disclosure(k, s.strings().more_options, s.advanced)
            .on_press(|s: &mut AppState| s.advanced = !s.advanced)
            .key("advanced"),
    );
    if s.advanced {
        group = group.child(content);
    }
    group
}

struct Form<'a> {
    k: &'a Kit,
    s: &'a AppState,
    overlays: &'a mut Vec<El>,
    width: f32,
}
impl Form<'_> {
    fn select(
        &mut self,
        id: &'static str,
        name: &str,
        options: &[&str],
        idx: usize,
        pick: fn(&mut AppState, usize),
    ) -> El {
        let choices = options.iter().map(|o| o.to_string()).collect::<Vec<_>>();
        let control = Select::new(id, options)
            .label(name)
            .current(options.get(idx).copied())
            .appearance(SelectAppearance::Field)
            .match_trigger_width()
            .control_size(ControlSize::ExtraLarge)
            .fill()
            .open(self.s.menu == Some(id))
            .on_toggle(move |s: &mut AppState| s.menu = Some(id))
            .on_close(|s: &mut AppState| s.menu = None)
            .on_choose(move |s: &mut AppState, v, _| {
                s.menu = None;
                if let Some(i) = choices.iter().position(|item| item == v) {
                    pick(s, i)
                }
            })
            .build(self.k, self.overlays);
        field(self.k, name, control)
    }
    fn split(&self, first: El, second: El) -> El {
        if self.width < 695. {
            col().w_full().gap(24.).child(first).child(second)
        } else {
            row()
                .w_full()
                .gap(32.)
                .child(first.w(0.).grow(1.).min_w(0.))
                .child(second.w(0.).grow(1.).min_w(0.))
        }
    }
}
fn art(source: &[u8], size: u32) -> Pixels {
    let (w, h, rgba) = rune::image::svg_rgba(source, size).expect("embedded illustration");
    Pixels::from_rgba(w, h, rgba)
}

fn sidebar(s: &AppState, k: &Kit, compact: bool, width: f32) -> El {
    let mut nav = col()
        .w(width)
        .h_full()
        .px(if compact { 10. } else { 16. })
        .py(24.)
        .gap(6.)
        .fill(k.c.layer_01)
        .border_sides([0., 1., 0., 0.], k.c.border_muted);
    let brand = if compact {
        icon(&icons::PRINTER, 26.)
    } else {
        text("EPSON").font(font(27., 850.))
    };
    nav = nav
        .child(
            row()
                .h(48.)
                .px(if compact { 10. } else { 13. })
                .center_y()
                .child(brand.color(k.c.text_accent)),
        )
        .child(el().h(19.));
    let lang = s.language();
    for &tab in NavTab::ALL {
        let selected = tab == s.tab;
        let tab_title = tab.title(lang);
        let glyph = match tab {
            NavTab::Dashboard => &icons::DASHBOARD,
            NavTab::Wifi => &icons::WIFI,
            NavTab::Print => &icons::PRINTER,
            NavTab::Scan => &icons::SCANNER,
            NavTab::Maintenance => &icons::WRENCH,
            NavTab::Settings => &icons::SETTINGS,
        };
        if tab == NavTab::Settings {
            nav = nav.child(space()).child(line(k)).child(el().h(5.));
        }
        let mut item = interactive(k, tab_title)
            .w_full()
            .h(44.)
            .gap(13.)
            .px(if compact { 13. } else { 15. })
            .role("tab")
            .a11y_selected(selected)
            .on_press(move |s: &mut AppState| s.navigate(tab))
            .key(format!("nav-{tab:?}"))
            .child(icon(glyph, 20.).color(if selected {
                k.c.text_accent
            } else {
                k.c.text_muted
            }));
        if selected {
            item = item.fill(k.c.layer_03);
        }
        if !compact {
            item = item.child(
                text(tab_title)
                    .font(font(15., if selected { 610. } else { 490. }))
                    .color(if selected {
                        k.c.text_accent
                    } else {
                        k.c.text_base
                    }),
            );
        }
        nav = nav.child(item);
    }
    nav
}

pub fn root_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let k = &theme(s.dark_mode);
    let lang = s.language();
    let t = lang.strings();
    let compact = cx.window_width() < 925.;
    let rail = if compact { 68. } else { 224. };
    let pad = if compact { 22. } else { 42. };
    let width = (cx.window_width() - rail - 2. * pad).clamp(0., 1000.);
    let mut overlays = Vec::new();
    let mut form = Form {
        k,
        s,
        width,
        overlays: &mut overlays,
    };
    let content = match s.tab {
        NavTab::Dashboard => dashboard::view(&mut form),
        NavTab::Wifi => wifi::view(&mut form),
        NavTab::Print => print::view(&mut form),
        NavTab::Scan => scan::view(&mut form),
        NavTab::Maintenance => maintenance::view(&mut form),
        NavTab::Settings => settings::view(&mut form),
    };
    let page = col()
        .w(width)
        .gap(25.)
        .py(if compact { 24. } else { 34. })
        .child(
            text(s.tab.title(lang))
                .font(font(29., 660.))
                .color(k.c.text_strong),
        );
    let scroll = col()
        .key(format!("scroll-{:?}", s.tab))
        .grow(1.)
        .min_h(0.)
        .w_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(page.child(content));
    let mut main = col()
        .h_full()
        .grow(1.)
        .min_w(0.)
        .items_center()
        .child(scroll);
    if let Some(toast) = &s.toast {
        let color = if toast.positive {
            k.c.text_accent
        } else {
            k.c.warning.fg
        };
        main = main.child(
            col().w(width).pb(14.).child(
                row()
                    .w_full()
                    .px(15.)
                    .py(9.)
                    .gap(10.)
                    .center_y()
                    .radius(10.)
                    .fill(color.alpha(0.09))
                    .child(
                        note(k, &toast.message)
                            .color(k.c.text_strong)
                            .grow(1.)
                            .shrink(),
                    )
                    .child(
                        interactive(k, t.dismiss)
                            .padding(5.)
                            .child(icon(&icons::CLOSE, 16.).color(k.c.text_muted))
                            .on_press(|s: &mut AppState| s.toast = None)
                            .key("toast-dismiss"),
                    ),
            ),
        );
    }
    row()
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(sidebar(s, k, compact, rail))
        .child(main)
        .children(overlays)
}

fn index<T: PartialEq>(choices: &[T], value: T) -> usize {
    choices.iter().position(|v| *v == value).unwrap_or(0)
}

fn preview(k: &Kit, image: El, caption: &str) -> El {
    col()
        .w_full()
        .h(440.)
        .padding(28.)
        .radius(16.)
        .fill(k.c.layer_01)
        .gap(24.)
        .items_center()
        .child(image.w_full().min_h(0.).grow(1.))
        .child(note(k, caption).elide_middle().max_w_frac(1.))
}
