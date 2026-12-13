#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT_DIR="${ROOT}/dist"
mkdir -p "${OUT_DIR}"

ARCH_INPUT="${1:-x86_64}"
case "${ARCH_INPUT}" in
  x86_64|amd64)
    PLATFORM="linux/amd64"
    AI_ARCH="x86_64"
    ;;
  aarch64|arm64)
    PLATFORM="linux/arm64"
    AI_ARCH="aarch64"
    ;;
  *)
    echo "Usage: $0 [x86_64|aarch64]" >&2
    exit 1
    ;;
esac

if [[ "$(uname -s)" == "Linux" ]] && command -v cargo >/dev/null 2>&1 && command -v appimagetool >/dev/null 2>&1; then
  echo "Building Linux ${AI_ARCH} AppImage natively..."
  cd "${ROOT}"
  cargo build --locked --release --bin epson-l3150-suite --bin epson-l3150-cups-filter

  APPDIR="${ROOT}/target/AppDir"
  rm -rf "${APPDIR}"
  mkdir -p "${APPDIR}/usr/bin" "${APPDIR}/usr/share/applications" \
           "${APPDIR}/usr/share/icons/hicolor/scalable/apps" "${APPDIR}/usr/share/cups/model"

  cp "${ROOT}/target/release/epson-l3150-suite" "${APPDIR}/usr/bin/"
  cp "${ROOT}/target/release/epson-l3150-cups-filter" "${APPDIR}/usr/bin/"
  "${APPDIR}/usr/bin/epson-l3150-cups-filter" --generate-ppd /usr/lib/cups/filter/epson-l3150-cups-filter \
    > "${APPDIR}/usr/share/cups/model/epson-l3150-native.ppd"
  cp "${ROOT}/packaging/appimage/AppRun" "${APPDIR}/AppRun"
  mkdir -p "${APPDIR}/usr/share/doc/epson-l3150-suite"
  cp LICENSE notices/* "${APPDIR}/usr/share/doc/epson-l3150-suite/"
  chmod +x "${APPDIR}/AppRun"
  cp "${ROOT}/packaging/appimage/epson-l3150-suite.desktop" "${APPDIR}/"
  cp "${ROOT}/packaging/appimage/epson-l3150-suite.desktop" "${APPDIR}/usr/share/applications/"
  cp "${ROOT}/packaging/appimage/epson-l3150-suite.svg" "${APPDIR}/"
  cp "${ROOT}/packaging/appimage/epson-l3150-suite.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/"
  cp "${ROOT}/packaging/appimage/epson-l3150-suite.svg" "${APPDIR}/.DirIcon"

  ARCH="${AI_ARCH}" APPIMAGE_EXTRACT_AND_RUN=1 appimagetool --no-appstream "${APPDIR}" \
    "${OUT_DIR}/EPSON_L3150_Native_Suite-${AI_ARCH}.AppImage"
else
  echo "Building Linux ${AI_ARCH} AppImage via Docker BuildKit (${PLATFORM})..."
  DOCKER_BUILDKIT=1 docker build \
    --platform "${PLATFORM}" \
    -f "${ROOT}/packaging/appimage/Dockerfile.linux" \
    --target export \
    --output "type=local,dest=${OUT_DIR}" \
    "${ROOT}"
fi

echo "AppImage ready: ${OUT_DIR}/EPSON_L3150_Native_Suite-${AI_ARCH}.AppImage"
