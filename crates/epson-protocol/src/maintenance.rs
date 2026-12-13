//! Exact byte-level maintenance and hardware configuration commands for the EPSON L3150 Series.
//!
//! Every command sequence below was extracted verbatim from:
//! `/Library/Printers/EPSON/InkjetPrinter2/Utility/UT4/Bundles/UT1808Core.bundle/Contents/Resources/`
//! (`Nozzle`, `Cleaning`, `PIFlushing`, `Gap1`, `Gap2`, `GapSettingHeader`, `GapSettingFooter`,
//! `SettingHeader`, `SettingTail`, `Get/SetAutoPowerOffSettingV3`, `Get/SetSleepTimerSetting`,
//! `Get/SetPowerOffDisconnectedSetting`, and `UTInfo.xml`).

use chrono::{Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};

/// IEEE 1284.4 exit sequence + EJL header shared across all L3150 ESC/P2 remote commands.
pub const EJL_HEADER: &[u8] =
    b"\x00\x00\x00\x1b\x01@EJL 1284.4\n@EJL     \n\x1b@\x1b@";

/// Enter Epson REMOTE1 command mode (`ESC ( R 08 00 00 "REMOTE1"`).
pub const REMOTE1_ENTER: &[u8] = b"\x1b(R\x08\x00\x00REMOTE1";

/// Exit Epson REMOTE1 command mode (`RemoteOut`).
pub const REMOTE1_EXIT: &[u8] = b"\x1b\x00\x00\x00";

/// `SettingHeader`: Enter REMOTE1 + `LD 00 00` (Load Defaults).
pub const SETTING_HEADER: &[u8] = b"\x1b(R\x08\x00\x00REMOTE1LD\x00\x00";

/// `SettingTail`: `SV 00 00` (Save to NVRAM) + exit REMOTE1.
pub const SETTING_TAIL: &[u8] = b"SV\x00\x00\x1b\x00\x00\x00";

/// Build the 8-byte `TI` (Timestamp) Remote1 subcommand used in `Nozzle`, `Cleaning`, `PIFlushing`.
pub fn encode_ti_timestamp() -> Vec<u8> {
    let now = Local::now();
    let yr = now.year() as u16;
    let mut out = Vec::with_capacity(12);
    out.extend_from_slice(b"TI");
    out.extend_from_slice(&8u16.to_le_bytes());
    out.push(0x00);
    out.extend_from_slice(&yr.to_be_bytes());
    out.push(now.month() as u8);
    out.push(now.day() as u8);
    out.push(now.hour() as u8);
    out.push(now.minute() as u8);
    out.push(now.second() as u8);
    out
}

/// Build the exact L3150 Nozzle Check pattern command (`UT1808Core/Nozzle`, 132 bytes).
pub fn build_nozzle_check() -> Vec<u8> {
    let mut cmd = Vec::with_capacity(140);
    cmd.extend_from_slice(EJL_HEADER);
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(&encode_ti_timestamp());
    // JS (Job Start): 4 zero bytes
    cmd.extend_from_slice(b"JS\x04\x00\x00\x00\x00\x00");
    // NC (Nozzle Check): 2 zero bytes
    cmd.extend_from_slice(b"NC\x02\x00\x00\x00");
    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd.extend_from_slice(b"\r\n\r\n");
    cmd.extend_from_slice(REMOTE1_ENTER);
    // VI (Version Info) + LD (Load Defaults)
    cmd.extend_from_slice(b"VI\x02\x00\x00\x00LD\x00\x00");
    cmd.extend_from_slice(REMOTE1_EXIT);
    // Form feed + reset + Job End
    cmd.extend_from_slice(b"\x0c\x1b@\x1b@");
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(b"JE\x01\x00\x00");
    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd
}

