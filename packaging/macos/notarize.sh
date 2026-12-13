#!/usr/bin/env bash
# Sign an assembled app, submit it to Apple and distribute only the stapled result.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${SIGNING_IDENTITY:?Set SIGNING_IDENTITY to your Developer ID Application identity or SHA-1 fingerprint}"
app="dist/Epson L3150.app"
test -x "$app/Contents/MacOS/epson-l3150-suite"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

if [[ -n "${NOTARY_PROFILE:-}" ]]; then
    auth=(--keychain-profile "$NOTARY_PROFILE")
else
    auth=(--key "${NOTARY_KEY_PATH:?Set NOTARY_PROFILE or NOTARY_KEY_PATH}" --key-id "${NOTARY_KEY_ID:?Set NOTARY_KEY_ID}")
    if [[ -n "${NOTARY_ISSUER:-}" ]]; then
        auth+=(--issuer "$NOTARY_ISSUER")
    fi
fi

codesign --force --options runtime --timestamp --sign "$SIGNING_IDENTITY" "$app"
codesign --verify --strict --deep --verbose=2 "$app"
codesign -dv --verbose=4 "$app" 2>&1 | grep '^Authority=Developer ID Application:'
ditto -c -k --keepParent "$app" "$tmp/upload.zip"
xcrun notarytool submit "$tmp/upload.zip" "${auth[@]}" --wait --timeout 30m --output-format json > "$tmp/result.json"
cat "$tmp/result.json"
if [[ "$(plutil -extract status raw -o - "$tmp/result.json")" != Accepted ]]; then
    id="$(plutil -extract id raw -o - "$tmp/result.json")"
    xcrun notarytool log "$id" "${auth[@]}" || true
    exit 1
fi
xcrun stapler staple "$app"
xcrun stapler validate "$app"
codesign --verify --strict --deep --verbose=2 "$app"
spctl --assess --type execute --verbose=4 "$app"
out="dist/Epson-L3150-macOS-$(uname -m).zip"
ditto -c -k --keepParent "$app" "$tmp/release.zip"
mv "$tmp/release.zip" "$out"
shasum -a 256 "$out"
