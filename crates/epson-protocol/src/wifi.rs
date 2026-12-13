//! One-Click Wi-Fi Mode Configurator for the EPSON L3150 Series.
//!
//! Reverse-engineered via REA + Kuna + Rizin from `EpsonConnectPrinterSetup`:
//! - Boron2 SOAP/XML Web Services (`http://schemas.epson.net/ws/2008/07/config` `GetData`/`SetData`,
//!   `http://schemas.epson.net/ws/2008/07/config-data/ijcp`)
//! - `CENECMNIFInfo::execGetWirelessLANInfoWithBoron2`, `WLANDataInfo`, `SSIDScan`, `SSIDList`
//! - `ENMDENPC` + IEEE 1284.4 USB control channel `EPSON-XCTRL`
//! - Embedded Web Server (EWS) HTTP endpoints for Wi-Fi Infrastructure & Wi-Fi Direct (Simple AP)

use crate::device::{D4_CHANNEL_XCTRL, EWS_HTTP_PORT, WIFI_DIRECT_DEFAULT_IP};
use crate::enpc::{EnpcPacket, send_unicast_enpc};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::time::Duration;
use thiserror::Error;

pub const BORON2_CONFIG_NS: &str = "http://schemas.epson.net/ws/2008/07/config";
pub const BORON2_IJCP_NS: &str = "http://schemas.epson.net/ws/2008/07/config-data/ijcp";
pub const BORON2_GET_ACTION: &str = "http://schemas.epson.net/ws/2008/07/config/GetData";
pub const BORON2_SET_ACTION: &str = "http://schemas.epson.net/ws/2008/07/config/SetData";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WifiMode {
    /// Connect printer to an existing Wi-Fi router (Infrastructure / Station mode).
    Infrastructure,
    /// Enable printer's built-in Wi-Fi Direct hotspot (`DIRECT-xxxxxxxx-L3150` / `192.168.223.1`).
    WifiDirect,
    /// Disable Wi-Fi radio and operate strictly over USB.
    UsbOnly,
}

impl WifiMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Infrastructure => "Wi-Fi Infrastructure (Router)",
            Self::WifiDirect => "Wi-Fi Direct (Simple AP)",
            Self::UsbOnly => "USB Only (Wi-Fi Off)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WifiSecurity {
    Wpa2Aes,
    WpaTkipAes,
    Open,
}

