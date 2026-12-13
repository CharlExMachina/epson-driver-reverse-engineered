//! `@BDC ST2` status packet query & parser for the EPSON L3150 Series.
//!
//! Verified via REA + Kuna from:
//! - `UtilityCore4` (`0x3b5d9`: `@BDC ST2\r\n`)
//! - `commandtoescp` (`@BDC ST2\r\n`, `ReportLevels`, `com.epson.ReportInkRemain`)
//! - `UTL3150 Series_A.bundle/Contents/Resources/{CommonInfo.xml,ErrorInfo.xml}`

use crate::device::InkColor;
use serde::{Deserialize, Serialize};

/// Query payload sent over USB D4 `EPSON-CTRL` or raw bidi channel (`UtilityCore4`).
pub const BDC_ST2_QUERY: &[u8] = b"\x00\x00\x00\x1b\x01@EJL 1284.4\n@EJL     \n@BDC ST2\r\n";

/// Simplified status query used when already in BDC/D4 control channel.
pub const BDC_ST2_SHORT_QUERY: &[u8] = b"@BDC ST2\r\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrinterState {
    Idle,
    Printing,
    Busy,
    Cleaning,
    Initializing,
    Error,
    SelfTest,
    FactoryReset,
    DeepSleep,
    Offline,
    Unknown(u8),
}

