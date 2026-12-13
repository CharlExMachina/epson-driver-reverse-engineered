use super::*;
use epson_protocol::maintenance::AlignmentPattern;
use rune_kit::Checkbox;

fn task(f: &Form, glyph: &'static Icon, name: &str, detail: &str, button: El) -> El {
    let k = f.k;
    let info = col()
        .gap(5.)
        .min_w(0.)
        .grow(1.)
        .child(text(name).font(font(16., 600.)).color(k.c.text_strong))
        .child(note(k, detail).w_full());
    let heading = row()
        .center_y()
        .gap(19.)
        .child(
            el().size(44., 44.)
                .radius(12.)
                .fill(k.c.layer_02)
                .center()
                .child(icon(glyph, 23.).color(k.c.text_accent)),
        )
        .child(info);
    if f.width < 590. {
        col()
            .w_full()
            .gap(12.)
            .child(heading.w_full())
            .child(row().child(button))
    } else {
        row()
            .w_full()
            .gap(16.)
            .center_y()
            .child(heading.w(0.).grow(1.))
            .child(button)
    }
}

pub fn view(f: &mut Form) -> El {
    let s = f.s;
    let k = f.k;
    let t = s.strings();
    let mut basics = panel(k)
        .gap(23.)
        .child(task(
            f,
            &icons::NOZZLE,
            t.nozzle_check_title,
            t.nozzle_check_detail,
            secondary(k, t.print_pattern_btn)
                .on_press(AppState::run_nozzle_check)
                .key("maint-nozzle"),
        ))
        .child(line(k))
        .child(task(
            f,
            &icons::CLEAN,
            t.head_cleaning_title,
            t.head_cleaning_detail,
            secondary(k, t.clean_print_head_btn)
                .on_press(AppState::run_head_cleaning)
                .key("maint-clean"),
        ))
        .child(line(k))
        .child(task(
            f,
            &icons::ALIGN,
            t.alignment_title,
            t.alignment_detail,
            secondary(
                k,
                if s.align_open {
                    t.close_alignment_btn
                } else {
                    t.align_print_head_btn
                },
            )
            .on_press(|s: &mut AppState| s.align_open = !s.align_open)
            .key("align-toggle"),
        ));
    if s.align_open {
        basics = basics.child(alignment(f));
    }
    let mut flush = panel(k).child(task(
        f,
        &icons::DROP,
        t.power_cleaning_title,
        t.power_cleaning_detail,
        secondary(
            k,
            if s.flush_open {
                t.cancel_btn
            } else {
                t.review_steps_btn
            },
        )
        .on_press(|s: &mut AppState| {
            s.flush_open = !s.flush_open;
            s.power_flush_confirm_1 = false;
            s.power_flush_confirm_2 = false;
        })
        .key("flush-toggle"),
    ));
    if s.flush_open {
        let ready = s.power_flush_confirm_1 && s.power_flush_confirm_2;
        let mut run = primary(k, t.start_power_cleaning_btn).fill(k.c.danger.fg);
        run = if ready {
            run.on_press(AppState::run_power_ink_flushing)
        } else {
            run.disabled(true).opacity(0.45)
        };
        flush = flush
            .child(line(k))
            .child(
                Checkbox::new(s.power_flush_confirm_1)
                    .label(t.power_flush_check_tanks)
                    .on_toggle(|s: &mut AppState| {
                        s.power_flush_confirm_1 = !s.power_flush_confirm_1
                    })
                    .build(k)
                    .key("pif-cb1"),
            )
            .child(
                Checkbox::new(s.power_flush_confirm_2)
                    .label(t.power_flush_check_cooldown)
                    .on_toggle(|s: &mut AppState| {
                        s.power_flush_confirm_2 = !s.power_flush_confirm_2
                    })
                    .build(k)
                    .key("pif-cb2"),
            )
            .child(row().child(run.key("maint-piflush")));
    }
    col()
        .w_full()
        .gap(30.)
        .child(section(k, t.print_quality_section).child(basics))
        .child(section(k, t.deep_cleaning_section).child(flush))
}

fn alignment(f: &Form) -> El {
    let k = f.k;
    let lang = f.s.language();
    let t = lang.strings();
    let a = f.s.alignment;
    let mut group = col()
        .w_full()
        .gap(12.)
        .child(line(k))
        .child(note(k, t.alignment_instructions))
        .child(
            row()
                .gap(10.)
                .flex_wrap()
                .child(
                    secondary(k, t.print_vertical_sheet_btn)
                        .on_press(|s: &mut AppState| {
                            s.run_alignment_pattern(AlignmentPattern::VerticalAndBidirectional)
                        })
                        .key("align-gap1"),
                )
                .child(
                    secondary(k, t.print_horizontal_sheet_btn)
                        .on_press(|s: &mut AppState| {
                            s.run_alignment_pattern(AlignmentPattern::Horizontal)
                        })
                        .key("align-gap2"),
                ),
        );
    let values = [
        a.vertical_1,
        a.bidir_2,
        a.bidir_3,
        a.bidir_4,
        a.bidir_5,
        a.bidir_6,
        a.bidir_7,
    ];
    for (i, current) in values.into_iter().enumerate() {
        let mut choices = row()
            .w_full()
            .gap(6.)
            .center_y()
            .flex_wrap()
            .child(label(k, lang.alignment_row(i + 1)).w(64.));
        for n in 1..=if i == 0 { 5 } else { 7 } {
            choices = choices.child(
                button(k, &n.to_string(), None, n == current)
                    .px(10.)
                    .h(32.)
                    .label(lang.alignment_patch_a11y(i + 1, n))
                    .a11y_selected(n == current)
                    .on_press(move |s: &mut AppState| {
                        let a = &mut s.alignment;
                        *[
                            &mut a.vertical_1,
                            &mut a.bidir_2,
                            &mut a.bidir_3,
                            &mut a.bidir_4,
                            &mut a.bidir_5,
                            &mut a.bidir_6,
                            &mut a.bidir_7,
                        ][i] = n;
                    })
                    .key(format!("align-{i}-{n}")),
            );
        }
        group = group.child(choices);
    }
    group.child(
        row().child(
            primary(k, t.save_alignment_btn)
                .on_press(AppState::run_save_alignment)
                .key("align-save"),
        ),
    )
}
