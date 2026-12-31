#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${ROOT}"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
ARCH="$(uname -m)"
TOOLS_DIR="${ROOT}/dist/tools"
BUILD_DIR="${ROOT}/dist/appimage"
APPDIR="${BUILD_DIR}/AppDir"
OUTPUT="${ROOT}/dist/kova-launcher-${VERSION}-${ARCH}.AppImage"

cargo build --release --locked -p launcher-ui

rm -rf "${APPDIR}"
mkdir -p "${APPDIR}/usr/bin"
mkdir -p "${APPDIR}/usr/share/applications"
mkdir -p "${APPDIR}/usr/share/icons/hicolor/scalable/apps"
mkdir -p "${APPDIR}/usr/share/icons/hicolor/256x256/apps"

install -Dm755 target/release/launcher-ui "${APPDIR}/usr/bin/launcher-ui"
install -Dm644 packaging/kova-launcher.desktop "${APPDIR}/usr/share/applications/kova-launcher.desktop"
install -Dm644 packaging/kova-launcher.svg "${APPDIR}/usr/share/icons/hicolor/scalable/apps/kova-launcher.svg"
install -Dm644 packaging/kova-launcher.png "${APPDIR}/usr/share/icons/hicolor/256x256/apps/kova-launcher.png"

cat > "${APPDIR}/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/launcher-ui" "$@"
EOF
chmod +x "${APPDIR}/AppRun"

mkdir -p "${TOOLS_DIR}"
if [[ ! -x "${TOOLS_DIR}/linuxdeploy" ]]; then
  curl -fL --retry 3 \
    "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage" \
    -o "${TOOLS_DIR}/linuxdeploy"
  chmod +x "${TOOLS_DIR}/linuxdeploy"
fi
if [[ ! -x "${TOOLS_DIR}/appimagetool" ]]; then
  curl -fL --retry 3 \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" \
    -o "${TOOLS_DIR}/appimagetool"
  chmod +x "${TOOLS_DIR}/appimagetool"
fi

export APPIMAGE_EXTRACT_AND_RUN=1

"${TOOLS_DIR}/linuxdeploy" \
  --appdir "${APPDIR}" \
  --executable "${APPDIR}/usr/bin/launcher-ui" \
  --desktop-file "${APPDIR}/usr/share/applications/kova-launcher.desktop" \
  --icon-file "${APPDIR}/usr/share/icons/hicolor/256x256/apps/kova-launcher.png"

ARCH="${ARCH}" "${TOOLS_DIR}/appimagetool" "${APPDIR}" "${OUTPUT}"

echo "Created ${OUTPUT}"