/// Build the exact L3150 Print Head Cleaning command (`UT1808Core/Cleaning`, 66 bytes).
pub fn build_head_cleaning() -> Vec<u8> {
    let mut cmd = Vec::with_capacity(66);
    cmd.extend_from_slice(EJL_HEADER);
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(&encode_ti_timestamp());
    // CH (Clean Head): 0x00 0x00 = Standard Cleaning
    cmd.extend_from_slice(b"CH\x02\x00\x00\x00");
    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd
}

/// Build the exact L3150 Power Ink Flushing command (`UT1808Core/PIFlushing`, 66 bytes).
///
/// Note from `UTInfo.xml`: Power Ink Flushing consumes significant ink and enforces
/// a 12-hour (`43200` seconds) cooldown recommendation between flushes.
pub fn build_power_ink_flushing() -> Vec<u8> {
    let mut cmd = Vec::with_capacity(66);
    cmd.extend_from_slice(EJL_HEADER);
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(&encode_ti_timestamp());
    // CH (Clean Head): 0x00 0x10 = Power Ink Flushing (verified verbatim in PIFlushing)
    cmd.extend_from_slice(b"CH\x02\x00\x00\x10");
    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd
}

/// Print Head Alignment test pattern modes (`UT1808Core/Gap1` & `Gap2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlignmentPattern {
    /// Vertical + Bi-Directional alignment (`Gap1`: 7 pattern groups `#1..#7`).
    VerticalAndBidirectional,
    /// Horizontal alignment (`Gap2`: pattern group `0x80 0x00`).
    Horizontal,
}

/// Build Print Head Alignment test pattern command (`Gap1` or `Gap2`).
pub fn build_alignment_pattern(pattern: AlignmentPattern) -> Vec<u8> {
    let mut cmd = Vec::with_capacity(256);
    cmd.extend_from_slice(EJL_HEADER);
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(&encode_ti_timestamp());
    cmd.extend_from_slice(b"JS\x04\x00\x00\x00\x00\x00");
    cmd.extend_from_slice(b"SN\x01\x00\x00");
    cmd.extend_from_slice(b"MI\x04\x00\x00\x01\x00\x00");
    cmd.extend_from_slice(b"PP\x03\x00\x00\x01\x00");

    match pattern {
        AlignmentPattern::VerticalAndBidirectional => {
            cmd.extend_from_slice(REMOTE1_EXIT);
            // ESC ( G 01 00 01, ESC ( U 05 00 01 01 01 68 01 (360 DPI), ESC ( v 04 00 e2 02 00 00
            cmd.extend_from_slice(b"\x1b(G\x01\x00\x01");
            cmd.extend_from_slice(b"\x1b(U\x05\x00\x01\x01\x01\x68\x01");
            cmd.extend_from_slice(b"\x1b(v\x04\x00\xe2\x02\x00\x00\x0d\x1b@\x1b@");
            cmd.extend_from_slice(REMOTE1_ENTER);
            // 7 DT alignment pattern groups verbatim from Gap1
            for group in [
                [0xC0u8, 0x00],
                [0x02, 0x00],
                [0x02, 0x01],
                [0x04, 0x00],
                [0x04, 0x01],
                [0x05, 0x00],
                [0x05, 0x01],
            ] {
                cmd.extend_from_slice(b"DT\x03\x00\x00");
                cmd.extend_from_slice(&group);
            }
            cmd.extend_from_slice(REMOTE1_EXIT);
        }
        AlignmentPattern::Horizontal => {
            cmd.extend_from_slice(b"DT\x03\x00\x00\x80\x00");
            cmd.extend_from_slice(REMOTE1_EXIT);
        }
    }

    cmd.extend_from_slice(b"\x0c\x1b@\x1b@");
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(b"LD\x00\x00");
    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd.extend_from_slice(b"\x1b@\x1b@");
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(b"JE\x01\x00\x00");
    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd
}

