//! Application state and protocol action dispatchers for the Rune Epson L3150 Native Suite.

use crate::i18n::{
    Language, LanguagePreference, Strings, ToastMessage, detect_system_language,
    load_preference_from, preference_path, save_preference_to,
};
use epson_protocol::device::DeviceTransportKind;
use epson_protocol::device::{DiscoveredDevice, MediaType, PaperSize, PrintQuality};
use epson_protocol::esci2::{
    ScanAreaPreset, ScanColorMode, ScanOutputFormat, ScanResult, ScanSettings,
};
use epson_protocol::escp2::PrintSettings;
use epson_protocol::maintenance::{
    AlignmentPattern, AlignmentValues, AutoPowerOffTimer, PowerSettings,
};
use epson_protocol::status::PrinterStatus;
use epson_protocol::transport::{
    discover_all_devices, execute_alignment_pattern, execute_flatbed_scan, execute_head_cleaning,
    execute_nozzle_check, execute_power_ink_flushing, execute_print_image, execute_print_test_page,
    execute_save_alignment, execute_set_power_settings, execute_wifi_mode_config,
    query_device_status,
};
use epson_protocol::wifi::{
    WifiApplyResult, WifiConfigError, WifiConfigRequest, WifiMode, WifiSecurity,
};
use rune::{FileDialogOptions, Pixels, TextEdit, Tx};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Wifi,
    Print,
    Scan,
    Maintenance,
    Settings,
}

impl NavTab {
    pub const ALL: &'static [NavTab] = &[
        NavTab::Dashboard,
        NavTab::Print,
        NavTab::Scan,
        NavTab::Wifi,
        NavTab::Maintenance,
        NavTab::Settings,
    ];
    pub fn title(self, lang: Language) -> &'static str {
        lang.tab_title(self)
    }
}

pub struct ToastBanner {
    pub positive: bool,
    pub kind: ToastMessage,
    pub message: String,
}

pub struct AppState {
    pub tab: NavTab,
    pub dark_mode: bool,

    // Localization (only `language_preference` is persisted to disk)
    pub language_preference: LanguagePreference,
    pub system_language: Language,
    preference_path: Option<PathBuf>,

    // Discovered devices & active selection
    pub devices: Vec<DiscoveredDevice>,
    pub selected_device: usize,
    pub status: PrinterStatus,

    // One-Click Wi-Fi Mode state
    pub wifi: WifiConfigRequest,
    pub networks: crate::networks::Networks,
    pub pass_input: TextEdit,
    pub manual_password: bool,
    pub direct_ssid_input: TextEdit,
    pub direct_pass_input: TextEdit,
    pub static_ip_input: TextEdit,
    pub menu: Option<&'static str>,
    pub last_wifi_result: Option<WifiApplyResult>,

    // Print Studio state
    pub print: PrintSettings,
    pub image_path: Option<PathBuf>,
    pub image_preview: Option<Pixels>,
    pub test_page: Pixels,
    pub use_test_page: bool,

    // Scan Studio state
    pub scan: ScanSettings,
    pub scan_preview: Option<Pixels>,
    pub last_scan: Option<ScanResult>,

    // Maintenance & Alignment state
    pub alignment: AlignmentValues,
    pub power_flush_confirm_1: bool,
    pub power_flush_confirm_2: bool,

    // Hardware Power & Sleep Settings
    pub power: PowerSettings,

    // View state
    pub toast: Option<ToastBanner>,
    pub advanced: bool,
    pub align_open: bool,
    pub flush_open: bool,
}

impl AppState {
    pub fn new() -> Self {
        let pref_path = preference_path();
        let pref = pref_path
            .as_deref()
            .map(load_preference_from)
            .unwrap_or_default();
        let system_lang = detect_system_language();
        Self::with_locale(pref, system_lang, pref_path)
    }

