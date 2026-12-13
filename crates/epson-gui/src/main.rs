//! EPSON L3150 Native Rust Driver Suite — GPU-rendered GUI built with `anomalyco/rune`.
//!
//! Launches the native window on macOS (Metal) or Linux (Vulkan/OpenGL/Wayland/X11 AppImage).
//! Also supports Rune headless rendering for automated visual inspection:
//!   `epson-l3150-suite --snap preview.png --scene wifi --size 1160x760`

#![forbid(unsafe_code)]

mod i18n;
mod icons;
mod networks;
mod state;
mod views;

use i18n::LanguagePreference;
use rune::AppSpec;
use state::{AppState, NavTab};

fn main() {
    rune::run(AppSpec::<AppState> {
        scenes: &[
            ("dashboard", |s| {
                s.tab = NavTab::Dashboard;
            }),
            ("wifi", |s| {
                s.navigate(NavTab::Wifi);
            }),
            // Screenshot fixture. Avoid including the computer's saved SSIDs in shared images.
            ("wifi-picker", |s| {
                s.tab = NavTab::Wifi;
                s.networks.names = ["Home", "Guest", "Office", "Studio"]
                    .map(str::to_owned)
                    .into();
                s.networks.active = vec!["Home".into()];
                s.select_network("Home");
                s.menu = Some("wifi-network");
            }),
            ("print", |s| {
                s.tab = NavTab::Print;
            }),
            ("scan", |s| {
                s.tab = NavTab::Scan;
            }),
            ("maintenance", |s| {
                s.tab = NavTab::Maintenance;
            }),
            ("settings", |s| {
                s.tab = NavTab::Settings;
            }),
            ("dark", |s| {
                s.dark_mode = true;
            }),
            ("light", |s| {
                s.dark_mode = false;
                s.tab = NavTab::Dashboard;
            }),
            ("dashboard-es", |s| {
                s.language_preference = LanguagePreference::Spanish;
                s.tab = NavTab::Dashboard;
            }),
            ("print-es", |s| {
                s.language_preference = LanguagePreference::Spanish;
                s.tab = NavTab::Print;
            }),
            ("scan-es", |s| {
                s.language_preference = LanguagePreference::Spanish;
                s.tab = NavTab::Scan;
            }),
            ("wifi-es", |s| {
                s.language_preference = LanguagePreference::Spanish;
                s.tab = NavTab::Wifi;
                s.networks.names = ["Home", "Guest", "Office", "Studio"]
                    .map(str::to_owned)
                    .into();
                s.networks.active = vec!["Home".into()];
                s.select_network("Home");
            }),
            ("maintenance-es", |s| {
                s.language_preference = LanguagePreference::Spanish;
                s.tab = NavTab::Maintenance;
                s.flush_open = true;
            }),
            ("settings-es", |s| {
                s.language_preference = LanguagePreference::Spanish;
                s.tab = NavTab::Settings;
            }),
        ],
        ..AppSpec::new(
            "Epson L3150",
            (1160.0, 760.0),
            AppState::new,
            views::root_view,
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, LanguagePreference, ToastMessage, load_preference_from};
    use epson_protocol::device::{
        DeviceTransportKind, DiscoveredDevice, InkColor, MediaType, PaperSize, PrintQuality,
    };
    use epson_protocol::esci2::{ScanAreaPreset, ScanColorMode, ScanOutputFormat};
    use epson_protocol::maintenance::AutoPowerOffTimer;
    use epson_protocol::status::{PrinterState, decode_error_code};
    use epson_protocol::wifi::{WifiMode, WifiSecurity};
    use rune::{Env, Runtime};

    fn test_state(pref: LanguagePreference, system: Language) -> AppState {
        AppState::with_locale(pref, system, None)
    }

    fn en_state() -> AppState {
        test_state(LanguagePreference::English, Language::En)
    }

    #[test]
    fn headless_ui_switches_tabs_and_triggers_one_click_wifi_direct() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(en_state(), views::root_view, (1160.0, 760.0), env);
        rt.frame(0.0);

        // Navigate to Wi-Fi Mode tab
        let (x, y) = rt.find("nav-Wifi").expect("Wi-Fi nav tab present");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tab, NavTab::Wifi);

        // Trigger One-Click Wi-Fi Direct AP mode
        let (bx, by) = rt
            .find("wifi-1click-direct")
            .expect("1-Click Wi-Fi Direct button present");
        rt.pointer_down(bx, by);
        rt.pointer_up(bx, by);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.wifi.mode, WifiMode::WifiDirect);
        let res = rt
            .state
            .last_wifi_result
            .as_ref()
            .expect("Wi-Fi apply result recorded");
        assert!(res.success);
        assert!(res.soap_payload_bytes > 200);
        assert!(res.enpc_payload_bytes > 14);
    }

    #[test]
    fn headless_ui_triggers_nozzle_check_and_scan_preview() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(en_state(), views::root_view, (1160.0, 760.0), env);
        rt.frame(0.0);

        // Trigger Nozzle Check from Overview Quick Actions
        let (nx, ny) = rt.find("qa-nozzle").expect("Nozzle check button");
        rt.pointer_down(nx, ny);
        rt.pointer_up(nx, ny);
        rt.frame(1.0 / 60.0);
        assert!(
            rt.state
                .toast
                .as_ref()
                .is_some_and(|t| !t.positive && t.message.contains("Connect"))
        );

        // Trigger Quick Flatbed Scan -> switches to Scan tab and populates last_scan
        let (sx, sy) = rt.find("qa-quick-scan").expect("Quick scan button");
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tab, NavTab::Scan);
        assert!(rt.state.last_scan.is_some());
    }

    fn runtime_with(mut state: AppState, tab: NavTab) -> Runtime<AppState> {
        state.tab = tab;
        let mut rt = Runtime::new(
            state,
            views::root_view,
            (1160., 760.),
            Env {
                system_dark: false,
                scale: 2.,
            },
        );
        rt.frame(0.);
        rt
    }

    fn runtime(tab: NavTab) -> Runtime<AppState> {
        runtime_with(en_state(), tab)
    }

    fn click(rt: &mut Runtime<AppState>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
    }

    fn visible_text(rt: &Runtime<AppState>) -> String {
        rt.elements()
            .into_iter()
            .filter_map(|e| e.text)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn screens_omit_diagnostics_and_sample_ink() {
        let mut rt = runtime(NavTab::Dashboard);
        for &tab in NavTab::ALL {
            click(&mut rt, &format!("nav-{tab:?}"));
            assert_eq!(rt.state.tab, tab);
            let visible = visible_text(&rt);
            for term in [
                "Rust",
                "Native Suite",
                "Rosetta",
                "ONLINE",
                "Simulator",
                "Idle",
                "Boron2",
                "ESC/",
                "NVRAM",
                "CUPS",
                "ST2",
                "ENPC",
                "86%",
                "72%",
                "12345678",
            ] {
                assert!(!visible.contains(term), "{tab:?} exposed {term}");
            }
        }
    }
    #[test]
    fn print_dialog_and_paper_selection() {
        let mut rt = runtime(NavTab::Print);
        click(&mut rt, "choose-image");
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(1. / 60.);
        assert!(rt.state.use_test_page);
        click(&mut rt, "copies-inc");
        assert_eq!(rt.state.print.copies, 2);
        click(&mut rt, "Paper size-trigger");
        assert_eq!(rt.state.menu, Some("Paper size"));
        rt.frame(0.3);
        click(&mut rt, "option1");
        assert_eq!(rt.state.print.paper_size, PaperSize::Letter);
        assert!(rt.state.menu.is_none());
    }

    #[test]
    fn cleaning_checks_reset_on_cancel() {
        let mut rt = runtime(NavTab::Maintenance);
        click(&mut rt, "flush-toggle");
        click(&mut rt, "pif-cb1");
        assert!(rt.state.power_flush_confirm_1);
        assert!(!rt.state.power_flush_confirm_2);
        click(&mut rt, "flush-toggle");
        assert!(!rt.state.power_flush_confirm_1);
    }

    #[test]
    fn wifi_errors_are_actionable_and_clear_on_navigation() {
        let mut rt = runtime(NavTab::Wifi);

        click(&mut rt, "wifi-1click-infra");
        assert!(
            rt.state
                .toast
                .as_ref()
                .is_some_and(|t| !t.positive && t.message.contains("Choose a Wi-Fi"))
        );
        click(&mut rt, "nav-Settings");
        assert!(rt.state.toast.is_none());
    }

    #[test]
    fn network_dropdown_clears_the_previous_password() {
        let mut state = en_state();
        state.tab = NavTab::Wifi;
        state.networks.names = vec!["Home".into(), "Studio".into()];
        state.select_network("Home");
        let mut rt = Runtime::new(
            state,
            views::root_view,
            (1160., 760.),
            Env {
                system_dark: false,
                scale: 2.,
            },
        );
        rt.frame(0.);
        assert!(rt.find("wifi-pass-input").is_none());
        click(&mut rt, "advanced");
        click(&mut rt, "switch-Enter password manually");
        assert!(rt.find("wifi-pass-input").is_some());
        rt.state.pass_input = rune::TextEdit::new("test-only").secure();
        assert!(rt.find("wifi-ssid-input").is_none());
        click(&mut rt, "wifi-network-trigger");
        assert_eq!(rt.state.menu, Some("wifi-network"));
        rt.frame(0.3);
        click(&mut rt, "option1");
        assert_eq!(rt.state.wifi.ssid, "Studio");
        assert!(rt.state.pass_input.text.is_empty());
        assert!(rt.state.pass_input.is_masked());
        assert!(rt.state.menu.is_none());
    }

    #[test]
    fn saved_wifi_password_is_scoped_to_connect_and_falls_back_to_manual() {
        let mut s = en_state();
        s.select_network("Home");
        let request = s
            .wifi_request(|_, ssid| {
                assert_eq!(ssid, "Home");
                Some(zeroize::Zeroizing::new(b"saved-test".to_vec()))
            })
            .unwrap();
        assert_eq!(request.passphrase, "saved-test");
        assert!(s.pass_input.text.is_empty() && s.wifi.passphrase.is_empty());
        assert!(!s.manual_password);
        assert!(s.wifi_request(|_, _| None).is_none());
        assert!(s.manual_password);
        s.pass_input = rune::TextEdit::new("manual-test").secure();
        let request = s
            .wifi_request(|_, _| panic!("unexpected password lookup"))
            .unwrap();
        assert_eq!(request.passphrase, "manual-test");
        s.select_network("Guest");
        assert!(!s.manual_password && s.pass_input.text.is_empty());
        s.wifi.security = WifiSecurity::Open;
        assert!(
            s.wifi_request(|_, _| panic!())
                .unwrap()
                .passphrase
                .is_empty()
        );
        s.wifi.mode = WifiMode::UsbOnly;
        assert!(
            s.wifi_request(|_, _| panic!())
                .unwrap()
                .passphrase
                .is_empty()
        );
    }

    #[test]
    fn settings_language_override_applies_live_and_persists_only_preference() {
        let dir = std::env::temp_dir().join(format!(
            "epson-gui-settings-lang-test-{}",
            std::process::id()
        ));
        let pref_path = dir.join("language");
        let _ = std::fs::remove_dir_all(&dir);

        let state = AppState::with_locale(
            LanguagePreference::System,
            Language::En,
            Some(pref_path.clone()),
        );
        let mut rt = runtime_with(state, NavTab::Settings);
        assert_eq!(rt.state.language(), Language::En);
        assert!(visible_text(&rt).contains("Power saving"));
        assert!(visible_text(&rt).contains("System default (English)"));

        // Trigger a toast and toggle dark mode so we verify live toast re-translation
        // and that only the language preference is written to disk.
        click(&mut rt, "switch-Dark mode");
        assert!(rt.state.dark_mode);
        click(&mut rt, "btn-save-power");
        assert!(
            rt.state
                .toast
                .as_ref()
                .is_some_and(|t| t.message.contains("Connect a printer first"))
        );

        // Switch language live to Spanish via Settings dropdown.
        click(&mut rt, "language-trigger");
        assert_eq!(rt.state.menu, Some("language"));
        rt.frame(0.3);
        click(&mut rt, "option2");
        assert_eq!(rt.state.language_preference, LanguagePreference::Spanish);
        assert_eq!(rt.state.language(), Language::Es);
        let text_es = visible_text(&rt);
        assert!(text_es.contains("Ajustes"));
        assert!(text_es.contains("Ahorro de energía"));
        assert!(text_es.contains("Idioma"));
        assert!(text_es.contains("Modo oscuro"));
        assert!(
            rt.state
                .toast
                .as_ref()
                .is_some_and(|t| t.message.contains("Conecta primero una impresora"))
        );

        // Verify disk contains only the language preference.
        let saved = std::fs::read_to_string(&pref_path).expect("saved preference file");
        assert_eq!(saved.trim(), "es");
        assert_eq!(
            load_preference_from(&pref_path),
            LanguagePreference::Spanish
        );

        // Switch back to System default (which follows system_language = En).
        click(&mut rt, "language-trigger");
        rt.frame(0.3);
        click(&mut rt, "option0");
        assert_eq!(rt.state.language_preference, LanguagePreference::System);
        assert_eq!(rt.state.language(), Language::En);
        assert_eq!(load_preference_from(&pref_path), LanguagePreference::System);

        // Explicit English override wins when system language is Spanish.
        let mut es_system = runtime_with(
            AppState::with_locale(
                LanguagePreference::System,
                Language::Es,
                Some(pref_path.clone()),
            ),
            NavTab::Settings,
        );
        assert_eq!(es_system.state.language(), Language::Es);
        assert!(visible_text(&es_system).contains("Idioma del sistema (español)"));
        click(&mut es_system, "language-trigger");
        es_system.frame(0.3);
        click(&mut es_system, "option1");
        assert_eq!(
            es_system.state.language_preference,
            LanguagePreference::English
        );
        assert_eq!(es_system.state.language(), Language::En);
        assert_eq!(
            load_preference_from(&pref_path),
            LanguagePreference::English
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn language_override_warns_when_storage_is_unavailable() {
        let mut state = en_state();
        state.set_language_preference(LanguagePreference::Spanish);
        assert_eq!(state.language(), Language::Es);
        assert_eq!(
            state.toast.unwrap().message,
            ToastMessage::LanguageNotSaved.text(Language::Es)
        );
    }

    #[test]
    fn spanish_screens_render_localized_copy_and_omit_diagnostics() {
        let mut state = test_state(LanguagePreference::System, Language::Es);
        state.networks.names = vec!["MiRedCasa".into(), "Invitados".into()];
        state.networks.active = vec!["MiRedCasa".into()];
        state.select_network("MiRedCasa");

        let mut rt = runtime_with(state, NavTab::Dashboard);
        let expected_by_tab: [(NavTab, &[&str]); 6] = [
            (
                NavTab::Dashboard,
                &[
                    "Resumen",
                    "EcoTank L3150",
                    "No hay impresora conectada",
                    "Buscar impresora",
                    "Niveles de tinta",
                    "Negro",
                    "Cian",
                    "Amarillo",
                    "Acciones rápidas",
                ],
            ),
            (
                NavTab::Print,
                &[
                    "Imprimir",
                    "Página de prueba",
                    "Elegir imagen…",
                    "Tamaño de papel",
                    "Tipo de papel",
                    "Calidad",
                    "Copias",
                    "Escala de grises",
                    "Sin bordes",
                    "Más opciones",
                ],
            ),
            (
                NavTab::Scan,
                &[
                    "Escanear",
                    "Vista previa",
                    "Previsualizar muestra",
                    "Área de escaneo",
                    "Resolución",
                    "Tipo de archivo",
                    "Guardar muestra…",
                ],
            ),
            (
                NavTab::Wifi,
                &[
                    "Wi-Fi",
                    "Unirse a una red",
                    "Conectar",
                    "Wi-Fi Direct",
                    "Solo USB",
                    "Desactivar Wi-Fi",
                ],
            ),
            (
                NavTab::Maintenance,
                &[
                    "Mantenimiento",
                    "Calidad de impresión",
                    "Prueba de inyectores",
                    "Limpieza de cabezales",
                    "Alineación de cabezales",
                    "Limpieza profunda",
                    "Limpieza a fondo",
                ],
            ),
            (
                NavTab::Settings,
                &[
                    "Ajustes",
                    "General",
                    "Modo oscuro",
                    "Idioma",
                    "Ahorro de energía",
                    "Reposo tras",
                    "Guardar ajustes de energía",
                ],
            ),
        ];

        for (tab, expected) in expected_by_tab {
            click(&mut rt, &format!("nav-{tab:?}"));
            assert_eq!(rt.state.tab, tab);
            let visible = visible_text(&rt);
            for needle in expected {
                assert!(
                    visible.contains(needle),
                    "{tab:?} missing Spanish copy {needle:?} in: {visible}"
                );
            }
            for forbidden in [
                "Rust",
                "Native Suite",
                "Rosetta",
                "ONLINE",
                "Simulator",
                "Simulador",
                "Idle",
                "Inactivo",
                "Boron2",
                "ESC/",
                "NVRAM",
                "CUPS",
                "ST2",
                "ENPC",
                "86%",
                "72%",
                "12345678",
            ] {
                assert!(!visible.contains(forbidden), "{tab:?} exposed {forbidden}");
            }
        }

        // Verify Spanish dialogs, network error remediation, and Wi-Fi Direct view.
        click(&mut rt, "nav-Print");
        click(&mut rt, "choose-image");
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(1. / 60.);
        click(&mut rt, "nav-Scan");
        click(&mut rt, "btn-scan-save");
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(1. / 60.);

        rt.state.devices = vec![DiscoveredDevice {
            id: "net-l3150".into(),
            model: "EPSON L3150 Series".into(),
            serial: "DEMO000001".into(),
            mac_address: None,
            transport: DeviceTransportKind::Network {
                ip: "192.168.1.44".into(),
                print_port: 9100,
                scan_port: 1865,
                enpc_port: 3289,
            },
            supports_wifi_direct: true,
            supports_scanner: true,
            firmware: "1.0".into(),
        }];
        rt.state.selected_device = 0;
        rt.state.status.error = decode_error_code(0x06);
        click(&mut rt, "nav-Dashboard");
        let dash = visible_text(&rt);
        assert!(dash.contains("Lista  ·  192.168.1.44"));
        assert!(dash.contains("Carga papel en la bandeja trasera"));

        click(&mut rt, "nav-Wifi");
        rt.state.networks.names = vec!["MiRedCasa".into(), "Invitados".into()];
        rt.state.networks.active = vec!["MiRedCasa".into()];
        rt.state.select_network("MiRedCasa");
        rt.frame(1. / 60.);
        click(&mut rt, "advanced");
        let wifi_es = visible_text(&rt);
        assert!(
            wifi_es.contains("sin cifrado"),
            "Expected plaintext warning in: {wifi_es}"
        );
        assert!(wifi_es.contains("MiRedCasa"));
    }

    #[test]
    fn all_model_labels_and_toasts_have_english_and_spanish_translations() {
        for lang in [Language::En, Language::Es] {
            for &p in PaperSize::ALL {
                assert!(!lang.paper_size(p).is_empty());
            }
            for &m in MediaType::ALL {
                assert!(!lang.media_type(m).is_empty());
            }
            for &q in PrintQuality::ALL {
                assert!(!lang.print_quality(q).is_empty());
            }
            for &a in ScanAreaPreset::ALL {
                assert!(!lang.scan_area(a).is_empty());
            }
            for &c in ScanColorMode::ALL {
                assert!(!lang.scan_color(c).is_empty());
            }
            for &f in ScanOutputFormat::ALL {
                assert!(!lang.scan_format(f).is_empty());
            }
            for &sec in WifiSecurity::ALL {
                assert!(!lang.wifi_security(sec).is_empty());
            }
            for &timer in AutoPowerOffTimer::ALL {
                assert!(!lang.auto_power_off(timer).is_empty());
            }
            for color in InkColor::SLOTS {
                assert!(!lang.ink_color(color).is_empty());
            }
            for state in [
                PrinterState::Idle,
                PrinterState::Printing,
                PrinterState::Busy,
                PrinterState::Cleaning,
                PrinterState::Initializing,
                PrinterState::Error,
                PrinterState::SelfTest,
                PrinterState::FactoryReset,
                PrinterState::DeepSleep,
                PrinterState::Offline,
                PrinterState::Unknown(0x99),
            ] {
                assert!(!lang.printer_state(state).is_empty());
            }
            for code in [0x00, 0x01, 0x04, 0x05, 0x06, 0x10, 0x1A, 0x2A, 0x2C, 0x99] {
                assert!(!lang.printer_error_remediation(code).is_empty());
            }
            assert!(!ToastMessage::ConnectPrinterFirst.text(lang).is_empty());
            assert!(!lang.minutes_full(1).is_empty());
            assert!(!lang.minutes_full(10).is_empty());
        }
        assert_eq!(Language::En.minutes_full(1), "1 minute");
        assert_eq!(Language::En.minutes_full(5), "5 minutes");
        assert_eq!(Language::Es.minutes_full(1), "1 minuto");
        assert_eq!(Language::Es.minutes_full(5), "5 minutos");
    }
}
