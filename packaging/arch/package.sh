#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "${ROOT}/Cargo.toml" | head -n 1)"
ARCHIVE="${ROOT}/packaging/arch/kova-launcher-${VERSION}.tar.gz"

cleanup() {
  rm -f "${ARCHIVE}"
}
trap cleanup EXIT

if ! command -v makepkg >/dev/null 2>&1; then
  echo "makepkg is required to build the Arch package" >&2
  exit 1
fi

tar -C "${ROOT}" \
  --exclude-vcs \
  --exclude=./target \
  --exclude=./dist \
  --exclude='./packaging/arch/*.tar.gz' \
  --exclude='./packaging/arch/*.pkg.tar*' \
  --exclude=./packaging/arch/src \
  --exclude=./packaging/arch/pkg \
  --exclude="./packaging/arch/kova-launcher-${VERSION}" \
  --transform "s,^\.,kova-launcher-${VERSION}," \
  -czf "${ARCHIVE}" .

cd "${ROOT}/packaging/arch"
makepkg -sf
mkdir -p "${ROOT}/dist"
find "${ROOT}/packaging/arch" -maxdepth 1 -name '*.pkg.tar*' -exec mv -f {} "${ROOT}/dist/" \;
rm -rf "${ROOT}/packaging/arch/src" "${ROOT}/packaging/arch/pkg" "${ROOT}/packaging/arch/kova-launcher-${VERSION}"