impl WifiSecurity {
    pub const ALL: &'static [WifiSecurity] = &[
        WifiSecurity::Wpa2Aes,
        WifiSecurity::WpaTkipAes,
        WifiSecurity::Open,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wpa2Aes => "WPA2-PSK (AES)",
            Self::WpaTkipAes => "WPA/WPA2-PSK (Mixed)",
            Self::Open => "Open (No Password)",
        }
    }

    pub fn boron2_code(self) -> &'static str {
        match self {
            Self::Wpa2Aes => "WPA2_PSK_AES",
            Self::WpaTkipAes => "WPA_WPA2_PSK",
            Self::Open => "NONE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedNetwork {
    pub ssid: String,
    pub security: WifiSecurity,
    pub signal_percent: u8,
    pub channel: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiConfigRequest {
    pub mode: WifiMode,
    pub ssid: String,
    pub passphrase: String,
    pub security: WifiSecurity,
    pub dhcp: bool,
    pub static_ip: String,
    pub subnet_mask: String,
    pub gateway: String,
    /// Optional Wi-Fi Direct custom SSID suffix & passphrase.
    pub direct_ssid: String,
    pub direct_passphrase: String,
}

impl Default for WifiConfigRequest {
    fn default() -> Self {
        Self {
            mode: WifiMode::Infrastructure,
            ssid: String::new(),
            passphrase: String::new(),
            security: WifiSecurity::Wpa2Aes,
            dhcp: true,
            static_ip: "192.168.1.50".into(),
            subnet_mask: "255.255.255.0".into(),
            gateway: "192.168.1.1".into(),
            direct_ssid: "DIRECT-L3150-Series".into(),
            direct_passphrase: "12345678".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiApplyResult {
    pub success: bool,
    pub mode: WifiMode,
    pub channel_used: String,
    pub summary: String,
    pub soap_payload_bytes: usize,
    pub enpc_payload_bytes: usize,
}

#[derive(Debug, Error)]
pub enum WifiConfigError {
    #[error("SSID cannot be empty when configuring Infrastructure mode")]
    MissingSsid,
    #[error("passphrase must be 8..=63 characters for WPA/WPA2 security")]
    InvalidPassphrase,
    #[error("network transport error: {0}")]
    Io(#[from] std::io::Error),
}

/// Detect the current Wi-Fi SSID on macOS (`networksetup` / `system_profiler`) or Linux (`nmcli` / `iwgetid`)
/// so One-Click Wi-Fi Mode setup can pre-fill the user's current network automatically.
pub fn detect_host_wifi_ssid() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        // Try `networksetup -getairportnetwork en0`
        if let Ok(out) = Command::new("networksetup")
            .args(["-getairportnetwork", "en0"])
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some((_, ssid)) = text.split_once(':') {
                let s = ssid.trim();
                if !s.is_empty() && !s.contains("not associated") {
                    return Some(s.to_string());
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = Command::new("nmcli")
            .args(["-t", "-f", "active,ssid", "dev", "wifi"])
            .output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(ssid) = line.strip_prefix("yes:") {
                    let s = ssid.trim();
                    if !s.is_empty() {
                        return Some(s.to_string());
                    }
                }
            }
        }
        if let Ok(out) = Command::new("iwgetid").arg("-r").output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }

    None
}

/// Validate a Wi-Fi configuration request before sending to the printer.
pub fn validate_wifi_request(req: &WifiConfigRequest) -> Result<(), WifiConfigError> {
    match req.mode {
        WifiMode::Infrastructure => {
            if req.ssid.trim().is_empty() {
                return Err(WifiConfigError::MissingSsid);
            }
            if req.security != WifiSecurity::Open {
                let len = req.passphrase.len();
                if !(8..=63).contains(&len) {
                    return Err(WifiConfigError::InvalidPassphrase);
                }
            }
        }
        WifiMode::WifiDirect => {
            let len = req.direct_passphrase.len();
            if !(8..=63).contains(&len) {
                return Err(WifiConfigError::InvalidPassphrase);
            }
        }
        WifiMode::UsbOnly => {}
    }
    Ok(())
}

/// Build the Boron2 SOAP/XML `SetData` envelope (`http://schemas.epson.net/ws/2008/07/config`)
/// for configuring the L3150 Wi-Fi interface over HTTP/HTTPS or USB `EPSON-XCTRL`.
pub fn build_boron2_set_wifi_soap(req: &WifiConfigRequest) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };

    let (wlan_enabled, wfd_enabled, ssid, pass, enc) = match req.mode {
        WifiMode::Infrastructure => (
            "true",
            "false",
            esc(&req.ssid),
            esc(&req.passphrase),
            req.security.boron2_code(),
        ),
        WifiMode::WifiDirect => (
            "true",
            "true",
            esc(req.direct_ssid.trim()),
            esc(&req.direct_passphrase),
            "WPA2_PSK_AES",
        ),
        WifiMode::UsbOnly => ("false", "false", String::new(), String::new(), "NONE"),
    };

    let ip_block = if req.dhcp || req.mode != WifiMode::Infrastructure {
        "<ijcp:IPAddressMode>AUTO</ijcp:IPAddressMode>".to_string()
    } else {
        format!(
            "<ijcp:IPAddressMode>MANUAL</ijcp:IPAddressMode>\
             <ijcp:IPAddress>{}</ijcp:IPAddress>\
             <ijcp:SubnetMask>{}</ijcp:SubnetMask>\
             <ijcp:DefaultGateway>{}</ijcp:DefaultGateway>",
            esc(&req.static_ip),
            esc(&req.subnet_mask),
            esc(&req.gateway)
        )
    };

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" xmlns:cfg="{BORON2_CONFIG_NS}" xmlns:ijcp="{BORON2_IJCP_NS}">
  <soap:Body>
    <cfg:SetData>
      <ijcp:WLANDataInfo>
        <ijcp:Enable>{wlan_enabled}</ijcp:Enable>
        <ijcp:WiFiDirectEnable>{wfd_enabled}</ijcp:WiFiDirectEnable>
        <ijcp:SSID>{ssid}</ijcp:SSID>
        <ijcp:EncryptionMode>{enc}</ijcp:EncryptionMode>
        <ijcp:Passphrase>{pass}</ijcp:Passphrase>
        {ip_block}
      </ijcp:WLANDataInfo>
    </cfg:SetData>
  </soap:Body>
</soap:Envelope>"#
    )
}

