#!/usr/bin/env bash
# Assemble a local Finder app. Requires the Rust toolchain, resvg and macOS developer tools.
set -euo pipefail
cd "$(dirname "$0")/../.."
app="dist/Epson L3150.app"
contents="$app/Contents"
binary="epson-l3150-suite"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cargo build --locked --release --bin "$binary"
mkdir -p "$contents/MacOS" "$contents/Resources"/{en,es}.lproj "$tmp/Printer.iconset"
install -m 755 "target/release/$binary" "$contents/MacOS/$binary"
cp LICENSE notices/* "$contents/Resources/"
# Use the platform strip tool before signing, even when rust-objcopy is unavailable.
/usr/bin/strip -S "$contents/MacOS/$binary"
for size in 16 32 128 256 512; do
    base="$tmp/Printer.iconset/icon_${size}x${size}"
    resvg -w "$size" packaging/appimage/epson-l3150-suite.svg "$base.png"
    resvg -w "$((size*2))" packaging/appimage/epson-l3150-suite.svg "$base@2x.png"
done
iconutil -c icns "$tmp/Printer.iconset" -o "$contents/Resources/Printer.icns"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Epson L3150</string>
  <key>CFBundleDisplayName</key><string>Epson L3150</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleLocalizations</key><array><string>en</string><string>es</string></array>
  <key>CFBundleExecutable</key><string>$binary</string>
  <key>CFBundleIdentifier</key><string>io.github.charlexmachina.epson-l3150</string>
  <key>CFBundleIconFile</key><string>Printer</string>
  <key>CFBundleVersion</key><string>${BUILD_NUMBER:-1}</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>Find your printer and send print jobs and settings to it.</string>
</dict>
</plist>
PLIST
echo '"NSLocalNetworkUsageDescription" = "Find your printer and send print jobs and settings to it.";' > "$contents/Resources/en.lproj/InfoPlist.strings"
echo '"NSLocalNetworkUsageDescription" = "Buscar tu impresora y enviarle documentos y ajustes de impresión.";' > "$contents/Resources/es.lproj/InfoPlist.strings"
plutil -lint "$contents/Info.plist" "$contents/Resources"/{en,es}.lproj/InfoPlist.strings
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