/// User-selected alignment values (`#1`: 1..=5 default 3; `#2..#7`: 1..=7 default 4 from `UTInfo.xml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignmentValues {
    pub vertical_1: u8,
    pub bidir_2: u8,
    pub bidir_3: u8,
    pub bidir_4: u8,
    pub bidir_5: u8,
    pub bidir_6: u8,
    pub bidir_7: u8,
}

impl Default for AlignmentValues {
    fn default() -> Self {
        Self {
            vertical_1: 3,
            bidir_2: 4,
            bidir_3: 4,
            bidir_4: 4,
            bidir_5: 4,
            bidir_6: 4,
            bidir_7: 4,
        }
    }
}

/// Build the `DA` + `SV` command sequence that writes alignment values to L3150 NVRAM
/// (`UTInfo.xml` `DACommandSequence`: `C00000`, `020000`, `020100`, `040000`, `040100`, `050000`, `050100`).
pub fn build_save_alignment(values: AlignmentValues) -> Vec<u8> {
    let mut cmd = Vec::with_capacity(160);
    cmd.extend_from_slice(EJL_HEADER);
    cmd.extend_from_slice(REMOTE1_ENTER);

    let pairs: [([u8; 3], u8); 7] = [
        ([0xC0, 0x00, 0x00], values.vertical_1.clamp(1, 5)),
        ([0x02, 0x00, 0x00], values.bidir_2.clamp(1, 7)),
        ([0x02, 0x01, 0x00], values.bidir_3.clamp(1, 7)),
        ([0x04, 0x00, 0x00], values.bidir_4.clamp(1, 7)),
        ([0x04, 0x01, 0x00], values.bidir_5.clamp(1, 7)),
        ([0x05, 0x00, 0x00], values.bidir_6.clamp(1, 7)),
        ([0x05, 0x01, 0x00], values.bidir_7.clamp(1, 7)),
    ];

    for (param, val) in pairs {
        // DA <len=5> 0x00 <p0> <p1> <p2> <val>
        cmd.extend_from_slice(b"DA\x05\x00\x00");
        cmd.extend_from_slice(&param);
        cmd.push(val);
    }

    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd.extend_from_slice(b"\x1b@\x1b@");
    cmd.extend_from_slice(REMOTE1_ENTER);
    cmd.extend_from_slice(SETTING_TAIL);
    cmd.extend_from_slice(b"\x1b@\x1b@");
    cmd
}

/// Auto Power-Off Timer options (minutes) supported by L3150 (`AutoPowerOffSettingV3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoPowerOffTimer {
    Off,
    Minutes30,
    Hours1,
    Hours2,
    Hours4,
    Hours8,
    Hours12,
}

impl AutoPowerOffTimer {
    pub const ALL: &'static [AutoPowerOffTimer] = &[
        Self::Off,
        Self::Minutes30,
        Self::Hours1,
        Self::Hours2,
        Self::Hours4,
        Self::Hours8,
        Self::Hours12,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Disabled",
            Self::Minutes30 => "30 Minutes",
            Self::Hours1 => "1 Hour",
            Self::Hours2 => "2 Hours",
            Self::Hours4 => "4 Hours",
            Self::Hours8 => "8 Hours",
            Self::Hours12 => "12 Hours",
        }
    }

    pub fn minutes(self) -> u16 {
        match self {
            Self::Off => 0,
            Self::Minutes30 => 30,
            Self::Hours1 => 60,
            Self::Hours2 => 120,
            Self::Hours4 => 240,
            Self::Hours8 => 480,
            Self::Hours12 => 720,
        }
    }
}

/// Printer power & sleep settings stored in L3150 NVRAM (`UT1808Core`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerSettings {
    pub auto_power_off: AutoPowerOffTimer,
    /// Sleep timer in minutes (1..=60).
    pub sleep_timer_minutes: u16,
    /// Power off automatically if USB & Wi-Fi are disconnected.
    pub power_off_if_disconnected: bool,
}

