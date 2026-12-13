#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FILTER_BIN="${ROOT}/target/release/epson-l3150-cups-filter"
DEST_FILTER="/usr/libexec/cups/filter/epson-l3150-cups-filter"
DEST_PPD="/Library/Printers/PPDs/Contents/Resources/EPSON_L3150_Native_Rust.ppd"

if [[ ! -x "${FILTER_BIN}" ]]; then
  echo "Building native Apple Silicon release binaries first..."
  (cd "${ROOT}" && cargo build --release --bin epson-l3150-cups-filter --bin epson-l3150-suite)
fi

echo "Installing native ARM64 CUPS filter to ${DEST_FILTER}..."
sudo install -m 0755 -o root -g wheel "${FILTER_BIN}" "${DEST_FILTER}"

echo "Generating native PPD at ${DEST_PPD}..."
"${FILTER_BIN}" --generate-ppd "${DEST_FILTER}" | sudo tee "${DEST_PPD}" >/dev/null
sudo chmod 0644 "${DEST_PPD}"

echo "Installed! Register your printer with:"
echo "  lpadmin -p EPSON_L3150_Native -E -v 'dnssd://EPSON%20L3150%20Series._pdl-datastream._tcp.local./?bidi' -P '${DEST_PPD}'"
echo "  (or USB: usb://EPSON/L3150%20Series)"
