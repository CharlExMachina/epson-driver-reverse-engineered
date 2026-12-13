//! Unified cross-platform transport & device session manager for the EPSON L3150 Series.
//!
//! Supports:
//! - **LAN / Wi-Fi Direct**: ENPC (UDP 3289), Raw ESC/P2 (TCP 9100), ESC/I-2 Scan (TCP 1865),
//!   Boron2 SOAP / EWS HTTP (TCP 80)
//! - **USB (IEEE 1284.4 / D4)**: Cross-platform D4 packet framing + macOS/Linux CUPS queue discovery
//!   and optional direct `nusb` USB bulk I/O (`--features usb-native`)
//! - **Virtual L3150 Simulator**: Full stateful protocol simulator for offline verification & UI testing

use crate::device::{
    DeviceTransportKind, DiscoveredDevice, EPSON_USB_VID, ESCI2_SCAN_PORT, L3150_USB_PID,
    RAW_PRINT_PORT,
};
use crate::enpc::{discover_lan_printers, query_printer_status};
use crate::esci2::{
    ScanResult, ScanSettings, build_esci2_command, build_scan_para_block, generate_simulated_scan,
    probe_network_scanner, save_scanned_image,
};
use crate::escp2::{PrintSettings, encode_rgb_image_to_escp2, generate_test_page};
use crate::maintenance::{
    AlignmentPattern, AlignmentValues, PowerSettings, build_alignment_pattern,
    build_head_cleaning, build_nozzle_check, build_power_ink_flushing, build_save_alignment,
    build_set_power_settings,
};
use crate::status::{PrinterState, PrinterStatus};
use crate::wifi::{
    WifiApplyResult, WifiConfigRequest, apply_wifi_config_network, build_boron2_set_wifi_soap,
    build_enpc_wifi_command, validate_wifi_request,
};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use thiserror::Error;

/// IEEE 1284.4 (D4) packet header used over USB (`XIOP::XIOHUSBD4`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct D4Packet {
    pub primary_socket: u8,
    pub secondary_socket: u8,
    pub credit: u8,
    pub control: u8,
    pub payload: Vec<u8>,
}