impl Default for PowerSettings {
    fn default() -> Self {
        Self {
            auto_power_off: AutoPowerOffTimer::Hours8,
            sleep_timer_minutes: 10,
            power_off_if_disconnected: false,
        }
    }
}

/// Build `GetAutoPowerOffSettingV3` (`ot 02 00 01 01`), `GetSleepTimerSetting` (`ex ... 34`),
/// and `GetPowerOffDisconnectedSetting` (`do 01 00 01`) query payload.
pub fn build_query_power_settings() -> Vec<u8> {
    let mut cmd = Vec::with_capacity(96);
    cmd.extend_from_slice(EJL_HEADER);
    cmd.extend_from_slice(SETTING_HEADER);
    cmd.extend_from_slice(b"ot\x02\x00\x01\x01");
    cmd.extend_from_slice(b"ex\x05\x00\x01\x00\x00\x00\x34");
    cmd.extend_from_slice(b"do\x01\x00\x01");
    cmd.extend_from_slice(REMOTE1_EXIT);
    cmd
}

/// Build `SetAutoPowerOffSettingV3` (`OT`), `SetSleepTimerSetting` (`EX`), and
/// `SetPowerOffDisconnectedSetting` (`DO`) command payload verified from `UT1808Core`.
pub fn build_set_power_settings(settings: PowerSettings) -> Vec<u8> {
    let mut cmd = Vec::with_capacity(128);
    cmd.extend_from_slice(EJL_HEADER);
    cmd.extend_from_slice(SETTING_HEADER);

    // SetAutoPowerOffSettingV3: 4f 54 04 00 00 01 <minutes_le16>
    cmd.extend_from_slice(b"OT\x04\x00\x00\x01");
    cmd.extend_from_slice(&settings.auto_power_off.minutes().to_le_bytes());

    // SetSleepTimerSetting: 45 58 07 00 00 00 00 00 34 <minutes_le16>
    cmd.extend_from_slice(b"EX\x07\x00\x00\x00\x00\x00\x34");
    cmd.extend_from_slice(&settings.sleep_timer_minutes.clamp(1, 60).to_le_bytes());

    // SetPowerOffDisconnectedSetting: 44 4f 02 00 00 <0|1>
    cmd.extend_from_slice(b"DO\x02\x00\x00");
    cmd.push(if settings.power_off_if_disconnected { 1 } else { 0 });

    cmd.extend_from_slice(SETTING_TAIL);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nozzle_check_matches_ut1808core_signatures() {
        let bytes = build_nozzle_check();
        assert!(bytes.starts_with(EJL_HEADER));
        assert!(bytes.windows(6).any(|w| w == b"NC\x02\x00\x00\x00"));
        assert!(bytes.windows(5).any(|w| w == b"JE\x01\x00\x00"));
        assert_eq!(bytes.len(), 132);
    }

    #[test]
    fn cleaning_and_power_flush_match_ut1808core_bytes() {
        let clean = build_head_cleaning();
        let flush = build_power_ink_flushing();
        assert_eq!(clean.len(), 66);
        assert_eq!(flush.len(), 66);
        assert!(clean.windows(6).any(|w| w == b"CH\x02\x00\x00\x00"));
        assert!(flush.windows(6).any(|w| w == b"CH\x02\x00\x00\x10"));
    }

    #[test]
    fn power_settings_encode_ot_ex_do() {
        let bytes = build_set_power_settings(PowerSettings {
            auto_power_off: AutoPowerOffTimer::Hours4,
            sleep_timer_minutes: 15,
            power_off_if_disconnected: true,
        });
        assert!(bytes.windows(6).any(|w| w == b"OT\x04\x00\x00\x01"));
        assert!(bytes.windows(9).any(|w| w == b"EX\x07\x00\x00\x00\x00\x00\x34"));
        assert!(bytes.windows(6).any(|w| w == b"DO\x02\x00\x00\x01"));
        assert!(bytes.ends_with(SETTING_TAIL));
    }
}
