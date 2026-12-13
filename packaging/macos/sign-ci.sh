#!/usr/bin/env bash
# Runs only on a fresh GitHub-hosted macOS runner in the main-only signing environment.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
[[ "${GITHUB_ACTIONS:-}" == true && "${GITHUB_REF:-}" == refs/heads/main ]]
: "${APPLE_CERTIFICATE_BASE64:?Missing Developer ID identity}"
: "${APPLE_CERTIFICATE_PASSWORD:?Missing PKCS12 password}"

tmp="$(mktemp -d)"
keychain="$tmp/signing.keychain-db"
cleanup() {
    security delete-keychain "$keychain" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT
password="$(openssl rand -hex 32)"
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$APPLE_CERTIFICATE_BASE64" | base64 -D > "$tmp/identity.p12"
security import "$tmp/identity.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
rm "$tmp/identity.p12"
unset APPLE_CERTIFICATE_BASE64 APPLE_CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain"
SIGNING_IDENTITY="$(security find-identity -v -p codesigning "$keychain" | awk '/"Developer ID Application:/{print $2}')"
[[ "$SIGNING_IDENTITY" =~ ^[0-9A-F]{40}$ ]] || { echo "Expected exactly one valid Developer ID Application identity." >&2; exit 1; }
export SIGNING_IDENTITY
: "${APPLE_KEY_BASE64:?Missing App Store Connect API key}"
: "${NOTARY_KEY_ID:?Missing API key ID}"
export NOTARY_KEY_PATH="$tmp/AuthKey.p8"
printf '%s' "$APPLE_KEY_BASE64" | base64 -D > "$NOTARY_KEY_PATH"
unset APPLE_KEY_BASE64
./packaging/macos/notarize.sh
