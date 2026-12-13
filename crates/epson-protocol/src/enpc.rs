//! ENPC (Epson Network Protocol Client) UDP 3289 discovery, DeviceID, and status codec.
//!
//! Wire format verified via REA + Kuna + Rizin directly from:
//! - `XIOP` (`ENPCEndpoint::QueryDeviceID` @ `0x3ca30`, `AnalyzeENPCReadData` @ `0x3cb4c`,
//!   and raw packet table @ `0x754bc`..`0x754ff`)
//! - `EpsonConnectPrinterSetup` (`ENMDENPC.cpp`, `ENPC.cpp`, `ENPCFunction.cpp`)

use crate::device::{
    DeviceTransportKind, DiscoveredDevice, ENPC_UDP_PORT, ESCI2_SCAN_PORT, RAW_PRINT_PORT,
};
use crate::status::{PrinterStatus, parse_bdc_status};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Duration;
use thiserror::Error;

pub const ENPC_MAGIC: &[u8; 5] = b"EPSON";

/// Packet type byte immediately following `"EPSON"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EnpcType {
    /// `'P'` (0x50): Broadcast discovery probe (`EPSONP\x00\xff...`).
    Probe = b'P',
    /// `'Q'` (0x51): Query (`EPSONQ...`).
    Query = b'Q',
    /// `'C'` (0x43): Command / write configuration (`EPSONC...`).
    Command = b'C',
    /// `'R'` (0x52) / `'q'` (0x71) / `'c'` (0x63): Reply from device.
    Reply = b'R',
    /// Lowercase reply variants used by some firmware revisions.
    QueryReply = b'q',
    CommandReply = b'c',
}

/// Exact 14-byte ENPC request packet verified from `XIOP` @ `0x754bc`..`0x754ff`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnpcPacket {
    pub packet_type: u8,
    pub group: u8,
    pub sub: u8,
    pub flags: [u8; 4],
    pub payload: Vec<u8>,
}

impl EnpcPacket {
    /// Broadcast probe packet verbatim from `XIOP` @ `0x754cb`: `EPSONP\x00\xff\x00\x00\x00\x00\x00\x00`.
    pub fn discover_probe() -> Self {
        Self {
            packet_type: b'P',
            group: 0x00,
            sub: 0xFF,
            flags: [0, 0, 0, 0],
            payload: Vec::new(),
        }
    }

    /// Basic info query (`PQ_00_0000`) verbatim from `XIOP` @ `0x754e9`.
    pub fn query_basic_info() -> Self {
        Self {
            packet_type: b'Q',
            group: 0x00,
            sub: 0x00,
            flags: [0, 0, 0, 0],
            payload: Vec::new(),
        }
    }

    /// IEEE 1284 DeviceID query (`Q_02_0000`) verbatim from `XIOP` @ `0x754bc`.
    pub fn query_device_id() -> Self {
        Self {
            packet_type: b'Q',
            group: 0x02,
            sub: 0x00,
            flags: [0, 0, 0, 0],
            payload: Vec::new(),
        }
    }

    /// Printer `@BDC ST2` status query (`Q_04_0000`) verbatim from `XIOP` @ `0x754f8`.
    pub fn query_status() -> Self {
        Self {
            packet_type: b'Q',
            group: 0x04,
            sub: 0x00,
            flags: [0, 0, 0, 0],
            payload: Vec::new(),
        }
    }

    /// ENPC command packet (`ENPC(00-0100 S)` / lock / network command).
    pub fn command(group: u8, sub: u8, payload: Vec<u8>) -> Self {
        Self {
            packet_type: b'C',
            group,
            sub,
            flags: [0, 0, 0, 0],
            payload,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(14 + self.payload.len());
        out.extend_from_slice(ENPC_MAGIC);
        out.push(self.packet_type);
        out.push(self.group);
        out.push(self.sub);
        out.extend_from_slice(&self.flags);
        out.extend_from_slice(&(self.payload.len() as u16).to_be_bytes());
        out.extend_from_slice(&self.payload);
        out
    }

    pub fn parse(raw: &[u8]) -> Option<Self> {
        if raw.len() < 14 || &raw[0..5] != ENPC_MAGIC {
            return None;
        }
        let payload_len = u16::from_be_bytes([raw[12], raw[13]]) as usize;
        let end = (14 + payload_len).min(raw.len());
        Some(Self {
            packet_type: raw[5],
            group: raw[6],
            sub: raw[7],
            flags: [raw[8], raw[9], raw[10], raw[11]],
            payload: raw[14..end].to_vec(),
        })
    }
}

#[derive(Debug, Error)]
pub enum EnpcError {
    #[error("network I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid ENPC reply from {0}")]
    InvalidReply(String),
}

/// Parse an IEEE 1284 DeviceID string (`MFG:EPSON;CMD:...;MDL:L3150 Series;...;SN:...;`).
pub fn parse_ieee1284_device_id(raw: &[u8]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    // Skip optional 2-byte length prefix in IEEE 1284 reply.
    let slice = if raw.len() > 2 && !raw[0].is_ascii_alphabetic() && raw[2].is_ascii_alphabetic() {
        &raw[2..]
    } else {
        raw
    };
    let text = String::from_utf8_lossy(slice);
    for part in text.split(';') {
        if let Some((k, v)) = part.split_once(':') {
            let k = k.trim().to_uppercase();
            let v = v.trim().trim_matches('\0').to_string();
            if !k.is_empty() && !v.is_empty() {
                map.insert(k, v);
            }
        }
    }
    map
}

/// Broadcast an ENPC discovery probe on UDP port 3289 and collect responding Epson printers.
pub fn discover_lan_printers(timeout: Duration) -> Result<Vec<DiscoveredDevice>, EnpcError> {
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    sock.set_broadcast(true)?;
    sock.set_read_timeout(Some(Duration::from_millis(250)))?;

    let probe = EnpcPacket::discover_probe().to_bytes();
    let broadcast_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), ENPC_UDP_PORT);
    let _ = sock.send_to(&probe, broadcast_addr);

    // Also probe the Wi-Fi Direct default gateway directly (`192.168.223.1`).
    let wfd_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 223, 1)), ENPC_UDP_PORT);
    let _ = sock.send_to(&probe, wfd_addr);

    let mut found = BTreeMap::<String, DiscoveredDevice>::new();
    let deadline = std::time::Instant::now() + timeout;
    let mut buf = [0u8; 2048];

    while std::time::Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((n, src)) => {
                if let Some(pkt) = EnpcPacket::parse(&buf[..n]) {
                    let ip = src.ip().to_string();
                    if found.contains_key(&ip) {
                        continue;
                    }
                    let mut model = String::from("EPSON Network Printer");
                    let mut serial = String::from("UNKNOWN");
                    let mac = extract_mac_from_basic_info(&pkt.payload);

                    // Follow up with DeviceID query (`Q_02_0000`) to obtain exact model & serial.
                    if let Ok(dev_id) = query_device_id(&ip, Duration::from_millis(600)) {
                        if let Some(mdl) = dev_id.get("MDL").or_else(|| dev_id.get("MODEL")) {
                            model = if mdl.to_uppercase().starts_with("EPSON") {
                                mdl.clone()
                            } else {
                                format!("EPSON {mdl}")
                            };
                        }
                        if let Some(sn) = dev_id.get("SN").or_else(|| dev_id.get("SERIAL")) {
                            serial = sn.clone();
                        }
                    }

                    found.insert(
                        ip.clone(),
                        DiscoveredDevice {
                            id: format!("enpc-{ip}"),
                            model,
                            serial,
                            mac_address: mac,
                            transport: DeviceTransportKind::Network {
                                ip,
                                print_port: RAW_PRINT_PORT,
                                scan_port: ESCI2_SCAN_PORT,
                                enpc_port: ENPC_UDP_PORT,
                            },
                            supports_wifi_direct: true,
                            supports_scanner: true,
                            firmware: "ENPC/Boron2".into(),
                        },
                    );
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        }
    }

    Ok(found.into_values().collect())
}

