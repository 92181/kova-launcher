#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${ROOT}"

TARGET="x86_64-pc-windows-msvc"

if ! cargo xwin --version >/dev/null 2>&1; then
  cargo install cargo-xwin --locked
fi
rustup target add "${TARGET}"

export GPUI_SHADERS_DIR="${ROOT}/packaging/windows/shaders"
cargo xwin build --release --locked -p launcher-ui --target "${TARGET}"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
OUTPUT="${ROOT}/dist/kova-launcher-${VERSION}-windows-x64.exe"
mkdir -p "${ROOT}/dist"

install -Dm755 "target/${TARGET}/release/launcher-ui.exe" "${OUTPUT}"

echo "Created ${OUTPUT}"
