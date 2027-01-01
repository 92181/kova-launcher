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

case "${ARCH}" in
  x86_64)
    export CFLAGS="-march=x86-64-v2 -O3 -pipe"
    export CXXFLAGS="${CFLAGS}"
    export RUSTFLAGS="-C opt-level=3 -C target-cpu=x86-64-v2"
    ;;
  *)
    export CFLAGS="${CFLAGS:-}"
    export CFLAGS="${CFLAGS//-march=native/}"
    export CXXFLAGS="${CXXFLAGS:-}"
    export CXXFLAGS="${CXXFLAGS//-march=native/}"
    export RUSTFLAGS="${RUSTFLAGS:-}"
    export RUSTFLAGS="${RUSTFLAGS//-C target-cpu=native/}"
    ;;
esac
cargo build --release --locked -p launcher-ui
if [[ ! -x target/release/gog-login-helper ]]; then
  touch crates/launcher-ui/build.rs
  cargo build --release --locked -p launcher-ui
fi

rm -rf "${APPDIR}"
mkdir -p "${APPDIR}/usr/bin"
mkdir -p "${APPDIR}/usr/share/applications"
mkdir -p "${APPDIR}/usr/share/icons/hicolor/scalable/apps"
mkdir -p "${APPDIR}/usr/share/icons/hicolor/256x256/apps"

install -Dm755 target/release/launcher-ui "${APPDIR}/usr/bin/kova-launcher"
install -Dm644 packaging/kova-launcher.desktop "${APPDIR}/usr/share/applications/kova-launcher.desktop"
install -Dm644 packaging/kova-launcher.svg "${APPDIR}/usr/share/icons/hicolor/scalable/apps/kova-launcher.svg"
install -Dm644 packaging/kova-launcher.png "${APPDIR}/usr/share/icons/hicolor/256x256/apps/kova-launcher.png"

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
  --executable "${APPDIR}/usr/bin/kova-launcher" \
  --desktop-file "${APPDIR}/usr/share/applications/kova-launcher.desktop" \
  --icon-file "${APPDIR}/usr/share/icons/hicolor/256x256/apps/kova-launcher.png" \
  --exclude-library='*'

rm -rf "${APPDIR}/usr/lib" "${APPDIR}/lib"
install -Dm755 target/release/gog-login-helper "${APPDIR}/usr/lib/kova-launcher/gog-login-helper"
rm -f "${APPDIR}/AppRun"
cat > "${APPDIR}/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/kova-launcher" "$@"
EOF
chmod +x "${APPDIR}/AppRun"

ARCH="${ARCH}" "${TOOLS_DIR}/appimagetool" "${APPDIR}" "${OUTPUT}"

echo "Created ${OUTPUT}"