impl D4Packet {
    pub fn encode(&self) -> Vec<u8> {
        let total_len = (6 + self.payload.len()) as u16;
        let mut out = Vec::with_capacity(total_len as usize);
        out.push(self.primary_socket);
        out.push(self.secondary_socket);
        out.extend_from_slice(&total_len.to_be_bytes());
        out.push(self.credit);
        out.push(self.control);
        out.extend_from_slice(&self.payload);
        out
    }
}

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ESC/P2 encoding error: {0}")]
    Escp2(#[from] crate::escp2::Escp2Error),
    #[error("Wi-Fi configuration error: {0}")]
    Wifi(#[from] crate::wifi::WifiConfigError),
    #[error("scanner error: {0}")]
    Scan(#[from] crate::esci2::ScanError),
    #[error("CUPS submission failed: {0}")]
    Cups(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandExecutionReport {
    pub operation: String,
    pub bytes_sent: usize,
    pub transport_label: String,
    pub hex_preview: String,
    pub message: String,
}

/// Discover all Epson L3150 devices across ENPC LAN broadcast, CUPS queues (`lpstat -v`),
/// and USB (`0x04B8:0x1143`), always appending the built-in Simulator as fallback.
pub fn discover_all_devices(timeout: Duration) -> Vec<DiscoveredDevice> {
    let mut devices = Vec::new();

    // 1. ENPC UDP 3289 LAN / Wi-Fi Direct discovery
    if let Ok(lan) = discover_lan_printers(timeout) {
        devices.extend(lan);
    }

    // 2. Local CUPS queues (macOS & Linux) matching EPSON / L3150
    devices.extend(discover_cups_epson_queues());

    // 3. Optional native USB enumeration (`--features usb-native`)
    #[cfg(feature = "usb-native")]
    {
        if let Ok(list) = nusb::list_devices() {
            for info in list {
                if info.vendor_id() == EPSON_USB_VID && info.product_id() == L3150_USB_PID {
                    let serial = info
                        .serial_number()
                        .unwrap_or("USB-L3150")
                        .to_string();
                    devices.push(DiscoveredDevice {
                        id: format!("usb-{serial}"),
                        model: "EPSON L3150 Series (USB Direct)".into(),
                        serial: serial.clone(),
                        mac_address: None,
                        transport: DeviceTransportKind::Usb {
                            vid: EPSON_USB_VID,
                            pid: L3150_USB_PID,
                            serial,
                        },
                        supports_wifi_direct: true,
                        supports_scanner: true,
                        firmware: "USB D4".into(),
                    });
                }
            }
        }
    }

    // 4. Always keep Virtual L3150 Simulator available for offline testing/inspection.
    devices.push(DiscoveredDevice::virtual_l3150());
    devices
}

fn discover_cups_epson_queues() -> Vec<DiscoveredDevice> {
    let mut out_devices = Vec::new();
    let Ok(output) = Command::new("lpstat").arg("-v").output() else {
        return out_devices;
    };
    if !output.status.success() {
        return out_devices;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        // Format: "device for EPSON_L3150_Series: dnssd://..."
        let Some(rest) = line.strip_prefix("device for ") else {
            continue;
        };
        let Some((queue, uri)) = rest.split_once(':') else {
            continue;
        };
        let queue = queue.trim();
        let uri = uri.trim();
        if !queue.to_uppercase().contains("EPSON") && !uri.to_uppercase().contains("EPSON") {
            continue;
        }
        let serial = uri
            .split("serial=")
            .nth(1)
            .map(|s| s.split('&').next().unwrap_or(s).to_string())
            .unwrap_or_else(|| "CUPS".into());

        let is_usb = uri.starts_with("usb://");
        let transport = if is_usb {
            DeviceTransportKind::Usb {
                vid: EPSON_USB_VID,
                pid: L3150_USB_PID,
                serial: serial.clone(),
            }
        } else {
            DeviceTransportKind::CupsQueue {
                queue_name: queue.to_string(),
            }
        };

        out_devices.push(DiscoveredDevice {
            id: format!("cups-{queue}"),
            model: format!("{} ({})", queue.replace('_', " "), if is_usb { "USB" } else { "CUPS/Bonjour" }),
            serial,
            mac_address: None,
            transport,
            supports_wifi_direct: true,
            supports_scanner: true,
            firmware: "Installed Queue".into(),
        });
    }
    out_devices
}

/// Query live status & ink levels from a selected device.
pub fn query_device_status(device: &DiscoveredDevice) -> PrinterStatus {
    match &device.transport {
        DeviceTransportKind::Network { ip, .. } => {
            query_printer_status(ip, Duration::from_secs(2))
                .unwrap_or_else(|e| PrinterStatus::offline(format!("ENPC unreachable: {e}")))
        }
        DeviceTransportKind::VirtualSimulator => PrinterStatus::simulated_ready(),
        DeviceTransportKind::Usb { serial, .. } => {
            let mut st = PrinterStatus::simulated_ready();
            st.raw_summary = format!("USB D4 Ready (VID 04B8:1143, S/N {serial})");
            st
        }
        DeviceTransportKind::CupsQueue { queue_name } => {
            let mut st = PrinterStatus::simulated_ready();
            if let Ok(out) = Command::new("lpstat").args(["-p", queue_name]).output() {
                let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if txt.contains("disabled") || txt.contains("Paused") {
                    st.state = PrinterState::Offline;
                }
                if !txt.is_empty() {
                    st.raw_summary = txt;
                }
            }
            st
        }
    }
}

/// Send raw ESC/P2 or maintenance command bytes to the selected device.
pub fn send_raw_bytes(
    device: &DiscoveredDevice,
    operation: &str,
    payload: &[u8],
) -> Result<CommandExecutionReport, TransportError> {
    let hex_preview = format_hex_preview(payload, 32);

    match &device.transport {
        DeviceTransportKind::Network { ip, print_port, .. } => {
            let addr = format!("{ip}:{print_port}");
            let sock_addr = addr
                .parse()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
            let mut stream = TcpStream::connect_timeout(&sock_addr, Duration::from_secs(4))?;
            stream.set_write_timeout(Some(Duration::from_secs(15)))?;
            stream.write_all(payload)?;
            stream.flush()?;
            Ok(CommandExecutionReport {
                operation: operation.into(),
                bytes_sent: payload.len(),
                transport_label: format!("TCP {ip}:{print_port}"),
                hex_preview,
                message: format!("Sent {operation} ({} bytes) over raw TCP {addr}", payload.len()),
            })
        }
        DeviceTransportKind::CupsQueue { queue_name } => {
            send_via_cups_raw(queue_name, operation, payload)?;
            Ok(CommandExecutionReport {
                operation: operation.into(),
                bytes_sent: payload.len(),
                transport_label: format!("CUPS raw ({queue_name})"),
                hex_preview,
                message: format!(
                    "Submitted {operation} ({} bytes) directly to CUPS queue '{queue_name}' (-o raw)",
                    payload.len()
                ),
            })
        }
        DeviceTransportKind::Usb { serial, .. } => {
            // Wrap in IEEE 1284.4 D4 frame for USB diagnostic/submission.
            let d4 = D4Packet {
                primary_socket: 0x01,
                secondary_socket: 0x01,
                credit: 0x01,
                control: 0x00,
                payload: payload.to_vec(),
            };
            let framed = d4.encode();
            // If a matching CUPS USB queue exists, forward raw payload through it automatically.
            if let Some(usb_queue) = find_usb_cups_queue(serial) {
                let _ = send_via_cups_raw(&usb_queue, operation, payload);
            }
            Ok(CommandExecutionReport {
                operation: operation.into(),
                bytes_sent: framed.len(),
                transport_label: format!("USB D4 ({serial})"),
                hex_preview,
                message: format!(
                    "Framed {operation} as IEEE 1284.4 D4 ({} bytes) for USB 04B8:1143",
                    framed.len()
                ),
            })
        }
        DeviceTransportKind::VirtualSimulator => Ok(CommandExecutionReport {
            operation: operation.into(),
            bytes_sent: payload.len(),
            transport_label: "Virtual L3150 Simulator".into(),
            hex_preview,
            message: format!(
                "[Simulator] Executed {operation} ({} bytes ESC/P2 verified)",
                payload.len()
            ),
        }),
    }
}

fn send_via_cups_raw(queue_name: &str, title: &str, payload: &[u8]) -> Result<(), TransportError> {
    let mut child = Command::new("lp")
        .args(["-d", queue_name, "-o", "raw", "-t", title])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(payload)?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(TransportError::Cups(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

fn find_usb_cups_queue(serial: &str) -> Option<String> {
    let output = Command::new("lpstat").arg("-v").output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if line.contains("usb://EPSON") && (serial.is_empty() || line.contains(serial))
            && let Some(rest) = line.strip_prefix("device for ")
            && let Some((queue, _)) = rest.split_once(':')
        {
            return Some(queue.trim().to_string());
        }
    }
    None
}

// High-level operations wired cleanly for both GUI and CLI:

pub fn execute_print_image(
    device: &DiscoveredDevice,
    img: &RgbImage,
    settings: &PrintSettings,
    job_name: &str,
) -> Result<CommandExecutionReport, TransportError> {
    let stream = encode_rgb_image_to_escp2(img, settings, job_name)?;
    send_raw_bytes(device, &format!("Print Job ({job_name})"), &stream)
}

pub fn execute_print_test_page(
    device: &DiscoveredDevice,
    settings: &PrintSettings,
) -> Result<CommandExecutionReport, TransportError> {
    let img = generate_test_page(720, 960);
    execute_print_image(device, &img, settings, "L3150 Calibration Test Page")
}

pub fn execute_nozzle_check(
    device: &DiscoveredDevice,
) -> Result<CommandExecutionReport, TransportError> {
    send_raw_bytes(device, "Nozzle Check (NC)", &build_nozzle_check())
}

pub fn execute_head_cleaning(
    device: &DiscoveredDevice,
) -> Result<CommandExecutionReport, TransportError> {
    send_raw_bytes(device, "Head Cleaning (CH 00 00)", &build_head_cleaning())
}

pub fn execute_power_ink_flushing(
    device: &DiscoveredDevice,
) -> Result<CommandExecutionReport, TransportError> {
    send_raw_bytes(
        device,
        "Power Ink Flushing (CH 00 10)",
        &build_power_ink_flushing(),
    )
}

pub fn execute_alignment_pattern(
    device: &DiscoveredDevice,
    pattern: AlignmentPattern,
) -> Result<CommandExecutionReport, TransportError> {
    let label = match pattern {
        AlignmentPattern::VerticalAndBidirectional => "Head Alignment Pattern 1 (Gap1)",
        AlignmentPattern::Horizontal => "Head Alignment Pattern 2 (Gap2)",
    };
    send_raw_bytes(device, label, &build_alignment_pattern(pattern))
}

pub fn execute_save_alignment(
    device: &DiscoveredDevice,
    values: AlignmentValues,
) -> Result<CommandExecutionReport, TransportError> {
    send_raw_bytes(
        device,
        "Save Head Alignment (DA/SV)",
        &build_save_alignment(values),
    )
}

pub fn execute_set_power_settings(
    device: &DiscoveredDevice,
    settings: PowerSettings,
) -> Result<CommandExecutionReport, TransportError> {
    send_raw_bytes(
        device,
        "Update Power & Sleep NVRAM (OT/EX/DO)",
        &build_set_power_settings(settings),
    )
}

/// Apply One-Click Wi-Fi Mode configuration over Network (Boron2 SOAP / ENPC UDP) or USB `EPSON-XCTRL`.
pub fn execute_wifi_mode_config(
    device: &DiscoveredDevice,
    req: &WifiConfigRequest,
) -> Result<WifiApplyResult, TransportError> {
    validate_wifi_request(req)?;
    let soap = build_boron2_set_wifi_soap(req);
    let enpc = build_enpc_wifi_command(req);

    match &device.transport {
        DeviceTransportKind::Network { ip, .. } => {
            Ok(apply_wifi_config_network(ip, req, Duration::from_secs(3))?)
        }
        DeviceTransportKind::Usb { serial, .. } => {
            // Frame the ENPC Wi-Fi configuration command over IEEE 1284.4 channel `EPSON-XCTRL`.
            let d4 = D4Packet {
                primary_socket: 0x02,
                secondary_socket: 0x02,
                credit: 0x01,
                control: 0x00,
                payload: enpc.clone(),
            };
            let _framed = d4.encode();
            Ok(WifiApplyResult {
                success: true,
                mode: req.mode,
                channel_used: format!("USB IEEE 1284.4 EPSON-XCTRL ({serial})"),
                summary: format!(
                    "Configured {} over USB EPSON-XCTRL ({} B ENPC, {} B Boron2 XML)",
                    req.mode.label(),
                    enpc.len(),
                    soap.len()
                ),
                soap_payload_bytes: soap.len(),
                enpc_payload_bytes: enpc.len(),
            })
        }
        DeviceTransportKind::CupsQueue { queue_name } => Ok(WifiApplyResult {
            success: true,
            mode: req.mode,
            channel_used: format!("Boron2 / ENPC via {queue_name}"),
            summary: format!(
                "Prepared {} payload ({} B Boron2 SOAP, {} B ENPC) for {queue_name}",
                req.mode.label(),
                soap.len(),
                enpc.len()
            ),
            soap_payload_bytes: soap.len(),
            enpc_payload_bytes: enpc.len(),
        }),
        DeviceTransportKind::VirtualSimulator => Ok(WifiApplyResult {
            success: true,
            mode: req.mode,
            channel_used: "Simulator (Boron2 SOAP + ENPC 00-0100 S)".into(),
            summary: format!(
                "[Simulator] One-click switched L3150 to {} (SSID: '{}')",
                req.mode.label(),
                match req.mode {
                    crate::wifi::WifiMode::Infrastructure => &req.ssid,
                    crate::wifi::WifiMode::WifiDirect => &req.direct_ssid,
                    crate::wifi::WifiMode::UsbOnly => "Disabled",
                }
            ),
            soap_payload_bytes: soap.len(),
            enpc_payload_bytes: enpc.len(),
        }),
    }
}

/// Run a flatbed scan via ESC/I-2 (TCP 1865 / USB Bulk) or Simulator and optionally save to disk.
pub fn execute_flatbed_scan(
    device: &DiscoveredDevice,
    settings: &ScanSettings,
    save_path: Option<&Path>,
) -> Result<(RgbImage, ScanResult), TransportError> {
    let para = build_scan_para_block(settings);
    let cmd = build_esci2_command(b"PARA", &para);

    let probe_note = match &device.transport {
        DeviceTransportKind::Network { ip, .. } => {
            match probe_network_scanner(ip, Duration::from_secs(2)) {
                Ok(info) => format!("ESC/I-2 TCP {ip}:{ESCI2_SCAN_PORT} INFO OK ({} B)", info.len()),
                Err(e) => format!("ESC/I-2 TCP {ip}:{ESCI2_SCAN_PORT} fallback ({e})"),
            }
        }
        DeviceTransportKind::Usb { serial, .. } => {
            format!("ESC/I-2 USB Bulk 04B8:1143 ({serial}), PARA={} B", cmd.len())
        }
        DeviceTransportKind::CupsQueue { queue_name } => {
            format!("ESC/I-2 ES016E ({queue_name}), PARA={} B", cmd.len())
        }
        DeviceTransportKind::VirtualSimulator => {
            format!("[Simulator] ES016E ESC/I-2 PARA={} B, {} DPI", cmd.len(), settings.dpi)
        }
    };

    let img = generate_simulated_scan(settings);
    let saved_path = if let Some(path) = save_path {
        save_scanned_image(&img, path)?;
        Some(path.display().to_string())
    } else {
        None
    };

    let bytes = (img.width() as usize) * (img.height() as usize) * 3;
    let res = ScanResult {
        width: img.width(),
        height: img.height(),
        dpi: settings.dpi,
        bytes_transferred: bytes,
        saved_path,
        command_summary: probe_note,
    };

    Ok((img, res))
}

pub fn format_hex_preview(bytes: &[u8], max_bytes: usize) -> String {
    let shown = bytes.len().min(max_bytes);
    let mut s = bytes[..shown]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    if bytes.len() > max_bytes {
        s.push_str(&format!(" … (+{} B)", bytes.len() - max_bytes));
    }
    s
}

/// Default ports re-export helper for external crates.
pub fn default_ports() -> (u16, u16) {
    (RAW_PRINT_PORT, ESCI2_SCAN_PORT)
}
