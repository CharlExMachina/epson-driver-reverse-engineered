//! Hardware identity and reverse-engineered specification tables for the EPSON L3150 Series.
//!
//! Values verified via REA + Kuna + Rizin from:
//! - `/etc/cups/ppd/EPSON_L3150_Series.ppd`
//! - `EP18C0405A.data/Contents/Resources/{PrinterInfo,PaperData,ConvertTable,CommandSpec}.xml`
//! - `EP1804AA1.cmd/Contents/Resources/SNVer3.cmd`
//! - `UTL3150 Series_A.bundle/Contents/Resources/{CommonInfo,InkInfo}.xml`
//! - `ES016E.bundle/Contents/Resources/WW/ES016E.plist`

use serde::{Deserialize, Serialize};

/// Seiko Epson Corp. USB Vendor ID.
pub const EPSON_USB_VID: u16 = 0x04B8;
/// EPSON L3150 Series / ET-2710 Series USB Product ID (`DeviceMatchingInfo.plist`).
pub const L3150_USB_PID: u16 = 0x1143;

/// Default network ports observed in `XIOP`, `Scanner.framework`, and `EpsonConnectPrinterSetup`.
pub const RAW_PRINT_PORT: u16 = 9100;
pub const ENPC_UDP_PORT: u16 = 3289;
pub const ESCI2_SCAN_PORT: u16 = 1865;
pub const EWS_HTTP_PORT: u16 = 80;
pub const WIFI_DIRECT_DEFAULT_IP: &str = "192.168.223.1";

/// Base resolution from `PrinterInfo.xml` (`DriverInfo.BaseResolution = 360`).
pub const BASE_RESOLUTION_DPI: u16 = 360;

/// Scanner model ID from `ES016E.plist`.
pub const SCANNER_MODEL_ID: &str = "ES016E";

/// IEEE 1284.4 (D4) logical channel names verified in `XIOP` and `EpsonConnectPrinterSetup`.
pub const D4_CHANNEL_PRINT: &str = "EPSON-DATA";
pub const D4_CHANNEL_CTRL: &str = "EPSON-CTRL";
pub const D4_CHANNEL_XCTRL: &str = "EPSON-XCTRL";

/// Supported paper sizes extracted from `PaperData.xml` (units: 1/360 inch) and `EPSON_L3150_Series.ppd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaperSize {
    A4,
    Letter,
    Legal,
    A5,
    A6,
    B5,
    Photo4x6,
    Photo5x7,
    Photo8x10,
    Envelope10,
    EnvelopeDL,
}

impl PaperSize {
    pub const ALL: &'static [PaperSize] = &[
        PaperSize::A4,
        PaperSize::Letter,
        PaperSize::Legal,
        PaperSize::A5,
        PaperSize::A6,
        PaperSize::B5,
        PaperSize::Photo4x6,
        PaperSize::Photo5x7,
        PaperSize::Photo8x10,
        PaperSize::Envelope10,
        PaperSize::EnvelopeDL,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4 (210 × 297 mm)",
            Self::Letter => "US Letter (8.5 × 11 in)",
            Self::Legal => "US Legal (8.5 × 14 in)",
            Self::A5 => "A5 (148 × 210 mm)",
            Self::A6 => "A6 (105 × 148 mm)",
            Self::B5 => "JIS B5 (182 × 257 mm)",
            Self::Photo4x6 => "4 × 6 in (10 × 15 cm)",
            Self::Photo5x7 => "5 × 7 in (13 × 18 cm)",
            Self::Photo8x10 => "8 × 10 in (20 × 25 cm)",
            Self::Envelope10 => "Envelope #10",
            Self::EnvelopeDL => "Envelope DL",
        }
    }

    pub fn ppd_code(self) -> u16 {
        match self {
            Self::A4 => 1,
            Self::Letter => 4,
            Self::Legal => 5,
            Self::A5 => 6,
            Self::A6 => 70,
            Self::B5 => 24,
            Self::Photo4x6 => 74,
            Self::Photo5x7 => 43,
            Self::Photo8x10 => 29,
            Self::Envelope10 => 25,
            Self::EnvelopeDL => 26,
        }
    }

    /// Physical dimensions `(width, height)` in 1/360 inch base units (`PaperData.xml`).
    pub fn size_360dpi(self) -> (u32, u32) {
        match self {
            Self::A4 => (2976, 4209),
            Self::Letter => (3060, 3960),
            Self::Legal => (3060, 5040),
            Self::A5 => (2098, 2976),
            Self::A6 => (1488, 2098),
            Self::B5 => (2580, 3643),
            Self::Photo4x6 => (1440, 2160),
            Self::Photo5x7 => (1800, 2520),
            Self::Photo8x10 => (2880, 3600),
            Self::Envelope10 => (1485, 3420),
            Self::EnvelopeDL => (1559, 3118),
        }
    }

    /// Supports borderless expansion (`ConsumerSheetBorderlessPrintingArea` in `PaperData.xml`).
    pub fn supports_borderless(self) -> bool {
        matches!(self, Self::Photo4x6 | Self::A4 | Self::Letter | Self::Photo5x7)
    }
}

