//! English and Spanish localization, system language detection, and preference persistence.

use crate::state::NavTab;
use epson_protocol::device::{InkColor, MediaType, PaperSize, PrintQuality};
use epson_protocol::esci2::{ScanAreaPreset, ScanColorMode, ScanOutputFormat};
use epson_protocol::maintenance::AutoPowerOffTimer;
use epson_protocol::status::PrinterState;
use epson_protocol::wifi::WifiSecurity;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Supported UI display languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    En,
    Es,
}

/// Persisted language setting controlled from Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LanguagePreference {
    #[default]
    System,
    English,
    Spanish,
}

impl LanguagePreference {
    pub const ALL: &'static [Self] = &[Self::System, Self::English, Self::Spanish];

    pub fn resolve(self, system: Language) -> Language {
        match self {
            Self::System => system,
            Self::English => Language::En,
            Self::Spanish => Language::Es,
        }
    }

    pub fn as_storage_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::English => "en",
            Self::Spanish => "es",
        }
    }

    pub fn from_storage_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Self::English,
            "es" | "spanish" | "español" => Self::Spanish,
            _ => Self::System,
        }
    }
}

/// Parse a BCP 47 / POSIX locale tag (e.g. `es-MX`, `es_ES.UTF-8`, `es-419`, `en_US`)
/// into a supported UI language.
pub fn parse_language_tag(tag: &str) -> Option<Language> {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_modifier = trimmed.split('@').next().unwrap_or("");
    let without_encoding = without_modifier.split('.').next().unwrap_or("");
    let primary = without_encoding.split(['-', '_']).next().unwrap_or("");
    if primary.eq_ignore_ascii_case("es") {
        Some(Language::Es)
    } else if primary.eq_ignore_ascii_case("en") {
        Some(Language::En)
    } else {
        None
    }
}

/// Pick the first supported language from an ordered list of preferred language tags.
#[cfg(any(target_os = "macos", test))]
pub fn resolve_language_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Language {
    for tag in tags {
        if let Some(lang) = parse_language_tag(tag) {
            return lang;
        }
    }
    Language::En
}

fn is_c_locale(val: &str) -> bool {
    let trimmed = val.trim();
    let base = trimmed
        .split('@')
        .next()
        .unwrap_or("")
        .split('.')
        .next()
        .unwrap_or("");
    base.eq_ignore_ascii_case("C") || base.eq_ignore_ascii_case("POSIX")
}

/// Resolve language from standard POSIX / GNU locale environment variables.
pub fn resolve_posix_locale(
    language: Option<&str>,
    lc_all: Option<&str>,
    lc_messages: Option<&str>,
    lang: Option<&str>,
) -> Language {
    fn non_empty(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|s| !s.is_empty())
    }
    let lc_all = non_empty(lc_all);
    let lc_messages = non_empty(lc_messages);
    let lang = non_empty(lang);
    let language = non_empty(language);

    // Per GNU gettext / POSIX rules, an effective C or POSIX locale disables LANGUAGE.
    let effective = lc_all.or(lc_messages).or(lang);
    if effective.is_some_and(is_c_locale) {
        return Language::En;
    }

    if let Some(list) = language {
        for entry in list.split(':') {
            if is_c_locale(entry) {
                return Language::En;
            }
            if let Some(matched) = parse_language_tag(entry) {
                return matched;
            }
        }
    }

    effective.and_then(parse_language_tag).unwrap_or_default()
}

fn detect_posix_system_language() -> Language {
    let language = std::env::var("LANGUAGE").ok();
    let lc_all = std::env::var("LC_ALL").ok();
    let lc_messages = std::env::var("LC_MESSAGES").ok();
    let lang = std::env::var("LANG").ok();
    resolve_posix_locale(
        language.as_deref(),
        lc_all.as_deref(),
        lc_messages.as_deref(),
        lang.as_deref(),
    )
}

/// Detect the operating system UI language.
///
/// On macOS this reads `NSLocale.preferredLanguages`, which works when launched from Finder,
/// honors per-app macOS language overrides, and respects the user's ordered language list.
/// On Linux it follows standard `LANGUAGE` / `LC_ALL` / `LC_MESSAGES` / `LANG` precedence.
pub fn detect_system_language() -> Language {
    #[cfg(target_os = "macos")]
    {
        let preferred: Vec<String> = objc2_foundation::NSLocale::preferredLanguages()
            .iter()
            .map(|s| s.to_string())
            .collect();
        if !preferred.is_empty() {
            return resolve_language_tags(preferred.iter().map(String::as_str));
        }
        detect_posix_system_language()
    }

    #[cfg(not(target_os = "macos"))]
    {
        detect_posix_system_language()
    }
}

fn preference_path_with(
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    is_macos: bool,
) -> Option<PathBuf> {
    if is_macos {
        let home = home.filter(|h| !h.is_empty())?;
        return Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("io.github.charlexmachina.epson-l3150")
                .join("language"),
        );
    }

    if let Some(xdg) = xdg_config_home.filter(|v| !v.is_empty()) {
        let base = PathBuf::from(xdg);
        if base.is_absolute() {
            return Some(base.join("epson-l3150-suite").join("language"));
        }
    }

    let home = home.filter(|h| !h.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("epson-l3150-suite")
            .join("language"),
    )
}

/// Platform-appropriate path for persisting only the user's language preference.
pub fn preference_path() -> Option<PathBuf> {
    preference_path_with(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
        cfg!(target_os = "macos"),
    )
}

/// Load the persisted language preference from `path`, defaulting to `System` on any error.
pub fn load_preference_from(path: &Path) -> LanguagePreference {
    fs::read_to_string(path)
        .map(|raw| LanguagePreference::from_storage_str(&raw))
        .unwrap_or_default()
}

/// Persist only the language preference atomically to `path`.
pub fn save_preference_to(path: &Path, pref: LanguagePreference) -> io::Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".language.{}.{seq}.tmp", std::process::id());
    let tmp_path = path.with_file_name(tmp_name);
    let write_result = fs::write(&tmp_path, format!("{}\n", pref.as_storage_str()));
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

