<img src="packaging/appimage/epson-l3150-suite.svg" width="64" height="64" alt="">

# Epson L3150 for macOS and Linux

[![Build](https://github.com/CharlExMachina/epson-driver-reverse-engineered/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/CharlExMachina/epson-driver-reverse-engineered/actions/workflows/build.yml) · [MIT license](LICENSE) · [Releases](https://github.com/CharlExMachina/epson-driver-reverse-engineered/releases)

An independent, experimental printer utility and CUPS filter for the Epson EcoTank L3150. The desktop app uses Rust and [Rune](https://github.com/anomalyco/rune) and supports English and Spanish. Epson does not develop or endorse this project.

**Hardware support is experimental.** The app includes printing, network discovery, Wi-Fi setup and maintenance controls. Physical printer compatibility still needs verification. Scan previews and saved scans use sample pages. See the [protocol research notes](docs/REVERSE_ENGINEERING.md) for background.

## Downloads

Every push to `main` starts a [GitHub Actions build](https://github.com/CharlExMachina/epson-driver-reverse-engineered/actions/workflows/build.yml) for Apple Silicon Macs and Linux on x86-64 and ARM64. Open a successful run to download its artifacts. Extract the Linux archive and make the AppImage executable before launching it. For macOS, use the **macOS-arm64-notarized** artifact, when available, or a notarized ZIP on the Releases page. The **development** artifact uses an ad hoc signature and may be blocked by Gatekeeper.

## Using the app

- **Overview** — Select **Find printer** to discover printers on the network and in local print queues. Ink levels show a dash until the printer reports a reading.
- **Print** — Choose an image in the system file picker or print the test page. Paper size, paper type, quality and copies are on the main screen. Expand **More options** for image adjustments.
- **Scan** — Preview and save a sample page. The scanner transport currently generates the image even if a physical printer is connected.
- **Wi-Fi** — Select a saved network, then choose **Connect**. The dropdown reads the computer’s saved networks and puts active connections first when the operating system identifies them. Use **Refresh** after joining a new network. Wi-Fi Direct has its own network name and password.
- **Maintenance** — Check the nozzles, clean the print head or adjust alignment. **Review steps** opens both checks required for power cleaning.
- **Settings** — Change the language, appearance and printer power timers.

### Language / Idioma

The app checks your system language at startup. It supports English and Spanish, including regional variants, and falls back to English. Choose **English** or **Español** in **Settings → Language** to switch immediately. The app remembers your choice. Select **System default** to follow your device again.

Al iniciar, la aplicación usa el idioma del sistema. Para cambiarlo, abre **Ajustes → Idioma** o **Settings → Language** y elige **Español** o **English**. El cambio se aplica de inmediato y se conserva al volver a abrir la aplicación. Selecciona **Idioma del sistema** para volver a usar el idioma del dispositivo.

### Wi-Fi setup

Select a network printer in **Overview** first. USB and local print queues cannot deliver the Wi-Fi settings yet. **Connect** requests only the selected network’s saved password from macOS Keychain or Linux NetworkManager. Linux requires `nmcli` to list saved profiles. If the system cannot provide the password, the app shows a masked field. You can also choose **More options → Enter password manually**.

The existing printer setup protocol sends the password without encryption. Check the displayed printer address and use a trusted local network. Confirm the connection on the printer after sending the request. For Wi-Fi Direct, set a unique password in **Edit details** before enabling the hotspot. The initial value is a public example.

The workspace also includes the `epson-l3150-cups-filter` executable for CUPS raster and maintenance jobs, with PPD generation through `--generate-ppd`.

---

## Workspace Structure

```text
├── crates/
│   ├── epson-protocol/      # Pure-Rust ESC/P2, ESC/I-2, ENPC, Boron2 Wi-Fi, @BDC ST2, D4 engine
│   ├── epson-cups-filter/   # Native CUPS raster & command filter + PPD generator
│   └── epson-gui/           # GPU-rendered Rune (`anomalyco/rune` + `rune-kit`) unified GUI
├── docs/
│   └── REVERSE_ENGINEERING.md
└── packaging/
    ├── appimage/            # Linux x86_64 / aarch64 AppImage builder (native + Docker)
    └── macos/               # Apple Silicon macOS native CUPS filter installer
```

---

## Quick Start (macOS Apple Silicon & Linux)

### Run the Native GUI
```bash
cargo run --release --bin epson-l3150-suite
```

### Build a macOS app for local use

The script uses `resvg` and the macOS developer tools. It produces an ad hoc signed `dist/Epson L3150.app` that you can open from Finder.

```bash
./packaging/macos/build-app.sh
```

### Sign and notarize a macOS release

Use a Mac with Xcode, a Developer ID Application certificate and a notarization profile stored with `xcrun notarytool store-credentials`. Keep signing credentials outside the source tree. Build the app as above, then run

```bash
SIGNING_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
NOTARY_PROFILE="your-keychain-profile" ./packaging/macos/notarize.sh
```

The script signs with the hardened runtime and a secure timestamp, submits the app to Apple, staples the accepted ticket and checks Gatekeeper before creating the distribution ZIP. Alternatively, supply `NOTARY_KEY_PATH`, `NOTARY_KEY_ID` and, for a team key, `NOTARY_ISSUER` in place of `NOTARY_PROFILE`.

### Automated signing on GitHub

The upstream repository builds and tests the app on a GitHub-hosted runner. A separate job downloads the Mac bundle from the same run, uses a temporary keychain, and publishes a notarized ZIP only after Apple accepts it and Gatekeeper verification succeeds. The build and test jobs have no access to signing credentials. Forks only build development artifacts.

The `macos-signing` environment allows deployments from the `main` branch. It uses the following environment secrets. Keep write access to `main` limited to trusted maintainers because code merged there controls the signing job.

| Secret | Value |
| --- | --- |
| `APPLE_CERTIFICATE_BASE64` | Base64-encoded, password-protected PKCS#12 export of a single Developer ID Application identity |
| `APPLE_CERTIFICATE_PASSWORD` | Password for that export |
| `APPLE_KEY_BASE64` | Base64-encoded App Store Connect private key |
| `NOTARY_KEY_ID` | App Store Connect key ID |
| `NOTARY_ISSUER` | Issuer UUID for a team key. Leave unset for an individual key. |

Set the repository Actions variable `MACOS_SIGNING_ENABLED` to `true` after installing the secrets. Signing then runs on every push to `main`. A failed signature, notarization or Gatekeeper check stops the job without uploading a distribution artifact.

### Headless UI Verification (Rune Snapshot Mode)

Use the `wifi-picker` scene for screenshots with example network names. The `wifi` scene uses this computer’s network list.

```bash
cargo run --bin epson-l3150-suite -- --snap preview-dashboard.png --scene dashboard --size 1160x760
cargo run --bin epson-l3150-suite -- --snap preview-wifi.png --scene wifi-picker --size 1160x760
```

### Run All Protocol & Headless UI Tests
```bash
cargo test --workspace
```

### Install Native Apple Silicon CUPS Filter (macOS)
```bash
./packaging/macos/install-cups-macos.sh
```

### Build Standalone Linux AppImage (`x86_64` or `aarch64`)
Works directly on Linux **or** on macOS via Docker BuildKit:
```bash
./packaging/appimage/build-appimage.sh x86_64
# Produces: dist/EPSON_L3150_Native_Suite-x86_64.AppImage
```

Inside Linux, the AppImage also installs the native CUPS filter & PPD in one command:
```bash
./EPSON_L3150_Native_Suite-x86_64.AppImage --install-cups
```
