use super::*;
use epson_protocol::wifi::{WifiMode, WifiSecurity};
use rune::TextEdit;
use rune_kit::TextInput;

fn input(
    k: &Kit,
    name: &str,
    placeholder: &str,
    key: &str,
    s: &AppState,
    edit: fn(&AppState) -> &TextEdit,
    change: fn(&mut AppState) -> &mut TextEdit,
) -> El {
    let current = edit(s);
    let field = TextInput::new(current)
        .width(None)
        .height(40.)
        .label(name)
        .placeholder(placeholder)
        .on_edit(change);
    (if current.is_secure() {
        field.secure()
    } else {
        field
    })
    .build(k)
    .key(key)
}

pub fn view(f: &mut Form) -> El {
    let s = f.s;
    let k = f.k;
    let lang = s.language();
    let t = lang.strings();
    let direct = s.wifi.mode == WifiMode::WifiDirect;
    let mut form = col().w_full().gap(20.);
    if direct {
        form = form
            .child(title(k, t.wifi_direct))
            .child(note(k, t.wifi_direct_note))
            .child(field(
                k,
                t.network_name,
                input(
                    k,
                    t.network_name,
                    t.printer_network_placeholder,
                    "wifi-direct-ssid",
                    s,
                    |s| &s.direct_ssid_input,
                    |s| &mut s.direct_ssid_input,
                ),
            ))
            .child(field(
                k,
                t.password,
                input(
                    k,
                    t.password,
                    t.password_length_placeholder,
                    "wifi-direct-pass",
                    s,
                    |s| &s.direct_pass_input,
                    |s| &mut s.direct_pass_input,
                ),
            ))
            .child(
                primary(k, t.enable_wifi_direct)
                    .w_full()
                    .on_press(|s: &mut AppState| s.one_click_apply_wifi(WifiMode::WifiDirect))
                    .key("wifi-1click-direct"),
            );
    } else {
        form = form
            .child(title(k, t.join_a_network))
            .child(note(k, t.join_network_note))
            .child(network_picker(f));
        if s.wifi.security != WifiSecurity::Open && s.manual_password {
            form = form.child(field(
                k,
                t.password,
                input(
                    k,
                    t.password,
                    t.enter_wifi_password_placeholder,
                    "wifi-pass-input",
                    s,
                    |s| &s.pass_input,
                    |s| &mut s.pass_input,
                ),
            ));
        }
        if !s.wifi.ssid.is_empty() && s.wifi.security != WifiSecurity::Open && !s.manual_password {
            form = form.child(note(k, t.connect_uses_saved_password));
        }
        let securities = WifiSecurity::ALL
            .iter()
            .map(|sec| lang.wifi_security(*sec))
            .collect::<Vec<_>>();
        let mut more = col()
            .w_full()
            .gap(16.)
            .child(f.select(
                "Security",
                t.security,
                &securities,
                index(WifiSecurity::ALL, s.wifi.security),
                AppState::set_wifi_security_idx,
            ))
            .child(toggle(
                k,
                "Automatic IP address",
                t.automatic_ip,
                s.wifi.dhcp,
                |s| s.wifi.dhcp = !s.wifi.dhcp,
            ));
        if s.wifi.security != WifiSecurity::Open && !s.wifi.ssid.is_empty() {
            more = more.child(toggle(
                k,
                "Enter password manually",
                t.enter_password_manually,
                s.manual_password,
                |s| s.set_manual_password(!s.manual_password),
            ));
        }
        if !s.wifi.dhcp {
            more = more.child(field(
                k,
                t.ip_address,
                input(
                    k,
                    t.ip_address,
                    "192.168.1.50",
                    "wifi-static-ip",
                    s,
                    |s| &s.static_ip_input,
                    |s| &mut s.static_ip_input,
                ),
            ));
        }
        form = form.child(advanced(k, s, more));
        if let epson_protocol::device::DeviceTransportKind::Network { ip, .. } =
            &s.active_device().transport
            && s.wifi.security != WifiSecurity::Open
            && !s.wifi.ssid.is_empty()
        {
            form = form.child(note(k, lang.wifi_plaintext_warning(ip)));
        }
        form = form.child(
            button(k, t.connect, Some(&icons::WIFI), true)
                .w_full()
                .on_press(|s: &mut AppState| s.one_click_apply_wifi(WifiMode::Infrastructure))
                .key("wifi-1click-infra"),
        );
    }
    let mut alternative = col().w_full().gap(18.);
    if direct {
        alternative = alternative.child(
            method(k, &icons::WIFI, t.wifi_network_title, t.wifi_network_detail).child(
                row().child(
                    secondary(k, t.set_up_network)
                        .on_press(|s: &mut AppState| {
                            s.wifi.mode = WifiMode::Infrastructure;
                            s.toast = None;
                        })
                        .key("wifi-router"),
                ),
            ),
        );
    } else {
        alternative = alternative.child(
            method(k, &icons::DIRECT, t.wifi_direct, t.wifi_direct_alt_detail).child(
                row()
                    .w_full()
                    .gap(14.)
                    .center_y()
                    .flex_wrap()
                    .child(
                        secondary(k, t.enable_wifi_direct)
                            .on_press(|s: &mut AppState| {
                                s.one_click_apply_wifi(WifiMode::WifiDirect)
                            })
                            .key("wifi-1click-direct"),
                    )
                    .child(
                        link(k, t.edit_details)
                            .on_press(|s: &mut AppState| {
                                s.wifi.mode = WifiMode::WifiDirect;
                                s.toast = None;
                            })
                            .key("edit-direct"),
                    ),
            ),
        );
    }
    alternative = alternative.child(
        method(k, &icons::USB, t.usb_only_title, t.usb_only_detail).child(
            row().child(
                secondary(k, t.turn_off_wifi)
                    .on_press(|s: &mut AppState| s.one_click_apply_wifi(WifiMode::UsbOnly))
                    .key("wifi-1click-usb"),
            ),
        ),
    );
    f.split(form, alternative)
}
fn method(k: &Kit, glyph: &'static Icon, name: &str, detail: &str) -> El {
    panel(k)
        .gap(15.)
        .child(
            row()
                .center_y()
                .gap(12.)
                .child(icon(glyph, 22.).color(k.c.text_accent))
                .child(title(k, name)),
        )
        .child(note(k, detail).w_full())
}