/// Typed toast notifications so active banners can re-translate live on language changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastMessage {
    LanguageNotSaved,
    NoPrinterFound,
    EnterDirectNetworkName,
    EnterValidIp,
    ChooseWifiNetworkFirst,
    FindNetworkPrinterBeforeConnecting,
    WifiSetupRequested,
    FindPrinterOnNetworkForWifi,
    InvalidWifiPassphrase,
    WifiUpdateFailed,
    NoSavedPasswordAvailable,
    CouldNotOpenFilePicker,
    CouldNotOpenImage,
    ConnectPrinterFirst,
    ChooseImageToPrint,
    ChooseImageAgain,
    PrintJobSent,
    CouldNotOpenSaveDialog,
    SampleScanSaved,
    CouldNotSaveScan,
    CouldNotSendRequest,
    UsbDeliveryUnconfirmed,
    NozzleCheckSent,
    HeadCleaningRequested,
    CheckBothPowerCleaningRequirements,
    PowerCleaningRequested,
    AlignmentSheetSent,
    AlignmentSettingsSent,
    PowerSettingsSent,
}

impl ToastMessage {
    pub fn text(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::LanguageNotSaved, Language::En) => {
                "Couldn’t save the language. This change applies until you close the app."
            }
            (Self::LanguageNotSaved, Language::Es) => {
                "No se pudo guardar el idioma. El cambio se aplicará hasta que cierres la aplicación."
            }
            (Self::NoPrinterFound, Language::En) => {
                "No printer found. Check the USB cable or connect to the same Wi-Fi network."
            }
            (Self::NoPrinterFound, Language::Es) => {
                "No se encontró ninguna impresora. Comprueba el cable USB o conéctate a la misma red Wi-Fi."
            }

            (Self::EnterDirectNetworkName, Language::En) => {
                "Enter a name for the printer’s network."
            }
            (Self::EnterDirectNetworkName, Language::Es) => {
                "Introduce un nombre para la red de la impresora."
            }

            (Self::EnterValidIp, Language::En) => "Enter a valid IP address.",
            (Self::EnterValidIp, Language::Es) => "Introduce una dirección IP válida.",

            (Self::ChooseWifiNetworkFirst, Language::En) => "Choose a Wi-Fi network first.",
            (Self::ChooseWifiNetworkFirst, Language::Es) => "Elige primero una red Wi-Fi.",

            (Self::FindNetworkPrinterBeforeConnecting, Language::En) => {
                "Find your network printer in Overview before connecting."
            }
            (Self::FindNetworkPrinterBeforeConnecting, Language::Es) => {
                "Busca tu impresora en red desde Resumen antes de conectarla."
            }

            (Self::WifiSetupRequested, Language::En) => {
                "Wi-Fi setup requested. Check the Wi-Fi light on your printer."
            }
            (Self::WifiSetupRequested, Language::Es) => {
                "Configuración Wi-Fi enviada. Comprueba la luz de Wi-Fi en la impresora."
            }

            (Self::FindPrinterOnNetworkForWifi, Language::En) => {
                "Find the printer on your network to change its Wi-Fi settings."
            }
            (Self::FindPrinterOnNetworkForWifi, Language::Es) => {
                "Busca la impresora en tu red para cambiar sus ajustes de Wi-Fi."
            }

            (Self::InvalidWifiPassphrase, Language::En) => {
                "Use a password with 8 to 63 characters."
            }
            (Self::InvalidWifiPassphrase, Language::Es) => {
                "Usa una contraseña de 8 a 63 caracteres."
            }

            (Self::WifiUpdateFailed, Language::En) => {
                "Couldn’t update Wi-Fi. Check the printer connection and try again."
            }
            (Self::WifiUpdateFailed, Language::Es) => {
                "No se pudo actualizar el Wi-Fi. Comprueba la conexión de la impresora e inténtalo de nuevo."
            }

            (Self::NoSavedPasswordAvailable, Language::En) => {
                "No saved password was available. Enter it to connect."
            }
            (Self::NoSavedPasswordAvailable, Language::Es) => {
                "No se pudo obtener la contraseña guardada. Escríbela para conectarte."
            }

            (Self::CouldNotOpenFilePicker, Language::En) => "Couldn’t open the file picker.",
            (Self::CouldNotOpenFilePicker, Language::Es) => {
                "No se pudo abrir el selector de archivos."
            }

            (Self::CouldNotOpenImage, Language::En) => {
                "Couldn’t open that image. Try a PNG, JPEG, BMP or TIFF file."
            }
            (Self::CouldNotOpenImage, Language::Es) => {
                "No se pudo abrir esa imagen. Prueba con un archivo PNG, JPEG, BMP o TIFF."
            }

            (Self::ConnectPrinterFirst, Language::En) => {
                "Connect a printer first. Choose Find printer in Overview."
            }
            (Self::ConnectPrinterFirst, Language::Es) => {
                "Conecta primero una impresora. Elige Buscar impresora en Resumen."
            }

            (Self::ChooseImageToPrint, Language::En) => "Choose an image to print.",
            (Self::ChooseImageToPrint, Language::Es) => "Elige una imagen para imprimir.",

            (Self::ChooseImageAgain, Language::En) => {
                "Choose the image again. The file couldn’t be opened."
            }
            (Self::ChooseImageAgain, Language::Es) => {
                "Vuelve a elegir la imagen. No se pudo abrir el archivo."
            }

            (Self::PrintJobSent, Language::En) => "Print job sent.",
            (Self::PrintJobSent, Language::Es) => "Trabajo de impresión enviado.",

            (Self::CouldNotOpenSaveDialog, Language::En) => "Couldn’t open the save dialog.",
            (Self::CouldNotOpenSaveDialog, Language::Es) => {
                "No se pudo abrir el cuadro de diálogo para guardar."
            }

            (Self::SampleScanSaved, Language::En) => "Sample scan saved.",
            (Self::SampleScanSaved, Language::Es) => "Escaneo de muestra guardado.",

            (Self::CouldNotSaveScan, Language::En) => {
                "Couldn’t save the scan. Choose a different folder."
            }
            (Self::CouldNotSaveScan, Language::Es) => {
                "No se pudo guardar el escaneo. Elige otra carpeta."
            }

            (Self::CouldNotSendRequest, Language::En) => {
                "Couldn’t send the request. Check your printer connection."
            }
            (Self::CouldNotSendRequest, Language::Es) => {
                "No se pudo enviar la solicitud. Comprueba la conexión con la impresora."
            }