/// Query IEEE 1284 DeviceID over ENPC (`EPSONQ\x02\x00...`) from a specific printer IP.
pub fn query_device_id(ip: &str, timeout: Duration) -> Result<BTreeMap<String, String>, EnpcError> {
    let reply = send_unicast_enpc(ip, &EnpcPacket::query_device_id(), timeout)?;
    Ok(parse_ieee1284_device_id(&reply.payload))
}

/// Query live `@BDC ST2` status & EcoTank ink telemetry over ENPC (`EPSONQ\x04\x00...`).
pub fn query_printer_status(ip: &str, timeout: Duration) -> Result<PrinterStatus, EnpcError> {
    let reply = send_unicast_enpc(ip, &EnpcPacket::query_status(), timeout)?;
    Ok(parse_bdc_status(&reply.payload))
}

/// Send one unicast ENPC packet to `ip:3289` and return the parsed reply.
pub fn send_unicast_enpc(
    ip: &str,
    packet: &EnpcPacket,
    timeout: Duration,
) -> Result<EnpcPacket, EnpcError> {
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    sock.set_read_timeout(Some(timeout))?;
    let target = format!("{ip}:{ENPC_UDP_PORT}");
    sock.send_to(&packet.to_bytes(), &target)?;
    let mut buf = [0u8; 4096];
    let (n, _) = sock.recv_from(&mut buf)?;
    EnpcPacket::parse(&buf[..n]).ok_or_else(|| EnpcError::InvalidReply(target))
}

fn extract_mac_from_basic_info(payload: &[u8]) -> Option<String> {
    // ENPC basic info reply embeds the 6-byte Ethernet/Wi-Fi MAC address near offset 0..6 or 4..10.
    // Epson OUI prefixes commonly start with 00:00:48, 00:26:AB, 44:D2:44, 64:EB:8C, A4:D7:3C, E0:BB:9E, F8:D0:27.
    if payload.len() >= 10 {
        for offset in [4usize, 0usize] {
            let m = &payload[offset..offset + 6];
            if m.iter().any(|&b| b != 0) && m.iter().any(|&b| b != 0xFF) {
                return Some(format!(
                    "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                    m[0], m[1], m[2], m[3], m[4], m[5]
                ));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enpc_packets_match_xiop_wire_bytes() {
        assert_eq!(
            EnpcPacket::query_device_id().to_bytes(),
            b"EPSONQ\x02\x00\x00\x00\x00\x00\x00\x00"
        );
        assert_eq!(
            EnpcPacket::discover_probe().to_bytes(),
            b"EPSONP\x00\xff\x00\x00\x00\x00\x00\x00"
        );
        assert_eq!(
            EnpcPacket::query_status().to_bytes(),
            b"EPSONQ\x04\x00\x00\x00\x00\x00\x00\x00"
        );
    }

    #[test]
    fn parses_ieee1284_device_id() {
        let raw = b"\x00\x45MFG:EPSON;CMD:ESCPL2,BDC,D4,D4PX,ESCPR7,END4;MDL:L3150 Series;CLS:PRINTER;SN:DEMO000001;";
        let map = parse_ieee1284_device_id(raw);
        assert_eq!(map.get("MFG").map(String::as_str), Some("EPSON"));
        assert_eq!(map.get("MDL").map(String::as_str), Some("L3150 Series"));
        assert_eq!(map.get("SN").map(String::as_str), Some("DEMO000001"));
    }
}
