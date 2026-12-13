# Reverse Engineering Report — EPSON L3150 Series Driver Stack

This document records the static reverse-engineering findings obtained directly from the installed macOS Epson driver & utility suite using **[REA (Reverse Engineer Anything)](https://github.com/morluto/rea)** (`rea-agents@7.1.0`) backed by **Kuna** (`1.1019`) and **Rizin** (`0.9.1`).

---

## 1. Inventory of Installed Epson Bloat & Rosetta Dependencies

Inspection of `/Applications/Epson Software`, `/Library/Printers/EPSON`, and `/Library/Image Capture/Devices` on Apple Silicon (`arm64`) revealed 13+ separate applications, daemons, frameworks, and bundles—including multiple **x86_64 / i386 / PowerPC Rosetta-only** binaries:

| Installed Component | Path | Architectures | Notes |
| --- | --- | --- | --- |
| Epson Photo+ | `/Applications/Epson Software/Epson Photo+.app` | `x86_64` only | Rosetta required |
| Easy Photo Scan | `/Applications/Epson Software/Easy Photo Scan.app` | `x86_64` only | Rosetta required |
| EpsonPhotoPlusTool | `/Applications/Epson Software/EpsonPhotoPlusTool.app` | `x86_64` only | Rosetta required |
| Event Manager | `/Applications/Epson Software/Event Manager.app` | `x86_64`, `i386` | Rosetta required + LaunchAgent |
| EPSON Software Updater | `/Applications/Epson Software/EPSON Software Updater.app` | `x86_64`, `i386`, `ppc_7400` | Rosetta required + LaunchAgent |
| EPSON Manuals | `/Applications/Epson Software/EPSON Manuals.app` | `x86_64`, `i386`, `ppc_7400` | Rosetta required |
| Uninstaller | `/Applications/Epson Software/Uninstaller.app` | `x86_64`, `i386`, `ppc_7400` | Rosetta required |
| Printer Driver & Filters | `/Library/Printers/EPSON/InkjetPrinter2/` | `x86_64`, `arm64` | 19 subdirectories, 12 frameworks |
| Printer Utility 4 | `.../Utility/UT4/Epson Printer Utility 4.app` | `x86_64`, `arm64` | Separate utility app + 20+ model bundles |
| Epson Scan 2 + ScanSmart | `/Applications/Epson Software/Epson Scan 2.app` | `x86_64`, `arm64` | Separate scanner apps + 12 Core frameworks |
| Epson Connect Printer Setup | `/Applications/Epson Software/Epson Connect Printer Setup.app` | `x86_64`, `arm64` | Separate network/Wi-Fi setup tool |
| Background Daemons | `/Library/LaunchAgents/com.epson.*` & `LaunchDaemons` | 5 persistent plists | Always-on background bloat |

---

## 2. Target Hardware Identity (EPSON L3150 Series)

Extracted from:
- `/etc/cups/ppd/EPSON_L3150_Series.ppd`
- `/Library/Printers/EPSON/InkjetPrinter2/Machine/EP18C0405A.data/Contents/Resources/PrinterInfo.xml` (binary plist)
- `/Library/Printers/EPSON/InkjetPrinter2/Utility/UT4/Bundles/UTL3150 Series_A.bundle/Contents/Resources/CommonInfo.xml` & `InkInfo.xml`
- `/Library/Image Capture/Devices/EPSON ES016E.app/Contents/Resources/DeviceMatchingInfo.plist`
- `/Library/Image Capture/Support/EPSON/Epson Scan 2/Models/ES016E/ES016E.bundle/Contents/Resources/WW/ES016E.plist`

- **Model**: `EPSON L3150 Series` (hardware sibling: `ET-2710 Series`)
- **USB Vendor / Product ID**: `0x04B8` / `0x1143`
- **Ink System**: 4-channel EcoTank CISS (`BK` slot 0 / code `0x01`, `YE` slot 1 / code `0x05`, `MA` slot 2 / code `0x04`, `CY` slot 3 / code `0x03`) — Ink bottle series: 003 / 004 / 103 / 104 / 522 / 544
- **Print Command Engine**: ESC/P2 (`CommandType = 1`, `BaseResolution = 360`, `SNCommandVersion = 3`, `JHCommandSpec = 1`, `RemoteCommandAttribute = 8751`, `RemoteUSCommandAttribute = 503`, `RasterCompressType = 0` PackBits RLE)
- **Scanner Engine**: `ES016E`, `ESCommandType = 4` (**ESC/I-2**), Flatbed reflective CIS, Optical `1200 DPI` (min `50 DPI`, max `4800 DPI`), 1-bit Mono / 8-bit Gray / 24-bit RGB, Gamma `2.2`
- **Network Services**:
  - Raw Print Stream: TCP `9100` (`_pdl-datastream._tcp.local.`)
  - ENPC Discovery & Control: UDP `3289`
  - ESC/I-2 Network Scan: TCP `1865` (`_scanner._tcp.local.`)
  - Boron2 SOAP/XML Config & Embedded Web Server (EWS): HTTP `80` / HTTPS `443`
- **USB Channels** (IEEE 1284.4 / D4, recovered from `XIOP` and `EpsonConnectPrinterSetup`):
  - `EPSON-DATA` (print data)
  - `EPSON-CTRL` (status & maintenance)
  - `EPSON-XCTRL` (ENPC / Boron2 Wi-Fi & network configuration over USB)

---

## 3. Protocol Evidence (Extracted via REA + Kuna + Rizin)

### 3.1 ENPC Discovery & Status Protocol (UDP 3289)
Decompiled from `XIOP` (`ENPCEndpoint::QueryDeviceID` @ `0x3ca30`, `ENPCEndpoint::AnalyzeENPCReadData` @ `0x3cb4c`) and raw packet table at `0x754bc`..`0x754ff`:

- **14-byte ENPC Header**: `"EPSON"` (5 bytes) + `type` (`'P'` probe / `'Q'` query / `'C'` command / `'R'` reply) + `group` + `sub` + `reserved[4]` + `payload_len_be16`
- **Probe (Broadcast Discovery)**: `45 50 53 4f 4e 50 00 ff 00 00 00 00 00 00` (`EPSONP\x00\xff...`)
- **Basic Info Query (`PQ_00_0000`)**: `45 50 53 4f 4e 51 00 00 00 00 00 00 00 00` (`EPSONQ\x00\x00...`)
- **IEEE 1284 Device ID Query (`Q_02_0000`)**: `45 50 53 4f 4e 51 02 00 00 00 00 00 00 00` (`EPSONQ\x02\x00...`)
- **Status / ST2 Query (`Q_04_0000`)**: `45 50 53 4f 4e 51 04 00 00 00 00 00 00 00` (`EPSONQ\x04\x00...`)

### 3.2 Wi-Fi Mode Configuration (Boron2 SOAP + ENPC + EWS)
Recovered from `EpsonConnectPrinterSetup` (`CENECMNIFInfo::execGetWirelessLANInfoWithBoron2` @ `0x10019718f`, `ENMDENPC.cpp` @ `0x10019786a`, `0x100195641`..`0x1001978df`):

- **Boron2 Web Service Namespaces**:
  - `http://schemas.epson.net/ws/2008/07/config` (`GetData` / `SetData` / `GetDataResponse` / `SetDataResponse`)
  - `http://schemas.epson.net/ws/2008/07/config-data/ijcp`
- **Wireless LAN Operations**: `RefreshSSIDList`, `SSIDScan`, `SSIDList`, `GetWirelessLANInfo`, `WLANDataInfo`, `EncryptionMode`, `EncryptionType`, `ENPC.LockMode` / `ENPC.LockTimeout`
- **USB Tunneling**: IEEE 1284.4 channel `EPSON-XCTRL` (`0x1001977aa`) carries ENPC/Boron2 Wi-Fi setup commands even when the printer is not yet associated with a Wi-Fi network.
- **Modes Supported**:
  1. **Wi-Fi Infrastructure (STA)**: Connects the L3150 to an existing WPA2-PSK / WPA-PSK / Open router SSID (with automatic host Wi-Fi SSID detection for single-click configuration).
  2. **Wi-Fi Direct (Simple AP)**: Enables the L3150's built-in hotspot (`DIRECT-xxxxxxxx-L3150`, default gateway `192.168.223.1`) for direct printing/scanning without a router.
  3. **USB Only (Wi-Fi Disabled)**: Turns off the wireless radio when running purely wired.

### 3.3 ESC/P2 Print Command Sequence
Decompiled from `ESCPLib` (`CLFPESCP2CommandManager::SendJobInitializeCommand` @ `0x7d7b8`, `SendPrintSettingCommand` @ `0x7db34`, `CESCP2RasterManager` @ `0x87954`) and `SNVer3.cmd`:

1. **Exit IEEE 1284.4 & Enter Remote1**: `00 00 00 1B 01 "@EJL 1284.4\n@EJL     \n"` + `ESC @ ESC @` + `ESC ( R 08 00 00 "REMOTE1"`
2. **Remote1 Job Header**: `TI` (timestamp), `JS` (job start), `JH` (job header), `SN` (paper/media ID from `SNVer3.cmd`), `MI` (media info), `PP` (paper path), `US` (user settings), `ESC 00 00 00`
3. **ESC/P2 Graphics Setup**:
   - `ESC @` (initialize)
   - `ESC ( G 01 00 01` (enter raster graphics mode)
   - `ESC ( U 05 00 <P> <V> <H> <base_lo> <base_hi>` (base unit `360` DPI)
   - `ESC U <0=Bi-D | 1=Uni-D>` (high-speed bidirectional vs unidirectional)
   - `ESC ( K 02 00 00 <1=Mono | 2=Color>` (color mode)
   - `ESC ( C` / `ESC ( c` / `ESC ( S` (page length, top/bottom margins, paper dimensions from `PaperData.xml`)
   - `ESC ( i 01 00 <mw>` (MicroWeave)
   - `ESC ( e 02 00 00 <dot>` (dot size)
   - `ESC ( D 04 00 <base_lo> <base_hi> <v_div> <h_div>` (resolution)
4. **Raster Bands**: `ESC ( v` / `ESC ( V` (vertical advance), `ESC ( $` (horizontal offset), `ESC i <color> <compress=1> <bpp> <bytes_lo> <bytes_hi> <lines_lo> <lines_hi> <PackBits RLE>`
5. **Job End**: `0x0C` (FF) + `ESC @ ESC @` + `REMOTE1 LD 00 00 JE 01 00 00 ESC 00 00 00`

### 3.4 Status (`@BDC ST2`) & Maintenance Commands (`UT1808Core.bundle`)
Verified directly from `UtilityCore4` (`0x3b5d9`: `@BDC ST2\r\n`), `commandtoescp`, and raw payloads in `UT1808Core.bundle/Contents/Resources/`:

- **Status Query**: `@BDC ST2\r\n` (over USB D4 `EPSON-CTRL` or ENPC `0x04`) returning binary/tagged `ST:` (printer state), `ER:` (error code), `IQ:` (4-channel CMYK ink remaining %), `AI:` (maintenance/ink pad warnings), `PP:` (paper path)
- **Nozzle Check**: `REMOTE1 TI ... JS ... NC 02 00 00 00 ... VI 02 00 00 00 LD 00 00 ... FF ... JE 01 00 00`
- **Head Cleaning**: `REMOTE1 TI ... CH 02 00 00 00`
- **Power Ink Flushing**: `REMOTE1 TI ... CH 02 00 00 10` (guarded by safety confirmation & cooldown as defined in `UTInfo.xml`)
- **Head Alignment (Vertical/Bi-D `Gap1` & Horizontal `Gap2`)**: `DT 03 00 00 <group> <subcmd>` (`C0 00`, `02 00`, `02 01`, `04 00`, `04 01`, `05 00`, `05 01`, `80 00`), saved via `DA` (`C00000`..`050100`) + `SV 00 00`
- **Power & Sleep Settings** (`SettingHeader` `REMOTE1 LD 00 00` ... `SettingTail` `SV 00 00`):
  - Auto Power Off V3: Get `ot 02 00 01 01` / Set `OT 04 00 00 01 <val_lo> <val_hi>`
  - Sleep Timer: Get `ex 05 00 01 00 00 00 34` / Set `EX 07 00 00 00 00 00 34 <mins_lo> <mins_hi>`
  - Power Off if Disconnected: Get `do 01 00 01` / Set `DO 02 00 00 <0|1>`

### 3.5 ESC/I-2 Scanner Protocol (`Scanner.framework`)
Recovered from `ESCI2Scanner`, `ESCI2DataConstructor`, `ISPacket`, and `NTPacket` in `Scanner.framework`:

- **Transport**: USB Bulk IN/OUT on `0x04B8:0x1143` (Scanner interface) OR Network TCP port `1865` wrapped in 12-byte `ISPacket` header (`"IS\x00\x02"` + payload len BE32 + flags)
- **Command Framing**: 12-byte ESC/I-2 header (`FS X` / 4-char token: `INFO`, `CAPA`, `PARA`, `RESA`, `TRDT`, `MECH`, `STAT`, `FIN `, `CNCL` + 4-byte ASCII/LE length + parameter payload encoded with `ESCI2DataConstructor`: `#TAG` + `i` integer / `d` decimal / `h` hex / `s` string tokens)
- **Image Stream**: Raw 24-bit RGB / 8-bit Gray / 1-bit Mono or JPEG blocks streamed via `TRDT` until `FIN `.