            (Self::UsbDeliveryUnconfirmed, Language::En) => {
                "Check your printer. USB delivery couldn’t be confirmed."
            }
            (Self::UsbDeliveryUnconfirmed, Language::Es) => {
                "Revisa tu impresora. No se pudo confirmar el envío por USB."
            }

            (Self::NozzleCheckSent, Language::En) => "Nozzle check sent to the printer.",
            (Self::NozzleCheckSent, Language::Es) => "Prueba de inyectores enviada a la impresora.",

            (Self::HeadCleaningRequested, Language::En) => "Print head cleaning requested.",
            (Self::HeadCleaningRequested, Language::Es) => "Limpieza de cabezales solicitada.",

            (Self::CheckBothPowerCleaningRequirements, Language::En) => {
                "Check both requirements before starting a power cleaning."
            }
            (Self::CheckBothPowerCleaningRequirements, Language::Es) => {
                "Marca ambos requisitos antes de iniciar una limpieza a fondo."
            }

            (Self::PowerCleaningRequested, Language::En) => "Power cleaning requested.",
            (Self::PowerCleaningRequested, Language::Es) => "Limpieza a fondo solicitada.",

            (Self::AlignmentSheetSent, Language::En) => "Alignment sheet sent to the printer.",
            (Self::AlignmentSheetSent, Language::Es) => {
                "Hoja de alineación enviada a la impresora."
            }

            (Self::AlignmentSettingsSent, Language::En) => "Alignment settings sent.",
            (Self::AlignmentSettingsSent, Language::Es) => "Ajustes de alineación enviados.",

            (Self::PowerSettingsSent, Language::En) => "Power settings sent.",
            (Self::PowerSettingsSent, Language::Es) => "Ajustes de energía enviados.",
        }
    }
}

/// Complete static string catalog for a UI language.
pub struct Strings {
    // Shared controls
    pub more_options: &'static str,
    pub dismiss: &'static str,
    pub refresh: &'static str,

    // Dialogs
    pub choose_image_dialog_title: &'static str,
    pub images_filter_label: &'static str,
    pub save_scan_dialog_title: &'static str,

    // Dashboard / Overview
    pub no_printer_connected: &'static str,
    pub find_printer: &'static str,
    pub find_printers: &'static str,
    pub printer_label: &'static str,
    pub ink_levels: &'static str,
    pub connect_to_see_ink: &'static str,
    pub check_printer_tanks: &'static str,
    pub quick_actions: &'static str,
    pub qa_print_test_page: &'static str,
    pub qa_quick_scan: &'static str,
    pub qa_nozzle_check: &'static str,
    pub qa_head_cleaning: &'static str,
    pub qa_wifi_direct: &'static str,

    // Print
    pub image_fallback: &'static str,
    pub test_page: &'static str,
    pub choose_image_btn: &'static str,
    pub use_test_page: &'static str,
    pub copies: &'static str,
    pub fewer_copies: &'static str,
    pub more_copies: &'static str,
    pub paper_size: &'static str,
    pub paper_type: &'static str,
    pub quality: &'static str,
    pub grayscale: &'static str,
    pub borderless: &'static str,
    pub print_test_page: &'static str,
    pub print_image: &'static str,
    pub high_speed: &'static str,
    pub quiet_mode: &'static str,
    pub mirror_image: &'static str,
    pub thick_paper: &'static str,
    pub skip_blank_pages: &'static str,
    pub brightness: &'static str,
    pub contrast: &'static str,
    pub saturation: &'static str,
    pub reset_adjustments: &'static str,

    // Scan
    pub sample_scan: &'static str,
    pub scan_preview: &'static str,
    pub preview_sample: &'static str,
    pub remove_dust: &'static str,
    pub reduce_moire: &'static str,
    pub scan_area: &'static str,
    pub color: &'static str,
    pub resolution: &'static str,
    pub file_type: &'static str,
    pub save_sample_btn: &'static str,
    pub sample_only_note: &'static str,

    // Wi-Fi
    pub wifi_direct: &'static str,
    pub wifi_direct_note: &'static str,
    pub network_name: &'static str,
    pub printer_network_placeholder: &'static str,
    pub password: &'static str,
    pub password_length_placeholder: &'static str,
    pub enable_wifi_direct: &'static str,
    pub join_a_network: &'static str,
    pub join_network_note: &'static str,
    pub enter_wifi_password_placeholder: &'static str,
    pub connect_uses_saved_password: &'static str,
    pub security: &'static str,
    pub automatic_ip: &'static str,
    pub enter_password_manually: &'static str,
    pub ip_address: &'static str,
    pub connect: &'static str,
    pub wifi_network_title: &'static str,
    pub wifi_network_detail: &'static str,
    pub set_up_network: &'static str,
    pub wifi_direct_alt_detail: &'static str,
    pub edit_details: &'static str,
    pub usb_only_title: &'static str,
    pub usb_only_detail: &'static str,
    pub turn_off_wifi: &'static str,
    pub connected_group: &'static str,
    pub saved_networks_group: &'static str,
    pub wifi_network_a11y: &'static str,
    pub no_saved_networks_found: &'static str,
    pub choose_a_network: &'static str,
    pub network_label: &'static str,
    pub join_network_then_refresh: &'static str,

    // Maintenance
    pub print_quality_section: &'static str,
    pub nozzle_check_title: &'static str,
    pub nozzle_check_detail: &'static str,
    pub print_pattern_btn: &'static str,
    pub head_cleaning_title: &'static str,
    pub head_cleaning_detail: &'static str,
    pub clean_print_head_btn: &'static str,
    pub alignment_title: &'static str,
    pub alignment_detail: &'static str,
    pub close_alignment_btn: &'static str,
    pub align_print_head_btn: &'static str,
    pub alignment_instructions: &'static str,
    pub print_vertical_sheet_btn: &'static str,
    pub print_horizontal_sheet_btn: &'static str,
    pub save_alignment_btn: &'static str,
    pub deep_cleaning_section: &'static str,
    pub power_cleaning_title: &'static str,
    pub power_cleaning_detail: &'static str,
    pub cancel_btn: &'static str,
    pub review_steps_btn: &'static str,
    pub start_power_cleaning_btn: &'static str,
    pub power_flush_check_tanks: &'static str,
    pub power_flush_check_cooldown: &'static str,