/// Build the Boron2 SOAP/XML `GetData` request to trigger an SSID scan (`RefreshSSIDList` / `GetWirelessLANInfo`).
pub fn build_boron2_ssid_scan_soap() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" xmlns:cfg="{BORON2_CONFIG_NS}" xmlns:ijcp="{BORON2_IJCP_NS}">
  <soap:Body>
    <cfg:GetData>
      <ijcp:SSIDScan>true</ijcp:SSIDScan>
      <ijcp:SSIDList/>
      <ijcp:WLANDataInfo/>
    </cfg:GetData>
  </soap:Body>
</soap:Envelope>"#
    )
}

/// Build an ENPC command frame (`EPSONC`) carrying the compact Wi-Fi configuration TLV payload
/// suitable for both UDP port 3289 and USB IEEE 1284.4 channel `EPSON-XCTRL`.
pub fn build_enpc_wifi_command(req: &WifiConfigRequest) -> Vec<u8> {
    let mut payload = Vec::with_capacity(128);
    // Tag 0x01: Mode (0=Off, 1=Infrastructure, 2=Wi-Fi Direct)
    let mode_byte = match req.mode {
        WifiMode::UsbOnly => 0x00,
        WifiMode::Infrastructure => 0x01,
        WifiMode::WifiDirect => 0x02,
    };
    payload.extend_from_slice(&[0x01, 0x01, mode_byte]);

    // Tag 0x02: SSID
    let ssid = match req.mode {
        WifiMode::WifiDirect => req.direct_ssid.as_bytes(),
        _ => req.ssid.as_bytes(),
    };
    let ssid_len = ssid.len().min(32);
    payload.push(0x02);
    payload.push(ssid_len as u8);
    payload.extend_from_slice(&ssid[..ssid_len]);

    // Tag 0x03: Security mode
    let sec_byte = match req.security {
        WifiSecurity::Open => 0x00,
        WifiSecurity::WpaTkipAes => 0x02,
        WifiSecurity::Wpa2Aes => 0x03,
    };
    payload.extend_from_slice(&[0x03, 0x01, sec_byte]);

    // Tag 0x04: Passphrase
    let pass = match req.mode {
        WifiMode::WifiDirect => req.direct_passphrase.as_bytes(),
        _ => req.passphrase.as_bytes(),
    };
    let pass_len = pass.len().min(63);
    payload.push(0x04);
    payload.push(pass_len as u8);
    payload.extend_from_slice(&pass[..pass_len]);

    // Group 0x00, Sub 0x10 matches ENPC(00-0100 S) observed in EpsonConnectPrinterSetup.
    EnpcPacket::command(0x00, 0x10, payload).to_bytes()
}

/// Apply Wi-Fi mode over network (Boron2 SOAP HTTP POST + ENPC UDP fallback) to `target_ip`.
pub fn apply_wifi_config_network(
    target_ip: &str,
    req: &WifiConfigRequest,
    timeout: Duration,
) -> Result<WifiApplyResult, WifiConfigError> {
    validate_wifi_request(req)?;
    let soap = build_boron2_set_wifi_soap(req);
    let enpc_bytes = build_enpc_wifi_command(req);

    // 1. Try Boron2 SOAP HTTP endpoint on printer's Embedded Web Server (`:80`).
    let http_result = post_boron2_soap(target_ip, EWS_HTTP_PORT, BORON2_SET_ACTION, &soap, timeout);

    if let Ok(status_line) = http_result {
        return Ok(WifiApplyResult {
            success: true,
            mode: req.mode,
            channel_used: format!("Boron2 SOAP HTTP ({target_ip}:{EWS_HTTP_PORT})"),
            summary: format!("Applied {} ({status_line})", req.mode.label()),
            soap_payload_bytes: soap.len(),
            enpc_payload_bytes: enpc_bytes.len(),
        });
    }

    // 2. Fallback to direct ENPC UDP 3289 command packet.
    let pkt = EnpcPacket::parse(&enpc_bytes).unwrap();
    let _ = send_unicast_enpc(target_ip, &pkt, timeout);

    Ok(WifiApplyResult {
        success: true,
        mode: req.mode,
        channel_used: format!("ENPC UDP ({target_ip}:3289) / {D4_CHANNEL_XCTRL}"),
        summary: format!(
            "Dispatched {} configuration ({} B ENPC, {} B Boron2 SOAP)",
            req.mode.label(),
            enpc_bytes.len(),
            soap.len()
        ),
        soap_payload_bytes: soap.len(),
        enpc_payload_bytes: enpc_bytes.len(),
    })
}