/// Media types and exact `SNVer3.cmd` ESC/P2 `SN` wire IDs for the L3150 Series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaType {
    PlainPaper,
    EpsonUltraGlossy,
    EpsonPremiumGlossy,
    EpsonPremiumSemigloss,
    PhotoPaperGlossy,
    EpsonMatte,
    Envelope,
}

impl MediaType {
    pub const ALL: &'static [MediaType] = &[
        MediaType::PlainPaper,
        MediaType::EpsonUltraGlossy,
        MediaType::EpsonPremiumGlossy,
        MediaType::EpsonPremiumSemigloss,
        MediaType::PhotoPaperGlossy,
        MediaType::EpsonMatte,
        MediaType::Envelope,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PlainPaper => "Plain Paper / Bright White",
            Self::EpsonUltraGlossy => "Epson Ultra Glossy",
            Self::EpsonPremiumGlossy => "Epson Premium Glossy",
            Self::EpsonPremiumSemigloss => "Epson Premium Semigloss",
            Self::PhotoPaperGlossy => "Photo Paper Glossy",
            Self::EpsonMatte => "Epson Matte",
            Self::Envelope => "Envelope",
        }
    }

    /// PPD `EPIJ_Medi` ID (`EPSON_L3150_Series.ppd`).
    pub fn ppd_id(self) -> u16 {
        match self {
            Self::PlainPaper => 0,
            Self::EpsonUltraGlossy => 92,
            Self::EpsonPremiumGlossy => 13,
            Self::EpsonPremiumSemigloss => 15,
            Self::PhotoPaperGlossy => 145,
            Self::EpsonMatte => 12,
            Self::Envelope => 2,
        }
    }

    /// Exact `SNVer3.cmd` media byte emitted in Remote1 `SN` command.
    pub fn sn_wire_id(self) -> u8 {
        match self {
            Self::PlainPaper => 0,
            Self::EpsonUltraGlossy => 38,
            Self::EpsonPremiumGlossy => 11,
            Self::EpsonPremiumSemigloss => 12,
            Self::PhotoPaperGlossy => 52,
            Self::EpsonMatte => 5,
            Self::Envelope => 29,
        }
    }
}

/// Print quality presets mapped from `EPSON_L3150_Series.ppd` (`EPIJ_Qual`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PrintQuality {
    Draft,
    Standard,
    High,
    BestPhoto,
}

impl PrintQuality {
    pub const ALL: &'static [PrintQuality] = &[
        PrintQuality::Draft,
        PrintQuality::Standard,
        PrintQuality::High,
        PrintQuality::BestPhoto,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft (360 × 180 DPI)",
            Self::Standard => "Standard (360 × 360 DPI)",
            Self::High => "High (720 × 720 DPI)",
            Self::BestPhoto => "Best Photo (1440 × 720 DPI)",
        }
    }

    /// `(horizontal_dpi, vertical_dpi)`
    pub fn dpi(self) -> (u16, u16) {
        match self {
            Self::Draft => (360, 180),
            Self::Standard => (360, 360),
            Self::High => (720, 720),
            Self::BestPhoto => (1440, 720),
        }
    }

    pub fn ppd_code(self) -> u16 {
        match self {
            Self::Draft => 301,
            Self::Standard => 303,
            Self::High => 304,
            Self::BestPhoto => 307,
        }
    }

    /// Dot size byte for `ESC ( e 02 00 00 <dot>`.
    pub fn dot_size_code(self) -> u8 {
        match self {
            Self::Draft => 0x10,
            Self::Standard => 0x11,
            Self::High => 0x12,
            Self::BestPhoto => 0x13,
        }
    }
}