    // Settings
    pub general_section: &'static str,
    pub dark_mode: &'static str,
    pub language_label: &'static str,
    pub power_saving_section: &'static str,
    pub sleep_after: &'static str,
    pub turn_off_after_inactivity: &'static str,
    pub turn_off_when_disconnected: &'static str,
    pub save_power_settings_btn: &'static str,
}

static EN: Strings = Strings {
    more_options: "More options",
    dismiss: "Dismiss",
    refresh: "Refresh",

    choose_image_dialog_title: "Choose an image",
    images_filter_label: "Images",
    save_scan_dialog_title: "Save sample scan",

    no_printer_connected: "No printer connected",
    find_printer: "Find printer",
    find_printers: "Find printers",
    printer_label: "Printer",
    ink_levels: "Ink levels",
    connect_to_see_ink: "Connect to see ink levels",
    check_printer_tanks: "Check the tanks on your printer",
    quick_actions: "Quick actions",
    qa_print_test_page: "Print test page",
    qa_quick_scan: "Quick scan",
    qa_nozzle_check: "Nozzle check",
    qa_head_cleaning: "Head cleaning",
    qa_wifi_direct: "Wi-Fi Direct",

    image_fallback: "Image",
    test_page: "Test page",
    choose_image_btn: "Choose image…",
    use_test_page: "Use test page",
    copies: "Copies",
    fewer_copies: "Fewer copies",
    more_copies: "More copies",
    paper_size: "Paper size",
    paper_type: "Paper type",
    quality: "Quality",
    grayscale: "Grayscale",
    borderless: "Borderless",
    print_test_page: "Print test page",
    print_image: "Print image",
    high_speed: "High speed",
    quiet_mode: "Quiet mode",
    mirror_image: "Mirror image",
    thick_paper: "Thick paper or envelopes",
    skip_blank_pages: "Skip blank pages",
    brightness: "Brightness",
    contrast: "Contrast",
    saturation: "Saturation",
    reset_adjustments: "Reset adjustments",

    sample_scan: "Sample scan",
    scan_preview: "Scan preview",
    preview_sample: "Preview sample",
    remove_dust: "Remove dust",
    reduce_moire: "Reduce moiré",
    scan_area: "Scan area",
    color: "Color",
    resolution: "Resolution",
    file_type: "File type",
    save_sample_btn: "Save sample…",
    sample_only_note: "Only sample pages are available. Scanning from the glass isn’t supported yet.",

    wifi_direct: "Wi-Fi Direct",
    wifi_direct_note: "Devices can join this network to print without a router.",
    network_name: "Network name",
    printer_network_placeholder: "Printer network",
    password: "Password",
    password_length_placeholder: "8 to 63 characters",
    enable_wifi_direct: "Enable Wi-Fi Direct",
    join_a_network: "Join a network",
    join_network_note: "Choose a saved 2.4 GHz network for your printer.",
    enter_wifi_password_placeholder: "Enter Wi-Fi password",
    connect_uses_saved_password: "Connect uses the password saved on this computer.",
    security: "Security",
    automatic_ip: "Automatic IP address",
    enter_password_manually: "Enter password manually",
    ip_address: "IP address",
    connect: "Connect",
    wifi_network_title: "Wi-Fi network",
    wifi_network_detail: "Connect through your home or office router.",
    set_up_network: "Set up network",
    wifi_direct_alt_detail: "Connect devices straight to the printer without a router.",
    edit_details: "Edit details",
    usb_only_title: "USB only",
    usb_only_detail: "Turn off Wi-Fi and Wi-Fi Direct. You’ll need a USB cable to print.",
    turn_off_wifi: "Turn off Wi-Fi",
    connected_group: "Connected",
    saved_networks_group: "Saved networks",
    wifi_network_a11y: "Wi-Fi network",
    no_saved_networks_found: "No saved networks found",
    choose_a_network: "Choose a network",
    network_label: "Network",
    join_network_then_refresh: "Join a network on this computer, then refresh the list.",

    print_quality_section: "Print quality",
    nozzle_check_title: "Nozzle check",
    nozzle_check_detail: "Print a pattern to check for gaps or faded colors.",
    print_pattern_btn: "Print pattern",
    head_cleaning_title: "Head cleaning",
    head_cleaning_detail: "Clear blocked nozzles if the pattern has missing lines.",
    clean_print_head_btn: "Clean print head",
    alignment_title: "Print head alignment",
    alignment_detail: "Correct blurry text or uneven lines.",
    close_alignment_btn: "Close alignment",
    align_print_head_btn: "Align print head",
    alignment_instructions: "Print both sheets, then pick the smoothest patch in each row.",
    print_vertical_sheet_btn: "Print vertical sheet",
    print_horizontal_sheet_btn: "Print horizontal sheet",
    save_alignment_btn: "Save alignment",
    deep_cleaning_section: "Deep cleaning",
    power_cleaning_title: "Power cleaning",
    power_cleaning_detail: "Uses a lot of ink. Try regular head cleaning first.",
    cancel_btn: "Cancel",
    review_steps_btn: "Review steps",
    start_power_cleaning_btn: "Start power cleaning",
    power_flush_check_tanks: "I checked all four tanks. Each is at least one-third full.",
    power_flush_check_cooldown: "It’s been at least 12 hours since the last power cleaning.",

    general_section: "General",
    dark_mode: "Dark mode",
    language_label: "Language",
    power_saving_section: "Power saving",
    sleep_after: "Sleep after",
    turn_off_after_inactivity: "Turn off after inactivity",
    turn_off_when_disconnected: "Turn off when disconnected",
    save_power_settings_btn: "Save power settings",
};