fn network_picker(f: &mut Form) -> El {
    let s = f.s;
    let k = f.k;
    let t = s.strings();
    let names = &s.networks.names;
    let empty = names.is_empty();
    let current = (!s.wifi.ssid.is_empty()).then_some(s.wifi.ssid.as_str());
    let picker = if s.networks.active.is_empty() {
        Select::new("wifi-network", names)
    } else {
        let groups = names
            .iter()
            .map(|n| {
                let group = if s.networks.active.contains(n) {
                    t.connected_group
                } else {
                    t.saved_networks_group
                };
                (group, n.as_str())
            })
            .collect::<Vec<_>>();
        Select::grouped("wifi-network", &groups)
    };
    let select = picker
        .match_trigger_width()
        .label(t.wifi_network_a11y)
        .placeholder(if empty {
            t.no_saved_networks_found
        } else {
            t.choose_a_network
        })
        .appearance(SelectAppearance::Field)
        .control_size(ControlSize::ExtraLarge)
        .fill()
        .icon(&icons::WIFI)
        .current(current)
        .disabled(empty)
        .open(s.menu == Some("wifi-network"))
        .on_toggle(|s: &mut AppState| s.menu = Some("wifi-network"))
        .on_close(|s: &mut AppState| s.menu = None)
        .on_choose(|s: &mut AppState, name, _| s.select_network(name))
        .build(k, f.overlays);
    let mut group = col()
        .w_full()
        .gap(7.)
        .child(
            row()
                .w_full()
                .center_y()
                .child(label(k, t.network_label))
                .child(space())
                .child(
                    link(k, t.refresh)
                        .on_press(AppState::refresh_networks)
                        .key("btn-rescan-ssid"),
                ),
        )
        .child(select);
    if empty {
        group = group.child(note(k, t.join_network_then_refresh));
    }
    group
}