    pub fn with_locale(
        language_preference: LanguagePreference,
        system_language: Language,
        preference_path: Option<PathBuf>,
    ) -> Self {
        let wifi = WifiConfigRequest::default();
        Self {
            tab: NavTab::Dashboard,
            dark_mode: false,
            language_preference,
            system_language,
            preference_path,
            devices: vec![DiscoveredDevice::virtual_l3150()],
            selected_device: 0,
            status: PrinterStatus::simulated_ready(),
            networks: Default::default(),
            pass_input: TextEdit::new("").secure(),
            manual_password: false,
            direct_ssid_input: TextEdit::new(&wifi.direct_ssid),
            direct_pass_input: TextEdit::new(&wifi.direct_passphrase).secure(),
            static_ip_input: TextEdit::new(&wifi.static_ip),
            wifi,
            menu: None,
            last_wifi_result: None,
            print: PrintSettings::default(),
            image_path: None,
            image_preview: None,
            test_page: pixels(epson_protocol::escp2::generate_test_page(720, 960)),
            use_test_page: true,
            scan: ScanSettings::default(),
            scan_preview: None,
            last_scan: None,
            alignment: AlignmentValues::default(),
            power_flush_confirm_1: false,
            power_flush_confirm_2: false,
            power: PowerSettings::default(),
            toast: None,
            advanced: false,
            align_open: false,
            flush_open: false,
        }
    }

    pub fn language(&self) -> Language {
        self.language_preference.resolve(self.system_language)
    }