static ES: Strings = Strings {
    more_options: "Más opciones",
    dismiss: "Cerrar",
    refresh: "Actualizar",

    choose_image_dialog_title: "Elegir una imagen",
    images_filter_label: "Imágenes",
    save_scan_dialog_title: "Guardar escaneo de muestra",

    no_printer_connected: "No hay impresora conectada",
    find_printer: "Buscar impresora",
    find_printers: "Buscar impresoras",
    printer_label: "Impresora",
    ink_levels: "Niveles de tinta",
    connect_to_see_ink: "Conecta la impresora para ver los niveles",
    check_printer_tanks: "Revisa los tanques en tu impresora",
    quick_actions: "Acciones rápidas",
    qa_print_test_page: "Página de prueba",
    qa_quick_scan: "Escaneo rápido",
    qa_nozzle_check: "Prueba de inyectores",
    qa_head_cleaning: "Limpiar cabezal",
    qa_wifi_direct: "Wi-Fi Direct",

    image_fallback: "Imagen",
    test_page: "Página de prueba",
    choose_image_btn: "Elegir imagen…",
    use_test_page: "Usar página de prueba",
    copies: "Copias",
    fewer_copies: "Menos copias",
    more_copies: "Más copias",
    paper_size: "Tamaño de papel",
    paper_type: "Tipo de papel",
    quality: "Calidad",
    grayscale: "Escala de grises",
    borderless: "Sin bordes",
    print_test_page: "Imprimir página de prueba",
    print_image: "Imprimir imagen",
    high_speed: "Alta velocidad",
    quiet_mode: "Modo silencioso",
    mirror_image: "Imagen en espejo",
    thick_paper: "Papel grueso o sobres",
    skip_blank_pages: "Omitir páginas en blanco",
    brightness: "Brillo",
    contrast: "Contraste",
    saturation: "Saturación",
    reset_adjustments: "Restablecer ajustes",

    sample_scan: "Escaneo de muestra",
    scan_preview: "Vista previa",
    preview_sample: "Previsualizar muestra",
    remove_dust: "Eliminar polvo",
    reduce_moire: "Reducir efecto muaré",
    scan_area: "Área de escaneo",
    color: "Color",
    resolution: "Resolución",
    file_type: "Tipo de archivo",
    save_sample_btn: "Guardar muestra…",
    sample_only_note: "Solo hay páginas de muestra disponibles. El escaneo desde el cristal aún no es compatible.",

    wifi_direct: "Wi-Fi Direct",
    wifi_direct_note: "Los dispositivos pueden unirse a esta red para imprimir sin router.",
    network_name: "Nombre de la red",
    printer_network_placeholder: "Red de la impresora",
    password: "Contraseña",
    password_length_placeholder: "De 8 a 63 caracteres",
    enable_wifi_direct: "Activar Wi-Fi Direct",
    join_a_network: "Unirse a una red",
    join_network_note: "Elige una red guardada de 2.4 GHz para tu impresora.",
    enter_wifi_password_placeholder: "Introduce la contraseña del Wi-Fi",
    connect_uses_saved_password: "Se usará la contraseña guardada en este equipo.",
    security: "Seguridad",
    automatic_ip: "Dirección IP automática",
    enter_password_manually: "Introducir contraseña manualmente",
    ip_address: "Dirección IP",
    connect: "Conectar",
    wifi_network_title: "Red Wi-Fi",
    wifi_network_detail: "Conéctate a través del router de tu casa u oficina.",
    set_up_network: "Configurar red",
    wifi_direct_alt_detail: "Conecta dispositivos directamente a la impresora sin router.",
    edit_details: "Editar detalles",
    usb_only_title: "Solo USB",
    usb_only_detail: "Desactiva Wi-Fi y Wi-Fi Direct. Necesitarás un cable USB para imprimir.",
    turn_off_wifi: "Desactivar Wi-Fi",
    connected_group: "Conectada",
    saved_networks_group: "Redes guardadas",
    wifi_network_a11y: "Red Wi-Fi",
    no_saved_networks_found: "No se encontraron redes guardadas",
    choose_a_network: "Elige una red",
    network_label: "Red",
    join_network_then_refresh: "Conéctate a una red en este equipo y luego actualiza la lista.",

    print_quality_section: "Calidad de impresión",
    nozzle_check_title: "Prueba de inyectores",
    nozzle_check_detail: "Imprime un patrón para detectar huecos o colores tenues.",
    print_pattern_btn: "Imprimir patrón",
    head_cleaning_title: "Limpieza de cabezales",
    head_cleaning_detail: "Desobstruye los inyectores si faltan líneas en el patrón.",
    clean_print_head_btn: "Limpiar cabezal",
    alignment_title: "Alineación de cabezales",
    alignment_detail: "Corrige texto borroso o líneas desalineadas.",
    close_alignment_btn: "Cerrar alineación",
    align_print_head_btn: "Alinear cabezal",
    alignment_instructions: "Imprime ambas hojas y elige el recuadro más uniforme en cada fila.",
    print_vertical_sheet_btn: "Imprimir hoja vertical",
    print_horizontal_sheet_btn: "Imprimir hoja horizontal",
    save_alignment_btn: "Guardar alineación",
    deep_cleaning_section: "Limpieza profunda",
    power_cleaning_title: "Limpieza a fondo",
    power_cleaning_detail: "Consume mucha tinta. Prueba primero la limpieza normal.",
    cancel_btn: "Cancelar",
    review_steps_btn: "Ver requisitos",
    start_power_cleaning_btn: "Iniciar limpieza a fondo",
    power_flush_check_tanks: "Revisé los cuatro tanques y todos tienen al menos un tercio de tinta.",
    power_flush_check_cooldown: "Han pasado al menos 12 horas desde la última limpieza a fondo.",

    general_section: "General",
    dark_mode: "Modo oscuro",
    language_label: "Idioma",
    power_saving_section: "Ahorro de energía",
    sleep_after: "Reposo tras",
    turn_off_after_inactivity: "Apagar tras inactividad",
    turn_off_when_disconnected: "Apagar al desconectarse",
    save_power_settings_btn: "Guardar ajustes de energía",
};

