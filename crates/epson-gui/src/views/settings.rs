use super::*;
use crate::i18n::LanguagePreference;
use epson_protocol::maintenance::AutoPowerOffTimer;

pub fn view(f: &mut Form) -> El {
    let k = f.k;
    let s = f.s;
    let lang = s.language();
    let t = lang.strings();
    let p = s.power;

    let lang_options = LanguagePreference::ALL
        .iter()
        .map(|pref| lang.language_preference(*pref, s.system_language))
        .collect::<Vec<_>>();
    let general_panel = panel(k)
        .gap(18.)
        .child(
            toggle(k, "Dark mode", t.dark_mode, s.dark_mode, |s| {
                s.dark_mode = !s.dark_mode
            })
            .key("theme-row"),
        )
        .child(line(k))
        .child(f.select(
            "language",
            t.language_label,
            &lang_options,
            index(LanguagePreference::ALL, s.language_preference),
            AppState::set_language_preference_idx,
        ));
    let general = section(k, t.general_section).child(general_panel);

    let sleep = row()
        .w_full()
        .center_y()
        .gap(20.)
        .child(label(k, t.sleep_after))
        .child(
            Slider::new(
                "sleep-timer-slider",
                (p.sleep_timer_minutes as f32 - 1.) / 59.,
            )
            .value_text(lang.minutes_full(p.sleep_timer_minutes))
            .on_change(|s: &mut AppState, v, _| {
                s.power.sleep_timer_minutes = (1. + v * 59.).round().clamp(1., 60.) as u16
            })
            .build(k)
            .label(t.sleep_after)
            .grow(1.)
            .shrink(),
        )
        .child(note(k, lang.minutes_short(p.sleep_timer_minutes)).w(50.));
    let auto_off = AutoPowerOffTimer::ALL
        .iter()
        .map(|timer| lang.auto_power_off(*timer))
        .collect::<Vec<_>>();
    let power = section(k, t.power_saving_section)
        .child(
            panel(k)
                .gap(20.)
                .child(sleep)
                .child(line(k))
                .child(f.select(
                    "Turn off after inactivity",
                    t.turn_off_after_inactivity,
                    &auto_off,
                    index(AutoPowerOffTimer::ALL, p.auto_power_off),
                    AppState::set_auto_power_off_idx,
                ))
                .child(line(k))
                .child(toggle(
                    k,
                    "Turn off when disconnected",
                    t.turn_off_when_disconnected,
                    p.power_off_if_disconnected,
                    |s| s.power.power_off_if_disconnected = !s.power.power_off_if_disconnected,
                )),
        )
        .child(
            row().w_full().child(space()).child(
                primary(k, t.save_power_settings_btn)
                    .on_press(AppState::run_save_power_settings)
                    .key("btn-save-power"),
            ),
        );
    col().w_full().gap(26.).child(general).child(power)
}
