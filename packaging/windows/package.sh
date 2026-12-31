#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${ROOT}"

TARGET="x86_64-pc-windows-msvc"

if ! cargo xwin --version >/dev/null 2>&1; then
  cargo install cargo-xwin --locked
fi
rustup target add "${TARGET}"

cargo xwin build --release --locked -p launcher-ui --target "${TARGET}"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
DIST_DIR="${ROOT}/dist/windows"
ZIP_PATH="${ROOT}/dist/kova-launcher-${VERSION}-windows-x64.zip"
rm -rf "${DIST_DIR}"
mkdir -p "${DIST_DIR}"

install -Dm755 "target/${TARGET}/release/launcher-ui.exe" "${DIST_DIR}/kova-launcher.exe"
install -Dm644 packaging/kova-launcher.ico "${DIST_DIR}/kova-launcher.ico"
install -Dm644 README.md "${DIST_DIR}/README.md"

python3 - "${DIST_DIR}" "${ZIP_PATH}" <<'PY'
import pathlib
import sys
import zipfile

src = pathlib.Path(sys.argv[1])
dst = pathlib.Path(sys.argv[2])
with zipfile.ZipFile(dst, "w", zipfile.ZIP_DEFLATED) as zf:
    for path in sorted(src.iterdir()):
        zf.write(path, path.name)
PY

echo "Created ${ZIP_PATH}"