impl Language {
    pub fn strings(self) -> &'static Strings {
        match self {
            Self::En => &EN,
            Self::Es => &ES,
        }
    }

    pub fn tab_title(self, tab: NavTab) -> &'static str {
        match (tab, self) {
            (NavTab::Dashboard, Self::En) => "Overview",
            (NavTab::Dashboard, Self::Es) => "Resumen",
            (NavTab::Print, Self::En) => "Print",
            (NavTab::Print, Self::Es) => "Imprimir",
            (NavTab::Scan, Self::En) => "Scan",
            (NavTab::Scan, Self::Es) => "Escanear",
            (NavTab::Wifi, _) => "Wi-Fi",
            (NavTab::Maintenance, Self::En) => "Maintenance",
            (NavTab::Maintenance, Self::Es) => "Mantenimiento",
            (NavTab::Settings, Self::En) => "Settings",
            (NavTab::Settings, Self::Es) => "Ajustes",
        }
    }

    pub fn ink_color(self, color: InkColor) -> &'static str {
        match (color, self) {
            (InkColor::Black, Self::En) => "Black",
            (InkColor::Black, Self::Es) => "Negro",
            (InkColor::Cyan, Self::En) => "Cyan",
            (InkColor::Cyan, Self::Es) => "Cian",
            (InkColor::Magenta, _) => "Magenta",
            (InkColor::Yellow, Self::En) => "Yellow",
            (InkColor::Yellow, Self::Es) => "Amarillo",
        }
    }

    pub fn printer_state(self, state: PrinterState) -> &'static str {
        match (state, self) {
            (PrinterState::Idle, Self::En) => "Ready",
            (PrinterState::Idle, Self::Es) => "Lista",
            (PrinterState::Printing, Self::En) => "Printing",
            (PrinterState::Printing, Self::Es) => "Imprimiendo",
            (PrinterState::Busy, Self::En) => "Busy",
            (PrinterState::Busy, Self::Es) => "Ocupada",
            (PrinterState::Cleaning, Self::En) => "Head cleaning in progress",
            (PrinterState::Cleaning, Self::Es) => "Limpiando cabezal",
            (PrinterState::Initializing, Self::En) => "Initializing",
            (PrinterState::Initializing, Self::Es) => "Iniciando",
            (PrinterState::Error, Self::En) => "Attention required",
            (PrinterState::Error, Self::Es) => "Requiere atención",
            (PrinterState::SelfTest, Self::En) => "Self-test / Nozzle check",
            (PrinterState::SelfTest, Self::Es) => "Prueba de inyectores",
            (PrinterState::FactoryReset, Self::En) => "Resetting",
            (PrinterState::FactoryReset, Self::Es) => "Restableciendo",
            (PrinterState::DeepSleep, Self::En) => "Sleep mode",
            (PrinterState::DeepSleep, Self::Es) => "En reposo",
            (PrinterState::Offline, Self::En) => "Offline",
            (PrinterState::Offline, Self::Es) => "Sin conexión",
            (PrinterState::Unknown(_), Self::En) => "Unknown state",
            (PrinterState::Unknown(_), Self::Es) => "Estado desconocido",
        }
    }

    pub fn printer_error_remediation(self, code: u8) -> &'static str {
        match (code, self) {
            (0x00, Self::En) => {
                "Turn the printer off, check for jammed paper or obstructions, and turn it back on."
            }
            (0x00, Self::Es) => {
                "Apaga la impresora, revisa si hay papel atascado u obstrucciones y vuelve a encenderla."
            }
            (0x01, Self::En) => {
                "The printer is currently receiving data from another USB or Wi-Fi client."
            }
            (0x01, Self::Es) => {
                "La impresora está recibiendo datos desde otro dispositivo por USB o Wi-Fi."
            }
            (0x04, Self::En) => {
                "Open the rear paper feed and scanner unit, gently remove jammed paper, and press Resume."
            }
            (0x04, Self::Es) => {
                "Abre la bandeja trasera y la unidad del escáner, retira con cuidado el papel atascado y pulsa Reanudar."
            }
            (0x05, Self::En) => {
                "Inspect the EcoTank windows and refill with Epson 003 / 103 / 522 / 544 bottles."
            }
            (0x05, Self::Es) => {
                "Revisa las ventanas de los tanques EcoTank y rellénalos con botellas Epson 003 / 103 / 522 / 544."
            }
            (0x06, Self::En) => "Load paper into the rear tray, align the edge guides, and retry.",
            (0x06, Self::Es) => {
                "Carga papel en la bandeja trasera, ajusta las guías laterales e inténtalo de nuevo."
            }
            (0x10, Self::En) => {
                "The waste ink absorber pad counter has reached its limit and requires servicing."
            }
            (0x10, Self::Es) => {
                "La almohadilla de tinta residual alcanzó el final de su vida útil y requiere servicio técnico."
            }
            (0x1A, Self::En) => "Reload a smaller stack of flat paper into the rear tray.",
            (0x1A, Self::Es) => {
                "Vuelve a cargar una pila más pequeña de papel plano en la bandeja trasera."
            }
            (0x2A, Self::En) => "Close the scanner unit completely until it clicks into place.",
            (0x2A, Self::Es) => {
                "Cierra por completo la unidad del escáner hasta que encaje en su lugar."
            }
            (0x2C, Self::En) => {
                "The waste ink pad is nearly full; printing can continue temporarily."
            }
            (0x2C, Self::Es) => {
                "La almohadilla de tinta residual está casi llena; puedes seguir imprimiendo temporalmente."
            }
            (_, Self::En) => "Check the printer panel LEDs and verify paper/ink status.",
            (_, Self::Es) => {
                "Revisa las luces del panel de la impresora y comprueba el estado del papel y la tinta."
            }
        }
    }

    pub fn paper_size(self, size: PaperSize) -> &'static str {
        match (size, self) {
            (PaperSize::A4, _) => "A4 (210 × 297 mm)",
            (PaperSize::Letter, Self::En) => "US Letter (8.5 × 11 in)",
            (PaperSize::Letter, Self::Es) => "Carta (8.5 × 11 pulg.)",
            (PaperSize::Legal, Self::En) => "US Legal (8.5 × 14 in)",
            (PaperSize::Legal, Self::Es) => "Legal (8.5 × 14 pulg.)",
            (PaperSize::A5, _) => "A5 (148 × 210 mm)",
            (PaperSize::A6, _) => "A6 (105 × 148 mm)",
            (PaperSize::B5, _) => "JIS B5 (182 × 257 mm)",
            (PaperSize::Photo4x6, Self::En) => "4 × 6 in (10 × 15 cm)",
            (PaperSize::Photo4x6, Self::Es) => "10 × 15 cm (4 × 6 pulg.)",
            (PaperSize::Photo5x7, Self::En) => "5 × 7 in (13 × 18 cm)",
            (PaperSize::Photo5x7, Self::Es) => "13 × 18 cm (5 × 7 pulg.)",
            (PaperSize::Photo8x10, Self::En) => "8 × 10 in (20 × 25 cm)",
            (PaperSize::Photo8x10, Self::Es) => "20 × 25 cm (8 × 10 pulg.)",
            (PaperSize::Envelope10, Self::En) => "Envelope #10",
            (PaperSize::Envelope10, Self::Es) => "Sobre #10",
            (PaperSize::EnvelopeDL, Self::En) => "Envelope DL",
            (PaperSize::EnvelopeDL, Self::Es) => "Sobre DL",
        }
    }

    pub fn media_type(self, media: MediaType) -> &'static str {
        match (media, self) {
            (MediaType::PlainPaper, Self::En) => "Plain Paper / Bright White",
            (MediaType::PlainPaper, Self::Es) => "Papel normal / Blanco brillante",
            (MediaType::EpsonUltraGlossy, _) => "Epson Ultra Glossy",
            (MediaType::EpsonPremiumGlossy, _) => "Epson Premium Glossy",
            (MediaType::EpsonPremiumSemigloss, _) => "Epson Premium Semigloss",
            (MediaType::PhotoPaperGlossy, Self::En) => "Photo Paper Glossy",
            (MediaType::PhotoPaperGlossy, Self::Es) => "Papel fotográfico brillante",
            (MediaType::EpsonMatte, _) => "Epson Matte",
            (MediaType::Envelope, Self::En) => "Envelope",
            (MediaType::Envelope, Self::Es) => "Sobre",
        }
    }

    pub fn print_quality(self, quality: PrintQuality) -> &'static str {
        match (quality, self) {
            (PrintQuality::Draft, Self::En) => "Draft",
            (PrintQuality::Draft, Self::Es) => "Borrador",
            (PrintQuality::Standard, Self::En) => "Standard",
            (PrintQuality::Standard, Self::Es) => "Estándar",
            (PrintQuality::High, Self::En) => "High",
            (PrintQuality::High, Self::Es) => "Alta",
            (PrintQuality::BestPhoto, Self::En) => "Best photo",
            (PrintQuality::BestPhoto, Self::Es) => "Óptima para foto",
        }
    }

    pub fn scan_area(self, area: ScanAreaPreset) -> &'static str {
        match (area, self) {
            (ScanAreaPreset::FullFlatbed, Self::En) => "Full glass",
            (ScanAreaPreset::FullFlatbed, Self::Es) => "Cristal completo",
            (ScanAreaPreset::A4, _) => "A4",
            (ScanAreaPreset::Letter, Self::En) => "US Letter",
            (ScanAreaPreset::Letter, Self::Es) => "Carta",
            (ScanAreaPreset::Photo4x6, Self::En) => "Photo (4 × 6 in)",
            (ScanAreaPreset::Photo4x6, Self::Es) => "Foto (10 × 15 cm)",
            (ScanAreaPreset::IdCard, Self::En) => "ID or business card",
            (ScanAreaPreset::IdCard, Self::Es) => "Documento o tarjeta",
        }
    }

    pub fn scan_color(self, color: ScanColorMode) -> &'static str {
        match (color, self) {
            (ScanColorMode::Color24Bit, _) => "Color",
            (ScanColorMode::Grayscale8Bit, Self::En) => "Grayscale",
            (ScanColorMode::Grayscale8Bit, Self::Es) => "Escala de grises",
            (ScanColorMode::Monochrome1Bit, Self::En) => "Black and white",
            (ScanColorMode::Monochrome1Bit, Self::Es) => "Blanco y negro",
        }
    }

    pub fn scan_dpi_options(self) -> [&'static str; 7] {
        match self {
            Self::En => [
                "75 dpi", "150 dpi", "300 dpi", "600 dpi", "1200 dpi", "2400 dpi", "4800 dpi",
            ],
            Self::Es => [
                "75 ppp", "150 ppp", "300 ppp", "600 ppp", "1200 ppp", "2400 ppp", "4800 ppp",
            ],
        }
    }

    pub fn scan_format(self, format: ScanOutputFormat) -> &'static str {
        match format {
            ScanOutputFormat::Png => "PNG",
            ScanOutputFormat::Jpeg => "JPEG",
            ScanOutputFormat::Bmp => "BMP",
        }
    }

    pub fn wifi_security(self, security: WifiSecurity) -> &'static str {
        match (security, self) {
            (WifiSecurity::Wpa2Aes, _) => "WPA2",
            (WifiSecurity::WpaTkipAes, _) => "WPA / WPA2",
            (WifiSecurity::Open, Self::En) => "Open",
            (WifiSecurity::Open, Self::Es) => "Abierta",
        }
    }

    pub fn auto_power_off(self, timer: AutoPowerOffTimer) -> &'static str {
        match (timer, self) {
            (AutoPowerOffTimer::Off, Self::En) => "Never",
            (AutoPowerOffTimer::Off, Self::Es) => "Nunca",
            (AutoPowerOffTimer::Minutes30, Self::En) => "30 minutes",
            (AutoPowerOffTimer::Minutes30, Self::Es) => "30 minutos",
            (AutoPowerOffTimer::Hours1, Self::En) => "1 hour",
            (AutoPowerOffTimer::Hours1, Self::Es) => "1 hora",
            (AutoPowerOffTimer::Hours2, Self::En) => "2 hours",
            (AutoPowerOffTimer::Hours2, Self::Es) => "2 horas",
            (AutoPowerOffTimer::Hours4, Self::En) => "4 hours",
            (AutoPowerOffTimer::Hours4, Self::Es) => "4 horas",
            (AutoPowerOffTimer::Hours8, Self::En) => "8 hours",
            (AutoPowerOffTimer::Hours8, Self::Es) => "8 horas",
            (AutoPowerOffTimer::Hours12, Self::En) => "12 hours",
            (AutoPowerOffTimer::Hours12, Self::Es) => "12 horas",
        }
    }

    pub fn language_preference(self, pref: LanguagePreference, system: Language) -> &'static str {
        match (pref, self, system) {
            (LanguagePreference::System, Self::En, Self::En) => "System default (English)",
            (LanguagePreference::System, Self::En, Self::Es) => "System default (Spanish)",
            (LanguagePreference::System, Self::Es, Self::Es) => "Idioma del sistema (español)",
            (LanguagePreference::System, Self::Es, Self::En) => "Idioma del sistema (inglés)",
            (LanguagePreference::English, _, _) => "English",
            (LanguagePreference::Spanish, _, _) => "Español",
        }
    }

    pub fn wifi_plaintext_warning(self, ip: &str) -> String {
        match self {
            Self::En => format!(
                "Connect sends the password to {ip} without encryption. Only continue on a trusted network."
            ),
            Self::Es => format!(
                "Al conectar, se enviará la contraseña a {ip} sin cifrado. Continúa solo en una red de confianza."
            ),
        }
    }

    pub fn alignment_row(self, row: usize) -> String {
        match self {
            Self::En => format!("Row {row}"),
            Self::Es => format!("Fila {row}"),
        }
    }

    pub fn alignment_patch_a11y(self, row: usize, patch: u8) -> String {
        match self {
            Self::En => format!("Row {row}, patch {patch}"),
            Self::Es => format!("Fila {row}, recuadro {patch}"),
        }
    }

    pub fn minutes_full(self, minutes: u16) -> String {
        match self {
            Self::En => {
                if minutes == 1 {
                    "1 minute".into()
                } else {
                    format!("{minutes} minutes")
                }
            }
            Self::Es => {
                if minutes == 1 {
                    "1 minuto".into()
                } else {
                    format!("{minutes} minutos")
                }
            }
        }
    }

    pub fn minutes_short(self, minutes: u16) -> String {
        format!("{minutes} min")
    }

    pub fn default_scan_filename(self, ext: &str) -> String {
        match self {
            Self::En => format!("Scan.{ext}"),
            Self::Es => format!("Escaneo.{ext}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_spanish_regional_variants_and_rejects_unrelated_prefixes() {
        for tag in [
            "es",
            "ES",
            "es-ES",
            "es_ES",
            "es-MX",
            "es_MX.UTF-8",
            "es-419",
            "es_AR@euro",
            "es-Latn-US",
            "es_CO.ISO-8859-1",
        ] {
            assert_eq!(parse_language_tag(tag), Some(Language::Es), "tag={tag}");
        }
        for tag in ["en", "en-US", "en_GB.UTF-8", "en-AU"] {
            assert_eq!(parse_language_tag(tag), Some(Language::En), "tag={tag}");
        }
        for tag in [
            "", "   ", "fr-FR", "de_DE", "ja-JP", "est", "eo", "C", "POSIX",
        ] {
            assert_eq!(parse_language_tag(tag), None, "tag={tag}");
        }
    }

    #[test]
    fn resolves_ordered_preferred_languages_with_english_fallback() {
        assert_eq!(resolve_language_tags(["es-MX", "en-US"]), Language::Es);
        assert_eq!(
            resolve_language_tags(["fr-FR", "es-419", "en-US"]),
            Language::Es
        );
        assert_eq!(resolve_language_tags(["en-GB", "es-ES"]), Language::En);
        assert_eq!(resolve_language_tags(["ja-JP", "de-DE"]), Language::En);
        assert_eq!(resolve_language_tags(std::iter::empty()), Language::En);
    }

    #[test]
    fn resolves_posix_locale_precedence() {
        assert_eq!(
            resolve_posix_locale(None, Some("fr_FR.UTF-8"), None, Some("es_GT.UTF-8")),
            Language::En
        );
        assert_eq!(
            resolve_posix_locale(None, None, None, Some("es_MX.UTF-8")),
            Language::Es
        );
        assert_eq!(
            resolve_posix_locale(None, None, Some("es_ES.UTF-8"), Some("en_US.UTF-8")),
            Language::Es
        );
        assert_eq!(
            resolve_posix_locale(
                None,
                Some("en_US.UTF-8"),
                Some("es_ES.UTF-8"),
                Some("es_MX.UTF-8")
            ),
            Language::En
        );
        assert_eq!(
            resolve_posix_locale(Some("fr:es_419:en"), None, None, Some("en_US.UTF-8")),
            Language::Es
        );
        assert_eq!(
            resolve_posix_locale(Some("es_ES:en"), Some("C"), None, Some("es_MX.UTF-8")),
            Language::En
        );
        assert_eq!(
            resolve_posix_locale(Some("es"), None, None, Some("C.UTF-8")),
            Language::En
        );
        assert_eq!(
            resolve_posix_locale(Some("es_AR"), None, None, None),
            Language::Es
        );
        assert_eq!(
            resolve_posix_locale(None, None, None, Some("fr_FR.UTF-8")),
            Language::En
        );
        assert_eq!(resolve_posix_locale(None, None, None, None), Language::En);
    }

    #[test]
    fn computes_platform_preference_paths() {
        assert_eq!(
            preference_path_with(None, Some(OsStr::new("/Users/ana")), true),
            Some(PathBuf::from(
                "/Users/ana/Library/Application Support/io.github.charlexmachina.epson-l3150/language"
            ))
        );
        assert_eq!(
            preference_path_with(
                Some(OsStr::new("/home/ana/.custom-cfg")),
                Some(OsStr::new("/home/ana")),
                false,
            ),
            Some(PathBuf::from(
                "/home/ana/.custom-cfg/epson-l3150-suite/language"
            ))
        );
        assert_eq!(
            preference_path_with(
                Some(OsStr::new("relative/ignored")),
                Some(OsStr::new("/home/ana")),
                false,
            ),
            Some(PathBuf::from(
                "/home/ana/.config/epson-l3150-suite/language"
            ))
        );
        assert_eq!(
            preference_path_with(None, Some(OsStr::new("/home/ana")), false),
            Some(PathBuf::from(
                "/home/ana/.config/epson-l3150-suite/language"
            ))
        );
    }

    #[test]
    fn persists_and_reloads_only_language_preference() {
        let dir = std::env::temp_dir().join(format!("epson-gui-i18n-test-{}", std::process::id()));
        let path = dir.join("language");
        let _ = fs::remove_dir_all(&dir);

        // Missing file defaults cleanly to System.
        assert_eq!(load_preference_from(&path), LanguagePreference::System);

        for pref in LanguagePreference::ALL {
            save_preference_to(&path, *pref).expect("save preference");
            let raw = fs::read_to_string(&path).expect("read saved preference");
            assert_eq!(raw.trim(), pref.as_storage_str());
            assert_eq!(load_preference_from(&path), *pref);
        }

        // Corrupted content falls back safely to System.
        fs::write(&path, "unexpected-value\n").expect("write invalid");
        assert_eq!(load_preference_from(&path), LanguagePreference::System);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn macos_or_linux_system_detection_succeeds() {
        let lang = detect_system_language();
        assert!(matches!(lang, Language::En | Language::Es));
    }
}