    pub fn strings(&self) -> &'static Strings {
        self.language().strings()
    }

    pub fn set_language_preference(&mut self, pref: LanguagePreference) {
        self.language_preference = pref;
        if self
            .preference_path
            .as_deref()
            .is_none_or(|path| save_preference_to(path, pref).is_err())
        {
            self.set_toast(false, ToastMessage::LanguageNotSaved);
            return;
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|toast| toast.kind == ToastMessage::LanguageNotSaved)
        {
            self.toast = None;
        }
        let lang = self.language();
        if let Some(toast) = &mut self.toast {
            toast.message = toast.kind.text(lang).to_owned();
        }
    }

    pub fn set_language_preference_idx(&mut self, idx: usize) {
        if let Some(&pref) = LanguagePreference::ALL.get(idx) {
            self.set_language_preference(pref);
        }
    }

    pub fn navigate(&mut self, tab: NavTab) {
        if self.tab == NavTab::Wifi && tab != NavTab::Wifi {
            self.set_manual_password(false);
        }
        if tab == NavTab::Wifi && self.tab != tab {
            self.refresh_networks();
        }
        self.tab = tab;
        self.menu = None;
        self.toast = None;
        self.advanced = false;
        self.power_flush_confirm_1 = false;
        self.power_flush_confirm_2 = false;
        self.flush_open = false;
    }

    pub fn disconnected(&self) -> bool {
        matches!(
            self.active_device().transport,
            DeviceTransportKind::VirtualSimulator
        )
    }

    pub fn discover_devices(&mut self) {
        let id = self.active_device().id.clone();
        let mut found = discover_all_devices(Duration::from_millis(650));
        // Discovery always includes an offline preview. Never list it as a physical printer.
        found.retain(|d| !matches!(d.transport, DeviceTransportKind::VirtualSimulator));
        if found.is_empty() {
            found.push(DiscoveredDevice::virtual_l3150());
        }
        let idx = found.iter().position(|d| d.id == id).unwrap_or(0);
        self.devices = found;
        self.select_device(idx);
        if self.disconnected() {
            self.set_toast(false, ToastMessage::NoPrinterFound);
        }
    }

    pub fn select_device(&mut self, idx: usize) {
        self.selected_device = idx;
        self.status = query_device_status(self.active_device());
        self.toast = None;
        self.last_wifi_result = None;
        self.power_flush_confirm_1 = false;
        self.power_flush_confirm_2 = false;
    }

    pub fn active_device(&self) -> &DiscoveredDevice {
        &self.devices[self.selected_device]
    }

    pub fn set_toast(&mut self, positive: bool, kind: ToastMessage) {
        self.toast = Some(ToastBanner {
            positive,
            kind,
            message: kind.text(self.language()).to_owned(),
        });
    }

    pub fn sync_wifi_inputs(&mut self) {
        self.wifi.direct_ssid = self.direct_ssid_input.text.clone();
        self.wifi.direct_passphrase = self.direct_pass_input.text.clone();
        self.wifi.static_ip = self.static_ip_input.text.clone();
    }

    /// One-click Wi-Fi mode switcher: sets mode, validates, and dispatches Boron2 SOAP + ENPC/USB-XCTRL!
    pub fn one_click_apply_wifi(&mut self, mode: WifiMode) {
        self.sync_wifi_inputs();
        self.wifi.mode = mode;

        self.last_wifi_result = None;
        if mode == WifiMode::WifiDirect && self.wifi.direct_ssid.trim().is_empty() {
            self.set_toast(false, ToastMessage::EnterDirectNetworkName);
            return;
        }
        if mode == WifiMode::Infrastructure
            && !self.wifi.dhcp
            && self.wifi.static_ip.parse::<std::net::Ipv4Addr>().is_err()
        {
            self.set_toast(false, ToastMessage::EnterValidIp);
            return;
        }
        if mode == WifiMode::Infrastructure {
            if self.wifi.ssid.is_empty() {
                self.set_toast(false, ToastMessage::ChooseWifiNetworkFirst);
                return;
            }
            // Local queues and the offline preview cannot apply Wi-Fi settings.
            // Never ask the OS for a password if there is no network printer.
            if !matches!(
                self.active_device().transport,
                DeviceTransportKind::Network { .. }
            ) {
                self.set_toast(false, ToastMessage::FindNetworkPrinterBeforeConnecting);
                return;
            }
        }
        let Some(mut request) = self.wifi_request(|list, ssid| list.saved_password(ssid)) else {
            return;
        };
        let result = execute_wifi_mode_config(self.active_device(), &request);
        zeroize::Zeroize::zeroize(&mut request.passphrase);
        match result {
            Ok(res) => {
                self.last_wifi_result = Some(res);
                if matches!(
                    self.active_device().transport,
                    DeviceTransportKind::Network { .. }
                ) {
                    self.set_toast(true, ToastMessage::WifiSetupRequested);
                } else {
                    self.set_toast(false, ToastMessage::FindPrinterOnNetworkForWifi);
                }
            }
            Err(e) => {
                use epson_protocol::transport::TransportError::Wifi;
                self.set_toast(
                    false,
                    match e {
                        Wifi(WifiConfigError::MissingSsid) => ToastMessage::ChooseWifiNetworkFirst,
                        Wifi(WifiConfigError::InvalidPassphrase) => {
                            ToastMessage::InvalidWifiPassphrase
                        }
                        _ => ToastMessage::WifiUpdateFailed,
                    },
                );
            }
        }
    }

    pub fn refresh_networks(&mut self) {
        self.networks = crate::networks::Networks::read();
        self.toast = None;
        if !self.networks.names.contains(&self.wifi.ssid) {
            let next = self.networks.active.first().cloned().unwrap_or_default();
            self.select_network(&next);
        }
    }

    pub fn select_network(&mut self, name: &str) {
        self.menu = None;
        self.toast = None;
        if name != self.wifi.ssid {
            self.set_manual_password(false);
            self.wifi.ssid = name.to_owned();
            self.wifi.security = WifiSecurity::Wpa2Aes;
            self.last_wifi_result = None;
        }
    }

    pub fn set_manual_password(&mut self, manual: bool) {
        self.manual_password = manual;
        self.pass_input = TextEdit::new("").secure();
        self.toast = None;
    }

    // Keep the saved secret out of the UI model and out of unrelated mode changes.
    pub fn wifi_request(
        &mut self,
        lookup: impl FnOnce(&crate::networks::Networks, &str) -> Option<zeroize::Zeroizing<Vec<u8>>>,
    ) -> Option<WifiConfigRequest> {
        let mut request = self.wifi.clone();
        if request.mode != WifiMode::Infrastructure || request.security == WifiSecurity::Open {
            return Some(request);
        }
        if self.manual_password {
            request.passphrase.clone_from(&self.pass_input.text);
        } else if let Some(bytes) = lookup(&self.networks, &request.ssid)
            && (8..=63).contains(&bytes.len())
            && let Ok(value) = std::str::from_utf8(&bytes)
        {
            request.passphrase.push_str(value);
        } else {
            self.set_manual_password(true);
            self.set_toast(false, ToastMessage::NoSavedPasswordAvailable);
            return None;
        }
        Some(request)
    }

    pub fn choose_image(&mut self, tx: &mut Tx) {
        let t = self.strings();
        let options = FileDialogOptions {
            title: t.choose_image_dialog_title.into(),
            ..Default::default()
        }
        .filter(
            t.images_filter_label,
            &["png", "jpg", "jpeg", "bmp", "tif", "tiff"],
        );
        tx.open_file(options, |s: &mut Self, answer, _| match answer {
            Ok(Some(path)) => s.load_image(path),
            Ok(None) => {}
            Err(_) => s.set_toast(false, ToastMessage::CouldNotOpenFilePicker),
        });
    }
    pub fn load_image(&mut self, path: PathBuf) {
        match image::open(&path) {
            Ok(img) => {
                self.image_preview = Some(pixels(img.thumbnail(800, 1000).to_rgb8()));
                self.image_path = Some(path);
                self.use_test_page = false;
                self.toast = None;
            }
            Err(_) => self.set_toast(false, ToastMessage::CouldNotOpenImage),
        }
    }

    pub fn run_print_job(&mut self) {
        if self.disconnected() {
            self.set_toast(false, ToastMessage::ConnectPrinterFirst);
            return;
        }
        let dev = self.active_device();
        let result = if self.use_test_page {
            execute_print_test_page(dev, &self.print)
        } else {
            let Some(path) = &self.image_path else {
                self.set_toast(false, ToastMessage::ChooseImageToPrint);
                return;
            };
            let Ok(img) = image::open(path) else {
                self.set_toast(false, ToastMessage::ChooseImageAgain);
                return;
            };
            execute_print_image(dev, &img.to_rgb8(), &self.print, "Image")
        };
        self.command_result(result, ToastMessage::PrintJobSent);
    }

    pub fn save_scan(&mut self, tx: &mut Tx) {
        let lang = self.language();
        let t = lang.strings();
        let ext = self.scan.output_format.extension();
        let options = FileDialogOptions {
            title: t.save_scan_dialog_title.into(),
            file_name: Some(lang.default_scan_filename(ext)),
            ..Default::default()
        }
        .filter(lang.scan_format(self.scan.output_format), &[ext]);
        tx.save_file(options, |s: &mut Self, answer, _| match answer {
            Ok(Some(path)) => s.run_scan(Some(path)),
            Ok(None) => {}
            Err(_) => s.set_toast(false, ToastMessage::CouldNotOpenSaveDialog),
        });
    }

    pub fn run_scan(&mut self, path: Option<PathBuf>) {
        // The current transport returns sample pixels even after probing a real scanner.
        match execute_flatbed_scan(self.active_device(), &self.scan, path.as_deref()) {
            Ok((img, result)) => {
                self.scan_preview = Some(pixels(img));
                self.last_scan = Some(result);
                self.toast = None;
                if path.is_some() {
                    self.set_toast(true, ToastMessage::SampleScanSaved);
                }
            }
            Err(_) => self.set_toast(false, ToastMessage::CouldNotSaveScan),
        }
    }

    fn command_result(
        &mut self,
        result: Result<
            epson_protocol::transport::CommandExecutionReport,
            epson_protocol::transport::TransportError,
        >,
        sent: ToastMessage,
    ) {
        match (&self.active_device().transport, result) {
            (DeviceTransportKind::VirtualSimulator, _) => {
                self.set_toast(false, ToastMessage::ConnectPrinterFirst)
            }
            (_, Err(_)) => self.set_toast(false, ToastMessage::CouldNotSendRequest),
            (DeviceTransportKind::Usb { .. }, _) => {
                self.set_toast(false, ToastMessage::UsbDeliveryUnconfirmed)
            }
            _ => self.set_toast(true, sent),
        }
    }

    pub fn run_nozzle_check(&mut self) {
        self.command_result(
            execute_nozzle_check(self.active_device()),
            ToastMessage::NozzleCheckSent,
        );
    }
    pub fn run_head_cleaning(&mut self) {
        self.command_result(
            execute_head_cleaning(self.active_device()),
            ToastMessage::HeadCleaningRequested,
        );
    }
    pub fn run_power_ink_flushing(&mut self) {
        if !(self.power_flush_confirm_1 && self.power_flush_confirm_2) {
            self.set_toast(false, ToastMessage::CheckBothPowerCleaningRequirements);
            return;
        }
        self.power_flush_confirm_1 = false;
        self.power_flush_confirm_2 = false;
        self.command_result(
            execute_power_ink_flushing(self.active_device()),
            ToastMessage::PowerCleaningRequested,
        );
    }
    pub fn run_alignment_pattern(&mut self, pat: AlignmentPattern) {
        self.command_result(
            execute_alignment_pattern(self.active_device(), pat),
            ToastMessage::AlignmentSheetSent,
        );
    }
    pub fn run_save_alignment(&mut self) {
        self.command_result(
            execute_save_alignment(self.active_device(), self.alignment),
            ToastMessage::AlignmentSettingsSent,
        );
    }
    pub fn run_save_power_settings(&mut self) {
        self.command_result(
            execute_set_power_settings(self.active_device(), self.power),
            ToastMessage::PowerSettingsSent,
        );
    }

    pub fn set_paper_size_idx(&mut self, idx: usize) {
        if let Some(&p) = PaperSize::ALL.get(idx) {
            self.print.paper_size = p;
        }
    }

    pub fn set_media_type_idx(&mut self, idx: usize) {
        if let Some(&m) = MediaType::ALL.get(idx) {
            self.print.media_type = m;
        }
    }

    pub fn set_quality_idx(&mut self, idx: usize) {
        if let Some(&q) = PrintQuality::ALL.get(idx) {
            self.print.quality = q;
        }
    }

    pub fn set_wifi_security_idx(&mut self, idx: usize) {
        if let Some(&sec) = WifiSecurity::ALL.get(idx) {
            self.wifi.security = sec;
            if sec == WifiSecurity::Open {
                self.set_manual_password(false);
            }
        }
    }

    pub fn set_scan_color_idx(&mut self, idx: usize) {
        if let Some(&cm) = ScanColorMode::ALL.get(idx) {
            self.scan.color_mode = cm;
        }
    }

    pub fn set_scan_area_idx(&mut self, idx: usize) {
        if let Some(&a) = ScanAreaPreset::ALL.get(idx) {
            self.scan.area_preset = a;
        }
    }

    pub fn set_scan_format_idx(&mut self, idx: usize) {
        if let Some(&f) = ScanOutputFormat::ALL.get(idx) {
            self.scan.output_format = f;
        }
    }

    pub fn set_auto_power_off_idx(&mut self, idx: usize) {
        if let Some(&t) = AutoPowerOffTimer::ALL.get(idx) {
            self.power.auto_power_off = t;
        }
    }
}

fn pixels(image: image::RgbImage) -> Pixels {
    let rgba = image::DynamicImage::ImageRgb8(image).into_rgba8();
    Pixels::from_rgba(rgba.width(), rgba.height(), rgba.into_raw())
}
