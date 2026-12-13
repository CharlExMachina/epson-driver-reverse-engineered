//! Clean-room reverse-engineered Rust driver & protocol engine for the EPSON L3150 Series.
//!
//! Replaces 13+ separate Epson macOS/Linux applications (including Rosetta x86_64/i386/PowerPC
//! binaries and background LaunchDaemons) with one native Rust protocol crate.

pub mod device;
pub mod enpc;
pub mod esci2;
pub mod escp2;
pub mod maintenance;
pub mod status;
pub mod transport;
pub mod wifi;

pub use device::{
    DeviceTransportKind, DiscoveredDevice, EPSON_USB_VID, InkColor, L3150_USB_PID, MediaType,
    PaperSize, PrintQuality,
};
pub use esci2::{ScanAreaPreset, ScanColorMode, ScanOutputFormat, ScanResult, ScanSettings};
pub use escp2::PrintSettings;
pub use maintenance::{AlignmentPattern, AlignmentValues, AutoPowerOffTimer, PowerSettings};
pub use status::{InkLevel, PrinterError, PrinterState, PrinterStatus};
pub use transport::CommandExecutionReport;
pub use wifi::{ScannedNetwork, WifiApplyResult, WifiConfigRequest, WifiMode, WifiSecurity};