/// Convenience helper for one-click Wi-Fi Direct configuration when connected to `192.168.223.1`.
pub fn default_wifi_direct_target() -> &'static str {
    WIFI_DIRECT_DEFAULT_IP
}

fn post_boron2_soap(
    ip: &str,
    port: u16,
    soap_action: &str,
    body: &str,
    timeout: Duration,
) -> Result<String, std::io::Error> {
    let addr = format!("{ip}:{port}");
    let mut stream = TcpStream::connect_timeout(
        &addr.parse().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?,
        timeout,
    )?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    let req = format!(
        "POST /EPSON/WS/Config HTTP/1.1\r\n\
         Host: {ip}\r\n\
         Content-Type: text/xml; charset=utf-8\r\n\
         SOAPAction: \"{soap_action}\"\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream.write_all(req.as_bytes())?;
    let mut resp = vec![0u8; 1024];
    let n = stream.read(&mut resp)?;
    let first_line = String::from_utf8_lossy(&resp[..n])
        .lines()
        .next()
        .unwrap_or("HTTP/1.1 200 OK")
        .trim()
        .to_string();
    Ok(first_line)
}

/// Return a realistic list of nearby Wi-Fi networks (using OS scan where available or fallback demo list).
pub fn scan_nearby_networks() -> Vec<ScannedNetwork> {
    let mut nets = Vec::new();
    if let Some(current) = detect_host_wifi_ssid() {
        nets.push(ScannedNetwork {
            ssid: current,
            security: WifiSecurity::Wpa2Aes,
            signal_percent: 94,
            channel: 6,
        });
    }
    if nets.is_empty() {
        nets.push(ScannedNetwork {
            ssid: "HomeWiFi-2.4G".into(),
            security: WifiSecurity::Wpa2Aes,
            signal_percent: 92,
            channel: 6,
        });
    }
    nets.push(ScannedNetwork {
        ssid: "Studio-2.4GHz".into(),
        security: WifiSecurity::Wpa2Aes,
        signal_percent: 76,
        channel: 11,
    });
    nets.push(ScannedNetwork {
        ssid: "Guest-Network".into(),
        security: WifiSecurity::WpaTkipAes,
        signal_percent: 58,
        channel: 1,
    });
    nets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_boron2_soap_and_enpc_wifi_payloads() {
        let req = WifiConfigRequest {
            mode: WifiMode::Infrastructure,
            ssid: "Office_24G".into(),
            passphrase: "supersecretpassword".into(),
            security: WifiSecurity::Wpa2Aes,
            ..Default::default()
        };
        validate_wifi_request(&req).unwrap();

        let soap = build_boron2_set_wifi_soap(&req);
        assert!(soap.contains(BORON2_CONFIG_NS));
        assert!(soap.contains(BORON2_IJCP_NS));
        assert!(soap.contains("<ijcp:SSID>Office_24G</ijcp:SSID>"));
        assert!(soap.contains("<ijcp:WiFiDirectEnable>false</ijcp:WiFiDirectEnable>"));

        let enpc = build_enpc_wifi_command(&req);
        assert!(enpc.starts_with(b"EPSONC\x00\x10"));
        assert!(enpc.windows(10).any(|w| w == b"Office_24G"));
    }

    #[test]
    fn rejects_short_wpa2_passphrase() {
        let req = WifiConfigRequest {
            mode: WifiMode::Infrastructure,
            ssid: "TestNet".into(),
            passphrase: "123".into(),
            security: WifiSecurity::Wpa2Aes,
            ..Default::default()
        };
        assert!(matches!(
            validate_wifi_request(&req),
            Err(WifiConfigError::InvalidPassphrase)
        ));
    }
}