impl PrinterState {
    pub fn from_st_byte(code: u8) -> Self {
        match code {
            0x00 => Self::Error,
            0x01 => Self::SelfTest,
            0x02 => Self::Busy,
            0x03 => Self::Printing,
            0x04 => Self::Idle,
            0x07 => Self::Cleaning,
            0x08 => Self::FactoryReset,
            0x0A => Self::DeepSleep,
            0x0B => Self::Initializing,
            other => Self::Unknown(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Ready (Idle)",
            Self::Printing => "Printing",
            Self::Busy => "Busy",
            Self::Cleaning => "Head Cleaning in Progress",
            Self::Initializing => "Initializing",
            Self::Error => "Attention Required",
            Self::SelfTest => "Self-Test / Nozzle Check",
            Self::FactoryReset => "Resetting",
            Self::DeepSleep => "Sleep Mode",
            Self::Offline => "Offline",
            Self::Unknown(_) => "Unknown State",
        }
    }

    pub fn is_ok(self) -> bool {
        matches!(self, Self::Idle | Self::Printing | Self::DeepSleep | Self::SelfTest)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InkLevel {
    pub color: InkColor,
    /// Remaining percentage (0..=100). On EcoTank L3150 CISS models this is estimated
    /// from drop-counter telemetry (or reported visually when full).
    pub percent: u8,
    /// False when this tank has no device reading, including offline and preview data.
    #[serde(default)]
    pub reported: bool,
    pub low_warning: bool,
    pub empty: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterError {
    pub code: u8,
    pub title: String,
    pub remediation: String,
    pub fatal: bool,
}

/// Complete decoded `@BDC ST2` status snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterStatus {
    pub state: PrinterState,
    pub error: Option<PrinterError>,
    pub inks: [InkLevel; 4],
    pub waste_ink_pad_warning: bool,
    pub paper_out: bool,
    pub paper_jam: bool,
    pub cover_open: bool,
    pub wifi_signal_dbm: Option<i8>,
    pub raw_summary: String,
}

impl Default for PrinterStatus {
    fn default() -> Self {
        Self::simulated_ready()
    }
}

impl PrinterStatus {
    pub fn simulated_ready() -> Self {
        Self {
            state: PrinterState::Idle,
            error: None,
            inks: [
                InkLevel { color: InkColor::Black, percent: 86, reported: false, low_warning: false, empty: false },
                InkLevel { color: InkColor::Cyan, percent: 72, reported: false, low_warning: false, empty: false },
                InkLevel { color: InkColor::Magenta, percent: 64, reported: false, low_warning: false, empty: false },
                InkLevel { color: InkColor::Yellow, percent: 79, reported: false, low_warning: false, empty: false },
            ],
            waste_ink_pad_warning: false,
            paper_out: false,
            paper_jam: false,
            cover_open: false,
            wifi_signal_dbm: Some(-52),
            raw_summary: "ST:04;IQ:5648404F;AI:00;".into(),
        }
    }

    pub fn offline(reason: impl Into<String>) -> Self {
        let mut s = Self::simulated_ready();
        s.state = PrinterState::Offline;
        s.wifi_signal_dbm = None;
        s.raw_summary = reason.into();
        s
    }
}

/// Decode Epson L3150 error codes mapped in `UTL3150 Series_A.bundle/Contents/Resources/ErrorInfo.xml`.
pub fn decode_error_code(code: u8) -> Option<PrinterError> {
    if code == 0xFF {
        return None;
    }
    let (title, remediation, fatal) = match code {
        0x00 => (
            "General Printer Error",
            "Turn the printer off, check for jammed paper or obstructions, and turn it back on.",
            true,
        ),
        0x01 => (
            "Busy on Another Interface",
            "The printer is currently receiving data from another USB or Wi-Fi client.",
            false,
        ),
        0x04 => (
            "Paper Jam",
            "Open the rear paper feed and scanner unit, gently remove jammed paper, and press Resume.",
            false,
        ),
        0x05 => (
            "Ink Out / Tank Critically Low",
            "Inspect the EcoTank windows and refill with Epson 003 / 103 / 522 / 544 bottles.",
            false,
        ),
        0x06 => (
            "Paper Out or Incorrectly Loaded",
            "Load paper into the rear tray, align the edge guides, and retry.",
            false,
        ),
        0x10 => (
            "Ink Pad at End of Service Life",
            "The waste ink absorber pad counter has reached its limit and requires servicing.",
            true,
        ),
        0x1A => (
            "Multi-Feed / Paper Feed Error",
            "Reload a smaller stack of flat paper into the rear tray.",
            false,
        ),
        0x2A => (
            "Scanner Unit / Cover Open",
            "Close the scanner unit completely until it clicks into place.",
            false,
        ),
        0x2C => (
            "Ink Pad Near End of Life",
            "The waste ink pad is nearly full; printing can continue temporarily.",
            false,
        ),
        other => {
            return Some(PrinterError {
                code: other,
                title: format!("Printer Error 0x{other:02X}"),
                remediation: "Check the printer panel LEDs and verify paper/ink status.".into(),
                fatal: false,
            });
        }
    };
    Some(PrinterError {
        code,
        title: title.into(),
        remediation: remediation.into(),
        fatal,
    })
}

/// Parse an ASCII/semicolon or binary `@BDC ST2` response packet from the L3150.
///
/// Epson printers respond to `@BDC ST2\r\n` in one of two framing forms:
/// 1. **Binary ST2** (`@BDC ST2\r\n<len_le16><tag:1><field_len:1><bytes>...`)
/// 2. **Text ST** (`@BDC ST\r\nST:04;ER:06;IQ:50403060;`)
pub fn parse_bdc_status(data: &[u8]) -> PrinterStatus {
    // Strip optional @BDC ST2\r\n or @BDC ST\r\n prefix.
    let body = if let Some(idx) = find_subslice(data, b"@BDC ST2\r\n") {
        &data[idx + 10..]
    } else if let Some(idx) = find_subslice(data, b"@BDC ST\r\n") {
        &data[idx + 9..]
    } else {
        data
    };

    // Detect ASCII text status (`ST:...;`) vs binary ST2 TLV records.
    if body.windows(3).any(|w| w == b"ST:") {
        return parse_text_st(body);
    }

    parse_binary_st2(body)
}

fn parse_text_st(body: &[u8]) -> PrinterStatus {
    let text = String::from_utf8_lossy(body);
    let mut status = PrinterStatus {
        state: PrinterState::Idle,
        error: None,
        inks: [
            InkLevel { color: InkColor::Black, percent: 100, reported: false, low_warning: false, empty: false },
            InkLevel { color: InkColor::Cyan, percent: 100, reported: false, low_warning: false, empty: false },
            InkLevel { color: InkColor::Magenta, percent: 100, reported: false, low_warning: false, empty: false },
            InkLevel { color: InkColor::Yellow, percent: 100, reported: false, low_warning: false, empty: false },
        ],
        waste_ink_pad_warning: false,
        paper_out: false,
        paper_jam: false,
        cover_open: false,
        wifi_signal_dbm: None,
        raw_summary: text.trim().to_string(),
    };

    for field in text.split(';') {
        let Some((key, val)) = field.trim().split_once(':') else {
            continue;
        };
        match key {
            "ST" => {
                if let Ok(code) = u8::from_str_radix(val.trim(), 16) {
                    status.state = PrinterState::from_st_byte(code);
                }
            }
            "ER" => {
                if let Ok(code) = u8::from_str_radix(val.trim(), 16) {
                    status.error = decode_error_code(code);
                    status.paper_jam = code == 0x04;
                    status.paper_out = code == 0x06;
                    status.cover_open = code == 0x2A;
                    status.waste_ink_pad_warning = code == 0x10 || code == 0x2C;
                }
            }
            "IQ" => {
                // Pairs of hex digits representing ink remaining % in order: BK, C, M, Y
                let hex = val.trim().as_bytes();
                for (i, chunk) in hex.chunks_exact(2).take(4).enumerate() {
                    if let Ok(s) = std::str::from_utf8(chunk)
                        && let Ok(pct) = u8::from_str_radix(s, 16)
                    {
                        let pct = pct.min(100);
                        status.inks[i].reported = true;
                        status.inks[i].percent = pct;
                        status.inks[i].low_warning = pct <= 15;
                        status.inks[i].empty = pct == 0;
                    }
                }
            }
            "AI" => {
                if let Ok(code) = u8::from_str_radix(val.trim(), 16)
                    && (code & 0x10 != 0 || code == 0x2C)
                {
                    status.waste_ink_pad_warning = true;
                }
            }
            _ => {}
        }
    }

    status
}

fn parse_binary_st2(body: &[u8]) -> PrinterStatus {
    let mut status = PrinterStatus {
        state: PrinterState::Idle,
        error: None,
        inks: [
            InkLevel { color: InkColor::Black, percent: 100, reported: false, low_warning: false, empty: false },
            InkLevel { color: InkColor::Cyan, percent: 100, reported: false, low_warning: false, empty: false },
            InkLevel { color: InkColor::Magenta, percent: 100, reported: false, low_warning: false, empty: false },
            InkLevel { color: InkColor::Yellow, percent: 100, reported: false, low_warning: false, empty: false },
        ],
        waste_ink_pad_warning: false,
        paper_out: false,
        paper_jam: false,
        cover_open: false,
        wifi_signal_dbm: None,
        raw_summary: format!("ST2 binary ({} bytes)", body.len()),
    };

    if body.len() < 4 {
        return status;
    }

    // Binary ST2 starts with 2-byte LE total length of following TLV records.
    let total_len = u16::from_le_bytes([body[0], body[1]]) as usize;
    let payload = &body[2..body.len().min(2 + total_len)];
    let mut i = 0;

    while i + 2 <= payload.len() {
        let tag = payload[i];
        let len = payload[i + 1] as usize;
        i += 2;
        if i + len > payload.len() {
            break;
        }
        let val = &payload[i..i + len];
        i += len;

        match tag {
            // 0x01: Printer status code
            0x01 if !val.is_empty() => {
                status.state = PrinterState::from_st_byte(val[0]);
            }
            // 0x02: Error code
            0x02 if !val.is_empty() => {
                let code = val[0];
                status.error = decode_error_code(code);
                status.paper_jam = code == 0x04;
                status.paper_out = code == 0x06;
                status.cover_open = code == 0x2A;
                status.waste_ink_pad_warning = code == 0x10 || code == 0x2C;
            }
            // 0x0F: Ink levels — 1-byte item_size (typically 3) followed by [cart_code, color_code, level%]
            0x0F if val.len() >= 4 => {
                let stride = (val[0] as usize).max(3);
                for entry in val[1..].chunks(stride) {
                    if entry.len() < 3 {
                        continue;
                    }
                    let cart_code = entry[0];
                    let pct = entry[2].min(100);
                    let slot = match cart_code {
                        0x01 => Some(0), // Black
                        0x03 => Some(1), // Cyan
                        0x04 => Some(2), // Magenta
                        0x05 => Some(3), // Yellow
                        _ => None,
                    };
                    if let Some(idx) = slot {
                        status.inks[idx].reported = true;
                        status.inks[idx].percent = pct;
                        status.inks[idx].low_warning = pct <= 15;
                        status.inks[idx].empty = pct == 0;
                    }
                }
            }
            // 0x1F: Maintenance / waste ink warning flags
            0x1F if !val.is_empty() => {
                if val.iter().any(|&b| b == 0x10 || b == 0x2C) {
                    status.waste_ink_pad_warning = true;
                }
            }
            _ => {}
        }
    }

    status
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_levels_are_not_live_readings() {
        let status = parse_bdc_status(b"ST:04;IQ:000;");
        assert!(status.inks[0].reported && status.inks[0].empty);
        assert!(!status.inks[1].reported);
        assert!(PrinterStatus::simulated_ready().inks.iter().all(|level| !level.reported));
    }

    #[test]
    fn parses_text_bdc_status() {
        let pkt = b"@BDC ST\r\nST:04;IQ:5A463264;ER:06;\r\n";
        let st = parse_bdc_status(pkt);
        assert_eq!(st.state, PrinterState::Idle);
        assert!(st.paper_out);
        assert_eq!(st.inks[0].percent, 0x5A); // 90%
        assert_eq!(st.inks[1].percent, 0x46); // 70%
        assert_eq!(st.inks[2].percent, 0x32); // 50%
        assert_eq!(st.inks[3].percent, 0x64); // 100%
    }

    #[test]
    fn parses_binary_bdc_st2_status() {
        // TLV records:
        // tag=0x01 len=1 val=0x03 (Printing)
        // tag=0x0F len=13 val=[3,  0x01,0x00,80,  0x03,0x01,60,  0x04,0x02,12,  0x05,0x03,95]
        let mut pkt = b"@BDC ST2\r\n".to_vec();
        let mut body = vec![0x01, 0x01, 0x03];
        body.extend_from_slice(&[
            0x0F, 13, 3, 0x01, 0x00, 80, 0x03, 0x01, 60, 0x04, 0x02, 12, 0x05, 0x03, 95,
        ]);
        pkt.extend_from_slice(&(body.len() as u16).to_le_bytes());
        pkt.extend_from_slice(&body);

        let st = parse_bdc_status(&pkt);
        assert_eq!(st.state, PrinterState::Printing);
        assert_eq!(st.inks[0].percent, 80);
        assert_eq!(st.inks[1].percent, 60);
        assert_eq!(st.inks[2].percent, 12);
        assert!(st.inks[2].low_warning);
        assert_eq!(st.inks[3].percent, 95);
    }
}