/// EcoTank ink channels verified in `CommonInfo.xml` (`m_InkCartTable` & `m_tNotifyCd`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InkColor {
    Black,
    Yellow,
    Magenta,
    Cyan,
}

impl InkColor {
    /// Slot order in L3150 CISS (`CommonInfo.xml`: slot 0=BK, 1=YE, 2=MA, 3=CY).
    pub const SLOTS: [InkColor; 4] = [
        InkColor::Black,
        InkColor::Yellow,
        InkColor::Magenta,
        InkColor::Cyan,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Black => "Black (BK)",
            Self::Yellow => "Yellow (Y)",
            Self::Magenta => "Magenta (M)",
            Self::Cyan => "Cyan (C)",
        }
    }

    pub fn short_code(self) -> &'static str {
        match self {
            Self::Black => "BK",
            Self::Yellow => "Y",
            Self::Magenta => "M",
            Self::Cyan => "C",
        }
    }

    /// `wCartCode` from `CommonInfo.xml` (`0x01`=BK, `0x05`=YE, `0x04`=MA, `0x03`=CY).
    pub fn cart_code(self) -> u8 {
        match self {
            Self::Black => 0x01,
            Self::Yellow => 0x05,
            Self::Magenta => 0x04,
            Self::Cyan => 0x03,
        }
    }

    /// ESC/P2 `ESC i` color plane code (`0x00`=Black, `0x01`=Magenta, `0x02`=Cyan, `0x04`=Yellow).
    pub fn escp2_plane_id(self) -> u8 {
        match self {
            Self::Black => 0x00,
            Self::Magenta => 0x01,
            Self::Cyan => 0x02,
            Self::Yellow => 0x04,
        }
    }

    /// Recommended genuine bottle codes from `InkInfo.xml`.
    pub fn bottle_codes() -> &'static str {
        "003 / 103 / 522 / 544"
    }
}

/// Discovered or configured printer endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceTransportKind {
    Network {
        ip: String,
        print_port: u16,
        scan_port: u16,
        enpc_port: u16,
    },
    Usb {
        vid: u16,
        pid: u16,
        serial: String,
    },
    CupsQueue {
        queue_name: String,
    },
    VirtualSimulator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredDevice {
    pub id: String,
    pub model: String,
    pub serial: String,
    pub mac_address: Option<String>,
    pub transport: DeviceTransportKind,
    pub supports_wifi_direct: bool,
    pub supports_scanner: bool,
    pub firmware: String,
}

impl DiscoveredDevice {
    pub fn virtual_l3150() -> Self {
        Self {
            id: "virtual-l3150".into(),
            model: "EPSON L3150 Series (Simulator)".into(),
            serial: "DEMO000001".into(),
            mac_address: Some("02:00:00:00:00:01".into()),
            transport: DeviceTransportKind::VirtualSimulator,
            supports_wifi_direct: true,
            supports_scanner: true,
            firmware: "05.08.XF27K4".into(),
        }
    }

    pub fn connection_summary(&self) -> String {
        match &self.transport {
            DeviceTransportKind::Network { ip, print_port, .. } => {
                format!("Wi-Fi / TCP {ip}:{print_port}")
            }
            DeviceTransportKind::Usb { vid, pid, serial } => {
                format!("USB {vid:04X}:{pid:04X} (S/N {serial})")
            }
            DeviceTransportKind::CupsQueue { queue_name } => {
                format!("CUPS Queue ({queue_name})")
            }
            DeviceTransportKind::VirtualSimulator => "Built-in L3150 Protocol Simulator".into(),
        }
    }
}
